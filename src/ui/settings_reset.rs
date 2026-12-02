use super::{
    Model,
    data::{home, save},
    settings::OPTIONS,
};
use serde_json::{Value, json};
use std::{fs, io::Write, path::PathBuf};
use tempfile::NamedTempFile;

pub(super) const DEFAULTS: [&str; 7] = [
    "claude",
    "auto",
    "blue",
    "auto",
    "standard",
    "all",
    "bottom-center",
];

struct Change {
    path: PathBuf,
    original: Option<Value>,
    value: Value,
    staged: NamedTempFile,
}

impl Change {
    fn prepare(name: &str, groups: &[usize]) -> Result<Self, String> {
        let dir = home();
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = dir.join(name);
        let original: Option<Value> = match fs::read(&path) {
            Ok(bytes) => Some(serde_json::from_slice(&bytes).map_err(|e| format!("{name}: {e}"))?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(format!("{name}: {e}")),
        };
        let mut value = original.clone().unwrap_or_else(|| json!({}));
        if !value.is_object() {
            return Err(format!("{name}: expected a JSON object"));
        }
        for &group in groups {
            value[OPTIONS[group].0] = DEFAULTS[group].into();
        }
        let mut staged = NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
        writeln!(staged, "{value:#}").map_err(|e| e.to_string())?;
        Ok(Self {
            path,
            original,
            value,
            staged,
        })
    }

    fn commit(self) -> Result<Value, String> {
        self.staged.persist(self.path).map_err(|e| e.to_string())?;
        Ok(self.value)
    }
}

impl Model {
    pub(super) fn reset_settings(&mut self, item: Option<usize>) -> Result<(), String> {
        if item.is_some_and(|i| i >= DEFAULTS.len()) {
            return Ok(());
        }
        let (theme, prefs): (Vec<_>, Vec<_>) = (0..DEFAULTS.len())
            .filter(|&i| item.is_none_or(|selected| selected == i))
            .partition(|i| matches!(i, 1 | 2));
        // Validate and stage both files before replacing either one.
        let prepare = |name, groups: &[usize]| {
            (!groups.is_empty())
                .then(|| Change::prepare(name, groups))
                .transpose()
        };
        let theme_change = prepare("theme.json", &theme)?;
        let pref_change = prepare("prefs.json", &prefs)?;
        let rollback = theme_change
            .as_ref()
            .filter(|_| pref_change.is_some())
            .map(|c| (c.path.clone(), c.original.clone()));
        let updated_theme = theme_change.map(Change::commit).transpose()?;
        if let Some(change) = pref_change {
            self.prefs = change.commit().map_err(|error| {
                if let Some((path, original)) = rollback {
                    let restored = match original {
                        Some(value) => save(&path, &value),
                        None => fs::remove_file(path).map_err(|e| e.to_string()),
                    };
                    if let Err(reason) = restored {
                        self.theme = super::data::data(&home().join("theme.json"));
                        return format!("{error}. Could not restore theme: {reason}");
                    }
                }
                error
            })?;
            if prefs.contains(&0) {
                self.agent = 0;
            }
            if prefs.contains(&5) {
                self.activity_filter = 0;
            }
            self.language = self.lang();
        }
        if let Some(theme) = updated_theme {
            self.theme = theme;
        }
        self.notify(
            if item.is_some() {
                "Item reset"
            } else {
                "All settings reset"
            },
            "",
            None,
        );
        Ok(())
    }
}
