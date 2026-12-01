use crate::{VERSION, output};
use anyhow::{Result, anyhow, bail};
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};
pub fn download(url: &str, limit: u64) -> Result<Vec<u8>> {
    let response = ureq::get(url)
        .timeout(Duration::from_secs(180))
        .set("User-Agent", "Ashley binary updater")
        .call()?;
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(limit + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        bail!("download exceeds size limit")
    }
    Ok(bytes)
}
pub fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn version(s: &str) -> Result<&str> {
    let v = s.strip_prefix('v').unwrap_or(s);
    let pattern = regex::Regex::new(
        r"^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(-(alpha|beta|rc)\.(0|[1-9][0-9]*))?$",
    )?;
    if !pattern.is_match(v) {
        bail!("invalid release version: {s}")
    }
    Ok(v)
}
fn fetch(repo: &str, v: &str) -> Result<Vec<u8>> {
    let os = match env::consts::OS {
        "macos" => "darwin",
        "linux" => "linux",
        s => bail!("unsupported release platform: {s}"),
    };
    let arch = match env::consts::ARCH {
        "aarch64" => "arm64",
        "x86_64" => "amd64",
        s => bail!("unsupported release platform: {s}"),
    };
    let name = format!("ashley-{v}-{os}-{arch}.tar.gz");
    let url = format!("https://github.com/{repo}/releases/download/v{v}/{name}");
    let checksum = String::from_utf8(download(&format!("{url}.sha256"), 4096)?)?;
    let fields = checksum.split_whitespace().collect::<Vec<_>>();
    if fields.len() != 2 || fields[1] != name {
        bail!("invalid checksum manifest")
    }
    if fields[0].len() != 64 || !fields[0].bytes().all(|b| b.is_ascii_hexdigit()) {
        bail!("invalid SHA-256 checksum")
    }
    let data = download(&url, 128 << 20)?;
    extract(&data, fields[0])
}
fn extract(data: &[u8], checksum: &str) -> Result<Vec<u8>> {
    if !checksum.eq_ignore_ascii_case(&digest(data)) {
        bail!("release checksum mismatch")
    }
    let mut binary = None;
    for entry in tar::Archive::new(flate2::read::GzDecoder::new(data).take(256 << 20)).entries()? {
        let mut e = entry?;
        let path = e.path()?.into_owned();
        if path != Path::new("ash") && path != Path::new("LICENSE") {
            bail!("unexpected release member: {}", path.display())
        }
        if !e.header().entry_type().is_file() || e.size() > 128 << 20 {
            bail!("invalid release member: {}", path.display())
        }
        if path == Path::new("ash") {
            if binary.is_some() {
                bail!("duplicate executable in archive")
            }
            let mut bytes = Vec::new();
            e.read_to_end(&mut bytes)?;
            binary = Some(bytes)
        }
    }
    binary
        .filter(|b| !b.is_empty())
        .ok_or_else(|| anyhow!("release archive has no executable"))
}
fn install(path: &Path, v: &str, data: &[u8]) -> Result<()> {
    let parent = path.parent().unwrap();
    fs::create_dir_all(parent)?;
    let mut f = tempfile::NamedTempFile::new_in(parent)?;
    f.write_all(data)?;
    f.as_file().sync_all()?;
    crate::platform::make_executable(f.as_file())?;
    let temp = f.into_temp_path();
    let out = crate::subprocess::probe(
        Command::new(&temp).arg("--version"),
        Duration::from_secs(15),
    )
    .map_err(|e| anyhow!("candidate validation: {e}"))?;
    if out != format!("ashley {v}") {
        bail!("downloaded binary version mismatch: {out}")
    }
    if crate::subprocess::probe(
        Command::new(&temp).arg("__runtime"),
        Duration::from_secs(15),
    )
    .as_deref()
    .ok()
        != Some("rust")
    {
        bail!("update requires a Rust Ashley release")
    }
    temp.persist(path)?;
    Ok(())
}
pub fn command(root: Option<&str>, args: &[String]) -> Result<()> {
    output::heading("Update");
    let Some(options) = crate::flags::parse("update", args).map_err(anyhow::Error::msg)? else {
        return Ok(());
    };
    if !options.args.is_empty() {
        bail!("update does not accept positional arguments")
    }
    let branch = options.values["branch"].as_str();
    let requested = options.values["version"].as_str();
    let skip = options.values["skip-tools"] == "true";
    let check = options.values["check"] == "true";
    let dest = PathBuf::from(&options.values["install-dir"]);
    let repo = env::var("ASHLEY_REPO")
        .ok()
        .filter(|r| !r.is_empty())
        .unwrap_or_else(|| "LBYPatrick/ashley".into());
    let installed = VERSION.trim();
    let target = if let Some(root) = root {
        if !requested.is_empty() {
            bail!("choose either a development checkout or a release --version")
        }
        output::field("Checkout", root);
        output::field("Branch", branch);
        installed.into()
    } else {
        if branch != "main" {
            bail!(
                "binary releases track main; select a published prerelease with --version (branch builds require a developer checkout)"
            )
        }
        let v = if requested.is_empty() {
            let data: serde_json::Value = serde_json::from_slice(&download(
                &format!("https://api.github.com/repos/{repo}/releases/latest"),
                1 << 20,
            )?)?;
            version(data["tag_name"].as_str().unwrap_or(""))?.to_string()
        } else {
            version(requested)?.into()
        };
        output::field("Installed", installed);
        output::field("Release", &v);
        v
    };
    if check {
        return Ok(());
    }
    let dest_override = !dest.as_os_str().is_empty();
    let dest = if dest_override {
        std::path::absolute(dest.join("ash"))?
    } else {
        env::current_exe()?
    };
    if let Some(root) = root {
        if branch.is_empty() || branch.starts_with('-') {
            bail!("invalid development branch")
        }
        if !Path::new(root).join("Cargo.toml").is_file() {
            bail!("development update requires an Ashley Rust checkout")
        }
        let status = Command::new("git")
            .current_dir(root)
            .args(["status", "--porcelain"])
            .output()?;
        if !status.status.success() || !status.stdout.is_empty() {
            bail!("commit or stash checkout changes before a development update")
        }
        crate::run(Command::new("git").current_dir(root).args([
            "pull",
            "--ff-only",
            "origin",
            branch,
        ]))
        .map_err(anyhow::Error::msg)?;
        let tmp = tempfile::tempdir()?;
        crate::run(
            Command::new("cargo")
                .current_dir(root)
                .args([
                    "build",
                    "--release",
                    "--locked",
                    "--bin",
                    "ash",
                    "--target-dir",
                ])
                .arg(tmp.path()),
        )
        .map_err(anyhow::Error::msg)?;
        let v = fs::read_to_string(Path::new(root).join("VERSION"))?;
        install(
            &dest,
            version(v.trim())?,
            &fs::read(tmp.path().join("release/ash"))?,
        )?;
        output::success(&format!("Installed development build: {}", dest.display()));
        crate::run(Command::new(&dest).args(["--root", root, "generate", "--output", root]))
            .map_err(anyhow::Error::msg)?;
    } else if target != installed || dest_override {
        install(&dest, &target, &fetch(&repo, &target)?)?;
        output::success(&format!("Installed binary: {}", dest.display()))
    } else {
        output::success("Ashley is already up to date.")
    }
    let mut cmd = Command::new(&dest);
    if let Some(root) = root {
        cmd.args(["--root", root]);
    }
    crate::run(
        cmd.env("ASHLEY_UPDATE_REFRESH", "1")
            .args(["install", "--skills-only"]),
    )
    .map_err(|e| anyhow!("binary installed, but skill refresh failed: {e}"))?;
    if !skip && !crate::enabled("SKIP_TOOL") {
        let cat = crate::catalog::Catalog::new(root);
        let inst =
            crate::catalog::install::Installer::new(&cat, None).map_err(anyhow::Error::msg)?;
        crate::run(
            Command::new(dest)
                .arg("upgrade")
                .args(inst.resolve(&[]).map_err(anyhow::Error::msg)?),
        )
        .map_err(anyhow::Error::msg)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn archive(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(
            Vec::new(),
            flate2::Compression::fast(),
        ));
        for (name, bytes) in files {
            let mut header = tar::Header::new_gnu();
            header.set_size(bytes.len() as u64);
            header.set_mode(0o755);
            header.set_cksum();
            tar.append_data(&mut header, name, *bytes).unwrap()
        }
        tar.into_inner().unwrap().finish().unwrap()
    }
    #[test]
    fn verify_archive_before_extracting() {
        let good = archive(&[("LICENSE", b"license"), ("ash", b"binary")]);
        assert_eq!(extract(&good, &digest(&good)).unwrap(), b"binary");
        assert!(extract(&good, "incorrect").is_err());
        for files in [
            vec![("LICENSE", b"content".as_slice())],
            vec![("ash", b"one"), ("ash", b"two")],
            vec![("ash", b"binary"), ("extra", b"unexpected")],
        ] {
            let bad = archive(&files);
            assert!(extract(&bad, &digest(&bad)).is_err());
        }
    }
    #[cfg(unix)]
    #[test]
    fn validate_binary_before_replacing_symlink() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("ash");
        let old = temp.path().join("checkout");
        fs::write(&old, b"old file").unwrap();
        std::os::unix::fs::symlink(&old, &path).unwrap();
        let legacy = b"#!/bin/sh\necho 'ashley 2.0.0'\n";
        assert!(install(&path, "2.0.0", legacy).is_err());
        assert_eq!(fs::read_link(&path).unwrap(), old);
        let binary = br#"#!/bin/sh
case "$1" in
    --version) echo 'ashley 2.0.0' ;;
    __runtime) echo rust ;;
    *) exit 1 ;;
esac
"#;
        assert!(install(&path, "1.0.0", binary).is_err());
        assert_eq!(fs::read_link(&path).unwrap(), old);
        install(&path, "2.0.0", binary).unwrap();
        assert!(!path.is_symlink());
        assert_eq!(fs::read(path).unwrap(), binary);
        assert_eq!(fs::read(old).unwrap(), b"old file");
    }
}
