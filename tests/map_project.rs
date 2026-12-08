//! Maps as project documents on synthetic data made here (no game content): list, open merged, new, move, undo, save as a diff,
//! keyed add and delete on an extending map (T4) and its refusals, and the write guard. Saved files are checked against the engine's own
//! overlay, as Phase 3's diff tests are.

use openprocyon::authoring::read_merged;
use openprocyon_editor::map::doc::{self, Array};
use openprocyon_editor::map::project::{
    Change, add_entry, can_delete_map, change_entries, delete_entry, delete_map, list_maps, map_delete_confirm, map_rel, merged_view, move_entry, new_map, open_map,
};
use openprocyon_editor::project::{Project, keyed};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

fn put(root: &Path, rel: &str, v: &Value) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, serde_json::to_string_pretty(v).unwrap()).unwrap();
}

fn read(root: &Path, rel: &str) -> Value {
    serde_json::from_slice(&std::fs::read(root.join(rel)).unwrap()).unwrap()
}

fn red() -> Value {
    json!({
        "name": "Red", "world_half": 1500.0,
        "objects": [
            {"type": "Isle_A", "id": 1, "pos": [0.0, 0.0, 0.0], "scene": "Isle_A"},
            {"type": "Rock_B", "id": 2, "pos": [10.0, 20.0]},
            {"type": "Rock_B", "id": 3, "pos": [30.0, 40.0, 5.0]}
        ],
        "players": [{"name": "P1", "start": [100.0, 0.0, 0.0], "playable": true}]
    })
}

/// (root, import, mod folder): the import has maps `red` and `blue`, the mod folder is empty.
fn setup(name: &str) -> (PathBuf, PathBuf, PathBuf) {
    let root = std::env::temp_dir().join(format!("ope-map-project-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (assets, m) = (root.join("assets"), root.join("mod"));
    put(&assets, "maps/red/map.json", &red());
    put(&assets, "maps/blue/map.json", &json!({"name": "Blue", "objects": []}));
    std::fs::create_dir_all(&m).unwrap();
    (root, assets, m)
}

fn files_under(dir: &Path) -> Vec<(String, Vec<u8>)> {
    fn walk(d: &Path, root: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        for e in std::fs::read_dir(d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, root, out);
            } else {
                out.push((p.strip_prefix(root).unwrap().to_string_lossy().into_owned(), std::fs::read(&p).unwrap()));
            }
        }
    }
    let mut out = vec![];
    walk(dir, dir, &mut out);
    out.sort();
    out
}

#[test]
fn map_ids_are_plain_folder_names() {
    assert_eq!(map_rel("red").unwrap(), "maps/red/map.json");
    for bad in ["", "../x", "a/b", ".hidden", "a b", "a\\b"] {
        assert!(map_rel(bad).is_err(), "{bad}");
    }
}

#[test]
fn lists_the_mods_maps_and_the_imports() {
    let (_root, assets, m) = setup("list");
    put(&m, "maps/red/map.json", &json!({"extends": "red", "world_half": 9.0}));
    put(&m, "maps/mine/map.json", &json!({"name": "Mine"}));
    put(&m, "maps/empty/notes.txt", &json!(null));
    let p = Project::open(&m, Some(assets)).unwrap();
    let l = list_maps(&p);
    let row = |id: &str| l.iter().find(|e| e.id == id).unwrap_or_else(|| panic!("{id} in {l:?}")).clone();
    assert_eq!(l.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["blue", "mine", "red"], "sorted, folders without a map file left out");
    assert_eq!((row("red").in_mod, row("red").in_import, row("red").name.as_deref()), (true, true, Some("Red")), "the retail name shows when the mod's file has none");
    assert_eq!((row("blue").in_mod, row("blue").in_import), (false, true));
    assert_eq!((row("mine").in_mod, row("mine").in_import, row("mine").name.as_deref()), (true, false, Some("Mine")));
}

