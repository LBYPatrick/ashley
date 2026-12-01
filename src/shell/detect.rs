use std::{
    env,
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

fn interactive(command: &str) -> Option<(String, bool)> {
    let mut words = command.split_whitespace();
    let first = Path::new(words.next()?).file_name()?.to_str()?;
    let shell = first.strip_prefix('-').unwrap_or(first);
    if !matches!(shell, "bash" | "zsh" | "fish" | "sh") {
        return None;
    }
    let mut login = first.starts_with('-');
    let mut explicit = None;
    let mut noninteractive = false;
    while let Some(arg) = words.next() {
        if arg == "--" {
            noninteractive = words.next().is_some();
            break;
        }
        if arg == "-" || !arg.starts_with(['-', '+']) {
            noninteractive = true;
            break;
        }
        if arg.starts_with("--") {
            match arg {
                "--interactive" => explicit = Some(true),
                "--login" => login = true,
                "--command" => noninteractive = true,
                "--help" | "--version" => return None,
                "--rcfile" | "--init-file" | "--init-command" | "--features" => {
                    words.next();
                }
                s if s.starts_with("--command=") => noninteractive = true,
                _ => {}
            }
        } else {
            let enabled = arg.starts_with('-');
            let mut opts = arg[1..].chars().peekable();
            while let Some(opt) = opts.next() {
                match opt {
                    'i' => explicit = Some(enabled),
                    'l' => login = enabled,
                    'c' | 's' => noninteractive = enabled,
                    'o' | 'O' | 'C' if opt != 'C' || shell == "fish" => {
                        if opts.peek().is_none() {
                            words.next();
                        }
                        break;
                    }
                    _ => {}
                }
            }
        }
        if noninteractive {
            break;
        }
    }
    explicit
        .unwrap_or(!noninteractive)
        .then(|| (shell.to_owned(), login))
}

fn parent(pid: i32) -> Option<(i32, String)> {
    let deadline = Instant::now() + Duration::from_millis(100);
    let mut child = Command::new("ps")
        .args(["-p", &pid.to_string(), "-o", "ppid=", "-o", "args="])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    while let Ok(None) = child.try_wait() {
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        thread::sleep(Duration::from_millis(3));
    }
    let output = child.wait_with_output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let (parent, command) = text.trim().split_once(char::is_whitespace)?;
    Some((parent.parse().ok()?, command.trim().to_string()))
}
pub(super) fn detect() -> (String, bool) {
    #[cfg(unix)]
    {
        let deadline = Instant::now() + Duration::from_secs(1);
        // getppid reads the caller's parent PID and has no preconditions.
        let mut pid = unsafe { libc::getppid() };
        for _ in 0..32 {
            if pid <= 1 || Instant::now() >= deadline {
                break;
            }
            let Some((next, command)) = parent(pid) else {
                break;
            };
            if let Some(result) = interactive(&command) {
                return result;
            }
            if next == pid {
                break;
            }
            pid = next;
        }
    }
    let fallback = env::var("SHELL").unwrap_or_default();
    let shell = Path::new(&fallback)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .trim_start_matches('-');
    (shell.into(), false)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shell_startup_flags() {
        assert_eq!(
            interactive("/bin/bash --norc -ilc echo ok"),
            Some(("bash".into(), true))
        );
        assert_eq!(interactive("bash script.sh -i"), None);
        assert_eq!(interactive("-zsh"), Some(("zsh".into(), true)));
        assert_eq!(interactive("fish -C 'setup' -c command"), None);
    }
}
