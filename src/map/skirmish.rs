//! The skirmish part of the Maps tab (docs/phase4.md P8, work item T10): what makes a map list in the skirmish lobby, how the game
//! ends, the map's own `script.json` rules and `media.json` words, and the shortcut that plays the map through the lobby.
//!
//! Everything here is an edit of a project document, one undo step each, so a map that extends a retail one is saved as a diff and a
//! new `script.json` or `media.json` is created in the mod when it is first used (never before: opening the section writes nothing).
//! Names the map keys through [`super::doc`] only; the rule vocabulary is the engine's (`authoring::rule_schema`, through
//! [`crate::schema_form`]), nothing about a Type or a field is written down here.
//!
//! **What the engine needs for a map to list in the lobby** (engine #939, `menu::skirmish_maps`): every map of the overlay that is no
//! campaign map (`"campaign"`, `MapDoc::is_campaign`) and whose folder has no `mission.json`. Whether a map lists, the lobby's rows
//! and why it cannot start are the engine's `authoring::lobby_check`; the checklist ([`checklist`]) shows them, plus a few lines of
//! the editor's help that never block.
//!
//! **How the game ends**: through the rules of the map's script, on every map (engine #939). `map.json` `victory` is no longer read;
//! the editor does not write it.

use bevy::prelude::Resource;
use bevy_egui::egui;
use serde_json::{Value, json};

use super::doc;
use super::project as maps;
use crate::checks::Finding;
use crate::edit::{Edit, pointer};
use crate::launch::{Launch, Lobby};
use crate::mission::doc as mdoc;
use crate::mission::media;
use crate::mission::rules::{self, Target};
use crate::project::Project;

// ---------------------------------------------------------------------------------------------------------------------------------
// documents

/// `maps/<id>/script.json`.
pub fn script_rel(id: &str) -> Result<String, String> {
    maps::map_rel(id).map(|_| format!("maps/{id}/{}", mdoc::SCRIPT_FILE))
}

/// `maps/<id>/media.json`.
pub fn media_rel(id: &str) -> Result<String, String> {
    maps::map_rel(id).map(|_| format!("maps/{id}/{}", mdoc::MEDIA_FILE))
}

/// Opens the document `rel` when the mod or the import has the file (a script or media the map already has); `false` when neither
/// does or it cannot be read. Opening writes nothing.
fn open_existing(project: &mut Project, rel: &str) -> bool {
    if project.doc(rel).is_some() {
        return true;
    }
    let there = project.dir.join(rel).is_file() || project.import.as_ref().is_some_and(|i| i.join(rel).is_file());
    there && project.open_doc(rel).is_ok()
}

/// Opens the map's `script.json` and `media.json` when they exist. The error of a file that cannot be read.
pub fn open_documents(project: &mut Project, id: &str) -> Result<(), String> {
    for rel in [script_rel(id)?, media_rel(id)?] {
        let there = project.doc(&rel).is_some() || project.dir.join(&rel).is_file() || project.import.as_ref().is_some_and(|i| i.join(&rel).is_file());
        if there {
            project.open_doc(&rel)?;
        }
    }
    Ok(())
}

/// The document as the game would see it, when it is open.
fn view<'a>(project: &'a Project, rel: &str) -> Option<&'a Value> {
    project.doc(rel).map(|d| &d.edited).filter(|v| !v.is_null())
}

/// The map's script, when it has one (open).
pub fn script_of<'a>(project: &'a Project, id: &str) -> Option<&'a Value> {
    view(project, &script_rel(id).ok()?)
}

/// The map's media, when it has some (open).
pub fn media_of<'a>(project: &'a Project, id: &str) -> Option<&'a Value> {
    view(project, &media_rel(id).ok()?)
}

/// What a new `script.json` starts as: no rules.
pub fn new_script() -> Value {
    json!({"rules": []})
}

/// What a new `media.json` starts as (docs/missions.md section 5: the smallest that loads).
pub fn new_media() -> Value {
    json!({"speech": {}, "messages": {}, "ship_names": {}})
}

/// Makes `rel` a document: the existing file when there is one, else a new one that the next save creates whole.
fn ensure(project: &mut Project, rel: &str, initial: Value) -> Result<(), String> {
    if open_existing(project, rel) {
        return Ok(());
    }
    project.open_new_doc(rel, None, initial).map(|_| ())
}