#[test]
fn a_retail_map_opens_as_the_import_has_it_and_a_mod_file_opens_merged() {
    let (_root, assets, m) = setup("open");
    let mut p = Project::open(&m, Some(assets.clone())).unwrap();
    open_map(&mut p, "red").unwrap();
    assert_eq!(merged_view(&p, "red"), Some(&red()));
    assert!(!p.doc("maps/red/map.json").unwrap().dirty);
    assert!(open_map(&mut p, "nope").is_err());
    assert!(open_map(&mut p, "../red").is_err());
    drop(p);
    // a hand-written mod file over the retail one: the engine's overlay is what is shown
    put(&m, "maps/red/map.json", &json!({"extends": "red", "world_half": 9.0, "set": {"/objects/0/pos": [1.0, 1.0, 1.0]}}));
    let mut p = Project::open(&m, Some(assets)).unwrap();
    open_map(&mut p, "red").unwrap();
    let v = merged_view(&p, "red").unwrap();
    assert_eq!((doc::world_half(v), doc::pos(&doc::objects(v)[0]), doc::objects(v).len()), (Some(9.0), Some([1.0, 1.0, 1.0]), 3));
}

#[test]
fn moves_are_keyed_entries_in_an_extends_diff_undone_and_saved_through_the_overlay() {
    let (_root, assets, m) = setup("move");
    let before_import = files_under(&assets);
    let mut p = Project::open(&m, Some(assets.clone())).unwrap();
    move_entry(&mut p, "red", Array::Objects, 1, [11.5, 22.5, 99.0]).unwrap();
    move_entry(&mut p, "red", Array::Objects, 2, [31.0, 41.0, 6.0]).unwrap();
    move_entry(&mut p, "red", Array::Players, 0, [101.0, 1.0, 0.0]).unwrap();
    assert_eq!(p.undo_label(), Some("Move players #0"));
    let v = merged_view(&p, "red").unwrap();
    assert_eq!(doc::pos(&doc::objects(v)[1]), Some([11.5, 22.5, 0.0]), "a two-number pos stays two numbers");
    assert_eq!(doc::player_start(&doc::players(v)[0]), Some([101.0, 1.0, 0.0]));
    assert_eq!(p.dirty_rels(), ["maps/red/map.json"]);

    // undo and redo go step by step
    assert_eq!(p.undo().as_deref(), Some("Move players #0"));
    assert_eq!(p.undo().as_deref(), Some("Move objects 3"));
    assert_eq!(doc::pos(&doc::objects(merged_view(&p, "red").unwrap())[2]), Some([30.0, 40.0, 5.0]));
    assert_eq!(p.redo().as_deref(), Some("Move objects 3"));
    assert_eq!(p.redo().as_deref(), Some("Move players #0"));

    let report = p.save();
    assert!(report.errors.is_empty() && report.warnings.is_empty(), "{report:?}");
    assert_eq!(report.written, ["maps/red/map.json"]);
    let file = read(&m, "maps/red/map.json");
    assert_eq!(
        file,
        json!({"extends": "red",
            "objects": [{"id": 2, "pos": [11.5, 22.5]}, {"id": 3, "pos": [31.0, 41.0, 6.0]}],
            "players": [{"name": "P1", "start": [101.0, 1.0, 0.0]}]
        }),
        "keyed lists are written as entries, never as index pointers"
    );
    // the engine's overlay agrees with the document
    let merged = read_merged(&p.root, "maps/red/map.json").unwrap();
    assert_eq!(&merged, merged_view(&p, "red").unwrap());
    assert!(!p.doc("maps/red/map.json").unwrap().dirty);
    assert!(p.save().written.is_empty(), "nothing more to write");
    // a fresh project reads the same map back
    drop(p);
    let mut p = Project::open(&m, Some(assets.clone())).unwrap();
    open_map(&mut p, "red").unwrap();
    assert_eq!(&merged, merged_view(&p, "red").unwrap());
    assert_eq!(files_under(&assets), before_import, "the import is never written");
}

#[test]
fn moving_back_to_retail_leaves_nothing_to_save_and_deletes_the_file() {
    let (_root, assets, m) = setup("moveback");
    let mut p = Project::open(&m, Some(assets)).unwrap();
    move_entry(&mut p, "red", Array::Objects, 0, [5.0, 5.0, 5.0]).unwrap();
    assert_eq!(p.save().written, ["maps/red/map.json"]);
    move_entry(&mut p, "red", Array::Objects, 0, [0.0, 0.0, 0.0]).unwrap();
    let r = p.save();
    assert_eq!((r.written.len(), r.deleted.as_slice()), (0, ["maps/red/map.json".to_string()].as_slice()));
    assert!(!m.join("maps").exists(), "the empty folders go with it");
}

