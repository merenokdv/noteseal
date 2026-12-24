use crate::config::{self, AppConfig};
use crate::crypto::{self, SecretKey};
use crate::gitops;
use crate::keychain;
use crate::store::{self, Manifest, ManifestEntry, SyncState};
use anyhow::{anyhow, bail, Context, Result};
use chrono::Local;
use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct PushReport {
    pub encrypted: usize,
    pub unchanged: usize,
    pub committed: bool,
    pub remote_pushed: bool,
}

impl fmt::Display for PushReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "encrypted: {}\nunchanged: {}\ncommitted: {}\nremote: {}",
            self.encrypted,
            self.unchanged,
            self.committed,
            if self.remote_pushed {
                "pushed"
            } else {
                "not configured"
            }
        )
    }
}

#[derive(Clone, Debug)]
pub struct PullReport {
    pub written: usize,
    pub conflicts: usize,
    pub removed: usize,
}

impl fmt::Display for PullReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "written: {}\nconflicts: {}\nremoved: {}",
            self.written, self.conflicts, self.removed
        )
    }
}

pub fn init_vault(vault: &Path, store: &Path, passphrase: &str) -> Result<String> {
    if passphrase.len() < 12 {
        bail!("passphrase must be at least 12 characters");
    }
    config::assert_paths(vault, store)?;
    if store::meta_path(store).exists() {
        bail!("encrypted store is already initialized");
    }
    fs::create_dir_all(store)?;
    store::write_store_gitignore(store)?;
    gitops::init_repo(store)?;

    let dek = SecretKey::generate();
    let recovery = crypto::recovery_key_generate();
    let kdf = if crate::env::flag("NOTESEAL_FAST_KDF", "MEDEVL_VAULT_FAST_KDF") {
        crypto::KdfParams::fast_for_tests()
    } else {
        crypto::KdfParams::production()
    };
    let meta = crypto::new_meta(passphrase, &dek, &recovery, kdf)?;
    store::write_meta(store, &meta)?;
    store::write_manifest(store, &dek, &Manifest { version: 1, files: BTreeMap::new() })?;
    gitops::commit_all(store, "vault: initialize encrypted store")?;

    config::save(&AppConfig {
        vault_path: vault.to_path_buf(),
        store_path: store.to_path_buf(),
    })?;
    cache_dek(&dek)?;
    Ok(recovery)
}

pub fn unlock(passphrase: Option<&str>, recovery: Option<&str>) -> Result<SecretKey> {
    let cfg = config::load()?;
    unlock_store(&cfg.store_path, passphrase, recovery)
}

fn unlock_store(
    store: &Path,
    passphrase: Option<&str>,
    recovery: Option<&str>,
) -> Result<SecretKey> {
    let meta = store::read_meta(store)?;
    if let Some(recovery) = recovery.filter(|value| !value.trim().is_empty()) {
        let dek = crypto::unlock_with_recovery(&meta, recovery)?;
        cache_dek(&dek)?;
        return Ok(dek);
    }
    if let Some(passphrase) = passphrase.filter(|value| !value.trim().is_empty()) {
        let dek = crypto::unlock_with_passphrase(&meta, passphrase)?;
        cache_dek(&dek)?;
        return Ok(dek);
    }
    if !crate::env::disabled("NOTESEAL_USE_KEYCHAIN", "MEDEVL_VAULT_USE_KEYCHAIN") {
        if let Some(hex_key) = keychain::load_dek()? {
            return SecretKey::from_slice(&hex::decode(hex_key)?);
        }
    }
    bail!("vault is locked; pass a passphrase");
}

pub fn lock() -> Result<()> {
    keychain::delete_dek()
}

pub fn change_passphrase(dek: &SecretKey, new_passphrase: &str) -> Result<()> {
    if new_passphrase.len() < 12 {
        bail!("passphrase must be at least 12 characters");
    }
    let cfg = config::load()?;
    let mut meta = store::read_meta(&cfg.store_path)?;
    crypto::rewrap_passphrase(&mut meta, dek, new_passphrase)?;
    store::write_meta(&cfg.store_path, &meta)?;
    gitops::commit_all(&cfg.store_path, "vault: rotate passphrase")?;
    Ok(())
}

pub fn set_remote(url: &str) -> Result<()> {
    let cfg = config::load()?;
    gitops::add_remote(&cfg.store_path, url)?;
    Ok(())
}

