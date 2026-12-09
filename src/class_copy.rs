//! Duplicate of a ship class (the Ships & bases list's row menu): a new class based on the original (it `extends` it) under a name
//! the engine classifies as it classifies the original, with the original's entries in the per-type tables keyed by class name
//! copied too, so that a copy of an armed asteroid is still an armed, owned asteroid and the Maps tab's scenery browser lists it
//! (#79).
//!
//! The engine decides what a class is by its name (`authoring::scenery_kind`, `takes_owner`, `may_be_armed`; PROVISIONAL, as the
//! engine marks it, until DeraymaekerThibault/OpenProcyon#927 gives a class an explicit kind), so the copy's name keeps the
//! original's suffix and is checked against the engine before anything is made. The engine has no "copy a class" yet
//! (DeraymaekerThibault/OpenProcyon#928): until then the tables are copied here.

use openprocyon::authoring::{ClassRole, MERGED, SceneryKind, class_role, may_be_armed, scenery_kind, takes_owner};
use serde_json::{Value, json};

use crate::edit::{Edit, pointer};
use crate::project::Project;
use crate::ships_panel::{new_ship_extending, parent_folder_keys, ship_rel};

/// The name endings the engine reads as what a class is: `_Armed` (an armed asteroid that takes an owner, `authoring::takes_owner`)
/// and `_Wrecked` (a wreck, `authoring::scenery_kind`). A copy keeps them at the end of its name. PROVISIONAL: the engine's name
/// rules, until DeraymaekerThibault/OpenProcyon#927.
const KIND_SUFFIXES: [&str; 2] = ["_Armed", "_Wrecked"];

/// The per-type tables keyed by class name whose entry for the original a copy gets too: those of the engine's merged tables
/// (`authoring::MERGED`) that are keyed by a scenery type or ship class (collision, docks, scene origin, crew walk nodes, lights,
/// boarding points). PROVISIONAL: the engine does not say which of its tables are keyed by class name; this list goes when it does
/// (DeraymaekerThibault/OpenProcyon#928, a class table registry). Kept to the names `MERGED` still has.
pub fn class_tables() -> Vec<&'static str> {
    const KEYED_BY_CLASS: [&str; 6] = ["data/collision.json", "data/docks.json", "data/scenery.json", "data/crew_nodes.json", "data/lights.json", "data/boarding.json"];
    MERGED.iter().copied().filter(|t| KEYED_BY_CLASS.contains(t)).collect()
}

/// What the engine reads off a class's name: its scenery kind, whether a map object of it takes an owner, whether it may be armed.
fn name_kind(id: &str) -> (SceneryKind, bool, bool) {
    (scenery_kind(id), takes_owner(id), may_be_armed(id))
}

/// The name a copy of the class `from` is offered: for a name ending in a kind suffix ([`KIND_SUFFIXES`]), a number before it
/// (`Asteroid_X_Armed` -> `Asteroid_X2_Armed`, then `3`, ...); else `<from>_copy`, `<from>_copy2`, ... (as every list's Duplicate).
/// The first that `taken` does not have.
pub fn copy_name(from: &str, taken: &[&str]) -> String {
    match KIND_SUFFIXES.iter().find_map(|s| from.strip_suffix(s).filter(|stem| !stem.is_empty()).map(|stem| (stem, *s))) {
        Some((stem, suffix)) => (2..).map(|n| format!("{stem}{n}{suffix}")).find(|c| !taken.contains(&c.as_str())).expect("a free name exists"),
        None => crate::entity_list::copy_name(from, "_", taken),
    }
}

/// Why the class `copy` would not be what `from` is, if it would not: the engine's kind, owner and armed rules read off the names
/// differ, or the engine's `authoring::class_role` of the copy (its ship.json `copy_ship`) is not the original's (`from_ship`).
pub fn refusal(project: &Project, from: &str, from_ship: &Value, copy: &str, copy_ship: &Value) -> Option<String> {
    let (was, is) = (name_kind(from), name_kind(copy));
    let role = |id: &str, ship: &Value| class_role(&project.root, id, ship);
    if was == is && role(from, from_ship) == role(copy, copy_ship) {
        return None;
    }
    let words = |(kind, owned, armed): (SceneryKind, bool, bool)| {
        let mut w = format!("{kind:?}").to_lowercase();
        if owned {
            w += ", owned";
        }
        if armed {
            w += ", may be armed";
        }
        w
    };
    Some(format!("{copy} would not be what {from} is in the game ({} instead of {}): the game tells a class's kind by its name. Duplicate refused.", words(is), words(was)))
}

