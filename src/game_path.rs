//! Where the game binary is: the path the player picked in the Play-test tab, kept in `editor/game.json` inside the engine's per-user
//! folder (`~/.local/share/openprocyon/editor/`, Windows `%APPDATA%\openprocyon\editor\`), never in the repository. The lookup order
//! is in [`choose`].

use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The game binary's file name on this system: `openprocyon.exe` on Windows, `openprocyon` elsewhere.
pub fn exe_name() -> String {
    format!("openprocyon{}", std::env::consts::EXE_SUFFIX)
}

/// Where the game binary in use was found, for the Play-test tab to say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// `PROCYON_GAME_BIN`, from the environment or `.env`.
    Env,
    /// The path picked with "Locate" in the Play-test tab.
    Saved,
    /// `openprocyon` in the editor's own folder.
    BesideEditor,
    /// Not found anywhere above: the bare name, looked up on the PATH when the game is started.
    Path,
}

impl Source {
    /// A few words for the Play-test tab.
    pub fn describe(self) -> &'static str {
        match self {
            Source::Env => "set by PROCYON_GAME_BIN",
            Source::Saved => "picked in this editor",
            Source::BesideEditor => "found next to the editor",
            Source::Path => "looked up on the PATH",
        }
    }
}

/// The game binary, in this order: `env` (`PROCYON_GAME_BIN`) when it is usable ([`env_usable`]); `saved` (the picked path) when
/// that file exists; [`exe_name`] in `editor_dir` when it exists there; else the bare name, which the system looks up on the PATH.
pub fn choose(env: Option<std::ffi::OsString>, saved: Option<&Path>, editor_dir: Option<&Path>) -> (PathBuf, Source) {
    if let Some(v) = env.map(PathBuf::from).filter(|v| env_usable(v)) {
        return (v, Source::Env);
    }
    if let Some(s) = saved.filter(|s| s.is_file()) {
        return (s.to_path_buf(), Source::Saved);
    }
    if let Some(b) = editor_dir.map(|d| d.join(exe_name())).filter(|b| b.is_file()) {
        return (b, Source::BesideEditor);
    }
    (PathBuf::from("openprocyon"), Source::Path)
}

/// Whether a `PROCYON_GAME_BIN` value can be used: not empty, and either a bare name (looked up on the PATH when started) or a
/// file that exists. A path to nothing (a stale `.env`, or one with text left after the `=`) is passed over, so that a game picked in
/// the Play-test tab still works; the tab says the variable was ignored ([`env_ignored`]).
pub fn env_usable(v: &Path) -> bool {
    !v.as_os_str().is_empty() && (v.components().count() == 1 || v.is_file())
}

/// `PROCYON_GAME_BIN` when it is set but not usable, for the Play-test tab to say it was ignored.
pub fn env_ignored() -> Option<PathBuf> {
    std::env::var_os("PROCYON_GAME_BIN").filter(|v| !v.is_empty()).map(PathBuf::from).filter(|v| !env_usable(v))
}

/// The settings file, when the system has a per-user folder.
pub fn file() -> Option<PathBuf> {
    openprocyon::authoring::user_dir().map(|d| d.join("editor").join("game.json"))
}

/// The path saved in `file`; `None` when it is missing or unreadable (a convenience, never an error).
pub fn load(file: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(file).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    v.get("game_bin")?.as_str().filter(|s| !s.is_empty()).map(PathBuf::from)
}

/// Writes `bin` to `file`, making its folder (through [`crate::project::guard`], like every write of the editor).
pub fn save(file: &Path, bin: &Path) -> Result<(), String> {
    if let Some(parent) = file.parent() {
        crate::project::guard::create_dir_all(parent, None)?;
    }
    let text = serde_json::to_string_pretty(&serde_json::json!({ "game_bin": bin.display().to_string() })).map_err(|e| e.to_string())?;
    crate::project::guard::write(file, text + "\n", None)
}

/// Whether `bin` is named like the OpenProcyon game. The editor runs only such a file, so that a wrong pick (the original game's
/// program, say) is refused rather than started: the editor never runs a game installation (AGENTS.md, rule 2).
pub fn looks_like_game(bin: &Path) -> bool {
    bin.file_stem().is_some_and(|s| s.to_string_lossy().to_ascii_lowercase().starts_with("openprocyon"))
}

