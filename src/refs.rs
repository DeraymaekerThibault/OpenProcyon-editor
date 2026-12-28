//! The names a field that names another thing may take (#84): the engine marks such a string with `x-ref: <kind>` (one of
//! `authoring::REF_KINDS`) and lists what a kind offers with `authoring::ref_ids`. Read over the open project's overlay (the mod as
//! saved, over the import) or, with no mod open, over the import; memoised per folder and overlay build, so a picker drawn every
//! frame does not walk the folders every frame. A bullet or gun added but not saved yet is listed after the next save; until then
//! a picker takes it typed.
//!
//! The kinds `ref_ids` does not list are the open document's own (`team`: the map's teams; `message`, `speech`, `ship_name`: the
//! mission's `media.json`), which their tabs give, `fleet_type` (a number), and `race`, which [`ids`] takes from the engine's
//! playable races (`authoring::Race::PLAYABLE`); any other race name stays valid typed.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::project::Project;

/// A list of names, shared between the frames that draw it (`Arc`: the 3D ship view keeps one in a Bevy resource).
pub type Ids = Arc<[String]>;

/// What a form asks for the names of a kind: `None` when the kind has no list here (the field stays a text box).
pub type Lookup<'a> = &'a dyn Fn(&str) -> Option<Ids>;

/// `(folder, kind)` -> (the overlay build it was read at, the names).
type Lists = HashMap<(PathBuf, String), (u64, Option<Ids>)>;

thread_local! {
    static MEMO: RefCell<Lists> = RefCell::default();
}

/// The names of `kind` in `root`, read again only when `stamp` changes (an overlay build); see the module's doc.
pub fn ids(root: &Path, stamp: u64, kind: &str) -> Option<Ids> {
    let key = (root.to_path_buf(), kind.to_string());
    if let Some((s, v)) = MEMO.with(|m| m.borrow().get(&key).cloned())
        && s == stamp
    {
        return v;
    }
    let v: Option<Ids> = match kind {
        MODEL_PATHS => Some(openprocyon::authoring::scene_models(root).into_iter().map(|(_, path)| path).collect()),
        "race" => Some(openprocyon::authoring::Race::PLAYABLE.iter().filter_map(|r| r.class_name()).map(String::from).collect()),
        _ => openprocyon::authoring::ref_ids(root, kind).map(|(ids, _)| ids.into()),
    };
    MEMO.with(|m| {
        let mut m = m.borrow_mut();
        // a closed project's lists are never asked again (each project has an overlay folder of its own): keep the memo small
        if m.len() >= MAX_LISTS {
            m.clear();
        }
        m.insert(key, (stamp, v.clone()))
    });
    v
}

/// Not a kind of the engine's: the paths of the models (`models/weapons/X.glb`): a model picker lists each name under its folder.
pub const MODEL_PATHS: &str = "model paths";

/// How many lists the memo keeps before it starts again (every kind of the import and of one project fit).
const MAX_LISTS: usize = 64;

/// The names of `kind` in the open project (its overlay: the mod as saved, over the import).
pub fn of_project(project: &Project, kind: &str) -> Option<Ids> {
    ids(&project.root, project.overlay_key().1, kind)
}

/// The names of `kind` in the player's import (no mod open), read again when the import folder changes (a first import, or one
/// made again): the editor never writes it.
pub fn of_import(import: &Path, kind: &str) -> Option<Ids> {
    let changed = std::fs::metadata(import).and_then(|m| m.modified()).ok();
    let stamp = changed.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos() as u64);
    ids(import, stamp, kind)
}

/// Whether `name` is one of `ids`, case ignored (sounds are listed in lower case, as the game looks them up).
pub fn listed(ids: &[String], name: &str) -> bool {
    ids.iter().any(|i| i.eq_ignore_ascii_case(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_come_from_the_engine_and_are_read_once_per_build() {
        let root = std::env::temp_dir().join(format!("procyon-editor-refs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("data/weapons")).unwrap();
        std::fs::write(root.join("data/weapons/bullets.json"), r#"{"$schema": "x", "B": {}, "A": {}}"#).unwrap();
        assert_eq!(&*ids(&root, 1, "bullet").unwrap(), ["A", "B"]);
        std::fs::write(root.join("data/weapons/bullets.json"), r#"{"C": {}}"#).unwrap();
        assert_eq!(&*ids(&root, 1, "bullet").unwrap(), ["A", "B"], "the same build: not read again");
        assert_eq!(&*ids(&root, 2, "bullet").unwrap(), ["C"], "a new build reads it again");
        assert!(ids(&root, 1, "team").is_none() && ids(&root, 1, "message").is_none(), "the open document's own");
        assert!(ids(&root, 1, "race").unwrap().iter().any(|r| r == "Navy"));
        assert!(listed(&["click".to_string()], "Click"));
        std::fs::remove_dir_all(&root).unwrap();
    }
}
