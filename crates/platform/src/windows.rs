use super::*;
use std::{
    mem::size_of,
    ptr::{null, null_mut},
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::windows::named_pipe::{ClientOptions, NamedPipeServer, ServerOptions},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, LocalFree},
    Security::{Authorization::*, Cryptography::*, *},
    System::Threading::{GetCurrentProcess, OpenProcessToken},
};
fn dpapi(input: &[u8], protect: bool) -> io::Result<Zeroizing<Vec<u8>>> {
    let data = CRYPT_INTEGER_BLOB {
        cbData: input.len().try_into().map_err(|_| invalid())?,
        pbData: input.as_ptr() as *mut _,
    };
    let mut result = CRYPT_INTEGER_BLOB::default();
    // SAFETY: both blobs remain valid through the call. DPAPI allocates the
    // output and we wipe/free it before returning. Never use LOCAL_MACHINE.
    unsafe {
        let success = if protect {
            CryptProtectData(
                &data,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut result,
            )
        } else {
            CryptUnprotectData(
                &data,
                null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut result,
            )
        };
        if success == 0 || result.pbData.is_null() {
            return Err(denied());
        }
        let view = std::slice::from_raw_parts_mut(result.pbData, result.cbData as usize);
        let value = Zeroizing::new(view.to_vec());
        zeroize::Zeroize::zeroize(view);
        LocalFree(result.pbData.cast());
        Ok(value)
    }
}
pub fn master_key(dir: &Path, create: bool) -> io::Result<Zeroizing<[u8; 32]>> {
    let file = dir.join("vault.user");
    match read_file(&file, 8192) {
        Ok(raw) => Ok(Zeroizing::new(
            dpapi(&raw, false)?
                .as_slice()
                .try_into()
                .map_err(|_| denied())?,
        )),
        Err(e) if e.kind() == io::ErrorKind::NotFound && create => {
            let key = new_key();
            atomic(&file, &dpapi(&*key, true)?)?;
            Ok(key)
        }
        _ => Err(denied()),
    }
}
pub fn forget_key(dir: &Path) -> io::Result<()> {
    match fs::remove_file(dir.join("vault.user")) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        r => r,
    }
}
fn endpoint(dir: &Path) -> io::Result<String> {
    let hash = path_tag(dir)?;
    Ok(format!(r"\\.\pipe\VibeMon.Crew.{}", &hash[..24]))
}
fn logon_sid() -> io::Result<String> {
    // SAFETY: the OS writes a TOKEN_GROUPS with one logon SID into a
    // size-checked, pointer-aligned buffer. Copy before freeing the buffer.
    unsafe {
        let mut token = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return Err(denied());
        }
        let mut size = 0;
        GetTokenInformation(token, TokenLogonSid, null_mut(), 0, &mut size);
        if size < size_of::<TOKEN_GROUPS>() as u32 || size > 65536 {
            CloseHandle(token);
            return Err(denied());
        }
        let mut buf = vec![0usize; (size as usize).div_ceil(size_of::<usize>())];
        let ok = GetTokenInformation(
            token,
            TokenLogonSid,
            buf.as_mut_ptr().cast(),
            size,
            &mut size,
        );
        CloseHandle(token);
        if ok == 0 {
            return Err(denied());
        }
        let groups = &*buf.as_ptr().cast::<TOKEN_GROUPS>();
        let mut raw = null_mut();
        if groups.GroupCount != 1 || ConvertSidToStringSidW(groups.Groups[0].Sid, &mut raw) == 0 {
            return Err(denied());
        }
        let mut len = 0;
        while *raw.add(len) != 0 {
            len += 1
        }
        let sid = String::from_utf16(std::slice::from_raw_parts(raw, len)).map_err(|_| denied());
        LocalFree(raw.cast());
        sid
    }
}
/// Only this logon session may open the pipe.
fn descriptor() -> io::Result<Vec<u16>> {
    let text = format!("D:P(A;;GA;;;{})", logon_sid()?);
    Ok(text.encode_utf16().chain([0]).collect())
}
fn server(address: &str, descriptor: &[u16], first: bool) -> io::Result<NamedPipeServer> {
    // SAFETY: the descriptor is NUL terminated, retained for CreateNamedPipeW
    // and released with LocalFree after the system has copied its ACL.
    unsafe {
        let mut sd = null_mut();
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(
            descriptor.as_ptr(),
            SDDL_REVISION_1,
            &mut sd,
            null_mut(),
        ) == 0
        {
            return Err(denied());
        }
        let mut attrs = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: sd,
            bInheritHandle: 0,
        };
        let result = ServerOptions::new()
            .first_pipe_instance(first)
            .access_inbound(true)
            .access_outbound(true)
            .reject_remote_clients(true)
            .in_buffer_size(4096)
            .create_with_security_attributes_raw(
                address,
                (&mut attrs as *mut SECURITY_ATTRIBUTES).cast(),
            );
        LocalFree(sd);
        result
    }
}
pub fn send(dir: &Path, p: &Packet) -> io::Result<()> {
    let bytes = serde_json::to_vec(p)?;
    if bytes.len() > MAX_PACKET {
        return Err(invalid());
    }
    transact(dir, &bytes, false).map(|_| ())
}

