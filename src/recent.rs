//! The recently opened mods, for the Start screen: a list of folders, newest first, in `editor/recent.json` inside the engine's
//! per-user folder (`~/.local/share/openprocyon/editor/`, Windows `%APPDATA%\openprocyon\editor\`). Never in the repository.

use std::path::{Path, PathBuf};

/// How many mods the list keeps.
pub const MAX: usize = 8;

/// The list's file, when the system has a per-user folder.
pub fn file() -> Option<PathBuf> {
    openprocyon::authoring::user_dir().map(|d| d.join("editor").join("recent.json"))
}

/// The folders in `file`, newest first; empty when it is missing or unreadable (the list is a convenience, never an error).
pub fn load(file: &Path) -> Vec<PathBuf> {
    let Ok(text) = std::fs::read_to_string(file) else { return Vec::new() };
    let Ok(list) = serde_json::from_str::<Vec<String>>(&text) else { return Vec::new() };
    list.into_iter().map(PathBuf::from).take(MAX).collect()
}

/// Puts `dir` first in `list` (once), keeping at most [`MAX`].
pub fn push(list: &mut Vec<PathBuf>, dir: &Path) {
    list.retain(|d| d != dir);
    list.insert(0, dir.to_path_buf());
    list.truncate(MAX);
}

/// Writes `list` to `file`, making its folder (through [`crate::project::guard`], like every write of the editor).
pub fn save(file: &Path, list: &[PathBuf]) -> Result<(), String> {
    if let Some(parent) = file.parent() {
        crate::project::guard::create_dir_all(parent, None)?;
    }
    let strings: Vec<String> = list.iter().map(|d| d.display().to_string()).collect();
    let text = serde_json::to_string_pretty(&strings).map_err(|e| e.to_string())?;
    crate::project::guard::write(file, text + "\n", None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_mod_comes_first_once_and_the_list_is_capped() {
        let mut list = vec![];
        for i in 0..10 {
            push(&mut list, Path::new(&format!("/m{i}")));
        }
        assert_eq!(list.len(), MAX);
        assert_eq!(list[0], Path::new("/m9"));
        push(&mut list, Path::new("/m5"));
        assert_eq!(list[0], Path::new("/m5"));
        assert_eq!(list.iter().filter(|d| *d == Path::new("/m5")).count(), 1);
        assert_eq!(list.len(), MAX);
    }

    #[test]
    fn the_list_survives_a_save_and_a_bad_file_reads_as_empty() {
        let dir = std::env::temp_dir().join(format!("procyon-editor-recent-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("editor/recent.json");
        assert!(load(&file).is_empty(), "no file yet");
        let list = vec![PathBuf::from("/a/b"), PathBuf::from("/c")];
        save(&file, &list).unwrap();
        assert_eq!(load(&file), list);
        std::fs::write(&file, "not json").unwrap();
        assert!(load(&file).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
