//! Forward vendor output as it arrives, including prompts without a newline.
use anyhow::{Result, bail};
use std::{
    fs::File,
    io::{self, Read, Write},
    process::{Command, Stdio},
    thread,
    time::Duration,
};
use wait_timeout::ChildExt;

fn forward(input: &mut dyn Read, output: &mut dyn Write, log: Option<&File>) -> io::Result<()> {
    let mut start = true;
    let mut buf = [0; 8192];
    let mut log = log;
    loop {
        let n = input.read(&mut buf)?;
        if n == 0 {
            return Ok(());
        }
        if let Some(log) = log.as_mut() {
            log.write_all(&buf[..n])?
        }
        for line in buf[..n].split_inclusive(|b| *b == b'\n') {
            if start {
                output.write_all(b"    ")?
            }
            output.write_all(line)?;
            start = line.ends_with(b"\n");
        }
        output.flush()?;
    }
}
pub fn vendor(cmd: &mut Command, input: Option<&[u8]>, log: Option<&File>) -> Result<()> {
    let mut child = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .spawn()?;
    let mut out = child.stdout.take().unwrap();
    let mut err = child.stderr.take().unwrap();
    let stdin = child.stdin.take();
    thread::scope(|scope| -> Result<()> {
        let a = scope.spawn(|| forward(&mut out, &mut io::stdout(), log));
        let b = scope.spawn(|| forward(&mut err, &mut io::stderr(), log));
        let feed = scope.spawn(move || -> io::Result<()> {
            if let (Some(mut pipe), Some(bytes)) = (stdin, input) {
                pipe.write_all(bytes)?
            }
            Ok(())
        });
        let status = child.wait()?;
        a.join().expect("stdout worker")?;
        b.join().expect("stderr worker")?;
        if !status.success() {
            bail!("exit status {}", status.code().unwrap_or(1))
        }
        feed.join().expect("stdin worker")?;
        Ok(())
    })
}

// A version check must finish even when the program opens an interactive prompt.
pub fn probe(cmd: &mut Command, timeout: Duration) -> io::Result<String> {
    let mut output = tempfile::tempfile()?;
    let mut child = cmd
        .stdout(output.try_clone()?)
        .stderr(Stdio::null())
        .stdin(Stdio::null())
        .spawn()?;
    let status = match child.wait_timeout(timeout)? {
        Some(status) => status,
        None => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "version check timed out",
            ));
        }
    };
    if !status.success() {
        return Err(io::Error::other(format!(
            "exit status {}",
            status.code().unwrap_or(1)
        )));
    }
    use io::Seek;
    output.rewind()?;
    let mut bytes = Vec::new();
    output.take(1 << 20).read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).trim().into())
}
