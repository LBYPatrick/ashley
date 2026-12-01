use std::{
    env,
    path::{Path, PathBuf},
};
pub const KEYS: [&str; 5] = ["claude", "codex", "grok", "opencode", "kilo"];
pub fn label(key: &str) -> &'static str {
    match key {
        "codex" => "OpenAI Codex",
        "grok" => "Grok Build",
        "opencode" => "OpenCode",
        "kilo" => "Kilo Code",
        _ => "Claude Code",
    }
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
            _ => (),
        }
    }
    paths.into_iter().find_map(|d| {
        let path = d.join(name);
        #[cfg(windows)]
        for ext in ["exe", "cmd", "bat", "com"] {
            let candidate = path.with_extension(ext);
            if executable(&candidate) {
                return Some(candidate);
            }
        }
        executable(&path).then_some(path)
    })
}
