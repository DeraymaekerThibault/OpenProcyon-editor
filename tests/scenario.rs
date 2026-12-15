//! #89: a whole modder task across tabs (a new mortar, a copy of an armed asteroid fitted with it, placed on a new map with an
//! owner), through the functions the panels call, checked by what the engine reports. No game content: the import is synthetic.

use std::path::{Path, PathBuf};

use openprocyon::authoring::{
    ClassRole, SceneryKind, check_mod, class_kind, class_role, class_tables, is_armed, overlay_into, read_map, read_merged, resolved_ship, scenery_types, split_group,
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
/// a ship class (its geometry.json and one mount with the small gun), a map pairing the asteroid with its model, the asteroid's
/// entries in the class tables, and a guns and a bullets table (a small gun and a mortar, each with its bullet). Returns (temp root,
/// import, mod folder).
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
    put(&assets, "ships/Ship_A/ship.json", json!({"points": 10, "guns": {"M1": {"gun": "Gun_S", "arc_deg": 90, "pos": [0, 0, 1], "rot": [0, 0, 0]}}}));
    put(&assets, "ships/Ship_A/geometry.json", json!({"Hull": {"aabb": [[-1, -1, -1], [1, 1, 1]], "tris": []}}));
    put(&assets, "maps/m1/map.json", json!({"objects": [{"id": 1, "type": "Asteroid_Rock_Armed", "scene": "rock_big", "pos": [0, 0, 0]}]}));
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
    let t = scenery_types(&game).0.into_iter().find(|t| t.name == id).expect("the engine lists the placed type");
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

/// #96: a whole modder task across tabs (a new ship based on one of the game's, one value changed and one gun swapped, used in a new
/// mission for a player with a rule that names it), through the functions the panels call, checked by what the engine reports.
///
/// No step needs a hand-written file. Where a widget hands the panel an edit (the ship form's field, a rule item's field), the test
/// writes that one edit itself, as the first scenario does for the weapons form. "New mission" puts the mission on the import's map
/// `m1`, picked from the Maps tab's list as its "On map" picker offers it (#98).
#[test]
fn scenario_a_new_ship_used_in_a_new_mission_checks_and_loads_in_the_engine() {
    use openprocyon_editor::mission::doc as mdoc;
    use openprocyon_editor::mission::doc::MediaTable;
    use openprocyon_editor::mission::project::{self as mproject, NewMission};
    use openprocyon_editor::mission::rules::{self, Target};
    use openprocyon_editor::mission::rules_view as rv;
    use openprocyon_editor::mission::{ships, speech};
    use openprocyon_editor::schema_form::{self as sf, Schema};

    let (root, assets, m) = setup("mission");
    // a sound folder in the import, so that both checks look sounds up (a placeholder file of our own, not a sound)
    std::fs::create_dir_all(assets.join("sound/fx")).unwrap();
    std::fs::write(assets.join("sound/fx/beep.ogg"), b"placeholder").unwrap();
    // and m1's scenery model, so that the mission on m1 is checked without a missing model (a placeholder file too, not a model)
    std::fs::create_dir_all(assets.join("models")).unwrap();
    std::fs::write(assets.join("models/rock_big.glb"), b"placeholder").unwrap();
    let (mut p, _) = Project::create(&m, Some(assets.clone())).unwrap();

    // 1. Ships & bases: "New ship..." based on Ship_A; its form changes the points; the 3D view fits the mortar on M1. Not saved yet.
    let id = "Ship_A_Mk2".to_string();
    ships_panel::new_ship_extending(&mut p, &id, "Ship_A").unwrap();
    p.apply_form(&ship_rel(&id), &format!("Edit {id}"), vec![Edit::set(pointer(&["points"]), json!(25))], false).unwrap();
    let (mut view, mut link) = (ship_view::ShipView::default(), ships_panel::Linked::default());
    ships_panel::show_in_3d(&p, &id, &mut view, &mut link).unwrap();
    view.commit("Fit Gun_Mortar on M1", vec![ship_view::place::set_gun("M1", "Gun_Mortar")]).unwrap();
    assert_eq!(ships_panel::sync_view(&mut p, &mut view, &link), None);

    // 2. Missions tab: "New mission" on the map m1 of the import (from the Maps tab's list, which "On map" offers), the human's
    // player Navy, the ending "Survive a time to win" for Navy
    let mid = "pebble_run";
    let on_map = map::project::list_maps(&p).into_iter().find(|m| m.id == "m1" && m.in_import && !m.in_mod).expect("the import's map m1 is listed").id;
    let ask = NewMission { human: "Navy".into(), ending: Some("survive".into()), params: [("group".to_string(), "Navy".to_string())].into() };
    mproject::new_mission_asked(&mut p, mid, Some(&on_map), &ask).unwrap();
    // the ships section: its type picker offers the new, unsaved ship; "Add ship" adds one of it for Navy
    let types = ships::ship_types(&p);
    assert!(types.contains(&id), "the type picker offers the unsaved ship: {types:?}");
    let mission = mproject::merged_mission(&p, mid).unwrap().clone();
    let (ty, owner) = ships::new_ship_defaults(&mission, &types, &ships_panel::mod_ship_ids(&p)).expect("Add ship is offered");
    assert_eq!(owner, "Navy");
    assert_eq!(ty, id, "Add ship starts with the mod's own new class, so the type picker is not needed");
    let at = ships::add_ship(&mut p, mid, &ty, &owner).unwrap();
    let ship_name = mdoc::ships(mproject::merged_mission(&p, mid).unwrap())[at][mdoc::SHIP_NAME].as_str().unwrap().to_string();
    // the rules view: "New rule", renamed; "Add condition" Group Destroyed, its group field set to Navy's new ship; "Add action" End
    // Game, its message a new entry of the Messages section
    let rel = mproject::rules_rel(&p, mid).unwrap();
    let t = Target::of(&rel);
    let schema = Schema::engine();
    let r = rv::add_rule(&mut p, mid, &rel).unwrap();
    rv::rename_rule(&mut p, &rel, r, "Flagship lost").unwrap();
    rules::add_item(&mut p, &t, r, true, sf::new_item(schema.find(true, "Group Destroyed").expect("a Type of the rule schema"))).unwrap();
    let field = |list: bool, name: &str| format!("{}{}", mdoc::rule_item_pointer(r, list, 0), pointer(&[name]));
    let spec = sf::join_spec("Navy", Some(&ship_name));
    p.apply_form(&rel, "Edit condition", vec![Edit::set(field(true, "Group Name"), json!(spec))], false).unwrap();
    speech::add_entry(&mut p, mid, MediaTable::Messages, "flagship_lost").unwrap();
    speech::set_field(&mut p, mid, MediaTable::Messages, "flagship_lost", None, Some(json!("The flagship is lost."))).unwrap();
    rules::add_item(&mut p, &t, r, false, sf::new_item(schema.find(false, "End Game").expect("a Type of the rule schema"))).unwrap();
    // the engine reads both messages (#103): the winner's is the same entry here
    let message = |side: &str| Edit::set(field(false, &format!("{side} - Custom Message String ID")), json!("flagship_lost"));
    p.apply_form(&rel, "Edit action", vec![message("Winner"), message("Loser")], false).unwrap();

    // 3. Save
    let report = p.save();
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    // the mission's map is m1 with the mission's id and name: it extends m1 and keeps m1's rock
    let saved: Value = serde_json::from_slice(&std::fs::read(m.join(format!("maps/{mid}/map.json"))).unwrap()).unwrap();
    assert_eq!(saved["extends"], json!("m1"), "{saved}");

    // 4. the engine's mod check, and the mission check `--check-mission` runs (on the overlay the game builds, its ships looked up there)
    let findings = check_mod(&m, Some(&assets));
    assert!(findings.is_empty(), "{:#?}", findings.iter().map(|f| format!("{:?} {} {} {}", f.level, f.file, f.path, f.message)).collect::<Vec<_>>());
    let game = root.join("game");
    overlay_into(&assets, std::slice::from_ref(&m), &game).unwrap();
    // `--check-mission` is `rules::cli::check_map` over the game's asset tree: `check_map_in` with the overlay to look ships and
    // sounds up in (a sound found like the game finds it: `audio::sound` over the tree's sound index)
    let sounds = openprocyon::data::AssetIndex::scan_sounds(&game);
    let sound = |f: &str| sounds.contains_key(&f.to_lowercase());
    let problems = openprocyon::rules::cli::check_map_in(&game.join("maps").join(mid), Some((&game, &sound))).unwrap();
    assert!(problems.is_empty(), "{:#?}", problems.iter().map(ToString::to_string).collect::<Vec<_>>());
    // the same check on a copy of the mission whose ship names a class that does not exist and whose rule plays a sound that does
    // not exist reports both: the ships and sounds are looked up
    let probe = root.join("probe").join(mid);
    std::fs::create_dir_all(&probe).unwrap();
    for f in ["map", "media"] {
        std::fs::copy(game.join("maps").join(mid).join(format!("{f}.json")), probe.join(format!("{f}.json"))).unwrap();
    }
    let mut bogus = read_merged(&game, &format!("maps/{mid}/mission.json")).unwrap();
    bogus["ships"][0]["type"] = json!("No_Such_Ship");
    let rule = bogus["rules"].as_array().unwrap().iter().position(|r| r["name"] == "Flagship lost").unwrap();
    bogus["rules"][rule]["actions"].as_array_mut().unwrap().push(json!({"Type": "Play Special Effect", "File Name": "No_Such_Sound"}));
    std::fs::write(probe.join("mission.json"), bogus.to_string()).unwrap();
    let lines = |found: &[openprocyon::authoring::Finding]| {
        let mut l: Vec<String> = found.iter().map(|f| format!("{}: {f}", f.file)).collect();
        l.sort();
        l
    };
    let problems = lines(&openprocyon::rules::cli::check_map_in(&probe, Some((&game, &sound))).unwrap());
    assert!(["No_Such_Ship", "No_Such_Sound"].iter().all(|n| problems.iter().any(|p| p.contains(n))), "{problems:#?}");
    // and what the Missions tab shows (`checks::run_in`: the engine's `authoring::check_mission_in` with its lookups in the project), on
    // the files as the game reads them: nothing for the mission, the same problems for the probe (#99)
    let read = |f: &str| read_merged(&game, &format!("maps/{mid}/{f}.json")).unwrap();
    let shown = openprocyon_editor::checks::run_in(&p, mid, &read("mission"), &read("map"), &read("media"), false);
    assert!(shown.is_empty(), "{:#?}", shown.iter().map(ToString::to_string).collect::<Vec<_>>());
    let shown = lines(&openprocyon_editor::checks::run_in(&p, mid, &bogus, &read("map"), &read("media"), false));
    assert_eq!(shown, problems, "the Missions tab's check and `--check-mission` agree, file included");
    assert!(shown.iter().all(|l| l.starts_with(&format!("{mid}/mission.json: "))), "{shown:#?}");
    // without imported assets nothing is looked up, as `--check-mod` does: a retail ship or sound is not an error then
    let bare = Project::open(&m, None).unwrap();
    let shown = lines(&openprocyon_editor::checks::run_in(&bare, mid, &bogus, &read("map"), &read("media"), false));
    assert!(!shown.iter().any(|l| l.contains("No_Such")), "{shown:#?}");

    // 5. read back through the engine: the game lists the mission, the human flies the new ship (Navy's only one), the ship resolves with
    //    the changed value and the swapped gun, and a rule's group field names it
    let listed = openprocyon::campaign::custom_missions_in(std::slice::from_ref(&m), &game.join("maps"));
    assert!(listed.iter().any(|c| c.id == mid), "{:?}", listed.iter().map(|c| &c.id).collect::<Vec<_>>());
    let mission = read("mission");
    let mut placed = mission["ships"].as_array().cloned().unwrap_or_default();
    let flown = openprocyon::authoring::human_ship(&mut placed, &mission["player_start"], None);
    let ship = placed.iter().find(|s| s["id"].as_i64() == Some(flown)).expect("a ship of the mission");
    assert_eq!((ship["type"].as_str(), ship["group"].as_str(), ship["name"].as_str()), (Some(id.as_str()), Some("Navy"), Some(ship_name.as_str())), "{mission}");
    let class = resolved_ship(&game, &id).unwrap();
    assert_eq!(class.points.value, 25, "the changed value");
    assert_eq!(class.mounts.iter().map(|m| (m.label.as_str(), m.gun.as_str())).collect::<Vec<_>>(), [("M1", "Gun_Mortar")], "the swapped gun");
    let mut named = vec![];
    openprocyon::authoring::visit_fields(&mission, &mut |f| {
        if f.kind() == "group" && f.pointer.starts_with("/rules/") && split_group(f.text) == ("Navy", Some(ship_name.as_str())) {
            named.push((f.item_type(), f.role()));
        }
    });
    assert_eq!(named, [("Group Destroyed", "condition")], "{mission}");
    // the map the game reads is m1's: its rock, under the mission's id
    let on = read("map");
    assert_eq!((on["objects"][0]["type"].as_str(), on["id"].as_str()), (Some("Asteroid_Rock_Armed"), Some(mid)), "{on}");
    let _ = std::fs::remove_dir_all(root);
}

// ---- #107: a canister weapon, like the engine's `mods/canister-shot`, made with the Weapons tab ----------------------------------

/// The Weapons tab's form of the entry `name` (based on another) making `edits` (pointers inside the entry, what the form's widgets
/// hand the tab), turned into the entry's edits as the tab does ([`w::based_on_form_edits`]).
fn form_edits(p: &mut Project, table: Table, name: &str, edits: &[Edit]) {
    let i = p.open_doc(table.rel()).unwrap();
    let doc = &p.docs[i];
    let view = w::entry_view(p, doc, name);
    let (parent, parent_value) = (view.parent.clone().unwrap(), view.base.clone().unwrap());
    let (edits, warnings) = w::based_on_form_edits(&doc.edited[name], &view.shown, &parent, &parent_value, edits).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    p.apply_form(table.rel(), &format!("Edit {name}"), w::prefix_edits(name, edits), false).unwrap();
}

/// The canister weapon of `mods/canister-shot` (the engine's example of a `cluster` list), made in the Weapons tab of `p`, whose
/// game has the entries that mod names (`Gun_CannonBall_Heavy`, `Bullet_CannonBall_Heavy`, `Bullet_CannonBall_Light`): a bullet
/// based on the heavy cannonball whose shell bursts a second after firing into a level fan of seven light ones, and a gun based on
/// the heavy cannon firing it. Each separation field is set the way its form widget sets it: "Add item" on the list (a new item of the
/// schema, the key it needs in it), the shape and the moment picked from the schema's choices, the numbers typed. Not saved.
fn make_canister(p: &mut Project) {
    use openprocyon_editor::form::model::{self, Kind, Node};
    let schema = Node::from_schema(&w::form_schema(Table::Bullets));
    new_weapon(p, Table::Bullets, "Bullet_Canister", "Bullet_CannonBall_Heavy");
    // "Add item" on the empty list, then the separation's fields
    let item = schema.at("/cluster/0").unwrap();
    form_edits(p, Table::Bullets, "Bullet_Canister", &model::array_add("/cluster", None, model::new_value(item)));
    let Kind::Enum(shapes) = &schema.at("/cluster/0/shape").unwrap().kind else { panic!("the shape is a choice") };
    let fan = shapes.iter().find(|s| *s == "fan").expect("the schema offers a fan").clone();
    let at = schema.at("/cluster/0/at").unwrap();
    let Kind::OneOf(moments) = &at.kind else { panic!("the moment is a choice of shapes") };
    let time = moments.iter().find(|m| model::new_value(m).get("time").is_some()).expect("the schema offers a time");
    let field = |k: &str| format!("/cluster/0/{k}");
    form_edits(
        p,
        Table::Bullets,
        "Bullet_Canister",
        &[
            Edit::set(field("bullet"), json!("Bullet_CannonBall_Light")),
            Edit::set(field("count"), json!(7)),
            Edit::set(field("shape"), fan),
            Edit::set(field("angle"), json!(0.12)),
            Edit::set(field("at"), model::new_value(time)),
            Edit::set(field("at/time"), json!(1.0)),
            Edit::set(field("sound"), json!("")),
        ],
    );
    // the gun: based on the heavy cannon, its bullet picked, its cost on the Arms screen
    new_weapon(p, Table::Guns, "Gun_Canister_Heavy", "Gun_CannonBall_Heavy");
    let i = p.open_doc(Table::Guns.rel()).unwrap();
    let view = w::entry_view(p, &p.docs[i], "Gun_Canister_Heavy");
    let raw = p.docs[i].edited["Gun_Canister_Heavy"].clone();
    let (pick, warnings) = w::bullet_pick_edits(&view, &raw, "Gun_Canister_Heavy", "BulletTypeName_Primary", "Bullet_Canister").unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    p.apply_form(Table::Guns.rel(), "Edit Gun_Canister_Heavy", pick, false).unwrap();
    form_edits(p, Table::Guns, "Gun_Canister_Heavy", &[Edit::set(pointer(&["Victory Point Cost"]), json!(12))]);
}

/// What `mods/canister-shot` holds (the engine's files, by value): what the editor's save must write.
fn canister_files() -> (Value, Value) {
    let bullets = json!({"Bullet_Canister": {"extends": "Bullet_CannonBall_Heavy", "cluster": [
        {"bullet": "Bullet_CannonBall_Light", "count": 7, "shape": "fan", "angle": 0.12, "at": {"time": 1.0}, "sound": ""}
    ]}});
    let guns = json!({"Gun_Canister_Heavy": {"extends": "Gun_CannonBall_Heavy", "BulletTypeName_Primary": "Bullet_Canister", "Victory Point Cost": 12}});
    (guns, bullets)
}

fn saved(m: &Path, table: Table) -> Value {
    serde_json::from_slice(&std::fs::read(m.join(table.rel())).unwrap()).unwrap()
}

#[test]
fn scenario_a_canister_weapon_made_in_the_weapons_tab_checks_and_loads_in_the_engine() {
    let (root, assets, m) = setup("canister");
    // the import also has the entries the canister mod builds on (our own numbers)
    let read = |rel: &str| serde_json::from_slice::<Value>(&std::fs::read(assets.join(rel)).unwrap()).unwrap();
    let (mut guns, mut bullets) = (read(Table::Guns.rel()), read(Table::Bullets.rel()));
    guns["Gun_CannonBall_Heavy"] = gun("Heavy", "Bullet_CannonBall_Heavy", 500.0);
    guns["Gun_CannonBall_Heavy"]["Victory Point Cost"] = json!(8);
    bullets["Bullet_CannonBall_Heavy"] = bullet([10.0, 20.0, 0.0, 0.0, 0.0]);
    bullets["Bullet_CannonBall_Light"] = bullet([2.0, 4.0, 0.0, 0.0, 0.0]);
    put(&assets, Table::Guns.rel(), guns);
    put(&assets, Table::Bullets.rel(), bullets);
    let (mut p, _) = Project::create(&m, Some(assets.clone())).unwrap();
    make_canister(&mut p);

    // what the tab shows before saving: the light ball's "Used by" names the canister's split; the gun's form shows what the engine
    // fills in for its icon and name (the parent's icon, its own name), as the loader reads them below
    let used = w::users(&p, Table::Bullets, "Bullet_CannonBall_Light");
    assert_eq!(used, ["Bullet Bullet_Canister splits into it (its cluster list)"]);
    let (g, b) = (p.open_doc(Table::Guns.rel()).unwrap(), p.open_doc(Table::Bullets.rel()).unwrap());
    let fills: std::collections::HashMap<String, Value> = w::gun_fills(&p.docs[g].edited, &p.docs[b].edited, "Gun_Canister_Heavy").into_iter().collect();
    let report = p.save();
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let (guns, bullets) = canister_files();
    assert_eq!((saved(&m, Table::Guns), saved(&m, Table::Bullets)), (guns, bullets), "the files of the engine's canister-shot mod");

    // the engine's mod check: no problems
    let findings = check_mod(&m, Some(&assets));
    assert!(findings.is_empty(), "{:#?}", findings.iter().map(|f| format!("{:?} {} {} {}", f.level, f.file, f.path, f.message)).collect::<Vec<_>>());
    // the loader: the canister's shell splits into seven light balls a second after firing, in a level fan; the gun fires it and is
    // drawn with its parent's icon under its own name, the values the form showed
    let game = root.join("game");
    overlay_into(&assets, std::slice::from_ref(&m), &game).unwrap();
    let (guns, bullets) = openprocyon::data::load_weapons(&game);
    let split = &bullets["Bullet_Canister"].cluster;
    assert_eq!(split.len(), 1);
    let s = &split[0];
    assert_eq!(
        (s.bullet.as_str(), s.count, s.angle, s.shape, s.at, s.sound.is_none()),
        ("Bullet_CannonBall_Light", 7, 0.12, openprocyon::data::Spread::Fan, openprocyon::data::SplitAt::Time(1.0), true)
    );
    let (canister, cannon) = (&guns["Gun_Canister_Heavy"], &guns["Gun_CannonBall_Heavy"]);
    assert_eq!((canister.bullet.as_str(), canister.points, canister.icon.as_str()), ("Bullet_Canister", Some(12), cannon.icon.as_str()));
    assert_eq!((&fills["/icon"], &fills["/display_name"]), (&json!(canister.icon), &json!(canister.display_name)));
    assert_eq!(canister.display_name, "Canister Heavy");
    let _ = std::fs::remove_dir_all(root);
}

/// A setting from the environment, else from the editor's `.env` (what `cargo run` reads).
fn setting(key: &str) -> Option<String> {
    std::env::var(key).ok().filter(|v| !v.is_empty()).or_else(|| {
        let text = std::fs::read_to_string(openprocyon_editor::dotenv::find(None)?).ok()?;
        openprocyon_editor::dotenv::parse(&text).into_iter().find(|(k, _)| k == key).map(|(_, v)| v)
    })
}

/// The same canister made over YOUR import, checked by the engine and by the game binary's `--check-mod`. Nothing of the import is
/// copied: the mod names its entries, as `mods/canister-shot` does.
#[test]
#[ignore = "needs your import and the game binary: PROCYON_ASSETS and PROCYON_GAME_BIN (environment or .env)"]
fn the_canister_made_over_your_import_passes_the_game_binarys_mod_check() {
    let assets = PathBuf::from(setting("PROCYON_ASSETS").expect("PROCYON_ASSETS"));
    let bin = setting("PROCYON_GAME_BIN").expect("PROCYON_GAME_BIN");
    let root = std::env::temp_dir().join(format!("procyon-editor-scenario-{}-canister-import", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let m = root.join("mod");
    std::fs::create_dir_all(&m).unwrap();
    let (mut p, _) = Project::create(&m, Some(assets.clone())).unwrap();
    make_canister(&mut p);
    let report = p.save();
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let (guns, bullets) = canister_files();
    assert_eq!((saved(&m, Table::Guns), saved(&m, Table::Bullets)), (guns, bullets));
    let errors = |f: &[openprocyon::authoring::Finding]| f.iter().filter(|f| f.level == openprocyon::authoring::Level::Error).map(ToString::to_string).collect::<Vec<_>>();
    assert!(errors(&check_mod(&m, Some(&assets))).is_empty(), "{:#?}", errors(&check_mod(&m, Some(&assets))));
    let out = std::process::Command::new(&bin).args(openprocyon_editor::launch::check_mod_args(&m)).env("PROCYON_ASSETS", &assets).output().unwrap();
    let check = openprocyon_editor::launch::parse_mod_check(&String::from_utf8_lossy(&out.stdout)).unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)));
    assert_eq!(check.errors(), 0, "{:#?}", check.findings.iter().map(|f| f.line()).collect::<Vec<_>>());
    assert!(check.own().all(|f| f.file != Table::Guns.rel() && f.file != Table::Bullets.rel()), "{:#?}", check.findings);
    drop(p);
    let _ = std::fs::remove_dir_all(root);
}
