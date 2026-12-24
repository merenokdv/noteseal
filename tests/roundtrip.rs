use noteseal::store;
use noteseal::sync;
use std::fs;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use tempfile::tempdir;

fn env_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

fn setup_env(home: &Path) {
    std::env::set_var("NOTESEAL_HOME", home);
    std::env::set_var("NOTESEAL_FAST_KDF", "1");
    std::env::set_var("NOTESEAL_USE_KEYCHAIN", "0");
    std::env::set_var("NOTESEAL_PASSPHRASE", "test-passphrase-1");
}

#[test]
fn encrypt_push_and_restore_without_leaking_names() {
    let _guard = env_lock().lock().unwrap();
    let root = tempdir().unwrap();
    let home = root.path().join("home");
    let vault = root.path().join("vault");
    let store_path = root.path().join("store");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(vault.join("folder")).unwrap();
    fs::write(vault.join("folder").join("secret-note.md"), b"private text").unwrap();
    fs::write(vault.join("photo.png"), b"png-bytes").unwrap();
    fs::create_dir_all(vault.join(".git")).unwrap();
    fs::write(vault.join(".git").join("config"), b"should-not-sync").unwrap();

    setup_env(&home);
    let recovery = sync::init_vault(&vault, &store_path, "test-passphrase-1").unwrap();
    assert!(recovery.starts_with("rec_"));

    let dek = sync::unlock(Some("test-passphrase-1"), None).unwrap();
    let report = sync::push(&dek).unwrap();
    assert!(report.to_string().contains("encrypted: 2"));

    let store_listing = walk_names(&store_path);
    assert!(store_listing.iter().all(|name| !name.contains("secret-note")));
    assert!(store_listing.iter().all(|name| !name.contains("photo.png")));
    store::assert_store_ciphertext_only(&store_path).unwrap();

    fs::remove_file(vault.join("folder").join("secret-note.md")).unwrap();
    fs::remove_file(vault.join("photo.png")).unwrap();

    let pull_report = sync::pull(&dek).unwrap();
    assert!(pull_report.to_string().contains("written: 2"));
    assert_eq!(
        fs::read(vault.join("folder").join("secret-note.md")).unwrap(),
        b"private text"
    );
    assert_eq!(fs::read(vault.join("photo.png")).unwrap(), b"png-bytes");
}

#[test]
fn restore_on_a_computer_without_notes() {
    let _guard = env_lock().lock().unwrap();
    let root = tempdir().unwrap();
    let first_home = root.path().join("home-a");
    let second_home = root.path().join("home-b");
    let vault_a = root.path().join("vault-a");
    let store_a = root.path().join("store-a");
    let remote = root.path().join("remote.git");
    let vault_b = root.path().join("vault-b");
    fs::create_dir_all(&first_home).unwrap();
    fs::create_dir_all(&second_home).unwrap();
    fs::create_dir_all(&vault_a).unwrap();
    fs::write(vault_a.join("hello.md"), b"dummy note").unwrap();

    setup_env(&first_home);
    sync::init_vault(&vault_a, &store_a, "test-passphrase-1").unwrap();
    let dek = sync::unlock(Some("test-passphrase-1"), None).unwrap();
    let status = std::process::Command::new("git")
        .args(["clone", "--bare"])
        .arg(&store_a)
        .arg(&remote)
        .status()
        .unwrap();
    assert!(status.success());
    sync::set_remote(remote.to_str().unwrap()).unwrap();
    sync::push(&dek).unwrap();

    setup_env(&second_home);
    let report = sync::restore_from_remote(
        remote.to_str().unwrap(),
        &vault_b,
        Some("test-passphrase-1"),
        None,
    )
    .unwrap();
    assert!(report.to_string().contains("written: 1"));
    assert_eq!(fs::read(vault_b.join("hello.md")).unwrap(), b"dummy note");
    let store_b = root.path().join("vault-b-sealed");
    let store_listing = walk_names(&store_b);
    assert!(store_listing.iter().all(|name| !name.contains("hello.md")));
}

#[test]
fn wrong_passphrase_cannot_unlock() {
    let _guard = env_lock().lock().unwrap();
    let root = tempdir().unwrap();
    let home = root.path().join("home");
    let vault = root.path().join("vault");
    let store_path = root.path().join("store");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&vault).unwrap();
    setup_env(&home);
    sync::init_vault(&vault, &store_path, "test-passphrase-1").unwrap();
    assert!(sync::unlock(Some("wrong-passphrase"), None).is_err());
}

fn walk_names(root: &Path) -> Vec<String> {
    let mut names = Vec::new();
    for entry in walkdir_light(root) {
        names.push(entry);
    }
    names
}

fn walkdir_light(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            let relative = path.strip_prefix(root).unwrap().to_string_lossy().to_string();
            if relative.starts_with(".git") {
                continue;
            }
            out.push(relative);
            if path.is_dir() {
                stack.push(path);
            }
        }
    }
    out
}