#[test]
fn a_bad_move_changes_nothing() {
    let (_root, assets, m) = setup("badmove");
    let mut p = Project::open(&m, Some(assets)).unwrap();
    assert!(move_entry(&mut p, "red", Array::Objects, 9, [0.0; 3]).is_err());
    assert!(move_entry(&mut p, "red", Array::Mines, 0, [0.0; 3]).is_err());
    assert!(p.dirty_rels().is_empty() && p.undo_label().is_none());
}

#[test]
fn a_new_map_is_the_mods_own_and_saves_whole_leaving_mod_json_alone() {
    let (_root, assets, m) = setup("new");
    let (mut p, _) = Project::create(&m, Some(assets.clone())).unwrap();
    let mod_json = std::fs::read(m.join("mod.json")).unwrap();
    assert!(new_map(&mut p, "red").unwrap_err().contains("original map"));
    assert!(new_map(&mut p, "a/b").is_err());
    new_map(&mut p, "skirm").unwrap();
    assert!(new_map(&mut p, "skirm").unwrap_err().contains("already"));
    let at = add_entry(&mut p, "skirm", Array::Objects, json!({"type": "Isle_A", "scene": "Isle_A", "pos": [1.0, 2.0, 3.0]})).unwrap();
    assert_eq!(at, 0);
    add_entry(&mut p, "skirm", Array::Objects, json!({"type": "Rock_B", "id": 7, "pos": [4.0, 5.0, 6.0]})).unwrap();
    add_entry(&mut p, "skirm", Array::Objects, json!({"type": "Rock_B", "pos": [0.0, 0.0, 0.0]})).unwrap();
    add_entry(&mut p, "skirm", Array::Players, json!({"name": "P1", "start": [0.0, 0.0, 0.0]})).unwrap();
    let ids: Vec<_> = doc::objects(merged_view(&p, "skirm").unwrap()).iter().map(|e| doc::id(e).unwrap()).collect();
    assert_eq!(ids, [1, 7, 2], "ids are the next free ones");
    delete_entry(&mut p, "skirm", Array::Objects, 1).unwrap();
    assert_eq!(p.undo_label(), Some("Delete objects 7"));
    move_entry(&mut p, "skirm", Array::Objects, 1, [9.0, 9.0, 9.0]).unwrap();
    assert!(!m.join("maps").exists(), "nothing is written before the save");

    let r = p.save();
    assert!(r.errors.is_empty(), "{r:?}");
    assert_eq!(r.written, ["maps/skirm/map.json"]);
    let file = read(&m, "maps/skirm/map.json");
    assert!(file.get("extends").is_none() && file.get("set").is_none(), "a map of the mod's own is whole: {file}");
    assert_eq!(&file, merged_view(&p, "skirm").unwrap());
    assert_eq!(doc::objects(&file).len(), 2);
    assert_eq!(std::fs::read(m.join("mod.json")).unwrap(), mod_json, "mod.json is left alone");
    let l = list_maps(&p);
    assert!(l.iter().any(|e| e.id == "skirm" && e.in_mod && !e.in_import));
    // undo works after a save, and a reopened project sees the saved map
    p.undo();
    assert!(p.dirty_rels() == ["maps/skirm/map.json"]);
    drop(p);
    let mut p = Project::open(&m, Some(assets)).unwrap();
    open_map(&mut p, "skirm").unwrap();
    assert_eq!(merged_view(&p, "skirm"), Some(&file));
}

