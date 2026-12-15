//! Round-4 steps 4, 5, 7 and 15 as tests (editor issue #5): the Maps tab, the Missions tab and the problems panel drawn whole in the
//! shared rig, over synthetic mods in a temp folder (no game content). Each test names the step of `docs/round4.md` it stands for.
mod common;

use bevy_egui::egui;
use common::Rig;
use openprocyon::authoring::{self, Level};
use openprocyon_editor::map::skirmish as sk;
use openprocyon_editor::mission::rules_view as rv;
use openprocyon_editor::project_panel::{self, Focus};
use openprocyon_editor::{maps_panel, missions_panel};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

fn put(root: &Path, rel: &str, v: &Value) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, serde_json::to_string_pretty(v).unwrap()).unwrap();
}

/// (temp root, import, mod): the import has retail maps `red` and `blue`; the mod folder is empty but for its `mod.json`.
fn world(name: &str) -> (PathBuf, PathBuf, PathBuf) {
    let root = std::env::temp_dir().join(format!("ope-tabs-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (assets, m) = (root.join("assets"), root.join("mod"));
    for id in ["red", "blue"] {
        put(&assets, &format!("maps/{id}/map.json"), &json!({"name": id, "world_half": 1500.0, "objects": [{"type": "Isle_A", "id": 1, "pos": [0, 0, 0]}]}));
    }
    put(&assets, "ships/Ship_Retail/ship.json", &json!({"name": "Retail", "race": "Navy", "points": 10}));
    put(&m, "mod.json", &json!({"id": "t", "name": "T", "format": 1}));
    (root, assets, m)
}

/// What a tab works on: the open mod and the Maps tab's own state.
struct Tab {
    ps: project_panel::State,
    maps: maps_panel::State,
}

fn open(m: &Path, assets: &Path) -> project_panel::State {
    let mut ps = project_panel::State::default();
    ps.open(m, Some(assets.to_path_buf()), false);
    assert!(ps.project.is_some(), "the mod did not open");
    ps
}

fn maps_tab(name: &str, height: f32) -> (Rig<'static, Tab>, PathBuf) {
    let (root, assets, m) = world(name);
    let rig = Rig::new((900.0, height), Tab { ps: open(&m, &assets), maps: maps_panel::State::default() }, |ui, t| maps_panel::tab(ui, &mut t.maps, &mut t.ps));
    (rig, root)
}

fn show_map(rig: &mut Rig<Tab>, id: &str) {
    let t = rig.state_mut();
    t.maps.show_map(t.ps.project.as_mut().unwrap(), id);
    rig.settle();
}

fn y_of(rig: &Rig<Tab>, text: &str) -> f32 {
    rig.texts().iter().find(|d| d.text == text).unwrap_or_else(|| panic!("no text {text:?}")).rect.min.y
}

// ---- step 4 (UI wave 3): the map's sections are in a side column that scrolls; nothing in it moves the canvas toolbar ----

#[test]
fn the_side_column_scrolls_on_its_own_and_never_moves_the_canvas_toolbar() {
    const H: f32 = 800.0;
    let (mut rig, root) = maps_tab("scroll", H);
    show_map(&mut rig, "red");
    let closed = y_of(&rig, "Duplicate");
    let toolbar_x = rig.texts().iter().find(|d| d.text == "Duplicate").unwrap().rect.min.x;
    let settings_x = rig.texts().iter().find(|d| d.text == "Map settings").unwrap().rect.min.x;
    assert!(settings_x > toolbar_x, "the sections are in a column to the right of the canvas toolbar");
    rig.click_text("Players and teams"); // the last section first: opening the others pushes it down the column
    rig.click_text("Skirmish");
    rig.click_text("Map settings");
    let p = rig.state_mut().ps.project.as_mut().unwrap();
    for _ in 0..60 {
        sk::add_rule(p, "red").unwrap();
    }
    rig.settle();
    assert_eq!(y_of(&rig, "Duplicate"), closed, "the canvas toolbar stays where it was");
    let settings_now = rig.texts().iter().find(|d| d.text == "Map settings").map(|d| d.rect.min.x);
    assert_eq!(settings_now, Some(settings_x), "the column keeps its width when sections open");
    assert!(closed < 200.0, "the canvas toolbar is near the top: {closed}");
    let _ = std::fs::remove_dir_all(&root);
}

// ---- step 5: the backdrop state belongs to its map ----

#[test]
fn the_backdrop_path_and_message_of_one_map_are_not_shown_on_another() {
    let (mut rig, root) = maps_tab("backdrop", 1000.0);
    let pic = root.join("pic.png");
    std::fs::write(&pic, [&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A][..], b"synthetic, not a real picture"].concat()).unwrap();
    let has = |rig: &Rig<Tab>, needle: &str| rig.texts().iter().any(|d| d.text.contains(needle));
    show_map(&mut rig, "red");
    rig.click_text("Map settings");
    assert!(has(&rig, "Backdrop picture (star map): off"));
    rig.click_text("path of a .png");
    rig.type_text(&pic.display().to_string());
    rig.click_text("Copy into the mod");
    assert!(has(&rig, "Copied to maps/red/backdrop.png."), "the copy is announced");
    assert!(has(&rig, "Backdrop picture (star map): on"));
    // another map: no path, no message, backdrop off
    show_map(&mut rig, "blue");
    rig.click_text("Map settings");
    assert!(has(&rig, "Backdrop picture (star map): off"));
    assert!(!has(&rig, "Copied to") && !has(&rig, "pic.png"), "the path and the message were typed for the other map");
    // back: the file's own state
    show_map(&mut rig, "red"); // its settings are still open: the header remembers that per map
    assert!(has(&rig, "Backdrop picture (star map): on") && !has(&rig, "Copied to") && !has(&rig, "pic.png"));
    let _ = std::fs::remove_dir_all(&root);
}

/// Round-4 backlog: the scenery browser's search box has the focus when "Scenery..." opens it, so typing filters at once.
#[test]
fn the_place_scenery_filter_takes_the_focus_when_the_list_opens() {
    let (mut rig, root) = maps_tab("place-filter", 1000.0);
    show_map(&mut rig, "red");
    rig.click_text("Scenery...");
    assert!(rig.focused(), "a widget has the focus once the list is open");
    rig.type_text("Isle");
    assert!(rig.texts().iter().any(|d| d.text == "Isle"), "the typed text went into the filter box");
    // closed and opened again (the button opens and closes the window): the filter takes the focus again
    rig.click_text("Scenery...");
    assert!(!rig.texts().iter().any(|d| d.text == "Isle"), "the window is closed");
    rig.click_text("Scenery...");
    assert!(rig.focused(), "the filter has the focus again after reopening");
    let _ = std::fs::remove_dir_all(&root);
}

/// UX review: the toolbar reads as labelled groups (View, Snap, Add, Selection), left to right then top to bottom, and each
/// group's controls sit to the right of its name.
#[test]
fn the_maps_toolbar_is_in_labelled_groups_in_reading_order() {
    let (mut rig, root) = maps_tab("groups", 1000.0);
    show_map(&mut rig, "red");
    let at = |rig: &Rig<Tab>, text: &str| rig.texts().iter().find(|d| d.text == text).unwrap_or_else(|| panic!("no text {text:?}")).rect;
    let (view, add, selection) = (at(&rig, "View"), at(&rig, "Add"), at(&rig, "Selection"));
    assert!(view.min.y < add.min.y && add.min.y < selection.min.y, "View, then Add, then Selection: {view:?} {add:?} {selection:?}");
    assert!(at(&rig, "Snap").min.x > view.min.x, "Snap follows View");
    // a narrow canvas wraps a group's controls onto more lines, still to the right of its name and above the next group
    let below = |r: egui::Rect| r.translate(egui::vec2(0.0, 1000.0));
    for (group, next, controls) in [
        (view, add, &["2D plan", "3D view", "Fit"][..]),
        (add, selection, &["Scenery...", "Mine...", "New nebula", "Player"]),
        (selection, below(selection), &["Duplicate", "Delete", "Turn"]),
    ] {
        for c in controls {
            let r = at(&rig, c);
            assert!(r.min.x > group.max.x && r.min.y > group.min.y - 4.0 && r.max.y < next.min.y, "{c} is in its group: {r:?} {group:?}");
        }
    }
    let column = at(&rig, "Map settings").min.x;
    for c in ["Fit", "Grid", "Angle", "Objects", "Player", "Turn"] {
        assert!(at(&rig, c).max.x < column, "{c} wraps before the side column at {column}: {:?}", at(&rig, c));
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// UX review: one line under the toolbar says what a click on the plan does now; choosing a placing tool changes it, in place.
#[test]
fn the_mode_line_says_what_a_click_does_and_changes_when_a_tool_is_chosen() {
    let (mut rig, root) = maps_tab("mode-line", 1000.0);
    show_map(&mut rig, "red");
    let line = |rig: &Rig<Tab>| rig.texts().into_iter().find(|d| d.text.starts_with("Click ")).unwrap_or_else(|| panic!("no mode line"));
    let idle = line(&rig);
    assert!(idle.text.starts_with("Click something to select it"), "{}", idle.text);
    assert!(!rig.texts().iter().any(|d| d.text == "Nothing selected."), "the selection is said on the mode line, not a line of its own");
    rig.click_text("Scenery...");
    let item = rig.texts().into_iter().find(|d| d.text.starts_with("Isle_A")).expect("Isle_A is offered").text;
    rig.click_text(&item);
    let placing = line(&rig);
    assert!(placing.text.starts_with("Click the plan to place Isle_A."), "{}", placing.text);
    assert_eq!(placing.rect.min.y, idle.rect.min.y, "the mode line stays where it was");
    // the browser stays open while placing, its types in groups, and says what a click does under its preview
    assert!(rig.texts().iter().any(|d| d.text == "Other (1)"), "Isle_A (no Island prefix) is under Other");
    assert!(rig.texts().iter().any(|d| d.text.starts_with("Click the plan to place Isle_A. Shift keeps placing")), "the window is still open");
    let _ = std::fs::remove_dir_all(&root);
}

/// UX review: a "Legend" button over the plan opens a list of every symbol the plan draws with its meaning; closed at first.
#[test]
fn the_plan_legend_opens_on_demand_and_lists_every_symbol() {
    let (mut rig, root) = maps_tab("legend", 1000.0);
    show_map(&mut rig, "red");
    let has = |rig: &Rig<Tab>, text: &str| rig.texts().iter().any(|d| d.text == text);
    let meanings = openprocyon_editor::map::legend::ENTRIES.map(|(_, text)| text);
    assert!(has(&rig, "Legend") && !has(&rig, meanings[0]), "closed at first");
    rig.click_text("Legend");
    for m in meanings {
        assert!(has(&rig, m), "the legend lists {m:?}");
    }
    rig.click_text("Legend");
    assert!(!has(&rig, meanings[0]), "closed again");
    let _ = std::fs::remove_dir_all(&root);
}

// ---- step 7: the Missions tab at narrow and wide sizes ----

/// The Missions tab of a small mission (`m`: two players, two ships, a volume, a point, two rules) in a window `w` wide.
fn missions_tab(name: &str, w: f32) -> (Rig<'static, project_panel::State>, PathBuf) {
    let (root, assets, m) = world(name);
    put(
        &m,
        "maps/m/mission.json",
        &json!({
            "players": ["Hero", "Raiders"],
            "ships": [
                {"id": 1, "type": "Ship_Navy_Cutter", "group": "Hero", "name": "Dauntless", "primary": true, "pos": [0, 0, 0]},
                {"id": 2, "type": "Ship_Pirate_Sloop", "group": "Raiders", "name": "Raider One", "pos": [400, 600, 0]}
            ],
            "groups": {"RaiderShips": [2]},
            "volumes": {"Gate Area": [[300, 500], [500, 500], [500, 700], [300, 700]]},
            "points": [{"Name": "The Gate", "Position": [400, 600, 0]}],
            "tasks": [],
            "rules": [{"name": "Start", "conditions": [], "actions": []}, {"name": "Arrive at the gate", "conditions": [], "actions": []}]
        }),
    );
    put(&m, "maps/m/map.json", &json!({"name": "M", "world_half": 500.0}));
    put(&m, "maps/m/media.json", &json!({"speech": {}, "messages": {}, "ship_names": {}}));
    let rig = Rig::new((w, 3000.0), open(&m, &assets), missions_panel::tab);
    rv::state(rig.ctx()).lock().unwrap().mission = Some("m".into());
    let mut rig = rig;
    rig.settle();
    (rig, root)
}

#[test]
fn the_missions_tab_fits_a_narrow_and_a_wide_window_and_puts_the_plan_under_or_beside_the_list() {
    for (w, narrow) in [(500.0, true), (1200.0, false)] {
        let (rig, root) = missions_tab(if narrow { "narrow" } else { "wide" }, w);
        let texts = rig.texts();
        let at = |t: &str| texts.iter().find(|d| d.text == t).unwrap_or_else(|| panic!("no text {t:?} at width {w}")).rect;
        let cut: Vec<_> = texts.iter().filter(|d| d.rect.min.x < -1.0 || d.rect.max.x > w + 1.0).map(|d| (d.text.clone(), d.rect)).collect();
        assert!(cut.is_empty(), "text outside the {w}-wide window: {cut:?}");
        let (list, plan) = (at("Rules (2)"), at("Add volume"));
        if narrow {
            assert!(texts.iter().any(|d| d.text == "Plan"), "the plan gets a heading of its own under the list");
            assert!(plan.min.y > at("Rule 1").min.y, "narrow: the plan is under the selected rule's details: {plan:?}");
        } else {
            assert!(!texts.iter().any(|d| d.text == "Plan"), "wide: the plan is in a column, no heading");
            assert!(plan.min.x > w / 2.0 && (plan.min.y - list.min.y).abs() < 100.0, "wide: the plan is the right column, level with the list: {plan:?} and {list:?}");
        }
        let _ = std::fs::remove_dir_all(&root);
    }
}

/// Round-4 backlog: a point gets x and y boxes like a volume's vertex, and the Names list selects it even when a ship stands on it
/// (the ship wins a click on the plan).
#[test]
fn a_point_picked_in_the_names_list_is_moved_by_its_x_and_y_boxes() {
    let (mut rig, root) = missions_tab("point-xy", 1200.0);
    let position = |rig: &Rig<project_panel::State>| {
        let p = rig.state().project.as_ref().unwrap();
        openprocyon_editor::mission::project::merged_mission(p, "m").unwrap()["points"][0]["Position"].clone()
    };
    rig.click_text("Names");
    rig.click_text("The Gate");
    // a box draws its prefix and its number apart: the number right after "x " and "y "
    let texts = rig.texts();
    let after = |prefix: &str| texts.windows(2).find(|w| w[0].text == prefix).map(|w| (w[1].text.clone(), w[1].rect.center()));
    let (x, y) = (after("x ").expect("an x box"), after("y ").expect("a y box"));
    assert_eq!((x.0.as_str(), y.0.as_str()), ("400", "600"), "the point's boxes show its position");
    rig.click_at(x.1);
    rig.type_text("450");
    rig.key(egui::Key::Enter);
    assert_eq!(position(&rig), json!([450.0, 600.0, 0]), "x moved, y and z kept");
    let _ = std::fs::remove_dir_all(&root);
}

/// Round-4 step 7 backlog: arming "Add point" shows a hint, and the plan below it stays where it was.
#[test]
fn the_placing_hint_does_not_push_the_plan_down() {
    let (mut rig, root) = missions_tab("hint", 1200.0);
    let names_y = |rig: &Rig<project_panel::State>| rig.texts().into_iter().find(|d| d.text == "Names").expect("the Names header").rect.min.y;
    let before = names_y(&rig);
    rig.click_text("Add point");
    assert!(rig.texts().iter().any(|d| d.text.starts_with("Click the plan to place the point")), "the hint shows");
    assert_eq!(names_y(&rig), before, "the hint takes the line kept for it");
    let _ = std::fs::remove_dir_all(&root);
}

// ---- issue #11: the ship and weapon forms mark what a new file or entry must set ----

/// The Ships tab over the world `name`, with ship `id` selected.
fn ships_tab(name: &str, m_setup: impl FnOnce(&Path)) -> (Rig<'static, (project_panel::State, openprocyon_editor::ships_panel::State, Focus)>, PathBuf) {
    let (root, assets, m) = world(name);
    m_setup(&m);
    let mut st = openprocyon_editor::ships_panel::State::default();
    st.selected = Some("Ship_New".into());
    let import = assets.clone();
    let rig = Rig::new((1000.0, 3000.0), (open(&m, &assets), st, Focus::default()), move |ui, (ps, st, focus)| {
        openprocyon_editor::ships_panel::tab(ui, st, ps, focus, Some(&import));
    });
    (rig, root)
}

fn texts_of<S>(rig: &Rig<S>) -> Vec<String> {
    rig.texts().into_iter().map(|d| d.text).collect()
}

#[test]
fn a_new_ship_marks_its_required_fields_puts_them_first_and_says_what_is_missing() {
    let (mut rig, root) = ships_tab("req_ship", |m| put(m, "ships/Ship_New/ship.json", &json!({"race": "", "points": 5})));
    rig.settle();
    let t = texts_of(&rig);
    for label in ["Race *", "Core hit points *", "Victory point cost *", "Physics *", "Mass *"] {
        assert!(t.contains(&label.to_string()), "{label} in {t:?}");
    }
    assert!(t.contains(&"required: empty".to_string()), "race is set but empty: {t:?}");
    assert!(t.iter().any(|x| x.starts_with("required, not set")), "core HP is missing: {t:?}");
    assert!(y_of_any(&rig, "Required") < y_of_any(&rig, "Core hit points *"), "required fields come first");
    assert!(!t.contains(&"Geometry from ship".to_string()), "an optional field that is not set waits behind Show all fields");
    // issue #10: Show all fields lists them, in their sections, below the required ones
    rig.click_text("Show all fields");
    rig.settle();
    assert!(y_of_any(&rig, "Physics *") < y_of_any(&rig, "Basics") && y_of_any(&rig, "Basics") < y_of_any(&rig, "Fleet screen scene"));
    assert!(y_of_any(&rig, "Advanced") < y_of_any(&rig, "Geometry from ship"));
    assert!(!t.contains(&"Sight range *".to_string()), "an optional field has no mark");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_ship_that_extends_another_inherits_its_fields_and_marks_none() {
    let (mut rig, root) = ships_tab("req_extends", |m| put(m, "ships/Ship_New/ship.json", &json!({"extends": "Ship_Retail", "points": 12})));
    rig.settle();
    let t = texts_of(&rig);
    assert!(t.contains(&"Victory point cost".to_string()) && !t.iter().any(|x| x.ends_with(" *")), "{t:?}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn an_original_ship_reads_changed_as_soon_as_it_is_edited_and_original_again_after_undo() {
    use openprocyon_editor::theme::UNSAVED_MARK;
    let (mut rig, root) = ships_tab("ship_tag", |_| {});
    rig.settle();
    assert!(texts_of(&rig).contains(&"Ship_Retail  [original]".to_string()), "{:?}", texts_of(&rig));
    let rel = "ships/Ship_Retail/ship.json";
    {
        let p = rig.state_mut().0.project.as_mut().unwrap();
        p.open_doc(rel).unwrap();
        p.do_edits(rel, "Edit points", vec![openprocyon_editor::edit::Edit::set("/points", json!(11))]).unwrap();
    }
    rig.settle();
    assert!(texts_of(&rig).contains(&format!("{UNSAVED_MARK} Ship_Retail  [changed]")), "changed before any save: {:?}", texts_of(&rig));
    rig.state_mut().0.project.as_mut().unwrap().undo();
    rig.settle();
    assert!(texts_of(&rig).contains(&"Ship_Retail  [original]".to_string()), "original again once every edit is undone: {:?}", texts_of(&rig));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn an_original_map_reads_changed_as_soon_as_it_is_edited_and_original_again_after_undo() {
    use openprocyon_editor::theme::UNSAVED_MARK;
    let (mut rig, root) = maps_tab("map_tag", 900.0);
    show_map(&mut rig, "red");
    assert!(texts_of(&rig).contains(&"red  [original]".to_string()), "{:?}", texts_of(&rig));
    let rel = "maps/red/map.json";
    {
        let p = rig.state_mut().ps.project.as_mut().unwrap();
        p.open_doc(rel).unwrap();
        p.do_edits(rel, "Edit size", vec![openprocyon_editor::edit::Edit::set("/world_half", json!(1600.0))]).unwrap();
    }
    rig.settle();
    assert!(texts_of(&rig).contains(&format!("{UNSAVED_MARK} red  [changed]")), "changed before any save: {:?}", texts_of(&rig));
    rig.state_mut().ps.project.as_mut().unwrap().undo();
    rig.settle();
    assert!(texts_of(&rig).contains(&"red  [original]".to_string()), "original again once every edit is undone: {:?}", texts_of(&rig));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn an_original_mission_reads_changed_as_soon_as_it_is_edited_and_original_again_after_undo() {
    use openprocyon_editor::mission::{doc as mdoc, project as mproject};
    use openprocyon_editor::theme::UNSAVED_MARK;
    let (root, assets, m) = world("mission_tag");
    put(&assets, "maps/mission01/map.json", &json!({"name": "First", "world_half": 500.0}));
    put(&assets, "maps/mission01/mission.json", &json!({"players": ["Hero"], "ships": [], "tasks": [], "rules": [{"name": "Start", "conditions": [], "actions": []}]}));
    put(&assets, "maps/mission01/media.json", &json!({"speech": {}, "messages": {}, "ship_names": {}}));
    let mut rig = Rig::new((1200.0, 3000.0), open(&m, &assets), missions_panel::tab);
    rv::state(rig.ctx()).lock().unwrap().mission = Some("mission01".into());
    rig.settle();
    assert!(texts_of(&rig).contains(&"mission01  [original]".to_string()), "{:?}", texts_of(&rig));
    let rel = mproject::mission_rel("mission01").unwrap();
    rig.state_mut()
        .project
        .as_mut()
        .unwrap()
        .do_step(&rel, "Run once off", vec![openprocyon_editor::edit::Edit::set(mdoc::rule_pointer(0, Some(mdoc::RULE_RUN_ONCE)), json!(false))])
        .unwrap();
    rig.settle();
    assert!(texts_of(&rig).contains(&format!("{UNSAVED_MARK} mission01  [changed]")), "changed before any save: {:?}", texts_of(&rig));
    rig.state_mut().project.as_mut().unwrap().undo();
    rig.settle();
    assert!(texts_of(&rig).contains(&"mission01  [original]".to_string()), "original again once every edit is undone: {:?}", texts_of(&rig));
    let _ = std::fs::remove_dir_all(&root);
}

/// The maintainer's report: a duplicated ship can be deleted again from the Ships tab. The window lists the files and Cancel keeps
/// them; Delete removes the mod's folder, drops the document and selects the next ship; an original ship offers no Delete.
#[test]
fn a_ship_only_the_mod_has_is_deleted_after_a_confirmation_and_an_original_one_offers_no_delete() {
    let (mut rig, root) = ships_tab("delete_ship", |m| {
        put(m, "ships/Ship_New/ship.json", &json!({"extends": "Ship_Retail", "model": "Ship_Retail", "points": 12}));
        std::fs::write(m.join("ships/Ship_New/notes.txt"), "mine").unwrap();
    });
    let m = rig.state().0.project.as_ref().unwrap().dir.clone();
    rig.settle();
    // based on an original ship, but only the mod has it: "added", not "changed"
    assert!(texts_of(&rig).contains(&"Ship_New  [added]".to_string()), "{:?}", texts_of(&rig));
    rig.click_text("Delete ship...");
    let t = texts_of(&rig);
    for want in ["Delete ship Ship_New?", "ships/Ship_New/notes.txt", "ships/Ship_New/ship.json", openprocyon_editor::delete::NO_UNDO] {
        assert!(t.contains(&want.to_string()), "{want} in {t:?}");
    }
    rig.click_text("Cancel");
    assert!(m.join("ships/Ship_New/ship.json").is_file() && rig.state().1.confirm.is_none(), "Cancel removes nothing");
    rig.click_text("Delete ship...");
    rig.click_text("Delete");
    rig.settle();
    assert!(!m.join("ships/Ship_New").exists(), "the folder is gone");
    let (ps, st, _) = rig.state();
    assert!(ps.project.as_ref().unwrap().doc("ships/Ship_New/ship.json").is_none());
    assert_eq!(st.selected.as_deref(), Some("Ship_Retail"), "the next ship is selected");
    assert_eq!(st.released.as_deref(), Some("ships/Ship_New/ship.json"), "the 3D view is asked to let go of it");
    assert!(st.status.starts_with("Deleted ship Ship_New"), "{}", st.status);
    assert!(!texts_of(&rig).contains(&"Delete ship...".to_string()), "an original ship has no Delete");
    assert!(root.join("assets/ships/Ship_Retail/ship.json").is_file());
    let _ = std::fs::remove_dir_all(&root);
}

/// A map only the mod has is deleted from the Maps tab after the same confirmation: Cancel keeps it, Delete removes its folder (its
/// mission too) and shows the next map; an original map offers no Delete.
#[test]
fn a_map_only_the_mod_has_is_deleted_after_a_confirmation_and_an_original_one_offers_no_delete() {
    let (root, assets, m) = world("delete_map");
    put(&m, "maps/mine/map.json", &json!({"name": "Mine", "world_half": 500.0}));
    put(&m, "maps/mine/mission.json", &json!({"players": ["P"], "ships": [], "rules": []}));
    let mut rig = Rig::new((1100.0, 900.0), Tab { ps: open(&m, &assets), maps: maps_panel::State::default() }, |ui, t| maps_panel::tab(ui, &mut t.maps, &mut t.ps));
    show_map(&mut rig, "mine");
    rig.click_text("Delete map...");
    let t = texts_of(&rig);
    for want in ["Delete map mine?", "maps/mine/map.json", "maps/mine/mission.json"] {
        assert!(t.contains(&want.to_string()), "{want} in {t:?}");
    }
    // the window's own Cancel and Delete are drawn last (over the tab, which has a Delete of its own)
    let last = |rig: &Rig<Tab>, text: &str| rig.texts().into_iter().rfind(|d| d.text == text).unwrap_or_else(|| panic!("no {text:?}")).rect.center();
    let at = last(&rig, "Cancel");
    rig.click_at(at);
    assert!(m.join("maps/mine/map.json").is_file() && rig.state().maps.confirm.is_none(), "Cancel removes nothing");
    rig.click_text("Delete map...");
    let at = last(&rig, "Delete");
    rig.click_at(at);
    rig.settle();
    assert!(!m.join("maps/mine").exists(), "the folder is gone, mission and all");
    assert_eq!(rig.state().maps.map.as_deref(), Some("red"), "the next map is shown");
    assert!(texts_of(&rig).iter().any(|t| t.contains("Deleted map mine: removed maps/mine from the mod (2 files).")), "{:?}", texts_of(&rig));
    assert!(!texts_of(&rig).contains(&"Delete map...".to_string()), "an original map has no Delete");
    assert!(assets.join("maps/red/map.json").is_file());
    let _ = std::fs::remove_dir_all(&root);
}

fn y_of_any<S>(rig: &Rig<S>, text: &str) -> f32 {
    rig.texts().iter().find(|d| d.text == text).unwrap_or_else(|| panic!("no text {text:?}")).rect.min.y
}

// ---- step 15: the problems panel shows what `--check-mod --json` says ----

#[test]
fn the_problems_panel_shows_the_findings_check_mod_json_prints() {
    let (root, assets, m) = world("problems");
    // a mod with something wrong in it: a ship that extends nothing, and a ship with a misspelt key
    put(&m, "ships/Ship_Bad/ship.json", &json!({"extends": "Ship_Nowhere"}));
    put(&m, "ships/Ship_Typo/ship.json", &json!({"race": "Navy", "points": 10, "sigth": 5}));
    // what the game's `--check-mod <dir> --json` prints: `check_mod(dir, base_assets())`, its counts and the findings (game/src/cli.rs)
    let findings = authoring::check_mod(&m, Some(&assets));
    let errors = findings.iter().filter(|f| f.level == Level::Error).count();
    let inherited = findings.iter().filter(|f| f.inherited).count();
    let warnings = findings.len() - errors - inherited;
    assert!(errors > 0 && warnings > 0, "the mod must have both to make this a test: {findings:?}");
    let mut rig = Rig::new((900.0, 600.0), (open(&m, &assets), Focus::default()), |ui, (ps, focus)| {
        ps.tick(0.0); // takes in the finished check
        project_panel::problems_panel(ui, ps, focus);
    });
    // the check runs on its own thread: frames until its answer is in
    for _ in 0..400 {
        if !rig.state().0.findings.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
        rig.frame();
    }
    rig.settle();
    let mut shown: Vec<Value> = rig.state().0.findings.iter().map(|f| serde_json::to_value(f).unwrap()).collect();
    let mut printed: Vec<Value> = findings.iter().map(|f| serde_json::to_value(f).unwrap()).collect();
    let key = |v: &Value| v.to_string();
    shown.sort_by_key(key);
    printed.sort_by_key(key);
    assert_eq!(shown, printed, "the panel holds the findings the command prints");
    // the list scrolls in a 140-point area: every row it shows while the wheel takes it from the top to the bottom
    let mut texts: Vec<String> = vec![];
    let over = egui::pos2(100.0, 60.0);
    for _ in 0..12 {
        texts.extend(rig.texts().into_iter().map(|d| d.text));
        rig.wheel_at(over, egui::vec2(0.0, -40.0));
        rig.settle();
    }
    let s = |n: usize| if n == 1 { "" } else { "s" };
    assert!(texts.contains(&format!("Problems: {errors} error{}, {warnings} warning{}", s(errors), s(warnings))), "the counts are the command's: {texts:?}");
    for f in findings.iter().filter(|f| !f.inherited) {
        // the entry first; the file and the field are in the hover text
        let place = project_panel::finding_place(&f.file, &f.pointer);
        let line = if place.is_empty() { f.message.clone() } else { format!("{place}: {}", f.message) };
        assert!(texts.contains(&line), "the finding {line:?} is listed with the command's wording: {texts:?}");
    }
    let _ = std::fs::remove_dir_all(&root);
}

// ---- a skirmish script in the Missions tab (docs/phase4.md P8) ----

#[test]
fn the_skirmish_sections_button_opens_the_script_in_the_missions_tab_without_the_mission_only_parts() {
    let (root, assets, m) = world("script");
    let mut rig = Rig::new((1200.0, 3000.0), open(&m, &assets), missions_panel::tab);
    rig.settle();
    // what "Edit in the Missions tab" does: make the script, select the map in the Missions tab, ask for the tab
    let ctx = rig.ctx().clone();
    sk::edit_in_missions_tab(&ctx, rig.state_mut().project.as_mut().unwrap(), "red").unwrap();
    assert!(rv::take_tab_request(&ctx), "the editor is asked for the Missions tab");
    assert!(!rv::take_tab_request(&ctx), "once");
    assert_eq!(rv::selected_mission(&ctx).as_deref(), Some("red"));
    rig.settle();
    let texts: Vec<String> = rig.texts().into_iter().map(|d| d.text).collect();
    let has = |needle: &str| texts.iter().any(|t| t.contains(needle));
    assert!(has("skirmish script]"), "the picker says it is a script: {texts:?}");
    assert!(has("Add volume"), "the plan is there: the first page is the rules and the plan");
    assert!(!has("A skirmish script: its players"), "one page at a time");
    // the ships page
    rig.click_text("Ships and players");
    let texts: Vec<String> = rig.texts().into_iter().map(|d| d.text).collect();
    let has = |needle: &str| texts.iter().any(|t| t.contains(needle));
    assert!(has("A skirmish script: its players, teams and ships are the map's"));
    for gone in ["The human's start", "Add player", "Add ship"] {
        assert!(!has(gone), "{gone:?} is a mission's, not a script's");
    }
    assert!(!has("Add volume"), "one page at a time");
    let _ = std::fs::remove_dir_all(&root);
}

// ---- the Start screen's setup lines for a newcomer: no import, no game ----

/// The Start screen, its setup lines and the last setup action clicked.
type Start = (project_panel::State, Vec<project_panel::SetupCheck>, Option<project_panel::SetupAction>);

#[test]
fn a_newcomer_is_told_what_to_do_on_the_start_screen_and_can_locate_the_game_and_check_again_there() {
    use openprocyon::authoring::ENGINE_VERSION;
    use openprocyon::authoring::Imported;
    use openprocyon_editor::game_path::Source;
    use openprocyon_editor::{launch, playtest_panel};
    use project_panel::SetupAction;

    let dir = std::env::temp_dir().join("ope-start-nothing-here");
    let import = project_panel::import_check(Some(&dir), &Imported::Missing, None);
    assert!(import.text.contains(&format!("Install OpenProcyon {ENGINE_VERSION} and start it once")), "{}", import.text);
    // the headline says what to do; the path and the variable are the detail
    assert!(!import.text.contains(&dir.display().to_string()) && !import.text.contains("PROCYON_ASSETS"), "{}", import.text);
    assert!(import.detail.contains(&dir.display().to_string()) && import.detail.contains("PROCYON_ASSETS"), "{}", import.detail);
    assert_eq!(import.link, Some(("Download OpenProcyon", project_panel::GAME_DOWNLOAD_HELP)));
    // PROCYON_ASSETS set to a folder that does not exist: the game still uses it, so it is an error even with a ready import elsewhere
    let typo = std::env::temp_dir().join("ope-start-no-such-folder");
    let bad = project_panel::import_check(Some(&dir), &Imported::Ready, Some(&typo));
    assert!(!bad.ok && bad.text.contains("play-tests will fail"), "{}", bad.text);
    assert!(bad.detail.contains(&typo.display().to_string()) && !bad.detail.contains("Set PROCYON_ASSETS"), "{}", bad.detail);

    let missing: Result<String, String> = Err(launch::GAME_NOT_FOUND.into());
    let game = playtest_panel::game_check(&missing, Path::new("openprocyon"), Source::Path, false, None, None);
    assert!(!game.ok && game.action == Some(SetupAction::LocateGame));
    assert!(!game.text.contains("Play-test tab") && !game.text.contains("PROCYON_GAME_BIN"), "fixed here, not in another tab: {}", game.text);
    assert!(game.detail.contains("PROCYON_GAME_BIN"), "{}", game.detail);
    let picking = playtest_panel::game_check(&missing, Path::new("openprocyon"), Source::Path, true, None, None);
    assert_eq!(picking.action, None, "no second pick while one is checked");
    let env = playtest_panel::game_check(&Ok("0.0.1".into()), Path::new("openprocyon"), Source::Env, false, None, None);
    assert!(env.action.is_none() && env.text.contains("PROCYON_GAME_BIN"), "the variable wins, so no Locate: {}", env.text);

    let start: Start = (project_panel::State::default(), vec![import, game], None);
    let mut rig = Rig::new((1400.0, 900.0), start, |ui, s: &mut Start| {
        if let Some(a) = project_panel::start_screen(ui, &mut s.0, None, &s.1) {
            s.2 = Some(a);
        }
    });
    let texts: Vec<String> = rig.texts().into_iter().map(|d| d.text).collect();
    for shown in ["Download OpenProcyon", "Locate the game...", "Check again"] {
        assert!(texts.iter().any(|t| t == shown), "{shown:?} is on the Start screen: {texts:?}");
    }
    assert!(texts.iter().any(|t| t.contains("PROCYON_ASSETS")), "the detail of a line that is not ok is shown under it");
    rig.click_text("Locate the game...");
    assert_eq!(rig.state().2, Some(SetupAction::LocateGame));
    rig.click_text("Check again");
    assert_eq!(rig.state().2, Some(SetupAction::CheckAgain));

    // all ready: no button, and the detail only in the hover text
    let ok_game = playtest_panel::game_check(&Ok(ENGINE_VERSION.into()), Path::new("openprocyon"), Source::Path, false, None, None);
    rig.state_mut().1 = vec![project_panel::import_check(Some(&dir), &Imported::Ready, None), ok_game];
    rig.settle();
    let texts: Vec<String> = rig.texts().into_iter().map(|d| d.text).collect();
    for gone in ["Locate the game...", "Check again", "Download OpenProcyon"] {
        assert!(!texts.iter().any(|t| t == gone), "{gone:?} is not shown when all is ready");
    }
    assert!(!texts.iter().any(|t| t.contains("Imported assets:")), "the path is in the hover text: {texts:?}");
}

// ---- a greyed-out control says why: in sight next to it, and on hover ----

/// The texts drawn while the pointer rests on the last text `text` drawn (long enough for its hover text to show).
fn hovering<S>(rig: &mut Rig<S>, text: &str) -> Vec<String> {
    let at = rig.texts().into_iter().rev().find(|d| d.text == text).unwrap_or_else(|| panic!("no text {text:?}")).rect.center();
    rig.event(egui::Event::PointerMoved(at));
    rig.h.run_steps(60);
    let texts = texts_of(rig);
    rig.event(egui::Event::PointerGone);
    rig.settle();
    texts
}

#[test]
fn a_greyed_out_play_test_says_why_in_sight_and_the_reason_goes_once_it_can_start() {
    use openprocyon::authoring::ENGINE_VERSION;
    use openprocyon_editor::{launch, playtest_panel};
    let (root, _assets, m) = world("playtest-why");
    let mut st = playtest_panel::State::default();
    playtest_panel::set_game_version(&mut st, Err(launch::GAME_NOT_FOUND.into()));
    let choices = playtest_panel::Choices { maps: vec![playtest_panel::Choice { id: "red".into(), tag: "", kind: Some(playtest_panel::MapKind::Open) }], ships: vec![] };
    let mut rig = Rig::new((1000.0, 700.0), st, move |ui, st| playtest_panel::show(ui, st, Some(&m), 0, &choices));
    let has = |t: &[String], needle: &str| t.iter().filter(|x| x.contains(needle)).count();
    const NO_GAME: &str = "Locate the game first";
    const NO_MAP: &str = "Pick a map first";
    // no game: said under the buttons, and on the greyed-out button
    assert_eq!(has(&texts_of(&rig), NO_GAME), 1, "{:?}", texts_of(&rig));
    assert_eq!(has(&hovering(&mut rig, "Preview screenshot"), NO_GAME), 2, "and on hover");
    // a game, no map: the next thing to do
    playtest_panel::set_game_version(rig.state_mut(), Ok(ENGINE_VERSION.into()));
    rig.settle();
    let t = texts_of(&rig);
    assert!(has(&t, NO_GAME) == 0 && has(&t, NO_MAP) == 1, "{t:?}");
    assert_eq!(has(&hovering(&mut rig, "Play-test"), NO_MAP), 2, "on hover too");
    // a map: nothing greyed out, no reason left
    rig.state_mut().map = "red".into();
    rig.settle();
    let t = texts_of(&rig);
    assert!(has(&t, NO_GAME) == 0 && has(&t, NO_MAP) == 0, "{t:?}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_ship_view_add_buttons_work_without_a_name_and_say_what_a_click_does() {
    use openprocyon_editor::ship_view::{ShipView, panel, points::Kind};
    let ship = json!({"guns": {"Mount_1": {"gun": "G", "arc_deg": 90, "pos": [0, 0, 0], "rot": [0, 0, 0]}}});
    let mut view = ShipView { ship_id: "Ship_T".into(), ship, new_gun: "G".into(), ..ShipView::default() };
    view.set_guns(json!({"G": {"Mount Type": "Medium Mount"}}), None);
    let mut rig = Rig::new((360.0, 700.0), view, panel::controls);
    let t = texts_of(&rig);
    assert!(t.iter().any(|x| x == "Ship_T"), "the load picker names the ship shown: {t:?}");
    assert!(!t.iter().any(|x| x.contains("name for the Add buttons")), "no name box to fill first: {t:?}");
    rig.click_text("Add");
    assert_eq!(rig.state().armed.as_ref().map(|a| a.kind), Some(Kind::Gun), "the button works at once");
    let line = "Click the hull to place a gun mount with G (named Mount_2, rename it after). Esc stops.";
    assert!(texts_of(&rig).iter().any(|x| x == line), "the mode line names the free name: {:?}", texts_of(&rig));
    rig.click_text("Add");
    assert!(rig.state().armed.is_none(), "a second click stops placing");
    // one control for every kind: the kind is picked beside the button, and picking another while placing places that one
    rig.click_text("Add");
    let combo = rig.texts().into_iter().filter(|d| d.text == "gun").min_by(|a, b| a.rect.top().total_cmp(&b.rect.top())).expect("the kind box").rect.center();
    rig.click_at(combo);
    rig.click_text("crew walk");
    assert_eq!(rig.state().armed.as_ref().map(|a| a.kind), Some(Kind::Crew(openprocyon_editor::ship_view::points::CrewKind::Walk)));
}

#[test]
fn the_ship_views_point_kinds_are_shown_hidden_and_isolated_and_the_list_follows() {
    use openprocyon_editor::ship_view::{ShipView, panel, points::Kind};
    let ship = json!({"guns": {"Bow": {"gun": "G", "arc_deg": 90, "pos": [0, 1, 0], "rot": [0, 0, 0]}}, "homing": [0, 0, 1], "tow": {"tower": [0, -1, 0]}});
    let mut rig = Rig::new((420.0, 900.0), ShipView { ship_id: "Ship_T".into(), ship, ..ShipView::default() }, panel::controls);
    let t = texts_of(&rig);
    assert!(["gun (1)", "homing (1)", "tow (tower) (1)", "Bow", "tower"].iter().all(|x| t.iter().any(|y| y == x)), "grouped by kind with counts: {t:?}");
    // a kind unticked leaves the list and the view (the scene draws `shown`)
    rig.click_text("homing");
    assert_eq!(rig.state().hidden, [Kind::Homing]);
    assert!(rig.state().shown().iter().all(|h| h.kind != Kind::Homing));
    assert!(!texts_of(&rig).iter().any(|x| x == "homing (1)"), "{:?}", texts_of(&rig));
    // only the selected point's kind
    rig.click_text("Bow");
    assert_eq!(rig.state().selected, Some((Kind::Gun, "Bow".into())));
    rig.click_text("Only gun");
    assert!(rig.state().shown().iter().all(|h| h.kind == Kind::Gun));
    assert!(!texts_of(&rig).iter().any(|x| x == "tower"));
    rig.click_text("Show all");
    assert!(rig.state().hidden.is_empty() && rig.state().shown().len() == 3);
    // hiding the selected point's kind lets it go (the box below the kind picked for "Add", which reads "gun" too)
    let tick = rig.texts().into_iter().filter(|d| d.text == "gun").max_by(|a, b| a.rect.top().total_cmp(&b.rect.top())).unwrap().rect.center();
    rig.click_at(tick);
    assert_eq!(rig.state().selected, None);
    rig.click_text("Hide labels");
    assert!(rig.state().hide_labels);
}

#[test]
fn a_gun_is_fitted_on_its_whole_bank_or_on_one_mount_and_the_checks_bank_warning_shows() {
    use openprocyon_editor::form::FieldNote;
    use openprocyon_editor::ship_view::{ShipView, panel, points::Kind};
    let root = std::env::temp_dir().join(format!("procyon-editor-banks-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let mount = |gun: &str, bank: &str| json!({"gun": gun, "arc_deg": 60, "pos": [0, 1, 0], "rot": [0, 0, 0], "bank": bank});
    let ship = json!({"guns": {"A": mount("G", "Bank02"), "B": mount("G", "Bank02"), "C": mount("H", "Bank03")}});
    let mut view = ShipView { ship_id: "Ship_T".into(), ship, selected: Some((Kind::Gun, "A".into())), ..ShipView::default() };
    view.set_guns(json!({"G": {"Mount Type": "Medium Mount"}, "H": {"Mount Type": "Medium Mount"}, "Gun_X": {"Mount Type": "Medium Mount"}}), Some(&root));
    view.notes = vec![FieldNote { pointer: "/guns/A/gun".into(), level: openprocyon::authoring::Level::Warning, message: "bank 2 mixes guns (from the check)".into() }];
    let mut rig = Rig::new((420.0, 1000.0), view, panel::controls);
    let t = texts_of(&rig);
    assert!(["Bank 2", "Same bank: B", "whole bank (2 mounts)", "bank 3", "bank 2 mixes guns (from the check)"].iter().all(|x| t.iter().any(|y| y == x)), "{t:?}");
    // whole bank, the default: both mounts of bank 2, one step
    rig.click_text("G");
    rig.click_text("Gun_X");
    let v = rig.state();
    assert_eq!((v.ship["guns"]["A"]["gun"].as_str(), v.ship["guns"]["B"]["gun"].as_str(), v.ship["guns"]["C"]["gun"].as_str()), (Some("Gun_X"), Some("Gun_X"), Some("H")));
    assert_eq!((v.pending.len(), v.pending[0].label.as_str()), (1, "Fit Gun_X on bank 2"));
    // this mount only
    rig.click_text("this mount");
    rig.click_text("Gun_X");
    rig.click_text("H");
    let v = rig.state();
    assert_eq!((v.ship["guns"]["A"]["gun"].as_str(), v.ship["guns"]["B"]["gun"].as_str()), (Some("H"), Some("Gun_X")));
    assert_eq!(v.pending.last().unwrap().label, "Fit H on A");
    let _ = std::fs::remove_dir_all(&root);
}

// ---- the selected point's details finish a gun mount without the Form view ----

type View = openprocyon_editor::ship_view::ShipView;

/// Replaces the text of the box `id` by `text` (click, End, erase, type).
fn retype(rig: &mut Rig<View>, id: egui::Id, text: &str) {
    rig.click(id);
    rig.key(egui::Key::End);
    for _ in 0..24 {
        rig.key(egui::Key::Backspace);
    }
    rig.type_text(text);
}

/// The number box on the row of the label `label` (the first text drawn right of it on its line).
fn number_box(rig: &Rig<View>, label: &str) -> egui::Pos2 {
    let texts = rig.texts();
    let l = texts.iter().rev().find(|d| d.text == label).unwrap_or_else(|| panic!("no label {label:?}")).rect;
    texts
        .iter()
        .filter(|d| d.rect.left() > l.right() && (d.rect.center().y - l.center().y).abs() < 4.0)
        .min_by(|a, b| a.rect.left().total_cmp(&b.rect.left()))
        .expect("a box")
        .rect
        .center()
}

/// Types `text` into the number box right of `label` and presses Enter.
fn type_number(rig: &mut Rig<View>, label: &str, text: &str) {
    let at = number_box(rig, label);
    rig.click_at(at);
    rig.key(egui::Key::End);
    for _ in 0..12 {
        rig.key(egui::Key::Backspace);
    }
    rig.type_text(text);
    rig.key(egui::Key::Enter);
}

fn details_rig() -> Rig<'static, View> {
    use openprocyon::authoring::{Facts, Point};
    use openprocyon_editor::ship_view::points::Kind;
    let ship = json!({"guns": {
        "Mount_1": {"gun": "Gun_M", "arc_deg": 90, "pos": [1, 2, 3], "rot": [0, 0, 0]},
        "Mount_2": {"pos": [0, 0, 0], "rot": [0, 0, 0]},
        "Gun_Node": {"gun": "Gun_R", "arc_deg": 30, "pos": [0, 5, 0], "rot": [0, 0, 0]}
    }});
    let facts = Facts { layers: vec![], points: vec![Point { kind: "GunPlacement".into(), inferred: false, name: "Gun_Node".into(), pos: [0.0, 5.0, 0.0], yaw: 0.0 }] };
    let guns = json!({"Gun_M": {"Mount Type": "Medium Mount"}, "Gun_R": {"Mount Type": "Non-Selectable Special Mount"}, "Gun_H": {"Mount Type": "Heavy  Mount"}});
    let guns_base = json!({"Gun_M": {"Mount Type": "Medium Mount"}, "Gun_R": {"Mount Type": "Non-Selectable Special Mount"}});
    let mut view = View { ship, facts: Some(facts), selected: Some((Kind::Gun, "Mount_1".into())), guns_base, show_fixed: true, ..View::default() };
    view.set_guns(guns, None);
    Rig::new((420.0, 900.0), view, openprocyon_editor::ship_view::panel::controls)
}

#[test]
fn a_gun_mount_is_renamed_in_one_step_and_a_taken_name_or_a_model_points_name_is_refused() {
    use openprocyon_editor::ship_view::{details::name_box_id, points::Kind};
    let mut rig = details_rig();
    let t = texts_of(&rig);
    assert!(t.iter().any(|x| x == "Mount type: Medium Mount (Medium)"), "{t:?}");
    // the test's gun entries hold only a Mount Type, which the engine's loader refuses: the swap line says so
    assert!(t.iter().any(|x| x == "The game cannot read this gun's entry (see the problems list), so the Arms screen cannot offer it."), "{t:?}");
    // the legend of the arrows, in the colours of the position boxes
    let color_of = |text: &str| rig.texts().into_iter().find(|d| d.text == text).unwrap_or_else(|| panic!("no {text}")).color;
    for (legend, label) in [("starboard", "Starboard"), ("forward", "Forward"), ("up", "Up")] {
        assert_eq!(color_of(legend), color_of(label), "{legend}");
    }
    assert_ne!(color_of("up"), color_of("starboard"));
    retype(&mut rig, name_box_id(Kind::Gun, "Mount_1"), "Bow");
    rig.click_text("Rename");
    let v = rig.state();
    assert_eq!(v.pending.len(), 1, "one undo step");
    assert_eq!(v.pending[0].label, "Rename Mount_1 to Bow");
    assert_eq!(v.ship["guns"].as_object().unwrap().keys().collect::<Vec<_>>(), ["Bow", "Mount_2", "Gun_Node"], "the mount keeps its place");
    assert_eq!(v.selected, Some((Kind::Gun, "Bow".into())), "the renamed mount stays selected");
    // a taken name (case ignored) is refused, with the reason in sight
    retype(&mut rig, name_box_id(Kind::Gun, "Bow"), "mount_2");
    assert!(texts_of(&rig).iter().any(|x| x == "mount_2 is taken: another gun has that name."), "{:?}", texts_of(&rig));
    rig.click_text("Rename");
    assert_eq!(rig.state().pending.len(), 1, "nothing renamed");
    // a mount named after the model's own point shows its name read-only and why
    rig.state_mut().selected = Some((Kind::Gun, "Gun_Node".into()));
    rig.settle();
    let t = texts_of(&rig);
    assert!(t.iter().any(|x| x.contains("would detach the mount")), "{t:?}");
    assert!(!t.iter().any(|x| x == "Rename"), "no Rename button: {t:?}");
    assert!(t.iter().any(|x| x == "Fixed: cannot be swapped on the Arms screen."), "{t:?}");
}

#[test]
fn a_gun_is_picked_and_the_position_heading_and_delete_of_the_details_edit_the_mount() {
    use openprocyon_editor::ship_view::points::Kind;
    let mut rig = details_rig();
    rig.state_mut().selected = Some((Kind::Gun, "Mount_2".into()));
    rig.settle();
    let t = texts_of(&rig);
    assert!(t.iter().any(|x| x == "Required: pick the gun this mount carries.") && t.iter().any(|x| x == "Required: a gun mount needs a firing arc."), "{t:?}");
    rig.click_text("(pick a gun)");
    rig.type_text("heavy");
    let t = texts_of(&rig);
    assert!(t.iter().any(|x| x == "Heavy Mount (1)") && t.iter().any(|x| x == "Gun_H (added)") && !t.iter().any(|x| x == "Gun_M"), "the filter and the groups: {t:?}");
    rig.click_text("Gun_H (added)");
    assert_eq!(rig.state().ship["guns"]["Mount_2"]["gun"], "Gun_H");
    let t = texts_of(&rig);
    assert!(
        t.iter().any(|x| x == "Mount type: Heavy Mount (Heavy)")
            && t.iter().any(|x| x == "The game cannot read this gun's entry (see the problems list), so the Arms screen cannot offer it."),
        "{t:?}"
    );
    // the position in ship terms and the heading in degrees
    type_number(&mut rig, "Up", "2.5");
    assert_eq!(rig.state().ship["guns"]["Mount_2"]["pos"], json!([0.0, 0.0, 2.5]));
    type_number(&mut rig, "Heading", "90");
    let h = rig.state().ship["guns"]["Mount_2"]["rot"][0].as_f64().unwrap();
    assert!((h - std::f64::consts::FRAC_PI_2).abs() < 1e-5, "{h}");
    let steps = rig.state().pending.len();
    rig.click_text("Delete point");
    let v = rig.state();
    assert!(v.ship["guns"].get("Mount_2").is_none() && v.pending.len() == steps + 1 && v.selected.is_none());
    assert_eq!(v.pending.last().unwrap().label, "Delete gun Mount_2");
}

// ---- a new entry is based on another: it is written as `extends` alone ----

#[test]
fn a_new_gun_is_based_on_a_picked_gun_and_one_undo_removes_it() {
    use openprocyon_editor::weapons_panel::{self, Table};
    let (root, assets, m) = world("new-gun");
    put(&assets, "data/weapons/guns.json", &json!({"Gun_A": {"MuzzleSpeed": 10}}));
    put(&assets, "data/weapons/bullets.json", &json!({"B1": {"lifetime": 3}}));
    let mut st = weapons_panel::State::default();
    *st.new_name() = "Gun_N".into();
    *st.new_parent() = "Gun_A".into();
    let import = assets.clone();
    let mut rig = Rig::new((1200.0, 900.0), (open(&m, &assets), st, Focus::default()), move |ui, (ps, st, focus)| {
        weapons_panel::tab(ui, st, ps, focus, Some(&import));
    });
    assert!(!texts_of(&rig).iter().any(|t| t.contains("from scratch")), "no entry the game refuses can be started");
    rig.click_text("New gun");
    let entry =
        |rig: &Rig<(project_panel::State, weapons_panel::State, Focus)>| rig.state().0.project.as_ref().unwrap().doc(Table::Guns.rel()).unwrap().edited.get("Gun_N").cloned();
    assert_eq!(entry(&rig), Some(json!({"extends": "Gun_A"})), "the parent's name and nothing else");
    rig.settle();
    let t = texts_of(&rig);
    assert!(t.iter().any(|x| x == "Gun_A") && t.iter().any(|x| x.starts_with("Delete gun")), "the parent picker and Delete are shown: {t:?}");
    rig.state_mut().0.project.as_mut().unwrap().undo();
    assert_eq!(entry(&rig), None, "one undo takes the whole new entry back");
    let _ = std::fs::remove_dir_all(&root);
}

// ---- the 3D ship view's side panel stops at the bottom of its space and its point list scrolls ----

#[test]
fn the_ship_view_controls_stay_inside_a_low_panel_and_the_point_list_scrolls() {
    use openprocyon_editor::ship_view::{ShipView, panel};
    let guns: serde_json::Map<String, Value> = (0..20).map(|i| (format!("G{i:02}"), json!({"gun": "X", "pos": [0, i, 0], "rot": [0, 0, 0]}))).collect();
    let view = ShipView { ship: json!({ "guns": guns }), ..ShipView::default() };
    // as in the editor: the problems drawer at the bottom first, then the side panel beside the 3D view
    let (h, drawer) = (620.0, 100.0);
    let mut rig = Rig::new((600.0, h), view, move |ui, view| {
        egui::Panel::bottom("drawer").exact_size(drawer).show(ui, |ui| ui.label("drawer"));
        egui::Panel::right("side").show(ui, |ui| panel::controls(ui, view));
    });
    let side = egui::containers::panel::PanelState::load(rig.ctx(), egui::Id::new("side")).expect("the side panel was drawn").outer_rect;
    assert!(side.max.y <= h - drawer + 0.5, "the side panel ends at {}, under the drawer's top {}", side.max.y, h - drawer);
    let t = texts_of(&rig);
    assert!(t.iter().any(|x| x == "G00") && !t.iter().any(|x| x == "G19"), "the list shows its first rows: {t:?}");
    let over = rig.texts().into_iter().find(|d| d.text == "G00").unwrap().rect.center();
    for _ in 0..10 {
        rig.wheel_at(over, egui::vec2(0.0, -80.0));
        rig.settle();
    }
    let t = texts_of(&rig);
    assert!(t.iter().any(|x| x == "G19"), "the wheel over the list brings its last row in: {t:?}");
}

// ---- a misspelt key is fixed from the problems list, as one undoable step (roadmap B3) ----

/// Frames until the check under way has finished and its findings are in.
fn wait_check<S>(rig: &mut Rig<S>, ps: impl Fn(&S) -> &project_panel::State) {
    for _ in 0..400 {
        rig.frame();
        if !ps(rig.state()).checking() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    rig.settle();
}

#[test]
fn a_misspelt_key_has_a_fix_button_that_renames_it_and_one_undo_takes_it_back() {
    let (root, assets, m) = world("fix");
    put(&assets, "data/weapons/guns.json", &json!({"Gun_A": {"MuzzleSpeed": 10}}));
    // a misspelt key (the engine names the nearest key) and a misspelt gun name (the engine names the nearest gun: a value, not a key)
    put(&m, "ships/Ship_Typo/ship.json", &json!({"extends": "Ship_Retail", "sigth": 5, "guns": {"M": {"gun": "Gun_Ax", "pos": [0, 0, 0], "rot": [0, 0, 0]}}}));
    let mut rig = Rig::new((900.0, 400.0), (open(&m, &assets), Focus::default()), |ui, (ps, focus)| {
        ps.tick(0.0);
        project_panel::problems_panel(ui, ps, focus);
    });
    wait_check(&mut rig, |s| &s.0);
    let found = rig.state().0.findings.clone();
    let typo = found.iter().find(|f| f.pointer == "/sigth").unwrap_or_else(|| panic!("{found:#?}"));
    assert_eq!(typo.suggestion.as_deref(), Some("sight"));
    let gun = found.iter().find(|f| f.pointer == "/guns/M/gun").unwrap_or_else(|| panic!("{found:#?}"));
    assert_eq!(gun.suggestion.as_deref(), Some("Gun_A"), "the other finding has a suggestion too");
    // only the misspelt key has the button
    assert_eq!(texts_of(&rig).iter().filter(|t| *t == "Fix").count(), 1, "{:?}", texts_of(&rig));
    let fix_y = rig.texts().into_iter().find(|d| d.text == "Fix").unwrap().rect.center().y;
    let row_y = rig.texts().into_iter().find(|d| d.text.contains("unknown key 'sigth'")).unwrap().rect.center().y;
    assert!((fix_y - row_y).abs() < 4.0, "the button is on the misspelt key's row");
    let hover = hovering(&mut rig, "Fix");
    assert!(hover.iter().any(|t| t == "Rename sigth to sight, in ships/Ship_Typo/ship.json. One Undo takes it back."), "{hover:?}");
    rig.click_text("Fix");
    {
        let ps = &rig.state().0;
        let p = ps.project.as_ref().unwrap();
        let doc = &p.doc("ships/Ship_Typo/ship.json").unwrap().edited;
        assert_eq!((doc.get("sight"), doc.get("sigth")), (Some(&json!(5)), None), "renamed, value kept");
        assert_eq!(p.undo_label(), Some("Rename sigth to sight"));
        // the check started with the fix may be running or already done: either way it is of the mod as it is now
        let last = ps.last_check();
        assert!(last == "Checking the mod..." || last.starts_with("Last check:"), "the mod is checked again: {last}");
    }
    wait_check(&mut rig, |s| &s.0);
    assert!(!rig.state().0.findings.iter().any(|f| f.pointer == "/sigth"), "the check no longer finds it");
    assert!(rig.state().0.findings.iter().any(|f| f.pointer == "/guns/M/gun"), "the gun is still wrong");
    assert!(!texts_of(&rig).contains(&"Fix".to_string()), "no fix left");
    // one undo takes it back
    let p = rig.state_mut().0.project.as_mut().unwrap();
    assert_eq!(p.undo().as_deref(), Some("Rename sigth to sight"));
    let doc = &p.doc("ships/Ship_Typo/ship.json").unwrap().edited;
    assert_eq!((doc.get("sigth"), doc.get("sight")), (Some(&json!(5)), None));
    assert!(p.undo_label().is_none(), "the fix was one step");
    let _ = std::fs::remove_dir_all(&root);
}

// ---- the problems drawer stays out of the way: closed with nothing to show, opened when a check finds problems ----

#[test]
fn the_problems_drawer_is_closed_at_no_problem_opens_when_problems_appear_and_stays_closed_once_closed() {
    use openprocyon_editor::theme::{ERROR_MARK, WARNING_MARK};
    let (root, assets, m) = world("drawer");
    let mut rig = Rig::new((1000.0, 200.0), open(&m, &assets), |ui, ps| {
        ps.tick(0.0);
        project_panel::mod_bar(ui, ps, None);
    });
    assert!(rig.state().problems_hidden, "closed while the first check runs");
    wait_check(&mut rig, |s| s);
    let (e, w) = openprocyon_editor::project::problems::counts(&rig.state().findings);
    assert_eq!(e + w, 0, "the clean mod has no problem: {:#?}", rig.state().findings);
    assert!(rig.state().problems_hidden, "closed: nothing to show");
    // typing a misspelt key changes nothing until a check has run (no open and close on every edit)
    let p = rig.state_mut().project.as_mut().unwrap();
    p.open_new_doc("ships/Ship_T/ship.json", Some("Ship_Retail"), Value::Null).unwrap();
    p.do_edits("ships/Ship_T/ship.json", "Set sigth", vec![openprocyon_editor::edit::Edit::set("/sigth", json!(5))]).unwrap();
    for _ in 0..10 {
        rig.frame();
    }
    assert!(rig.state().problems_hidden);
    // a check (Check, or a save) finds it: the drawer opens by itself
    rig.state_mut().check();
    wait_check(&mut rig, |s| s);
    let (e, w) = openprocyon_editor::project::problems::counts(&rig.state().findings);
    assert!(w > 0, "{:#?}", rig.state().findings);
    assert!(!rig.state().problems_hidden, "problems appeared: opened");
    // the counts in the mod bar close it, and it stays closed through later checks that still find the problem
    let badge = format!("{ERROR_MARK} {e}   {WARNING_MARK} {w}");
    let hover = hovering(&mut rig, &badge);
    let s = |n: usize| if n == 1 { "" } else { "s" };
    let says = format!("{e} error{}, {w} warning{}. Click to hide the problems list.", s(e), s(w));
    assert!(hover.iter().any(|t| t.starts_with(&says)), "{says:?} in {hover:?}");
    rig.click_text(&badge);
    assert!(rig.state().problems_hidden, "closed by the user");
    rig.state_mut().check();
    wait_check(&mut rig, |s| s);
    assert!(rig.state().problems_hidden, "the next check does not open it again");
    // fixed: closed; broken again: opened again
    rig.state_mut().project.as_mut().unwrap().undo();
    rig.state_mut().problems_hidden = false;
    rig.state_mut().check();
    wait_check(&mut rig, |s| s);
    assert!(rig.state().problems_hidden, "nothing left to show: closed");
    rig.state_mut().project.as_mut().unwrap().redo();
    rig.state_mut().check();
    wait_check(&mut rig, |s| s);
    assert!(!rig.state().problems_hidden, "problems again: opened");
    let _ = std::fs::remove_dir_all(&root);
}

// ---- "Add gun" takes the gun and the arc first, so the mount is placed complete ----

#[test]
fn a_mount_placed_with_a_gun_chosen_while_placing_is_created_complete() {
    use openprocyon_editor::ship_view::{Loaded, ShipView, panel, points::Kind};
    let ship = json!({"guns": {"Mount_1": {"gun": "Gun_M", "arc_deg": 45, "pos": [0, 0, 0], "rot": [0, 0, 0]}}});
    let mut view = ShipView::default();
    // loaded as the editor loads a ship: the arc box starts at its last mount's arc
    view.set(Loaded { ship_id: "Ship_T".into(), ship, glb: None, facts: None, backdrop: vec![] });
    view.set_guns(json!({"Gun_M": {"Mount Type": "Medium Mount"}, "Gun_H": {"Mount Type": "Heavy Mount"}}), None);
    let mut rig = Rig::new((420.0, 900.0), view, panel::controls);
    assert!(texts_of(&rig).iter().any(|x| x == "A new mount gets:"), "the gun is picked before Add gun");
    // no gun picked: "Add gun" is greyed out with the reason, and a click arms nothing
    rig.click_text("Add");
    assert!(rig.state().armed.is_none(), "refused without a gun");
    assert!(hovering(&mut rig, "Add").iter().any(|x| x.contains("Pick the new mount's gun first")), "the reason on hover");
    rig.click_text("(pick a gun)");
    rig.click_text("Gun_H");
    rig.click_text("Add");
    let t = texts_of(&rig);
    assert!(t.iter().any(|x| x == "45"), "the arc of the last mount: {t:?}");
    assert!(t.iter().any(|x| x == "Click the hull to place a gun mount with Gun_H (named Mount_2, rename it after). Esc stops."), "{t:?}");
    assert!(t.iter().any(|x| x == "The game cannot read this gun's entry (see the problems list), so the Arms screen cannot offer it."), "{t:?}");
    // what a click on the hull does (the 3D scene calls this with the point it hit)
    rig.state_mut().place_at(Kind::Gun, [1.0, 2.0, 3.0]);
    rig.settle();
    let v = rig.state();
    assert_eq!(v.ship["guns"]["Mount_2"], json!({"gun": "Gun_H", "arc_deg": 45.0, "pos": [1.0, 2.0, 3.0], "rot": [0.0, 0.0, 0.0]}));
    assert_eq!((v.pending.len(), v.selected.clone(), v.armed.is_none()), (1, Some((Kind::Gun, "Mount_2".into())), true), "one step, selected, placing stops");
    let t = texts_of(&rig);
    assert!(!t.iter().any(|x| x.starts_with("Required")), "nothing left to fill: {t:?}");
}

// ---- the Play-test tab: one searchable picker each for map and ship (editor issue #14) ----

/// The Play-test tab over a mod with a map and a ship of its own and a changed retail ship; the game is "found".
fn playtest_tab(name: &str, setup: impl FnOnce(&Path, &Path)) -> (Rig<'static, openprocyon_editor::playtest_panel::State>, PathBuf, PathBuf) {
    use openprocyon_editor::playtest_panel;
    let (root, assets, m) = world(name);
    put(&m, "maps/mine/map.json", &json!({"name": "Mine", "world_half": 1000.0, "campaign": true, "objects": []}));
    put(&m, "ships/Ship_Mine/ship.json", &json!({"name": "Mine", "race": "Navy", "points": 5}));
    put(&m, "ships/Ship_Retail/ship.json", &json!({"extends": "Ship_Retail", "points": 12}));
    setup(&assets, &m);
    let ps = open(&m, &assets);
    let choices = playtest_panel::choices(ps.project.as_ref());
    let mut st = playtest_panel::State::default();
    playtest_panel::set_game_version(&mut st, Ok(openprocyon::authoring::ENGINE_VERSION.into()));
    let dir = m.clone();
    let rig = Rig::new((1000.0, 700.0), st, move |ui, st| playtest_panel::show(ui, st, Some(&dir), 0, &choices));
    (rig, root, m)
}

#[test]
fn the_map_and_ship_pickers_filter_mark_the_mods_own_and_take_an_unknown_id_with_a_warning() {
    use openprocyon_editor::playtest_panel::{self, NO_MAP, NO_SHIP};
    let (mut rig, root, m) = playtest_tab("pickers", |_, _| {});
    // the map list: filtered by what is typed, the mod's own marked
    rig.click_text(NO_MAP);
    let t = texts_of(&rig);
    assert!(t.iter().any(|x| x == "mine (added)") && t.iter().any(|x| x == "red"), "{t:?}");
    rig.type_text("mi");
    let t = texts_of(&rig);
    assert!(t.iter().any(|x| x == "mine (added)") && !t.iter().any(|x| x == "red" || x == "blue"), "the filter: {t:?}");
    rig.click_text("mine (added)");
    assert_eq!(rig.state().map, "mine");
    // the ship list: the mod's own first, an added and a changed one marked
    rig.click_text(NO_SHIP);
    let t = texts_of(&rig);
    let at = |s: &str| t.iter().position(|x| x == s).unwrap_or_else(|| panic!("no {s:?} in {t:?}"));
    assert!(at("Ship_Mine (added)") < at("Ship_Retail (changed)"), "{t:?}");
    // an id the list does not have: taken as typed, warned about, and still launched
    rig.type_text("Ship_Scripted");
    rig.click_text("Use \"Ship_Scripted\" (not in the list)");
    assert_eq!(rig.state().ship, "Ship_Scripted");
    let t = texts_of(&rig);
    assert!(t.iter().any(|x| x == "\"Ship_Scripted\" is not a ship of your game or of this mod, so the game may not find it."), "{t:?}");
    let args = playtest_panel::planned_launch(rig.state(), &m).args();
    assert!(args.windows(2).any(|w| w[0] == "--ship" && w[1] == "Ship_Scripted") && args.windows(2).any(|w| w[0] == "--map" && w[1] == "mine"), "{args:?}");
    // Enter in the filter box takes the id that is the typed text (case ignored), else the text as typed
    rig.click_text("Ship_Scripted");
    rig.type_text("ship_retail");
    rig.key(egui::Key::Enter);
    assert_eq!(rig.state().ship, "Ship_Retail");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn maps_are_grouped_by_kind_and_a_mission_takes_the_ship_and_greys_out_the_lobby_with_the_reason_in_sight() {
    use openprocyon_editor::playtest_panel::{self, LOBBY_ONLY_SKIRMISH, NO_MAP, SHIP_MISSION};
    let (mut rig, root, m) = playtest_tab("kinds", |assets, _| {
        put(assets, "maps/open_sea/map.json", &json!({"name": "Open", "world_half": 1500.0, "assemble": true, "objects": []}));
        put(assets, "maps/mission01/map.json", &json!({"name": "M1", "world_half": 1500.0, "objects": []}));
        put(assets, "maps/mission01/mission.json", &json!({"ships": [], "rules": []}));
    });
    rig.click_text(NO_MAP);
    let t = texts_of(&rig);
    // a heading reads with its count: "Missions: ... (1)"
    let at = |s: &str| t.iter().position(|x| x == s || x.starts_with(&format!("{s} ("))).unwrap_or_else(|| panic!("no {s:?} in {t:?}"));
    // the maps where your ship is used first; the missions last
    assert!(at("Skirmish maps: your ship is used") < at("open_sea") && at("open_sea") < at("red"), "{t:?}");
    assert!(at("red") < at("Other maps: your ship is used") && at("Other maps: your ship is used") < at("mine (added)"), "{t:?}");
    let missions = "Missions: your ship replaces the one you command";
    assert!(at("mine (added)") < at(missions) && at(missions) < at("mission01"), "{t:?}");
    rig.click_text("mission01");
    rig.state_mut().ship = "Ship_Retail".into();
    rig.settle();
    let t = texts_of(&rig);
    assert!(t.iter().any(|x| x == "Mission"), "the kind beside the map: {t:?}");
    assert!(t.iter().any(|x| x.starts_with("A mission: Ship_Retail replaces the class of the ship you command")), "what happens, in sight: {t:?}");
    assert!(t.iter().any(|x| x == LOBBY_ONLY_SKIRMISH), "{t:?}");
    assert!(hovering(&mut rig, "Ship").iter().any(|x| x == SHIP_MISSION), "and on the picker's label");
    // the game uses the ship on a mission (the human's own ship becomes that class): the picker stays open
    let args = playtest_panel::planned_launch(rig.state(), &m).args();
    assert!(args.windows(2).any(|w| w[0] == "--ship" && w[1] == "Ship_Retail") && args.iter().any(|a| a == "mission01"), "{args:?}");
    // a skirmish map: the ship is used, and the line says so
    rig.state_mut().map = "red".into();
    rig.settle();
    let t = texts_of(&rig);
    assert!(t.iter().any(|x| x == "Skirmish map with its own fleets"), "{t:?}");
    assert!(t.iter().any(|x| x.starts_with("A battle straight on red: Ship_Retail is your ship")), "{t:?}");
    assert!(!t.iter().any(|x| x == LOBBY_ONLY_SKIRMISH));
    let args = playtest_panel::planned_launch(rig.state(), &m).args();
    assert!(args.windows(2).any(|w| w[0] == "--ship" && w[1] == "Ship_Retail"), "{args:?}");
    // the lobby on a map with its own fleets: the ship is not used, and the way out is named
    rig.click_text("Play through the skirmish lobby");
    let t = texts_of(&rig);
    assert!(
        t.iter().any(|x| x.contains("every player gets the fleet red places for it")
            && x.ends_with("Untick \"Play through the skirmish lobby\", or choose a map from \"Skirmish maps, open: your ship is used\", to play Ship_Retail.")),
        "{t:?}"
    );
    assert!(hovering(&mut rig, "Ship_Retail (changed)").iter().any(|x| x == playtest_panel::SHIP_LOBBY), "the ship is greyed out, with the reason");
    // the lobby on an open map: the ship is your fleet, sent in the lobby's spec
    rig.state_mut().map = "open_sea".into();
    rig.settle();
    let t = texts_of(&rig);
    assert!(t.iter().any(|x| x == "Through the skirmish lobby: Ship_Retail is your fleet; the computers assemble theirs."), "{t:?}");
    let args = playtest_panel::planned_launch(rig.state(), &m).args();
    assert!(args.iter().any(|a| a.to_string_lossy().starts_with("map=open_sea;") && a.to_string_lossy().ends_with(";fleet=Ship_Retail")), "{args:?}");
    let _ = std::fs::remove_dir_all(&root);
}

/// The maintainer's report: "New ship..." and "New base..." opened under the list ran below the window. The list now makes room.
#[test]
fn the_new_ship_and_new_base_sections_stay_in_the_window_when_opened() {
    let (root, assets, m) = world("new_sections_room");
    let import = assets.clone();
    let height = 700.0;
    let mut rig = Rig::new((1000.0, height), (open(&m, &assets), openprocyon_editor::ships_panel::State::default(), Focus::default()), move |ui, (ps, st, focus)| {
        openprocyon_editor::ships_panel::tab(ui, st, ps, focus, Some(&import));
    });
    rig.settle();
    rig.click_text("New ship...");
    rig.settle();
    rig.click_text("New base...");
    rig.settle();
    let last = "New base from your own model (.glb)...";
    let bottom = rig.texts().iter().find(|d| d.text == last).unwrap_or_else(|| panic!("no {last:?}")).rect.max.y;
    assert!(bottom <= height, "the last button of New base ends at {bottom}, the window at {height}");
    let row = rig.texts().iter().find(|d| d.text.starts_with("Ship_Retail")).map(|d| d.rect.max.y);
    assert!(row.is_some_and(|y| y <= height), "a ship of the list still shows: {row:?}");
    let _ = std::fs::remove_dir_all(&root);
}

// ---- #83: Duplicate asks for the name: it fills the tab's "New ..." row, and nothing is made until that is confirmed ----

fn right_click_text<S>(rig: &mut Rig<S>, starts: &str) {
    let at = rig.texts().into_iter().find(|t| t.text.starts_with(starts)).unwrap_or_else(|| panic!("no text {starts:?} drawn")).rect.center();
    let b = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::NONE };
    rig.event(egui::Event::PointerMoved(at));
    rig.event(b(true));
    rig.event(b(false));
    rig.settle();
}

/// Ctrl+A in the focused text box: what is typed next replaces its text.
fn select_all<S>(rig: &mut Rig<S>) {
    let e = |pressed| egui::Event::Key { key: egui::Key::A, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::COMMAND };
    rig.event(e(true));
    rig.event(e(false));
}

fn has_text<S>(rig: &Rig<S>, text: &str) -> bool {
    rig.texts().iter().any(|d| d.text == text)
}

#[test]
fn duplicating_an_asteroid_asks_for_the_name_refuses_a_bad_one_at_once_and_keeps_the_list_on_asteroids() {
    use openprocyon::authoring::SceneryKind;
    use openprocyon_editor::ships_panel::{self, ship_rel};
    let (root, assets, m) = world("dup_asteroid");
    put(&assets, "ships/Asteroid_Rock_Armed/ship.json", &json!({"points": 0, "scene": "rock"}));
    // a per-class table has an entry under the first name a copy would get: that name is taken
    put(&assets, "data/collision.json", &json!({"Asteroid_Rock_Armed_copy": {"min": [-1, -1, -1], "max": [1, 1, 1]}}));
    let mut st = ships_panel::State::default();
    st.kind = Some(authoring::ClassRole::Scenery(SceneryKind::Asteroid));
    let import = assets.clone();
    let mut rig = Rig::new((1000.0, 900.0), (open(&m, &assets), st, Focus::default()), move |ui, (ps, st, focus)| {
        ships_panel::tab(ui, st, ps, focus, Some(&import));
    });
    let made = |rig: &Rig<(project_panel::State, ships_panel::State, Focus)>, id: &str| rig.state().0.project.as_ref().unwrap().doc(&ship_rel(id)).map(|d| d.parent.clone());
    right_click_text(&mut rig, "Asteroid_Rock_Armed  [");
    rig.click_text("Duplicate");
    assert!(has_text(&rig, "Asteroid_Rock_Armed_copy2"), "New ship... opened with a free name: {:?}", texts_of(&rig));
    assert!(has_text(&rig, "Copy of Asteroid_Rock_Armed") && !has_text(&rig, "New ship..."), "the section says what is copied: {:?}", texts_of(&rig));
    assert!(!has_text(&rig, "Race") && !has_text(&rig, "New ship from your own model (.glb)..."), "no rows of a ship from your own model");
    assert!(rig.focused(), "the id box has the focus");
    let bottom = rig.texts().iter().find(|d| d.text == "Create").unwrap().rect.max.y;
    assert!(bottom <= 900.0, "the opened section stays in the window (#76): Create ends at {bottom}");
    assert!(rig.state().0.project.as_ref().unwrap().dirty_rels().is_empty(), "nothing is made yet");
    // a name a table has: refused as it is typed, and Create does nothing
    rig.key(egui::Key::Backspace);
    assert!(rig.texts().iter().any(|d| d.text.starts_with("'Asteroid_Rock_Armed_copy' is taken")), "{:?}", texts_of(&rig));
    let asked = rig.state().1.status.clone();
    rig.click_text("Create");
    assert_eq!(made(&rig, "Asteroid_Rock_Armed_copy"), None);
    assert_eq!(rig.state().1.status, asked, "Create is greyed out: it did not even try");
    // a character a folder name cannot have (the click on Create took the focus from the box)
    rig.click_text("Asteroid_Rock_Armed_copy");
    select_all(&mut rig);
    rig.type_text("Peb ble");
    assert!(rig.texts().iter().any(|d| d.text.contains("a ship id is letters, digits")), "{:?}", texts_of(&rig));
    select_all(&mut rig);
    rig.type_text("Pebble");
    assert!(!rig.texts().iter().any(|d| d.text.contains("is taken") || d.text.contains("letters, digits")), "a free name is not refused");
    rig.click_text("Create");
    assert_eq!(made(&rig, "Pebble"), Some(Some("Asteroid_Rock_Armed".into())), "the copy extends the original");
    rig.settle();
    let st = &rig.state().1;
    assert_eq!(st.selected.as_deref(), Some("Pebble"));
    assert_eq!(st.kind(), authoring::ClassRole::Scenery(SceneryKind::Asteroid), "the list stays on the asteroids");
    assert!(rig.texts().iter().any(|d| d.text.ends_with("Pebble  [added]")), "{:?}", texts_of(&rig));
    assert!(has_text(&rig, "New ship...") && !has_text(&rig, "Copy of Asteroid_Rock_Armed"), "the copy is over: {:?}", texts_of(&rig));
    // Duplicate again, then close the section: the next "New ship..." is empty
    right_click_text(&mut rig, "Asteroid_Rock_Armed  [");
    rig.click_text("Duplicate");
    rig.click_text("Copy of Asteroid_Rock_Armed");
    rig.click_text("New ship...");
    assert!(has_text(&rig, "(pick a ship)") && !has_text(&rig, "Asteroid_Rock_Armed_copy2"), "nothing of the copy is left: {:?}", texts_of(&rig));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn duplicating_a_gun_asks_for_the_name_without_a_space_and_refuses_a_bad_one_at_once() {
    use openprocyon_editor::weapons_panel::{self, Table};
    let (root, assets, m) = world("dup_gun");
    put(&assets, "data/weapons/guns.json", &json!({"Gun_A": {"MuzzleSpeed": 10}, "Gun_A_copy": {"MuzzleSpeed": 11}}));
    put(&assets, "data/weapons/bullets.json", &json!({"B1": {"lifetime": 3}}));
    let import = assets.clone();
    let mut rig = Rig::new((1200.0, 900.0), (open(&m, &assets), weapons_panel::State::default(), Focus::default()), move |ui, (ps, st, focus)| {
        weapons_panel::tab(ui, st, ps, focus, Some(&import));
    });
    let entry = |rig: &Rig<(project_panel::State, weapons_panel::State, Focus)>, name: &str| {
        rig.state().0.project.as_ref().unwrap().doc(Table::Guns.rel()).unwrap().edited.get(name).cloned()
    };
    right_click_text(&mut rig, "Gun_A  [");
    rig.click_text("Duplicate");
    assert!(has_text(&rig, "Gun_A_copy2"), "the name row is filled, with no space: {:?}", texts_of(&rig));
    assert!(rig.focused(), "the name box has the focus");
    assert_eq!(entry(&rig, "Gun_A_copy2"), None, "nothing is made yet");
    rig.key(egui::Key::Backspace);
    assert!(has_text(&rig, "'Gun_A_copy' exists already."), "{:?}", texts_of(&rig));
    select_all(&mut rig);
    rig.type_text("$x");
    assert!(has_text(&rig, "A name cannot start with '$'."), "{:?}", texts_of(&rig));
    let asked = rig.state().1.status.clone();
    rig.click_text("New gun");
    assert_eq!(entry(&rig, "$x"), None);
    assert_eq!(rig.state().1.status, asked, "New gun is greyed out: it did not even try");
    rig.click_text("$x");
    select_all(&mut rig);
    rig.type_text("Gun_Long");
    rig.click_text("New gun");
    assert_eq!(entry(&rig, "Gun_Long"), Some(json!({"extends": "Gun_A"})), "the copy is based on the original");
    assert_eq!(rig.state().1.selected.as_deref(), Some("Gun_Long"));
    let _ = std::fs::remove_dir_all(&root);
}
