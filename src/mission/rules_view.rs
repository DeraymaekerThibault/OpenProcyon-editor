//! The "Missions" tab, rules section (docs/phase5.md P5, work item T5): the mission picker, and the rule list a modder knows from the
//! Warcraft III and StarCraft II trigger editors: every rule with its name, Run Once and Is Active, then a Conditions list and an
//! Actions list, items added from the searchable catalogue ([`super::catalogue`]), each item an engine-generated form
//! ([`crate::schema_form`]) with the checker's findings on the field they concern and the suggested spelling one click away.
//!
//! Nothing here restates a rule: Types, fields and findings come from the engine, keys from [`super::doc`], the operations from
//! [`super::rules`], [`super::refs`] and [`super::project`]. Every edit is one undo step of the [`Project`] (typing in one box joins
//! the step before it) and saving writes the diff ([`Project::save`]). The UI state lives in egui memory ([`state`]), so the
//! `show` signatures of the other sections are not touched; [`selected_mission`] tells them which mission is open.
//!
//! PROVISIONAL: the checker runs in-process after every change of the three documents (its cost on a large mission is not measured; move
//! it to a thread if one run is over a frame); reorder is by up/down buttons, not drag; a rule of a retail mission cannot be renamed
//! (the engine merges `rules` by `name`, so a new name would add a second rule) and the order of an extending mission's rules is not
//! changed here until T14 says how a diff states it.

use std::sync::{Arc, Mutex, OnceLock};

use bevy_egui::egui;
use serde_json::Value;

use super::catalogue::{Catalogue, MenuState, Role, show_menu};
use super::doc::{self as mdoc, MissionList};
use super::project::{self as mproject, Origin};
use super::refs;
use super::rules::{self, Target};
use crate::checks::{self, Finding, Level};
use crate::edit::Edit;
use crate::project::Project;
use crate::schema_form::{self as sf, Names, Schema};

const RED: egui::Color32 = crate::theme::DANGER;

/// A rule's conditions or actions start folded to their titles when there are more than this many.
const FOLD_FROM: usize = 3;

/// Id of a widget of this section (what a test or a scroll-to reads with `Context::read_response`). Keys in use: `"filter"`,
/// `"only-problems"`, `"save"`, `"new-id"`, `"new-human"`, `("new-ending", template id)`, `("new-param", name)`, `"new-mission"`, `("mission", id)`, `"add-rule"`, `("rule", i)`, `("once", i)`,
/// `("active", i)`, `("up", i)`, `("down", i)`, `("dup", i)`, `("del", i)`, `"rename"`, `("add-menu", is_condition)`,
/// `("item", is_condition, i)` (the form: fields are [`sf::field_id`] of it), `("item-up" | "item-down" | "item-del", is_condition, i)`.
pub fn wid(key: impl std::hash::Hash + std::fmt::Debug) -> egui::Id {
    egui::Id::new("rules_view").with(key)
}

fn schema() -> &'static Schema {
    static S: OnceLock<Schema> = OnceLock::new();
    S.get_or_init(Schema::engine)
}

fn catalogue() -> &'static Catalogue {
    static C: OnceLock<Catalogue> = OnceLock::new();
    C.get_or_init(Catalogue::engine)
}

/// The checker's result and the names the dropdowns offer, for the documents as they were when it ran.
struct Cache {
    id: String,
    mission: Value,
    map: Value,
    media: Value,
    findings: Vec<Finding>,
    names: Names,
    /// The document is a skirmish `script.json` (checked as one; campaign-only Types left out of the Add menus).
    script: bool,
    /// [`Project::cache_key`] when it was made: while it is the same nothing changed, and the documents need not be compared.
    key: crate::project::CacheKey,
    /// What the check looked ships, sounds and pictures up in ([`checks::lookup_key`]).
    lookups: checks::LookupKey,
}

/// The "uses this" filter of the rule list (docs/phase5.md P6): what a click on the plan picked, as the (field kind, name) pairs a rule
/// field must name (`refs::references`). Set by [`super::plan`], cleared by the chip in the list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Uses {
    /// What the chip shows ("volume 'Gate Area'").
    pub label: String,
    pub keys: Vec<(String, String)>,
}

/// Position of the rule or task a field pointer (`/rules/2/conditions/0/...`, `/tasks/1/...`) is in.
fn owner_index(pointer: &str, list: &str) -> Option<usize> {
    let mut it = pointer.split('/').skip(1);
    (it.next()? == list).then(|| it.next()?.parse().ok()).flatten()
}

/// The rules and the tasks (by index) with a field that names any of `uses`, in document order.
pub fn rules_using(mission: &Value, uses: &Uses) -> (Vec<usize>, Vec<usize>) {
    let (mut rules, mut tasks) = (vec![], vec![]);
    for (kind, name) in &uses.keys {
        for r in refs::references(mission, kind, name) {
            if let Some(i) = owner_index(&r.pointer, "rules") {
                rules.push(i);
            } else if let Some(i) = owner_index(&r.pointer, "tasks") {
                tasks.push(i);
            }
        }
    }
    for v in [&mut rules, &mut tasks] {
        v.sort_unstable();
        v.dedup();
    }
    (rules, tasks)
}

