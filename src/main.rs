use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use medevl_vault::sync;
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "medevl-vault", about = "Encrypt a local notes vault for git remotes")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Create keys and an empty encrypted git store
    Init {
        /// Local plaintext vault. Defaults to the current directory.
        #[arg(long)]
        vault: Option<PathBuf>,
        /// Encrypted git store. Defaults to a sibling folder named <vault>-encrypted.
        #[arg(long)]
        store: Option<PathBuf>,
    },
    /// Cache the data key in macOS Keychain
    Unlock {
        #[arg(long)]
        recovery: bool,
    },
    /// Remove the cached key from Keychain
    Lock,
    /// Show local and git status
    Status,
    /// Encrypt local changes, commit, and push if a remote exists
    Push,
    /// Fetch remote ciphertext and decrypt into the vault
    Pull,
    /// Point this machine at an existing encrypted store
    Attach {
        #[arg(long)]
        vault: Option<PathBuf>,
        #[arg(long)]
        store: Option<PathBuf>,
    },
    /// Point the encrypted store at a private git remote
    Remote { url: String },
    /// Change the vault passphrase
    Passwd,
}

fn main() {
    if let Err(err) = run() {
        eprintln!("error: {err:#}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Commands::Init { vault, store } => {
            let vault = match vault {
                Some(path) => path,
                None => std::env::current_dir().context("cannot read current directory")?,
            };
            let store = match store {
                Some(path) => path,
                None => default_store_path(&vault)?,
            };
            let passphrase = sync::prompt_passphrase(true)?;
            let recovery = sync::init_vault(&vault, &store, &passphrase)?;
            println!("Encrypted store created at {}", store.display());
            println!("Save this recovery key offline. It is shown only once:");
            println!("{recovery}");
            println!("Next: medevl-vault push");
        }
        Commands::Unlock { recovery } => {
            if recovery {
                let key = sync::prompt_recovery()?;
                sync::unlock(None, Some(&key))?;
            } else {
                let passphrase = sync::prompt_passphrase(false)?;
                sync::unlock(Some(&passphrase), None)?;
            }
            println!("Vault unlocked");
        }
        Commands::Lock => {
            sync::lock()?;
            println!("Vault locked");
        }
        Commands::Status => {
            println!("{}", sync::status()?);
        }
        Commands::Push => {
            let dek = unlock_interactive()?;
            println!("{}", sync::push(&dek)?);
        }
        Commands::Pull => {
            let dek = unlock_interactive()?;
            println!("{}", sync::pull(&dek)?);
        }
        Commands::Attach { vault, store } => {
            let vault = match vault {
                Some(path) => path,
                None => std::env::current_dir().context("cannot read current directory")?,
            };
            let store = match store {
                Some(path) => path,
                None => default_store_path(&vault)?,
            };
            sync::attach(&vault, &store)?;
            println!("Attached vault {} to store {}", vault.display(), store.display());
            println!("Next: medevl-vault unlock && medevl-vault pull");
        }
        Commands::Remote { url } => {
            sync::set_remote(&url)?;
            println!("Remote set to {url}");
        }
        Commands::Passwd => {
            let dek = unlock_interactive()?;
            let new_passphrase = sync::prompt_passphrase(true)?;
            sync::change_passphrase(&dek, &new_passphrase)?;
            println!("Passphrase updated");
        }
    }
    Ok(())
}

fn default_store_path(vault: &std::path::Path) -> Result<PathBuf> {
    let vault = if vault.is_absolute() {
        vault.to_path_buf()
    } else {
        std::env::current_dir()?.join(vault)
    };
    let name = vault
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("vault");
    let parent = vault
        .parent()
        .context("vault path has no parent directory")?;
    Ok(parent.join(format!("{name}-encrypted")))
}

fn unlock_interactive() -> Result<medevl_vault::crypto::SecretKey> {
    match sync::unlock(None, None) {
        Ok(dek) => Ok(dek),
        Err(_) => {
            let passphrase = sync::prompt_passphrase(false)?;
            sync::unlock(Some(&passphrase), None)
        }
    }
}
