use crate::{agents, config};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    process::Stdio,
};
pub const BUNDLES: [(&str, &str, &str, &str); 3] = [
    ("emil", "Emil Kowalski", "emilkowalski/skills", "*"),
    (
        "modern-web",
        "Modern Web Guidance",
        "GoogleChrome/modern-web-guidance",
        "*",
    ),
    (
        "find-skills",
        "Find Skills",
        "vercel-labs/skills",
        "find-skills",
    ),
];
#[derive(Default, Deserialize, Serialize)]
struct Record {
    skills: Vec<String>,
    agent_directories: Vec<PathBuf>,
}
impl Record {
    fn read(dir: &Path) -> Result<Option<Self>> {
        match dir.symlink_metadata() {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Ok(info) if !info.is_dir() => {
                bail!("bundle path is not a directory: {}", dir.display())
            }
            Err(e) => return Err(e.into()),
            _ => (),
        }
        let r: Self = serde_json::from_slice(&fs::read(dir.join("bundle.json"))?)?;
        if r.skills.is_empty() || r.agent_directories.is_empty() {
            bail!("empty community bundle record")
        }
        if r.skills
            .iter()
            .any(|n| Path::new(n).file_name().is_none_or(|f| f != n.as_str()))
        {
            bail!("invalid skill name in community bundle record")
        }
        if r.agent_directories.iter().any(|p| !p.is_absolute()) {
            bail!("invalid agent directory in community bundle record")
        }
        Ok(Some(r))
    }
    fn save(&self, dir: &Path) -> Result<()> {
        let mut f = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer(&mut f, self)?;
        writeln!(f)?;
        f.persist(dir.join("bundle.json"))?;
        Ok(())
    }
    fn links(&self, dir: &Path, install: bool) -> Result<()> {
        for d in &self.agent_directories {
            if install {
                fs::create_dir_all(d)?
            }
            for name in &self.skills {
                let path = d.join(name);
                let target = dir.join(".agents/skills").join(name);
                if !install {
                    if fs::read_link(&path).is_ok_and(|v| v == target) {
                        fs::remove_file(path)?
                    }
                    continue;
                }
                if !target.join("SKILL.md").is_file() {
                    bail!("read installed skill: {}", target.display())
                }
                match crate::platform::symlink_dir(&target, &path) {
                    Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                        if !path.join("SKILL.md").is_file() {
                            bail!("another file blocks installation at {}", path.display())
                        }
                        if !fs::read_link(&path).is_ok_and(|p| p == target) {
                            println!("Keeping existing skill at {}.", path.display())
                        }
                    }
                    r => r?,
                }
            }
        }
        Ok(())
    }
}
pub fn apply(keys: &[String], desired: &[String]) -> Result<()> {
    let mut selected = HashSet::new();
    for id in desired {
        if !BUNDLES.iter().any(|b| b.0 == id) || !selected.insert(id.as_str()) {
            bail!("unknown or duplicate community bundle: {id}")
        }
    }
    let base = config::dir().join("community");
    crate::platform::private_directory(&base)?;
    let lock = crate::platform::private_options()
        .read(true)
        .create(true)
        .truncate(false)
        .open(base.join(".lock"))?;
    lock.try_lock()
        .context("lock community bundle operations")?;
    for (id, label, _, _) in BUNDLES {
        let dir = base.join(id);
        if !selected.contains(id)
            && let Some(rec) = Record::read(&dir)?
        {
            println!("Removing {label}…");
            rec.links(&dir, false)?;
            fs::remove_dir_all(dir)?
        }
    }
    for (id, label, source, skill) in BUNDLES {
        if !selected.contains(id) {
            continue;
        }
        let dir = base.join(id);
        let old = Record::read(&dir)?;
        let mut targets = old
            .as_ref()
            .map(|r| r.agent_directories.clone())
            .unwrap_or_default();
        for k in keys {
            let path = std::path::absolute(agents::skills_dir(k))?;
            if !targets.contains(&path) {
                targets.push(path)
            }
        }
        let names = old.as_ref().map(|r| r.skills.clone()).unwrap_or_default();
        let mut r = Record {
            skills: names,
            agent_directories: targets,
        };
        if r.skills.is_empty()
            || r.skills.iter().any(|n| {
                !dir.join(".agents/skills")
                    .join(n)
                    .join("SKILL.md")
                    .is_file()
            })
        {
            println!("Installing {label}…");
            let stage = tempfile::tempdir_in(&base)?;
            crate::run_skills(
                crate::skills()
                    .envs([
                        ("ASHLEY_INSTALL_SKILLS", "1"),
                        ("ASHLEY_AUTOMATED", "1"),
                        ("CI", "1"),
                        ("GIT_TERMINAL_PROMPT", "0"),
                    ])
                    .env("ASHLEY_SKILLS_STAGE", stage.path())
                    .stdin(Stdio::null())
                    .args([
                        "add", source, "--global", "--yes", "--skill", skill, "--agent",
                    ])
                    .args(keys.iter().map(|k| match k.as_str() {
                        "claude" => "claude-code",
                        "hermes" => "hermes-agent",
                        "antigravity" => "antigravity-cli",
                        "qwen" => "qwen-code",
                        key => key,
                    })),
            )
            .map_err(anyhow::Error::msg)?;
            r.skills.clear();
            for entry in
                fs::read_dir(stage.path().join(".agents/skills")).context("read staged skills")?
            {
                let e = entry?;
                if e.file_type()?.is_dir() && e.path().join("SKILL.md").is_file() {
                    r.skills.push(e.file_name().to_string_lossy().into_owned())
                }
            }
            if r.skills.is_empty() {
                bail!("no skills were installed")
            }
            r.skills.sort();
            r.save(stage.path())?;
            if let Some(old) = old {
                old.links(&dir, false)?;
                fs::remove_dir_all(&dir)?
            }
            fs::rename(stage.path(), &dir)?;
        } else {
            r.save(&dir)?
        }
        r.links(&dir, true)?;
    }
    Ok(())
}

pub fn installed() -> Result<[bool; 3]> {
    let mut result = [false; 3];
    for (i, b) in BUNDLES.iter().enumerate() {
        let dir = config::dir().join("community").join(b.0);
        if let Some(record) = Record::read(&dir)? {
            result[i] = record.skills.iter().all(|n| {
                dir.join(".agents/skills")
                    .join(n)
                    .join("SKILL.md")
                    .is_file()
                    && record
                        .agent_directories
                        .iter()
                        .all(|d| d.join(n).join("SKILL.md").is_file())
            });
        }
    }
    Ok(result)
}