/// The saved path, read from disk once and then kept; [`remember`] replaces it.
static SAVED: Mutex<Option<Option<PathBuf>>> = Mutex::new(None);

/// The path picked in the Play-test tab, if any.
pub fn saved() -> Option<PathBuf> {
    let mut s = SAVED.lock().unwrap_or_else(|e| e.into_inner());
    s.get_or_insert_with(|| file().and_then(|f| load(&f))).clone()
}

/// Saves `bin` as the game binary and uses it from now on.
pub fn remember(bin: &Path) -> Result<(), String> {
    let f = file().ok_or("this system has no per-user folder to keep the path in")?;
    save(&f, bin)?;
    *SAVED.lock().unwrap_or_else(|e| e.into_inner()) = Some(Some(bin.to_path_buf()));
    refresh();
    Ok(())
}

/// The last [`choose`] result, kept so that drawing the Play-test tab does not look at the disk every frame; [`refresh`] drops it.
static CURRENT: Mutex<Option<(PathBuf, Source)>> = Mutex::new(None);

/// Looks for the game again on the next [`current`] (after "Check again", or a new pick).
pub fn refresh() {
    *CURRENT.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// The game binary this editor starts, and where it was found (see [`choose`]). Looked up once and kept until [`refresh`].
pub fn current() -> (PathBuf, Source) {
    let mut c = CURRENT.lock().unwrap_or_else(|e| e.into_inner());
    c.get_or_insert_with(|| {
        let editor_dir = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf));
        choose(std::env::var_os("PROCYON_GAME_BIN"), saved().as_deref(), editor_dir.as_deref())
    })
    .clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("procyon-editor-game-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn the_environment_wins_then_the_saved_path_then_the_editor_folder_then_the_path() {
        let d = tmp("choose");
        let saved = d.join("picked").join(exe_name());
        let beside = d.join("editor");
        std::fs::create_dir_all(saved.parent().unwrap()).unwrap();
        std::fs::create_dir_all(&beside).unwrap();

        assert_eq!(choose(None, Some(&saved), Some(&beside)), (PathBuf::from("openprocyon"), Source::Path), "nothing exists yet");
        std::fs::write(beside.join(exe_name()), "").unwrap();
        assert_eq!(choose(None, Some(&saved), Some(&beside)), (beside.join(exe_name()), Source::BesideEditor));
        std::fs::write(&saved, "").unwrap();
        assert_eq!(choose(None, Some(&saved), Some(&beside)), (saved.clone(), Source::Saved));
        assert_eq!(choose(Some("".into()), Some(&saved), Some(&beside)).1, Source::Saved, "an empty variable is not set");
        let missing = d.join("nowhere").join(exe_name());
        assert_eq!(choose(Some(missing.clone().into()), Some(&saved), Some(&beside)).1, Source::Saved, "a path to nothing is passed over");
        assert_eq!(choose(Some(beside.join(exe_name()).into()), Some(&saved), Some(&beside)), (beside.join(exe_name()), Source::Env));
        assert_eq!(choose(Some("openprocyon-fast".into()), Some(&saved), Some(&beside)), (PathBuf::from("openprocyon-fast"), Source::Env), "a bare name is for the PATH");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_path_survives_a_save_and_a_bad_file_reads_as_none() {
        let d = tmp("save");
        let file = d.join("editor/game.json");
        assert_eq!(load(&file), None);
        save(&file, Path::new("C:\\Games\\OpenProcyon\\openprocyon.exe")).unwrap();
        assert_eq!(load(&file), Some(PathBuf::from("C:\\Games\\OpenProcyon\\openprocyon.exe")));
        std::fs::write(&file, "not json").unwrap();
        assert_eq!(load(&file), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn only_a_file_named_like_the_game_is_run() {
        // Forward slashes: they separate folders on Windows and Linux alike (a backslash is part of a file name on Linux).
        assert!(looks_like_game(Path::new("/a/openprocyon.exe")));
        assert!(looks_like_game(Path::new("/a/OpenProcyon")));
        assert!(looks_like_game(Path::new("/a/openprocyon-fast")));
        assert!(!looks_like_game(Path::new("/Games/Treasure Planet/game.exe")));
        assert!(!looks_like_game(Path::new("/a/notepad.exe")));
    }
}
