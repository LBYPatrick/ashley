use super::{Result, history, quote, valid_agent};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
#[cfg(unix)]
use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
#[cfg(unix)]
use std::os::unix::process::CommandExt;
use std::{
    env, fs,
    io::{self, Read},
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
#[derive(Serialize, Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
pub struct Job {
    pub log_file: String,
    pub args: Vec<String>,
    pub context: HookContext,
    pub hooks: Hooks,
    pub history_path: PathBuf,
    #[serde(rename = "InvocationID")]
    pub invocation_id: i64,
    pub agent: String,
    #[serde(rename = "AgentSessionID")]
    pub agent_session_id: String,
}
#[derive(Serialize, Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
pub struct HookContext {
    #[serde(rename = "CWD")]
    pub cwd: String,
    pub skill: String,
    pub question: String,
    pub permission: String,
    #[serde(rename = "SessionID")]
    pub session_id: String,
    pub exit_code: Option<i32>,
}
fn commands<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Vec<String>, D::Error> {
    Ok(Option::<Vec<String>>::deserialize(d)?.unwrap_or_default())
}
#[derive(Serialize, Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
pub struct Hooks {
    #[serde(deserialize_with = "commands")]
    pub before_run: Vec<String>,
    #[serde(deserialize_with = "commands")]
    pub after_run: Vec<String>,
    #[serde(deserialize_with = "commands")]
    pub on_error: Vec<String>,
}
pub fn run_hooks(group: &[String], ctx: &HookContext) -> Result<()> {
    for hook in group {
        let mut cmd = Command::new("/bin/sh");
        #[cfg(unix)]
        cmd.process_group(0);
        cmd.args(["-c", hook])
            .current_dir(&ctx.cwd)
            .env("ASHLEY_SKILL", &ctx.skill)
            .env("ASHLEY_QUESTION", &ctx.question)
            .env("ASHLEY_PERMISSION", &ctx.permission)
            .env_remove("ASHLEY_SESSION_ID")
            .env_remove("ASHLEY_EXIT_CODE");
        if !ctx.session_id.is_empty() {
            cmd.env("ASHLEY_SESSION_ID", &ctx.session_id);
        }
        if let Some(code) = ctx.exit_code {
            cmd.env("ASHLEY_EXIT_CODE", code.to_string());
        }
        let mut child = cmd.spawn()?;
        let start = Instant::now();
        loop {
            if let Some(code) = child.try_wait()? {
                if !code.success() {
                    return Err(format!(
                        "hook {hook:?}: exit status {}",
                        code.code().unwrap_or(130)
                    )
                    .into());
                }
                break;
            }
            if start.elapsed() >= Duration::from_secs(60) {
                #[cfg(not(unix))]
                let _ = child.kill();
                #[cfg(unix)]
                unsafe {
                    libc::kill(-(child.id() as i32), libc::SIGKILL)
                };
                let _ = child.wait();
                return Err(format!("hook {hook:?}: context deadline exceeded").into());
            }
            thread::sleep(Duration::from_millis(20));
        }
    }
    Ok(())
}
pub fn valid_conversation(id: &str) -> bool {
    id.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
        && id.len() <= 128
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}
pub fn callback(name: &str, argv: &[String]) -> Result<()> {
    let env_args;
    let args = if name.ends_with("-env") {
        if !argv.is_empty() {
            return Err("session callback does not accept arguments".into());
        }
        env_args = [
            env::var("ASHLEY_HISTORY_PATH").unwrap_or_default(),
            env::var("ASHLEY_INVOCATION_ID").unwrap_or_default(),
            "codex".to_string(),
        ];
        &env_args[..]
    } else {
        argv
    };
    let [p, id, agent] = args else {
        return Err("session callback requires database, invocation ID, and agent".into());
    };
    let id = id
        .parse::<i64>()
        .ok()
        .filter(|n| *n > 0 && valid_agent(agent))
        .ok_or("invalid session callback target")?;
    let mut bytes = Vec::new();
    io::stdin().take((1 << 20) + 1).read_to_end(&mut bytes)?;
    if bytes.len() > 1 << 20 {
        return Err("session callback too large".into());
    }
    let event: Value = serde_json::from_slice(&bytes)?;
    let sid = if agent == "antigravity" {
        // The status line can run before the first conversation starts.
        let sid = event["conversation_id"]
            .as_str()
            .or_else(|| event["session_id"].as_str())
            .unwrap_or("");
        if sid.is_empty() {
            return Ok(());
        }
        sid
    } else {
        event["session_id"].as_str().unwrap_or("")
    };
    let cwd = Path::new(event["cwd"].as_str().unwrap_or(""));
    if !valid_conversation(sid) || !cwd.is_absolute() {
        return Err("invalid session callback payload".into());
    }
    if !matches!(event["source"].as_str(), None | Some("" | "startup")) {
        return Ok(());
    }
    let db = history::open(Path::new(p))?;
    let row = history::get(&db, id)?;
    let original = Path::new(&row.cwd);
    if original != cwd
        && !original
            .canonicalize()
            .is_ok_and(|p| cwd.canonicalize().is_ok_and(|c| c == p))
    {
        return Err("session directory does not match invocation".into());
    }
    let n=db.execute("UPDATE invocations SET agent_session_id=? WHERE id=? AND agent_type=? AND (agent_session_id='' OR agent_session_id=?)",rusqlite::params![sid,id,agent,sid])?;
    if n == 0 {
        return Err("history entry missing or already linked to another conversation".into());
    }
    if agent == "antigravity" {
        // Only a successful recording should fill the status command's marker file.
        println!("recorded");
    }
    Ok(())
}
fn file_url(path: &Path) -> String {
    let mut url = String::from("file://");
    for &b in path.as_os_str().as_encoded_bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/".contains(&b) {
            url.push(b as char)
        } else {
            url.push_str(&format!("%{b:02X}"))
        }
    }
    url
}
fn track(cmd: &mut Command, j: &Job) -> Result<Option<tempfile::TempDir>> {
    if !j.agent_session_id.is_empty()
        || !matches!(
            j.agent.as_str(),
            "codex" | "kilo" | "opencode" | "qoder" | "antigravity"
        )
    {
        return Ok(None);
    }
    let exe = env::current_exe()?;
    if matches!(j.agent.as_str(), "qoder" | "antigravity") {
        let command = format!(
            "{} __record-agent-session {} {} {}",
            quote(&exe.to_string_lossy()),
            quote(&j.history_path.to_string_lossy()),
            j.invocation_id,
            j.agent
        );
        let mut tracking = None;
        let settings = if j.agent == "qoder" {
            json!({"hooks": {"SessionStart": [{
                "matcher": "startup",
                "hooks": [{"type": "command", "command": command, "timeout": 5}]
            }]}})
        } else {
            let path = crate::agents::home().join(".gemini/antigravity-cli/settings.json");
            if path.try_exists()? {
                let config: Value = serde_json::from_slice(&fs::read(path)?)?;
                if config.get("statusLine").is_some() {
                    return Ok(None);
                }
            }
            // The CLI refreshes its status up to three times per second. Stop
            // starting Ashley once the first conversation ID is recorded.
            let dir = tempfile::tempdir()?;
            let marker = quote(&dir.path().join("recorded").to_string_lossy());
            let command = format!("test -s {marker} || {command} > {marker}");
            tracking = Some(dir);
            json!({"statusLine": {
                "type": "command", "command": command, "stack_with_default": true
            }})
        };
        cmd.arg("--settings").arg(settings.to_string());
        return Ok(tracking);
    }
    if j.agent == "codex" {
        let command = serde_json::to_string(&format!(
            "{} __record-agent-session-env",
            quote(&exe.to_string_lossy())
        ))?;
        let hook = format!("{{type=\"command\",command={command},timeout=5}}");
        cmd.args([
            "--no-daemon",
            "-c",
            &format!("hooks.SessionStart=[{{matcher=\"^startup$\",hooks=[{hook}]}}]"),
            "-c",
            &format!("hooks.Stop=[{{hooks=[{hook}]}}]"),
        ])
        .env("ASHLEY_HISTORY_PATH", &j.history_path)
        .env("ASHLEY_INVOCATION_ID", j.invocation_id.to_string());
        return Ok(None);
    }
    let dir = tempfile::Builder::new()
        .prefix("ashley-session-plugin-")
        .tempdir()?;
    let plugin = dir.path().join("tracking.mjs");
    let argv = json!([
        exe,
        "__record-agent-session",
        j.history_path,
        j.invocation_id.to_string(),
        j.agent
    ]);
    super::private_file(
        &plugin,
        include_str!("tracking.mjs")
            .replace("ASHLEY_CALLBACK_ARGV", &argv.to_string())
            .as_bytes(),
    )?;
    let key = if j.agent == "kilo" {
        "KILO_CONFIG_CONTENT"
    } else {
        "OPENCODE_CONFIG_CONTENT"
    };
    let raw = env::var(key).unwrap_or_default();
    let mut config: Value = if raw.is_empty() {
        json!({})
    } else {
        json5::from_str(&raw).map_err(|e| format!("invalid inline agent config: {e}"))?
    };
    let plugins = config
        .as_object_mut()
        .ok_or("inline agent config must be an object")?
        .entry("plugin")
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .ok_or("inline agent plugin config must be an array")?;
    plugins.push(file_url(&plugin).into());
    cmd.env(key, config.to_string());
    Ok(Some(dir))
}
pub(super) struct Signals {
    flag: Arc<AtomicBool>,
    #[cfg(unix)]
    ids: Vec<signal_hook::SigId>,
}
impl Signals {
    pub(super) fn interrupt() -> Result<Self> {
        #[cfg(unix)]
        let signals = &[SIGINT][..];
        #[cfg(not(unix))]
        let signals = &[][..];
        Self::register(signals)
    }
    fn new() -> Result<Self> {
        #[cfg(unix)]
        let signals = &[SIGINT, SIGHUP, SIGTERM][..];
        #[cfg(not(unix))]
        let signals = &[][..];
        Self::register(signals)
    }
    pub(super) fn stopped(&self) -> bool {
        self.flag.load(Ordering::Relaxed)
    }
    fn register(_signals: &[i32]) -> Result<Self> {
        #[allow(unused_mut)]
        let mut s = Self {
            flag: Arc::new(AtomicBool::new(false)),
            #[cfg(unix)]
            ids: vec![],
        };
        #[cfg(unix)]
        for &sig in _signals {
            s.ids
                .push(signal_hook::flag::register(sig, s.flag.clone())?)
        }
        Ok(s)
    }
}
impl Drop for Signals {
    fn drop(&mut self) {
        #[cfg(unix)]
        for id in self.ids.drain(..) {
            signal_hook::low_level::unregister(id);
        }
    }
}
pub fn execute_file(args: &[String]) -> Result<()> {
    let [path] = args else {
        return Err("session supervisor requires a job file".into());
    };
    let j: Job = serde_json::from_slice(&fs::read(path)?)?;
    if j.args.is_empty() || j.history_path.as_os_str().is_empty() || j.invocation_id <= 0 {
        return Err("invalid session job".into());
    }
    fs::remove_file(path)?;
    execute(j)
}
pub fn execute(mut j: Job) -> Result<()> {
    let (program, argv) = j.args.split_first().ok_or("empty agent command")?;
    let mut cmd = Command::new(program);
    cmd.current_dir(&j.context.cwd);
    let _tracking = track(&mut cmd, &j).unwrap_or_else(|e| {
        eprintln!("Conversation tracking: {e}");
        None
    });
    cmd.args(argv);
    let start = Instant::now();
    let signals = Signals::new()?;
    let res = if j.log_file.is_empty() {
        (|| -> Result<i32> {
            let mut child = cmd.spawn()?;
            loop {
                if signals.flag.load(Ordering::Relaxed) {
                    let _ = child.kill();
                    child.wait()?;
                    return Ok(130);
                }
                if let Some(status) = child.try_wait()? {
                    return Ok(status.code().unwrap_or(130));
                }
                thread::sleep(Duration::from_millis(20));
            }
        })()
    } else {
        super::terminal::run(cmd, Path::new(&j.log_file), &signals.flag)
    };
    let code = res.unwrap_or(1);
    let outcome = history::open(&j.history_path)
        .and_then(|db| history::outcome(&db, j.invocation_id, code, start.elapsed().as_secs_f64()));
    if let Err(e) = &outcome {
        eprintln!("History update: {e}")
    }
    j.context.exit_code = Some(code);
    for group in [
        j.hooks.after_run.as_slice(),
        if code != 0 { &j.hooks.on_error } else { &[] },
    ] {
        if let Err(e) = run_hooks(group, &j.context) {
            eprintln!("Completion hook: {e}")
        }
    }
    if code != 0 {
        return Err(format!("agent exited with status {code}").into());
    }
    outcome
}