fn ensure_script(project: &mut Project, id: &str) -> Result<String, String> {
    let rel = script_rel(id)?;
    ensure(project, &rel, new_script())?;
    Ok(rel)
}

fn ensure_media(project: &mut Project, id: &str) -> Result<String, String> {
    let rel = media_rel(id)?;
    ensure(project, &rel, new_media())?;
    Ok(rel)
}

fn map_step(project: &mut Project, id: &str, label: &str, edits: Vec<Edit>) -> Result<(), String> {
    let rel = maps::map_rel(id)?;
    maps::open_map(project, id)?;
    project.do_step(&rel, label, edits)
}

// ---------------------------------------------------------------------------------------------------------------------------------
// the flag, the checklist

/// Makes the map a campaign map or not (`campaign`, written either way: without the key a map with a `mission.json` counts as one).
/// The skirmish lobby lists only maps that are not.
pub fn set_campaign(project: &mut Project, id: &str, on: bool) -> Result<(), String> {
    map_step(project, id, if on { "Campaign map" } else { "Not a campaign map" }, vec![Edit::set(pointer(&[doc::KEY_CAMPAIGN]), json!(on))])
}

/// An open map (`assemble`): the players assemble their fleets in the lobby. Off: a historical map with pre-placed `ships`.
pub fn set_assemble(project: &mut Project, id: &str, on: bool) -> Result<(), String> {
    map_step(project, id, if on { "Open map (fleets assembled)" } else { "Historical map (placed ships)" }, vec![Edit::set(pointer(&[doc::KEY_ASSEMBLE]), json!(on))])
}

/// One line of the lobby checklist.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    pub ok: bool,
    /// What must hold.
    pub text: String,
    /// What to do when it does not (empty when it holds).
    pub hint: String,
    /// The map does not list, or cannot start, without it.
    pub blocking: bool,
}

fn check(ok: bool, blocking: bool, text: impl Into<String>, hint: &str) -> Check {
    Check { ok, blocking, text: text.into(), hint: if ok { String::new() } else { hint.to_string() } }
}

/// The lobby checklist of `map`, whose folder has a `mission.json` when `mission`: what makes it list and start. Whether it lists and
/// why it cannot start are the engine's own answer (`authoring::lobby_check`, its messages as they are; a folder with a
/// `mission.json` is never listed, as in `menu::skirmish_maps`); the lines marked "the editor's help" below are no rule of the
/// engine's and never block.
pub fn checklist(map: &Value, mission: bool) -> Vec<Check> {
    // PROVISIONAL (a copy of the engine's `menu::skirmish_entry`, until `lobby_check` takes the folder's mission flag): a folder with
    // a mission.json is never listed
    let listed = !mission && openprocyon::authoring::lobby_check(map).listed;
    // what would stop it once listed is said up front too: the engine answers that only for a listed map, so ask it about one
    let mut as_listed = map.clone();
    if let Some(m) = as_listed.as_object_mut() {
        m.insert(doc::KEY_CAMPAIGN.into(), Value::Bool(false));
    }
    let lobby = openprocyon::authoring::lobby_check(&as_listed);
    let hint = if mission {
        "the folder has a mission.json: the game plays the map as a mission, and the lobby never lists it"
    } else {
        "turn off \"Campaign map\" above: the lobby lists every map that is not one"
    };
    let mut out = vec![check(listed, true, "not a campaign map (the lobby lists it)", hint)];
    if mission {
        // a mission's map: nothing of the lobby applies
        return out;
    }
    // the editor's help: an old `"skirmish": false` no longer keeps the map out
    if listed && doc::old_skirmish_off(map) {
        out.push(check(false, false, "\"skirmish\": false is no longer read: the lobby lists this map", "tick \"Campaign map\" above to keep it out of the lobby"));
    }
    if listed && lobby.problems.is_empty() {
        out.push(check(true, true, format!("the lobby can start it ({} playable, an opponent)", lobby.rows.len()), ""));
    }
    out.extend(lobby.problems.into_iter().map(|(_, message)| Check { ok: false, blocking: true, text: message, hint: String::new() }));
    // the editor's help: what an open map means
    if doc::assemble(map) {
        out.push(Check { ok: true, blocking: false, text: "open map: the players assemble their fleets in the lobby".into(), hint: String::new() });
    }
    // the editor's help: a playable player's start. The lobby does not refuse a missing one; the battle then forms that fleet at the
    // map's origin (PROVISIONAL: read in the engine's `spawn.rs`, not played here)
    let players = doc::players(map);
    let no_start: Vec<String> = lobby.rows.iter().filter(|&&i| players.get(i).is_some_and(|p| doc::player_start(p).is_none())).map(usize::to_string).collect();
    out.push(check(
        no_start.is_empty(),
        false,
        "every playable player has a start",
        &format!("players {} have no start: place one on the plan (the game would form their fleets at the map's origin)", no_start.join(", ")),
    ));
    // the editor's help: the lobby row shows the name
    out.push(check(doc::name(map).is_some_and(|n| !n.trim().is_empty()), false, "the map has a name (the lobby row shows it)", "set the name in Map settings"));
    out
}

