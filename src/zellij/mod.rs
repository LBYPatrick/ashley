use crate::{agents, update};
use anyhow::{Result, bail};
use std::{
    env, fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Command,
};
pub const CONFIG: &str = include_str!("config.kdl");
pub const LAYOUT: &str = include_str!("layout.kdl");
pub fn binary() -> Option<PathBuf> {
    [".local/bin/zellij", ".cargo/bin/zellij"]
        .iter()
        .map(|d| agents::home().join(d))
        .find(|p| agents::executable(p))
        .or_else(|| agents::find("zellij"))
}
fn compatible(path: &Path) -> bool {
    crate::subprocess::probe(
        Command::new(path).arg("--version"),
        std::time::Duration::from_secs(5),
    )
    .ok()
    .and_then(|text| {
        let mut v = text.trim().strip_prefix("zellij ")?.split('.');
        Some((
            v.next()?.parse::<u32>().ok()?,
            v.next()?.parse::<u32>().ok()?,
        ))
    })
    .is_some_and(|v| v >= (0, 45))
}
fn config_path() -> PathBuf {
    let var = |k| env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(path) = var("ZELLIJ_CONFIG_FILE") {
        return path;
    }
    if let Some(path) = var("ZELLIJ_CONFIG_DIR") {
        return path.join("config.kdl");
    }
    let default = agents::home().join(".config/zellij/config.kdl");
    let preferred = var("XDG_CONFIG_HOME")
        .map(|p| p.join("zellij/config.kdl"))
        .unwrap_or_else(|| default.clone());
    let mut candidates = vec![default, preferred.clone()];
    if cfg!(target_os = "macos") {
        candidates.push(
            agents::home()
                .join("Library/Application Support/org.Zellij-Contributors.Zellij/config.kdl"),
        )
    }
    candidates.push("/etc/zellij/config.kdl".into());
    candidates
        .into_iter()
        .find(|p| p.symlink_metadata().is_ok())
        .unwrap_or(preferred)
}
fn config() -> Result<()> {
    let path = std::path::absolute(config_path())?;
    if path.symlink_metadata().is_ok() {
        return Ok(());
    }
    let dir = path.parent().unwrap();
    fs::create_dir_all(dir)?;
    let mut layout = tempfile::Builder::new()
        .prefix("ashley-layout-")
        .suffix(".kdl")
        .tempfile_in(dir)?;
    layout.write_all(LAYOUT.as_bytes())?;
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    writeln!(
        file,
        "// Ashley starter configuration. Customize freely.\n{CONFIG}\ndefault_layout {}",
        serde_json::to_string(layout.path())?
    )?;
    match file.persist_noclobber(&path) {
        Ok(_) => {
            layout.keep()?;
            println!("Created Zellij config: {}", path.display())
        }
        Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => (),
        Err(e) => return Err(e.into()),
    }
    Ok(())
}
pub fn ensure() -> Result<(), String> {
    ensure_inner().map_err(|e| e.to_string())
}
fn ensure_inner() -> Result<()> {
    if let Some(path) = binary()
        && compatible(&path)
    {
        println!("Zellij ready: {}", path.display());
        return config();
    }
    let (triple, checksum) = match (env::consts::OS, env::consts::ARCH) {
        ("macos", "aarch64") => (
            "aarch64-apple-darwin",
            "c029ba4fe1927b79ad9f0cdd59155c4dff80777863c85857d4d09b88b56f9891",
        ),
        ("macos", "x86_64") => (
            "x86_64-apple-darwin",
            "8e8bea22737d1652278c51fc5c26c7c22c9855d0ebb9634a84b8873823093114",
        ),
        ("linux", "aarch64") => (
            "aarch64-unknown-linux-musl",
            "05f0802afadd53f8db9514e7cae53c9ae8432fed1b35b8294aa816ee3044a16b",
        ),
        ("linux", "x86_64") => (
            "x86_64-unknown-linux-musl",
            "40bcc2e03f5d5ae8e054e39f676081fe12ab70871506996ba595834c3718eefc",
        ),
        _ => bail!("Zellij sessions require Linux or macOS on arm64/amd64; use WSL on Windows"),
    };
    let dir = agents::home().join(".local/bin");
    fs::create_dir_all(&dir)?;
    println!("Installing Zellij 0.45.1 to {}", dir.display());
    let data = update::download(
        &format!(
            "https://github.com/zellij-org/zellij/releases/download/v0.45.1/zellij-{triple}.tar.gz"
        ),
        100 << 20,
    )?;
    if update::digest(&data) != checksum {
        bail!("Zellij checksum mismatch")
    }
    for entry in
        tar::Archive::new(flate2::read::GzDecoder::new(&data[..]).take(256 << 20)).entries()?
    {
        let mut e = entry?;
        if e.path()?.file_name().is_none_or(|n| n != "zellij") || !e.header().entry_type().is_file()
        {
            continue;
        }
        let mut f = tempfile::NamedTempFile::new_in(&dir)?;
        std::io::copy(&mut e, &mut f)?;
        crate::platform::make_executable(f.as_file())?;
        let temp = f.into_temp_path();
        if !compatible(&temp) {
            bail!("downloaded Zellij failed version validation")
        }
        temp.persist(dir.join("zellij"))?;
        println!("Zellij installed.");
        return config();
    }
    bail!("Zellij archive has no executable")
}