#[test]
fn add_and_delete_on_a_retail_map_are_keyed_entries_not_the_whole_list() {
    let (_root, assets, m) = setup("keyed");
    let before_import = files_under(&assets);
    let mut p = Project::open(&m, Some(assets.clone())).unwrap();
    assert_eq!(add_entry(&mut p, "red", Array::Objects, json!({"type": "X", "pos": [0.0, 0.0, 0.0]})).unwrap(), 3);
    delete_entry(&mut p, "red", Array::Objects, 1).unwrap();
    move_entry(&mut p, "red", Array::Objects, 1, [31.0, 41.0, 6.0]).unwrap();
    add_entry(&mut p, "red", Array::Players, json!({"name": "P2", "start": [1.0, 2.0, 3.0]})).unwrap();
    add_entry(&mut p, "blue", Array::Objects, json!({"type": "Y", "pos": [1.0, 1.0, 1.0]})).unwrap();
    let view = merged_view(&p, "red").unwrap().clone();
    let ids: Vec<_> = doc::objects(&view).iter().map(|e| doc::id(e).unwrap()).collect();
    assert_eq!(ids, [1, 3, 4], "the new id is the next free one");

    let r = p.save();
    assert!(r.errors.is_empty() && r.warnings.is_empty(), "{r:?}");
    let file = read(&m, "maps/red/map.json");
    assert_eq!(
        file,
        json!({
            "extends": "red",
            "objects": [{"id": 2, "$remove": true}, {"id": 3, "pos": [31.0, 41.0, 6.0]}, {"id": 4, "type": "X", "pos": [0.0, 0.0, 0.0]}],
            "players": [{"name": "P2", "start": [1.0, 2.0, 3.0]}]
        }),
        "nothing of the retail map is restated"
    );
    assert_eq!(read(&m, "maps/blue/map.json"), json!({"extends": "blue", "objects": [{"id": 1, "type": "Y", "pos": [1.0, 1.0, 1.0]}]}));
    // the merge rule applied to the file gives the document (the engine's own merge)
    let (merged, warnings) = keyed::engine_extend("maps/red/map.json", &red(), &file).unwrap();
    assert!(warnings.is_empty());
    assert_eq!(merged, view);
    // a fresh project opens the file as the same map, and has nothing to save
    drop(p);
    let mut p = Project::open(&m, Some(assets.clone())).unwrap();
    open_map(&mut p, "red").unwrap();
    assert_eq!(merged_view(&p, "red"), Some(&view));
    assert!(p.save().written.is_empty() && p.dirty_rels().is_empty());
    // undo and redo of an add and a delete
    delete_entry(&mut p, "red", Array::Objects, 2).unwrap();
    assert_eq!(doc::objects(merged_view(&p, "red").unwrap()).len(), 2);
    p.undo();
    assert_eq!(merged_view(&p, "red"), Some(&view));
    assert!(p.dirty_rels().is_empty(), "undone back to what is saved");
    // deleting a mod's own addition takes it out of the file again
    delete_entry(&mut p, "red", Array::Objects, 2).unwrap();
    p.save();
    assert_eq!(read(&m, "maps/red/map.json")["objects"], json!([{"id": 2, "$remove": true}, {"id": 3, "pos": [31.0, 41.0, 6.0]}]));
    // a deleted retail entry added back with the same id comes last: removal and entry, not the list
    let (id1, id3) = (doc::objects(&red())[0].clone(), doc::objects(&red())[2].clone());
    delete_entry(&mut p, "red", Array::Objects, 0).unwrap();
    add_entry(&mut p, "red", Array::Objects, id1.clone()).unwrap();
    p.save();
    let file = read(&m, "maps/red/map.json");
    let (merged, _) = keyed::engine_extend("maps/red/map.json", &red(), &file).unwrap();
    assert_eq!(&merged, merged_view(&p, "red").unwrap());
    assert!(file.get("merge").is_none(), "no list is written whole: {file}");
    let _ = id3;
    assert_eq!(files_under(&assets), before_import);
}

