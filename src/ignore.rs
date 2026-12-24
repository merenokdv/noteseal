use std::path::Path;

const SKIP_NAMES: &[&str] = &[".git", ".DS_Store", "Thumbs.db"];

const SKIP_RELATIVE: &[&str] = &[
    ".obsidian/workspace.json",
    ".obsidian/workspace-mobile.json",
    "conflict-files-obsidian-git.md",
];

const SKIP_PREFIXES: &[&str] = &[".obsidian/cache/", ".obsidian/.trash/", ".git/"];

pub fn normalize_relative(path: &Path) -> Option<String> {
    let mut parts = Vec::new();
    for component in path.components() {
        match component {
            std::path::Component::Normal(part) => {
                let text = part.to_str()?;
                if text == ".." {
                    return None;
                }
                parts.push(text);
            }
            std::path::Component::CurDir => {}
            _ => return None,
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("/"))
    }
}

pub fn should_skip(relative: &str) -> bool {
    if relative.is_empty() {
        return true;
    }
    if SKIP_RELATIVE.contains(&relative) {
        return true;
    }
    if SKIP_PREFIXES.iter().any(|prefix| relative.starts_with(prefix)) {
        return true;
    }
    relative.split('/').any(|part| SKIP_NAMES.contains(&part))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn skips_git_and_runtime_obsidian_files() {
        assert!(should_skip(".git/config"));
        assert!(should_skip("notes/.DS_Store"));
        assert!(should_skip(".obsidian/workspace.json"));
        assert!(!should_skip("folder/note.md"));
        assert_eq!(
            normalize_relative(Path::new("folder/note.md")).as_deref(),
            Some("folder/note.md")
        );
    }
}
