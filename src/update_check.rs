//! The update check (#34): whether a newer editor release exists, asked once at start with the engine's `openprocyon::update`
//! (OpenProcyon#894) about the editor's own releases. The status bar shows "vX.Y.Z available" with a link to the release page.
//!
//! The repository comes from `updates` in [`RELEASE_FILE`] beside the editor (`tools/package_release.py` writes it), so `cargo run`,
//! tests and CI never ask. Not the game's `release.json`: a player may unpack the editor into the game's folder, and the two files
//! must not replace each other (the game's also holds its default relay). A `--screenshot` run never asks; `PROCYON_UPDATE_CHECK=0`
//! and the option (Start screen, mod menu; `editor/settings.json` in the engine's per-user folder) turn it off. The request carries
//! no personal data: its User-Agent is just [`USER_AGENT`] (GitHub sees the address it comes from, as for any web request).

use openprocyon::update::{self, Check, Newer};
use std::path::{Path, PathBuf};

/// All the request says about the program.
pub const USER_AGENT: &str = "OpenProcyon-editor";
/// The file beside the editor that names the repository to ask about (`{"updates": "owner/name"}`, the engine's
/// `update::RELEASE_KEY`); only a package has it.
pub const RELEASE_FILE: &str = "editor-release.json";

/// The Start screen's "Check GitHub for a newer editor at start" and the file it is kept in.
#[derive(Clone, Debug, PartialEq)]
pub struct Setting {
    /// Where it is saved; None on a system without a per-user folder, and in a screenshot run (which leaves it alone).
    pub file: Option<PathBuf>,
    /// On by default.
    pub on: bool,
}

impl Default for Setting {
    fn default() -> Self {
        Setting { file: None, on: true }
    }
}

impl Setting {
    /// The file: `editor/settings.json` in the engine's per-user folder, beside `recent.json`.
    pub fn file() -> Option<PathBuf> {
        openprocyon::authoring::user_dir().map(|d| d.join("editor").join("settings.json"))
    }

    /// The option as `file` keeps it; on when the file or the key is missing or unreadable.
    pub fn load(file: &Path) -> Setting {
        let on = std::fs::read_to_string(file)
            .ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
            .and_then(|v| v.get("update_check").and_then(serde_json::Value::as_bool))
            .unwrap_or(true);
        Setting { file: Some(file.to_path_buf()), on }
    }

    /// Sets the option and saves it (other keys of the file are kept), through [`crate::project::guard`]. When it cannot be saved
    /// the option is left as it was, so what the screen shows is what the next start does.
    pub fn set(&mut self, on: bool) -> Result<(), String> {
        let Some(file) = &self.file else {
            self.on = on; // nowhere to keep it (no per-user folder, tests): this run only
            return Ok(());
        };
        let mut doc = std::fs::read_to_string(file)
            .ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
            .filter(serde_json::Value::is_object)
            .unwrap_or_else(|| serde_json::json!({}));
        doc["update_check"] = serde_json::Value::Bool(on);
        if let Some(parent) = file.parent() {
            crate::project::guard::create_dir_all(parent, None)?;
        }
        let text = serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?;
        crate::project::guard::write(file, text + "\n", None)?;
        self.on = on;
        Ok(())
    }
}

/// What this run does about updates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Plan {
    /// `PROCYON_UPDATE_FAKE`: show this release, ask nothing (screenshots of the status bar).
    Fake(Newer),
    /// Ask about this repository's releases.
    Ask(String),
    Nothing,
}

/// The plan from `PROCYON_UPDATE_FAKE` and `PROCYON_UPDATE_CHECK` (their values), whether this is a `--screenshot` run, the
/// Start screen's option and the repository [`RELEASE_FILE`] names. The same rules as the game's (`openprocyon::update`).
pub fn plan(fake: Option<&str>, env: Option<&str>, screenshot: bool, setting: bool, repo: Option<String>) -> Plan {
    if let Some(v) = fake.and_then(update::tag_version) {
        let version = format!("v{}.{}.{}", v[0], v[1], v[2]);
        // Without a release file (`cargo run`) there is no page: the status bar shows the words without a link.
        let url = repo.map(|r| format!("https://github.com/{r}/releases/tag/{version}")).unwrap_or_default();
        return Plan::Fake(Newer { version, url });
    }
    match repo {
        Some(repo) if update::enabled(env, screenshot, setting) => Plan::Ask(repo),
        _ => Plan::Nothing,
    }
}

