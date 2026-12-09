//! A ship's name in game, as one field: the ship's `display_name` (a string id) and that id's text in the mod's
//! `menu/strings.json`, written together as one undo step. The engine's rule (docs/modding.md "Strings and names"): the string table
//! is one flat object, id to text, that a mod's file merges into key by key; the menus show the text of the ship's `display_name`.

use openprocyon::authoring::{RETAIL_STRING_PREFIX, mod_string_id, shown_ship_name};
use serde_json::Value;

use crate::edit::{Edit, pointer};
use crate::project::Project;
use crate::ships_panel::ship_rel;

/// The string table a ship's `display_name` is looked up in.
pub const STRINGS_REL: &str = "menu/strings.json";

/// The prefix of the string ids earlier editors gave ship names (`MODSHIP_<ship>_NAME`): still read as the mod's own.
const OLD_PREFIX: &str = "MODSHIP_";

/// The mod's id (`mod.json` `id`, as edited), else its folder's name: what keeps two mods' string ids apart.
fn mod_id(project: &mut Project) -> String {
    let from_meta = project.open_doc("mod.json").ok().and_then(|i| project.docs[i].edited.get("id").and_then(Value::as_str).map(String::from));
    from_meta.filter(|s| !s.trim().is_empty()).unwrap_or_else(|| project.dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())
}

/// The string id the editor gives ship `id`'s name in the mod `mod_id`: the engine's [`mod_string_id`] of `<id>_NAME`
/// (`MOD_<MOD ID>_<SHIP>_NAME`), which no retail id has.
pub fn derived_key(mod_id: &str, id: &str) -> String {
    mod_string_id(mod_id, &format!("{id}_NAME"))
}

/// The ship's name as the game shows it: the text of its `display_name` in the string table as edited (the game's table merged with
/// the mod's). `None`: no `display_name`, or no text for it.
pub fn current(project: &mut Project, id: &str) -> Option<String> {
    let ship = project.open_doc(&ship_rel(id)).ok()?;
    let key = project.docs[ship].edited.get("display_name")?.as_str()?.to_string();
    let strings = project.open_doc(STRINGS_REL).ok()?;
    project.docs[strings].edited.get(&key)?.as_str().map(String::from)
}

/// The name the game's menus show for ship `id` (the engine's [`shown_ship_name`]): [`current`], else the id made readable.
pub fn shown(project: &mut Project, id: &str) -> String {
    let key = project.open_doc(&ship_rel(id)).ok().and_then(|i| project.docs[i].edited.get("display_name").and_then(Value::as_str).map(String::from));
    match project.open_doc(STRINGS_REL) {
        Ok(i) => shown_ship_name(id, key.as_deref(), &project.docs[i].edited),
        Err(_) => shown_ship_name(id, key.as_deref(), &Value::Null),
    }
}

/// The id the name is written under: the ship's own `display_name` when the mod gave it (not inherited from the ship below, not one
/// of the game's ids, whose text other screens may share, not the id the editor gives another ship), else [`derived_key`]. An
/// existing `MODSHIP_<ship>_NAME` id of this ship stays its own.
fn key_for(project: &mut Project, id: &str) -> Result<String, String> {
    let mod_id = mod_id(project);
    let ship = project.open_doc(&ship_rel(id))?;
    let doc = &project.docs[ship];
    let own = doc.edited.get("display_name").and_then(Value::as_str).filter(|k| doc.base.get("display_name").and_then(Value::as_str) != Some(k)).map(String::from);
    let strings = project.open_doc(STRINGS_REL)?;
    let retail = |k: &str| k.starts_with(RETAIL_STRING_PREFIX) || project.docs[strings].base.get(k).is_some();
    Ok(match own {
        Some(k) if !k.is_empty() && !retail(&k) && !another_ships_key(&k, &mod_id, id) => k,
        _ => {
            let key = derived_key(&mod_id, id);
            // two ids that differ only in case or punctuation (`Ship-A`, `Ship_A`) give the same id: the second keeps its own
            if used_by_another(project, &mod_id, &key, id) { format!("{OLD_PREFIX}{id}_NAME") } else { key }
        }
    })
}

/// Whether a ship other than `id` (of the merged view or open unsaved) already has `key` as its `display_name`.
fn used_by_another(project: &mut Project, mod_id: &str, key: &str, id: &str) -> bool {
    let on_disk = std::fs::read_dir(project.root.join("ships")).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok());
    let open = project.docs.iter().filter_map(|d| d.rel.strip_prefix("ships/")?.strip_suffix("/ship.json").map(str::to_string));
    let mut others: Vec<String> = on_disk.chain(open).filter(|o| o != id && derived_key(mod_id, o) == key).collect();
    others.dedup();
    others.into_iter().any(|o| project.open_doc(&ship_rel(&o)).is_ok_and(|i| project.docs[i].edited.get("display_name").and_then(Value::as_str) == Some(key)))
}

/// Whether `key` is the id [`derived_key`] (or an earlier editor, `MODSHIP_<ship>_NAME`) gives a ship other than `id` (a
/// `display_name` typed or copied from that ship): writing under it would rename that ship too.
fn another_ships_key(key: &str, mod_id: &str, id: &str) -> bool {
    let ours = mod_string_id(mod_id, "");
    let named = |prefix: &str, own: &str| key != own && key.starts_with(prefix) && key.ends_with("_NAME");
    named(&ours, &derived_key(mod_id, id)) || named(OLD_PREFIX, &format!("{OLD_PREFIX}{id}_NAME"))
}

