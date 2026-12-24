use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AppConfig {
    pub vault_path: PathBuf,
    pub store_path: PathBuf,
}

pub fn home_dir() -> Result<PathBuf> {
    if let Some(override_home) = crate::env::var("NOTESEAL_HOME", "MEDEVL_VAULT_HOME") {
        return Ok(PathBuf::from(override_home));
    }
    let base = dirs::data_dir().context("cannot resolve application support directory")?;
    Ok(base.join("noteseal"))
}

pub fn config_path() -> Result<PathBuf> {
    Ok(home_dir()?.join("config.toml"))
}

pub fn state_path() -> Result<PathBuf> {
    Ok(home_dir()?.join("state.json"))
}

pub fn load() -> Result<AppConfig> {
    let path = config_path()?;
    let raw = fs::read_to_string(&path)
        .with_context(|| format!("vault is not initialized, missing {}", path.display()))?;
    let cfg: AppConfig = toml::from_str(&raw).context("invalid config.toml")?;
    Ok(cfg)
}

pub fn expand_path(raw: &str) -> Result<PathBuf> {
    let raw = raw.trim();
    if raw.is_empty() {
        anyhow::bail!("path is empty");
    }
    if raw == "~" {
        return dirs::home_dir().context("cannot resolve home directory");
    }
    if let Some(rest) = raw.strip_prefix("~/").or_else(|| raw.strip_prefix("~\\")) {
        let home = dirs::home_dir().context("cannot resolve home directory")?;
        return Ok(home.join(rest));
    }
    Ok(PathBuf::from(raw))
}

pub fn save(cfg: &AppConfig) -> Result<()> {
    let dir = home_dir()?;
    fs::create_dir_all(&dir)?;
    let path = config_path()?;
    fs::write(path, toml::to_string_pretty(cfg)?)?;
    Ok(())
}

pub fn assert_paths(vault: &Path, store: &Path) -> Result<()> {
    let vault = vault
        .canonicalize()
        .with_context(|| format!("vault path not found: {}", vault.display()))?;
    if store.exists() {
        let store_canon = store.canonicalize()?;
        if vault == store_canon {
            anyhow::bail!("store path must be different from the vault path");
        }
        if store_canon.starts_with(&vault) {
            anyhow::bail!("store path must live outside the vault");
        }
        if vault.starts_with(&store_canon) {
            anyhow::bail!("vault path must live outside the encrypted store");
        }
    }
    Ok(())
}
