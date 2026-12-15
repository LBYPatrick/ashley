use super::{
    Result,
    history::{self, Entry},
    private_dir,
    sessions::{self, Session},
    supervisor::{self, HookContext, Hooks, Job},
};
use crate::{
    agents,
    catalog::{Catalog, prompt},
    config, output, zellij,
};
use serde_json::Value;
use std::{
    env, fs,
    path::{Path, PathBuf},
};
use uuid::Uuid;

#[derive(Default)]
struct Options {
    agent: String,
    skill: String,
    question: String,
    name: String,
    normal: bool,
    auto: bool,
    dsp: bool,
    afk: bool,
    detached: bool,
    resume_id: String,
}
impl Options {
    fn parse(args: &[String]) -> Result<Self> {
        let mut o = Self::default();
        let mut literal = false;
        let mut words = Vec::new();
        let mut it = args.iter();
        while let Some(arg) = it.next() {
            if literal {
                words.push(arg.as_str());
                continue;
            }
            match arg.as_str() {
                "--" => literal = true,
                "-n" | "--name" => {
                    o.name = it
                        .next()
                        .filter(|s| !s.starts_with('-'))
                        .ok_or_else(|| format!("{arg} requires a session name"))?
                        .trim()
                        .into()
                }
                s if matches!(s, "-c" | "-o")
                    || s.strip_prefix("--")
                        .is_some_and(|key| agents::KEYS.contains(&key)) =>
                {
                    if !o.agent.is_empty() {
                        return Err("choose only one coding agent per run".into());
                    }
                    o.agent = match arg.as_str() {
                        "-c" => "claude",
                        "-o" => "codex",
                        s => s.trim_start_matches('-'),
                    }
                    .into()
                }
                "-dsp" | "--dangerously-skip-permissions" => o.dsp = true,
                "--auto" => o.auto = true,
                "--normal" => o.normal = true,
                "-afk" | "--afk" | "--away-from-keyboard" | "--leon" => o.afk = true,
                "--detached" => o.detached = true,
                s if s.starts_with("-n=") || s.starts_with("--name=") => {
                    o.name = s.split_once('=').unwrap().1.trim().into()
                }
                s if s.starts_with('-') => {
                    return Err(format!(
                        "unknown run option: {s} (use -- before literal question text)"
                    )
                    .into());
                }
                s => words.push(s),
            }
        }
        if o.normal && (o.auto || o.dsp || o.afk) {
            return Err("--normal cannot be combined with another permission mode".into());
        }
        let (skill, rest) = words
            .split_first()
            .ok_or("a skill or pipeline is required")?;
        o.skill = skill.to_string();
        o.question = rest.join(" ");
        Ok(o)
    }
    fn mode(&self, cfg: &Value) -> &str {
        if self.afk {
            "afk"
        } else if self.dsp {
            "dsp"
        } else if self.auto {
            "auto"
        } else if self.normal {
            "default"
        } else {
            match cfg["defaults"]["permission_mode"].as_str() {
                Some("afk") => "afk",
                Some("dsp") => "dsp",
                Some("auto") => "auto",
                _ => "default",
            }
        }
    }
    fn argv(&self, root: Option<&str>, mode: &str, conversation: &str) -> Result<Vec<String>> {
        let a = self.agent.as_str();
        let docs = match a {
            "codex" => "https://developers.openai.com/codex",
            "grok" => "https://docs.x.ai/build/overview",
            "opencode" => "https://opencode.ai/docs/",
            "kilo" => "https://kilo.ai/docs/code-with-ai/platforms/cli",
            "hermes" => "https://hermesagent.com/docs/",
            "antigravity" => "https://antigravity.google/docs/cli/getting-started",
            "qwen" => "https://github.com/QwenLM/qwen-code",
            "qoder" => "https://docs.qoder.com/cli/installation",
            _ => "https://claude.ai/download",
        };
        let binary = agents::find(a)
            .ok_or_else(|| format!("{} not found; install it first: {docs}", agents::label(a)))?;
        let skill = self.skill.strip_prefix("a-").unwrap_or(&self.skill);
        if skill.is_empty() || skill == ".." || skill.contains(['/', '\\']) {
            return Err(format!("invalid skill name: {skill}").into());
        }
        let mut args = vec![binary.to_string_lossy().into_owned()];
        if a == "hermes" {
            args.push("chat".into());
        }
        let flags: &[&str] = match (a, mode) {
            ("claude" | "antigravity" | "qoder", "dsp" | "afk") => {
                &["--dangerously-skip-permissions"]
            }
            ("hermes" | "qwen", "dsp" | "afk") => &["--yolo"],
            ("antigravity", "auto") => &["--mode", "auto"],
            ("qwen", "auto") => &["--approval-mode", "auto"],
            ("grok", "dsp" | "afk") => &["--always-approve"],
            ("claude" | "grok" | "qoder", "auto") => &["--permission-mode", "auto"],
            ("codex", "dsp" | "afk") => &[
                "--dangerously-bypass-approvals-and-sandbox",
                "--sandbox",
                "danger-full-access",
            ],
            ("codex", "auto") => &[
                "--sandbox",
                "workspace-write",
                "--ask-for-approval",
                "never",
            ],
            ("opencode" | "kilo", "afk" | "dsp" | "auto") => &["--auto"],
            _ => &[],
        };
        args.extend(flags.iter().map(|s| s.to_string()));
        if !self.resume_id.is_empty() {
            if !supervisor::valid_conversation(&self.resume_id) {
                return Err("invalid agent conversation ID".into());
            }
            args.extend([
                match a {
                    "codex" => "resume",
                    "antigravity" => "--conversation",
                    "opencode" | "kilo" => "--session",
                    _ => "--resume",
                }
                .into(),
                self.resume_id.clone(),
            ]);
            return Ok(args);
        }
        if a == "hermes" {
            // Hermes can create and resume a named chat, but assigns its own internal ID.
            args.extend([
                "--continue".into(),
                conversation.into(),
                "--create-if-missing".into(),
            ]);
        } else if !conversation.is_empty() {
            args.extend(["--session-id".into(), conversation.into()])
        }
        let installed_name = [format!("a-{skill}"), skill.into()]
            .into_iter()
            .find(|s| skill != "raw" && agents::skills_dir(a).join(s).join("SKILL.md").is_file());
        let installed = installed_name.is_some();
        let trigger = format!(
            "{}a-{skill}",
            match a {
                "codex" => "$",
                "opencode" | "kilo" | "hermes" => "Use the skill ",
                _ => "/",
            }
        );
        let mut user = self.question.clone();
        let mut system = Vec::new();
        if a == "hermes"
            && let Some(name) = installed_name
        {
            if user.is_empty() {
                user = format!("Use the skill {name}");
            }
            args.extend(["--skills".into(), name]);
        } else if installed {
            user = if user.is_empty() {
                trigger
            } else {
                format!("{trigger} {user}")
            }
        } else if skill != "raw" {
            let doc = Catalog::new(root).document(skill)?;
            system.push(prompt(&doc, "", None)?);
            if user.is_empty() {
                user = trigger
            }
        }
        if mode == "afk" {
            system.push(include_str!("afk.txt").into())
        }
        if skill != "raw" {
            let base = root.map(PathBuf::from).unwrap_or_else(config::dir);
            for (name, fallback) in [
                (
                    "guidelines-wording.md",
                    include_str!("../../components/guidelines-wording.md"),
                ),
                (
                    "guidelines-pdf.md",
                    include_str!("../../components/guidelines-pdf.md"),
                ),
                (
                    "guidelines-agents.md",
                    include_str!("../../components/guidelines-agents.md"),
                ),
            ] {
                let p = base.join("components").join(name);
                let rule = match fs::read_to_string(p) {
                    Ok(s) => s,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => fallback.into(),
                    Err(e) => return Err(format!("read shared rules: {e}").into()),
                };
                let rule = rule.trim();
                if !rule.is_empty() && !system.join("\n\n").contains(rule) {
                    system.push(rule.into())
                }
            }
        }
        let instructions = system.join("\n\n");
        if !instructions.is_empty() {
            if matches!(a, "claude" | "qoder") {
                args.extend(["--append-system-prompt".into(), instructions])
            } else if installed {
                user.push_str("\n\n");
                user.push_str(&instructions)
            } else if user.is_empty() {
                user = instructions
            } else {
                user = format!("{instructions}\n\n{user}")
            }
        }
        if !user.is_empty() {
            let option = match a {
                "kilo" | "opencode" => Some("--prompt"),
                "hermes" => Some("--query"),
                "antigravity" | "qwen" | "qoder" => Some("--prompt-interactive"),
                _ => None,
            };
            if let Some(option) = option {
                if user.starts_with('-') {
                    args.push(format!("{option}={user}"));
                    return Ok(args);
                }
                args.push(option.into());
            }
            args.push(user)
        }
        Ok(args)
    }
}
fn strings(value: &Value) -> Vec<String> {
    match value {
        Value::String(s) => vec![s.clone()],
        Value::Array(a) => a
            .iter()
            .map(|v| match v {
                Value::String(s) => s.clone(),
                Value::Bool(true) => "True".into(),
                Value::Bool(false) => "False".into(),
                Value::Null => "None".into(),
                v => v.to_string(),
            })
            .collect(),
        _ => vec![],
    }
}
fn hooks(cfg: &Value, skill: &str) -> Hooks {
    let group = |name: &str| {
        let v = strings(&cfg["hooks"]["skills"][skill][name]);
        if v.is_empty() {
            strings(&cfg["hooks"]["global"][name])
        } else {
            v
        }
    };
    Hooks {
        before_run: group("before_run"),
        after_run: group("after_run"),
        on_error: group("on_error"),
    }
}
fn job(root: Option<&str>, cfg: &Value, o: &Options, cwd: &str, sid: &str, id: i64) -> Result<Job> {
    let agent_id = if !o.resume_id.is_empty() {
        o.resume_id.clone()
    } else if o.agent == "hermes" {
        format!("ashley-{}", Uuid::new_v4())
    } else if matches!(o.agent.as_str(), "claude" | "grok" | "qwen") {
        Uuid::new_v4().to_string()
    } else {
        String::new()
    };
    let mode = o.mode(cfg);
    let args = o.argv(root, mode, &agent_id)?;
    let context = HookContext {
        cwd: cwd.into(),
        skill: o.skill.clone(),
        question: o.question.clone(),
        permission: mode.into(),
        session_id: sid.into(),
        exit_code: None,
    };
    let hooks = hooks(cfg, &o.skill);
    supervisor::run_hooks(&hooks.before_run, &context)
        .map_err(|e| format!("before_run hook failed: {e}"))?;
    let p = history::path()?;
    let id = if id != 0 {
        id
    } else {
        history::record(
            &history::open(&p)?,
            &Entry {
                name: o.name.clone(),
                skill: o.skill.clone(),
                question: o.question.clone(),
                cwd: cwd.into(),
                permission: mode.into(),
                detached: o.detached,
                session_id: sid.into(),
                agent_type: o.agent.clone(),
                agent_session_id: agent_id.clone(),
                ..Default::default()
            },
        )?
    };
    Ok(Job {
        args,
        context,
        hooks,
        log_file: String::new(),
        history_path: p,
        invocation_id: id,
        agent: o.agent.clone(),
        agent_session_id: agent_id,
    })
}
fn launch(root: Option<&str>, name: &str, mut o: Options, previous: Option<Entry>) -> Result<()> {
    let cfg = config::load();
    if o.agent.is_empty() {
        o.agent = config::agent()
    }
    let cwd = match &previous {
        Some(e) => e.cwd.clone(),
        None => env::current_dir()?.to_string_lossy().into_owned(),
    };
    if name == "pipe" {
        if o.detached {
            return Err("pipelines do not support --detached".into());
        }
        let steps = if !o.skill.contains('+') && cfg["pipelines"][&o.skill].is_array() {
            strings(&cfg["pipelines"][&o.skill])
        } else {
            o.skill
                .split('+')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .collect()
        };
        if steps.is_empty() {
            return Err("empty pipeline".into());
        }
        output::heading("Pipeline");
        output::field("Steps", &steps.join(" → "));
        output::field("Agent", agents::label(&o.agent));
        let n = steps.len();
        for (i, skill) in steps.into_iter().enumerate() {
            output::section(&format!("{} / {n} · {skill}", i + 1));
            o.skill = skill;
            if i > 0 {
                o.question.clear()
            }
            supervisor::execute(job(root, &cfg, &o, &cwd, "", 0)?)?;
        }
        output::success("Pipeline complete.");
        return Ok(());
    }
    if agents::find(&o.agent).is_none() {
        return Err(format!(
            "{} not found; install the agent before starting a session",
            agents::label(&o.agent)
        )
        .into());
    }
    zellij::ensure()?;
    let mut session = Session {
        name: o.name.clone(),
        skill: o.skill.clone(),
        question: o.question.clone(),
        cwd: cwd.clone(),
        agent: o.agent.clone(),
        ..Default::default()
    }
    .prepare()?;
    let mut j = job(
        root,
        &cfg,
        &o,
        &cwd,
        &session.id,
        previous.as_ref().map_or(0, |e| e.id),
    )?;
    j.log_file = session.log_file.clone();
    session.permission_mode = j.context.permission.clone();
    let dir = sessions::dir()?;
    private_dir(&dir)?;
    let mut file = tempfile::Builder::new()
        .prefix(".ashley-job-")
        .suffix(".json")
        .tempfile_in(&dir)?;
    serde_json::to_writer(&mut file, &j)?;
    let mut path = file.into_temp_path();
    if let Some(p) = previous {
        let mut db = history::open(&j.history_path)?;
        let tx = db.transaction()?;
        if tx.execute(
            "UPDATE invocations SET session_id=? WHERE id=? AND session_id=?",
            rusqlite::params![session.id, p.id, p.session_id],
        )? != 1
        {
            return Err(format!("history entry {} changed before resume", p.id).into());
        }
        session.start(&path)?;
        if let Err(e) = tx.commit() {
            let _ = sessions::kill(&session);
            return Err(e.into());
        }
        if let Ok(mut old) = sessions::load(&p.session_id)
            && !sessions::alive(&old)
        {
            old.superseded = true;
            if let Err(e) = sessions::save(&old) {
                eprintln!("Could not retire previous session {}: {e}", old.id)
            }
        }
    } else if let Err(e) = session.start(&path) {
        let _ = history::outcome(&history::open(&j.history_path)?, j.invocation_id, 1, 0.0);
        return Err(e);
    }
    path.disable_cleanup(true);
    output::heading("Session started");
    output::field("Session", &session.id);
    if !o.name.is_empty() {
        output::field("Name", &o.name)
    }
    output::field("Agent", agents::label(&o.agent));
    output::field("Log", &session.log_file);
    output::field("Attach", &format!("ash attach {}", session.id));
    if !o.detached {
        sessions::attach(&session)?
    }
    Ok(())
}
pub fn command(root: Option<&str>, name: &str, args: &[String]) -> Result<()> {
    launch(root, name, Options::parse(args)?, None)
}
pub fn resume(root: Option<&str>, args: &[String]) -> Result<()> {
    let [id] = args else {
        return Err("usage: ash history resume <history-id>".into());
    };
    let id = id
        .parse::<i64>()
        .ok()
        .filter(|id| *id > 0)
        .ok_or("history ID must be a positive integer")?;
    let db = history::open(&history::path()?)?;
    let e = history::get(&db, id)?;
    let rows = if e.agent_session_id.is_empty() {
        vec![e.clone()]
    } else {
        history::query(
            &db,
            "WHERE agent_type=? AND agent_session_id=?",
            &[e.agent_type.clone(), e.agent_session_id.clone()],
            -1,
            0,
        )?
    };
    for row in rows {
        if let Ok(s) = sessions::load(&row.session_id)
            && sessions::alive(&s)
        {
            return sessions::attach(&s);
        }
    }
    if e.agent_session_id.is_empty() {
        return Err(format!("history entry {id} has no agent conversation ID; old runs and sessions with disabled tracking cannot be resumed automatically").into());
    }
    if !super::valid_agent(&e.agent_type) {
        return Err(format!("unsupported coding agent: {}", e.agent_type).into());
    }
    if !Path::new(&e.cwd)
        .metadata()
        .map_err(|err| format!("original working directory unavailable: {err}"))?
        .is_dir()
    {
        return Err(format!("original working directory is not a directory: {}", e.cwd).into());
    }
    let mut o = Options {
        name: e.name.clone(),
        agent: e.agent_type.clone(),
        skill: e.skill.clone(),
        question: e.question.clone(),
        resume_id: e.agent_session_id.clone(),
        ..Default::default()
    };
    match e.permission.as_str() {
        "" | "default" => o.normal = true,
        "auto" => o.auto = true,
        "dsp" => o.dsp = true,
        "afk" => o.afk = true,
        m => return Err(format!("unknown recorded permission mode: {m}").into()),
    }
    drop(db);
    launch(root, "run", o, Some(e))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }
    #[test]
    fn run_options_preserve_literal_question() {
        let o = Options::parse(&args(&[
            "--codex",
            "raw",
            "--name",
            "Build review",
            "--",
            "--afk",
            "literal",
        ]))
        .unwrap();
        assert_eq!(o.agent, "codex");
        assert_eq!(o.name, "Build review");
        assert_eq!(o.question, "--afk literal");
        assert!(!o.afk);
        for v in [
            &["raw", "--codex", "--claude"][..],
            &["--normal", "--auto", "raw"],
            &["raw", "-n"],
        ] {
            assert!(Options::parse(&args(v)).is_err());
        }
    }
}