/// Every blocking item holds.
pub fn lists_and_starts(map: &Value, mission: bool) -> bool {
    checklist(map, mission).iter().all(|c| c.ok || !c.blocking)
}

// ---------------------------------------------------------------------------------------------------------------------------------
// script.json rules

/// Adds a rule to the script (creating `script.json` in the mod on first use); returns its index. A new rule is active, runs once and
/// has nothing in it.
pub fn add_rule(project: &mut Project, id: &str) -> Result<usize, String> {
    let rel = ensure_script(project, id)?;
    crate::mission::project::check_add_delete_in(project, &rel, mdoc::MissionList::Rules)?;
    rules::add_rule(project, &Target::script(&rel))
}

/// Deletes script rule `index`. Refused, as a rule add is, on a script that extends another when the engine cannot merge its rules by
/// `name` (a repeated or missing name below): the same check as the Missions tab's ([`crate::mission::project::check_add_delete`]).
pub fn delete_rule(project: &mut Project, id: &str, index: usize) -> Result<(), String> {
    let rel = script_rel(id)?;
    crate::mission::project::check_add_delete_in(project, &rel, mdoc::MissionList::Rules)?;
    rules::delete_rule(project, &Target::script(&rel), index)
}

/// Makes the map's `script.json` when it has none (one undo step, written by the next save) and opens it in the Missions tab, whose
/// sections edit a script's groups, paths, volumes, points, tasks and rules as they do a mission's.
pub fn edit_in_missions_tab(ctx: &bevy_egui::egui::Context, project: &mut Project, id: &str) -> Result<(), String> {
    ensure_script(project, id)?;
    crate::mission::rules_view::open_from_elsewhere(ctx, project, id)
}

/// Renames script rule `index` (typing joins one step).
pub fn rename_rule(project: &mut Project, id: &str, index: usize, name: &str) -> Result<(), String> {
    let rel = script_rel(id)?;
    rules::rename_rule(project, &Target::script(&rel), index, name)
}

/// `Run Once` or `Is Active` of a script rule: JSON booleans (the rule loader reads them as booleans, unlike a Type's fields).
pub fn set_rule_flag(project: &mut Project, id: &str, index: usize, key: &str, on: bool) -> Result<(), String> {
    let rel = script_rel(id)?;
    rules::set_rule_flag(project, &Target::script(&rel), index, key, on)
}

/// Appends `item` to the conditions or the actions of script rule `index`; returns its position.
pub fn add_item(project: &mut Project, id: &str, index: usize, is_condition: bool, item: Value) -> Result<usize, String> {
    let rel = script_rel(id)?;
    rules::add_item(project, &Target::script(&rel), index, is_condition, item)
}

/// Removes condition or action `item` of script rule `index`.
pub fn remove_item(project: &mut Project, id: &str, index: usize, is_condition: bool, item: usize) -> Result<(), String> {
    let rel = script_rel(id)?;
    rules::remove_item(project, &Target::script(&rel), index, is_condition, item)
}

/// Replaces condition or action `item` of script rule `index` with what its form made. `typing`: one box was typed in, so the edit
/// joins the typing before it.
pub fn replace_item(project: &mut Project, id: &str, index: usize, is_condition: bool, item: usize, new: Value, typing: bool) -> Result<(), String> {
    let rel = script_rel(id)?;
    rules::replace_item(project, &Target::script(&rel), index, is_condition, item, new, typing)
}

/// The engine's `--check-mission` of map `id`'s script, as a skirmish script, with its
/// ships, sounds and pictures looked up in `project` ([`crate::checks::run_in`], as the Missions tab does).
pub fn check_script(project: &Project, id: &str, script: &Value, map: &Value, media: &Value) -> Vec<Finding> {
    crate::checks::run_in(project, id, script, map, media, true)
}

