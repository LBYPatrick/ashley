pub(crate) mod transcript;

pub(crate) mod history;
mod launch;
pub(crate) mod sessions;
mod supervisor;
#[cfg(unix)]
mod terminal;
#[cfg(not(unix))]
mod terminal {
    pub fn run(
        _: std::process::Command,
        _: &std::path::Path,
        _: &std::sync::atomic::AtomicBool,
    ) -> super::Result<i32> {
        Err("persistent agent sessions require a Unix terminal (use WSL on Windows)".into())
    }
}
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::{
    error::Error,
    fs, io,
    path::{Path, PathBuf},
};
type Result<T> = std::result::Result<T, Box<dyn Error>>;
fn home() -> Result<PathBuf> {
    std::env::home_dir().ok_or_else(|| "HOME is unavailable".into())
}
fn private_dir(path: &Path) -> io::Result<()> {
    let mut dir = fs::DirBuilder::new();
    #[cfg(unix)]
    dir.mode(0o700);
    dir.recursive(true).create(path)
}
fn private_file(path: &Path, data: &[u8]) -> io::Result<()> {
    use io::Write;
    let mut options = fs::OpenOptions::new();
    #[cfg(unix)]
    options.mode(0o600);
    options
        .write(true)
        .create_new(true)
        .open(path)?
        .write_all(data)
}
pub(crate) fn timed_status(
    cmd: &mut std::process::Command,
    timeout: std::time::Duration,
) -> io::Result<std::process::ExitStatus> {
    let mut child = cmd.spawn()?;
    let start = std::time::Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        if start.elapsed() >= timeout {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::new(io::ErrorKind::TimedOut, "command timed out"));
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}
fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        r => r,
    }
}
fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}
fn valid_agent(s: &str) -> bool {
    crate::agents::KEYS.contains(&s)
}
pub fn command(root: Option<&str>, name: &str, args: &[String]) -> std::result::Result<(), String> {
    let result = match name {
        "history" if args.first().map(String::as_str) == Some("resume") => {
            launch::resume(root, &args[1..])
        }
        "history" => history::command(args),
        "sessions" | "attach" | "logs" | "kill" => sessions::command(name, args),
        "run" | "pipe" => launch::command(root, name, args),
        "__record-agent-session" | "__record-agent-session-env" => supervisor::callback(name, args),
        "__execute" => supervisor::execute_file(args),
        _ => Err(format!("unknown command: {name}").into()),
    };
    result.map_err(|e| e.to_string())
}
