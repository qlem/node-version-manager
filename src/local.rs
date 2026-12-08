use crate::{remote, version};
use anyhow::{Context, Result, bail};
use std::fs::{self, File};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

fn versions_dir(root: &Path) -> PathBuf {
    root.join("versions")
}

fn current_link(root: &Path) -> PathBuf {
    root.join("current")
}

/// Directory to add to `PATH`.
pub fn bin_dir(root: &Path) -> PathBuf {
    current_link(root).join("bin")
}

/// Installed versions, newest first.
pub fn installed(root: &Path) -> Result<Vec<String>> {
    let entries = match fs::read_dir(versions_dir(root)) {
        Ok(e) => e,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    let mut versions = Vec::new();
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry.file_type()?.is_dir() && version::parse(&name).is_some() {
            versions.push(name);
        }
    }
    version::sort_desc(&mut versions);
    Ok(versions)
}

pub fn is_installed(root: &Path, version: &str) -> bool {
    versions_dir(root).join(version).is_dir()
}

/// Currently selected version, if any.
pub fn current(root: &Path) -> Option<String> {
    let target = fs::read_link(current_link(root)).ok()?;
    let name = target.file_name()?.to_string_lossy().into_owned();
    is_installed(root, &name).then_some(name)
}

/// Resolve a (partial) version among installed ones.
pub fn resolve_installed(root: &Path, spec: &str) -> Result<String> {
    let spec = spec.trim();
    installed(root)?
        .into_iter()
        .find(|v| version::matches(v, spec))
        .with_context(|| format!("no installed version matches '{spec}'"))
}

/// Download and install `version`. Returns `false` if it was already installed.
pub fn install(root: &Path, version: &str) -> Result<bool> {
    if is_installed(root, version) {
        return Ok(false);
    }
    fs::create_dir_all(root).with_context(|| format!("cannot create {}", root.display()))?;
    let archive = tempfile::Builder::new().prefix(".download-").tempfile_in(root)?;
    remote::download(version, archive.path())?;
    install_archive(root, version, archive.path())?;
    Ok(true)
}

/// Extract a Node.js `.tar.xz` archive as `versions/<version>`.
/// Extraction happens in a temporary directory, then is moved atomically.
pub fn install_archive(root: &Path, version: &str, archive: &Path) -> Result<()> {
    let dest = versions_dir(root).join(version);
    fs::create_dir_all(versions_dir(root))?;
    let tmp = tempfile::Builder::new().prefix(".extract-").tempdir_in(root)?;

    let xz = xz2::read::XzDecoder::new(File::open(archive)?);
    tar::Archive::new(xz)
        .unpack(tmp.path())
        .context("cannot extract archive")?;

    // Node archives contain a single top-level directory: node-vX.Y.Z-linux-x64/
    let mut entries = fs::read_dir(tmp.path())?.collect::<Result<Vec<_>, _>>()?;
    let top = match entries.as_slice() {
        [e] if e.file_type()?.is_dir() => entries.remove(0).path(),
        _ => bail!("unexpected archive layout"),
    };
    fs::rename(&top, &dest).with_context(|| format!("cannot move to {}", dest.display()))?;
    Ok(())
}

/// Remove an installed version. The selected version requires `force`.
pub fn uninstall(root: &Path, version: &str, force: bool) -> Result<()> {
    if !is_installed(root, version) {
        bail!("{version} is not installed");
    }
    if current(root).as_deref() == Some(version) {
        if !force {
            bail!("{version} is currently selected (use --force or 'nodesw unuse' first)");
        }
        unuse(root)?;
    }
    fs::remove_dir_all(versions_dir(root).join(version))?;
    Ok(())
}

/// Select `version` by atomically pointing the `current` symlink to it.
pub fn use_version(root: &Path, version: &str) -> Result<()> {
    if !is_installed(root, version) {
        bail!("{version} is not installed (run 'nodesw install {version}')");
    }
    let tmp = root.join(".current.tmp");
    match fs::remove_file(&tmp) {
        Err(e) if e.kind() != ErrorKind::NotFound => return Err(e.into()),
        _ => {}
    }
    std::os::unix::fs::symlink(Path::new("versions").join(version), &tmp)?;
    fs::rename(&tmp, current_link(root))?;
    Ok(())
}

/// Deselect the current version. Returns `false` if none was selected.
pub fn unuse(root: &Path) -> Result<bool> {
    match fs::remove_file(current_link(root)) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn fake_archive(dir: &Path, version: &str) -> PathBuf {
        let path = dir.join(format!("{version}.tar.xz"));
        let xz = xz2::write::XzEncoder::new(File::create(&path).unwrap(), 6);
        let mut tar = tar::Builder::new(xz);
        let content = b"#!/bin/sh\necho node\n";
        let mut header = tar::Header::new_gnu();
        header.set_size(content.len() as u64);
        header.set_mode(0o755);
        header.set_cksum();
        let name = format!("node-{version}-linux-x64/bin/node");
        tar.append_data(&mut header, name, &content[..]).unwrap();
        tar.into_inner().unwrap().finish().unwrap().flush().unwrap();
        path
    }

    #[test]
    fn lifecycle() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("root");
        fs::create_dir_all(&root).unwrap();

        assert!(installed(&root).unwrap().is_empty());
        assert_eq!(current(&root), None);

        for v in ["v18.0.0", "v20.1.0"] {
            install_archive(&root, v, &fake_archive(tmp.path(), v)).unwrap();
        }
        assert_eq!(installed(&root).unwrap(), ["v20.1.0", "v18.0.0"]);
        assert!(root.join("versions/v20.1.0/bin/node").is_file());
        assert_eq!(resolve_installed(&root, "18").unwrap(), "v18.0.0");
        assert!(resolve_installed(&root, "19").is_err());

        use_version(&root, "v18.0.0").unwrap();
        assert_eq!(current(&root).as_deref(), Some("v18.0.0"));
        use_version(&root, "v20.1.0").unwrap();
        assert_eq!(current(&root).as_deref(), Some("v20.1.0"));
        assert!(bin_dir(&root).join("node").is_file());
        assert!(use_version(&root, "v1.0.0").is_err());

        assert!(uninstall(&root, "v20.1.0", false).is_err());
        uninstall(&root, "v20.1.0", true).unwrap();
        assert_eq!(current(&root), None);

        use_version(&root, "v18.0.0").unwrap();
        assert!(unuse(&root).unwrap());
        assert!(!unuse(&root).unwrap());
        uninstall(&root, "v18.0.0", false).unwrap();
        assert!(installed(&root).unwrap().is_empty());

        // Temporary files are cleaned up.
        let leftovers: Vec<_> = fs::read_dir(&root).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(leftovers, ["versions"]);
    }
}
