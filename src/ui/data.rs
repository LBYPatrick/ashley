use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
};
pub const AGENTS: [(&str, &str); 5] = [
    ("claude", "Claude Code"),
    ("codex", "OpenAI Codex"),
    ("grok", "Grok Build"),
    ("opencode", "OpenCode"),
    ("kilo", "Kilo Code"),
];
pub fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".ashley")
}
pub fn data(path: &Path) -> Value {
    fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_else(|| json!({}))
}
pub fn save(path: &Path, v: &Value) -> Result<(), String> {
    let dir = path.parent().ok_or("Missing parent directory")?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    serde_json::to_writer_pretty(&mut tmp, v).map_err(|e| e.to_string())?;
    writeln!(tmp).map_err(|e| e.to_string())?;
    tmp.persist(path).map_err(|e| e.to_string())?;
    Ok(())
}
pub fn ash(root: Option<&str>) -> Result<Command, String> {
    let mut cmd = Command::new(std::env::current_exe().map_err(|e| e.to_string())?);
    if let Some(r) = root {
        cmd.args(["--root", r]);
    }
    Ok(cmd)
}
pub fn output(root: Option<&str>, args: &[&str]) -> Result<String, String> {
    let o = ash(root)?.args(args).output().map_err(|e| e.to_string())?;
    if o.status.success() {
        Ok(String::from_utf8_lossy(&o.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&o.stderr).trim().to_string())
    }
}
pub fn title(v: &Value) -> &str {
    ["name", "question", "skill"]
        .into_iter()
        .filter_map(|k| v[k].as_str())
        .find(|s| !s.trim().is_empty())
        .unwrap_or("")
}
pub fn label(v: &Value) -> &str {
    let key = v["agent"]
        .as_str()
        .or_else(|| v["agent_type"].as_str())
        .unwrap_or("claude");
    AGENTS.iter().find(|a| a.0 == key).unwrap_or(&AGENTS[0]).1
}
pub fn nav_title(s: &str) -> &str {
    match s {
        "compose" => "New run",
        "skills.sh" => "Library",
        "community" => "Community bundle",
        "hub" => "Home",
        "vibe" => "Choose a skill",
        "activity" | "sessions" => "Activity",
        "history" => "Activity · History",
        "stats" => "Usage",
        "create" => "Create skill",
        "create-preview" => "Skill preview",
        "settings" => "Settings",
        "sync" => "Sync",
        "log" => "Session log",
        "help" => "Keyboard shortcuts",
        "about" => "About Ashley",
        _ => s,
    }
}
pub const HOME: [(&str, &str, &str); 8] = [
    (
        "compose",
        "New run",
        "Describe a task. Add a skill if useful.",
    ),
    (
        "activity",
        "Activity",
        "Open running and finished sessions.",
    ),
    (
        "sync",
        "Sync skills",
        "Install your skills for detected agents.",
    ),
    (
        "create",
        "Create a skill",
        "Turn a workflow into a reusable skill.",
    ),
    ("stats", "Usage", "Review your skills and agent usage."),
    (
        "settings",
        "Settings",
        "Choose your default agent and appearance.",
    ),
    (
        "skills.sh",
        "Skill library",
        "Discover and manage community skills.",
    ),
    (
        "about",
        "About Ashley",
        "Read the version, project, and license information.",
    ),
];
pub const NAV: [(&str, &str); 5] = [
    ("hub", "Home"),
    ("compose", "New run"),
    ("activity", "Activity"),
    ("skills.sh", "Library"),
    ("settings", "Settings"),
];
pub const PERMISSIONS: [(&str, &str, &str); 4] = [
    (
        "--normal",
        "Ask first",
        "Use the agent's standard approval prompts.",
    ),
    (
        "--dangerously-skip-permissions",
        "Full access",
        "Skip approval prompts and allow unrestricted access.",
    ),
    (
        "--auto",
        "Auto edits",
        "Use the agent's automatic edit approval mode.",
    ),
    (
        "--away-from-keyboard",
        "Autonomous",
        "Work without input, with unrestricted access.",
    ),
];
pub const LIBRARY: [(&str, &str, &str); 10] = [
    (
        "Your skills",
        "Browse your Ashley skills, inspect a workflow, and use it in a new conversation.",
        "browse",
    ),
    (
        "Create a skill",
        "Build a reusable workflow with the guided skill creator.",
        "create",
    ),
    (
        "Sync skills",
        "Generate and install Ashley skills for your detected coding agents.",
        "sync",
    ),
    (
        "Find skills",
        "Search the Skills directory. Enter an optional search term below, or open the native browser.",
        "find",
    ),
    (
        "Add skills",
        "Install globally from a repository or URL. Enter a source below; the native installer lets you choose skills and agents.",
        "add",
    ),
    (
        "Installed skills",
        "List globally installed skills and their agents.",
        "list",
    ),
    (
        "Remove skills",
        "Choose globally installed skills to remove. The native CLI asks for confirmation.",
        "remove",
    ),
    (
        "Check updates",
        "Check installed skills for available updates.",
        "check",
    ),
    (
        "Update skills",
        "Update installed skills using the native CLI.",
        "update",
    ),
    (
        "Community bundle",
        "Choose which community bundles Ashley installs and manages.",
        "bundle",
    ),
];
pub const PALETTE: [(&str, &str); 16] = [
    ("New run", "Write a task and choose an agent"),
    (
        "About Ashley",
        "Read the version, project, and MIT license information",
    ),
    ("Home", "Start or continue work"),
    (
        "Activity",
        "Find running and finished sessions and their logs",
    ),
    (
        "Library",
        "Browse, create, sync, and manage skills.sh community skills",
    ),
    ("Choose a skill", "Browse skills and start a run"),
    (
        "Sync",
        "Generate skills and install them for detected agents",
    ),
    ("Create", "Create a custom skill"),
    ("Usage", "Explore skill and agent analytics"),
    (
        "Settings",
        "Change your default agent, theme, and appearance",
    ),
    ("Keys", "Show all keyboard shortcuts"),
    ("Maximize", "Expand the current list"),
    ("Screenshot", "Save this screen as an SVG"),
    ("Quit", "Exit Ashley"),
    (
        "Kill all sessions",
        "Stop all Ashley sessions and keep their logs",
    ),
    (
        "Clean finished sessions",
        "Remove finished session records and keep their logs",
    ),
];
