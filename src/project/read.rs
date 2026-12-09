//! Reading the project as the game will see it, unsaved edits included: the first pieces of one read API on [`Project`] (#80), so
//! the tabs stop rebuilding "the open document, else the file on disk" each in their own way.
//!
//! - [`Project::view`]: a file as the project sees it now.
//! - [`Project::table`]: a table with every entry's `extends` resolved as the game reads it (the engine's
//!   `authoring::extend_entries`); the 3D view, the Ships form and the Weapons tab read the guns table through it (#78).
//! - [`Project::ship_ids`] / [`Project::own_ship_ids`]: the ship classes, the unsaved ones included (#77).
//! - [`Project::own_map_ids`]: the mod's maps, the unsaved ones included.
//!
//! Not yet done here (#80): memoising `view` and `table`, reading without opening, `exists` and `origin`, and the missions' ids. When the engine has `read_resolved` / `resolve_doc` (DeraymaekerThibault/OpenProcyon#929), `view` and `table`
//! call it.

use openprocyon::authoring::read_merged;
use serde_json::{Map, Value};

use super::Project;

/// `table` (a JSON object keyed by entry name) with every entry's `extends` resolved as the game reads it (the engine's
/// `authoring::extend_entries`), `$schema` left out. An entry that cannot be resolved stays as written (the mod check says why). Not
/// an object: empty.
pub fn resolve_entries(table: &Value) -> Map<String, Value> {
    let mut map = table.as_object().cloned().unwrap_or_default();
    map.shift_remove("$schema");
    openprocyon::authoring::extend_entries(&mut map);
    map
}

/// [`resolve_entries`] as a value: `Null` stays `Null` (no such table), anything else becomes the resolved object.
pub fn resolved(table: &Value) -> Value {
    if table.is_null() { Value::Null } else { Value::Object(resolve_entries(table)) }
}

impl Project {
    /// The file `rel` as the project sees it now: the open document's `edited` (unsaved edits included) when it is open and not
    /// `null`, else the overlay's file as the engine reads it (`read_merged`); `Null` when neither has it.
    pub fn view(&self, rel: &str) -> Value {
        match self.doc(rel).filter(|d| !d.edited.is_null()) {
            Some(d) => d.edited.clone(),
            None => read_merged(&self.root, rel).unwrap_or(Value::Null),
        }
    }

    /// The table `rel` (`data/weapons/guns.json`, ...) as [`Project::view`] sees it, with every entry's `extends` resolved
    /// ([`resolve_entries`]): what the game reads for each entry. `Null` when there is no such file.
    pub fn table(&self, rel: &str) -> Value {
        resolved(&self.view(rel))
    }

    /// The ids of the ship classes whose open document (`ships/<id>/ship.json`) holds a ship, saved or not.
    fn open_ship_ids(&self, keep: impl Fn(&super::Doc) -> bool) -> Vec<String> {
        self.docs.iter().filter(|d| !d.edited.is_null() && keep(d)).filter_map(|d| crate::ships_panel::ship_id_of(&d.rel)).map(str::to_string).collect()
    }

    /// Every ship class of the project, sorted, no repeats: the engine's `authoring::ship_classes` of the overlay and of the mod
    /// folder (a class the mod gained since the overlay was built), and the classes started in this session and not saved yet (a
    /// duplicate, a new ship: an open document of `ships/<id>/ship.json` that holds a ship). Not memoised: see
    /// [`crate::ships_panel::project_ship_ids`].
    pub fn ship_ids(&self) -> Vec<String> {
        let mut ids = openprocyon::authoring::ship_classes(&self.root);
        ids.extend(openprocyon::authoring::ship_classes(&self.dir));
        ids.extend(self.open_ship_ids(|_| true));
        ids.sort();
        ids.dedup();
        ids
    }

    /// The ship classes the mod has: those with a `ships/<id>/ship.json` in the mod folder, and those whose open document has unsaved
    /// edits (a class started in this session, or one of your game's the mod changes and has not saved yet); sorted, no repeats.
    pub fn own_ship_ids(&self) -> Vec<String> {
        let mut ids = openprocyon::authoring::ship_classes(&self.dir);
        ids.extend(self.open_ship_ids(|d| d.dirty));
        ids.sort();
        ids.dedup();
        ids
    }