/// Starts what `plan` says: the check (the engine's [`update::Notice`], for the status bar), or None.
pub fn start(plan: Plan) -> Option<update::Notice> {
    match plan {
        Plan::Fake(newer) => Some(update::Notice(Check::answered(Some(newer)))),
        Plan::Ask(repo) => Some(update::Notice(Check::spawn(repo, env!("CARGO_PKG_VERSION"), USER_AGENT))),
        Plan::Nothing => None,
    }
}

/// The repository [`RELEASE_FILE`] in `dir` names; None without the file, the key or a plausible `owner/name`.
pub fn release_repo_in(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join(RELEASE_FILE)).ok()?;
    update::release_repo(&serde_json::from_str(&text).ok()?)
}

/// This run's plan, from its environment, [`RELEASE_FILE`] beside the editor and the option.
pub fn plan_here(screenshot: bool, setting: bool) -> Plan {
    let fake = std::env::var(update::FAKE_ENV).ok();
    let env = std::env::var(update::ENV).ok();
    let repo = std::env::current_exe().ok().and_then(|exe| release_repo_in(exe.parent()?));
    plan(fake.as_deref(), env.as_deref(), screenshot, setting, repo)
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPO: &str = "DeraymaekerThibault/OpenProcyon-editor";

    #[test]
    fn a_run_asks_only_as_a_release_with_the_check_on() {
        let repo = || Some(REPO.to_string());
        assert_eq!(plan(None, None, false, true, repo()), Plan::Ask(REPO.into()));
        assert_eq!(plan(None, None, false, true, None), Plan::Nothing, "no release file: cargo run, tests, CI");
        assert_eq!(plan(None, Some("0"), false, true, repo()), Plan::Nothing);
        assert_eq!(plan(None, None, true, true, repo()), Plan::Nothing, "a --screenshot run");
        assert_eq!(plan(None, None, false, false, repo()), Plan::Nothing, "the Start screen's option off");
        let Plan::Fake(n) = plan(Some("v9.9.9"), Some("0"), true, false, repo()) else { panic!("the dev hook asks nothing, whatever else") };
        assert_eq!(n.version, "v9.9.9");
        assert_eq!(n.url, format!("https://github.com/{REPO}/releases/tag/v9.9.9"));
        let Plan::Fake(no_page) = plan(Some("v9.9.9"), None, false, true, None) else { panic!("cargo run: still the fake") };
        assert_eq!((no_page.version.as_str(), no_page.url.as_str()), ("v9.9.9", ""), "no release file, no page");
        assert_eq!(start(Plan::Nothing).map(|_| ()), None);
        assert_eq!(start(Plan::Fake(n.clone())).as_ref().and_then(update::Notice::newer), Some(&n));
    }

    #[test]
    fn the_option_is_on_by_default_and_survives_a_save() {
        let dir = std::env::temp_dir().join(format!("procyon-editor-update-setting-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("editor/settings.json");
        assert!(Setting::load(&file).on, "no file yet: on");
        assert!(Setting::default().on);
        let mut s = Setting::load(&file);
        s.set(false).unwrap();
        assert!(!Setting::load(&file).on);
        // other keys are kept
        std::fs::write(&file, r#"{"later": 1, "update_check": false}"#).unwrap();
        s.set(true).unwrap();
        let doc: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!((doc["later"].as_i64(), doc["update_check"].as_bool()), (Some(1), Some(true)));
        std::fs::write(&file, "not json").unwrap();
        assert!(Setting::load(&file).on, "a bad file reads as the default");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_option_that_cannot_be_saved_stays_as_it_was() {
        let dir = std::env::temp_dir().join(format!("procyon-editor-update-unsaved-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // the file's folder is a file: nothing can be written there
        std::fs::write(dir.join("editor"), "").unwrap();
        let mut s = Setting::load(&dir.join("editor/settings.json"));
        assert!(s.set(false).is_err());
        assert!(s.on, "unchanged, as the next start would see it");
        let mut nowhere = Setting::default();
        nowhere.set(false).unwrap();
        assert!(!nowhere.on, "no file: this run only");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_editor_reads_its_own_release_file_never_the_games() {
        let dir = std::env::temp_dir().join(format!("procyon-editor-update-release-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // a game unpacked in the same folder: its release.json is not the editor's
        std::fs::write(dir.join("release.json"), r#"{"relay": "relay.example.org:47625", "updates": "DeraymaekerThibault/OpenProcyon"}"#).unwrap();
        assert_eq!(release_repo_in(&dir), None);
        std::fs::write(dir.join(RELEASE_FILE), format!(r#"{{"updates": "{REPO}"}}"#)).unwrap();
        assert_eq!(release_repo_in(&dir).as_deref(), Some(REPO));
        std::fs::write(dir.join(RELEASE_FILE), "not json").unwrap();
        assert_eq!(release_repo_in(&dir), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
