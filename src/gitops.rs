use anyhow::{bail, Context, Result};
use std::path::Path;
use std::process::Command;

fn git(store: &Path, args: &[&str]) -> Result<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(store)
        .args(args)
        .output()
        .with_context(|| format!("failed to run git {}", args.join(" ")))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!("git {} failed: {}", args.join(" "), stderr.trim());
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

pub fn init_repo(store: &Path) -> Result<()> {
    if !store.join(".git").exists() {
        git(store, &["init", "-b", "main"])?;
    }
    let name = git(store, &["config", "--local", "user.name"]).unwrap_or_default();
    if name.is_empty() {
        git(store, &["config", "--local", "user.name", "NoteSeal"])?;
        git(
            store,
            &["config", "--local", "user.email", "noteseal@localhost"],
        )?;
    }
    Ok(())
}

pub fn add_remote(store: &Path, url: &str) -> Result<()> {
    let existing = git(store, &["remote"]).unwrap_or_default();
    if existing.lines().any(|line| line == "origin") {
        git(store, &["remote", "set-url", "origin", url])?;
    } else {
        git(store, &["remote", "add", "origin", url])?;
    }
    Ok(())
}

pub fn has_remote(store: &Path) -> bool {
    git(store, &["remote"])
        .map(|text| text.lines().any(|line| line == "origin"))
        .unwrap_or(false)
}

pub fn remote_url(store: &Path) -> Option<String> {
    git(store, &["remote", "get-url", "origin"]).ok().filter(|url| !url.is_empty())
}

pub fn commit_all(store: &Path, message: &str) -> Result<bool> {
    git(store, &["add", "-A"])?;
    let status = git(store, &["status", "--porcelain"])?;
    if status.is_empty() {
        return Ok(false);
    }
    git(store, &["commit", "-m", message])?;
    Ok(true)
}

pub fn fetch(store: &Path) -> Result<()> {
    if has_remote(store) {
        git(store, &["fetch", "origin"])?;
    }
    Ok(())
}

pub fn clone_repo(url: &str, store: &Path) -> Result<()> {
    if store.exists() {
        let mut entries = store
            .read_dir()
            .with_context(|| format!("cannot read {}", store.display()))?;
        if entries.next().is_some() {
            bail!("store path already exists: {}", store.display());
        }
        std::fs::remove_dir(store)
            .with_context(|| format!("cannot prepare {}", store.display()))?;
    }
    if let Some(parent) = store.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let output = Command::new("git")
        .args(["clone", "--", url])
        .arg(store)
        .output()
        .with_context(|| "failed to run git clone")?;
    if !output.status.success() {
        let _ = std::fs::remove_dir_all(store);
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!("git clone failed: {}", stderr.trim());
    }
    Ok(())
}

fn current_branch(store: &Path) -> String {
    git(store, &["rev-parse", "--abbrev-ref", "HEAD"])
        .ok()
        .filter(|branch| !branch.is_empty() && branch != "HEAD")
        .unwrap_or_else(|| "main".into())
}

pub fn pull_ff(store: &Path) -> Result<()> {
    if has_remote(store) {
        let branch = current_branch(store);
        git(store, &["pull", "--ff-only", "origin", &branch])?;
    }
    Ok(())
}

pub fn push(store: &Path) -> Result<()> {
    if has_remote(store) {
        let branch = current_branch(store);
        git(store, &["push", "-u", "origin", &branch])?;
    }
    Ok(())
}

pub fn is_dirty(store: &Path) -> Result<bool> {
    Ok(!git(store, &["status", "--porcelain"])?.is_empty())
}

pub fn ahead_behind(store: &Path) -> Result<(u32, u32)> {
    if !has_remote(store) {
        return Ok((0, 0));
    }
    let _ = fetch(store);
    let branch = current_branch(store);
    let range = format!("{branch}...origin/{branch}");
    let counts = git(
        store,
        &["rev-list", "--left-right", "--count", &range],
    );
    match counts {
        Ok(text) => {
            let mut parts = text.split_whitespace();
            let ahead = parts.next().unwrap_or("0").parse().unwrap_or(0);
            let behind = parts.next().unwrap_or("0").parse().unwrap_or(0);
            Ok((ahead, behind))
        }
        Err(_) => Ok((0, 0)),
    }
}