#[test]
fn add_and_delete_are_refused_where_a_keyed_merge_cannot_say_it_and_nothing_changes() {
    let (_root, assets, m) = setup("refuse");
    // retail has decoration with no id (not keyable), and teams (not keyed by the engine's rule)
    let mut map = red();
    map["objects"].as_array_mut().unwrap().push(json!({"type": "Decor", "pos": [0, 0, 0]}));
    map["teams"] = json!([{"name_id": "T1"}]);
    put(&assets, "maps/red/map.json", &map);
    let mut p = Project::open(&m, Some(assets)).unwrap();
    let e = add_entry(&mut p, "red", Array::Objects, json!({"type": "X", "pos": [0, 0, 0]})).unwrap_err();
    assert!(e.contains("has no 'id'") && e.contains("restating the whole list"), "{e}");
    assert!(delete_entry(&mut p, "red", Array::Objects, 0).is_err());
    let e = add_entry(&mut p, "red", Array::Teams, json!({"name_id": "T2"})).unwrap_err();
    assert!(e.contains("not merged by key"), "{e}");
    assert!(delete_entry(&mut p, "red", Array::Teams, 0).is_err());
    // an entry with no key, or a key the map has
    assert!(add_entry(&mut p, "red", Array::Players, json!({"start": [0, 0, 0]})).unwrap_err().contains("needs a 'name'"));
    assert!(add_entry(&mut p, "red", Array::Players, json!({"name": "P1"})).unwrap_err().contains("already"));
    assert!(add_entry(&mut p, "blue", Array::Objects, json!({"id": 5})).is_ok(), "an empty retail list is fine");
    p.undo();
    assert!(p.dirty_rels().is_empty() && p.undo_label().is_none(), "a refusal changes nothing");
    // a move is still fine, also in the list that cannot take adds
    move_entry(&mut p, "blue", Array::Objects, 0, [0.0; 3]).unwrap_err();
    move_entry(&mut p, "red", Array::Objects, 0, [1.0, 1.0, 1.0]).unwrap();
    assert_eq!(p.save().written, ["maps/red/map.json"]);
    // this map's objects have no ids, so the list cannot be keyed: the move is a set pointer as before
    assert_eq!(read(&m, "maps/red/map.json"), json!({"extends": "red", "set": {"/objects/0/pos/0": 1.0, "/objects/0/pos/1": 1.0, "/objects/0/pos/2": 1.0}}));
}

#[test]
fn a_file_that_replaces_a_list_whole_by_its_own_merge_choice_keeps_it_and_refuses_adds() {
    let (_root, assets, m) = setup("mergefalse");
    put(&m, "maps/red/map.json", &json!({"extends": "red", "merge": {"/objects": false}, "objects": [{"id": 1, "pos": [0, 0, 0]}]}));
    let mut p = Project::open(&m, Some(assets)).unwrap();
    open_map(&mut p, "red").unwrap();
    assert_eq!(doc::objects(merged_view(&p, "red").unwrap()).len(), 1, "the list replaces the retail one");
    assert!(add_entry(&mut p, "red", Array::Objects, json!({"id": 2})).unwrap_err().contains("not merged by key"));
    move_entry(&mut p, "red", Array::Objects, 0, [5.0, 5.0, 5.0]).unwrap();
    p.save();
    let file = read(&m, "maps/red/map.json");
    assert_eq!(file["merge"], json!({"/objects": false}), "the choice stays in the file");
}

#[test]
fn a_mod_inside_the_import_is_refused_by_the_guard() {
    let (_root, assets, _m) = setup("guard");
    assert!(Project::open(&assets.join("maps"), Some(assets.clone())).is_err());
    assert!(Project::create(&assets.join("mymod"), Some(assets.clone())).is_err());
    assert!(!assets.join("mymod").exists());
}

