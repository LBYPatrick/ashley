use std::{
    env,
    path::{Path, PathBuf},
};
// Keep the install menu and both terminal selectors in the same order.
macro_rules! agents {
    ($($key:literal => $label:literal),+ $(,)?) => {
        pub const AGENTS: &[(&str, &str)] = &[$(($key, $label)),+];
        pub const KEYS: [&str; AGENTS.len()] = [$($key),+];
        pub const LABELS: [&str; AGENTS.len()] = [$($label),+];
    };
}
agents! {
    "claude" => "Claude Code",
    "codex" => "OpenAI Codex",
    "grok" => "Grok Build",
    "opencode" => "OpenCode",
    "kilo" => "Kilo Code",
    "hermes" => "Hermes Agent",
    "antigravity" => "Antigravity CLI",
    "qwen" => "Qwen Code",
    "qoder" => "Qoder CLI",
}
pub fn label(key: &str) -> &'static str {
    AGENTS.iter().find(|a| a.0 == key).unwrap_or(&AGENTS[0]).1
}
pub fn home() -> PathBuf {
    env::var_os("HOME")
        .map(PathBuf::from)
        .or_else(std::env::home_dir)
        .expect("home directory")
}
pub fn skills_dir(key: &str) -> PathBuf {
    let (var, default) = match key {
        "codex" => ("CODEX_HOME", ".codex"),
        "grok" => ("GROK_HOME", ".grok"),
        "opencode" => ("OPENCODE_CONFIG_DIR", ".config/opencode"),
        "kilo" => ("", ".kilo"),
        "hermes" => ("HERMES_HOME", ".hermes"),
        "antigravity" => ("", ".gemini/antigravity-cli"),
        "qwen" => ("QWEN_HOME", ".qwen"),
        "qoder" => ("", ".qoder"),
        _ => ("CLAUDE_CONFIG_DIR", ".claude"),
    };
    let base = match env::var(var).ok().filter(|v| !v.is_empty()) {
        Some(s) if s == "~" => home(),
        Some(s) if s.starts_with("~/") => home().join(&s[2..]),
        Some(s) => s.into(),
        None if key == "opencode" => env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map_or_else(
                || home().join(default),
                |v| PathBuf::from(v).join("opencode"),
            ),
        None => home().join(default),
    };
    base.join("skills")
}
#[cfg(windows)]
pub fn executable(path: &Path) -> bool {
    path.is_file()
}
#[cfg(unix)]
pub fn executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}
pub fn find(name: &str) -> Option<PathBuf> {
    let mut paths: Vec<_> = env::split_paths(&env::var_os("PATH").unwrap_or_default()).collect();
    if KEYS.contains(&name) {
        paths.push(home().join(".local/bin"));
        match name {
            "grok" => paths.push(
                env::var_os("GROK_BIN_DIR")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| home().join(".grok/bin")),
            ),
            "opencode" => paths.push(home().join(".opencode/bin")),
            "qoder" => paths.push(home().join(".qoder/entry")),
            "qwen" => {
                if let Some(dir) = env::var_os("QWEN_INSTALL_BIN_DIR").filter(|d| !d.is_empty()) {
                    paths.push(dir.into());
                } else if let Some(root) =
                    env::var_os("QWEN_INSTALL_ROOT").filter(|d| !d.is_empty())
                {
                    paths.push(PathBuf::from(root).join("bin"));
                }
            }
            _ => (),
        }
    }
    let lookup = |program: &str| {
        paths.iter().find_map(|d| {
            let path = d.join(program);
            #[cfg(windows)]
            for ext in ["exe", "cmd", "bat", "com"] {
                let candidate = path.with_extension(ext);
                if executable(&candidate) {
                    return Some(candidate);
                }
            }
            executable(&path).then_some(path)
        })
    };
    match name {
        "antigravity" => lookup("agy"),
        // The qoder command can also start the IDE.
        "qoder" => lookup("qodercli").or_else(|| lookup("qoder")),
        _ => lookup(name),
    }
}