// ---------------------------------------------------------------------------------------------------------------------------------
// media.json

/// The three tables of `media.json` (the editor's one definition is [`mdoc::MediaTable`]).
pub use mdoc::MediaTable;

fn table_title(table: MediaTable) -> &'static str {
    match table {
        MediaTable::Speech => "Speech events (subtitle, sound)",
        MediaTable::Messages => "Messages (end texts)",
        MediaTable::ShipNames => "Ship names",
    }
}

/// The entries of one table, in the file's order (empty when missing).
pub fn media_entries(media: &Value, table: MediaTable) -> Vec<(&str, &Value)> {
    media::entries(media, table)
}

/// Adds an entry named `key` to a table (creating `media.json` in the mod on first use). Refuses an empty or repeated key.
pub fn add_media(project: &mut Project, id: &str, table: MediaTable, key: &str) -> Result<(), String> {
    if key.trim().is_empty() {
        return Err("name the entry first".into());
    }
    let rel = ensure_media(project, id)?;
    media::add(project, &rel, table, key)
}

/// Removes an entry.
pub fn remove_media(project: &mut Project, id: &str, table: MediaTable, key: &str) -> Result<(), String> {
    let rel = media_rel(id)?;
    media::remove(project, &rel, table, key)
}

/// Sets a message or a ship name (`field` `None`) or one field of a speech entry (`text`, `file`, `duration`; an empty text removes
/// all but `text`). Typing joins one step.
pub fn set_media(project: &mut Project, id: &str, table: MediaTable, key: &str, field: Option<&str>, value: Option<Value>) -> Result<(), String> {
    let rel = media_rel(id)?;
    media::set(project, &rel, table, key, field, value)
}

// ---------------------------------------------------------------------------------------------------------------------------------
// playing

/// The `--lobby` launch of map `id` from the folder `dir` with the settings `lobby`.
pub fn lobby_launch(dir: &std::path::Path, id: &str, lobby: &Lobby) -> Launch {
    let mut l = Launch::new(dir, id);
    l.lobby = Some(lobby.clone());
    l
}

// ---------------------------------------------------------------------------------------------------------------------------------
// the panel

/// The section's own state: nothing the document holds.
#[derive(Resource, Default)]
pub struct Panel {
    new_key: String,
    lobby: Lobby,
    info: String,
    error: Option<String>,
    /// The script check: the documents and lookups (overlay build, ship classes) it was made for, and its findings.
    cache: Option<(Value, Value, Value, crate::checks::LookupKey, Vec<Finding>)>,
}

impl Panel {
    /// Forgets what belongs to the map shown (another map was opened).
    pub fn reset(&mut self) {
        self.new_key.clear();
        self.info.clear();
        self.error = None;
        self.cache = None;
    }

    /// The last refusal or failure shown under the section.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    fn run<T>(&mut self, r: Result<T, String>) -> Option<T> {
        match r {
            Ok(v) => {
                self.error = None;
                Some(v)
            }
            Err(e) => {
                self.error = Some(e);
                None
            }
        }
    }

    fn findings(&mut self, project: &Project, id: &str, script: &Value, map: &Value, media: &Value) -> &[Finding] {
        let lookups = crate::checks::lookup_key(project);
        if self.cache.as_ref().is_none_or(|(s, m, d, l, _)| s != script || m != map || d != media || *l != lookups) {
            let found = if script.is_null() { vec![] } else { check_script(project, id, script, map, media) };
            self.cache = Some((script.clone(), map.clone(), media.clone(), lookups, found));
        }
        &self.cache.as_ref().expect("filled above").4
    }
}

const RED: egui::Color32 = crate::theme::DANGER;

/// The section's contents. `id` is the map shown (open in `project`). Everything it changes is a step of the project; nothing is
/// written to disk (Save does that; "Play in lobby" plays through the Play-test tab, which saves first when it is set to).
pub fn show(ui: &mut egui::Ui, st: &mut Panel, project: &mut Project, id: &str) {
    let opened = open_documents(project, id);
    st.run(opened);
    let Some(map) = maps::merged_view(project, id).cloned() else { return };
    let script = script_of(project, id).cloned().unwrap_or(Value::Null);
    let media = media_of(project, id).cloned().unwrap_or(Value::Null);

    let mission = crate::mission::project::has_mission(project, id);
    lobby_listing(ui, st, project, id, &map, mission);
    ui.separator();
    end_section(ui, &map);
    ui.separator();
    script_section(ui, st, project, id, &map, &script, &media);
    ui.separator();
    media_section(ui, st, project, id, &media);
    ui.separator();
    play_section(ui, st, id, &map, mission);
    if let Some(e) = &st.error {
        ui.colored_label(RED, e);
    } else if !st.info.is_empty() {
        ui.label(&st.info);
    }
}

