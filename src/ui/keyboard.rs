// Some terminals send Ctrl+number through xterm's modifyOtherKeys protocol.
// Decode this and CSI-u from the same input stream as bracketed paste and mouse reports.
use crossterm::event::{
    Event, KeyCode as K, KeyEvent, KeyModifiers as M, MouseButton, MouseEvent, MouseEventKind,
};
use std::{
    fs::File,
    io::{self, Read},
    os::fd::AsRawFd,
    time::{Duration, Instant},
};
pub struct Input {
    tty: File,
    bytes: Vec<u8>,
    pub background_light: Option<bool>,
}
impl Input {
    pub fn new() -> io::Result<Self> {
        Ok(Self {
            tty: {
                use std::os::unix::fs::OpenOptionsExt;
                std::fs::OpenOptions::new()
                    .read(true)
                    .custom_flags(libc::O_NONBLOCK)
                    .open("/dev/tty")?
            },
            bytes: Vec::new(),
            background_light: None,
        })
    }
    fn fill(&mut self, timeout: Duration) -> io::Result<bool> {
        let mut fd = libc::pollfd {
            fd: self.tty.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // The file stays open throughout poll and read. The slice contains one descriptor.
        let r = unsafe { libc::poll(&mut fd, 1, timeout.as_millis().min(i32::MAX as u128) as i32) };
        if r < 0 {
            let e = io::Error::last_os_error();
            return if e.kind() == io::ErrorKind::Interrupted {
                Ok(false)
            } else {
                Err(e)
            };
        }
        if r == 0 {
            return Ok(false);
        }
        let mut buf = [0; 16384];
        let n = match self.tty.read(&mut buf) {
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                std::thread::sleep(timeout.min(Duration::from_millis(8)));
                return Ok(false);
            }
            Err(e) => return Err(e),
        };
        if n == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        self.bytes.extend_from_slice(&buf[..n]);
        Ok(true)
    }
    pub fn next(&mut self, timeout: Duration) -> io::Result<Option<Event>> {
        let end = Instant::now() + timeout;
        loop {
            let (n, ev) = if self.bytes.starts_with(b"\x1b]") {
                if let Some((length, light)) = background_reply(&self.bytes) {
                    if let Some(light) = light {
                        self.background_light = Some(light)
                    }
                    (length, None)
                } else if self.bytes.len() > 1024 {
                    (self.bytes.len(), None)
                } else {
                    (0, None)
                }
            } else {
                decode(&self.bytes)
            };
            if n > 0 {
                self.bytes.drain(..n);
                if ev.is_some() {
                    return Ok(ev);
                }
                continue;
            }
            let remaining = end.saturating_duration_since(Instant::now());
            let esc = self.bytes == [27];
            if !self.fill(if esc {
                remaining.min(Duration::from_millis(35))
            } else {
                remaining
            })? {
                if esc {
                    self.bytes.clear();
                    return Ok(Some(key(K::Esc, M::NONE)));
                }
                return Ok(None);
            }
        }
    }
}
// OSC 11 reports the terminal background. Consume only the reply so that
// keystrokes received in the same read still reach the editor.
fn background_reply(bytes: &[u8]) -> Option<(usize, Option<bool>)> {
    let end = bytes
        .iter()
        .position(|&b| b == 7)
        .map(|i| (i, 1))
        .into_iter()
        .chain(
            bytes
                .windows(2)
                .position(|s| s == b"\x1b\\")
                .map(|i| (i, 2)),
        )
        .min()?;
    let light = (|| {
        let rgb = std::str::from_utf8(&bytes[2..end.0])
            .ok()?
            .strip_prefix("11;rgb:")?;
        let mut v = rgb.split('/');
        let mut channel = || {
            let s = v.next()?;
            if s.is_empty() || s.len() > 4 {
                return None;
            }
            Some(u32::from_str_radix(s, 16).ok()? as f64 / ((1u32 << (s.len() * 4)) - 1) as f64)
        };
        let c = [channel()?, channel()?, channel()?];
        let max = c.into_iter().fold(0f64, f64::max);
        let min = c.into_iter().fold(1f64, f64::min);
        Some(max + min >= 1.)
    })();
    Some((end.0 + end.1, light))
}
fn key(k: K, m: M) -> Event {
    Event::Key(KeyEvent::new(k, m))
}
fn mods(n: u32) -> M {
    let flags = n.saturating_sub(1);
    let mut m = M::NONE;
    if flags & 1 != 0 {
        m |= M::SHIFT
    }
    if flags & 2 != 0 {
        m |= M::ALT
    }
    if flags & 4 != 0 {
        m |= M::CONTROL
    }
    m
}
fn character(c: u32, m: M) -> Option<Event> {
    Some(key(
        match c {
            9 if m.contains(M::SHIFT) => K::BackTab,
            9 => K::Tab,
            10 | 13 => K::Enter,
            27 => K::Esc,
            8 | 127 => K::Backspace,
            _ => K::Char(char::from_u32(c)?),
        },
        m,
    ))
}
fn decode(b: &[u8]) -> (usize, Option<Event>) {
    let Some(&c) = b.first() else {
        return (0, None);
    };
    if c != 27 {
        if matches!(c, 9 | 10 | 13 | 127) {
            return (1, character(c as u32, M::NONE));
        }
        if c < 32 {
            return (
                1,
                Some(key(
                    K::Char(if c == 0 { ' ' } else { (c + 96) as char }),
                    M::CONTROL,
                )),
            );
        }
        let n = match c {
            0..=127 => 1,
            194..=223 => 2,
            224..=239 => 3,
            240..=244 => 4,
            _ => return (1, None),
        };
        if b.len() < n {
            return (0, None);
        }
        return (
            n,
            std::str::from_utf8(&b[..n])
                .ok()
                .and_then(|s| s.chars().next())
                .map(|c| key(K::Char(c), M::NONE)),
        );
    }
    if b.len() == 1 {
        return (0, None);
    }
    if b[1] != b'[' && b[1] != b'O' {
        return (1, Some(key(K::Esc, M::NONE)));
    }
    let Some(pos) = b[2..].iter().position(|c| (0x40..=0x7e).contains(c)) else {
        return (0, None);
    };
    let end = pos + 2;
    if &b[..=end] == b"\x1b[200~" {
        let from = end + 1;
        let Some(pos) = b[from..].windows(6).position(|s| s == b"\x1b[201~") else {
            return (0, None);
        };
        return (
            from + pos + 6,
            Some(Event::Paste(
                String::from_utf8_lossy(&b[from..from + pos]).into_owned(),
            )),
        );
    }
    let body = std::str::from_utf8(&b[2..end]).unwrap_or("");
    let final_byte = b[end];
    let event = if let Some(body) = body.strip_prefix('<') {
        let fields = body
            .split(';')
            .map(str::parse::<u16>)
            .collect::<Result<Vec<_>, _>>()
            .unwrap_or_default();
        if let [id, x, y] = fields.as_slice() {
            let kind = match (*id & 0x43, final_byte) {
                (64, _) => MouseEventKind::ScrollUp,
                (65, _) => MouseEventKind::ScrollDown,
                (0, b'M') => MouseEventKind::Down(MouseButton::Left),
                (0, b'm') => MouseEventKind::Up(MouseButton::Left),
                _ => return (end + 1, None),
            };
            Some(Event::Mouse(MouseEvent {
                kind,
                column: x.saturating_sub(1),
                row: y.saturating_sub(1),
                modifiers: M::NONE,
            }))
        } else {
            None
        }
    } else {
        let fields: Vec<_> = body.split(';').collect();
        let num = |i: usize| {
            fields
                .get(i)
                .and_then(|s| s.split(':').next()?.parse::<u32>().ok())
                .unwrap_or(1)
        };
        let m = mods(num(1));
        if fields
            .get(1)
            .is_some_and(|s| s.split(':').nth(1) == Some("3"))
        {
            return (end + 1, None);
        }
        match final_byte {
            b'u' => character(num(0), m),
            b'~' if num(0) == 27 => character(num(2), m),
            b'~' => match num(0) {
                1 | 7 => Some(K::Home),
                4 | 8 => Some(K::End),
                2 => Some(K::Insert),
                3 => Some(K::Delete),
                5 => Some(K::PageUp),
                6 => Some(K::PageDown),
                v @ 17..=21 => Some(K::F(v as u8 - 11)),
                _ => None,
            }
            .map(|k| key(k, m)),
            b'A' => Some(key(K::Up, m)),
            b'B' => Some(key(K::Down, m)),
            b'C' => Some(key(K::Right, m)),
            b'D' => Some(key(K::Left, m)),
            b'F' => Some(key(K::End, m)),
            b'H' => Some(key(K::Home, m)),
            b'Z' => Some(key(K::BackTab, M::SHIFT)),
            _ => None,
        }
    };
    (end + 1, event)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ctrl_tab_protocols() {
        for s in [b"\x1b[27;5;52~".as_slice(), b"\x1b[52;5u"] {
            assert_eq!(decode(s), (s.len(), Some(key(K::Char('4'), M::CONTROL))))
        }
    }
    #[test]
    fn paste_is_one_event() {
        let b = b"\x1b[200~\x1b[52;5u\n\x1b[201~";
        assert_eq!(
            decode(b),
            (b.len(), Some(Event::Paste("\x1b[52;5u\n".into())))
        );
        assert_eq!(decode(&b[..12]), (0, None))
    }
}

#[cfg(test)]
mod background_tests {
    use super::*;
    #[test]
    fn reads_color_without_consuming_following_keys() {
        let reply = b"\x1b]11;rgb:ffff/ffff/ffff\x1b\\";
        let bytes = [reply.as_slice(), b"next"].concat();
        assert_eq!(background_reply(&bytes), Some((reply.len(), Some(true))));
        assert_eq!(
            background_reply(b"\x1b]11;rgb:12/15/18\x07").unwrap().1,
            Some(false)
        );
        assert_eq!(background_reply(b"\x1b]11;rgb:12/15"), None);
    }
}
