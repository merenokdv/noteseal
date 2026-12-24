use crate::crypto::{self, SecretKey, VaultMeta};
use crate::ignore;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Manifest {
    pub version: u32,
    pub files: BTreeMap<String, ManifestEntry>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ManifestEntry {
    pub blob: String,
    pub sha256: String,
    pub size: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SyncState {
    pub files: BTreeMap<String, String>,
}

pub fn meta_path(store: &Path) -> PathBuf {
    store.join("vault.meta")
}

pub fn manifest_path(store: &Path) -> PathBuf {
    store.join("manifest.enc")
}

pub fn objects_dir(store: &Path) -> PathBuf {
    store.join("objects")
}

pub fn blob_path(store: &Path, blob_id: &str) -> PathBuf {
    objects_dir(store).join(&blob_id[..2]).join(format!("{blob_id}.bin"))
}

pub fn write_meta(store: &Path, meta: &VaultMeta) -> Result<()> {
    fs::create_dir_all(store)?;
    fs::write(meta_path(store), serde_json::to_vec_pretty(meta)?)?;
    Ok(())
}

pub fn read_meta(store: &Path) -> Result<VaultMeta> {
    let raw = fs::read(meta_path(store)).context("vault.meta is missing; run init first")?;
    Ok(serde_json::from_slice(&raw)?)
}

pub fn write_manifest(store: &Path, dek: &SecretKey, manifest: &Manifest) -> Result<()> {
    let json = serde_json::to_vec(manifest)?;
    let blob = crypto::encrypt(&dek.0, &json, b"manifest")?;
    fs::write(manifest_path(store), blob)?;
    Ok(())
}

pub fn read_manifest(store: &Path, dek: &SecretKey) -> Result<Manifest> {
    let path = manifest_path(store);
    if !path.exists() {
        return Ok(Manifest {
            version: 1,
            files: BTreeMap::new(),
        });
    }
    let blob = fs::read(path)?;
    let json = crypto::decrypt(&dek.0, &blob, b"manifest")?;
    Ok(serde_json::from_slice(&json)?)
}

pub fn write_blob(store: &Path, dek: &SecretKey, relative: &str, plaintext: &[u8]) -> Result<String> {
    let id = crypto::blob_id(dek, relative)?;
    let path = blob_path(store, &id);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let blob = crypto::encrypt(&dek.0, plaintext, id.as_bytes())?;
    fs::write(path, blob)?;
    Ok(id)
}

pub fn read_blob(store: &Path, dek: &SecretKey, blob_id: &str) -> Result<Vec<u8>> {
    let blob = fs::read(blob_path(store, blob_id))
        .with_context(|| format!("missing encrypted object {blob_id}"))?;
    crypto::decrypt(&dek.0, &blob, blob_id.as_bytes())
}

pub fn delete_blob(store: &Path, blob_id: &str) -> Result<()> {
    let path = blob_path(store, blob_id);
    if path.exists() {
        fs::remove_file(path)?;
    }
    Ok(())
}

pub fn scan_vault(vault: &Path) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut files = BTreeMap::new();
    for entry in WalkDir::new(vault).follow_links(false) {
        let entry = entry?;
        if !entry.file_type().is_file() {
            continue;
        }
        let relative = match entry.path().strip_prefix(vault) {
            Ok(rel) => rel,
            Err(_) => continue,
        };
        let Some(normalized) = ignore::normalize_relative(relative) else {
            continue;
        };
        if ignore::should_skip(&normalized) {
            continue;
        }
        let bytes = fs::read(entry.path())
            .with_context(|| format!("cannot read vault file {}", normalized))?;
        files.insert(normalized, bytes);
    }
    Ok(files)
}

pub fn hash_vault(vault: &Path) -> Result<BTreeMap<String, String>> {
    let files = scan_vault(vault)?;
    Ok(files
        .into_iter()
        .map(|(path, bytes)| (path, crypto::sha256_hex(&bytes)))
        .collect())
}

pub fn load_state(path: &Path) -> Result<SyncState> {
    if !path.exists() {
        return Ok(SyncState::default());
    }
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

pub fn save_state(path: &Path, state: &SyncState) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, serde_json::to_vec_pretty(state)?)?;
    Ok(())
}

pub fn assert_store_ciphertext_only(store: &Path) -> Result<()> {
    if !store.exists() {
        return Ok(());
    }
    for entry in WalkDir::new(store).follow_links(false) {
        let entry = entry?;
        if !entry.file_type().is_file() {
            continue;
        }
        let relative = entry
            .path()
            .strip_prefix(store)
            .ok()
            .and_then(ignore::normalize_relative)
            .unwrap_or_default();
        if relative.starts_with(".git/") || relative == ".gitignore" || relative == "vault.meta" {
            continue;
        }
        if relative == "manifest.enc" {
            continue;
        }
        if relative.starts_with("objects/") && relative.ends_with(".bin") {
            continue;
        }
        anyhow::bail!(
            "encrypted store contains a unexpected file '{}'; refusing to continue",
            relative
        );
    }
    Ok(())
}

pub fn write_store_gitignore(store: &Path) -> Result<()> {
    fs::write(
        store.join(".gitignore"),
        "*\n!.gitignore\n!vault.meta\n!manifest.enc\n!objects/\n!objects/**\n",
    )?;
    Ok(())
}
