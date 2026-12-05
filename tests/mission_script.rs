//! A skirmish map's `script.json` edited in the Missions tab (docs/phase4.md P8, "Not done" closed): the tab picks the map's rules
//! file as the engine does (`rules::cli::rules_file`), its groups, paths and rules land in `script.json`, the group members are the
//! map's own ships and objects, campaign-only Types are left out of the Add menus, a mission cannot be made over a script, and a rule
//! add or delete on a script that extends another is held to the engine's keyed merge. Synthetic data made here, no game content.

use openprocyon::authoring::rule_schema;
use openprocyon_editor::map::skirmish as sk;
use openprocyon_editor::mission::catalogue::{Catalogue, MenuState, Role};
use openprocyon_editor::mission::geometry::{self, Kind};
use openprocyon_editor::mission::{groups, project as mp};
use openprocyon_editor::project::Project;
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

/// (root, assets, mod folder): an import with a skirmish map `red` that places one ship (id 5) and one island (id 2), and a mod with
/// `mod.json`.
fn setup(name: &str) -> (PathBuf, PathBuf, PathBuf) {
    let root = std::env::temp_dir().join(format!("ope-mscript-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (assets, m) = (root.join("assets"), root.join("mod"));
    put(&assets, "ships/Ship_A/ship.json", &json!({"race": "Navy", "points": 10, "skirmish": true}));
    put(
        &assets,
        "maps/red/map.json",
        &json!({"name": "Red", "skirmish": true, "assemble": false, "world_half": 400.0,
            "teams": [{"name_id": "T1", "race": 0}, {"name_id": "T2", "race": 2}],
            "players": [
                {"name": "A", "team": 0, "start": [0.0, 0.0, 0.0], "forward": [0.0, 1.0, 0.0], "playable": true, "race": 0},
                {"name": "B", "team": 1, "start": [100.0, 0.0, 0.0], "forward": [0.0, 1.0, 0.0], "playable": true, "race": 2}],
            "objects": [{"id": 2, "type": "island", "pos": [10.0, 10.0, 0.0]}],
            "ships": [{"id": 5, "type": "Ship_A", "player": "A", "pos": [0.0, 0.0, 0.0]}]}),
    );
    put(&m, "mod.json", &json!({"name": "test"}));
    (root, assets, m)
}

fn open(assets: &Path, m: &Path) -> Project {
    Project::open(m, Some(assets.to_path_buf())).unwrap()
}

fn save(p: &mut Project) {
    let r = p.save();
    assert!(r.errors.is_empty(), "{:?}", r.errors);
}

#[test]
fn the_rules_file_is_the_one_the_engine_picks() {
    let (root, assets, m) = setup("order");
    let dir = m.join("maps/red");
    let engine = || openprocyon::rules::cli::rules_file(&dir).map(|p| p.file_name().unwrap().to_string_lossy().into_owned());
    let editor = |m: &Path| {
        let p = open(&assets, m);
        mp::rules_rel(&p, "red").unwrap().rsplit('/').next().unwrap().to_string()
    };
    // nothing yet: the engine has none, the editor would make a mission
    assert_eq!(engine(), None);
    assert_eq!(editor(&m), "mission.json");
    put(&m, "maps/red/script.json", &json!({"rules": []}));
    assert_eq!(engine().as_deref(), Some("script.json"));
    assert_eq!(editor(&m), "script.json");
    put(&m, "maps/red/mission.json", &json!({"players": [], "ships": [], "rules": []}));
    assert_eq!(engine().as_deref(), Some("mission.json"));
    assert_eq!(editor(&m), "mission.json");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_script_opens_in_the_missions_tab_and_its_groups_paths_and_rules_land_in_script_json() {
    let (root, assets, m) = setup("edit");
    let mut p = open(&assets, &m);
    // the Skirmish section's first rule makes the script; the Missions tab then lists the map as a script
    sk::add_rule(&mut p, "red").unwrap();
    let entry = mp::list_missions(&p).into_iter().find(|e| e.id == "red").expect("the map with a script is listed");
    assert!(entry.script);
    assert!(mp::is_script(&p, "red"));
    mp::open_mission(&mut p, "red").unwrap();

    // group members are the map's ship and island, not script ships
    let script = mp::merged_mission(&p, "red").unwrap().clone();
    let cands: Vec<i64> = groups::candidates(&script, mp::merged_map(&p, "red"), true).iter().map(|c| c.id).collect();
    assert_eq!(cands, [5, 2]);
    groups::add_group(&mut p, "red", "Convoy").unwrap();
    groups::add_member(&mut p, "red", "Convoy", 5).unwrap();
    assert!(groups::add_member(&mut p, "red", "Convoy", 99).is_err(), "an id the map does not have");
    geometry::add(&mut p, "red", Kind::Path, "Route", [0.0, 0.0]).unwrap();
    geometry::add(&mut p, "red", Kind::Volume, "Harbour", [50.0, 50.0]).unwrap();
    save(&mut p);

    let saved = read(&m, "maps/red/script.json");
    assert_eq!(saved["groups"]["Convoy"], json!([5]));
    assert!(saved["paths"]["Route"].is_array() && saved["volumes"]["Harbour"].is_array(), "{saved}");
    assert_eq!(saved["rules"][0]["name"], "Rule 1");
    assert!(!m.join("maps/red/mission.json").exists(), "nothing is written as a mission");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn no_mission_is_made_over_a_script() {
    let (root, assets, m) = setup("nomission");
    let mut p = open(&assets, &m);
    put(&m, "maps/own/script.json", &json!({"rules": []}));
    let e = mp::new_mission(&mut p, "own", None).unwrap_err();
    assert!(e.contains("skirmish script"), "{e}");
    assert!(p.dirty_rels().is_empty());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_add_menus_of_a_script_leave_out_campaign_only_types() {
    let cat = Catalogue::engine();
    let campaign: Vec<String> = rule_schema()["types"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| t["campaign_only"] == true && t["role"] == "action")
        .map(|t| t["name"].as_str().unwrap().to_string())
        .collect();
    assert!(!campaign.is_empty(), "the engine marks some actions campaign-only");
    let listed = |st: MenuState| cat.search(&st.query).iter().map(|e| e.name.clone()).collect::<Vec<String>>();
    let mission = listed(MenuState::new(Role::Action).without_campaign_only(false));
    let script = listed(MenuState::new(Role::Action).without_campaign_only(true));
    assert!(campaign.iter().all(|c| mission.contains(c)));
    assert!(campaign.iter().all(|c| !script.contains(c)));
    assert_eq!(mission.len() - script.len(), campaign.len());
}

#[test]
fn a_rule_add_or_delete_on_an_extending_script_follows_the_engines_keyed_merge() {
    // the import's script has unique rule names: a rule added in the mod is saved as a keyed entry over it
    let (root, assets, m) = setup("keyed");
    put(&assets, "maps/red/script.json", &json!({"rules": [{"name": "Base", "Run Once": true, "conditions": [], "actions": []}]}));
    let mut p = open(&assets, &m);
    let at = sk::add_rule(&mut p, "red").unwrap();
    assert_eq!(at, 1);
    save(&mut p);
    let saved = read(&m, "maps/red/script.json");
    assert!(saved.get("extends").is_some(), "a diff over the import's script: {saved}");
    let names: Vec<&str> = saved["rules"].as_array().unwrap().iter().filter_map(|r| r["name"].as_str()).collect();
    assert_eq!(names, ["Rule 1"], "only the new rule, keyed by name");
    let _ = std::fs::remove_dir_all(&root);

    // a repeated name below: the engine cannot merge by name, so adding and deleting are refused and nothing changes
    let (root, assets, m) = setup("keyed-dup");
    put(&assets, "maps/red/script.json", &json!({"rules": [{"name": "X", "conditions": [], "actions": []}, {"name": "X", "conditions": [], "actions": []}]}));
    let mut p = open(&assets, &m);
    assert!(sk::add_rule(&mut p, "red").is_err());
    assert!(sk::delete_rule(&mut p, "red", 0).is_err());
    assert!(p.dirty_rels().is_empty());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_script_names_the_maps_ships_and_a_rename_follows_into_the_rules() {
    use openprocyon_editor::mission::ships::{script_ship_name, set_script_ship_name};
    let (root, assets, m) = setup("names");
    let mut p = open(&assets, &m);
    sk::add_rule(&mut p, "red").unwrap();
    mp::open_mission(&mut p, "red").unwrap();
    assert!(set_script_ship_name(&mut p, "red", 99, "Ghost").is_err(), "no such map ship");
    assert!(set_script_ship_name(&mut p, "red", 5, "A,B").is_err(), "a comma");
    set_script_ship_name(&mut p, "red", 5, "Flagship").unwrap();
    assert_eq!(script_ship_name(mp::merged_mission(&p, "red").unwrap(), 5), Some("Flagship"));
    // a rule naming the ship follows a rename
    sk::add_item(&mut p, "red", 0, false, json!({"Type": "Destroy Group/Unit", "Group Name": "A,Flagship"})).unwrap();
    let n = set_script_ship_name(&mut p, "red", 5, "Admiral").unwrap();
    assert_eq!(n, 1, "the rule field is renamed with it");
    let script = mp::merged_mission(&p, "red").unwrap();
    assert_eq!(script["ships"], json!([{"id": 5, "name": "Admiral"}]), "only id and name: the map places the ship");
    assert_eq!(script["rules"][0]["actions"][0]["Group Name"], "A,Admiral");
    // an empty name drops the entry
    set_script_ship_name(&mut p, "red", 5, "").unwrap();
    assert_eq!(mp::merged_mission(&p, "red").unwrap()["ships"], json!([]));
    save(&mut p);
    let _ = std::fs::remove_dir_all(&root);
}