/// What the section remembers between frames.
#[derive(Default)]
pub struct State {
    /// "Uses this": only the rules that name what the plan picked (see [`Uses`]).
    pub uses: Option<Uses>,
    /// The open mission's id (the folder under `maps/`).
    pub mission: Option<String>,
    /// The selected rule.
    pub rule: usize,
    pub filter: String,
    pub only_problems: bool,
    /// The id typed in "New mission".
    pub new_id: String,
    /// What "New mission" asks besides the id: the human's player and the ending.
    pub new_ask: mproject::NewMission,
    /// "On map" of "New mission": an existing map (of the Maps tab's list) the new mission's map extends; `None`: a new blank map.
    pub new_map: Option<String>,
    /// The map ids "On map" lists, read when its list opens.
    new_maps: Option<Vec<String>>,
    /// The mission "Delete mission..." asks about, with the window's content.
    pub confirm: Option<(String, crate::delete::Confirm)>,
    /// The mission list's filter.
    pub list_filter: String,
    /// The last thing that was refused, shown under the picker in red.
    pub status: String,
    /// The last thing that was done (a mission deleted), shown under the picker.
    pub info: String,
    /// A mission was just deleted: the Missions tab runs the mod's check again ([`take_deleted`]).
    deleted: bool,
    /// The text of the rename box of the selected rule, while it is being typed.
    rename: Option<(usize, String)>,
    /// The open add menu: which list (true: conditions) and its search.
    menu: Option<(bool, MenuState)>,
    /// The open template form ([`super::templates`]), under the list.
    templates: Option<super::templates::Form>,
    cache: Option<Cache>,
    auto_opened: bool,
}

impl State {
    /// The findings of the last check (empty before the first).
    pub fn findings(&self) -> &[Finding] {
        self.cache.as_ref().map_or(&[], |c| c.findings.as_slice())
    }
}

/// The section's state in egui memory (shared by every caller of the same context).
pub fn state(ctx: &egui::Context) -> Arc<Mutex<State>> {
    let id = egui::Id::new("rules_view-state");
    ctx.data_mut(|d| d.get_temp_mut_or_insert_with::<Arc<Mutex<State>>>(id, Default::default).clone())
}

/// The id of the mission the Missions tab has open, for the other sections.
pub fn selected_mission(ctx: &egui::Context) -> Option<String> {
    state(ctx).lock().ok()?.mission.clone()
}

/// The mission the Missions tab has open, opened in the project (its documents loaded), for the sections below the picker. Says so
/// and returns `None` when none is chosen yet or it cannot be opened. Every section reads the mission this way; none has its own picker.
pub fn current_mission(ui: &mut egui::Ui, project: &mut Project) -> Option<String> {
    let Some(id) = selected_mission(ui.ctx()) else {
        ui.weak("Choose a mission above.");
        return None;
    };
    if let Err(e) = mproject::open_mission(project, &id) {
        ui.colored_label(RED, e);
        return None;
    }
    Some(id)
}

// ---- small widgets with fixed ids ----

/// A button that may be disabled with the reason as its hover text.
fn action(ui: &mut egui::Ui, id: egui::Id, text: &str, refusal: &Option<String>) -> bool {
    match refusal {
        None => crate::layout::id_button(ui, id, text, false, None).clicked(),
        Some(why) => {
            crate::layout::id_button(ui, id, text, false, Some(ui.visuals().weak_text_color())).on_hover_text(why);
            false
        }
    }
}

// ---- what the user asked for in one frame; applied after drawing, so nothing borrows the project while it is read ----

