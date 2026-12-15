mod detect;
mod parse;

use crate::{agents, setup};
use anyhow::{Context, Result, bail};
use std::{
    collections::HashSet,
    env, fs,
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
};

fn clean(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            c => normalized.push(c.as_os_str()),
        }
    }
    normalized
}
fn directory(path: &Path) -> Result<PathBuf> {
    let text = path.to_string_lossy();
    if !path.is_absolute() || text.contains(['\0', '\r', '\n', ':']) {
        bail!("invalid shell directory: {text:?}");
    }
    Ok(clean(path))
}
fn env_dir(key: &str) -> Option<PathBuf> {
    env::var_os(key)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
}
fn startup(
    home: &Path,
    shell: &str,
    login: bool,
    zsh: Option<&Path>,
    xdg: Option<&Path>,
) -> Result<Option<PathBuf>> {
    Ok(match shell {
        "zsh" => Some(zsh.unwrap_or(home).join(".zshrc")),
        "bash" if !login => Some(home.join(".bashrc")),
        "bash" => {
            let mut file = home.join(".bash_profile");
            for name in [".bash_profile", ".bash_login", ".profile"] {
                if home
                    .join(name)
                    .try_exists()
                    .context("inspect shell startup file")?
                {
                    file = home.join(name);
                    break;
                }
            }
            Some(file)
        }
        "fish" => Some(
            xdg.map(Path::to_path_buf)
                .unwrap_or_else(|| home.join(".config"))
                .join("fish/config.fish"),
        ),
        "sh" if login => Some(home.join(".profile")),
        _ => None,
    })
}

