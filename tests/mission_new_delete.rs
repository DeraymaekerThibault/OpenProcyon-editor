//! "New mission" asks the human's player and the ending, and "Delete mission" keeps the map, on synthetic data made here (no game
//! content): the mission it writes passes the engine's own `check_mission` and `check_mod`, the form refuses without a player or an
//! ending, and a deleted mission leaves its map, nothing in the campaign pointing at it, and a mod the engine finds no error in.

mod common;

use openprocyon::authoring::{self, Level};
use openprocyon_editor::mission::campaign;
use openprocyon_editor::mission::project::{self as mp, NewMission};
use openprocyon_editor::mission::rules_view::{self as rv, State, wid};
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

/// (root, base assets, mod folder): a synthetic base with one ship class, and a mod with only its `mod.json`.
fn setup(name: &str) -> (PathBuf, PathBuf, PathBuf) {
    let root = std::env::temp_dir().join(format!("ope-mission-new-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (assets, m) = (root.join("assets"), root.join("mod"));
    put(&assets, "ships/Ship_A/ship.json", &json!({"race": "Navy", "points": 10}));
    put(&m, "mod.json", &json!({"id": "t", "name": "T", "format": 1}));
    (root, assets, m)
}

/// What to type in the ending's parameter `name` for the human `human`: the first `group` an enemy,
/// "Raiders", the other groups the human's own, any other parameter "1".
fn param_value(t: &openprocyon::authoring::Template, name: &str, human: &str) -> String {
    let groups: Vec<&str> = t.parameters.iter().filter(|p| p.kind == "group").map(|p| p.name.as_str()).collect();
    match groups.iter().position(|g| *g == name) {
        Some(0) => "Raiders".into(),
        Some(_) => human.into(),
        None => "1".into(),
    }
}

/// The first ending the engine offers for a new mission, with every parameter without a default filled ([`param_value`]).
fn ask(human: &str) -> NewMission {
    let t = mp::endings().into_iter().next().expect("the engine offers an ending a new mission can take");
    let params = t.parameters.iter().filter(|p| p.default.is_none()).map(|p| (p.name.clone(), param_value(t, &p.name, human))).collect();
    NewMission { human: human.into(), ending: Some(t.id.clone()), params }
}

fn errors(m: &Path, assets: &Path) -> Vec<String> {
    authoring::check_mod(m, Some(assets)).into_iter().filter(|f| f.level == Level::Error).map(|f| f.to_string()).collect()
}

#[test]
fn a_new_mission_is_complete_and_the_engine_finds_no_error() {
    let (root, assets, m) = setup("complete");
    let mut p = Project::open(&m, Some(assets.clone())).unwrap();
    mp::new_mission_asked(&mut p, "gates", None, &ask("Navy")).unwrap();
    assert_eq!(p.undo_label(), Some("New mission gates"), "one undo step");
    let mission = mp::merged_mission(&p, "gates").unwrap().clone();
    assert_eq!(mission["player_start"]["name"], "Navy");
    assert_eq!(mission["players"], json!(["Navy", "Raiders"]), "the human first, then the names the ending gives");
    assert!(mission["rules"].as_array().is_some_and(|r| !r.is_empty()), "the ending's rules: {mission}");
    let (map, media) = (mp::merged_map(&p, "gates").unwrap().clone(), mp::merged_media(&p, "gates").unwrap().clone());
    let found: Vec<String> = authoring::check_mission(&mission, &map, &media, false).iter().filter(|f| f.level == Level::Error).map(|f| f.to_string()).collect();
    assert!(found.is_empty(), "check_mission: {found:?}");
    let r = p.save();
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert_eq!(read(&m, "mod.json")["missions"], json!(["gates"]));
    let errs = errors(&m, &assets);
    assert!(errs.is_empty(), "check_mod: {errs:?}");
    // the check does read the mission: a rule naming an unknown group is an error
    let mut broken = read(&m, "maps/gates/mission.json");
    broken["rules"][0]["conditions"] = json!([{"Type": "Group Destroyed", "Group Name": "Nobody"}]);
    put(&m, "maps/gates/mission.json", &broken);
    assert!(!errors(&m, &assets).is_empty());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn new_mission_refuses_without_a_player_or_an_ending_and_changes_nothing() {
    let (root, assets, m) = setup("refuse");
    let mut p = Project::open(&m, Some(assets)).unwrap();
    let full = ask("Navy");
    assert_eq!(full.refusal("gates"), None);
    let no_player = NewMission { human: "  ".into(), ..full.clone() };
    let no_ending = NewMission { ending: None, ..full.clone() };
    let no_param = NewMission { params: Default::default(), ..full.clone() };
    assert!(no_player.refusal("gates").unwrap().contains("player"));
    assert!(no_ending.refusal("gates").unwrap().contains("ends"));
    assert!(no_param.refusal("gates").unwrap().contains("fill in the ending"));
    assert!(full.refusal(" ").unwrap().contains("id"));
    let comma = NewMission { human: "Navy,Fleet".into(), ..full.clone() };
    assert!(comma.refusal("gates").unwrap().contains("comma"));
    // two group boxes naming one group: winning and losing would be one event
    let groups: Vec<String> = full.template().unwrap().parameters.iter().filter(|p| p.kind == "group").map(|p| p.name.clone()).collect();
    if groups.len() > 1 {
        let mut same = full.clone();
        for g in &groups {
            same.params.insert(g.clone(), "Raiders".into());
        }
        assert!(same.refusal("gates").unwrap().contains("the same group"));
        let mut comma_group = full.clone();
        comma_group.params.insert(groups[0].clone(), "A,B".into());
        assert!(comma_group.refusal("gates").unwrap().contains("comma"));
    }
    for a in [no_player, no_ending, no_param] {
        let why = a.refusal("gates").unwrap();
        assert_eq!(mp::new_mission_asked(&mut p, "gates", None, &a).unwrap_err(), why);
    }
    assert!(p.undo_label().is_none() && p.dirty_rels().is_empty() && mp::merged_mission(&p, "gates").is_none());
    let _ = std::fs::remove_dir_all(&root);
}

/// A player's name given in its picker: typed in the filter box, taken with Enter (#84).
fn name_player<S>(r: &mut common::Rig<'_, S>, id: bevy_egui::egui::Id, name: &str) {
    r.click(id.with("btn"));
    r.type_text(name);
    r.key(bevy_egui::egui::Key::Enter);
}

#[test]
fn the_form_greys_out_create_until_the_player_and_the_ending_are_given() {
    let (root, _assets, m) = setup("form");
    let project = Project::open(&m, None).unwrap();
    struct St {
        project: Project,
        st: State,
    }
    let mut r = common::Rig::new((1000.0, 1200.0), St { project, st: State::default() }, |ui, s| {
        rv::picker_with(ui, &mut s.project, &mut s.st);
    });
    r.settle();
    r.type_into(wid("new-id"), "gates");
    r.click(wid("new-mission"));
    assert!(r.state().st.mission.is_none() && r.state().project.dirty_rels().is_empty(), "no player, no ending: nothing made");
    name_player(&mut r, wid("new-human"), "Navy");
    r.click(wid("new-mission"));
    assert!(r.state().st.mission.is_none(), "no ending yet");
    let t = mp::endings()[0];
    r.click(wid(("new-ending", t.id.as_str())));
    for p in t.parameters.iter().filter(|p| p.default.is_none()) {
        let (id, v) = (wid(("new-param", p.name.as_str())), param_value(t, &p.name, "Navy"));
        if p.kind == "group" { name_player(&mut r, id, &v) } else { r.type_into(id, &v) }
    }
    r.click(wid("new-mission"));
    assert_eq!(r.state().st.mission.as_deref(), Some("gates"), "status: {}", r.state().st.status);
    let rel = mp::mission_rel("gates").unwrap();
    assert_eq!(r.state().project.doc(&rel).unwrap().edited["player_start"]["name"], "Navy");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn deleting_a_mission_keeps_its_map_and_unlists_it() {
    let (root, assets, m) = setup("delete");
    let mut p = Project::open(&m, Some(assets.clone())).unwrap();
    mp::new_mission_asked(&mut p, "gates", None, &ask("Navy")).unwrap();
    mp::new_mission_asked(&mut p, "other", None, &ask("Navy")).unwrap();
    assert!(p.save().errors.is_empty());
    let mut p = Project::open(&m, Some(assets.clone())).unwrap();
    assert!(mp::can_delete_mission(&p, "gates") && !mp::can_delete_mission(&p, "mission01") && !mp::can_delete_mission(&p, "nothing"));
    p.open_doc("mod.json").unwrap();
    let c = mp::mission_delete_confirm(&p, "gates");
    assert_eq!(c.files, ["maps/gates/mission.json", "maps/gates/media.json"]);
    assert!(c.notes.iter().any(|n| n.contains("The map stays")) && c.notes.iter().any(|n| n.contains("campaign order")), "{:?}", c.notes);

    let mut p = Project::open(&m, Some(assets.clone())).unwrap();
    mp::open_mission(&mut p, "gates").unwrap();
    let removed = mp::delete_mission(&mut p, "gates").unwrap();
    assert_eq!(removed, ["maps/gates/mission.json", "maps/gates/media.json"]);
    assert!(!m.join("maps/gates/mission.json").exists() && !m.join("maps/gates/media.json").exists());
    assert!(m.join("maps/gates/map.json").is_file(), "the map stays");
    assert!(p.doc("maps/gates/map.json").is_some(), "its open document too");
    assert!(!mp::list_missions(&p).iter().any(|e| e.id == "gates"));
    assert_eq!(campaign::order(&p), ["other"]);
    assert!(p.save().errors.is_empty());
    assert_eq!(read(&m, "mod.json")["missions"], json!(["other"]), "nothing points at the deleted mission");
    // the map left without its mission is still marked a campaign map (the new mission wrote `"campaign": true`), so the skirmish
    // lobby does not list it and finds nothing wrong with it (engine #967)
    assert_eq!(read(&m, "maps/gates/map.json")["campaign"], json!(true));
    let errs = errors(&m, &assets);
    assert!(errs.is_empty(), "check_mod: {errs:?}");
    assert!(mp::delete_mission(&mut p, "gates").is_err(), "gone");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn deleting_a_mission_on_a_skirmish_map_of_the_import_keeps_its_media_for_the_imports_script() {
    // the import's map folder has the skirmish `script.json` (which reads `media.json` too); the mod adds only the mission files
    let (root, assets, m) = setup("import-script");
    put(&assets, "maps/arena/map.json", &json!({"id": "arena", "name": "arena"}));
    put(&assets, "maps/arena/script.json", &json!({"rules": []}));
    put(&m, "maps/arena/mission.json", &mp::new_mission_json());
    put(&m, "maps/arena/media.json", &json!({"speech": {}, "messages": {}, "ship_names": {}}));
    let mut p = Project::open(&m, Some(assets.clone())).unwrap();
    assert!(!m.join("maps/arena/script.json").exists(), "the mod's own folder has no script.json");
    assert_eq!(mp::mission_files(&p, "arena").unwrap(), ["maps/arena/mission.json"], "the merged folder's script.json keeps media.json");
    assert!(mp::can_delete_mission(&p, "arena"));
    let removed = mp::delete_mission(&mut p, "arena").unwrap();
    assert_eq!(removed, ["maps/arena/mission.json"]);
    assert!(!m.join("maps/arena/mission.json").exists() && m.join("maps/arena/media.json").is_file(), "media.json stays for the script");
    // a mission of the mod's own map, with no script.json anywhere: both files are the mission's
    mp::new_mission_asked(&mut p, "gates", None, &ask("Navy")).unwrap();
    assert_eq!(mp::mission_files(&p, "gates").unwrap(), ["maps/gates/mission.json", "maps/gates/media.json"]);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn new_mission_offers_the_engines_endings_that_need_nothing_drawn() {
    let ids: Vec<&str> = mp::endings().iter().map(|t| t.id.as_str()).collect();
    assert!(ids.contains(&"sink-group") && ids.contains(&"survive"), "{ids:?}");
    assert!(mp::endings().iter().all(|t| t.is_ending() && !t.needs_geometry()));
}

/// "On map" (#98): a map not saved yet is refused with the reason (the new map is built from the files of the map it extends), a
/// saved one is taken, and the mission's own id or a map that is gone is never a map to start from.
#[test]
fn on_map_refuses_an_unsaved_map_its_own_id_and_a_missing_map() {
    use openprocyon_editor::map::project as maps;
    let (root, assets, m) = setup("on-map");
    let mut p = Project::open(&m, Some(assets.clone())).unwrap();
    maps::new_map(&mut p, "arena").unwrap();
    assert!(mp::has_map(&p, "arena"), "the new map is listed before it is saved");
    let why = mp::on_map_refusal(&p, "duel", "arena").expect("an unsaved map is refused");
    assert!(why.contains("unsaved"), "{why}");
    assert_eq!(mp::new_mission_asked(&mut p, "duel", Some("arena"), &ask("Navy")).unwrap_err(), why);
    assert!(mp::on_map_refusal(&p, "arena", "arena").is_some(), "its own id");
    assert!(mp::on_map_refusal(&p, "duel", "gone").is_some(), "a map that is not there");
    assert!(p.save().errors.is_empty());
    assert_eq!(mp::on_map_refusal(&p, "duel", "arena"), None, "saved, it can be extended");
    mp::new_mission_asked(&mut p, "duel", Some("arena"), &ask("Navy")).unwrap();
    assert_eq!(mp::merged_map(&p, "duel").unwrap()["id"], "duel");
    let _ = std::fs::remove_dir_all(root);
}
