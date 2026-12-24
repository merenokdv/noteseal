use anyhow::Result;
use keyring::error::Error as KeyringError;
use keyring::Entry;

const SERVICE: &str = "noteseal";
const ACCOUNT: &str = "dek";

fn entry() -> Result<Entry> {
    Ok(Entry::new(SERVICE, ACCOUNT)?)
}

pub fn save_dek(dek_hex: &str) -> Result<()> {
    let _ = delete_dek();
    entry()?.set_password(dek_hex)?;
    Ok(())
}

pub fn load_dek() -> Result<Option<String>> {
    match entry()?.get_password() {
        Ok(value) if !value.is_empty() => Ok(Some(value)),
        Ok(_) | Err(KeyringError::NoEntry) => Ok(None),
        Err(_) => Ok(None),
    }
}

pub fn delete_dek() -> Result<()> {
    match entry()?.delete_credential() {
        Ok(()) | Err(KeyringError::NoEntry) => Ok(()),
        Err(_) => Ok(()),
    }
}