enum Act {
    Open(String),
    NewMission(String),
    DeleteMission(String),
    Select(usize),
    AddRule,
    ToggleTemplates,
    ExpandTemplate(usize, std::collections::BTreeMap<String, String>),
    Duplicate(usize),
    Delete(usize),
    Move(usize, usize),
    Flag(usize, &'static str, bool),
    Rename(usize, String),
    AddItem(bool, String),
    RemoveItem(bool, usize),
    MoveItem(bool, usize, usize),
    Edit { condition: bool, item: usize, edits: Vec<Edit>, typing: bool },
}

fn report<T>(st: &mut State, r: Result<T, String>) -> Option<T> {
    match r {
        Ok(v) => Some(v),
        Err(e) => {
            st.status = e;
            None
        }
    }
}

// ---- the mission picker ----

/// The top of the tab: the missions of the mod and the import (the shared entity list) and a "New mission" box. Opening one makes it
/// the selected mission ([`selected_mission`]). Save is the mod bar's.
pub fn picker(ui: &mut egui::Ui, project: &mut Project) {
    let st = state(ui.ctx());
    let Ok(mut st) = st.lock() else { return };
    picker_with(ui, project, &mut st);
}

/// [`picker`] with the state given.
pub fn picker_with(ui: &mut egui::Ui, project: &mut Project, st: &mut State) {
    let mut acts = vec![];
    let missions = mproject::list_missions(project);
    // another mod was opened since: forget the mission of the one before
    if st.mission.as_ref().is_some_and(|id| !missions.iter().any(|m| &m.id == id)) {
        st.mission = None;
        st.cache = None;
        st.auto_opened = false;
    }
    // a mod with one mission of its own opens it once, so the tab is not empty at the first look
    if st.mission.is_none() && !st.auto_opened {
        st.auto_opened = true;
        let own: Vec<&mproject::MissionEntry> = missions.iter().filter(|m| m.in_mod).collect();
        if let [only] = own.as_slice() {
            open(st, project, &only.id);
        }
    }
    ui.strong("Missions");
    let dirty = project.dirty_rels();
    let rows: Vec<(String, String, bool)> = missions
        .iter()
        .map(|m| {
            let prefix = format!("maps/{}/", m.id);
            let unsaved = dirty.iter().any(|r| r.starts_with(&prefix));
            // an original mission with unsaved edits is changed already (undoing them all makes it original again)
            let origin = match m.origin {
                Origin::Mod => "added",
                Origin::Retail if !unsaved => "original",
                Origin::Retail | Origin::RetailChanged => "changed",
            };
            let tag = if m.script { format!("{origin}, skirmish script") } else { origin.to_string() };
            (m.id.clone(), tag, unsaved)
        })
        .collect();
    let list: Vec<crate::entity_list::Row> =
        rows.iter().map(|(id, tag, unsaved)| crate::entity_list::Row { id, tag, unsaved: *unsaved, deletable: mproject::can_delete_mission(project, id) }).collect();
    let menu = crate::entity_list::Menu { duplicate: None, delete: Some("Delete mission...") };
    match crate::entity_list::show(ui, "mission-list", &list, &mut st.list_filter, st.mission.as_deref(), (list.len().max(1) as f32 * 22.0).min(140.0), menu) {
        Some(crate::entity_list::Act::Select(id)) => acts.push(Act::Open(id)),
        Some(crate::entity_list::Act::Delete(id)) => acts.push(Act::DeleteMission(id)),
        _ => {}
    }
    if let Some(name) = st.mission.as_ref().and_then(|id| missions.iter().find(|m| &m.id == id)).and_then(|m| m.name.as_deref()) {
        ui.weak(format!("Open: {name}"));
    }
    if new_mission_form(ui, st, project) {
        acts.push(Act::NewMission(st.new_id.trim().to_string()));
    }
    if !st.status.is_empty() {
        ui.colored_label(RED, st.status.clone());
    }
    if !st.info.is_empty() {
        ui.label(st.info.clone());
    }
    if !acts.is_empty() {
        st.info.clear();
    }
    for a in acts {
        match a {
            Act::Open(id) => open(st, project, &id),
            Act::NewMission(id) => {
                let ask = st.new_ask.clone();
                let map = st.new_map.clone();
                if report(st, mproject::new_mission_asked(project, &id, map.as_deref(), &ask)).is_some() {
                    st.new_id.clear();
                    st.new_ask = Default::default();
                    st.new_map = None;
                    open(st, project, &id);
                }
            }
            Act::DeleteMission(id) => {
                // the campaign order is read from the open mod.json
                if project.dir.join("mod.json").is_file() {
                    let _ = project.open_doc("mod.json");
                }
                st.confirm = Some((id.clone(), mproject::mission_delete_confirm(project, &id)));
            }
            _ => {}
        }
    }
    delete_window(ui.ctx(), st, project);
}

/// Asks [`State::confirm`]'s question; on Delete deletes the mission's files (its map stays) and says what was removed.
fn delete_window(ctx: &egui::Context, st: &mut State, project: &mut Project) {
    let Some((id, confirm)) = &st.confirm else { return };
    let Some(answer) = crate::delete::window(ctx, confirm) else { return };
    let id = id.clone();
    st.confirm = None;
    if answer != crate::delete::Answer::Delete {
        return;
    }
    if let Some(files) = report(st, mproject::delete_mission(project, &id)) {
        if st.mission.as_deref() == Some(id.as_str()) {
            st.mission = None;
            st.cache = None;
        }
        st.status.clear();
        st.deleted = true;
        st.info = match files.len() {
            0 => format!("Deleted the new mission {id} (it was never saved); its map stays."),
            n => format!("Deleted mission {id}: removed {n} file{} from maps/{id}; its map stays.", if n == 1 { "" } else { "s" }),
        };
    }
}

/// The "New mission" box: the id, the map it is on (a new blank map, or one of [`crate::map::project::list_maps`], the Maps tab's list), the human's player, the ending (one of [`mproject::endings`], the engine's templates) and the
/// ending's parameters. Create is greyed out with the reason until they are given. Returns whether Create was asked for.
fn new_mission_form(ui: &mut egui::Ui, st: &mut State, project: &Project) -> bool {
    let mut go = false;
    let refusal = st.new_ask.refusal(&st.new_id).or_else(|| st.new_map.as_deref().and_then(|m| mproject::on_map_refusal(project, st.new_id.trim(), m)));
    ui.horizontal(|ui| {
        ui.label("New mission");
        let r = ui.add(egui::TextEdit::singleline(&mut st.new_id).id(wid("new-id")).hint_text("id, for example my_mission").desired_width(160.0));
        let button = |ui: &mut egui::Ui| crate::layout::id_button(ui, wid("new-mission"), "Create", false, None);
        let create = crate::layout::add_if(ui, refusal.is_none(), refusal.as_deref().unwrap_or_default(), button);
        go = create.clicked() || (refusal.is_none() && crate::layout::entered(ui, &r));
    });
    if st.new_id.trim().is_empty() {
        return go;
    }
    let id = st.new_id.trim().to_string();
    // a pick that is gone (another mod opened, the map deleted) or is the typed id (its own map: no choice to make) is forgotten
    if st.new_map.as_deref().is_some_and(|m| m == id || !mproject::has_map(project, m)) {
        st.new_map = None;
    }
    ui.horizontal(|ui| {
        // without a pick the mission gets a new blank map, or keeps the mod's map of its id if it has one
        let own = if mproject::has_map(project, &id) { format!("its map '{id}'") } else { "a new blank map".to_string() };
        ui.label("On map").on_hover_text("The map the mission is played on: a new blank map, or an existing map (the Maps tab's list) that the mission's own map extends");
        let shown = st.new_map.clone().unwrap_or_else(|| own.clone());
        let mut open = false;
        let (_, picked) = crate::layout::search_combo(ui, wid("new-map"), shown, 200.0, "type to filter maps", |ui, f, enter| {
            open = true;
            if f.trim().is_empty() && ui.selectable_label(st.new_map.is_none(), &own).clicked() {
                return Some(String::new());
            }
            // the ids are listed once while the list is open, not read again every frame
            let maps = st.new_maps.get_or_insert_with(|| crate::map::project::list_maps(project).into_iter().map(|m| m.id).collect());
            let f = f.trim().to_lowercase();
            let mut chosen = None;
            for (n, m) in maps.iter().filter(|m| **m != id && m.to_lowercase().contains(&f)).enumerate() {
                if ui.selectable_label(st.new_map.as_deref() == Some(m.as_str()), m).clicked() || (enter && n == 0) {
                    chosen = Some(m.clone());
                }
            }
            chosen
        });
        if !open {
            st.new_maps = None;
        }
        if let Some(m) = picked {
            st.new_map = Some(m).filter(|m| !m.is_empty());
        }
    });
    ui.horizontal(|ui| {
        ui.label("Your player");
        ui.add(egui::TextEdit::singleline(&mut st.new_ask.human).id(wid("new-human")).hint_text("the human's side, for example Navy").desired_width(160.0));
    });
    ui.horizontal_wrapped(|ui| {
        ui.label("Ending");
        for t in mproject::endings() {
            let on = st.new_ask.ending.as_ref() == Some(&t.id);
            if crate::layout::id_button(ui, wid(("new-ending", t.id.as_str())), &t.title, on, None).on_hover_text(&t.description).clicked() && !on {
                st.new_ask.ending = Some(t.id.clone());
                st.new_ask.params.clear();
            }
        }
    });
    if let Some(t) = st.new_ask.template() {
        for p in &t.parameters {
            ui.horizontal(|ui| {
                ui.label(if p.default.is_some() { p.label.clone() } else { format!("{} *", p.label) });
                let v = st.new_ask.params.entry(p.name.clone()).or_default();
                let hint = match (p.kind.as_str(), &p.default) {
                    ("group", _) => "a player's name (a new one is added to the players)".to_string(),
                    (_, Some(d)) => d.clone(),
                    _ => String::new(),
                };
                ui.add(egui::TextEdit::singleline(v).id(wid(("new-param", p.name.as_str()))).hint_text(hint).desired_width(200.0));
            });
        }
    }
    if let Some(why) = &refusal {
        ui.weak(why);
    }
    go
}

impl State {
    /// Drops every filter of the rule list (the "uses" chip, the text, "has problems"): what was just added must be seen, and a
    /// "uses" filter that was made for the rules as they were is stale.
    pub fn show_all(&mut self) {
        self.uses = None;
        self.filter.clear();
        self.only_problems = false;
    }
}

/// Opens map `id`'s rules file in the Missions tab from another tab (the Maps tab's Skirmish section) and asks the editor to show the
/// Missions tab ([`take_tab_request`]). The error when it cannot be opened.
pub fn open_from_elsewhere(ctx: &egui::Context, project: &mut Project, id: &str) -> Result<(), String> {
    let st = state(ctx);
    let mut st = st.lock().map_err(|_| "the Missions tab's state is not available".to_string())?;
    open(&mut st, project, id);
    if st.mission.as_deref() != Some(id) {
        return Err(std::mem::take(&mut st.status));
    }
    ctx.data_mut(|d| d.insert_temp(tab_request_id(), true));
    Ok(())
}

/// `true` once after a mission was deleted: the mod's problems list is checked again (it still lists the deleted files).
pub fn take_deleted(ctx: &egui::Context) -> bool {
    state(ctx).lock().is_ok_and(|mut st| std::mem::take(&mut st.deleted))
}

fn tab_request_id() -> egui::Id {
    egui::Id::new("missions-tab-request")
}

/// `true` once after [`open_from_elsewhere`]: the editor then shows the Missions tab.
pub fn take_tab_request(ctx: &egui::Context) -> bool {
    ctx.data_mut(|d| d.remove_temp::<bool>(tab_request_id())).unwrap_or(false)
}

fn open(st: &mut State, project: &mut Project, id: &str) {
    st.status.clear();
    st.show_all();
    if report(st, mproject::open_mission(project, id)).is_some() {
        st.mission = Some(id.to_string());
        st.rule = 0;
        st.rename = None;
        st.menu = None;
    }
}

// ---- the rule list ----

/// Draws the section for the selected mission.
pub fn show(ui: &mut egui::Ui, project: &mut Project) {
    let st = state(ui.ctx());
    let Ok(mut st) = st.lock() else { return };
    show_with(ui, project, &mut st);
}

/// [`show`] with the state given.
pub fn show_with(ui: &mut egui::Ui, project: &mut Project, st: &mut State) {
    let Some(id) = st.mission.clone() else {
        ui.label("Pick or make a mission above to edit its rules.");
        return;
    };
    let Ok(rel) = mproject::rules_rel(project, &id) else { return };
    if project.open_doc(&rel).is_err() || mproject::merged_mission(project, &id).is_none() {
        ui.colored_label(RED, "This mission's file cannot be read.").on_hover_text(rel);
        return;
    }
    refresh(st, project, &id);
    // what the document says about adding, deleting and ordering rules (an extending mission may refuse)
    let refusal = mproject::check_add_delete(project, &id, MissionList::Rules).err();
    let all: Vec<Value> = rules::rules(project, &Target::of(&rel)).to_vec();
    st.rule = st.rule.min(all.len().saturating_sub(1));
    let mut acts = vec![];
    let using = st.uses.as_ref().and_then(|u| {
        mproject::merged_mission(project, &id).map(|m| {
            let (rules, tasks) = rules_using(m, u);
            let names = tasks.iter().map(|&t| mdoc::tasks(m).get(t).and_then(mdoc::task_name).unwrap_or("(unnamed)").to_string()).collect();
            (rules, names)
        })
    });
    list(ui, st, &all, &refusal, using.as_ref(), &mut acts);
    if let Some(form) = st.templates.as_mut() {
        let names = st.cache.as_ref().map_or_else(Names::default, |c| c.names.clone());
        egui::Frame::group(ui.style()).show(ui, |ui| match super::templates::show(ui, form, &names) {
            super::templates::Outcome::None => {}
            super::templates::Outcome::Close => acts.push(Act::ToggleTemplates),
            super::templates::Outcome::Expand(i, params) => acts.push(Act::ExpandTemplate(i, params)),
        });
    }
    if let Some(rule) = all.get(st.rule) {
        ui.separator();
        body(ui, st, project, &rel, rule, &mut acts);
    }
    apply(st, project, &id, &rel, acts);
}

fn refresh(st: &mut State, project: &Project, id: &str) {
    let null = Value::Null;
    let m = mproject::merged_mission(project, id).unwrap_or(&null);
    let mp = mproject::merged_map(project, id).unwrap_or(&null);
    let md = mproject::merged_media(project, id).unwrap_or(&null);
    let key = project.cache_key();
    if st.cache.as_ref().is_some_and(|c| c.id == id && c.key == key) {
        return; // nothing changed since: no deep compare of three documents every frame
    }
    let script = mproject::is_script(project, id);
    let lookups = checks::lookup_key(project);
    if let Some(c) = st.cache.as_mut().filter(|c| c.id == id && c.script == script && c.lookups == lookups && c.mission == *m && c.map == *mp && c.media == *md) {
        c.key = key;
        return;
    }
    let findings = checks::run_in(project, id, m, mp, md, script);
    st.cache = Some(Cache { id: id.to_string(), mission: m.clone(), map: mp.clone(), media: md.clone(), findings, names: Names::collect(m, mp, md), script, key, lookups });
}

/// Rule `i` as the filter sees it: its name, the Types of its items, and every text its fields hold.
fn matches_filter(rule: &Value, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    let n = needle.to_lowercase();
    rule.to_string().to_lowercase().contains(&n)
}

/// The colour of a finding: the theme's error colour for an error, its warning colour for a warning (as the problems drawer).
fn level_colour(level: Level) -> egui::Color32 {
    if level == Level::Error { crate::theme::DANGER } else { crate::theme::WARNING }
}

/// The colour of a group of findings: an error among them makes it the error colour, warnings only the warning colour.
fn worst<'a>(found: impl IntoIterator<Item = &'a Finding>) -> egui::Color32 {
    level_colour(if found.into_iter().any(|f| f.level == Level::Error) { Level::Error } else { Level::Warning })
}