pub fn restore_from_remote(
    remote: &str,
    vault: &Path,
    passphrase: Option<&str>,
    recovery: Option<&str>,
) -> Result<PullReport> {
    let remote = remote.trim();
    if remote.is_empty() {
        bail!("Вставьте ссылку на репозиторий");
    }
    if passphrase.map(str::trim).unwrap_or("").is_empty()
        && recovery.map(str::trim).unwrap_or("").is_empty()
    {
        bail!("vault is locked; pass a passphrase");
    }

    fs::create_dir_all(vault).with_context(|| format!("cannot create vault {}", vault.display()))?;
    let store = default_store_path(vault)?;
    config::assert_paths(vault, &store)?;

    if !store::meta_path(&store).exists() {
        if store.join(".git").exists() {
            bail!("this folder is not a NoteSeal store");
        }
        gitops::clone_repo(remote, &store)?;
    }

    if !store::meta_path(&store).exists() {
        let _ = fs::remove_dir_all(&store);
        bail!("remote is not a NoteSeal store");
    }

    gitops::init_repo(&store)?;
    if gitops::remote_url(&store).as_deref() != Some(remote) {
        gitops::add_remote(&store, remote)?;
    }

    let dek = unlock_store(&store, passphrase, recovery)?;
    config::save(&AppConfig {
        vault_path: vault.to_path_buf(),
        store_path: store,
    })?;
    pull(&dek)
}

pub fn attach(vault: &Path, store: &Path) -> Result<()> {
    config::assert_paths(vault, store)?;
    if !store::meta_path(store).exists() {
        bail!("encrypted store is not initialized");
    }
    config::save(&AppConfig {
        vault_path: vault.to_path_buf(),
        store_path: store.to_path_buf(),
    })?;
    Ok(())
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Dashboard {
    pub ready: bool,
    pub vault_path: Option<String>,
    pub store_path: Option<String>,
    pub remote: Option<String>,
    pub added: usize,
    pub changed: usize,
    pub deleted: usize,
    pub unlocked: bool,
}

pub fn dashboard() -> Result<Dashboard> {
    match config::load() {
        Ok(cfg) => {
            store::assert_store_ciphertext_only(&cfg.store_path)?;
            let local = store::hash_vault(&cfg.vault_path)?;
            let state = store::load_state(&config::state_path()?)?;
            let mut changed = 0usize;
            let mut added = 0usize;
            let mut deleted = 0usize;
            for (path, hash) in &local {
                match state.files.get(path) {
                    Some(old) if old == hash => {}
                    Some(_) => changed += 1,
                    None => added += 1,
                }
            }
            for path in state.files.keys() {
                if !local.contains_key(path) {
                    deleted += 1;
                }
            }
            let unlocked = if crate::env::disabled("NOTESEAL_USE_KEYCHAIN", "MEDEVL_VAULT_USE_KEYCHAIN")
            {
                false
            } else {
                keychain::load_dek()?.is_some()
            };
            Ok(Dashboard {
                ready: true,
                vault_path: Some(cfg.vault_path.display().to_string()),
                store_path: Some(cfg.store_path.display().to_string()),
                remote: gitops::remote_url(&cfg.store_path),
                added,
                changed,
                deleted,
                unlocked,
            })
        }
        Err(_) => Ok(Dashboard {
            ready: false,
            vault_path: None,
            store_path: None,
            remote: None,
            added: 0,
            changed: 0,
            deleted: 0,
            unlocked: false,
        }),
    }
}

pub fn status() -> Result<String> {
    let dash = dashboard()?;
    if !dash.ready {
        bail!("NoteSeal is not set up yet");
    }
    Ok(format!(
        "vault: {}\nstore: {}\nlocal added: {}\nlocal changed: {}\nlocal deleted: {}\nremote: {}",
        dash.vault_path.unwrap_or_default(),
        dash.store_path.unwrap_or_default(),
        dash.added,
        dash.changed,
        dash.deleted,
        dash.remote.unwrap_or_else(|| "not configured".into())
    ))
}

pub fn default_store_path(vault: &Path) -> Result<PathBuf> {
    let vault = if vault.is_absolute() {
        vault.to_path_buf()
    } else {
        std::env::current_dir()?.join(vault)
    };
    let name = vault
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("notes");
    let parent = vault
        .parent()
        .ok_or_else(|| anyhow!("vault path has no parent directory"))?;
    Ok(parent.join(format!("{name}-sealed")))
}

pub fn push(dek: &SecretKey) -> Result<PushReport> {
    let cfg = config::load()?;
    store::assert_store_ciphertext_only(&cfg.store_path)?;
    let (_, behind) = gitops::ahead_behind(&cfg.store_path)?;
    if behind > 0 {
        bail!("remote has new commits; run pull first");
    }

    let files = store::scan_vault(&cfg.vault_path)?;
    let mut manifest = store::read_manifest(&cfg.store_path, dek)?;
    let mut next_files = BTreeMap::new();
    let mut encrypted = 0usize;
    let mut unchanged = 0usize;

    for (path, bytes) in &files {
        let sha = crypto::sha256_hex(bytes);
        if let Some(existing) = manifest.files.get(path) {
            if existing.sha256 == sha && store::blob_path(&cfg.store_path, &existing.blob).exists() {
                next_files.insert(path.clone(), existing.clone());
                unchanged += 1;
                continue;
            }
        }
        let blob = store::write_blob(&cfg.store_path, dek, path, bytes)?;
        next_files.insert(
            path.clone(),
            ManifestEntry {
                blob,
                sha256: sha,
                size: bytes.len() as u64,
            },
        );
        encrypted += 1;
    }

    for (path, entry) in &manifest.files {
        if !next_files.contains_key(path) {
            store::delete_blob(&cfg.store_path, &entry.blob)?;
        }
    }

    manifest.files = next_files;
    store::write_manifest(&cfg.store_path, dek, &manifest)?;
    store::assert_store_ciphertext_only(&cfg.store_path)?;

    let committed = gitops::commit_all(&cfg.store_path, "vault: sync encrypted snapshot")?;
    gitops::push(&cfg.store_path)?;

    let mut state = SyncState::default();
    for (path, entry) in &manifest.files {
        state.files.insert(path.clone(), entry.sha256.clone());
    }
    store::save_state(&config::state_path()?, &state)?;

    Ok(PushReport {
        encrypted,
        unchanged,
        committed,
        remote_pushed: gitops::has_remote(&cfg.store_path),
    })
}

pub fn pull(dek: &SecretKey) -> Result<PullReport> {
    let cfg = config::load()?;
    gitops::pull_ff(&cfg.store_path)?;
    store::assert_store_ciphertext_only(&cfg.store_path)?;
    let manifest = store::read_manifest(&cfg.store_path, dek)?;
    let local = store::scan_vault(&cfg.vault_path)?;
    let state_path = config::state_path()?;
    let state = store::load_state(&state_path)?;
    let stamp = Local::now().format("%Y%m%d-%H%M%S").to_string();

    let mut written = 0usize;
    let mut conflicts = 0usize;
    let mut removed = 0usize;

    for (path, entry) in &manifest.files {
        let plaintext = store::read_blob(&cfg.store_path, dek, &entry.blob)?;
        let remote_sha = crypto::sha256_hex(&plaintext);
        match local.get(path) {
            None => {
                write_vault_file(&cfg.vault_path, path, &plaintext)?;
                written += 1;
            }
            Some(local_bytes) => {
                let local_sha = crypto::sha256_hex(local_bytes);
                if local_sha == remote_sha {
                    continue;
                }
                let last = state.files.get(path);
                let local_dirty = last.map(|sha| sha != &local_sha).unwrap_or(true);
                if local_dirty {
                    let conflict = conflict_path(path, stamp.as_str());
                    write_vault_file(&cfg.vault_path, &conflict, &plaintext)?;
                    conflicts += 1;
                } else {
                    write_vault_file(&cfg.vault_path, path, &plaintext)?;
                    written += 1;
                }
            }
        }
    }

    for path in local.keys() {
        if manifest.files.contains_key(path) {
            continue;
        }
        if let Some(last) = state.files.get(path) {
            let local_sha = crypto::sha256_hex(local.get(path).unwrap());
            if &local_sha == last {
                let full = cfg.vault_path.join(path);
                if full.exists() {
                    fs::remove_file(full)?;
                    removed += 1;
                }
            }
        }
    }

    let mut new_state = SyncState::default();
    for (path, entry) in &manifest.files {
        new_state.files.insert(path.clone(), entry.sha256.clone());
    }
    store::save_state(&state_path, &new_state)?;

    Ok(PullReport {
        written,
        conflicts,
        removed,
    })
}

fn cache_dek(dek: &SecretKey) -> Result<()> {
    if crate::env::disabled("NOTESEAL_USE_KEYCHAIN", "MEDEVL_VAULT_USE_KEYCHAIN") {
        return Ok(());
    }
    let _ = keychain::save_dek(&hex::encode(dek.0));
    Ok(())
}

fn write_vault_file(vault: &Path, relative: &str, bytes: &[u8]) -> Result<()> {
    let path = safe_join(vault, relative)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, bytes)?;
    Ok(())
}