/// The same for a page and the pictures of it.
pub fn exchange_wide(dir: &Path, request: &[u8]) -> io::Result<Vec<u8>> {
    if request.is_empty() || request.len() > WIDE_PACKET {
        return Err(invalid());
    }
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .enable_time()
        .build()?;
    rt.block_on(async {
        let address = endpoint(dir)?;
        let mut tries = 0;
        let mut client = loop {
            match ClientOptions::new().read(true).write(true).open(&address) {
                // All of them are taken for a moment: ERROR_PIPE_BUSY.
                Err(e) if e.raw_os_error() == Some(231) && tries < 40 => {
                    tries += 1;
                    tokio::time::sleep(Duration::from_millis(25)).await
                }
                other => break other?,
            }
        };
        tokio::time::timeout(WIDE_HAND + WIDE_WAIT, async {
            client.write_u32_le(request.len() as u32).await?;
            client.write_all(request).await?;
            client.flush().await?;
            let len = client.read_u32_le().await? as usize;
            if len == 0 || len > WIDE_REPLY {
                return Err(invalid());
            }
            let mut reply = vec![0; len];
            client.read_exact(&mut reply).await?;
            // Named pipes discard unread bytes when the server handle closes.
            client.write_u8(1).await?;
            Ok::<_, io::Error>(reply)
        })
        .await?
    })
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
    ensure_private(dir)?;
    let address = endpoint(dir)?;
    let acl = descriptor()?;
    let answer = std::sync::Arc::new(answer);
    let room = std::sync::Arc::new(tokio::sync::Semaphore::new(at_once));
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .enable_time()
        .build()?;
    rt.block_on(async {
        let mut listener = server(&address, &acl, true)?;
        loop {
            listener.connect().await?;
            let mut client = listener;
            listener = server(&address, &acl, false)?;
            let Ok(place) = room.clone().try_acquire_owned() else {
                continue;
            };
            let answer = answer.clone();
            tokio::spawn(async move {
                let _place = place;
                let read = tokio::time::timeout(WIDE_HAND, async {
                    let len = client.read_u32_le().await? as usize;
                    if len == 0 || len > WIDE_PACKET {
                        return Err(invalid());
                    }
                    let mut b = vec![0u8; len];
                    client.read_exact(&mut b).await?;
                    Ok::<_, io::Error>(b)
                });
                let Ok(Ok(bytes)) = read.await else { return };
                let reply = tokio::task::spawn_blocking(move || answer(&bytes)).await;
                let Ok(Some(reply)) = reply else { return };
                if reply.is_empty() || reply.len() > WIDE_REPLY {
                    return;
                }
                let _ = tokio::time::timeout(WIDE_HAND, async {
                    client.write_u32_le(reply.len() as u32).await?;
                    client.write_all(&reply).await?;
                    client.read_u8().await?;
                    Ok::<_, io::Error>(())
                })
                .await;
            });
        }
    })
}