#[test]
fn a_group_move_and_turn_is_one_undo_step_and_saves_as_keyed_entries() {
    let (_root, assets, m) = setup("group");
    let mut p = Project::open(&m, Some(assets)).unwrap();
    let turned = [0.0, 1.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
    let changes = [
        Change { pos: Some([5.0, 6.0, 0.0]), ..Change::new(Array::Objects, 0) },
        Change { pos: Some([7.0, 8.0, 9.0]), rot: Some(turned), ..Change::new(Array::Objects, 2) },
        Change { pos: Some([1.0, 2.0, 3.0]), forward: Some([1.0, 0.0, 0.0]), ..Change::new(Array::Players, 0) },
    ];
    change_entries(&mut p, "red", "Turn 3 entries", &changes).unwrap();
    assert_eq!(p.undo_label(), Some("Turn 3 entries"));
    change_entries(&mut p, "red", "Nothing", &[]).unwrap();
    assert_eq!(p.undo_label(), Some("Turn 3 entries"), "no change, no step");
    assert!(change_entries(&mut p, "red", "Bad", &[Change::new(Array::Mines, 4)]).is_err());
    let v = merged_view(&p, "red").unwrap();
    assert_eq!(doc::pos(&doc::objects(v)[0]), Some([5.0, 6.0, 0.0]));
    assert_eq!(doc::rot(&doc::objects(v)[2]), Some(turned));
    assert_eq!(doc::player_forward(&doc::players(v)[0]), Some([1.0, 0.0, 0.0]));
    assert!(p.save().errors.is_empty());
    let file = read(&m, "maps/red/map.json");
    assert_eq!(file["extends"], "red");
    // keyed entries (by id): an entry that gains a key (a rock that had no `rot`) carries it, one that only moves carries its `pos`
    assert!(file.get("set").is_none(), "{file}");
    let by_id = |id: i64| file["objects"].as_array().unwrap().iter().find(|e| e["id"] == id).cloned().unwrap_or_default();
    assert_eq!(by_id(3)["rot"], json!(turned), "{file}");
    assert_eq!(by_id(1)["pos"][0], 5.0, "{file}");
    p.undo();
    assert!(p.undo_label().is_none(), "one step took all of it back");
    assert_eq!(doc::pos(&doc::objects(merged_view(&p, "red").unwrap())[0]), Some([0.0, 0.0, 0.0]));
}

/// A map only the mod has is deleted with its whole folder (its mission too), the campaign order loses its id in the same step, and
/// what is based on it is named and left alone; one of your game's maps (changed by the mod or not) is never deleted.
#[test]
fn a_map_only_the_mod_has_is_deleted_with_its_folder_and_an_original_one_never() {
    use openprocyon_editor::edit::Edit;
    let (root, assets, m) = setup("delete");
    let before = files_under(&assets);
    put(&m, "mod.json", &json!({"id": "t", "name": "T", "format": 1, "missions": ["mine"]}));
    put(&m, "maps/mine/map.json", &json!({"name": "Mine", "objects": []}));
    put(&m, "maps/mine/mission.json", &json!({"players": ["P"], "ships": [], "rules": []}));
    put(&m, "maps/mine/media.json", &json!({"speech": {}, "messages": {}, "ship_names": {}}));
    put(&m, "maps/mine/sounds/line.json", &json!({}));
    put(&m, "maps/other/map.json", &json!({"extends": "mine", "name": "Other"}));
    put(&m, "maps/red/map.json", &json!({"extends": "red", "name": "Red again"}));
    put(&m, "maps/mission01/map.json", &json!({"name": "an original mission's id"}));
    let mut p = Project::open(&m, Some(assets.clone())).unwrap();
    assert!(!can_delete_map(&p, "red") && !can_delete_map(&p, "blue") && !can_delete_map(&p, "mission01") && !can_delete_map(&p, "nope"));
    assert!(delete_map(&mut p, "red").is_err() && m.join("maps/red/map.json").is_file(), "the mod's change to an original map stays");
    assert!(can_delete_map(&p, "mine"));
    let c = map_delete_confirm(&p, "mine");
    assert_eq!(c.title, "Delete map mine?");
    assert_eq!(c.files, ["maps/mine/map.json", "maps/mine/media.json", "maps/mine/mission.json", "maps/mine/sounds/line.json"]);
    assert!(c.notes.iter().any(|n| n.contains("mission")) && c.notes.iter().any(|n| n.starts_with("The campaign order lists mine")), "{:?}", c.notes);
    assert_eq!(c.dependants, ["maps/other/map.json is based on it"]);
    open_map(&mut p, "mine").unwrap();
    p.do_edits("maps/mine/map.json", "Rename", vec![Edit::set("/name", json!("Mine 2"))]).unwrap();
    let files = delete_map(&mut p, "mine").unwrap();
    assert_eq!(files, c.files);
    assert!(!m.join("maps/mine").exists() && p.doc("maps/mine/map.json").is_none());
    assert!(m.join("maps/other/map.json").is_file(), "what is based on it is not deleted");
    assert!(openprocyon_editor::mission::campaign::order(&p).is_empty(), "the campaign order keeps no dangling id");
    assert!(!list_maps(&p).iter().any(|e| e.id == "mine"));
    // undo takes back the campaign step only; the map's edit went with it
    assert_eq!(p.undo_label(), Some("Remove mission mine from the campaign"));
    while p.undo().is_some() {}
    assert!(p.doc("maps/mine/map.json").is_none() && !m.join("maps/mine").exists());
    // a new map never saved has no folder: its document is dropped
    new_map(&mut p, "fresh").unwrap();
    assert!(can_delete_map(&p, "fresh") && map_delete_confirm(&p, "fresh").files.is_empty());
    assert!(delete_map(&mut p, "fresh").unwrap().is_empty() && p.doc("maps/fresh/map.json").is_none());
    assert_eq!(files_under(&assets), before, "the import is untouched");
    drop(p);
    let _ = std::fs::remove_dir_all(&root);
}