fn safe_join(vault: &Path, relative: &str) -> Result<PathBuf> {
    if relative.contains("..") {
        bail!("refusing path with ..");
    }
    Ok(vault.join(relative))
}

fn conflict_path(relative: &str, stamp: &str) -> String {
    let path = Path::new(relative);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("file");
    let ext = path.extension().and_then(|s| s.to_str());
    let parent = path.parent().and_then(|p| p.to_str()).unwrap_or("");
    let name = match ext {
        Some(ext) => format!("{stem}.remote-conflict-{stamp}.{ext}"),
        None => format!("{stem}.remote-conflict-{stamp}"),
    };
    if parent.is_empty() {
        name
    } else {
        format!("{parent}/{name}")
    }
}

pub fn prompt_passphrase(confirm: bool) -> Result<String> {
    if let Some(value) = crate::env::var("NOTESEAL_PASSPHRASE", "MEDEVL_VAULT_PASSPHRASE") {
        return Ok(value);
    }
    let first = rpassword::prompt_password("Секретная фраза: ")?;
    if confirm {
        let second = rpassword::prompt_password("Повторите секретную фразу: ")?;
        if first != second {
            bail!("passphrases do not match");
        }
    }
    Ok(first)
}

pub fn prompt_recovery() -> Result<String> {
    if let Some(value) = crate::env::var("NOTESEAL_RECOVERY", "MEDEVL_VAULT_RECOVERY") {
        return Ok(value);
    }
    Ok(rpassword::prompt_password("Запасной ключ: ")?)
}
