use std::{collections::BTreeSet, fs, io, path::PathBuf};

include!(concat!(env!("OUT_DIR"), "/catalog_assets.rs"));

fn embedded(path: &str) -> Option<&'static [u8]> {
    ASSETS
        .binary_search_by_key(&path, |&(name, _)| name)
        .ok()
        .map(|index| ASSETS[index].1)
}

#[derive(Clone)]
pub struct Catalog {
    pub(super) root: Option<PathBuf>,
    overlay: Option<PathBuf>,
}

fn user_path(name: &str) -> bool {
    matches!(
        name.split('/').next(),
        Some("skills" | "components" | "res")
    )
}

pub(super) fn valid_path(name: &str) -> bool {
    !name.is_empty()
        && name.split('/').all(|s| !matches!(s, "" | "." | ".."))
        && !name.contains('\0')
        && (!cfg!(windows) || !name.contains(['\\', ':']))
}

impl Catalog {
    pub fn new(root: Option<&str>) -> Self {
        Self {
            root: root.filter(|root| !root.is_empty()).map(PathBuf::from),
            overlay: Some(crate::agents::home().join(".ashley")),
        }
    }
    fn disk(&self, name: &str) -> Option<PathBuf> {
        self.root
            .as_ref()
            .or_else(|| self.overlay.as_ref().filter(|_| user_path(name)))
            .map(|r| r.join(name))
    }
    pub fn read(&self, name: &str) -> io::Result<String> {
        if !valid_path(name) {
            return Err(io::Error::from(io::ErrorKind::InvalidInput));
        }
        if let Some(path) = self.disk(name) {
            match fs::read_to_string(path) {
                Err(e) if self.root.is_none() && e.kind() == io::ErrorKind::NotFound => {}
                result => return result,
            }
        }
        let bytes = embedded(name).ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
        String::from_utf8(bytes.to_vec()).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
    }
    fn entries(&self, name: &str) -> io::Result<Vec<(String, bool)>> {
        let mut entries = std::collections::BTreeMap::new();
        if self.root.is_none() {
            let prefix = if name == "." {
                String::new()
            } else {
                format!("{name}/")
            };
            for &(asset, _) in ASSETS {
                if let Some(suffix) = asset.strip_prefix(&prefix) {
                    let (entry, dir) = suffix
                        .split_once('/')
                        .map_or((suffix, false), |(part, _)| (part, true));
                    entries.insert(entry.to_string(), dir);
                }
            }
        }
        if let Some(path) = self.disk(name) {
            match fs::read_dir(path) {
                Ok(dir) => {
                    for e in dir {
                        let e = e?;
                        entries.insert(
                            e.file_name().to_string_lossy().into_owned(),
                            e.file_type()?.is_dir(),
                        );
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
        Ok(entries.into_iter().collect())
    }
    pub fn names(&self) -> Result<Vec<String>, String> {
        let names: Vec<_> = self
            .entries("skills")
            .map_err(|e| e.to_string())?
            .into_iter()
            .filter_map(|(s, _)| s.strip_suffix(".jsonc").map(str::to_owned))
            .collect();
        if names.is_empty() {
            Err("no skill definitions found in skills/".into())
        } else {
            Ok(names)
        }
    }
    pub fn matches(&self, pattern: &str) -> Result<Vec<String>, String> {
        if !valid_path(pattern) {
            return Ok(Vec::new());
        }
        let mut paths = BTreeSet::new();
        self.expand(".", &pattern.split('/').collect::<Vec<_>>(), &mut paths)?;
        Ok(paths.into_iter().collect())
    }
    fn expand(
        &self,
        dir: &str,
        parts: &[&str],
        matches: &mut BTreeSet<String>,
    ) -> Result<(), String> {
        let Some((&head, tail)) = parts.split_first() else {
            return Ok(());
        };
        let pattern = glob::Pattern::new(head).map_err(|e| e.to_string())?;
        if head == "**" && !tail.is_empty() {
            self.expand(dir, tail, matches)?;
        }
        for (name, is_dir) in self.entries(dir).map_err(|e| e.to_string())? {
            if !pattern.matches(&name) {
                continue;
            }
            let path = if dir == "." {
                name
            } else {
                format!("{dir}/{name}")
            };
            if tail.is_empty() {
                matches.insert(path.clone());
            }
            if is_dir {
                self.expand(&path, if head == "**" { parts } else { tail }, matches)?;
            }
        }
        Ok(())
    }
    pub(super) fn file(&self, name: &str) -> bool {
        if !valid_path(name) {
            return false;
        }
        if let Some(path) = self.disk(name)
            && let Ok(meta) = fs::metadata(path)
        {
            return meta.is_file();
        }
        self.root.is_none() && embedded(name).is_some()
    }
}
#[cfg(test)]
impl Catalog {
    pub(super) fn embedded_for_test() -> Self {
        Self {
            root: None,
            overlay: None,
        }
    }
}
