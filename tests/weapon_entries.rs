//! New, duplicated and deleted gun and bullet entries (the Weapons tab's actions) saved in a synthetic mod over a synthetic base, then
//! checked with the engine's own mod check: no action may leave the mod in a state the game refuses. No game content: every entry
//! here is made up (the gun and bullet are the engine's own check_mod test fixtures).

use std::path::{Path, PathBuf};

use openprocyon::authoring::{Level, check_mod};
use openprocyon_editor::edit::Edit;
use openprocyon_editor::project::Project;
use openprocyon_editor::weapons_panel::{self as w, Table};
use serde_json::{Value, json};

fn put(root: &Path, rel: &str, v: &Value) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, serde_json::to_string_pretty(v).unwrap()).unwrap();
}

fn gun(bullet: &str) -> Value {
    json!({"MuzzleSpeed": 1, "TimeBetweenBursts": 1, "BulletsPerBurst": 1, "DuringBurstReloadTime": 1, "EffectiveRange_Range": 1, "LongRange_Range": 1,
        "MaximumRange_Range": 1, "EffectiveRange_AccuracyDeviation": 1, "LongRange_AccuracyDeviation": 1, "MaximumRange_AccuracyDeviation": 1, "BulletAffectedByGravity": false,
        "BulletTypeName_Primary": bullet, "visual": {"base": "a", "pivot": [0, 0, 0], "muzzles": [[0, 0, 0]]}, "HorizontalRotationSpeed": 1, "VerticalRotationSpeed": 1,
        "VerticalMinAngle": 0, "VerticalMaxAngle": 1, "Mount Type": "Medium Mount"})
}

fn bullet() -> Value {
    json!({"lifetime": 1, "impact_vol": 1, "impact_max": 1, "impact_snd": {"Wood": ["real"]}, "damage": {"Wood": [1, 2, 0, 0, 0]}, "hit_fx": "Real"})
}