fn rule_findings(found: &[Finding], i: usize) -> usize {
    found.iter().filter(|f| f.rule_index == Some(i)).count()
}

fn list(ui: &mut egui::Ui, st: &mut State, all: &[Value], refusal: &Option<String>, using: Option<&(Vec<usize>, Vec<String>)>, acts: &mut Vec<Act>) {
    let found: Vec<Finding> = st.findings().to_vec();
    let mission_level = found.iter().filter(|f| f.rule_index.is_none()).count();
    let (errors, warns) = (found.iter().filter(|f| f.level == Level::Error).count(), found.iter().filter(|f| f.level != Level::Error).count());
    ui.horizontal_wrapped(|ui| {
        ui.strong(format!("Rules ({})", all.len()));
        if action(ui, wid("add-rule"), "New rule", refusal) {
            acts.push(Act::AddRule);
        }
        if action(ui, wid("add-template"), "New rule from template", refusal) {
            acts.push(Act::ToggleTemplates);
        }
        ui.add(egui::TextEdit::singleline(&mut st.filter).id(wid("filter")).hint_text("filter by name, Type or field text").desired_width(200.0));
        let on = st.only_problems;
        if crate::layout::id_button(ui, wid("only-problems"), "Has problems", on, None).clicked() {
            st.only_problems = !on;
        }
    });
    // Its own line, always there: a count that wraps in the row above pushed the list down.
    if errors + warns > 0 {
        crate::layout::status_line(ui, &format!("{errors} errors, {warns} warnings"), Some(worst(&found)));
    } else {
        crate::layout::status_line(ui, "no findings", Some(ui.visuals().weak_text_color()));
    }
    if let (Some(u), Some((rules, tasks))) = (st.uses.clone(), using) {
        ui.horizontal_wrapped(|ui| {
            if crate::layout::id_button(ui, wid("uses-clear"), &format!("Uses {}  ⊗", u.label), true, None).on_hover_text("Show every rule again").clicked() {
                st.uses = None;
            }
            ui.weak(format!("{} of {} rules", rules.len(), all.len()));
            if !tasks.is_empty() {
                ui.weak(format!("also read by the task(s): {}", tasks.join(", ")));
            }
        });
    }
    if mission_level > 0 {
        ui.weak(format!("{mission_level} findings are about the mission as a whole, not a rule: see the problems panel"));
    }
    let needle = st.filter.trim().to_string();
    egui::ScrollArea::vertical().id_salt("rules-list").max_height(240.0).show(ui, |ui| {
        for (i, r) in all.iter().enumerate() {
            let n = rule_findings(&found, i);
            // The selected rule is always listed (the detail below shows it), whatever the filters say.
            let hidden = (st.only_problems && n == 0) || !matches_filter(r, &needle) || using.as_ref().is_some_and(|(rules, _)| !rules.contains(&i));
            if hidden && i != st.rule {
                continue;
            }
            ui.horizontal_wrapped(|ui| {
                let name = mdoc::rule_name(r).filter(|n| !n.is_empty()).unwrap_or("(unnamed)");
                let counts = format!("{} when, {} do", mdoc::rule_items(r, true).len(), mdoc::rule_items(r, false).len());
                let label = format!("{}. {name}   {counts}", i + 1);
                if crate::layout::id_button(ui, wid(("rule", i)), &label, i == st.rule, None).clicked() {
                    acts.push(Act::Select(i));
                }
                if n > 0 {
                    ui.colored_label(worst(found.iter().filter(|f| f.rule_index == Some(i))), format!("! {n}"));
                }
                let once = flag(r, mdoc::RULE_RUN_ONCE);
                if crate::layout::id_button(ui, wid(("once", i)), "Run once", once, None).clicked() {
                    acts.push(Act::Flag(i, mdoc::RULE_RUN_ONCE, !once));
                }
                let active = flag(r, mdoc::RULE_IS_ACTIVE);
                if crate::layout::id_button(ui, wid(("active", i)), "Active", active, None).clicked() {
                    acts.push(Act::Flag(i, mdoc::RULE_IS_ACTIVE, !active));
                }
                if i > 0 && action(ui, wid(("up", i)), "Up", refusal) {
                    acts.push(Act::Move(i, i - 1));
                }
                if i + 1 < all.len() && action(ui, wid(("down", i)), "Down", refusal) {
                    acts.push(Act::Move(i, i + 1));
                }
                if action(ui, wid(("dup", i)), "Duplicate", refusal) {
                    acts.push(Act::Duplicate(i));
                }
                if action(ui, wid(("del", i)), "Delete", refusal) {
                    acts.push(Act::Delete(i));
                }
            });
        }
    });
}

