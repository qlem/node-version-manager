use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const ENV_DIR: &str = "NODESW_DIR";

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Config {
    pub install_dir: Option<PathBuf>,
}

pub fn config_path() -> Result<PathBuf> {
    let base = dirs::config_dir().context("cannot determine config directory")?;
    Ok(base.join("nodesw").join("config.toml"))
}

pub fn load(path: &Path) -> Result<Config> {
    match fs::read_to_string(path) {
        Ok(s) => toml::from_str(&s).with_context(|| format!("invalid config {}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
        Err(e) => Err(e).with_context(|| format!("cannot read {}", path.display())),
    }
}

pub fn save(path: &Path, config: &Config) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, toml::to_string(config)?)
        .with_context(|| format!("cannot write {}", path.display()))
}

/// Install directory: `$NODESW_DIR`, then config file, then `~/.local/share/nodesw`.
pub fn install_dir() -> Result<PathBuf> {
    if let Some(dir) = std::env::var_os(ENV_DIR).filter(|v| !v.is_empty()) {
        return Ok(expand_tilde(Path::new(&dir)));
    }
    if let Some(dir) = load(&config_path()?)?.install_dir {
        return Ok(expand_tilde(&dir));
    }
    let base = dirs::data_dir().context("cannot determine data directory")?;
    Ok(base.join("nodesw"))
}

/// Persist a new install directory and return its absolute form.
pub fn set_install_dir(dir: &Path) -> Result<PathBuf> {
    let dir = std::path::absolute(expand_tilde(dir))?;
    let path = config_path()?;
    let mut config = load(&path)?;
    config.install_dir = Some(dir.clone());
    save(&path, &config)?;
    Ok(dir)
}

pub fn expand_tilde(path: &Path) -> PathBuf {
    if let Ok(rest) = path.strip_prefix("~")
        && let Some(home) = dirs::home_dir()
    {
        return home.join(rest);
    }
    path.to_path_buf()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("sub/config.toml");
        assert!(load(&path).unwrap().install_dir.is_none());
        let config = Config { install_dir: Some("/opt/node".into()) };
        save(&path, &config).unwrap();
        assert_eq!(load(&path).unwrap().install_dir, Some(PathBuf::from("/opt/node")));
    }

    #[test]
    fn tilde() {
        let home = dirs::home_dir().unwrap();
        assert_eq!(expand_tilde(Path::new("~/x")), home.join("x"));
        assert_eq!(expand_tilde(Path::new("/a/~")), PathBuf::from("/a/~"));
    }
}
