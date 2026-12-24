use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use noteseal::sync;
use noteseal::ui;
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "noteseal", about = "Спрятать заметки перед отправкой в git")]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Открыть понятное окно NoteSeal
    App,
    /// Создать ключи и пустое закрытое хранилище
    Init {
        #[arg(long)]
        vault: Option<PathBuf>,
        #[arg(long)]
        store: Option<PathBuf>,
    },
    Unlock {
        #[arg(long)]
        recovery: bool,
    },
    Lock,
    Status,
    Push,
    Pull,
    Attach {
        #[arg(long)]
        vault: Option<PathBuf>,
        #[arg(long)]
        store: Option<PathBuf>,
    },
    /// Скачать закрытую копию и вернуть заметки на новый компьютер
    Restore {
        #[arg(long)]
        url: String,
        #[arg(long)]
        vault: PathBuf,
    },
    Remote { url: String },
    Passwd,
}

fn main() {
    if let Err(err) = run() {
        eprintln!("Ошибка: {err:#}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let cli = Cli::parse();
    match cli.command.unwrap_or(Commands::App) {
        Commands::App => ui::launch(),
        Commands::Init { vault, store } => {
            let vault = match vault {
                Some(path) => path,
                None => std::env::current_dir().context("не могу прочитать текущую папку")?,
            };
            let store = match store {
                Some(path) => path,
                None => sync::default_store_path(&vault)?,
            };
            let passphrase = sync::prompt_passphrase(true)?;
            let recovery = sync::init_vault(&vault, &store, &passphrase)?;
            println!("Закрытая папка создана: {}", store.display());
            println!("Запасной ключ показывается один раз. Сохраните его:");
            println!("{recovery}");
            println!("Дальше: noteseal push");
            Ok(())
        }
        Commands::Unlock { recovery } => {
            if recovery {
                let key = sync::prompt_recovery()?;
                sync::unlock(None, Some(&key))?;
            } else {
                let passphrase = sync::prompt_passphrase(false)?;
                sync::unlock(Some(&passphrase), None)?;
            }
            println!("NoteSeal открыт");
            Ok(())
        }
        Commands::Lock => {
            sync::lock()?;
            println!("Фраза забыта на этом компьютере");
            Ok(())
        }
        Commands::Status => {
            println!("{}", sync::status()?);
            Ok(())
        }
        Commands::Push => {
            let dek = unlock_interactive()?;
            println!("{}", sync::push(&dek)?);
            Ok(())
        }
        Commands::Pull => {
            let dek = unlock_interactive()?;
            println!("{}", sync::pull(&dek)?);
            Ok(())
        }
        Commands::Restore { url, vault } => {
            let vault = noteseal::config::expand_path(&vault.display().to_string())?;
            let passphrase = sync::prompt_passphrase(false)?;
            let report = sync::restore_from_remote(&url, &vault, Some(&passphrase), None)?;
            println!("{}", report);
            println!("Заметки лежат в {}", vault.display());
            Ok(())
        }
        Commands::Attach { vault, store } => {
            let vault = match vault {
                Some(path) => path,
                None => std::env::current_dir().context("не могу прочитать текущую папку")?,
            };
            let store = match store {
                Some(path) => path,
                None => sync::default_store_path(&vault)?,
            };
            sync::attach(&vault, &store)?;
            println!("Папка подключена");
            Ok(())
        }
        Commands::Remote { url } => {
            sync::set_remote(&url)?;
            println!("Ссылка сохранена");
            Ok(())
        }
        Commands::Passwd => {
            let dek = unlock_interactive()?;
            let new_passphrase = sync::prompt_passphrase(true)?;
            sync::change_passphrase(&dek, &new_passphrase)?;
            println!("Новая фраза сохранена");
            Ok(())
        }
    }
}

fn unlock_interactive() -> Result<noteseal::crypto::SecretKey> {
    match sync::unlock(None, None) {
        Ok(dek) => Ok(dek),
        Err(_) => {
            let passphrase = sync::prompt_passphrase(false)?;
            sync::unlock(Some(&passphrase), None)
        }
    }
}