/// `Run Once` / `Is Active` of a rule: both default to true when missing (`schema.rs:832-850` of the engine, PROVISIONAL line numbers);
/// the engine's loader reads JSON booleans.
fn flag(rule: &Value, key: &str) -> bool {
    rule.get(key).and_then(Value::as_bool).unwrap_or(true)
}

fn body(ui: &mut egui::Ui, st: &mut State, project: &Project, rel: &str, rule: &Value, acts: &mut Vec<Act>) {
    let index = st.rule;
    let name = mdoc::rule_name(rule).unwrap_or_default().to_string();
    // rename: a box that commits when it loses focus, so the rules that name this one follow once, not on every key
    if st.rename.as_ref().is_none_or(|(i, _)| *i != index) {
        st.rename = Some((index, name.clone()));
    }
    ui.horizontal(|ui| {
        ui.strong(format!("Rule {}", index + 1));
        let buf = &mut st.rename.as_mut().expect("set above").1;
        let r = ui.add(egui::TextEdit::singleline(buf).id(wid("rename")).desired_width(240.0));
        if r.lost_focus() && *buf != name {
            acts.push(Act::Rename(index, buf.clone()));
        }
        let _ = (rel, project);
    });
    let found: Vec<Finding> = st.findings().to_vec();
    for f in checks::for_rule(&found, index) {
        ui.colored_label(level_colour(f.level), &f.message);
    }
    for is_condition in [true, false] {
        items(ui, st, rule, index, is_condition, &found, acts);
        ui.add_space(4.0);
    }
}