/// Sets the ship's name in game to `text`: its `display_name` and the text in the mod's string table, as one undo step.
pub fn set(project: &mut Project, id: &str, text: &str) -> Result<(), String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("A ship's name cannot be empty.".into());
    }
    let key = key_for(project, id)?;
    let rel = ship_rel(id);
    let i = project.open_doc(&rel)?;
    let ship_edits = match project.docs[i].edited.get("display_name").and_then(Value::as_str) == Some(key.as_str()) {
        true => vec![],
        false => vec![Edit::set("/display_name", Value::String(key.clone()))],
    };
    project.do_group(&format!("Name {id}"), vec![(rel, ship_edits), (STRINGS_REL.to_string(), vec![Edit::set(pointer(&[&key]), Value::String(text.to_string()))])])
}

#[cfg(test)]
mod tests {
    use super::*;
    use openprocyon::authoring::{Level, check_mod, read_merged};
    use serde_json::json;
    use std::path::Path;

    fn write(dir: &Path, rel: &str, v: &Value) {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, serde_json::to_string_pretty(v).unwrap()).unwrap();
    }

    #[test]
    fn the_name_writes_display_name_and_its_string_in_one_step_and_the_mod_checks_clean() {
        let root = std::env::temp_dir().join(format!("procyon-editor-shipname-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (assets, m) = (root.join("assets"), root.join("mod"));
        // synthetic import: one ship named through a game id, one with no name
        write(&assets, "ships/Ship_A/ship.json", &json!({"race": "Navy", "points": 10, "display_name": "IDGS_A"}));
        write(&assets, "ships/Ship_B/ship.json", &json!({"race": "Navy", "points": 5}));
        write(&assets, STRINGS_REL, &json!({"IDGS_A": "Alpha"}));
        for id in ["Ship_A", "Ship_B"] {
            std::fs::write(assets.join(format!("ships/{id}/model.glb")), crate::ship_view::test_glb::synthetic()).unwrap();
        }
        write(&m, "mod.json", &json!({"id": "t", "name": "T", "format": 1}));
        let mut p = Project::open(&m, Some(assets.clone())).unwrap();
        assert_eq!(current(&mut p, "Ship_A").as_deref(), Some("Alpha"), "an original ship shows the game's text");
        assert_eq!(current(&mut p, "Ship_B"), None);

        // an original ship named through a game id gets an id of its own: the game's text is not changed
        set(&mut p, "Ship_A", "Alpha Prime").unwrap();
        assert_eq!(current(&mut p, "Ship_A").as_deref(), Some("Alpha Prime"));
        assert_eq!(p.undo_label(), Some("Name Ship_A"));
        p.undo();
        assert_eq!(current(&mut p, "Ship_A").as_deref(), Some("Alpha"), "one undo takes back both files");
        assert!(p.dirty_rels().is_empty(), "{:?}", p.dirty_rels());
        p.redo();
        set(&mut p, "Ship_B", "Bravo").unwrap();
        // a second name keeps the id the mod gave
        set(&mut p, "Ship_B", "Bravo II").unwrap();
        assert!(set(&mut p, "Ship_B", "  ").is_err());
        let report = p.save();
        assert!(report.errors.is_empty(), "{:?}", report.errors);

        let strings = read_merged(&m, STRINGS_REL).unwrap();
        for (id, text) in [("Ship_A", "Alpha Prime"), ("Ship_B", "Bravo II")] {
            let ship = read_merged(&p.root, &ship_rel(id)).unwrap();
            let key = ship["display_name"].as_str().unwrap();
            assert_eq!(key, derived_key("t", id));
            assert!(key.starts_with("MOD_T_") && !key.starts_with(RETAIL_STRING_PREFIX), "{key}");
            assert_eq!(strings[key], text, "ship.json and strings.json agree for {id}");
        }
        assert!(strings.get("IDGS_A").is_none(), "the mod's table holds only its own ids: {strings}");
        let errors: Vec<_> = check_mod(&m, Some(&assets)).into_iter().filter(|f| f.level == Level::Error).collect();
        assert!(errors.is_empty(), "{errors:#?}");
        drop(p);

        // `Ship-A` gives the same derived id as `Ship_A`, which already holds it: it gets an id of its own
        write(&m, "ships/Ship-A/ship.json", &json!({"race": "Navy", "points": 3}));
        let mut p = Project::open(&m, Some(assets.clone())).unwrap();
        assert_eq!(derived_key("t", "Ship-A"), derived_key("t", "Ship_A"));
        set(&mut p, "Ship-A", "Dash").unwrap();
        assert_eq!(current(&mut p, "Ship-A").as_deref(), Some("Dash"));
        assert_eq!(current(&mut p, "Ship_A").as_deref(), Some("Alpha Prime"), "the other ship keeps its name");
        set(&mut p, "Ship-A", "Dash II").unwrap();
        assert_eq!(current(&mut p, "Ship_A").as_deref(), Some("Alpha Prime"), "and a second rename keeps it apart");
        drop(p);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn another_ships_name_id_is_not_reused_and_an_old_id_of_its_own_stays() {
        assert_eq!(derived_key("my-mod", "Ship_C"), "MOD_MY_MOD_SHIP_C_NAME");
        assert!(another_ships_key("MOD_T_SHIP_B_NAME", "t", "Ship_C"));
        assert!(!another_ships_key("MOD_T_SHIP_C_NAME", "t", "Ship_C"));
        assert!(another_ships_key("MODSHIP_Ship_B_NAME", "t", "Ship_C"));
        assert!(!another_ships_key("MODSHIP_Ship_C_NAME", "t", "Ship_C"), "the id an earlier editor gave this ship is its own");
        assert!(!another_ships_key("MY_NAME", "t", "Ship_C"));
    }
}