struct Settings {
    home: PathBuf,
    shell: String,
    pnpm: Option<PathBuf>,
    paths: Vec<PathBuf>,
}
fn on_path(name: &str) -> bool {
    env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .any(|dir| agents::executable(&dir.join(name)))
}
impl Settings {
    fn discover(dir: Option<&str>, keys: &[String], shell: String, home: PathBuf) -> Result<Self> {
        let default = || {
            env::current_exe()
                .ok()
                .filter(|p| p.file_name().is_some_and(|n| n == "ash"))
                .and_then(|p| p.parent().map(Path::to_path_buf))
                .unwrap_or_else(|| home.join(".local/bin"))
        };
        let install = dir
            .filter(|d| !d.is_empty())
            .map(PathBuf::from)
            .or_else(|| env_dir("ASHLEY_INSTALL_DIR"))
            .unwrap_or_else(default);
        let mut paths = vec![std::path::absolute(install)?];
        for key in keys {
            if let Some(path) = agents::find(key)
                && path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .is_some_and(|name| !on_path(name))
                && let Some(parent) = path.parent()
            {
                paths.push(parent.to_path_buf());
            }
        }
        let missing =
            |dir: &Path, name: &str| !on_path(name) && agents::executable(&dir.join(name));
        for (dir, names) in [
            (".local/bin", &["zellij", "skills", "node", "pnpm"][..]),
            (".ashley/tools/bin", &["skills"]),
            (".grok/bin", &["grok"]),
            (".opencode/bin", &["opencode"]),
            (".cargo/bin", &["zellij"]),
        ] {
            let path = home.join(dir);
            if names.iter().any(|name| missing(&path, name)) {
                paths.push(path);
            }
        }
        let pnpm_dir = env_dir("PNPM_HOME").unwrap_or_else(|| {
            if cfg!(target_os = "macos") {
                home.join("Library/pnpm")
            } else {
                env_dir("XDG_DATA_HOME")
                    .unwrap_or_else(|| home.join(".local/share"))
                    .join("pnpm")
            }
        });
        let mut pnpm = None;
        for name in ["pnpm", "node", "skills"] {
            if let Some(dir) = [pnpm_dir.join("bin"), pnpm_dir.clone()]
                .into_iter()
                .find(|dir| missing(dir, name))
            {
                paths.push(dir);
                if name == "pnpm" {
                    pnpm = Some(directory(&pnpm_dir)?);
                }
            }
        }
        let mut seen = HashSet::new();
        let mut normalized = Vec::new();
        for path in paths {
            let path = directory(&path)?;
            if seen.insert(path.clone()) {
                normalized.push(path);
            }
        }
        Ok(Self {
            home,
            shell,
            pnpm,
            paths: normalized,
        })
    }
    fn content(&self, current: &str) -> String {
        let pnpm = self.pnpm.as_deref().and_then(Path::to_str).unwrap_or("");
        let (paths, has_pnpm) =
            parse::existing(&self.home.to_string_lossy(), pnpm, &self.shell, current);
        let fish = self.shell == "fish";
        let quote = |value: &str| {
            format!(
                "'{}'",
                if fish {
                    value.replace('\\', "\\\\").replace('\'', "\\'")
                } else {
                    value.replace('\'', "'\"'\"'")
                }
            )
        };
        let mut lines = Vec::new();
        if !pnpm.is_empty() && !has_pnpm {
            let prefix = if fish {
                "set -gx PNPM_HOME "
            } else {
                "export PNPM_HOME="
            };
            lines.push(format!("{prefix}{}", quote(pnpm)));
        }
        for dir in self.paths.iter().rev().filter(|p| !paths.contains(*p)) {
            let dir = quote(&dir.to_string_lossy());
            if fish {
                lines.push(format!("fish_add_path --path --prepend {dir}"));
            } else {
                lines.push(format!("case \":${{PATH-}}:\" in\n  *:{dir}:*) ;;\n  *)\n    export PATH={dir}\"${{PATH:+:$PATH}}\"\n    ;;\nesac"));
            }
        }
        if lines.is_empty() {
            return String::new();
        }
        let prefix = if current.is_empty() || current.ends_with('\n') {
            ""
        } else {
            "\n"
        };
        format!("{prefix}# Ashley shell environment\n{}\n", lines.join("\n"))
    }
    fn apply(&self, file: &Path) -> Result<bool> {
        fs::create_dir_all(file.parent().unwrap())
            .context("create shell configuration directory")?;
        let mut options = fs::OpenOptions::new();
        options.read(true).append(true).create(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o644);
        }
        let mut file = options.open(file).context("open shell startup file")?;
        file.lock().context("lock shell startup file")?;
        let mut current = Vec::new();
        file.read_to_end(&mut current)
            .context("read shell startup file")?;
        let content = self.content(&String::from_utf8_lossy(&current));
        if content.is_empty() {
            return Ok(false);
        }
        file.write_all(content.as_bytes())
            .context("append shell startup settings")?;
        Ok(true)
    }
}
pub fn setup(dir: Option<&str>, keys: &[String]) -> Result<()> {
    if [
        "ASHLEY_AUTOMATED",
        "ASHLEY_BACKGROUND_SYNC",
        "ASHLEY_UPDATE_REFRESH",
        "ASHLEY_DEFER_SHELL_SETUP",
    ]
    .iter()
    .any(|name| matches!(env::var(name).as_deref(), Ok("1" | "true" | "yes")))
    {
        return Ok(());
    }
    let Some(mut input) = setup::input() else {
        return Ok(());
    };
    let (shell, login) = detect::detect();
    let home = directory(&agents::home()).context("check shell settings: shell home")?;
    let zsh = env_dir("ZDOTDIR")
        .as_deref()
        .map(directory)
        .transpose()
        .context("check shell settings")?;
    let xdg = env_dir("XDG_CONFIG_HOME")
        .as_deref()
        .map(directory)
        .transpose()
        .context("check shell settings")?;
    let settings =
        Settings::discover(dir, keys, shell.clone(), home).context("check shell settings")?;
    let Some(file) = startup(
        &settings.home,
        &shell,
        login,
        zsh.as_deref(),
        xdg.as_deref(),
    )
    .context("check shell settings")?
    else {
        println!(
            "Shell setup is unavailable for {shell:?}. Add the installation directory to PATH in your shell startup file."
        );
        return Ok(());
    };
    let current = match fs::read(&file) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => vec![],
        result => result.context("check shell settings: read shell startup file")?,
    };
    let content = settings.content(&String::from_utf8_lossy(&current));
    if content.is_empty() {
        return Ok(());
    }
    println!(
        "\nShell environment\nAppend these missing settings to {}:\n\n{content}",
        file.display()
    );
    if matches!(
        setup::ask(
            input.as_mut(),
            "Append missing Ashley shell settings? [y/N] "
        )
        .as_deref(),
        Some("yes" | "y")
    ) && settings.apply(&file).context("append shell settings")?
    {
        println!(
            "Appended shell settings to {}.\nStart a new shell to use these settings.",
            file.display()
        );
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn special_characters_and_repeated_setup() {
        let home = tempfile::tempdir().unwrap();
        for shell in ["bash", "zsh", "fish"] {
            let settings = Settings {
                home: home.path().to_owned(),
                shell: shell.into(),
                pnpm: Some(home.path().join("pnpm")),
                paths: vec![
                    home.path().join("a 'quoted' $dir [*] \\path"),
                    home.path().join("bin"),
                ],
            };
            let file = home.path().join(shell);
            fs::write(&file, "# original").unwrap();
            assert!(settings.apply(&file).unwrap());
            let contents = fs::read_to_string(&file).unwrap();
            assert!(contents.starts_with("# original\n"));
            assert!(!settings.apply(&file).unwrap(), "{shell}");
            assert_eq!(fs::read_to_string(file).unwrap(), contents);
        }
    }
}