/// What a duplicate made: the new class's id and the tables its entries were copied to.
#[derive(Debug, PartialEq, Eq)]
pub struct Copied {
    pub id: String,
    pub tables: Vec<String>,
}

impl Copied {
    /// The status line after the duplicate of `from`.
    pub fn status(&self, from: &str) -> String {
        let id = &self.id;
        match self.tables.as_slice() {
            [] => format!("{id} is based on {from} and uses its model; save to add it to the mod."),
            t => format!("{id} is based on {from} and uses its model, with a copy of its entries in {}; save to add it to the mod.", t.join(", ")),
        }
    }
}

/// Duplicates the class `from` of the project: a new class based on it ([`new_ship_extending`], not an undo step, saved with the next
/// save) under [`copy_name`] (no class, `ships/` folder or class table has it), refused when the engine would classify it otherwise
/// ([`refusal`]). The original's entries in the class tables ([`class_tables`], as the project sees them now) are copied under the
/// new name as one undo step. A scenery class that names no `scene` gets the model the maps pair the original with
/// (`authoring::scenery_types`), so the scenery browser offers the copy with the original's model (PROVISIONAL: a map object's
/// `scene` and a class's `scene` are the same model name, `<scene>.glb` under `models/`, as the engine looks both up).
pub fn duplicate_class(project: &mut Project, from: &str) -> Result<Copied, String> {
    let tables: Vec<(&str, Value)> = class_tables().into_iter().map(|t| (t, project.view(t))).collect();
    let mut taken: Vec<String> = crate::ships_panel::project_ship_ids(project);
    taken.extend(tables.iter().flat_map(|(_, v)| v.as_object().into_iter().flat_map(|o| o.keys().cloned())));
    // a folder `ships/<name>` without a ship.json is taken too: a failed copy drops its folder, which must hold nothing but the copy
    for dir in [Some(&project.dir), Some(&project.root), project.import.as_ref()].into_iter().flatten() {
        taken.extend(std::fs::read_dir(dir.join("ships")).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()));
    }
    let taken: Vec<&str> = taken.iter().map(String::as_str).collect();
    let id = copy_name(from, &taken);
    let from_ship = project.view(&ship_rel(from));
    if !from_ship.is_object() {
        return Err(format!("{from}: no ship class to duplicate"));
    }
    let mut copy_ship = from_ship.clone();
    for (k, v) in parent_folder_keys(project, from, &from_ship) {
        copy_ship[k] = v;
    }
    let scenery = class_role(&project.root, from, &from_ship) != ClassRole::Ship;
    let scene = if scenery && !from_ship["scene"].is_string() {
        openprocyon::authoring::scenery_types(&project.root).into_iter().find(|t| t.name == from).and_then(|t| t.scenes.into_iter().next())
    } else {
        None
    };
    if let Some(s) = &scene {
        copy_ship["scene"] = json!(s);
    }
    if let Some(why) = refusal(project, from, &from_ship, &id, &copy_ship) {
        return Err(why);
    }
    new_ship_extending(project, &id, from)?;
    if let (Some(s), Some(doc)) = (&scene, project.docs.iter_mut().find(|d| d.rel == ship_rel(&id))) {
        // part of the creation, as the parent's folder keys: not an undo step
        doc.edited["scene"] = json!(s);
    }
    let steps: Vec<(String, Vec<Edit>)> =
        tables.iter().filter_map(|(t, v)| v.get(from).filter(|e| !e.is_null()).map(|e| (t.to_string(), vec![Edit::set(pointer(&[id.as_str()]), e.clone())]))).collect();
    let copied: Vec<String> = steps.iter().map(|(t, _)| t.clone()).collect();
    if let Err(e) = project.do_group(&format!("Copy {from}'s entries to {id}"), steps) {
        let _ = project.delete_own_folder(&format!("ships/{id}"));
        return Err(format!("{id} was not made: {e}"));
    }
    Ok(Copied { id, tables: copied })
}

/// The class tables with an entry for `id` that your game's table does not have (what a duplicate copied there, #79), as the
/// project sees them now: removed with the class when it is deleted, so no table keeps an entry for a class that is gone.
pub fn own_entries(project: &Project, id: &str) -> Vec<&'static str> {
    let game_has = |t: &str| project.import.as_deref().and_then(|i| openprocyon::authoring::read_merged(i, t).ok()).is_some_and(|v| v.get(id).is_some());
    class_tables().into_iter().filter(|t| project.view(t).get(id).is_some() && !game_has(t)).collect()
}