/// Bounded request/reply on a pipe restricted to the current logon session.
pub fn exchange(dir: &Path, request: &[u8]) -> io::Result<Vec<u8>> {
    if request.is_empty() || request.len() > MAX_PACKET {
        return Err(invalid());
    }
    transact(dir, request, true)
}
fn transact(dir: &Path, bytes: &[u8], read_response: bool) -> io::Result<Vec<u8>> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .enable_time()
        .build()?;
    rt.block_on(async {
        let mut client = ClientOptions::new()
            .read(true)
            .write(true)
            .open(endpoint(dir)?)?;
        tokio::time::timeout(
            Duration::from_millis(if read_response { 1500 } else { 20 }),
            async {
                client.write_u32_le(bytes.len() as u32).await?;
                client.write_all(bytes).await?;
                client.flush().await?;
                if !read_response {
                    if client.read_u8().await? != 1 {
                        return Err(invalid());
                    }
                    return Ok(Vec::new());
                }
                let len = client.read_u32_le().await? as usize;
                if len == 0 || len > MAX_REPLY {
                    return Err(invalid());
                }
                let mut reply = vec![0; len];
                client.read_exact(&mut reply).await?;
                // Named pipes discard unread bytes when the server handle closes.
                client.write_u8(1).await?;
                Ok::<_, io::Error>(reply)
            },
        )
        .await?
    })
}
pub fn listen(dir: &Path, mut receive: impl FnMut(Packet)) -> io::Result<()> {
    run_server(dir, false, move |bytes| {
        receive(decode(bytes).ok()?);
        Some(vec![1])
    })
}
pub fn serve(dir: &Path, answer: impl FnMut(&[u8]) -> Option<Vec<u8>>) -> io::Result<()> {
    ensure_private(dir)?;
    run_server(dir, true, answer)
}
fn run_server(
    dir: &Path,
    framed: bool,
    mut answer: impl FnMut(&[u8]) -> Option<Vec<u8>>,
) -> io::Result<()> {
    let address = endpoint(dir)?;
    let acl = descriptor()?;
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .enable_time()
        .build()?;
    rt.block_on(async {
        let mut listener = server(&address, &acl, true)?;
        loop {
            listener.connect().await?;
            let mut client = listener;
            listener = server(&address, &acl, false)?;
            let result = tokio::time::timeout(Duration::from_millis(50), async {
                let len = client.read_u32_le().await? as usize;
                if len > MAX_PACKET {
                    return Err(invalid());
                }
                let mut b = vec![0u8; len];
                client.read_exact(&mut b).await?;
                Ok::<_, io::Error>(b)
            })
            .await;
            if let Ok(Ok(bytes)) = result {
                let Some(reply) = answer(&bytes).filter(|b| !b.is_empty() && b.len() <= MAX_REPLY)
                else {
                    continue;
                };
                let _ = tokio::time::timeout(
                    Duration::from_millis(if framed { 250 } else { 20 }),
                    async {
                        if framed {
                            client.write_u32_le(reply.len() as u32).await?
                        }
                        client.write_all(&reply).await?;
                        if framed {
                            client.read_u8().await?;
                        }
                        Ok::<_, io::Error>(())
                    },
                )
                .await;
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn current_logon_and_user_protection() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let key = master_key(dir, true).unwrap();
        let stored = fs::read(dir.join("vault.user")).unwrap();
        assert!(!stored.windows(32).any(|s| s == key.as_slice()));
        assert_eq!(*key, *master_key(dir, false).unwrap());
        let mut tampered = stored.clone();
        // Flip a byte of the blob's signature at the end: DPAPI does not
        // check every header byte (byte 15 sits in the provider GUID).
        let last = tampered.len() - 1;
        tampered[last] ^= 1;
        fs::write(dir.join("vault.user"), tampered).unwrap();
        assert!(master_key(dir, false).is_err());
        forget_key(dir).unwrap();
        assert!(master_key(dir, false).is_err());
        assert!(logon_sid().unwrap().starts_with("S-1-5-5-"));
    }
    #[test]
    fn a_page_and_its_pictures_fit_and_two_are_answered_at_once() {
        let temp = tempfile::tempdir().unwrap();
        let dir = canonical(temp.path()).unwrap().join("w");
        let at = dir.clone();
        std::thread::spawn(move || {
            serve_wide(&at, |b| {
                if b == b"slow" {
                    std::thread::sleep(Duration::from_millis(1500));
                    return Some(b"late".to_vec());
                }
                Some(vec![b[0]; b.len() * 8])
            })
        });
        let page = vec![7u8; 900 * 1024];
        let mut first = exchange_wide(&dir, &page);
        for _ in 0..200 {
            if first.is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
            first = exchange_wide(&dir, &page)
        }
        assert_eq!(first.unwrap().len(), page.len() * 8);
        let slow = dir.clone();
        let slow = std::thread::spawn(move || exchange_wide(&slow, b"slow").unwrap());
        std::thread::sleep(Duration::from_millis(100));
        let started = std::time::Instant::now();
        assert_eq!(exchange_wide(&dir, &page).unwrap().len(), page.len() * 8);
        assert!(started.elapsed() < Duration::from_millis(1300));
        assert_eq!(slow.join().unwrap(), b"late");
        assert!(exchange_wide(&dir, &vec![7u8; WIDE_PACKET + 1]).is_err());
    }
    #[test]
    fn junction_cannot_replace_granted_folder() {
        let t = tempfile::tempdir().unwrap();
        let root = canonical(t.path()).unwrap();
        let real = root.join("private");
        let link = root.join("approved");
        fs::create_dir_all(&real).unwrap();
        let out = std::process::Command::new("cmd.exe")
            .current_dir(&root)
            .args(["/D", "/C", "mklink", "/J", "approved", "private"])
            .output()
            .unwrap();
        assert!(out.status.success());
        assert!(canonical(&link).is_err());
        assert!(!inside(&root, &link));
        fs::remove_dir(link).unwrap();
    }
}
