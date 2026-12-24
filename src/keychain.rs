use anyhow::{Context, Result};
use std::process::Command;

const SERVICE: &str = "medevl-vault";
const ACCOUNT: &str = "dek";

pub fn save_dek(dek_hex: &str) -> Result<()> {
    let _ = delete_dek();
    let status = Command::new("security")
        .args([
            "add-generic-password",
            "-s",
            SERVICE,
            "-a",
            ACCOUNT,
            "-w",
            dek_hex,
            "-U",
        ])
        .status()
        .context("failed to call macOS security")?;
    if !status.success() {
        anyhow::bail!("could not save key to macOS Keychain");
    }
    Ok(())
}

pub fn load_dek() -> Result<Option<String>> {
    let output = Command::new("security")
        .args(["find-generic-password", "-s", SERVICE, "-a", ACCOUNT, "-w"])
        .output()
        .context("failed to call macOS security")?;
    if !output.status.success() {
        return Ok(None);
    }
    let value = String::from_utf8(output.stdout)?.trim().to_string();
    if value.is_empty() {
        Ok(None)
    } else {
        Ok(Some(value))
    }
}

pub fn delete_dek() -> Result<()> {
    let _ = Command::new("security")
        .args(["delete-generic-password", "-s", SERVICE, "-a", ACCOUNT])
        .output();
    Ok(())
}
