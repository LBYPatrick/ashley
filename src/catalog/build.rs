// Build the asset index from the same paths as the release package.
use std::{
    collections::BTreeSet,
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
};
fn collect(dir: &Path, out: &mut BTreeSet<PathBuf>) -> io::Result<()> {
    println!("cargo:rerun-if-changed={}", dir.display());
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if (name.starts_with('.') || name.starts_with('_'))
            && !(dir == Path::new("res/code/typescript") && name.starts_with('.'))
        {
            continue;
        }
        if entry.file_type()?.is_file() {
            out.insert(entry.path());
        } else if entry.file_type()?.is_dir() {
            collect(&entry.path(), out)?;
        }
    }
    Ok(())
}
fn main() -> io::Result<()> {
    let mut files = BTreeSet::from([PathBuf::from("VERSION"), PathBuf::from("scripts/skills.sh")]);
    for dir in ["components", "res"] {
        collect(Path::new(dir), &mut files)?;
    }
    println!("cargo:rerun-if-changed=skills");
    for entry in fs::read_dir("skills")? {
        let entry = entry?;
        if entry.file_type()?.is_file() && entry.path().extension().is_some_and(|s| s == "jsonc") {
            files.insert(entry.path());
        }
    }
    let mut index =
        fs::File::create(PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("catalog_assets.rs"))?;
    writeln!(index, "const ASSETS: &[(&str, &[u8])] = &[")?;
    let mut names = Vec::with_capacity(files.len());
    for path in files {
        let name = path
            .to_str()
            .ok_or_else(|| io::Error::other("invalid UTF-8 in bundled asset path"))?;
        names.push(name.replace(std::path::MAIN_SEPARATOR, "/"));
    }
    names.sort();
    for path in names {
        println!("cargo:rerun-if-changed={path}");
        writeln!(
            index,
            "    ({path:?},include_bytes!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/\", {path:?}))),"
        )?;
    }
    writeln!(index, "];")
}