fn items(ui: &mut egui::Ui, st: &mut State, rule: &Value, index: usize, is_condition: bool, found: &[Finding], acts: &mut Vec<Act>) {
    let list_key = mdoc::rule_list_key(is_condition);
    let all = mdoc::rule_items(rule, is_condition);
    let (title, noun) = if is_condition { ("Conditions", "condition") } else { ("Actions", "action") };
    ui.horizontal(|ui| {
        ui.strong(format!("{title} ({})", all.len()));
        if is_condition {
            ui.weak("all must hold");
        } else {
            ui.weak("run in this order");
        }
        let open = st.menu.as_ref().is_some_and(|(c, _)| *c == is_condition);
        if crate::layout::id_button(ui, wid(("add-menu", is_condition)), &format!("Add {noun}"), open, None).clicked() {
            // a skirmish script cannot use campaign-only Types: the menu starts without them (its checkbox brings them back)
            let script = st.cache.as_ref().is_some_and(|c| c.script);
            st.menu = if open { None } else { Some((is_condition, MenuState::new(if is_condition { Role::Condition } else { Role::Action }).without_campaign_only(script))) };
        }
    });
    if let Some((c, menu)) = st.menu.as_mut()
        && *c == is_condition
    {
        egui::Frame::group(ui.style()).show(ui, |ui| {
            if let Some(picked) = show_menu(ui, catalogue(), menu) {
                acts.push(Act::AddItem(is_condition, picked));
            }
        });
    }
    let names = st.cache.as_ref().map_or_else(Names::default, |c| c.names.clone());
    let script = st.cache.as_ref().is_some_and(|c| c.script);
    for (i, item) in all.iter().enumerate() {
        let item_id = wid(("item", is_condition, i));
        let hits = checks::for_item(found, index, list_key, i);
        let ty = mdoc::item_type(item).unwrap_or("(no Type)");
        let role = if is_condition { Role::Condition } else { Role::Action };
        let entry = catalogue().find(role, ty);
        // a short list starts open; in a long one each item starts folded to its title (one line each), except one with a problem
        let open = all.len() <= FOLD_FROM || !hits.is_empty();
        let state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), item_id.with("open"), open);
        state
            .show_header(ui, |ui| {
                let title = egui::RichText::new(format!("{}. {ty}", i + 1));
                ui.label(if hits.is_empty() { title } else { title.color(worst(hits.iter().copied())).strong() });
                if let Some(e) = entry {
                    if e.engine {
                        ui.weak("OP").on_hover_text("An OpenProcyon addition: the original game does not have this type.");
                    }
                    if e.campaign_only {
                        ui.weak("campaign").on_hover_text("Works in campaign missions only, not in a skirmish map's script.");
                    }
                }
                if let Some(note) = stored_only_note(script, ty) {
                    ui.colored_label(crate::theme::WARNING, "skirmish AI ignores it").on_hover_text(note);
                }
                if !hits.is_empty() {
                    ui.colored_label(worst(hits.iter().copied()), format!("! {}", hits.len()));
                }
                if i > 0 && crate::layout::id_button(ui, wid(("item-up", is_condition, i)), "Up", false, None).clicked() {
                    acts.push(Act::MoveItem(is_condition, i, i - 1));
                }
                if i + 1 < all.len() && crate::layout::id_button(ui, wid(("item-down", is_condition, i)), "Down", false, None).clicked() {
                    acts.push(Act::MoveItem(is_condition, i, i + 1));
                }
                if crate::layout::id_button(ui, wid(("item-del", is_condition, i)), "Delete", false, None).clicked() {
                    acts.push(Act::RemoveItem(is_condition, i));
                }
            })
            .body(|ui| {
                let base = mdoc::rule_item_pointer(index, is_condition, i);
                let edits = sf::item_form_edits(ui, schema(), &names, item, is_condition, &hits, &base, item_id);
                if !edits.is_empty() {
                    // a box with the keyboard is being typed in: that joins the step before; a button or a pick is a step of its own
                    let typing = edits.len() == 1 && ui.ctx().egui_wants_keyboard_input();
                    acts.push(Act::Edit { condition: is_condition, item: i, edits, typing });
                }
            });
    }
}