    /// The maps the mod has: its `maps/<id>` folders, and the maps of the open documents (`maps/<id>/<file>`) that hold something (a
    /// map started in this session and not saved yet); sorted, no repeats.
    pub fn own_map_ids(&self) -> Vec<String> {
        let folders = std::fs::read_dir(self.dir.join("maps")).into_iter().flatten().flatten().filter(|e| e.path().is_dir());
        let mut ids: Vec<String> = folders.map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        ids.extend(self.docs.iter().filter(|d| !d.edited.is_null()).filter_map(|d| Some(d.rel.strip_prefix("maps/")?.split_once('/')?.0.to_string())));
        ids.sort();
        ids.dedup();
        ids
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Edit;
    use serde_json::json;
    use std::path::{Path, PathBuf};

    fn setup(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!("procyon-editor-read-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (assets, m) = (root.join("assets"), root.join("mod"));
        let put = |dir: &Path, rel: &str, text: &str| {
            std::fs::create_dir_all(dir.join(rel).parent().unwrap()).unwrap();
            std::fs::write(dir.join(rel), text).unwrap();
        };
        put(&assets, "ships/Ship_A/ship.json", r#"{"points": 10}"#);
        put(&assets, "data/weapons/guns.json", r#"{"$schema": "x", "Gun_M": {"visual": "Mortar", "Mount Type": "Heavy", "Range": 5}}"#);
        std::fs::create_dir_all(&m).unwrap();
        (root, assets, m)
    }

    #[test]
    fn view_is_the_open_document_else_the_overlay_and_table_resolves_entry_extends() {
        let (root, assets, m) = setup("view");
        let mut p = Project::open(&m, Some(assets)).unwrap();
        assert_eq!(p.view("ships/Ship_A/ship.json")["points"], 10, "the overlay's file");
        assert!(p.view("nope.json").is_null() && p.table("nope.json").is_null());
        p.do_edits("data/weapons/guns.json", "Add", vec![Edit::set("/Gun_N", json!({"extends": "Gun_M", "Range": 7}))]).unwrap();
        assert_eq!(p.view("data/weapons/guns.json")["Gun_N"], json!({"extends": "Gun_M", "Range": 7}), "the unsaved edit, as written");
        let table = p.table("data/weapons/guns.json");
        assert_eq!((table["Gun_N"]["visual"].as_str(), table["Gun_N"]["Mount Type"].as_str(), table["Gun_N"]["Range"].as_i64()), (Some("Mortar"), Some("Heavy"), Some(7)));
        assert!(table.get("$schema").is_none());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_ship_ids_include_a_class_started_in_this_session_and_not_one_opened_empty() {
        let (root, assets, m) = setup("ids");
        let mut p = Project::open(&m, Some(assets)).unwrap();
        assert_eq!(p.ship_ids(), ["Ship_A"]);
        assert!(p.own_ship_ids().is_empty());
        p.open_new_doc("ships/Ship_A2/ship.json", Some("Ship_A"), Value::Null).unwrap();
        // a path that holds nothing, opened to look: no class
        p.open_doc("ships/Nothing/ship.json").unwrap();
        assert_eq!(p.ship_ids(), ["Ship_A", "Ship_A2"]);
        assert_eq!(p.own_ship_ids(), ["Ship_A2"], "unsaved, the mod's own");
        // one of your game's ships opened to look is not the mod's; edited, it is
        p.open_doc("ships/Ship_A/ship.json").unwrap();
        assert_eq!(p.own_ship_ids(), ["Ship_A2"]);
        p.do_edits("ships/Ship_A/ship.json", "Edit", vec![Edit::set("/points", json!(11))]).unwrap();
        assert_eq!(p.own_ship_ids(), ["Ship_A", "Ship_A2"]);
        let _ = std::fs::remove_dir_all(root);
    }
}
