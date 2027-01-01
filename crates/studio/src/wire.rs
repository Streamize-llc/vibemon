//! The browser's own remote control: messages over one WebSocket on this
//! computer's loopback address. Only what that needs is written here.
use crate::{lost, Result, Trouble};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Read, Write},
    net::{Shutdown, TcpStream},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc, Arc, Mutex,
    },
    time::Duration,
};

/// A picture of a whole page is a few MB. Nothing that is asked for is more.
const MOST: u64 = 256 * 1024 * 1024;

type Answer = std::result::Result<Value, String>;
#[derive(Default)]
struct Desk {
    waiting: HashMap<u64, mpsc::SyncSender<Answer>>,
    /// Who hears what happens in a page, by the name of its session.
    rooms: HashMap<String, mpsc::Sender<Value>>,
}
pub(crate) struct Wire {
    out: Mutex<TcpStream>,
    desk: Arc<Mutex<Desk>>,
    next: AtomicU64,
    gone: Arc<AtomicBool>,
}

impl Wire {
    pub fn open(port: u16, path: &str) -> Result<Self> {
        let stream = TcpStream::connect(("127.0.0.1", port)).map_err(lost)?;
        stream.set_nodelay(true).ok();
        let key = STANDARD.encode(uuid::Uuid::new_v4().as_bytes());
        let mut out = stream.try_clone().map_err(lost)?;
        write!(out, "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n").map_err(lost)?;
        let mut input = BufReader::with_capacity(1 << 16, stream);
        let mut line = String::new();
        input.read_line(&mut line).map_err(lost)?;
        if !line.contains(" 101 ") {
            return Err(lost("it refused the connection"));
        }
        while line.trim() != "" {
            line.clear();
            input.read_line(&mut line).map_err(lost)?;
        }
        let desk = Arc::new(Mutex::new(Desk::default()));
        let gone = Arc::new(AtomicBool::new(false));
        let wire = Self {
            out: Mutex::new(out),
            desk: desk.clone(),
            next: AtomicU64::new(1),
            gone: gone.clone(),
        };
        std::thread::spawn(move || {
            while let Some(text) = message(&mut input) {
                if let Ok(value) = serde_json::from_slice::<Value>(&text) {
                    hand(&desk, value)
                }
            }
            gone.store(true, Ordering::Release);
            // Whoever still waits hears it at once: their sender is dropped.
            if let Ok(mut desk) = desk.lock() {
                *desk = Desk::default()
            }
        });
        Ok(wire)
    }
    pub fn room(&self, session: &str) -> mpsc::Receiver<Value> {
        let (send, hear) = mpsc::channel();
        if let Ok(mut desk) = self.desk.lock() {
            desk.rooms.insert(session.to_owned(), send);
        }
        hear
    }
    pub fn leave(&self, session: &str) {
        if let Ok(mut desk) = self.desk.lock() {
            desk.rooms.remove(session);
        }
    }
    pub fn call(
        &self,
        session: &str,
        method: &str,
        params: Value,
        patience: Duration,
    ) -> Result<Value> {
        let answer = self.ask(session, method, params)?;
        match answer.recv_timeout(patience) {
            Ok(Ok(value)) => Ok(value),
            Ok(Err(why)) => Err(Trouble::Wrong(format!("{method}: {why}"))),
            Err(mpsc::RecvTimeoutError::Timeout) => Err(lost(format!("{method} took too long"))),
            Err(_) => Err(lost("it closed")),
        }
    }
    /// Sends a question without waiting for the answer.
    pub fn ask(
        &self,
        session: &str,
        method: &str,
        params: Value,
    ) -> Result<mpsc::Receiver<Answer>> {
        if self.gone.load(Ordering::Acquire) {
            return Err(lost("it closed"));
        }
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (send, hear) = mpsc::sync_channel(1);
        self.desk
            .lock()
            .map_err(|_| lost("it closed"))?
            .waiting
            .insert(id, send);
        let mut body = json!({ "id": id, "method": method, "params": params });
        if !session.is_empty() {
            body["sessionId"] = session.into()
        }
        self.write(1, body.to_string().as_bytes())?;
        Ok(hear)
    }
    fn write(&self, kind: u8, data: &[u8]) -> Result<()> {
        // What goes out has to be masked. Against whom, on this computer, is
        // the protocol's secret, so any key will do.
        let key = [0x56u8, 0x4d, 0x0a, 0x31];
        let mut frame = Vec::with_capacity(data.len() + 14);
        frame.push(0x80 | kind);
        match data.len() {
            n if n < 126 => frame.push(0x80 | n as u8),
            n if n <= 0xffff => {
                frame.push(0x80 | 126);
                frame.extend((n as u16).to_be_bytes())
            }
            n => {
                frame.push(0x80 | 127);
                frame.extend((n as u64).to_be_bytes())
            }
        }
        frame.extend(key);
        frame.extend(data.iter().enumerate().map(|(i, b)| b ^ key[i % 4]));
        self.out
            .lock()
            .map_err(|_| lost("it closed"))?
            .write_all(&frame)
            .map_err(lost)
    }
    pub fn close(&self) {
        if let Ok(out) = self.out.lock() {
            let _ = out.shutdown(Shutdown::Both);
        }
    }
}

