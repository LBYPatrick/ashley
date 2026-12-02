use super::{Result, home, private_dir, private_file, quote, remove};
use crate::{
    output::{heading, line, section, success, table},
    zellij,
};
use chrono::{DateTime, NaiveDateTime, Utc};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Read, Seek, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};
use uuid::Uuid;

#[derive(Default, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct Session {
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub superseded: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub backend: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub zellij_session: String,
    pub name: String,
    pub id: String,
    pub skill: String,
    pub question: String,
    pub tmux_session: String,
    pub log_file: String,
    pub started_at: String,
    pub cwd: String,
    pub permission_mode: String,
    pub agent: String,
    pub extra_flags: Option<Vec<String>>,
}
pub fn dir() -> Result<PathBuf> {
    Ok(home()?.join(".ashley/sessions"))
}
fn backend_name(s: &Session) -> &str {
    if s.backend == "zellij" {
        &s.zellij_session
    } else {
        &s.tmux_session
    }
}
fn valid_id(id: &str) -> bool {
    !id.is_empty() && id != "." && id != ".." && !id.contains(['/', '\\'])
}
pub fn load(id: &str) -> Result<Session> {
    if !valid_id(id) {
        return Err(format!("invalid session ID: {id}").into());
    }
    let s: Session = serde_json::from_slice(&fs::read(dir()?.join(format!("{id}.json")))?)?;
    if s.id != id
        || backend_name(&s).is_empty()
        || s.log_file.is_empty()
        || !matches!(s.backend.as_str(), "" | "tmux" | "zellij")
    {
        return Err(format!("invalid session metadata: {id}").into());
    }
    Ok(s)
}
pub fn save(s: &Session) -> Result<()> {
    if !valid_id(&s.id) {
        return Err(format!("invalid session ID: {}", s.id).into());
    }
    let d = dir()?;
    private_dir(&d)?;
    let mut tmp = tempfile::NamedTempFile::new_in(&d)?;
    serde_json::to_writer_pretty(&mut tmp, s)?;
    tmp.write_all(b"\n")?;
    tmp.persist(d.join(format!("{}.json", s.id)))?;
    Ok(())
}
pub fn all() -> Result<Vec<Session>> {
    let files = match fs::read_dir(dir()?) {
        Ok(files) => files,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e.into()),
    };
    let mut rows = Vec::new();
    for f in files {
        if let Some(id) = f?
            .file_name()
            .to_str()
            .and_then(|s| s.strip_suffix(".json"))
            && let Ok(row) = load(id)
        {
            rows.push(row)
        }
    }
    rows.sort_by(|a, b| b.started_at.cmp(&a.started_at).then(a.id.cmp(&b.id)));
    Ok(rows)
}
fn resolve(id: &str) -> Result<Session> {
    if !valid_id(id) {
        return Err(format!("invalid session ID: {id}").into());
    }
    let mut matches = all()?
        .into_iter()
        .filter(|s| s.id.starts_with(id))
        .collect::<Vec<_>>();
    if let Some(i) = matches.iter().position(|s| s.id == id) {
        return Ok(matches.remove(i));
    }
    match matches.len() {
        1 => Ok(matches.remove(0)),
        0 => Err(format!("session not found: {id}").into()),
        _ => Err(format!("ambiguous session ID: {id}").into()),
    }
}
fn backend(s: &Session) -> Command {
    Command::new(if s.backend == "zellij" {
        zellij::binary().unwrap_or("zellij".into())
    } else {
        PathBuf::from("tmux")
    })
}
fn invoke(s: &Session, args: &[&str]) -> Result<String> {
    let mut buf = tempfile::tempfile()?;
    let status = super::timed_status(
        backend(s)
            .args(args)
            .stdout(buf.try_clone()?)
            .stderr(buf.try_clone()?),
        Duration::from_secs(10),
    )?;
    buf.rewind()?;
    let mut bytes = Vec::new();
    buf.read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    if !status.success() {
        let label = if s.backend == "zellij" {
            "zellij".into()
        } else {
            format!("tmux {}", args.join(" "))
        };
        return Err(format!(
            "{label}: exit status {}: {text}",
            status.code().unwrap_or(1)
        )
        .into());
    }
    Ok(text)
}
pub fn alive(s: &Session) -> bool {
    if s.backend == "zellij" {
        invoke(s, &["list-sessions", "--no-formatting", "--short"])
            .is_ok_and(|o| o.lines().any(|l| l.trim() == s.zellij_session))
    } else {
        invoke(s, &["has-session", "-t", &s.tmux_session]).is_ok()
    }
}
/// Query each active backend once when refreshing an entire session list.
pub fn alive_all(records: &[Session]) -> std::collections::HashSet<String> {
    let mut active = std::collections::HashSet::new();
    for zellij in [true, false] {
        let mut matching = records
            .iter()
            .filter(|s| (s.backend == "zellij") == zellij)
            .peekable();
        let Some(&first) = matching.peek() else {
            continue;
        };
        let args: &[&str] = if zellij {
            &["list-sessions", "--no-formatting", "--short"]
        } else {
            &["list-sessions", "-F", "#{session_name}"]
        };
        if let Ok(output) = invoke(first, args) {
            let names: std::collections::HashSet<_> = output.lines().map(str::trim).collect();
            active.extend(
                matching
                    .filter(|s| names.contains(backend_name(s)))
                    .map(|s| s.id.clone()),
            );
        }
    }
    active
}
pub fn discard(s: &Session) -> Result<()> {
    if !valid_id(&s.id) {
        return Err(format!("invalid session ID: {}", s.id).into());
    }
    let d = dir()?;
    remove(&d.join(format!("{}.json", s.id)))?;
    if s.backend == "zellij" {
        for suffix in [".kdl", "-layout.kdl"] {
            remove(&d.join(format!("{}{suffix}", s.id)))?
        }
    }
    Ok(())
}
pub fn kill(s: &Session) -> Result<()> {
    if alive(s) {
        if s.backend == "zellij" {
            invoke(s, &["kill-session", &s.zellij_session])?;
        } else {
            invoke(s, &["kill-session", "-t", &s.tmux_session])?;
        }
    }
    discard(s)
}
fn scrolling(s: &Session) -> Result<()> {
    let name = &s.tmux_session;
    let orig = invoke(s, &["show-options", "-Av", "-t", name, "key-table"])?;
    let orig = orig.trim();
    let table = if orig.starts_with("ashley-scroll-") {
        orig.to_string()
    } else {
        format!("ashley-scroll-{orig}")
    };
    if table != orig {
        let bindings = invoke(s, &["list-keys", "-T", orig])?;
        let re = regex::Regex::new(r"(?m)^(bind-key\s+(?:-\S+\s+)*-T\s+)\S+")?;
        let copy = re.replace_all(&bindings, |caps: &regex::Captures| {
            format!("{}{}", &caps[1], quote(&table))
        });
        let mut cmd = backend(s)
            .args(["source-file", "-"])
            .stdin(Stdio::piped())
            .spawn()?;
        cmd.stdin.take().unwrap().write_all(copy.as_bytes())?;
        if !cmd.wait()?.success() {
            return Err("tmux source-file failed".into());
        }
    }
    for args in [
        &[
            "bind-key",
            "-T",
            &table,
            "WheelUpPane",
            "if-shell",
            "-F",
            "-t",
            "=",
            "#{||:#{pane_in_mode},#{mouse_any_flag}}",
            "send-keys -M",
            "copy-mode -e -t =",
        ][..],
        &["bind-key", "-T", &table, "WheelDownPane", "send-keys", "-M"],
        &["set-option", "-t", name, "key-table", &table],
        &["set-option", "-t", name, "mouse", "on"],
        &["set-option", "-s", "set-clipboard", "on"],
    ] {
        invoke(s, args)?;
    }
    Ok(())
}
pub use super::transcript::display_log;
fn tail(content: &str, n: usize) -> &str {
    if n == 0 {
        return content;
    }
    content
        .rmatch_indices('\n')
        .nth(n - 1)
        .map_or(content, |(pos, _)| &content[pos + 1..])
}
pub fn preview(s: &Session, n: usize, live: bool) -> Result<String> {
    if live {
        let result = if s.backend == "zellij" {
            invoke(
                s,
                &[
                    "--session",
                    &s.zellij_session,
                    "action",
                    "dump-screen",
                    "--full",
                ],
            )
        } else {
            invoke(
                s,
                &["capture-pane", "-p", "-t", &s.tmux_session, "-S", "-50"],
            )
        };
        if let Ok(content) = result {
            return Ok(tail(content.trim_end_matches('\n'), n).to_owned());
        }
    }
    let bytes = match fs::read(&s.log_file) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok("(no log file)".into()),
        Err(e) => return Err(e.into()),
    };
    let content = String::from_utf8_lossy(&bytes);
    let raw = if n > 0 {
        tail(content.strip_suffix('\n').unwrap_or(&content), n)
    } else {
        &content
    };
    Ok(tail(&display_log(raw), n).to_owned())
}
pub fn attach(s: &Session) -> Result<()> {
    if !alive(s) {
        return Err(format!(
            "session {} is not running; view its log with ash logs {}",
            s.id, s.id
        )
        .into());
    }
    let mut cmd = backend(s);
    if s.backend == "zellij" {
        cmd.args(["attach", &s.zellij_session]);
    } else {
        scrolling(s)?;
        cmd.args(["attach-session", "-t", &s.tmux_session]);
    }
    let result = cmd.status()?;
    if alive(s) {
        println!("Session {} remains available: ash attach {}", s.id, s.id)
    } else if result.success() {
        discard(s)?;
    }
    if !result.success() {
        return Err(result.to_string().into());
    }
    Ok(())
}
impl Session {
    pub fn prepare(mut self) -> Result<Self> {
        self.id = Uuid::new_v4().simple().to_string()[..8].to_string();
        self.backend = "zellij".into();
        self.zellij_session = format!("ashley-{}", self.id);
        self.log_file = dir()?
            .join(format!("{}.log", self.id))
            .to_string_lossy()
            .into_owned();
        self.started_at = Utc::now().to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true);
        Ok(self)
    }
    pub fn start(&self, job: &Path) -> Result<()> {
        let d = dir()?;
        private_dir(&d)?;
        let layout = d.join(format!("{}-layout.kdl", self.id));
        let conf = d.join(format!("{}.kdl", self.id));
        private_file(&layout, zellij::LAYOUT.as_bytes())?;
        let ret = (|| -> Result<()> {
            private_file(
                &conf,
                format!(
                    "{}\ndefault_layout {}\n",
                    zellij::CONFIG,
                    serde_json::to_string(&layout)?
                )
                .as_bytes(),
            )?;
            save(self)?;
            let cmd = format!(
                "cd {} && {} '__execute' {}; echo ''; echo '[Session ended - press Enter to close]'; read",
                quote(&self.cwd),
                quote(&std::env::current_exe()?.to_string_lossy()),
                quote(&job.to_string_lossy())
            );
            if let Err(e) = invoke(
                self,
                &[
                    "--config",
                    &conf.to_string_lossy(),
                    "attach",
                    "--create-background",
                    &self.zellij_session,
                    "--",
                    "bash",
                    "-c",
                    &cmd,
                ],
            ) {
                let _ = invoke(self, &["kill-session", &self.zellij_session]);
                return Err(e);
            }
            Ok(())
        })();
        if ret.is_err() {
            let _ = discard(self);
        }
        ret
    }
    pub fn elapsed(&self) -> String {
        let t = DateTime::parse_from_rfc3339(&self.started_at)
            .map(|v| v.timestamp())
            .or_else(|_| {
                NaiveDateTime::parse_from_str(&self.started_at, "%Y-%m-%dT%H:%M:%S%.f")
                    .map(|v| v.and_utc().timestamp())
            });
        let Ok(t) = t else { return "?".into() };
        let sec = (Utc::now().timestamp() - t).max(0);
        if sec < 60 {
            format!("{sec}s")
        } else if sec < 3600 {
            format!("{}m {}s", sec / 60, sec % 60)
        } else {
            format!("{}h {}m", sec / 3600, sec % 3600 / 60)
        }
    }
}
fn list(args: &[String]) -> Result<()> {
    let Some(flags) = crate::flags::parse("sessions", args)? else {
        return Ok(());
    };
    if !flags.args.is_empty() {
        return Err("sessions does not accept positional arguments".into());
    }
    let search = flags.text("search").trim().to_lowercase();
    let cwd = flags.text("cwd").trim().to_lowercase();
    let mode = flags.text("sort");
    let json = flags.boolean("json");
    let clean = flags.boolean("clean");
    if mode != "time" && mode != "skill" {
        return Err("sort must be time or skill".into());
    }
    if clean && (!search.is_empty() || !cwd.is_empty()) {
        return Err("--clean cannot be combined with --search or --cwd".into());
    }
    if clean {
        let mut n = 0;
        for s in all()? {
            if !alive(&s) {
                discard(&s)?;
                n += 1
            }
        }
        if !json {
            success(&format!("Cleaned {n} exited sessions."))
        }
    }
    let mut rows = all()?;
    rows.retain(|s| {
        s.cwd.to_lowercase().contains(&cwd)
            && [
                s.name.as_str(),
                &s.question,
                &s.skill,
                if s.agent.is_empty() {
                    "claude"
                } else {
                    &s.agent
                },
                &s.cwd,
                &s.id,
            ]
            .iter()
            .any(|v| v.to_lowercase().contains(&search))
    });
    if mode == "skill" {
        rows.sort_by_key(|s| s.skill.to_lowercase())
    }
    if json {
        println!("{}", serde_json::to_string(&rows)?);
        return Ok(());
    }
    heading("Sessions");
    if rows.is_empty() {
        line(if !search.is_empty() || !cwd.is_empty() {
            "No sessions match the filters."
        } else {
            "No sessions. Start one with ash run <skill>."
        });
        return Ok(());
    }
    let active = alive_all(&rows);
    let data = rows
        .iter()
        .map(|s| {
            vec![
                s.id.clone(),
                s.name.clone(),
                s.skill.clone(),
                if s.agent.is_empty() {
                    "claude".into()
                } else {
                    s.agent.clone()
                },
                if active.contains(&s.id) {
                    "running"
                } else {
                    "exited"
                }
                .into(),
                s.elapsed(),
                s.cwd.clone(),
            ]
        })
        .collect::<Vec<_>>();
    table(
        &[
            "ID",
            "Name",
            "Skill",
            "Agent",
            "Status",
            "Elapsed",
            "Directory",
        ],
        &data,
    );
    section("Next");
    line("ash attach <id> · Resume   ash logs <id> · View output");
    Ok(())
}
pub fn command(name: &str, args: &[String]) -> Result<()> {
    if name == "sessions" {
        return list(args);
    }
    let mut id = "";
    let mut tail: usize = 0;
    let mut follow = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-f" | "--follow" if name == "logs" => follow = true,
            "-n" | "--tail" if name == "logs" => {
                tail = it
                    .next()
                    .ok_or("--tail requires a count")?
                    .parse()
                    .map_err(|_| "tail must be nonnegative")?
            }
            s if id.is_empty() && !s.starts_with('-') => id = s,
            _ => return Err(format!("{name} requires one session ID").into()),
        }
    }
    if id.is_empty() {
        return Err(format!("{name} requires a session ID").into());
    }
    if name == "kill" && id == "all" {
        let mut n = 0;
        for s in all()? {
            if alive(&s) {
                n += 1
            }
            kill(&s)?;
        }
        success(&format!("Killed {n} session(s)."));
        return Ok(());
    }
    let s = resolve(id)?;
    match name {
        "attach" => attach(&s),
        "kill" => {
            kill(&s)?;
            success(&format!("Killed session {} ({})", s.id, s.skill));
            Ok(())
        }
        _ => {
            let mut f = match fs::File::open(&s.log_file) {
                Ok(f) => f,
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    println!("(no log file)");
                    return Ok(());
                }
                Err(e) => return Err(e.into()),
            };
            let mut bytes = Vec::new();
            f.read_to_end(&mut bytes)?;
            let text = String::from_utf8_lossy(&bytes);
            let lines = text.split_inclusive('\n').collect::<Vec<_>>();
            let text = if tail == 0 {
                text.into_owned()
            } else {
                lines[lines.len().saturating_sub(tail)..].concat()
            };
            if text.trim().is_empty() {
                println!("(empty log)")
            } else {
                print!("{text}");
                if !text.ends_with('\n') {
                    println!()
                }
                io::stdout().flush()?
            }
            if follow {
                f.seek(io::SeekFrom::End(0))?;
                let signals = super::supervisor::Signals::interrupt()?;
                while !signals.stopped() {
                    std::thread::sleep(Duration::from_millis(200));
                    io::copy(&mut f, &mut io::stdout())?;
                    io::stdout().flush()?
                }
            }
            Ok(())
        }
    }
}
