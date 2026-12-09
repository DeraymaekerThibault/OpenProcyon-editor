//! #89: a whole modder task across tabs (a new mortar, a copy of an armed asteroid fitted with it, placed on a new map with an
//! owner), through the functions the panels call, checked by what the engine reports. No game content: the import is synthetic.

use std::path::{Path, PathBuf};

use openprocyon::authoring::{
    ClassRole, SceneryKind, check_mod, class_kind, class_role, class_tables, is_armed, overlay_into, read_map, read_merged, resolved_ship, scenery_types,
};
use openprocyon_editor::edit::{Edit, pointer};
use openprocyon_editor::project::Project;
use openprocyon_editor::ships_panel::{self, ship_rel};
use openprocyon_editor::weapons_panel::{self as w, Table};
use openprocyon_editor::{map, ship_view};
use serde_json::{Value, json};

fn put(dir: &Path, rel: &str, v: Value) {
    std::fs::create_dir_all(dir.join(rel).parent().unwrap()).unwrap();
    std::fs::write(dir.join(rel), v.to_string()).unwrap();
}

/// A gun entry with every field the engine's loader needs (our own numbers), firing `bullet`.
fn gun(mount: &str, bullet: &str, max_range: f64) -> Value {
    json!({
        "Mount Type": mount, "MuzzleSpeed": 900, "TimeBetweenBursts": 2.5, "BulletsPerBurst": 1, "DuringBurstReloadTime": 0.2,
        "EffectiveRange_Range": 100, "LongRange_Range": 200, "MaximumRange_Range": max_range,
        "EffectiveRange_AccuracyDeviation": 0.01, "LongRange_AccuracyDeviation": 0.02, "MaximumRange_AccuracyDeviation": 0.03,
        "BulletAffectedByGravity": true, "BulletTypeName_Primary": bullet,
        "visual": {"pivot": [0, 0, 0], "muzzles": [[0, 1, 0]]},
        "HorizontalRotationSpeed": 1, "VerticalRotationSpeed": 1, "VerticalMinAngle": -0.1, "VerticalMaxAngle": 0.5
    })
}

/// A bullet entry with every field the engine's loader needs; `wood` is its damage against Wood.
fn bullet(wood: [f64; 5]) -> Value {
    json!({"lifetime": 4, "impact_vol": 1, "impact_max": 2, "impact_snd": {"Wood": ["hit"]}, "damage": {"Wood": wood}})
}

