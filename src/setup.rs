use crate::{
    agents,
    catalog::{Catalog, install::Installer},
    community, config, output,
};
use anyhow::{Context, Result, anyhow, bail};
use serde::Deserialize;
use std::{
    env, fs,
    io::{self, BufRead, IsTerminal, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
pub struct Status {
    pub version: String,
    pub source: String,
    pub path: Option<PathBuf>,
    package: String,
    cask: bool,
}
pub fn detect(key: &str) -> Status {
    let path = agents::find(key);
    let mut s = Status {
        version: String::new(),
        source: "missing".into(),
        path: path.clone(),
        package: String::new(),
        cask: false,
    };
    if let Some(path) = path {
        s.source = "native".into();
        if let Ok(out) = crate::subprocess::probe(
            Command::new(&path).arg("--version"),
            std::time::Duration::from_secs(30),
        ) {
            s.version = out.lines().next().unwrap_or("").trim().into()
        }
        if let Ok(out) = crate::subprocess::probe(
            Command::new("brew").arg("--prefix"),
            std::time::Duration::from_secs(30),
        ) && let Ok(root) = fs::canonicalize(out)
            && let Ok(resolved) = path.canonicalize()
            && let Ok(relative) = resolved.strip_prefix(root)
        {
            let parts: Vec<_> = relative.iter().map(|s| s.to_string_lossy()).collect();
            if parts.len() >= 4 && matches!(parts[0].as_ref(), "Cellar" | "Caskroom") {
                s.source = "brew".into();
                s.cask = parts[0] == "Caskroom";
                s.package = parts[1].to_string()
            }
        }
    }
    s
}
fn bootstrap(key: &str, log: Option<&fs::File>) -> Result<()> {
    if key == "kilo" {
        return crate::subprocess::vendor(
            Command::new("npm").args(["install", "-g", "@kilocode/cli"]),
            None,
            log,
        );
    }
    let url = match key {
        "claude" => "https://claude.ai/install.sh",
        "codex" => "https://chatgpt.com/codex/install.sh",
        "grok" => "https://x.ai/cli/install.sh",
        "opencode" => "https://opencode.ai/install",
        "hermes" => "https://hermes-agent.nousresearch.com/install.sh",
        "antigravity" => "https://antigravity.google/cli/install.sh",
        "qwen" => {
            "https://qwen-code-assets.oss-cn-hangzhou.aliyuncs.com/installation/install-qwen-standalone.sh"
        }
        "qoder" => "https://qoder.com/install",
        _ => bail!("unknown coding agent: {key}"),
    };
    let bytes = crate::update::download(url, 8 << 20)?;
    let mut cmd = Command::new(if key == "codex" { "sh" } else { "bash" });
    if crate::enabled("ASHLEY_AUTOMATED") {
        cmd.envs([
            ("CI", "1"),
            ("GIT_TERMINAL_PROMPT", "0"),
            ("GIT_SSH_COMMAND", "ssh -oBatchMode=yes"),
        ]);
    }
    cmd.arg("-s");
    if key == "hermes" {
        cmd.args(["--", "--non-interactive"]);
    }
    crate::subprocess::vendor(&mut cmd, Some(&bytes), log)
}
fn ensure(key: &str, log: Option<&fs::File>) -> Result<()> {
    bootstrap(key, log)?;
    if agents::find(key).is_none() {
        bail!("{key} installer finished but the executable was not found")
    }
    Ok(())
}
fn upgrade(key: &str, s: &Status) -> Result<()> {
    if s.source == "brew" {
        let mut c = Command::new("brew");
        c.arg("upgrade");
        if s.cask {
            c.arg("--cask");
        }
        return crate::subprocess::vendor(c.arg(&s.package), None, None);
    }
    if let Some(p) = &s.path {
        let args: &[&str] = match key {
            "opencode" | "kilo" => &["upgrade"],
            "hermes" => &["update", "--yes"],
            _ => &["update"],
        };
        if crate::subprocess::vendor(Command::new(p).args(args), None, None).is_ok() {
            return Ok(());
        }
    }
    ensure(key, None)
}
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Automation {
    agents: Vec<String>,
    skills_only: bool,
    community_skills: bool,
    install_skills: bool,
}
pub fn automation() -> Result<Option<Automation>> {
    if !crate::enabled("ASHLEY_AUTOMATED") {
        return Ok(None);
    }
    let file = env::var("ASHLEY_AUTOMATED_CONFIG")
        .ok()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("ASHLEY_AUTOMATED=1 requires ASHLEY_AUTOMATED_CONFIG"))?;
    let mut config: Automation = serde_json::from_slice(
        &fs::read(&file).with_context(|| format!("automated installation config: {file}"))?,
    )
    .map_err(|e| anyhow!("automated installation config: {e}"))?;
    if config.agents.is_empty() {
        bail!("automated installation config requires at least one agent")
    }
    let mut seen = std::collections::HashSet::new();
    for key in &mut config.agents {
        *key = key.trim().to_lowercase();
        if !agents::KEYS.contains(&key.as_str()) {
            bail!("unknown automated installation agent: {key}")
        }
        if !seen.insert(key.clone()) {
            bail!("duplicate automated installation agent: {key}")
        }
    }
    Ok(Some(config))
}
pub fn input() -> Option<Box<dyn BufRead>> {
    if io::stdin().is_terminal() {
        Some(Box::new(io::stdin().lock()))
    } else {
        fs::File::open("/dev/tty")
            .ok()
            .map(|f| Box::new(io::BufReader::new(f)) as Box<dyn BufRead>)
    }
}
pub fn ask(reader: &mut dyn BufRead, prompt: &str) -> Option<String> {
    print!("{prompt}");
    io::stdout().flush().ok()?;
    let mut s = String::new();
    (reader.read_line(&mut s).ok()? > 0).then(|| s.trim().to_lowercase())
}
fn choose(inst: &Installer) -> Vec<String> {
    if agents::KEYS.iter().any(|k| inst.has_skills(k)) {
        return vec![];
    }
    let Some(mut input) = input() else {
        return vec![];
    };
    let saved = config::agent();
    output::section("Choose your coding agent");
    output::line("Enter a number, or press Enter to keep the default.");
    println!();
    for (i, k) in agents::KEYS.iter().enumerate() {
        println!(
            "    {}  {}{}",
            i + 1,
            agents::label(k),
            if *k == saved { " (default)" } else { "" }
        )
    }
    let all = (agents::KEYS.len() + 1).to_string();
    println!("    {all}  All agents\n");
    match ask(&mut input, "  Choice [Enter keeps the default]: ").as_deref() {
        Some(k) if k == all || k == "all" => agents::KEYS.map(String::from).to_vec(),
        Some("both") => vec!["claude".into(), "codex".into()],
        Some(k) if agents::KEYS.contains(&k) => vec![k.into()],
        Some(k) => k
            .parse::<usize>()
            .ok()
            .and_then(|i| agents::KEYS.get(i.checked_sub(1)?))
            .map(|k| vec![k.to_string()])
            .unwrap_or_default(),
        None => vec![],
    }
}
pub fn bundles(root: Option<&str>, args: &[String]) -> Result<()> {
    let cat = Catalog::new(root);
    let inst = Installer::new(&cat, None).map_err(anyhow::Error::msg)?;
    community::apply(&inst.resolve(&[]).map_err(anyhow::Error::msg)?, args)
}
fn offer_bundles(keys: &[String], cfg: Option<&Automation>) -> Result<()> {
    let selected = if let Some(c) = cfg {
        c.community_skills
    } else if let Some(mut reader) = input() {
        matches!(ask(&mut reader,&format!("Install all emilkowalski/skills, GoogleChrome/modern-web-guidance, and find-skills for {}? (recommended) [Y/n] ",keys.join(", "))).as_deref(),Some(""|"yes"|"y"))
    } else {
        false
    };
    if cfg.map_or(selected || crate::enabled("ASHLEY_INSTALL_SKILLS"), |c| {
        c.install_skills
    }) {
        crate::run_skills(
            crate::skills()
                .env("ASHLEY_INSTALL_SKILLS", "1")
                .env("ASHLEY_SKILLS_ENSURE", "1")
                .stdin(Stdio::null()),
        )
        .map_err(anyhow::Error::msg)?;
    }
    if selected {
        community::apply(
            keys,
            &community::BUNDLES
                .iter()
                .map(|b| b.0.into())
                .collect::<Vec<_>>(),
        )?
    }
    Ok(())
}
pub fn command(root: Option<&str>, name: &str, args: &[String]) -> Result<()> {
    let refresh = name == "install" && env::var("ASHLEY_UPDATE_REFRESH").as_deref() == Ok("1");
    let cfg = if name == "install" && !refresh {
        automation()?
    } else {
        None
    };
    let mut keys = Vec::new();
    let mut only = false;
    let mut check = false;
    let mut verbose = false;
    let mut legacy = None;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        let key = match arg.as_str() {
            "--skills-only" => {
                only = true;
                continue;
            }
            "--check" => {
                check = true;
                continue;
            }
            "--verbose" => {
                verbose = true;
                continue;
            }
            "--legacy-root" => {
                let msg = "--legacy-root requires a checkout path and is only supported by install";
                let p = iter
                    .next()
                    .filter(|s| !s.is_empty() && name == "install")
                    .ok_or_else(|| anyhow!(msg))?;
                let path = std::path::absolute(p)?;
                if !path.join("skills").is_dir() {
                    bail!("invalid legacy Ashley checkout: {}", path.display())
                }
                legacy = Some(path);
                continue;
            }
            "--agent" => iter
                .next()
                .ok_or_else(|| anyhow!("--agent requires a name"))?
                .as_str(),
            "-c" => "claude",
            "-o" => "codex",
            k => k
                .strip_prefix("--agent=")
                .or_else(|| k.strip_prefix("--"))
                .unwrap_or(k),
        };
        match key {
            "all" => keys.extend(agents::KEYS.map(String::from)),
            "both" => keys.extend(["claude".into(), "codex".into()]),
            k if agents::KEYS.contains(&k.trim().to_lowercase().as_str()) => {
                keys.push(k.trim().to_lowercase())
            }
            _ => bail!("unknown agent or option: {key}"),
        }
    }
    if check && name != "upgrade" {
        bail!("--check is only supported by upgrade")
    }
    if only && name != "install" {
        bail!("--skills-only is only supported by install")
    }
    if let Some(cfg) = &cfg {
        keys = cfg.agents.clone();
        only = cfg.skills_only
    }
    let cat = Catalog::new(root);
    let inst = Installer::new(&cat, legacy.as_deref()).map_err(anyhow::Error::msg)?;
    output::heading(match name {
        "uninstall" => "Uninstall",
        "upgrade" => "Upgrade",
        _ => "Install",
    });
    if name == "uninstall" {
        let counts = inst.uninstall(&keys).map_err(anyhow::Error::msg)?;
        output::success(&format!("Removed {} Ashley skill links.", counts.removed));
        return Ok(());
    }
    if keys.is_empty() {
        if name == "upgrade" {
            keys.push(config::agent())
        } else if !refresh {
            keys = choose(&inst)
        }
    }
    let keys = inst.resolve(&keys).map_err(anyhow::Error::msg)?;
    if name == "upgrade" {
        let mut failed = vec![];
        for k in &keys {
            let s = detect(k);
            output::section(agents::label(k));
            output::field("Version", &s.version);
            output::field("Source", &s.source);
            output::field(
                "Executable",
                s.path
                    .as_deref()
                    .unwrap_or(Path::new(""))
                    .to_string_lossy()
                    .as_ref(),
            );
            if !check && let Err(e) = upgrade(k, &s) {
                eprintln!("{e}");
                failed.push(k.clone())
            }
        }
        if !failed.is_empty() {
            bail!("upgrade failed for: {}", failed.join(", "))
        }
        return Ok(());
    }
    let dir = config::dir().join("logs");
    crate::platform::private_directory(&dir)?;
    let (mut log, path) = tempfile::Builder::new()
        .prefix("install-")
        .suffix(".log")
        .tempfile_in(dir)?
        .keep()?;
    let result = (|| -> Result<()> {
        if !only || refresh {
            output::section("Session backend");
            crate::subprocess::vendor(
                Command::new(env::current_exe()?).arg("__ensure-zellij"),
                None,
                Some(&log),
            )?
        }
        if !only {
            output::section("Agent setup");
            for k in &keys {
                output::line(agents::label(k));
                if agents::find(k).is_none() {
                    ensure(k, Some(&log))?
                }
                output::field("Ready", agents::label(k))
            }
        }
        output::section("Sync skills");
        if only {
            output::line("Regenerate and install for selected agents")
        }
        let counts = inst.install(&keys, &mut log).map_err(anyhow::Error::msg)?;
        if verbose {
            for l in fs::read_to_string(&path)?.lines() {
                println!("    {l}")
            }
        }
        config::save_agent(&keys[0]).map_err(anyhow::Error::msg)?;
        let n = (counts.installed + counts.skipped) / keys.len();
        for k in &keys {
            output::field(
                agents::label(k),
                &format!("{n} skills · {}", agents::skills_dir(k).display()),
            )
        }
        output::success(&format!(
            "Ready · {n} skills for {} agent{}",
            keys.len(),
            if keys.len() == 1 { "" } else { "s" }
        ));
        output::field("Next", "ash");
        if !refresh && !crate::enabled("ASHLEY_BACKGROUND_SYNC") {
            offer_bundles(&keys, cfg.as_ref())?;
            crate::shell::setup(None, &keys)?
        }
        Ok(())
    })();
    if let Err(e) = &result {
        writeln!(log, "Error: {e}")?
    }
    output::field("Full log", &path.to_string_lossy());
    println!();
    result
}
