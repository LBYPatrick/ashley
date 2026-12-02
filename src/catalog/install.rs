use super::Catalog;
use crate::{agents, config};
use std::{
    collections::BTreeSet,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

#[cfg(unix)]
use std::os::unix::fs::{PermissionsExt, symlink};
#[cfg(windows)]
use std::os::windows::fs::symlink_dir as symlink;

fn remove_link(path: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::FileTypeExt;
        if fs::symlink_metadata(path)?.file_type().is_symlink_dir() {
            return fs::remove_dir(path);
        }
    }
    fs::remove_file(path)
}

#[derive(Default, Debug)]
pub struct Counts {
    pub installed: usize,
    pub skipped: usize,
    pub removed: usize,
}

pub struct Installer<'a> {
    catalog: &'a Catalog,
    generated: PathBuf,
    legacy: Option<PathBuf>,
}
fn entries(dir: &Path) -> io::Result<Vec<fs::DirEntry>> {
    let mut entries = match fs::read_dir(dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
        result => result?.collect::<Result<Vec<_>, _>>()?,
    };
    entries.sort_by_key(|e| e.file_name());
    Ok(entries)
}
fn absolute_target(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| {
        let mut cleaned = PathBuf::new();
        for c in path.components() {
            match c {
                std::path::Component::ParentDir => {
                    cleaned.pop();
                }
                std::path::Component::CurDir => {}
                _ => cleaned.push(c.as_os_str()),
            }
        }
        cleaned
    })
}
impl<'a> Installer<'a> {
    pub fn new(catalog: &'a Catalog, legacy: Option<&Path>) -> Result<Self, String> {
        let home = agents::home();
        Ok(Self {
            catalog,
            generated: Path::new(&home).join(".ashley/generated"),
            legacy: legacy.map(|path| absolute_target(&path.join("generated"))),
        })
    }
    fn owned(&self, path: &Path) -> bool {
        let Ok(target) = fs::read_link(path) else {
            return false;
        };
        let target = absolute_target(&path.parent().unwrap_or(Path::new(".")).join(target));
        target.starts_with(absolute_target(&self.generated))
            || self
                .legacy
                .as_ref()
                .is_some_and(|r| target != *r && target.starts_with(r))
            || target.to_string_lossy().contains("ashley/generated/")
    }
    pub fn has_skills(&self, key: &str) -> bool {
        entries(&agents::skills_dir(key))
            .unwrap_or_default()
            .iter()
            .any(|entry| self.owned(&entry.path()))
    }
    pub fn resolve(&self, keys: &[String]) -> Result<Vec<String>, String> {
        let saved = config::agent();
        let mut selected: Vec<String> = if keys.is_empty() {
            agents::KEYS
                .iter()
                .filter(|key| self.has_skills(key))
                .map(|key| key.to_string())
                .collect()
        } else {
            keys.to_vec()
        };
        if selected.is_empty() {
            selected.push(saved.clone());
        }
        let mut result = Vec::new();
        for key in selected {
            let normal = key.trim().to_ascii_lowercase();
            if !agents::KEYS.contains(&normal.as_str()) {
                return Err(format!("unknown coding agent: {key}"));
            }
            if !result.contains(&normal) {
                result.push(normal);
            }
        }
        if let Some(index) = result.iter().position(|s| s == &saved) {
            result.remove(index);
            result.insert(0, saved);
        }
        Ok(result)
    }
    fn write(
        &self,
        relative: &Path,
        data: &[u8],
        permissions: Option<fs::Permissions>,
        log: &mut dyn Write,
    ) -> io::Result<()> {
        let path = self.generated.join(relative);
        for ancestor in path.ancestors().take_while(|p| *p != self.generated) {
            if ancestor.is_symlink() {
                return Err(io::Error::other(format!(
                    "generated package path is a symlink: {}",
                    ancestor.display()
                )));
            }
        }
        let parent = path.parent().unwrap();
        fs::create_dir_all(parent)?;
        let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
        tmp.write_all(data)?;
        if let Some(permissions) = permissions {
            #[cfg(unix)]
            let permissions = fs::Permissions::from_mode(permissions.mode() & 0o777);
            tmp.as_file().set_permissions(permissions)?;
        }
        tmp.persist(&path)?;
        writeln!(log, "Generated: {}", path.display())
    }
    fn copy_package(
        &self,
        source: &Path,
        relative: &Path,
        skip_doc: bool,
        log: &mut dyn Write,
    ) -> io::Result<()> {
        for entry in entries(source)? {
            let name = entry.file_name();
            if skip_doc && name == "SKILL.md" {
                continue;
            }
            let file = entry.path();
            let dest = relative.join(name);
            let ty = entry.file_type()?;
            if ty.is_dir() {
                self.copy_package(&file, &dest, false, log)?;
            } else if ty.is_file() {
                self.write(
                    &dest,
                    &fs::read(&file)?,
                    Some(entry.metadata()?.permissions()),
                    log,
                )?;
            } else {
                return Err(io::Error::other(format!(
                    "custom package file must be regular: generated/{}",
                    dest.display()
                )));
            }
        }
        Ok(())
    }
    fn materialize(&self, log: &mut dyn Write) -> io::Result<BTreeSet<String>> {
        let packages = match &self.catalog.root {
            Some(r) => entries(&r.join("generated"))?,
            None => Vec::new(),
        };
        let names = match self.catalog.names() {
            Err(_) if !packages.is_empty() => Vec::new(),
            result => result.map_err(io::Error::other)?,
        };
        if self.generated.is_symlink() {
            return Err(io::Error::other(format!(
                "generated root is a symlink: {}",
                self.generated.display()
            )));
        }
        fs::create_dir_all(&self.generated)?;
        let mut installed = BTreeSet::new();
        for name in names {
            let doc = self
                .catalog
                .assemble(&name, None)
                .map_err(io::Error::other)?;
            let package = Path::new(&doc.output)
                .parent()
                .and_then(Path::file_name)
                .and_then(|n| n.to_str())
                .ok_or_else(|| io::Error::other(format!("invalid skill output: {}", doc.output)))?;
            self.write(
                &Path::new(package).join("SKILL.md"),
                doc.content.as_bytes(),
                None,
                log,
            )?;
            installed.insert(package.to_string());
        }
        for entry in packages {
            if !entry.file_type()?.is_dir() || !entry.path().join("SKILL.md").exists() {
                continue;
            }
            let package = entry.file_name().to_string_lossy().into_owned();
            self.copy_package(
                &entry.path(),
                Path::new(&package),
                installed.contains(&package),
                log,
            )?;
            installed.insert(package);
        }
        for entry in entries(&self.generated)? {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name == "a-claudemd" && installed.contains("a-agentsmd") {
                continue;
            }
            if entry.file_type()?.is_dir() && entry.path().join("SKILL.md").is_file() {
                installed.insert(name);
            }
        }
        Ok(installed)
    }
    pub fn install(&self, keys: &[String], log: &mut dyn Write) -> Result<Counts, String> {
        let keys = self.resolve(keys)?;
        self.install_resolved(&keys, log).map_err(|e| e.to_string())
    }
    fn install_resolved(&self, keys: &[String], log: &mut dyn Write) -> io::Result<Counts> {
        let mut counts = Counts::default();
        writeln!(log, "1. Generate skills")?;
        let names = self.materialize(log)?;
        writeln!(log, "2. Install skills")?;
        for key in keys {
            writeln!(log, "Agent: {}", agents::label(key))?;
            let dir = agents::skills_dir(key);
            fs::create_dir_all(&dir)?;
            let old = dir.join("a-claudemd");
            if names.contains("a-agentsmd") && !names.contains("a-claudemd") && self.owned(&old) {
                remove_link(&old)?;
                counts.removed += 1;
                writeln!(log, "Removed renamed skill link: {}", old.display())?;
            }
            for name in &names {
                let path = dir.join(name);
                let target = self.generated.join(name);
                match fs::symlink_metadata(&path) {
                    Ok(meta) => {
                        if path.is_symlink() && absolute_target(&path) == absolute_target(&target) {
                            counts.skipped += 1;
                            writeln!(
                                log,
                                "Verified link: {} -> {}",
                                path.display(),
                                target.display()
                            )?;
                            continue;
                        }
                        if meta.is_dir() {
                            fs::remove_dir_all(&path)?;
                        } else {
                            remove_link(&path)?;
                        }
                    }
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                    Err(e) => return Err(e),
                }
                symlink(&target, &path)?;
                counts.installed += 1;
                writeln!(log, "Installed: {} -> {}", path.display(), target.display())?;
            }
        }
        Ok(counts)
    }
    pub fn uninstall(&self, keys: &[String]) -> Result<Counts, String> {
        let mut counts = Counts::default();
        let all = agents::KEYS.map(str::to_string);
        for key in if keys.is_empty() { &all[..] } else { keys } {
            let normal = key.trim().to_ascii_lowercase();
            if !agents::KEYS.contains(&normal.as_str()) {
                return Err(format!("unknown coding agent: {key}"));
            }
            for entry in entries(&agents::skills_dir(&normal)).map_err(|e| e.to_string())? {
                let path = entry.path();
                if self.owned(&path) {
                    remove_link(&path).map_err(|e| e.to_string())?;
                    counts.removed += 1;
                }
            }
        }
        Ok(counts)
    }
}