/// A synthetic import: an armed asteroid class (no model of its own, its geometry.json, the scenery model it is drawn with, a gun),
/// a map pairing it with that model, its entries in the class tables, and a guns and a bullets table (a small gun and a mortar,
/// each with its bullet). Returns (temp root, import, mod folder).
fn setup(name: &str) -> (PathBuf, PathBuf, PathBuf) {
    let root = std::env::temp_dir().join(format!("procyon-editor-scenario-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (assets, m) = (root.join("assets"), root.join("mod"));
    put(
        &assets,
        "ships/Asteroid_Rock_Armed/ship.json",
        json!({"points": 0, "scene": "rock_big", "guns": {"M1": {"gun": "Gun_S", "arc_deg": 90, "pos": [0, 0, 1], "rot": [0, 0, 0]}}}),
    );
    put(&assets, "ships/Asteroid_Rock_Armed/geometry.json", json!({"Hull": {"aabb": [[-1, -1, -1], [1, 1, 1]], "tris": []}}));
    put(&assets, "ships/Ship_A/ship.json", json!({"points": 10}));
    put(&assets, "maps/m1/map.json", json!({"objects": [{"type": "Asteroid_Rock_Armed", "scene": "rock_big", "pos": [0, 0, 0]}]}));
    put(&assets, "data/collision.json", json!({"Asteroid_Rock_Armed": {"min": [-3, -3, -3], "max": [3, 3, 3]}, "Other": {"min": [-1, -1, -1], "max": [1, 1, 1]}}));
    put(&assets, "data/scenery.json", json!({"Asteroid_Rock_Armed": {"scene_origin": [0, 0, 1]}}));
    let mut mortar = gun("Heavy", "Bullet_Mortar", 600.0);
    mortar["Is Lobbing Gun"] = json!(true);
    put(&assets, "data/weapons/guns.json", json!({"Gun_S": gun("Small", "Bullet_S", 300.0), "Gun_Mortar": mortar}));
    put(&assets, "data/weapons/bullets.json", json!({"Bullet_S": bullet([1.0, 2.0, 0.0, 0.0, 0.0]), "Bullet_Mortar": bullet([10.0, 20.0, 0.0, 0.0, 0.0])}));
    std::fs::create_dir_all(&m).unwrap();
    (root, assets, m)
}

/// The Weapons tab's "New gun/bullet": an entry `name` based on `parent` ([`w::based_on_edits`]).
fn new_weapon(p: &mut Project, table: Table, name: &str, parent: &str) {
    let i = p.open_doc(table.rel()).unwrap();
    let edits = w::based_on_edits(&p.docs[i].edited, name, parent).unwrap();
    p.apply_form(table.rel(), &format!("New {} {name}", table.word()), edits, false).unwrap();
}

/// The Weapons tab's form of the entry `name` (based on another) changing one top-level field: what the tab does with the form's
/// edits ([`w::based_on_form_edits`]).
fn form_edit(p: &mut Project, table: Table, name: &str, field: &str, value: Value) {
    let i = p.open_doc(table.rel()).unwrap();
    let doc = &p.docs[i];
    let view = w::entry_view(p, doc, name);
    let (parent, parent_value) = (view.parent.clone().unwrap(), view.base.clone().unwrap());
    let (edits, warnings) = w::based_on_form_edits(&doc.edited[name], &view.shown, &parent, &parent_value, &[Edit::set(pointer(&[field]), value)]).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    p.apply_form(table.rel(), &format!("Edit {name}"), w::prefix_edits(name, edits), false).unwrap();
}

/// It asserts on outcomes (what the engine reports), and on one thing about files: the mod holds no per-class table entry for the
/// copy, which inherits the original's through `extends`.
#[test]
fn scenario_a_new_mortar_on_a_duplicated_armed_asteroid_placed_with_an_owner_loads_in_the_engine() {
    let (root, assets, m) = setup("scenario");
    // the Project tab's "New mod"
    let (mut p, _) = Project::create(&m, Some(assets.clone())).unwrap();

    // 1. Weapons tab: a new mortar based on the game's, reaching further; its own bullet, based on the mortar's, hitting harder
    new_weapon(&mut p, Table::Bullets, "Bullet_Mortar_Big", "Bullet_Mortar");
    form_edit(&mut p, Table::Bullets, "Bullet_Mortar_Big", "damage", json!({"Wood": [30.0, 40.0, 0.0, 0.0, 0.0]}));
    new_weapon(&mut p, Table::Guns, "Gun_Mortar_Long", "Gun_Mortar");
    form_edit(&mut p, Table::Guns, "Gun_Mortar_Long", "MaximumRange_Range", json!(900));
    let i = p.open_doc(Table::Guns.rel()).unwrap();
    let view = w::entry_view(&p, &p.docs[i], "Gun_Mortar_Long");
    let raw = p.docs[i].edited["Gun_Mortar_Long"].clone();
    let (pick, warnings) = w::bullet_pick_edits(&view, &raw, "Gun_Mortar_Long", "BulletTypeName_Primary", "Bullet_Mortar_Big").unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    p.apply_form(Table::Guns.rel(), "Edit Gun_Mortar_Long", pick, false).unwrap();

    // 2. Ships & bases: a copy of the armed asteroid under a free name (no Asteroid_ prefix, no _Armed suffix). Duplicate fills
    //    "New ship..." with the original and a name to change (#83); its Create makes the copy with `new_ship_extending`, as here.
    //    The 3D view fits the new mortar on its mount.
    let id = "Pebble".to_string();
    ships_panel::new_ship_extending(&mut p, &id, "Asteroid_Rock_Armed").unwrap();
    let (mut view, mut link) = (ship_view::ShipView::default(), ships_panel::Linked::default());
    ships_panel::show_in_3d(&p, &id, &mut view, &mut link).unwrap();
    view.commit("Fit Gun_Mortar_Long on M1", vec![ship_view::place::set_gun("M1", "Gun_Mortar_Long")]).unwrap();
    assert_eq!(ships_panel::sync_view(&mut p, &mut view, &link), None);
    let report = p.save();
    assert!(report.errors.is_empty(), "{:?}", report.errors);

    // 3. Maps: a new map, the copy placed from the scenery browser, belonging to the first player; saved
    map::project::new_map(&mut p, "scenario").unwrap();
    let owners = map::owner::owners(&mut p, "scenario");
    assert!(!owners.names().is_empty(), "a new map has players");
    let found = map::catalogue::scan(&p.root).find(&id).cloned().expect("the scenery browser lists the copy");
    assert_eq!(found.scene(), Some("rock_big"), "placed with the original's model");
    let placed = map::owner::place_scenery(&mut p, "scenario", &found, [50.0, 0.0], Some(0)).unwrap();
    let report = p.save();
    assert!(report.errors.is_empty(), "{:?}", report.errors);

    // the copy is one small file: no per-class table of the mod has an entry for it, and its ship.json names no model or geometry
    // (the parent's geometry.json comes through `extends`)
    for rel in class_tables() {
        let file: Value = std::fs::read(m.join(rel)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
        assert!(file.get(&id).is_none(), "{rel} of the mod has an entry for {id}");
    }
    let file: Value = serde_json::from_slice(&std::fs::read(m.join(ship_rel(&id))).unwrap()).unwrap();
    assert!(file.get("model").is_none() && file.get("geometry").is_none(), "{file}");

    // 4. the engine's mod check: no problems
    let findings = check_mod(&m, Some(&assets));
    assert!(findings.is_empty(), "{:#?}", findings.iter().map(|f| format!("{:?} {} {} {}", f.level, f.file, f.path, f.message)).collect::<Vec<_>>());

    // 5. the overlay the game builds, read back with the engine
    let game = root.join("game");
    overlay_into(&assets, std::slice::from_ref(&m), &game).unwrap();
    let map = read_map(&game, "scenario").unwrap();
    let object = &map["objects"][placed];
    assert_eq!((object["type"].as_str(), object["player"].as_i64()), (Some(id.as_str()), Some(0)), "placed, owned by player 0");
    let t = scenery_types(&game).into_iter().find(|t| t.name == id).expect("the engine lists the placed type");
    assert_eq!((t.kind, t.takes_owner, t.armed), (SceneryKind::Asteroid, true, true));
    assert!(t.has_collision && t.has_origin, "the original's collision and scene origin, inherited: {:?}", t.tables);
    let class = read_merged(&game, &ship_rel(&id)).unwrap();
    let kind = class_kind(&game, &id, &class);
    assert_eq!((kind.kind, kind.takes_owner, kind.armed), (SceneryKind::Asteroid, true, true));
    assert!(is_armed(&game, &id, Some(&class)));
    assert_eq!(class_role(&game, &id, &class), ClassRole::Scenery(SceneryKind::Asteroid));
    let ship = resolved_ship(&game, &id).unwrap();
    assert!(ship.mounts.iter().any(|mount| mount.gun == "Gun_Mortar_Long"), "{:?}", ship.mounts);
    // the loader's guns and bullets: the new mortar's own value, the rest through `extends`
    let (guns, bullets) = openprocyon::data::load_weapons(&game);
    let (g, parent) = (&guns["Gun_Mortar_Long"], &guns["Gun_Mortar"]);
    assert_eq!(g.range[2], 900.0, "the changed value");
    assert_eq!((g.mount_type.as_deref(), g.lob, g.range[0]), (parent.mount_type.as_deref(), parent.lob, parent.range[0]), "the mortar's, inherited");
    assert_eq!((g.mount_type.as_deref(), g.lob.is_some(), g.range[0]), (Some("Heavy"), true, 100.0), "the fixture's mortar values, read");
    assert_eq!(g.bullet, "Bullet_Mortar_Big");
    let (b, bp) = (&bullets["Bullet_Mortar_Big"], &bullets["Bullet_Mortar"]);
    assert_eq!(b.damage["Wood"], [30.0, 40.0, 0.0, 0.0, 0.0]);
    assert_eq!((b.lifetime, bp.lifetime), (4.0, 4.0), "inherited");
    let _ = std::fs::remove_dir_all(root);
}
