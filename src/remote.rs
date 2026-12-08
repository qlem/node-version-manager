use crate::version;
use anyhow::{Context, Result, bail};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::Path;

const DIST_URL: &str = "https://nodejs.org/dist";

#[derive(Debug, Deserialize)]
pub struct Release {
    pub version: String,
    pub date: String,
    /// `false` or the LTS codename.
    lts: serde_json::Value,
    files: Vec<String>,
}

impl Release {
    pub fn lts(&self) -> Option<&str> {
        self.lts.as_str()
    }
}

/// Node.js platform name for the current machine.
pub fn platform() -> Result<&'static str> {
    match std::env::consts::ARCH {
        "x86_64" => Ok("linux-x64"),
        "aarch64" => Ok("linux-arm64"),
        arch => bail!("unsupported architecture: {arch}"),
    }
}

fn get(url: &str) -> Result<ureq::Body> {
    let resp = ureq::get(url)
        .header("User-Agent", concat!("nodesw/", env!("CARGO_PKG_VERSION")))
        .call()
        .with_context(|| format!("request failed: {url}"))?;
    Ok(resp.into_body())
}

/// Releases available for this platform, newest first.
pub fn fetch_releases() -> Result<Vec<Release>> {
    let json = get(&format!("{DIST_URL}/index.json"))?.read_to_string()?;
    parse_index(&json, platform()?)
}

pub fn parse_index(json: &str, platform: &str) -> Result<Vec<Release>> {
    let mut releases: Vec<Release> =
        serde_json::from_str(json).context("invalid release index")?;
    releases.retain(|r| r.files.iter().any(|f| f == platform) && version::parse(&r.version).is_some());
    releases.sort_by_key(|r| std::cmp::Reverse(version::parse(&r.version)));
    Ok(releases)
}

/// Resolve `latest`, `lts`, `lts/<name>` or a (partial) version number.
pub fn resolve<'a>(releases: &'a [Release], spec: &str) -> Option<&'a Release> {
    let spec = spec.trim().to_lowercase();
    match spec.as_str() {
        "latest" => releases.first(),
        "lts" => releases.iter().find(|r| r.lts().is_some()),
        s => match s.strip_prefix("lts/") {
            Some(name) => releases
                .iter()
                .find(|r| r.lts().is_some_and(|l| l.eq_ignore_ascii_case(name))),
            None => releases.iter().find(|r| version::matches(&r.version, s)),
        },
    }
}

/// Download the tarball of `version` to `dest`, verifying its SHA-256 checksum.
pub fn download(version: &str, dest: &Path) -> Result<()> {
    let filename = format!("node-{version}-{}.tar.xz", platform()?);
    let base = format!("{DIST_URL}/{version}");

    let shasums = get(&format!("{base}/SHASUMS256.txt"))?.read_to_string()?;
    let expected = shasums
        .lines()
        .find_map(|l| l.strip_suffix(&format!("  {filename}")))
        .with_context(|| format!("no checksum found for {filename}"))?
        .trim()
        .to_lowercase();

    let mut reader = get(&format!("{base}/{filename}"))?.into_reader();
    let mut file = File::create(dest)?;
    let actual = copy_and_hash(&mut reader, &mut file)?;
    file.sync_all()?;

    if actual != expected {
        bail!("checksum mismatch for {filename}: expected {expected}, got {actual}");
    }
    Ok(())
}

fn copy_and_hash(reader: &mut impl Read, writer: &mut impl Write) -> io::Result<String> {
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        writer.write_all(&buf[..n])?;
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const INDEX: &str = r#"[
        {"version":"v21.0.0","date":"2023-10-17","files":["linux-x64"],"lts":false},
        {"version":"v20.9.0","date":"2023-10-24","files":["linux-x64","linux-arm64"],"lts":"Iron"},
        {"version":"v20.8.1","date":"2023-10-13","files":["linux-x64"],"lts":false},
        {"version":"v18.18.2","date":"2023-10-13","files":["linux-x64"],"lts":"Hydrogen"},
        {"version":"v0.1.0","date":"2011-01-01","files":["src"],"lts":false}
    ]"#;

    #[test]
    fn index_and_resolution() {
        let r = parse_index(INDEX, "linux-x64").unwrap();
        assert_eq!(r.len(), 4);
        assert_eq!(resolve(&r, "latest").unwrap().version, "v21.0.0");
        assert_eq!(resolve(&r, "lts").unwrap().version, "v20.9.0");
        assert_eq!(resolve(&r, "lts/hydrogen").unwrap().version, "v18.18.2");
        assert_eq!(resolve(&r, "20").unwrap().version, "v20.9.0");
        assert_eq!(resolve(&r, "v20.8").unwrap().version, "v20.8.1");
        assert!(resolve(&r, "19").is_none());

        let arm = parse_index(INDEX, "linux-arm64").unwrap();
        assert_eq!(arm.len(), 1);
    }

    #[test]
    fn hashing() {
        let mut out = Vec::new();
        let h = copy_and_hash(&mut &b"abc"[..], &mut out).unwrap();
        assert_eq!(h, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(out, b"abc");
    }
}