fn hand(desk: &Mutex<Desk>, mut value: Value) {
    let Ok(mut desk) = desk.lock() else { return };
    if let Some(id) = value["id"].as_u64() {
        if let Some(send) = desk.waiting.remove(&id) {
            let _ = send.try_send(match value["error"]["message"].as_str() {
                Some(why) => Err(why.to_owned()),
                None => Ok(value["result"].take()),
            });
        }
        return;
    }
    let session = value["sessionId"].as_str().unwrap_or_default();
    if let Some(room) = desk.rooms.get(session) {
        let _ = room.send(value);
    }
}

/// One whole message, or nothing once the connection is over.
fn message(input: &mut impl Read) -> Option<Vec<u8>> {
    let mut whole = Vec::new();
    loop {
        let mut head = [0u8; 2];
        input.read_exact(&mut head).ok()?;
        let (last, kind) = (head[0] & 0x80 != 0, head[0] & 0x0f);
        let size = match head[1] & 0x7f {
            126 => {
                let mut n = [0u8; 2];
                input.read_exact(&mut n).ok()?;
                u64::from(u16::from_be_bytes(n))
            }
            127 => {
                let mut n = [0u8; 8];
                input.read_exact(&mut n).ok()?;
                u64::from_be_bytes(n)
            }
            n => u64::from(n),
        };
        if size + whole.len() as u64 > MOST {
            return None;
        }
        let start = whole.len();
        // A ping or a goodbye may stand between the parts of a message.
        let aside = kind >= 8;
        let mut part = vec![0u8; if aside { size as usize } else { 0 }];
        if aside {
            input.read_exact(&mut part).ok()?;
            if kind == 8 {
                return None;
            }
            continue;
        }
        whole.resize(start + size as usize, 0);
        input.read_exact(&mut whole[start..]).ok()?;
        if last {
            return Some(whole);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_is_put_together_from_its_parts() {
        let mut raw = vec![
            0x01, 3, b'a', b'b', b'c', 0x89, 1, b'p', 0x80, 2, b'd', b'e',
        ];
        raw.extend([0x81, 126, 0x01, 0x00]);
        raw.extend(vec![b'x'; 256]);
        raw.extend([0x88, 0]);
        let mut input = raw.as_slice();
        assert_eq!(message(&mut input).unwrap(), b"abcde");
        assert_eq!(message(&mut input).unwrap().len(), 256);
        assert!(message(&mut input).is_none());
        // Longer than anything that is asked for.
        let mut huge = vec![0x81, 127];
        huge.extend((MOST + 1).to_be_bytes());
        assert!(message(&mut huge.as_slice()).is_none());
    }
}
