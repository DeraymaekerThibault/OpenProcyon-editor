//! Ships placed on a set-fleet skirmish map (`assemble` off), on synthetic data made here: a map built only through the editor's
//! actions (new map, assemble off, "Add ship" for every playable player) passes `--check-mod` as a library call, and "Add ship" is
//! refused without an owner or a type, and on a map that has a mission.

use openprocyon::authoring::{self, Level, schemas};
use openprocyon_editor::form::model::Node;
use openprocyon_editor::map::doc::{self, PlayerField};
use openprocyon_editor::map::players::{add_player, add_team, set_field};
use openprocyon_editor::map::project::{merged_view, new_map};
use openprocyon_editor::map::ships::add_ship;
use openprocyon_editor::map::skirmish as sk;
use openprocyon_editor::project::Project;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

fn put(root: &Path, rel: &str, v: &Value) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, serde_json::to_string_pretty(v).unwrap()).unwrap();
}

/// (root, assets, mod folder): an import with one synthetic ship class and no maps, and an empty mod.
fn setup(name: &str) -> (PathBuf, PathBuf, PathBuf) {
    let root = std::env::temp_dir().join(format!("ope-ships-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (assets, m) = (root.join("assets"), root.join("mod"));
    put(&assets, "ships/Ship_A/ship.json", &json!({"race": "Navy", "points": 10, "skirmish": true}));
    std::fs::create_dir_all(&m).unwrap();
    (root, assets, m)
}

#[test]
fn a_new_ship_has_the_keys_of_the_engines_map_schema() {
    let s = schemas().into_iter().find(|(n, _)| *n == "map.schema.json").unwrap().1;
    let node = Node::from_schema(&s);
    for key in doc::new_ship("Ship_A", 0, [0.0; 3]).as_object().unwrap().keys().chain(["id".to_string()].iter()) {
        assert!(node.at(&format!("/ships/0/{key}")).is_some(), "map.schema.json has no ships[].{key}");
    }
}

#[test]
fn a_set_fleet_map_built_in_the_editor_passes_the_mod_check_and_every_playable_player_has_ships() {
    let (root, assets, m) = setup("fleet");
    let mut p = Project::open(&m, Some(assets.clone())).unwrap();
    new_map(&mut p, "fleet").unwrap();
    sk::set_skirmish(&mut p, "fleet", true).unwrap();
    sk::set_assemble(&mut p, "fleet", false).unwrap();
    add_team(&mut p, "fleet", "Team A").unwrap();
    add_team(&mut p, "fleet", "Team B").unwrap();
    add_player(&mut p, "fleet", Some("Alpha"), Some([-200.0, 0.0])).unwrap();
    add_player(&mut p, "fleet", Some("Beta"), Some([200.0, 0.0])).unwrap();
    for i in 0..2 {
        set_field(&mut p, "fleet", i, PlayerField::Playable, json!(true)).unwrap();
        set_field(&mut p, "fleet", i, PlayerField::Team, json!(i)).unwrap();
    }
    // before any ship the lobby checklist says the set fleets are missing
    let map = merged_view(&p, "fleet").unwrap().clone();
    assert!(sk::checklist(&map).iter().any(|c| !c.ok && c.text.contains("placed ships")), "{:?}", sk::checklist(&map));
    for (i, x) in [(0, -180.0), (1, 180.0)] {
        let at = add_ship(&mut p, "fleet", Some(i), Some("Ship_A"), [x, 10.0]).unwrap();
        assert_eq!(at, i);
    }
    let map = merged_view(&p, "fleet").unwrap().clone();
    // written complete: id, type, owner and position
    for (i, s) in doc::ships(&map).iter().enumerate() {
        assert!(doc::id(s).is_some() && doc::kind(s) == Some("Ship_A") && doc::ship_player(s) == Some(i as u64) && doc::pos(s).is_some(), "{s}");
    }
    assert!(doc::duplicate_ids(&map).is_empty());
    // every playable player owns a ship (v0.3.1's check does not say so; engine PR #915's lobby_check will)
    for (i, pl) in doc::players(&map).iter().enumerate().filter(|(_, pl)| doc::player_playable(pl)) {
        assert!(doc::ships(&map).iter().any(|s| doc::ship_player(s) == Some(i as u64)), "player {i} ({pl}) has no ship");
    }
    assert!(sk::checklist(&map).iter().all(|c| c.ok || !c.blocking), "{:?}", sk::checklist(&map));
    let r = p.save();
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    let found = authoring::check_mod(&m, Some(&assets));
    let errors: Vec<String> = found.iter().filter(|f| f.level == Level::Error).map(ToString::to_string).collect();
    assert!(errors.is_empty(), "{errors:?}");
    let saved: Value = serde_json::from_slice(&std::fs::read(m.join("maps/fleet/map.json")).unwrap()).unwrap();
    assert_eq!(saved["assemble"], json!(false));
    assert_eq!(doc::ships(&saved).len(), 2);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn add_ship_is_refused_without_owner_or_type_and_on_a_mission_map() {
    let (root, assets, m) = setup("refused");
    let mut p = Project::open(&m, Some(assets.clone())).unwrap();
    new_map(&mut p, "fleet").unwrap();
    add_player(&mut p, "fleet", Some("Alpha"), Some([0.0, 0.0])).unwrap();
    assert!(add_ship(&mut p, "fleet", None, Some("Ship_A"), [0.0, 0.0]).unwrap_err().contains("whose ship"));
    assert!(add_ship(&mut p, "fleet", Some(0), None, [0.0, 0.0]).unwrap_err().contains("type"));
    assert!(add_ship(&mut p, "fleet", Some(0), Some("Ship_Nowhere"), [0.0, 0.0]).is_err());
    assert!(add_ship(&mut p, "fleet", Some(3), Some("Ship_A"), [0.0, 0.0]).is_err());
    assert!(doc::ships(merged_view(&p, "fleet").unwrap()).is_empty(), "nothing was written");
    // a mission map: its ships are the mission's
    put(&m, "maps/story/map.json", &json!({"id": "story", "players": [{"name": "P"}]}));
    put(&m, "maps/story/mission.json", &json!({"players": ["P"], "ships": [], "rules": []}));
    assert!(add_ship(&mut p, "story", Some(0), Some("Ship_A"), [0.0, 0.0]).unwrap_err().contains("mission"));
    assert!(doc::ships(merged_view(&p, "story").unwrap()).is_empty());
    let _ = std::fs::remove_dir_all(&root);
}