fn lobby_listing(ui: &mut egui::Ui, st: &mut Panel, project: &mut Project, id: &str, map: &Value, mission: bool) {
    ui.strong("Lobby listing");
    // PROVISIONAL (a copy of the engine's `MapDoc::is_campaign`, which the editor cannot call on a map value): without the key, a
    // map with a mission.json is a campaign map
    let mut on = doc::campaign(map).unwrap_or(mission);
    let hover =
        "\"campaign\": a campaign map, which the skirmish lobby does not list (the original missions and tutorials are). Without the key, a map with a mission.json is one.";
    if ui.checkbox(&mut on, "Campaign map").on_hover_text(hover).changed() {
        let r = set_campaign(project, id, on);
        st.run(r);
    }
    let mut open = doc::assemble(map);
    if ui.checkbox(&mut open, "Open map (the players assemble their fleets)").on_hover_text("\"assemble\". Off: a historical map whose fleets are the placed ships.").changed() {
        let r = set_assemble(project, id, open);
        st.run(r);
    }
    for c in checklist(map, mission) {
        let (mark, colour) = if c.ok {
            ("[x]", ui.visuals().text_color())
        } else if c.blocking {
            ("[ ]", RED)
        } else {
            ("[ ]", ui.visuals().warn_fg_color)
        };
        ui.colored_label(colour, format!("{mark} {}", c.text));
        if !c.hint.is_empty() {
            ui.weak(format!("      {}", c.hint));
        }
    }
}

/// How the game ends: the script's rules, edited in the Missions tab like the rest of the script. A `victory` list left in `map.json`
/// (the importer writes it) is said to be unread.
fn end_section(ui: &mut egui::Ui, map: &Value) {
    ui.strong("How the game ends");
    ui.label(
        "The script's rules end the game: a rule with an end condition (such as Skirmish Game Complete or No Human Controlled Ships \
         Remain) whose actions name the winners (Team X Wins, Remaining Team Wins) and end it (End Game, with its messages). Add them \
         with the Missions tab button under \"Script rules\" below. A map without a script ends when no enemy ship is left.",
    );
    let old = doc::victory_rules(map).len();
    if old > 0 {
        ui.weak(format!("map.json still lists {old} end rule{} under \"victory\": the game no longer reads them.", if old == 1 { "" } else { "s" }));
    }
}

/// The map's script rules, summed up: they are edited in the Missions tab, which edits a script as it does a mission (rules,
/// groups, paths, volumes, points, tasks, with the plan). One rule editor for both.
fn script_section(ui: &mut egui::Ui, st: &mut Panel, project: &mut Project, id: &str, map: &Value, script: &Value, media: &Value) {
    ui.strong("Script rules").on_hover_text(format!("maps/{id}/script.json"));
    if script.is_null() {
        ui.label("This map has no script.");
    } else {
        let count = mdoc::script_rules(script).len();
        let findings = st.findings(project, id, script, map, media);
        let errors = findings.iter().filter(|f| f.level == crate::checks::Level::Error).count();
        let warnings = findings.len() - errors;
        let text = format!("{count} rule{}, {errors} errors, {warnings} warnings (the engine's check of a skirmish script)", if count == 1 { "" } else { "s" });
        if errors > 0 {
            ui.colored_label(RED, text)
        } else if warnings > 0 {
            ui.colored_label(crate::theme::WARNING, text)
        } else {
            ui.label(text)
        };
    }
    let (label, hover) = if script.is_null() {
        ("Make a script and edit it in the Missions tab", "Creates maps/<id>/script.json in the mod (saved with the next save) and opens it in the Missions tab")
    } else {
        ("Edit in the Missions tab", "Rules, groups, paths, volumes, points and tasks with the plan: the Missions tab edits a script as it does a mission")
    };
    if ui.button(label).on_hover_text(hover).clicked() {
        let done = edit_in_missions_tab(ui.ctx(), project, id);
        st.run(done);
    }
}

