//! The problems list: `authoring::check_mod_in` builds an overlay and is slow, so it runs on a thread and its findings come back
//! through a channel. Its overlay stays in the editor's scratch folder (`check`), so a check after an edit reuses it.

use openprocyon::authoring::{Finding, Level, check_mod_in};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, Sender, channel};

/// Runs `check_mod_in` in the background, one run at a time that matters: a result older than the latest request is dropped.
pub struct Checker {
    tx: Sender<(u64, Vec<Finding>)>,
    rx: Mutex<Receiver<(u64, Vec<Finding>)>>,
    latest: u64,
    running: bool,
}

impl Default for Checker {
    fn default() -> Self {
        let (tx, rx) = channel();
        Checker { tx, rx: Mutex::new(rx), latest: 0, running: false }
    }
}

impl Checker {
    /// Starts a check of the mod in `dir` against the import `base` (`None`: no import) on a new thread.
    pub fn start(&mut self, dir: PathBuf, base: Option<PathBuf>) {
        self.latest += 1;
        self.running = true;
        let (id, tx) = (self.latest, self.tx.clone());
        std::thread::spawn(move || {
            // one scratch folder per editor: the engine runs checks into one folder one at a time
            let scratch = crate::overlay::scratch("check");
            let found = std::panic::catch_unwind(|| check_mod_in(&dir, base.as_deref(), &scratch))
                .unwrap_or_else(|_| vec![Finding::in_file(Level::Error, "", "", "the mod checker stopped unexpectedly")]);
            let _ = tx.send((id, found));
        });
    }

    /// The findings of the latest check once it has finished (errors first), else `None`.
    pub fn poll(&mut self) -> Option<Vec<Finding>> {
        let rx = self.rx.lock().ok()?;
        let mut result = None;
        while let Ok((id, found)) = rx.try_recv() {
            if id == self.latest {
                self.running = false;
                result = Some(sorted(found));
            }
        }
        result
    }

    /// Forgets the check under way (the mod was closed): its findings are dropped when they come.
    pub fn cancel(&mut self) {
        self.latest += 1;
        self.running = false;
    }

    /// A check is under way.
    pub fn running(&self) -> bool {
        self.running
    }
}

/// `found` with errors first, otherwise in the order the checker gave them.
pub fn sorted(mut found: Vec<Finding>) -> Vec<Finding> {
    found.sort_by_key(|f| f.level != Level::Error);
    found
}

/// How many errors and warnings of the mod itself: warnings the base game's own files have too (`Finding::inherited`) are not counted.
pub fn counts(found: &[Finding]) -> (usize, usize) {
    let errors = found.iter().filter(|f| f.level == Level::Error).count();
    let own = found.iter().filter(|f| !f.inherited).count();
    (errors, own - errors)
}

/// Whether the problems drawer is closed once a check has finished, from whether it was closed and the mod's problem count (errors
/// plus warnings, [`counts`]) of the check before and of this one: closed when there is nothing to show, opened when problems appear
/// where there were none, else as the user left it (a drawer the user closed stays closed while the problems stay). Only a finished
/// check calls this, and checks run on open, save, Check, a fix and a file changed on disk, never while typing: the drawer does not
/// open and close as fields are edited.
pub fn drawer_closed_after_check(closed: bool, before: usize, after: usize) -> bool {
    match (before, after) {
        (_, 0) => true,
        (0, _) => false,
        _ => closed,
    }
}

/// The findings that are the mod's own, in order.
pub fn own(found: &[Finding]) -> Vec<&Finding> {
    found.iter().filter(|f| !f.inherited).collect()
}

/// The warnings that come from the base game's own files, not the mod. They never block anything.
pub fn inherited(found: &[Finding]) -> Vec<&Finding> {
    found.iter().filter(|f| f.inherited).collect()
}

/// The heading of the collapsed group of inherited warnings.
pub fn inherited_heading(n: usize) -> String {
    format!("{n} warning{} from your game's own files (not this mod)", if n == 1 { "" } else { "s" })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("procyon-editor-problems-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_misspelt_key_is_a_warning_with_file_and_path_and_comes_back_through_the_channel() {
        let dir = tmp("typo");
        std::fs::create_dir_all(dir.join("ships/Ship_New")).unwrap();
        std::fs::write(dir.join("mod.json"), r#"{"id": "t", "name": "T", "format": 1}"#).unwrap();
        std::fs::write(dir.join("ships/Ship_New/ship.json"), r#"{"sigth": 3}"#).unwrap();
        let mut c = Checker::default();
        c.start(dir.clone(), None);
        assert!(c.running());
        let mut found = None;
        for _ in 0..600 {
            if let Some(f) = c.poll() {
                found = Some(f);
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let found = found.expect("the check finished");
        assert!(!c.running());
        let hit = found.iter().find(|f| f.file == "ships/Ship_New/ship.json" && f.path.contains("sigth")).unwrap_or_else(|| panic!("{found:#?}"));
        assert_eq!(hit.level, Level::Warning);
        let (e, w) = counts(&found);
        assert_eq!(e + w, found.len());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_cancelled_check_gives_nothing_when_it_finishes() {
        let dir = tmp("cancel");
        std::fs::write(dir.join("mod.json"), r#"{"id": "t", "name": "T", "format": 1}"#).unwrap();
        let mut c = Checker::default();
        c.start(dir.clone(), None);
        c.cancel();
        assert!(!c.running());
        for _ in 0..40 {
            assert!(c.poll().is_none(), "the closed mod's findings are dropped");
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_drawer_closes_with_nothing_to_show_opens_when_problems_appear_and_otherwise_stays_as_left() {
        assert!(drawer_closed_after_check(false, 3, 0), "nothing to show: closed");
        assert!(drawer_closed_after_check(true, 0, 0));
        assert!(!drawer_closed_after_check(true, 0, 2), "problems where there were none: opened");
        assert!(drawer_closed_after_check(true, 2, 5), "closed by the user, problems still there: stays closed");
        assert!(!drawer_closed_after_check(false, 2, 1), "left open: stays open");
    }

    #[test]
    fn errors_sort_first_and_keep_their_order() {
        let f = |level, m: &str| Finding::in_file(level, "f", "p", m);
        let s = sorted(vec![f(Level::Warning, "w1"), f(Level::Error, "e1"), f(Level::Warning, "w2"), f(Level::Error, "e2")]);
        assert_eq!(s.iter().map(|f| f.message.as_str()).collect::<Vec<_>>(), ["e1", "e2", "w1", "w2"]);
        assert_eq!(counts(&s), (2, 2));
    }

    #[test]
    fn inherited_warnings_are_left_out_of_the_counts_and_the_mods_list() {
        let f = |level, m: &str, inherited| {
            let mut f = Finding::in_file(level, "f", "p", m);
            f.inherited = inherited;
            f
        };
        let found = vec![f(Level::Warning, "base", true), f(Level::Error, "e", false), f(Level::Warning, "own", false), f(Level::Warning, "base2", true)];
        assert_eq!(counts(&found), (1, 1));
        assert_eq!(own(&found).iter().map(|f| f.message.as_str()).collect::<Vec<_>>(), ["e", "own"]);
        assert_eq!(inherited(&found).len(), 2);
        assert_eq!(inherited_heading(2), "2 warnings from your game's own files (not this mod)");
        assert_eq!(counts(&[f(Level::Warning, "base", true)]), (0, 0));
    }
}
