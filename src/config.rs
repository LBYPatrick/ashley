use crate::{agents, output, setup};
use serde_json::{Value, json};
use std::{fs, io::Write, path::PathBuf, process::Command};
pub fn dir() -> PathBuf {
    agents::home().join(".ashley")
}
pub fn ensure_dir() -> Result<(), String> {
    crate::platform::private_directory(&dir()).map_err(|e| e.to_string())
}
pub fn load() -> Value {
    fs::read(dir().join("config.yaml"))
        .ok()
        .and_then(|d| serde_yaml::from_slice(&d).ok())
        .unwrap_or_else(|| json!({}))
}
pub fn prefs() -> Value {
    fs::read(dir().join("prefs.json"))
        .ok()
        .and_then(|d| serde_json::from_slice::<Value>(&d).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}))
}
pub fn agent() -> String {
    prefs()["agent"]
        .as_str()
        .map(|s| s.trim().to_lowercase())
        .filter(|s| agents::KEYS.contains(&s.as_str()))
        .unwrap_or_else(|| "claude".into())
}
pub fn save_agent(key: &str) -> Result<(), String> {
    let normalized = key.trim().to_lowercase();
    if !agents::KEYS.contains(&normalized.as_str()) {
        return Err(format!("unknown coding agent: {key}"));
    }
    ensure_dir()?;
    let mut data = prefs();
    data["agent"] = normalized.into();
    let mut f = tempfile::NamedTempFile::new_in(dir()).map_err(|e| e.to_string())?;
    writeln!(f, "{data:#}").map_err(|e| e.to_string())?;
    f.persist(dir().join("prefs.json"))
        .map_err(|e| e.to_string())?;
    Ok(())
}
pub fn command(name: &str, args: &[String]) -> Result<(), String> {
    if name == "config" {
        output::heading("Configuration");
        if !args.is_empty() {
            return Err("config does not accept arguments".into());
        }
        ensure_dir()?;
        let path = dir().join("config.yaml");
        match crate::platform::private_options()
            .create_new(true)
            .open(&path)
        {
            Ok(mut f) => f
                .write_all(include_bytes!("../internal/config/default.yaml"))
                .map_err(|e| e.to_string())?,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                if !path.is_file() {
                    return Err(format!("configuration is not a file: {}", path.display()));
                }
            }
            Err(e) => return Err(e.to_string()),
        }
        output::field("Config", &path.to_string_lossy());
        if let Ok(editor) = std::env::var("EDITOR")
            && !editor.is_empty()
        {
            return crate::run(
                Command::new("/bin/sh")
                    .args(["-c", &format!("exec {editor} \"$1\""), "ash-editor"])
                    .arg(path),
            );
        }
        output::line("Set EDITOR to open this file from ash config.");
        return Ok(());
    }
    output::heading("Coding agent");
    match args {
        [] => {
            let key = agent();
            let s = setup::detect(&key);
            output::field("Default", &format!("{} ({key})", agents::label(&key)));
            output::field("Version", &s.version);
            output::field("Source", &s.source);
            output::field(
                "Executable",
                &s.path.map_or_else(
                    || format!("Not installed · ash install --{key}"),
                    |p| p.display().to_string(),
                ),
            );
            output::field("Skills", &agents::skills_dir(&key).display().to_string());
            output::field("Available", &agents::KEYS.join(", "));
        }
        [key] => {
            save_agent(key)?;
            output::success(&format!("Default agent: {}", agents::label(&agent())));
        }
        _ => return Err("agent accepts one name".into()),
    }
    Ok(())
}
