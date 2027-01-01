use super::*;
use std::{
    os::unix::{
        fs::{FileTypeExt, PermissionsExt},
        net::{UnixListener, UnixStream},
    },
    time::{Duration, Instant},
};
fn endpoint(dir: &Path) -> PathBuf {
    dir.join("crew.sock")
}
#[cfg(target_os = "macos")]
fn user_owned(stream: &UnixStream) -> bool {
    use std::os::fd::AsRawFd;
    let (mut uid, mut group) = (0, 0);
    // SAFETY: valid connected fd and two initialized writable output pointers.
    unsafe {
        libc::getpeereid(stream.as_raw_fd(), &mut uid, &mut group) == 0 && uid == libc::geteuid()
    }
}
#[cfg(not(target_os = "macos"))]
fn user_owned(stream: &UnixStream) -> bool {
    use std::os::fd::AsRawFd;
    // SAFETY: output buffer is sized for SO_PEERCRED on Linux.
    unsafe {
        let mut c: libc::ucred = std::mem::zeroed();
        let mut len = std::mem::size_of_val(&c) as libc::socklen_t;
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            &mut c as *mut _ as *mut _,
            &mut len,
        ) == 0
            && c.uid == libc::geteuid()
    }
}
pub fn send(dir: &Path, p: &Packet) -> io::Result<()> {
    let bytes = serde_json::to_vec(p)?;
    if bytes.len() > MAX_PACKET {
        return Err(invalid());
    }
    let reply = roundtrip(dir, &bytes, 30)?;
    if reply != [1] {
        return Err(invalid());
    }
    Ok(())
}

