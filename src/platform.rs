use anyhow::Result;
use std::path::PathBuf;
use std::process::Command;

pub fn open_url(url: &str) {
    let _ = open_url_inner(url);
}

fn open_url_inner(url: &str) -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        Command::new("open").arg(url).status()?;
    }
    #[cfg(target_os = "windows")]
    {
        Command::new("cmd").args(["/C", "start", "", url]).status()?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if Command::new("xdg-open").arg(url).status().is_err() {
            Command::new("gio").args(["open", url]).status()?;
        }
    }
    #[cfg(not(any(unix, target_os = "windows")))]
    {
        let _ = url;
    }
    Ok(())
}

pub fn pick_folder() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        pick_folder_macos()
    }
    #[cfg(not(target_os = "macos"))]
    {
        rfd::FileDialog::new()
            .set_title("Выберите папку с заметками")
            .pick_folder()
    }
}

#[cfg(target_os = "macos")]
fn pick_folder_macos() -> Option<PathBuf> {
    // rfd's NSOpenPanel leaves a stuck spinner in a CLI process after the
    // folder is chosen, because nothing keeps pumping AppKit events.
    let output = Command::new("osascript")
        .args([
            "-e",
            "POSIX path of (choose folder with prompt \"Выберите папку с заметками\")",
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let path = String::from_utf8_lossy(&output.stdout)
        .trim()
        .trim_end_matches('/')
        .to_string();
    if path.is_empty() {
        None
    } else {
        Some(PathBuf::from(path))
    }
}
