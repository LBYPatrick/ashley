//! Connect the agent to a private pseudo-terminal and keep a copy of its output.
use super::Result;
use std::{
    fs::{File, OpenOptions},
    io::{self, Read, Write},
    mem::MaybeUninit,
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::{fs::OpenOptionsExt, process::CommandExt},
    },
    path::Path,
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

struct RawInput(Option<libc::termios>);
impl RawInput {
    fn enter() -> Self {
        let mut old = MaybeUninit::uninit();
        if unsafe { libc::tcgetattr(0, old.as_mut_ptr()) } != 0 {
            return Self(None);
        }
        let old = unsafe { old.assume_init() };
        let mut raw = old;
        unsafe { libc::cfmakeraw(&mut raw) };
        if unsafe { libc::tcsetattr(0, libc::TCSANOW, &raw) } == 0 {
            Self(Some(old))
        } else {
            Self(None)
        }
    }
}
impl Drop for RawInput {
    fn drop(&mut self) {
        if let Some(old) = &self.0 {
            unsafe { libc::tcsetattr(0, libc::TCSANOW, old) };
        }
    }
}
fn size() -> libc::winsize {
    let mut s = libc::winsize {
        ws_row: 24,
        ws_col: 80,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    unsafe { libc::ioctl(0, libc::TIOCGWINSZ, &mut s) };
    s
}
pub fn run(mut cmd: Command, path: &Path, stop: &AtomicBool) -> Result<i32> {
    let mut log = OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(path)?;
    let (mut master, mut slave) = (-1, -1);
    let mut sz = size();
    // openpty initializes both descriptors on success. File owns each descriptor below.
    if unsafe {
        libc::openpty(
            &mut master,
            &mut slave,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut sz,
        )
    } != 0
    {
        return Err(io::Error::last_os_error().into());
    }
    let mut pty = unsafe { File::from_raw_fd(master) };
    let child_fd = unsafe { File::from_raw_fd(slave) };
    unsafe {
        libc::fcntl(master, libc::F_SETFD, libc::FD_CLOEXEC);
        libc::fcntl(slave, libc::F_SETFD, libc::FD_CLOEXEC);
    }
    cmd.stdin(Stdio::from(child_fd.try_clone()?))
        .stdout(Stdio::from(child_fd.try_clone()?))
        .stderr(Stdio::from(child_fd));
    // Create a session before assigning the private terminal as its controlling terminal.
    unsafe {
        cmd.pre_exec(|| {
            if libc::setsid() < 0 || libc::ioctl(0, libc::TIOCSCTTY as _, 0) < 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        })
    };
    let mut child = cmd.spawn()?;
    drop(cmd);
    let _raw = RawInput::enter();
    let mut buf = [0u8; 32768];
    let mut input = true;
    let mut output = true;
    let mut done = None;
    let result = (|| -> Result<i32> {
        loop {
            if stop.load(Ordering::Relaxed) {
                let _ = child.kill();
            }
            if done.is_none()
                && let Some(status) = child.try_wait()?
            {
                done = Some((status.code().unwrap_or(130), Instant::now()));
            }
            if let Some((code, when)) = done
                && (!output || when.elapsed() > Duration::from_secs(2))
            {
                return Ok(if stop.load(Ordering::Relaxed) {
                    130
                } else {
                    code
                });
            }
            let curr = size();
            if (curr.ws_row, curr.ws_col) != (sz.ws_row, sz.ws_col) {
                sz = curr;
                unsafe { libc::ioctl(master, libc::TIOCSWINSZ, &sz) };
            }
            let mut fds = [
                libc::pollfd {
                    fd: if input { 0 } else { -1 },
                    events: libc::POLLIN,
                    revents: 0,
                },
                libc::pollfd {
                    fd: if output { pty.as_raw_fd() } else { -1 },
                    events: libc::POLLIN,
                    revents: 0,
                },
            ];
            let n = unsafe { libc::poll(fds.as_mut_ptr(), 2, 50) };
            if n < 0 {
                let e = io::Error::last_os_error();
                if e.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(e.into());
            }
            if fds[1].revents != 0 {
                match pty.read(&mut buf) {
                    Ok(0) => output = false,
                    Ok(n) => {
                        io::stdout().write_all(&buf[..n])?;
                        io::stdout().flush()?;
                        log.write_all(&buf[..n])?
                    }
                    Err(e) if e.raw_os_error() == Some(libc::EIO) => output = false,
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                    Err(e) => return Err(e.into()),
                }
            }
            if fds[0].revents != 0 {
                match io::stdin().read(&mut buf) {
                    Ok(0) => input = false,
                    Ok(n) => pty.write_all(&buf[..n])?,
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                    Err(e) => return Err(e.into()),
                }
            }
        }
    })();
    if result.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn agent_has_terminal_and_returns_its_exit_status() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("test.log");
        let mut cmd = Command::new("/bin/sh");
        cmd.args([
            "-c",
            "test -t 0 && test -t 1 && test -t 2 || exit 8; printf early; exit 7",
        ]);
        assert_eq!(run(cmd, &path, &AtomicBool::new(false))?, 7);
        assert_eq!(std::fs::read(path)?, b"early");
        Ok(())
    }
}