fn media_section(ui: &mut egui::Ui, st: &mut Panel, project: &mut Project, id: &str, media: &Value) {
    ui.strong("Words").on_hover_text(format!("maps/{id}/media.json"));
    if media.is_null() {
        ui.label("This map has no words yet. Adding an entry makes its words file in the mod; without one a speech event does nothing.")
            .on_hover_text(format!("Adding an entry creates maps/{id}/media.json in the mod"));
    }
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut st.new_key).hint_text("entry name").desired_width(160.0));
        for t in MediaTable::ALL {
            if ui.button(format!("Add to {}", crate::form::widgets::humanise(t.key()).to_lowercase())).on_hover_text(format!("the {} table", t.key())).clicked() {
                let key = st.new_key.clone();
                if st.run(add_media(project, id, t, &key)).is_some() {
                    st.new_key.clear();
                }
            }
        }
    });
    for t in MediaTable::ALL {
        let entries = media_entries(media, t);
        if entries.is_empty() {
            continue;
        }
        egui::CollapsingHeader::new(format!("{} ({})", table_title(t), entries.len())).id_salt(("t10-media", id, t.key())).default_open(false).show(ui, |ui| {
            let mut remove = None;
            for (key, v) in entries {
                ui.horizontal_wrapped(|ui| {
                    ui.label(key);
                    match t {
                        MediaTable::Speech => {
                            let mut s = v.get("text").and_then(Value::as_str).unwrap_or_default().to_string();
                            ui.label("text");
                            if ui.add(egui::TextEdit::singleline(&mut s).desired_width(160.0)).changed() {
                                let r = set_media(project, id, t, key, Some("text"), Some(json!(s)));
                                st.run(r);
                            }
                            ui.label("sound file");
                            let file = v.get("file").and_then(Value::as_str).unwrap_or_default();
                            let sounds = crate::refs::of_project(project, "sound").unwrap_or_default();
                            if let Some(f) = crate::form::widgets::reference(ui, egui::Id::new(("t10-speech-file", id, key)), file, &sounds, true) {
                                let r = set_media(project, id, t, key, Some("file"), (!f.is_empty()).then(|| json!(f)));
                                st.run(r);
                            }
                            let mut d = v.get("duration").and_then(Value::as_f64).unwrap_or(0.0);
                            ui.label("seconds");
                            if ui.add(egui::DragValue::new(&mut d).update_while_editing(false).speed(0.1).range(0.0..=600.0)).on_hover_text("0: text only, no sound").changed() {
                                let r = set_media(project, id, t, key, Some("duration"), (d > 0.0).then(|| json!(d)));
                                st.run(r);
                            }
                        }
                        _ => {
                            let mut s = v.as_str().unwrap_or_default().to_string();
                            if ui.add(egui::TextEdit::singleline(&mut s).desired_width(300.0)).changed() {
                                let r = set_media(project, id, t, key, None, Some(json!(s)));
                                st.run(r);
                            }
                        }
                    }
                    if ui.small_button("Remove").clicked() {
                        remove = Some(key.to_string());
                    }
                });
            }
            if let Some(k) = remove {
                let r = remove_media(project, id, t, &k);
                st.run(r);
            }
        });
    }
}

fn play_section(ui: &mut egui::Ui, st: &mut Panel, id: &str, map: &Value, mission: bool) {
    ui.strong("Play");
    ui.horizontal_wrapped(|ui| {
        ui.label("Computers");
        ui.add(egui::DragValue::new(&mut st.lobby.computers).update_while_editing(false).range(1..=7));
        ui.label("Points");
        ui.add(egui::DragValue::new(&mut st.lobby.points).update_while_editing(false).range(0..=100_000).speed(10));
        ui.label("Fleet limit");
        ui.add(egui::DragValue::new(&mut st.lobby.limit).update_while_editing(false).range(1..=100));
    });
    let ready = lists_and_starts(map, mission);
    let tip = if ready {
        "Opens the Play-test tab and plays this map there through the lobby with these settings (the lobby screen itself is skipped); the outcome shows there"
    } else {
        "the lobby checklist above has something missing"
    };
    if ui.button("Play in lobby").on_hover_text(tip).clicked() {
        if ready {
            crate::playtest_panel::request(ui.ctx(), crate::playtest_panel::PlayRequest { map: id.to_string(), ship: None, lobby: Some(st.lobby.clone()) });
        } else {
            st.error = Some("The map would not list or start in the lobby yet: see the checklist.".into());
        }
    }
}