/// What an item of a skirmish script says when its Type is one the skirmish AI stores but does not carry out yet
/// ([`crate::map::skirmish::STORED_ONLY`], PROVISIONAL); `None` for anything else, and for every Type of a mission.
pub fn stored_only_note(script: bool, ty: &str) -> Option<&'static str> {
    (script && crate::map::skirmish::STORED_ONLY.contains(&ty)).then_some(
        "PROVISIONAL: in a skirmish the computer captains store this order but do not act on it yet (the engine's docs, \"Skirmish map scripts\"). It works in a mission.",
    )
}

// ---- applying ----

fn apply(st: &mut State, project: &mut Project, id: &str, rel: &str, acts: Vec<Act>) {
    let t = Target::of(rel);
    let mut changed = false;
    for a in acts {
        let r: Result<(), String> = match a {
            Act::Open(_) | Act::NewMission(_) | Act::DeleteMission(_) => Ok(()),
            Act::Select(i) => {
                st.rule = i;
                st.menu = None;
                Ok(())
            }
            Act::ToggleTemplates => {
                st.templates = if st.templates.is_some() { None } else { Some(super::templates::Form::default()) };
                Ok(())
            }
            Act::ExpandTemplate(i, params) => {
                super::templates::all().get(i).ok_or_else(|| format!("no template {i}")).and_then(|t| super::templates::expand(project, id, t, &params)).map(|added| {
                    st.templates = None;
                    st.rule = rules::rules(project, &t).len().saturating_sub(added.rules);
                    st.show_all();
                })
            }
            Act::AddRule => add_rule(project, id, rel).map(|at| {
                st.rule = at;
                st.show_all();
            }),
            Act::Duplicate(i) => mproject::check_add_delete(project, id, MissionList::Rules).and_then(|_| rules::duplicate_rule(project, &t, i)).map(|at| {
                st.rule = at;
                st.show_all();
            }),
            Act::Delete(i) => mproject::delete_entry(project, id, MissionList::Rules, i).map(|_| ()),
            Act::Move(from, to) => mproject::check_add_delete(project, id, MissionList::Rules).and_then(|_| rules::move_rule(project, &t, from, to)).map(|_| {
                if st.rule == from {
                    st.rule = to;
                }
            }),
            Act::Flag(i, key, on) => rules::set_rule_flag(project, &t, i, key, on),
            Act::Rename(i, name) => rename_rule(project, rel, i, &name),
            Act::AddItem(is_condition, ty) => {
                let item = schema().find(is_condition, &ty).map(sf::new_item).ok_or_else(|| format!("'{ty}' is not a Type of the rule schema"));
                item.and_then(|item| rules::add_item(project, &t, st.rule, is_condition, item)).map(|_| st.menu = None)
            }
            Act::RemoveItem(c, i) => rules::remove_item(project, &t, st.rule, c, i),
            Act::MoveItem(c, from, to) => rules::move_item(project, &t, st.rule, c, from, to),
            Act::Edit { condition, item, edits, typing } => {
                let label = format!("Edit {}", if condition { "condition" } else { "action" });
                let _ = item;
                project.apply_form(rel, &label, edits, typing)
            }
        };
        match r {
            Ok(()) => changed = true,
            Err(e) => st.status = e,
        }
    }
    if changed {
        st.status.clear();
    }
}