/// (temp root, base, mod): the base has guns Gun_A and Gun_B, bullet B and ship Ship_A mounting Gun_A; the mod has only `mod.json`.
fn world(name: &str) -> (PathBuf, PathBuf, PathBuf) {
    let root = std::env::temp_dir().join(format!("ope-weapon-entries-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (base, m) = (root.join("assets"), root.join("mod"));
    put(&base, "data/weapons/guns.json", &json!({"Gun_A": gun("B"), "Gun_B": gun("B")}));
    put(&base, "data/weapons/bullets.json", &json!({"B": bullet()}));
    put(&base, "ships/Ship_A/ship.json", &json!({"race": "Navy", "core_hp": 10, "points": 5, "guns": {"M1": {"gun": "Gun_A", "arc_deg": 90, "pos": [0, 0, 0], "rot": [0, 0, 0]}}}));
    put(&m, "mod.json", &json!({"id": "t", "name": "T", "format": 1}));
    (root, base, m)
}

/// The mod check's errors, as comparable lines.
fn errors(m: &Path, base: &Path) -> Vec<String> {
    check_mod(m, Some(base)).into_iter().filter(|f| f.level == Level::Error).map(|f| format!("{} {} {}", f.file, f.path, f.message)).collect()
}

/// The errors of `m` that the bare mod (its `mod.json` only, over the same base) does not have: what the mod's own files add.
fn new_errors(m: &Path, base: &Path, baseline: &[String]) -> Vec<String> {
    errors(m, base).into_iter().filter(|e| !baseline.contains(e)).collect()
}

fn saved(m: &Path, t: Table) -> Value {
    serde_json::from_slice(&std::fs::read(m.join(t.rel())).unwrap()).unwrap()
}

fn table(p: &mut Project, t: Table) -> Value {
    let i = p.open_doc(t.rel()).unwrap();
    p.docs[i].edited.clone()
}

#[test]
fn a_new_gun_and_bullet_and_a_duplicate_of_an_original_save_as_extends_and_pass_the_check() {
    let (root, base, m) = world("new");
    let baseline = errors(&m, &base);
    let mut p = Project::open(&m, Some(base.clone())).unwrap();
    let guns = table(&mut p, Table::Guns);
    let bullets = table(&mut p, Table::Bullets);
    assert!(w::based_on_edits(&guns, "Gun_N", "").is_err() && w::based_on_edits(&guns, "Gun_N", "Gun_Nope").is_err(), "no unknown parent");
    assert!(w::based_on_edits(&guns, "Gun_A", "Gun_B").is_err(), "no existing name");
    p.do_step(Table::Guns.rel(), "new", w::based_on_edits(&guns, "Gun_N", "Gun_A").unwrap()).unwrap();
    p.do_step(Table::Bullets.rel(), "new", w::based_on_edits(&bullets, "B_N", "B").unwrap()).unwrap();
    p.do_step(Table::Guns.rel(), "dup", w::duplicate_edits(&guns, "Gun_B", "Gun_B copy").unwrap()).unwrap();
    assert!(p.save().errors.is_empty());
    assert_eq!(saved(&m, Table::Guns), json!({"Gun_N": {"extends": "Gun_A"}, "Gun_B copy": {"extends": "Gun_B"}}), "no data of the original is copied");
    assert_eq!(saved(&m, Table::Bullets), json!({"B_N": {"extends": "B"}}));
    assert_eq!(new_errors(&m, &base, &baseline), Vec::<String>::new());

    // The form shows the entry as the game reads it, laid over its parent; a change writes only what differs.
    let doc = p.doc(Table::Guns.rel()).unwrap();
    let view = w::entry_view(&p, doc, "Gun_N");
    assert_eq!((view.parent.as_deref(), view.base.as_ref()), (Some("Gun_A"), Some(&gun("B"))));
    assert_eq!(view.shown, gun("B"), "every value is inherited");
    let raw = doc.edited["Gun_N"].clone();
    let (e, warnings) = w::based_on_form_edits(&raw, &view.shown, "Gun_A", view.base.as_ref().unwrap(), &[Edit::set("/MuzzleSpeed", json!(7))]).unwrap();
    assert!(warnings.is_empty());
    w::edit_entry(&mut p, Table::Guns, "Gun_N", e).unwrap();
    p.do_step(Table::Guns.rel(), "bullet", vec![w::bullet_pick_edit("Gun_N", "BulletTypeName_Primary", "B_N")]).unwrap();
    p.save();
    assert_eq!(saved(&m, Table::Guns)["Gun_N"], json!({"extends": "Gun_A", "MuzzleSpeed": 7, "BulletTypeName_Primary": "B_N"}), "plus only what was changed");
    assert_eq!(new_errors(&m, &base, &baseline), Vec::<String>::new());

    // Changing it back to the parent's value takes the key out again.
    let doc = p.doc(Table::Guns.rel()).unwrap();
    let view = w::entry_view(&p, doc, "Gun_N");
    let raw = doc.edited["Gun_N"].clone();
    let (e, _) = w::based_on_form_edits(&raw, &view.shown, "Gun_A", view.base.as_ref().unwrap(), &[Edit::set("/MuzzleSpeed", json!(1))]).unwrap();
    assert_eq!(e.len(), 1);
    w::edit_entry(&mut p, Table::Guns, "Gun_N", e).unwrap();
    p.save();
    assert_eq!(saved(&m, Table::Guns)["Gun_N"], json!({"extends": "Gun_A", "BulletTypeName_Primary": "B_N"}));
    drop(p);
    // what the tab no longer offers: a gun "from scratch" (an empty entry) is refused by the check, so a clean check above means something
    put(&m, Table::Guns.rel(), &json!({"Gun_X": {}}));
    assert!(!new_errors(&m, &base, &baseline).is_empty());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_parent_is_picked_among_the_entries_that_make_no_circle() {
    let t = json!({"A": {}, "B": {"extends": "A"}, "C": {"extends": "B"}, "D": {}, "$schema": "x"});
    assert_eq!(w::parent_choices(&t, None), ["A", "B", "C", "D"]);
    assert_eq!(w::parent_choices(&t, Some("B")), ["A", "D"], "not itself, not C which is based on it");
    assert_eq!(w::parent_choices(&t, Some("A")), ["D"]);
}

#[test]
fn delete_is_refused_while_something_uses_the_entry_and_leaves_a_clean_mod_when_nothing_does() {
    let (root, base, m) = world("delete");
    // the mod's ship (which this synthetic base cannot give a model) on a gun of the base: what the check says of it anyway
    let ship_on = |gun: &str| json!({"extends": "Ship_A", "guns": {"M2": {"gun": gun, "arc_deg": 90, "pos": [0, 0, 0], "rot": [0, 0, 0]}}});
    put(&m, "ships/Ship_M/ship.json", &ship_on("Gun_B"));
    let baseline = errors(&m, &base);
    put(&m, "data/weapons/guns.json", &json!({"Gun_N": {"extends": "Gun_A", "BulletTypeName_Primary": "B_N"}, "Gun_K": {"extends": "Gun_N"}}));
    put(&m, "data/weapons/bullets.json", &json!({"B_N": {"extends": "B"}}));
    put(&m, "ships/Ship_M/ship.json", &ship_on("Gun_N"));
    let mut p = Project::open(&m, Some(base.clone())).unwrap();
    p.open_doc(Table::Guns.rel()).unwrap();
    p.open_doc(Table::Bullets.rel()).unwrap();
    assert_eq!(new_errors(&m, &base, &baseline), Vec::<String>::new(), "the mod starts clean");

    let users = w::users(&p, Table::Guns, "Gun_N");
    assert_eq!(users, ["Ship Ship_M fits it on mount M2", "Gun Gun_K is based on it"]);
    let refused = w::delete_edits(&p, Table::Guns, "Gun_N").unwrap_err();
    assert!(refused.contains("Ship Ship_M fits it on mount M2"), "{refused}");
    assert!(w::delete_edits(&p, Table::Guns, "Gun_A").unwrap_err().contains("original"), "an original entry has no Delete");
    assert_eq!(w::users(&p, Table::Bullets, "B_N"), ["Gun Gun_N fires it (Bullet)", "Gun Gun_K fires it (inherited from the gun it is based on)"]);
    assert!(w::delete_edits(&p, Table::Bullets, "B_N").is_err());

    // Gun_K is used by nothing: it goes, and the check stays clean.
    let e = w::delete_edits(&p, Table::Guns, "Gun_K").unwrap();
    p.do_step(Table::Guns.rel(), "Delete gun Gun_K", e).unwrap();
    p.save();
    assert_eq!(saved(&m, Table::Guns), json!({"Gun_N": {"extends": "Gun_A", "BulletTypeName_Primary": "B_N"}}));
    assert_eq!(new_errors(&m, &base, &baseline), Vec::<String>::new());

    // Why Delete refuses: with Gun_N gone while the ship fits it, the check (and the game) refuses the mod.
    p.do_step(Table::Guns.rel(), "forced", vec![Edit::remove("/Gun_N")]).unwrap();
    p.save();
    assert!(new_errors(&m, &base, &baseline).iter().any(|e| e.contains("Gun_N")), "{:?}", new_errors(&m, &base, &baseline));
    p.undo();
    p.save();
    assert_eq!(new_errors(&m, &base, &baseline), Vec::<String>::new());

    // With the ship's mount on another gun, Gun_N goes too, and then B_N.
    let ship = "ships/Ship_M/ship.json";
    p.open_doc(ship).unwrap();
    p.do_step(ship, "mount", vec![Edit::set("/guns/M2/gun", json!("Gun_B"))]).unwrap();
    assert!(w::users(&p, Table::Guns, "Gun_N").is_empty(), "the unsaved ship counts");
    let e = w::delete_edits(&p, Table::Guns, "Gun_N").unwrap();
    p.do_step(Table::Guns.rel(), "Delete gun Gun_N", e).unwrap();
    let e = w::delete_edits(&p, Table::Bullets, "B_N").unwrap();
    p.do_step(Table::Bullets.rel(), "Delete bullet B_N", e).unwrap();
    assert!(p.save().errors.is_empty());
    assert!(!m.join(Table::Guns.rel()).exists() || saved(&m, Table::Guns).as_object().unwrap().is_empty());
    assert_eq!(new_errors(&m, &base, &baseline), Vec::<String>::new());
    drop(p);
    let _ = std::fs::remove_dir_all(&root);
}

/// The Delete list is the engine's (`authoring::weapon_users_among`), in words: missions' Arms screens, mines laid by rules, dragons
/// and the computer captains' gun list count too, and a ship the mod has not saved yet counts.
#[test]
fn the_delete_list_names_missions_mines_dragons_and_the_computer_guns() {
    let (root, base, m) = world("users");
    put(&m, "data/weapons/guns.json", &json!({"Gun_N": {"extends": "Gun_A"}}));
    put(&m, "data/weapons/bullets.json", &json!({"B_N": {"extends": "B"}}));
    put(&m, "data/ai/weapons.json", &json!({"Gun_N": true}));
    put(&m, "maps/m1/mission.json", &json!({"arms_pool": ["Gun_N"], "rules": [{"actions": [{"Type": "OP Place Mines", "Bullet": "B_N"}]}]}));
    put(&m, "maps/m2/script.json", &json!({"environment": {"dragon": {"gun": {"bullet": "B_N"}}, "dragons": [{"id": 1}]}}));
    let mut p = Project::open(&m, Some(base.clone())).unwrap();
    p.open_doc(Table::Guns.rel()).unwrap();
    p.open_doc(Table::Bullets.rel()).unwrap();
    assert_eq!(w::users(&p, Table::Guns, "Gun_N"), ["Mission m1 offers it on the Arms screen", "The computer captains' gun list (data/ai/weapons.json) names it"]);
    assert_eq!(w::users(&p, Table::Bullets, "B_N"), ["Mission m1 lays it as mines (a Place Mines action)", "The skirmish script of map m2: its dragons breathe it"]);
    let refused = w::delete_edits(&p, Table::Guns, "Gun_N").unwrap_err();
    assert!(refused.contains("Arms screen") && refused.contains("computer captains"), "{refused}");
    // an unsaved new ship on the gun: its folder is not in the overlay yet, it still counts
    openprocyon_editor::ships_panel::new_ship_extending(&mut p, "Ship_U", "Ship_A").unwrap();
    p.do_step("ships/Ship_U/ship.json", "mount", vec![Edit::set("/guns/M1/gun", json!("Gun_N"))]).unwrap();
    assert_eq!(w::users(&p, Table::Guns, "Gun_N")[0], "Ship Ship_U fits it on mount M1");
    drop(p);
    let _ = std::fs::remove_dir_all(&root);
}

/// A map the mod has made but not saved has no folder in the overlay yet: a bullet only its mines lay still refuses Delete (the
/// engine is asked with the ids of the open documents' classes and maps).
#[test]
fn a_bullet_laid_only_by_an_unsaved_new_maps_mines_refuses_delete() {
    let (root, base, m) = world("unsavedmap");
    put(&m, "data/weapons/bullets.json", &json!({"B_N": {"extends": "B"}}));
    let mut p = Project::open(&m, Some(base.clone())).unwrap();
    p.open_doc(Table::Bullets.rel()).unwrap();
    assert!(w::users(&p, Table::Bullets, "B_N").is_empty());
    openprocyon_editor::map::project::new_map(&mut p, "fresh").unwrap();
    p.do_step("maps/fresh/map.json", "mine", vec![Edit::set("/mines", json!([{"type": "B_N", "id": 1, "pos": [0, 0, 0]}]))]).unwrap();
    assert!(!m.join("maps/fresh").exists() && !p.root.join("maps/fresh").exists(), "not saved");
    assert_eq!(w::users(&p, Table::Bullets, "B_N"), ["Map fresh lays it as a mine"]);
    let refused = w::delete_edits(&p, Table::Bullets, "B_N").unwrap_err();
    assert!(refused.contains("Map fresh lays it as a mine"), "{refused}");
    drop(p);
    let _ = std::fs::remove_dir_all(&root);
}

/// Remove on an inherited key: the saved file says it in `unset` (a ship's mount, a gun entry's key), the merged view lacks the key
/// and the mod check stays clean.
#[test]
fn removing_an_inherited_key_saves_unset_and_the_check_stays_clean() {
    let (root, base, m) = world("unset");
    let ship = "ships/Ship_M/ship.json";
    put(&m, ship, &json!({"extends": "Ship_A", "guns": {"M2": {"gun": "Gun_B", "arc_deg": 90, "pos": [0, 0, 0], "rot": [0, 0, 0]}}}));
    put(&m, "data/weapons/guns.json", &json!({"Gun_N": {"extends": "Gun_A", "SoundName": "x"}, "Gun_P": {"extends": "Gun_N"}}));
    let baseline = errors(&m, &base);
    let mut p = Project::open(&m, Some(base.clone())).unwrap();
    let i = p.open_doc(ship).unwrap();
    assert!(p.docs[i].edited["guns"].get("M1").is_some(), "inherited from Ship_A");
    // what the form's Remove on the inherited mount gives
    let edits = openprocyon_editor::form::model::map_remove("/guns", &p.docs[i].edited["guns"], "M1");
    p.do_step(ship, "Remove M1", edits).unwrap();
    // a gun based on another: the inherited key removed through the tab's diff against the parent
    let doc = p.doc(Table::Guns.rel()).cloned();
    let doc = doc.unwrap_or_else(|| {
        let i = p.open_doc(Table::Guns.rel()).unwrap();
        p.docs[i].clone()
    });
    let view = w::entry_view(&p, &doc, "Gun_P");
    assert_eq!(view.shown["SoundName"], "x", "inherited from Gun_N");
    let (e, warnings) = w::based_on_form_edits(&doc.edited["Gun_P"], &view.shown, "Gun_N", view.base.as_ref().unwrap(), &[Edit::remove("/SoundName")]).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    w::edit_entry(&mut p, Table::Guns, "Gun_P", e).unwrap();
    let rep = p.save();
    assert!(rep.errors.is_empty() && rep.warnings.is_empty(), "{rep:?}");
    let file: Value = serde_json::from_slice(&std::fs::read(m.join(ship)).unwrap()).unwrap();
    assert_eq!(file["unset"], json!(["/guns/M1"]), "{file}");
    assert_eq!(saved(&m, Table::Guns)["Gun_P"], json!({"extends": "Gun_N", "unset": ["/SoundName"]}));
    drop(p);
    let mut p = Project::open(&m, Some(base.clone())).unwrap();
    let i = p.open_doc(ship).unwrap();
    assert!(p.docs[i].edited["guns"].get("M1").is_none() && p.docs[i].edited["guns"].get("M2").is_some(), "{}", p.docs[i].edited);
    table(&mut p, Table::Guns);
    let t = p.table(Table::Guns.rel());
    assert!(t["Gun_P"].get("SoundName").is_none() && t["Gun_N"]["SoundName"] == "x");
    assert_eq!(new_errors(&m, &base, &baseline), Vec::<String>::new());
    drop(p);
    let _ = std::fs::remove_dir_all(&root);
}

/// How a bullet splits into another, in the Used by and Delete lists (the engine's `WeaponUseKind::Cluster`): its own cluster list,
/// the list of the bullet it is based on, or a Nova mortar's split, which its `kind` implies with no list.
#[test]
fn a_cluster_child_says_which_list_or_kind_splits_into_it() {
    let (root, base, m) = world("cluster");
    let mut splitting = bullet();
    splitting["cluster"] = json!([{"bullet": "B_Child"}]);
    let mut nova = bullet();
    nova["kind"] = json!("NovaMortar");
    put(
        &m,
        "data/weapons/bullets.json",
        &json!({"B_Child": {"extends": "B"}, "Bullet_NovaMortar_Secondary": {"extends": "B"}, "B_Split": splitting, "B_Split_Copy": {"extends": "B_Split"}, "B_Nova": nova}),
    );
    let mut p = Project::open(&m, Some(base.clone())).unwrap();
    p.open_doc(Table::Bullets.rel()).unwrap();
    assert_eq!(
        w::users(&p, Table::Bullets, "B_Child"),
        ["Bullet B_Split splits into it (its cluster list)", "Bullet B_Split_Copy splits into it (the cluster list of the bullet it is based on)"]
    );
    assert_eq!(w::users(&p, Table::Bullets, "Bullet_NovaMortar_Secondary"), ["Bullet B_Nova splits into it (its kind NovaMortar, which has no cluster list)"]);
    drop(p);
    let _ = std::fs::remove_dir_all(&root);
}