/// Authenticated local request. Variable-length replies are used only for
/// the project broker in its own directory. Collector packets still get 1.
pub fn exchange(dir: &Path, request: &[u8]) -> io::Result<Vec<u8>> {
    if request.is_empty() || request.len() > MAX_PACKET {
        return Err(invalid());
    }
    roundtrip(dir, request, 1500)
}
/// The same for a page and the pictures of it.
pub fn exchange_wide(dir: &Path, request: &[u8]) -> io::Result<Vec<u8>> {
    if request.is_empty() || request.len() > WIDE_PACKET {
        return Err(invalid());
    }
    carry(dir, request, WIDE_HAND, WIDE_WAIT, WIDE_REPLY)
}
fn roundtrip(dir: &Path, bytes: &[u8], timeout: u64) -> io::Result<Vec<u8>> {
    let (hand, wait) = (Duration::from_millis(15), Duration::from_millis(timeout));
    carry(dir, bytes, hand, wait, MAX_REPLY)
}
fn carry(
    dir: &Path,
    bytes: &[u8],
    hand: Duration,
    wait: Duration,
    most: usize,
) -> io::Result<Vec<u8>> {
    let mut stream = UnixStream::connect(endpoint(dir))?;
    if !user_owned(&stream) {
        return Err(denied());
    }
    // Both before anything is sent: macOS refuses this once the answer is
    // there and the other side is done, and on a busy computer it can be.
    stream.set_write_timeout(Some(hand))?;
    stream.set_read_timeout(Some(wait))?;
    stream.write_all(bytes)?;
    stream.shutdown(std::net::Shutdown::Write)?;
    let mut reply = Vec::new();
    stream.take(most as u64 + 1).read_to_end(&mut reply)?;
    if reply.is_empty() || reply.len() > most {
        return Err(invalid());
    }
    Ok(reply)
}
pub fn listen(dir: &Path, mut receive: impl FnMut(Packet)) -> io::Result<()> {
    serve(dir, move |bytes| {
        receive(decode(bytes).ok()?);
        Some(vec![1])
    })
}
/// One private socket per directory. The callback runs only after peer UID verification.
pub fn serve(dir: &Path, mut answer: impl FnMut(&[u8]) -> Option<Vec<u8>>) -> io::Result<()> {
    let listener = bind(dir)?;
    for incoming in listener.incoming() {
        let Ok(stream) = incoming else { continue };
        let limits = (Duration::from_millis(40), Duration::from_millis(200));
        reply(stream, None, limits, (MAX_PACKET, MAX_REPLY), &mut answer)
    }
    Ok(())
}
/// The same for pages and pictures. Each is answered on a thread of its own,
/// because taking a picture lasts seconds.
pub fn serve_wide(
    dir: &Path,
    answer: impl Fn(&[u8]) -> Option<Vec<u8>> + Send + Sync + 'static,
) -> io::Result<()> {
    serve_many(dir, WIDE_AT_ONCE, answer)
}
/// The same for as many at once as this says. One more is turned away.
pub fn serve_many(
    dir: &Path,
    at_once: usize,
    answer: impl Fn(&[u8]) -> Option<Vec<u8>> + Send + Sync + 'static,
) -> io::Result<()> {
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };
    let listener = bind(dir)?;
    let (answer, busy) = (Arc::new(answer), Arc::new(AtomicUsize::new(0)));
    for incoming in listener.incoming() {
        let Ok(stream) = incoming else { continue };
        if busy.load(Ordering::Acquire) >= at_once {
            continue;
        }
        busy.fetch_add(1, Ordering::AcqRel);
        let (answer, busy) = (answer.clone(), busy.clone());
        std::thread::spawn(move || {
            let run = std::panic::AssertUnwindSafe(|| {
                let sizes = (WIDE_PACKET, WIDE_REPLY);
                // A few bytes now and then would hold this place for ever.
                let until = Some(Instant::now() + WIDE_HAND);
                reply(stream, until, (WIDE_HAND, WIDE_HAND), sizes, &mut |b| {
                    answer(b)
                })
            });
            let _ = std::panic::catch_unwind(run);
            busy.fetch_sub(1, Ordering::AcqRel);
        });
    }
    Ok(())
}
/// Reads a request to its end. Each part of it may take `each`, and all of it
/// no longer than `until`.
fn request(stream: &UnixStream, until: Option<Instant>, each: Duration, most: usize) -> Vec<u8> {
    let (mut data, mut part) = (Vec::new(), [0; 16 * 1024]);
    loop {
        let left = until.map_or(each, |u| u.saturating_duration_since(Instant::now()));
        if left.is_zero() || stream.set_read_timeout(Some(left.min(each))).is_err() {
            return Vec::new();
        }
        match (&mut &*stream).read(&mut part) {
            Ok(0) => return data,
            Ok(n) if data.len() + n <= most => data.extend_from_slice(&part[..n]),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            _ => return Vec::new(),
        }
    }
}
/// Reads one request of this user's and writes what comes back.
fn reply(
    mut stream: UnixStream,
    until: Option<Instant>,
    (read, write): (Duration, Duration),
    (most, largest): (usize, usize),
    answer: &mut dyn FnMut(&[u8]) -> Option<Vec<u8>>,
) {
    if !user_owned(&stream) {
        return;
    }
    let data = request(&stream, until, read, most);
    if data.is_empty() {
        return;
    }
    if let Some(out) = answer(&data).filter(|b| b.len() <= largest) {
        if stream.set_write_timeout(Some(write)).is_ok() {
            let _ = stream.write_all(&out);
        }
    }
}
fn bind(dir: &Path) -> io::Result<UnixListener> {
    ensure_private(dir)?;
    let addr = endpoint(dir);
    if let Ok(meta) = addr.symlink_metadata() {
        if !meta.file_type().is_socket() || UnixStream::connect(&addr).is_ok() {
            return Err(denied());
        }
        fs::remove_file(&addr)?;
    }
    let listener = UnixListener::bind(&addr)?;
    fs::set_permissions(&addr, fs::Permissions::from_mode(0o600))?;
    Ok(listener)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_page_and_its_pictures_fit_and_two_are_answered_at_once() {
        // The name of a socket has to be short.
        let temp = tempfile::Builder::new()
            .prefix("vb")
            .tempdir_in("/tmp")
            .unwrap();
        let dir = temp.path().join("w");
        let at = dir.clone();
        std::thread::spawn(move || {
            serve_wide(&at, |b| {
                if b == b"slow" {
                    std::thread::sleep(Duration::from_millis(600));
                    return Some(b"late".to_vec());
                }
                Some(vec![b[0]; b.len() * 8])
            })
        });
        while !endpoint(&dir).exists() {
            std::thread::sleep(Duration::from_millis(5))
        }
        let slow = dir.clone();
        let slow = std::thread::spawn(move || exchange_wide(&slow, b"slow").unwrap());
        let started = std::time::Instant::now();
        let page = vec![7u8; 900 * 1024];
        assert_eq!(exchange_wide(&dir, &page).unwrap().len(), page.len() * 8);
        assert!(started.elapsed() < Duration::from_millis(500));
        assert_eq!(slow.join().unwrap(), b"late");
        assert!(exchange_wide(&dir, &vec![7u8; WIDE_PACKET + 1]).is_err());
        assert!(exchange_wide(&dir, b"").is_err());
    }
    #[test]
    fn as_many_are_answered_at_once_as_were_asked_for_and_a_dawdler_is_let_go() {
        let temp = tempfile::Builder::new()
            .prefix("vb")
            .tempdir_in("/tmp")
            .unwrap();
        let dir = temp.path().join("m");
        let at = dir.clone();
        std::thread::spawn(move || {
            serve_many(&at, 8, |b| {
                std::thread::sleep(Duration::from_millis(300));
                Some(b.to_vec())
            })
        });
        while !endpoint(&dir).exists() {
            std::thread::sleep(Duration::from_millis(5))
        }
        let started = Instant::now();
        std::thread::scope(|all| {
            for i in 1..=8u8 {
                let dir = &dir;
                all.spawn(move || assert_eq!(exchange_wide(dir, &[i]).unwrap(), [i]));
            }
        });
        assert!(started.elapsed() < Duration::from_millis(1500));
        // One byte after another, each in time but never done.
        let mut slow = UnixStream::connect(endpoint(&dir)).unwrap();
        let started = Instant::now();
        while slow.write_all(b"x").is_ok() && started.elapsed() < WIDE_HAND * 2 {
            std::thread::sleep(Duration::from_millis(200))
        }
        assert!(started.elapsed() < WIDE_HAND + Duration::from_secs(2));
        // More than fits is refused before all of it was taken.
        let mut large = UnixStream::connect(endpoint(&dir)).unwrap();
        let piece = vec![7u8; 64 * 1024];
        assert!((0..64).any(|_| large.write_all(&piece).is_err()));
        assert_eq!(exchange_wide(&dir, b"on").unwrap(), b"on");
    }
    #[test]
    fn an_answer_that_is_there_before_it_is_waited_for_still_counts() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let temp = tempfile::Builder::new()
            .prefix("vb")
            .tempdir_in("/tmp")
            .unwrap();
        let dir = temp.path().join("f");
        let at = dir.clone();
        std::thread::spawn(move || serve_many(&at, usize::MAX, |b| Some(b.to_vec())));
        while !endpoint(&dir).exists() {
            std::thread::sleep(Duration::from_millis(5))
        }
        let (asked, lost) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let until = Instant::now() + Duration::from_secs(3);
        std::thread::scope(|all| {
            for _ in 0..48 {
                all.spawn(|| {
                    // Whoever asks is in the background and often loses its
                    // turn between two steps. Whoever answers does not.
                    #[cfg(target_os = "macos")]
                    // SAFETY: a plain call, and only for this thread.
                    unsafe {
                        libc::setpriority(libc::PRIO_DARWIN_THREAD, 0, libc::PRIO_DARWIN_BG)
                    };
                    while Instant::now() < until {
                        asked.fetch_add(1, Ordering::Relaxed);
                        // Only this: being late is allowed on such a day. Who
                        // loses its turn for as long as the other side waits
                        // finds it gone, which has the same name.
                        let began = Instant::now();
                        let kind = exchange_wide(&dir, b"?").map_err(|e| e.kind());
                        if kind == Err(io::ErrorKind::InvalidInput) && began.elapsed() < WIDE_HAND {
                            lost.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                });
            }
        });
        assert_eq!(lost.into_inner(), 0, "of {asked:?}");
    }
}