/// Removes the entries [`own_entries`] of `id`, as one undo step (none when there are none).
pub fn remove_entries(project: &mut Project, id: &str) -> Result<Vec<&'static str>, String> {
    let tables = own_entries(project, id);
    project.do_group(&format!("Remove {id}'s entries"), tables.iter().map(|t| (t.to_string(), vec![Edit::remove(pointer(&[id]))])).collect())?;
    Ok(tables)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    #[test]
    fn a_copy_name_keeps_the_kind_suffix_at_the_end() {
        assert_eq!(copy_name("Asteroid_X_Armed", &[]), "Asteroid_X2_Armed");
        assert_eq!(copy_name("Asteroid_X_Armed", &["Asteroid_X2_Armed"]), "Asteroid_X3_Armed");
        assert_eq!(copy_name("Ship_Frigate_Wrecked", &[]), "Ship_Frigate2_Wrecked");
        assert_eq!(copy_name("Ship_A", &["Ship_A_copy"]), "Ship_A_copy2");
        assert_eq!(copy_name("Base_Fort", &[]), "Base_Fort_copy");
        assert_eq!(copy_name("_Armed", &[]), "_Armed_copy", "no stem: the plain copy name");
        for (from, copy) in [("Asteroid_X_Armed", copy_name("Asteroid_X_Armed", &[])), ("Ship_W_Wrecked", copy_name("Ship_W_Wrecked", &[]))] {
            assert_eq!(name_kind(&copy), name_kind(from), "{copy} is what {from} is");
        }
        // what `_copy` at the end did: neither owned nor a wreck any more
        assert_ne!(name_kind("Asteroid_X_Armed_copy"), name_kind("Asteroid_X_Armed"));
        assert_ne!(name_kind("Ship_W_Wrecked_copy"), name_kind("Ship_W_Wrecked"));
    }

    #[test]
    fn the_class_tables_are_engine_merged_tables() {
        let t = class_tables();
        assert_eq!(t.len(), 6, "{t:?}");
        assert!(t.contains(&"data/collision.json") && t.contains(&"data/docks.json") && t.contains(&"data/scenery.json"));
    }

    fn put(dir: &Path, rel: &str, v: Value) {
        std::fs::create_dir_all(dir.join(rel).parent().unwrap()).unwrap();
        std::fs::write(dir.join(rel), v.to_string()).unwrap();
    }

    /// A synthetic import: an armed asteroid class (no model of its own, its geometry.json, a gun), a map pairing it with a scenery
    /// model, and its entries in the class tables.
    fn setup(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!("procyon-editor-class-copy-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (assets, m) = (root.join("assets"), root.join("mod"));
        put(&assets, "ships/Asteroid_Rock_Armed/ship.json", json!({"points": 0, "guns": {"M1": {"gun": "Gun_S", "arc_deg": 90}}}));
        put(&assets, "ships/Asteroid_Rock_Armed/geometry.json", json!({"Hull": {"aabb": [[-1, -1, -1], [1, 1, 1]], "tris": []}}));
        put(&assets, "ships/Ship_A/ship.json", json!({"points": 10}));
        put(&assets, "maps/m1/map.json", json!({"objects": [{"type": "Asteroid_Rock_Armed", "scene": "rock_big", "pos": [0, 0, 0]}]}));
        put(&assets, "data/collision.json", json!({"Asteroid_Rock_Armed": {"radius": 3}, "Other": {"radius": 1}}));
        put(&assets, "data/scenery.json", json!({"Asteroid_Rock_Armed": {"scene_origin": [0, 0, 1]}}));
        put(&assets, "data/weapons/guns.json", json!({"Gun_S": {"Mount Type": "Small"}}));
        std::fs::create_dir_all(&m).unwrap();
        (root, assets, m)
    }

    #[test]
    fn a_duplicated_armed_asteroid_is_an_owned_asteroid_and_the_scenery_browser_lists_it_after_the_save() {
        let (root, assets, m) = setup("asteroid");
        let mut p = Project::open(&m, Some(assets)).unwrap();
        let made = duplicate_class(&mut p, "Asteroid_Rock_Armed").unwrap();
        let id = "Asteroid_Rock2_Armed";
        assert_eq!(made, Copied { id: id.into(), tables: vec!["data/collision.json".into(), "data/scenery.json".into()] });
        // unsaved, it is listed at once, as an asteroid (#77)
        assert!(crate::ships_panel::project_ship_ids(&p).contains(&id.to_string()));
        let roles = crate::ships_panel::project_class_roles(&p);
        assert_eq!(crate::ships_panel::role_of(&roles, id), ClassRole::Scenery(SceneryKind::Asteroid));
        assert_eq!(p.doc(&ship_rel(id)).unwrap().edited["scene"], "rock_big", "the model the maps draw the original with");
        // the table copies are one undo step, redone whole
        assert_eq!(p.undo_label(), Some("Copy Asteroid_Rock_Armed's entries to Asteroid_Rock2_Armed"));
        p.undo();
        assert!(p.view("data/collision.json").get(id).is_none() && p.view("data/scenery.json").get(id).is_none());
        p.redo();
        assert_eq!(p.view("data/collision.json")[id], json!({"radius": 3}));
        let report = p.save();
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        // what the editor uses after the save: the rebuilt overlay
        let t = openprocyon::authoring::scenery_types(&p.root).into_iter().find(|t| t.name == id).expect("the engine lists the copy");
        assert_eq!((t.kind, t.takes_owner, t.armed, t.has_collision, t.has_origin), (SceneryKind::Asteroid, true, true, true, true));
        let cat = crate::map::catalogue::scan(&p.root);
        let c = cat.find(id).expect("the scenery browser lists the copy");
        assert_eq!(c.scene(), Some("rock_big"), "placed with the original's model");
        assert_eq!(crate::ships_panel::role_of(&crate::ships_panel::project_class_roles(&p), id), ClassRole::Scenery(SceneryKind::Asteroid));
        // a second copy takes the next number
        assert_eq!(duplicate_class(&mut p, "Asteroid_Rock_Armed").unwrap().id, "Asteroid_Rock3_Armed");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_deleted_copy_takes_its_entries_a_folder_name_is_taken_and_a_copy_no_table_names_is_still_offered() {
        let (root, assets, m) = setup("delete");
        put(&assets, "ships/Base_Fort/ship.json", json!({"points": 0}));
        put(&assets, "maps/m2/map.json", json!({"objects": [{"type": "Base_Fort", "scene": "fort", "pos": [0, 0, 0]}]}));
        // a folder of the mod's with no ship.json: not a name a copy takes (a failed copy drops its folder)
        put(&m, "ships/Asteroid_Rock2_Armed/note.txt", json!("mine"));
        let mut p = Project::open(&m, Some(assets)).unwrap();
        let id = duplicate_class(&mut p, "Asteroid_Rock_Armed").unwrap().id;
        assert_eq!(id, "Asteroid_Rock3_Armed");
        assert_eq!(own_entries(&p, &id), ["data/collision.json", "data/scenery.json"]);
        assert!(own_entries(&p, "Asteroid_Rock_Armed").is_empty(), "your game's entries are not the class's own");
        assert!(crate::ships_panel::delete_confirm(&p, &id).notes.iter().any(|n| n.contains("data/collision.json")));
        crate::ships_panel::delete_ship(&mut p, &id).unwrap();
        assert!(p.view("data/collision.json").get(&id).is_none() && p.view("data/scenery.json").get(&id).is_none());
        assert!(p.view("data/collision.json").get("Asteroid_Rock_Armed").is_some());
        // a scenery class only the maps name: its copy has no table entry and is offered by the scene it names
        let fort = duplicate_class(&mut p, "Base_Fort").unwrap();
        assert!(fort.tables.is_empty());
        assert!(p.save().errors.is_empty());
        let cat = crate::map::catalogue::scan(&p.root);
        assert_eq!(cat.find(&fort.id).and_then(|c| c.scene()), Some("fort"));
        assert!(cat.find(&id).is_none(), "no table keeps the deleted copy");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_ship_copy_copies_no_table_and_a_name_the_engine_reads_otherwise_is_refused() {
        let (root, assets, m) = setup("ship");
        let mut p = Project::open(&m, Some(assets)).unwrap();
        let made = duplicate_class(&mut p, "Ship_A").unwrap();
        assert_eq!(made, Copied { id: "Ship_A_copy".into(), tables: vec![] });
        assert!(p.doc(&ship_rel("Ship_A_copy")).unwrap().edited.get("scene").is_none(), "a ship gets no scene");
        let ship = p.view(&ship_rel("Asteroid_Rock_Armed"));
        let why = refusal(&p, "Asteroid_Rock_Armed", &ship, "Asteroid_Rock_Armed_copy", &ship).expect("no longer owned");
        assert!(why.contains("Duplicate refused") && why.contains("owned"), "{why}");
        assert_eq!(refusal(&p, "Asteroid_Rock_Armed", &ship, "Asteroid_Rock2_Armed", &ship), None);
        let _ = std::fs::remove_dir_all(root);
    }
}