/// "New rule": a rule named "Rule n" appended to the mission `id` (its rules file `rel`), refused where the document cannot add one
/// ([`mproject::check_add_delete`]). Returns its index.
pub fn add_rule(project: &mut Project, id: &str, rel: &str) -> Result<usize, String> {
    mproject::check_add_delete(project, id, MissionList::Rules)?;
    let names: Vec<String> = rules::rules(project, &Target::of(rel)).iter().filter_map(|r| mdoc::rule_name(r).map(str::to_string)).collect();
    let taken: Vec<&str> = names.iter().map(String::as_str).collect();
    mproject::add_entry(project, id, MissionList::Rules, mdoc::new_rule(&rules::unique_name(&taken, "Rule")))
}

/// Renames rule `index` and every field of the mission that names it, as one undo step. Refused for an empty name, a name another
/// rule has, and a rule of the retail mission underneath (a new `name` would add a second rule there). The name is trimmed.
pub fn rename_rule(project: &mut Project, rel: &str, index: usize, name: &str) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("a rule needs a name".into());
    }
    let doc = project.doc(rel).ok_or_else(|| format!("{rel} is not open"))?;
    let all = mdoc::rules(&doc.edited);
    let old = all.get(index).and_then(mdoc::rule_name).ok_or_else(|| format!("no rule {index}"))?.to_string();
    if old == name {
        return Ok(());
    }
    if all.iter().enumerate().any(|(i, r)| i != index && mdoc::rule_name(r) == Some(name)) {
        return Err(format!("another rule is named '{name}': rule names are how rules refer to each other"));
    }
    if mdoc::rules(&doc.base).iter().any(|r| mdoc::rule_name(r) == Some(old.as_str())) {
        return Err(format!("'{old}' is a rule of the mission this one extends: rename a copy instead"));
    }
    let mut edits = refs::rename_edits(&doc.edited, "rule", &old, name)?;
    edits.push(Edit::set(mdoc::rule_pointer(index, Some(mdoc::RULE_NAME)), Value::from(name)));
    project.do_group(&format!("Rename rule {old}"), vec![(rel.to_string(), edits)])
}
