//! Maintain release identity across the executable, package metadata, and README.
use anyhow::{Context, Result, anyhow, bail, ensure};
use regex::Regex;
use serde_json::Value as Json;
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::ExitCode,
    sync::LazyLock,
};
use tempfile::NamedTempFile;
use toml_edit::{DocumentMut, Item, Table, value};

static VERSION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(-(alpha|beta|rc)\.(0|[1-9][0-9]*))?$",
    )
    .unwrap()
});
static BADGE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"img\.shields\.io/badge/version-[^" ]+-blue"#).unwrap());

fn valid(version: &str) -> Result<()> {
    ensure!(
        VERSION.is_match(version),
        "use X.Y.Z or X.Y.Z-alpha.N / beta.N / rc.N"
    );
    Ok(())
}
fn badge(version: &str) -> String {
    format!(
        "img.shields.io/badge/version-{}-blue",
        version.replace('-', "--")
    )
}
fn cargo_package(manifest: &mut DocumentMut) -> Result<&mut Table> {
    manifest
        .get_mut("package")
        .and_then(Item::as_table_mut)
        .context("Cargo.toml requires a package table")
}
fn local_package<'a>(lock: &'a mut DocumentMut, name: &str) -> Result<&'a mut Table> {
    let mut packages = lock
        .get_mut("package")
        .and_then(Item::as_array_of_tables_mut)
        .context("Cargo.lock requires a package list")?
        .iter_mut()
        .filter(|table| {
            table.get("name").and_then(Item::as_str) == Some(name) && !table.contains_key("source")
        });
    let package = packages
        .next()
        .with_context(|| format!("Cargo.lock is missing the local {name} package"))?;
    ensure!(
        packages.next().is_none(),
        "Cargo.lock contains more than one local {name} package"
    );
    Ok(package)
}
fn metadata(root: &Path) -> Result<(DocumentMut, DocumentMut)> {
    fn read(path: PathBuf) -> Result<DocumentMut> {
        fs::read_to_string(&path)?
            .parse()
            .with_context(|| format!("parse {}", path.display()))
    }
    Ok((
        read(root.join("Cargo.toml"))?,
        read(root.join("Cargo.lock"))?,
    ))
}
fn get_version(package: &Table) -> Result<&str> {
    package
        .get("version")
        .and_then(Item::as_str)
        .context("Cargo package requires a version string")
}
fn package_name(package: &Table) -> Result<&str> {
    package
        .get("name")
        .and_then(Item::as_str)
        .context("Cargo package requires a name")
}
struct Change {
    path: PathBuf,
    replacement: NamedTempFile,
    original: NamedTempFile,
}
fn stage(path: PathBuf, updated: &str) -> Result<Option<Change>> {
    let previous = fs::read(&path)?;
    if previous == updated.as_bytes() {
        return Ok(None);
    }
    let permissions = fs::metadata(&path)?.permissions();
    let write = |data: &[u8]| -> Result<NamedTempFile> {
        let mut file = NamedTempFile::new_in(path.parent().unwrap())?;
        file.as_file().set_permissions(permissions.clone())?;
        file.write_all(data)?;
        file.flush()?;
        Ok(file)
    };
    let replacement = write(updated.as_bytes())?;
    let original = write(&previous)?;
    Ok(Some(Change {
        path,
        replacement,
        original,
    }))
}
fn prepare(root: &Path, version: &str) -> Result<()> {
    valid(version)?;
    let readme = fs::read_to_string(root.join("README.md"))?;
    ensure!(
        BADGE.find_iter(&readme).count() == 1,
        "expected exactly one README version badge"
    );
    let readme = BADGE.replace(&readme, badge(version));
    let (mut manifest, mut lock) = metadata(root)?;
    let package = cargo_package(&mut manifest)?;
    let lock_package = local_package(&mut lock, package_name(package)?)?;
    for item in [package, lock_package] {
        get_version(item)?;
        item["version"] = value(version);
    }
    let changes = [
        ("README.md", readme.into_owned()),
        ("VERSION", format!("{version}\n")),
        ("Cargo.toml", manifest.to_string()),
        ("Cargo.lock", lock.to_string()),
    ]
    .into_iter()
    .map(|(file, content)| stage(root.join(file), &content))
    .collect::<Result<Vec<_>>>()?;
    let mut committed: Vec<(NamedTempFile, PathBuf)> = Vec::new();
    for Change {
        path,
        replacement,
        original,
    } in changes.into_iter().flatten()
    {
        if let Err(error) = replacement.persist(&path) {
            for (backup, path) in committed.into_iter().rev() {
                NamedTempFile::persist(backup, &path)
                    .with_context(|| format!("restore {}", Path::display(&path)))?;
            }
            return Err(error.into());
        }
        committed.push((original, path));
    }
    Ok(())
}
fn check(root: &Path, tag: &str) -> Result<String> {
    let version = tag
        .strip_prefix('v')
        .context("release tags must start with v")?;
    valid(version)?;
    ensure!(
        fs::read_to_string(root.join("VERSION"))?.trim() == version,
        "tag and VERSION disagree"
    );
    let readme = fs::read_to_string(root.join("README.md"))?;
    let badges: Vec<_> = BADGE.find_iter(&readme).map(|m| m.as_str()).collect();
    ensure!(
        badges == [badge(version)],
        "tag and README version badge disagree"
    );
    let (mut manifest, mut lock) = metadata(root)?;
    let package = cargo_package(&mut manifest)?;
    ensure!(
        get_version(package)? == version,
        "tag and Cargo.toml version disagree"
    );
    ensure!(
        get_version(local_package(&mut lock, package_name(package)?)?)? == version,
        "tag and Cargo.lock version disagree"
    );
    let status = fs::read(root.join("docs/migration/status.json"))?;
    let map = serde_json::from_slice::<Json>(&status)
        .ok()
        .and_then(|v| v.as_object().cloned())
        .filter(|map| !map.is_empty())
        .context("migration status must be a nonempty map of feature booleans")?;
    for (key, state) in map {
        let complete = state
            .as_bool()
            .context("migration status must contain feature booleans")?;
        ensure!(
            complete || version.contains('-'),
            "stable release requires full feature parity: {key} is pending"
        );
    }
    Ok(version.into())
}
fn run(args: &[String]) -> Result<()> {
    let [command, arg] = args else {
        bail!("usage: ash-release <prepare|check> <version-or-tag>");
    };
    let root = Path::new(".");
    match command.as_str() {
        "prepare" => prepare(root, arg),
        "check" => {
            println!("{}", check(root, arg)?);
            Ok(())
        }
        _ => Err(anyhow!("unknown release command: {command}")),
    }
}
fn main() -> ExitCode {
    match run(&env::args().skip(1).collect::<Vec<_>>()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("Release validation failed: {err:#}");
            ExitCode::FAILURE
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn tree() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        let p = root.path();
        fs::create_dir_all(p.join("docs/migration")).unwrap();
        for (name, text) in [
            ("README.md", badge("0.1.0").as_str()),
            ("VERSION", "0.1.0\n"),
            ("docs/migration/status.json", r#"{"runtime":false}"#),
            (
                "Cargo.toml",
                "[package]\nname = \"ashley\"\nversion = \"0.1.0\"\n[dependencies]\nother = \"0.1.0\"\n",
            ),
            (
                "Cargo.lock",
                "version = 4\n[[package]]\nname = \"ashley\"\nversion = \"0.1.0\"\n[[package]]\nname = \"other\"\nversion = \"0.1.0\"\nsource = \"registry+test\"\n",
            ),
        ] {
            fs::write(p.join(name), text).unwrap();
        }
        root
    }
    #[test]
    fn identity_and_release_gate() {
        let root = tree();
        let p = root.path();
        for version in ["0.1.0-alpha.1", "0.1.0-beta.1", "0.1.0-rc.1"] {
            prepare(p, version).unwrap();
            prepare(p, version).unwrap();
            assert_eq!(check(p, &format!("v{version}")).unwrap(), version);
        }
        prepare(p, "1.0.0").unwrap();
        assert!(check(p, "v1.0.0").is_err());
        fs::write(p.join("docs/migration/status.json"), r#"{"runtime":true}"#).unwrap();
        assert_eq!(check(p, "v1.0.0").unwrap(), "1.0.0");
        let mut lock: DocumentMut = fs::read_to_string(p.join("Cargo.lock"))
            .unwrap()
            .parse()
            .unwrap();
        let packages = lock["package"].as_array_of_tables_mut().unwrap();
        assert_eq!(packages.get(1).unwrap()["version"].as_str(), Some("0.1.0"));
        packages.get_mut(0).unwrap()["version"] = value("2.0.0");
        fs::write(p.join("Cargo.lock"), lock.to_string()).unwrap();
        assert!(
            check(p, "v1.0.0")
                .unwrap_err()
                .to_string()
                .contains("Cargo.lock")
        );
    }
    #[test]
    fn failed_preparation_retains_original_files() {
        let root = tree();
        let p = root.path();
        for version in ["v1.0.0", "01.0.0", "1.2", "../bad", "1.0.0-unknown.1"] {
            assert!(prepare(p, version).is_err());
        }
        fs::write(p.join("Cargo.lock"), "invalid").unwrap();
        assert!(prepare(p, "1.0.0").is_err());
        assert_eq!(fs::read_to_string(p.join("VERSION")).unwrap(), "0.1.0\n");
        assert_eq!(
            fs::read_to_string(p.join("README.md")).unwrap(),
            badge("0.1.0")
        );
    }
}
