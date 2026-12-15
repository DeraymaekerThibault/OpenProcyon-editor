//! The "Play-test" tab (start the real game on the open mod, take a screenshot preview) and the Mod tab's Export section (the mod as
//! a zip).
//! Drawing only; the rules are in [`crate::launch`], [`crate::preview`] and [`crate::export`].

use bevy::prelude::Resource;
use bevy_egui::egui;
use std::path::{Path, PathBuf};

use crate::export::{self, ExportPlan};
use crate::launch::{self, Launch, Lobby, ModCheck};
use crate::preview::{self, Preview};

/// The panel's state.
#[derive(Resource)]
pub struct State {
    pub map: String,
    pub ship: String,
    /// The frame the preview picture is taken at (text as typed).
    pub frame: String,
    pub preview: Preview,
    /// Save unsaved documents before launching (the game reads files on disk).
    pub save_first: bool,
    /// Set when the panel wants the caller to save the open project; the caller clears it after saving.
    pub save_requested: bool,
    /// Play through the skirmish lobby (`--lobby`) instead of straight into the battle (`--map`).
    pub lobby: bool,
    pub lobby_set: Lobby,
    /// `--only-mod`: load this mod and none of the player's other enabled mods. On by default.
    pub only_mod: bool,
    pending: Option<Action>,
    /// The `--check-mod` run in flight, and the launch it holds back.
    check_job: Option<std::sync::Mutex<std::sync::mpsc::Receiver<Result<ModCheck, String>>>>,
    held: Option<Launch>,
    check: Option<Result<ModCheck, String>>,
    child: Option<launch::Game>,
    /// What the rules did in the last game run (`--rule-report`); `Ok(None)`: the game wrote none.
    report: Option<Result<Option<openprocyon::authoring::RuleReport>, String>>,
    status: String,
    /// The last game run ended with an error (its report is in `status`).
    failed: bool,
    version: Option<Result<String, String>>,
    /// The `--version` query in flight (off the UI thread: a slow game would freeze the window).
    version_job: Option<std::sync::Mutex<std::sync::mpsc::Receiver<Result<String, String>>>>,
    /// The result of the last "Locate the game" pick; an error is shown under the game line.
    game_pick: Option<Result<(), String>>,
    /// The check of a picked program in flight (it runs the program's `--version`, off the UI thread).
    pick_job: Option<std::sync::Mutex<std::sync::mpsc::Receiver<Result<PathBuf, String>>>>,
    plan: Option<Result<ExportPlan, String>>,
    confirmed: bool,
    /// The last export's result, drawn under the Export section (next to its buttons, not above them).
    export_status: String,
    /// Ids of the player's other enabled mods (read once; "Read the mod list again" clears it).
    others: Option<(Vec<String>, Option<PathBuf>)>,
    /// The mod the map and ship are for, and those of the other mods opened this session ([`remember_per_mod`]).
    for_mod: Option<PathBuf>,
    remembered: std::collections::HashMap<PathBuf, (String, String)>,
    /// The kind of the chosen map, as the tab last drew it; `None` for a map the lists do not have, and after a play-test asked for
    /// by another tab (that request says the whole play).
    kind: Option<MapKind>,
}

/// `id (name)` of every enabled installed mod except the one in `mod_dir` (by folder, or by id when the folder is a copy of an
/// installed mod of that id), in load order.
pub fn other_enabled_mods(installed: &[openprocyon::authoring::Installed], mod_dir: &Path) -> Vec<String> {
    let this = std::fs::canonicalize(mod_dir).unwrap_or_else(|_| mod_dir.to_path_buf());
    let this_id =
        std::fs::read_to_string(mod_dir.join("mod.json")).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()).and_then(|v| v["id"].as_str().map(str::to_string));
    installed
        .iter()
        .filter(|m| m.enabled && std::fs::canonicalize(&m.dir).unwrap_or_else(|_| m.dir.clone()) != this && this_id.as_deref() != Some(m.id.as_str()))
        .map(|m| if m.name == m.id { m.id.clone() } else { format!("{} ({})", m.id, m.name) })
        .collect()
}

impl Default for State {
    fn default() -> State {
        State {
            map: String::new(),
            ship: String::new(),
            frame: "300".into(),
            preview: Preview::default(),
            save_first: true,
            save_requested: false,
            lobby: false,
            lobby_set: Lobby::default(),
            only_mod: true,
            pending: None,
            check_job: None,
            held: None,
            check: None,
            child: None,
            report: None,
            status: String::new(),
            failed: false,
            version: None,
            version_job: None,
            game_pick: None,
            pick_job: None,
            plan: None,
            confirmed: false,
            export_status: String::new(),
            others: None,
            for_mod: None,
            remembered: Default::default(),
            kind: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Play,
    Preview,
    /// Plan the export zip (after saving: the zip holds the files on disk).
    Export,
}

/// What sort of map a map is, for a play-test: what the game does with it and with the ship chosen here. Decided from the map's
/// files as the rest of the editor reads them ([`map_kind`]); the order is the order the Map picker lists them in.
///
/// What the game does with each (PROVISIONAL: the pinned engine, read in its source, not played here):
/// - a battle straight on the map (`--map`, no lobby) on any map that is not a mission: your ship (`--ship`, else the game's
///   default ship) at the map's first player's start, the game's default enemy ships at the first player of another team
///   (`scenario/spawn.rs` `spawn_skirmish`). The ships the map places for its players are not placed then;
/// - a mission (`campaign::is_mission`: the map folder has `mission.json`): the mission places every ship, yours included
///   (`campaign::spawn`); `--ship` replaces the class of the human's own ship (`campaign::human_ship`; not a lifeboat class);
/// - through the skirmish lobby (`--lobby`, a skirmish map only): an open map lets the players assemble fleets; any other skirmish
///   map gives each player the ships it places for that player (`menu/skirmish.rs` `new_slots`, `ships_of`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum MapKind {
    /// A skirmish map (no campaign map) whose players assemble their fleets (`"assemble": true`).
    Open,
    /// A skirmish map with its own fleets: the lobby gives each player the ships the map places.
    Fleets,
    /// A campaign map without a mission file: playable straight, not through the lobby.
    Other,
    /// A map folder with a mission file.
    Mission,
}

impl MapKind {
    /// The words beside the Map picker.
    pub fn label(self) -> &'static str {
        match self {
            MapKind::Open => "Skirmish map, open: players bring their fleets",
            MapKind::Fleets => "Skirmish map with its own fleets",
            MapKind::Other => "Not a skirmish map",
            MapKind::Mission => "Mission",
        }
    }

    /// How the kind was found, for the hover text of [`MapKind::label`].
    pub fn how(self) -> &'static str {
        match self {
            MapKind::Open => "Its map.json has \"assemble\": true and no \"campaign\": true, and the folder has no mission.json.",
            MapKind::Fleets => {
                "Its map.json has no \"campaign\": true and no \"assemble\": true, and the folder has no mission.json: in the skirmish lobby each player gets the ships the map places for it."
            }
            MapKind::Other => {
                "Its folder has no mission.json and its map.json has \"campaign\": true: the game plays a battle on it straight, but the skirmish lobby does not list it."
            }
            MapKind::Mission => "Its folder has a mission.json (in your game or in this mod): the game plays it as a mission.",
        }
    }
}

/// The kind of the map `map` (its merged `map.json`) whose folder has a mission file when `mission`: a mission first (the game
/// checks that first), then whether the skirmish lobby lists it (the engine's `authoring::lobby_check`: no campaign map), then its
/// `assemble` key ([`crate::map::doc::assemble`]).
pub fn map_kind(map: &serde_json::Value, mission: bool) -> MapKind {
    match () {
        _ if mission => MapKind::Mission,
        // a map.json that cannot be read: the lobby's list skips it
        _ if !map.is_object() => MapKind::Other,
        _ if !openprocyon::authoring::lobby_check(map).listed => MapKind::Other,
        _ if crate::map::doc::assemble(map) => MapKind::Open,
        _ => MapKind::Fleets,
    }
}

/// One map or ship the tab's pickers offer: its id and how the open mod stands to it, in the words every list uses: "added" (only
/// the mod has it), "changed" (the mod changes your game's) or "" (your game's, unchanged); a map's kind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub id: String,
    pub tag: &'static str,
    /// A map's kind; `None` for a ship.
    pub kind: Option<MapKind>,
}

/// What the Map and Ship pickers offer: each list with the mod's own first, then by id (the Map picker groups the maps by kind).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Choices {
    pub maps: Vec<Choice>,
    pub ships: Vec<Choice>,
}

impl Choices {
    pub fn map(&self, id: &str) -> Option<&Choice> {
        self.maps.iter().find(|c| c.id == id)
    }

    pub fn ship(&self, id: &str) -> Option<&Choice> {
        self.ships.iter().find(|c| c.id == id)
    }
}

/// The mod's own first (added, then changed), then your game's; by id within each. The Map picker then orders its groups
/// ([`map_rows`]), a stable sort that keeps this order inside each group.
fn sort_mod_first(list: &mut [Choice]) {
    list.sort_by(|a, b| (a.tag.is_empty(), a.tag != "added", &a.id).cmp(&(b.tag.is_empty(), b.tag != "added", &b.id)));
}

/// The map `id` as the game would read it ([`crate::project::Project::view`]).
fn merged_map(project: &crate::project::Project, id: &str) -> serde_json::Value {
    crate::map::project::map_rel(id).map(|rel| project.view(&rel)).unwrap_or_default()
}

/// The maps and ships of the open project for the pickers: the maps of the Maps tab's list ([`crate::map::project::list_maps`]) and
/// the ships of the Ships tab's ([`crate::ships_panel::project_ship_ids`], the ship classes only), marked as those lists mark them. Memoised by the
/// project's cache key ([`crate::memo`]). Empty without a project (the tab plays a mod, so it shows no pickers then).
pub fn choices(project: Option<&crate::project::Project>) -> Choices {
    let Some(project) = project else { return Choices::default() };
    thread_local! {
        static MEMO: crate::memo::Memo<crate::project::CacheKey, Choices> = Default::default();
    }
    MEMO.with(|m| m.get(project.cache_key(), || choices_now(project)))
}

fn choices_now(project: &crate::project::Project) -> Choices {
    // a mission is a map folder with mission.json (a skirmish map's script.json is no mission), as the Missions tab lists them
    let missions: Vec<String> = crate::mission::project::list_missions(project).into_iter().filter(|e| !e.script).map(|e| e.id).collect();
    let mut maps: Vec<Choice> = crate::map::project::list_maps(project)
        .into_iter()
        .map(|m| {
            let tag = match (m.in_mod, m.in_import) {
                (true, true) => "changed",
                (true, false) => "added",
                _ => "",
            };
            let kind = map_kind(&merged_map(project, &m.id), missions.contains(&m.id));
            Choice { id: m.id, tag, kind: Some(kind) }
        })
        .collect();
    let in_mod = crate::ships_panel::mod_ship_ids(project);
    let (original, _) = crate::ships_panel::original_and_deletable(project);
    // the ship the player sails: a ship class, not a base's or an island's
    let mut ships: Vec<Choice> = crate::ships_panel::project_ship_ids(project)
        .into_iter()
        .filter(|id| crate::ships_panel::is_ship_class(project, id))
        .map(|id| {
            let tag = match (in_mod.contains(&id), original.contains(&id)) {
                (true, true) => "changed",
                (true, false) => "added",
                _ => "",
            };
            Choice { id, tag, kind: None }
        })
        .collect();
    sort_mod_first(&mut maps);
    sort_mod_first(&mut ships);
    Choices { maps, ships }
}

/// The text of one row of a picker: the id, and its tag in brackets.
pub fn row_text(c: &Choice) -> String {
    if c.tag.is_empty() { c.id.clone() } else { format!("{} ({})", c.id, c.tag) }
}

/// The row of a picker that takes the typed text as it is, for an id the list does not have.
pub fn use_typed_text(typed: &str) -> String {
    format!("Use \"{}\" (not in the list)", typed.trim())
}

/// Whether `id` matches the filter `needle` (part of the id, case ignored).
fn matches(id: &str, needle: &str) -> bool {
    id.to_lowercase().contains(&needle.trim().to_lowercase())
}

/// The rows of a picker's list for `filter`: a group heading (in weak text) before the first row of each group, a row per choice,
/// then the typed text as a row of its own when no id is exactly that (an id the game may still know: a script's, say). Enter
/// takes the id equal to the typed text (case ignored), else the only match, else the typed text. Returns the pick.
fn pick_rows(ui: &mut egui::Ui, current: &str, filter: &str, enter: bool, rows: &[(&str, &Choice)]) -> Option<String> {
    let shown: Vec<&(&str, &Choice)> = rows.iter().filter(|(_, c)| matches(&c.id, filter)).collect();
    let typed = filter.trim();
    let mut chosen = None;
    if enter && !typed.is_empty() {
        let same = shown.iter().find(|(_, c)| c.id.eq_ignore_ascii_case(typed));
        chosen = Some(match (same, shown.as_slice()) {
            (Some((_, c)), _) | (None, [(_, c)]) => c.id.clone(),
            _ => typed.to_string(),
        });
    }
    let mut group = None;
    for (heading, c) in &shown {
        if group != Some(*heading) {
            ui.weak(*heading);
            group = Some(*heading);
        }
        if ui.selectable_label(c.id == current, row_text(c)).clicked() {
            chosen = Some(c.id.clone());
        }
    }
    if !typed.is_empty() && !rows.iter().any(|(_, c)| c.id == typed) {
        if shown.is_empty() {
            ui.weak("Nothing in the list matches.");
        }
        if ui.selectable_label(false, use_typed_text(typed)).on_hover_text("For an id the list does not have (a script's, say): the game may not find it").clicked() {
            chosen = Some(typed.to_string());
        }
    }
    chosen
}

/// The heading of a ship in the Ship picker.
fn ship_group(c: &Choice) -> &'static str {
    if c.tag.is_empty() { "Your game's ships" } else { "Ships of this mod" }
}

/// The heading of a map in the Map picker: its kind, and whether the ship chosen here is used on it (through the lobby when `lobby`).
pub fn map_group(kind: Option<MapKind>, lobby: bool) -> &'static str {
    match (kind, lobby) {
        (Some(MapKind::Open | MapKind::Fleets), false) => "Skirmish maps: your ship is used",
        (Some(MapKind::Other), false) => "Other maps: your ship is used",
        (Some(MapKind::Other), true) => "Other maps, not in the skirmish lobby: played straight, your ship is used",
        (Some(MapKind::Mission), _) => "Missions: your ship replaces the one you command",
        (Some(MapKind::Open), true) => OPEN_LOBBY_GROUP,
        (Some(MapKind::Fleets), true) => "Skirmish maps with their own fleets: your ship is not used",
        (None, _) => "Maps",
    }
}

/// The Map picker's heading of open skirmish maps with the lobby ticked.
pub const OPEN_LOBBY_GROUP: &str = "Skirmish maps, open: your ship is used";

/// What a picker's button shows for `current`.
fn button_text(current: &str, list: &[Choice], empty: &str) -> String {
    let current = current.trim();
    match list.iter().find(|c| c.id == current) {
        _ if current.is_empty() => empty.to_string(),
        Some(c) => row_text(c),
        None => current.to_string(),
    }
}

/// The warning under a picker whose id is not in its list, `None` when it is (or nothing is chosen).
pub fn unknown_warning(what: &str, current: &str, list: &[Choice]) -> Option<String> {
    let current = current.trim();
    (!current.is_empty() && !list.iter().any(|c| c.id == current)).then(|| format!("\"{current}\" is not a {what} of your game or of this mod, so the game may not find it."))
}

/// Id of the Map picker (tests open it by its text).
pub fn map_picker_id() -> egui::Id {
    egui::Id::new("playtest map")
}

/// Id of the Ship picker.
pub fn ship_picker_id() -> egui::Id {
    egui::Id::new("playtest ship")
}

/// What the Ship picker's button reads with no ship chosen.
pub const NO_SHIP: &str = "(no ship chosen)";
/// What the Map picker's button reads with no map chosen.
pub const NO_MAP: &str = "(choose a map)";

/// The Map picker's rows: each map under its heading ([`map_group`]), the groups in kind order (open and fleet skirmish maps share
/// one without the lobby), the mod's own first in each.
pub fn map_rows(choices: &Choices, lobby: bool) -> Vec<(&'static str, &Choice)> {
    let mut rows: Vec<(&str, &Choice)> = choices.maps.iter().map(|c| (map_group(c.kind, lobby), c)).collect();
    rows.sort_by_key(|(_, c)| c.kind.map(|k| if !lobby && k == MapKind::Fleets { MapKind::Open } else { k }));
    rows
}

/// The Map picker's row: the searchable list, then a warning for an id it does not have.
fn map_row(ui: &mut egui::Ui, st: &mut State, choices: &Choices) {
    ui.horizontal(|ui| {
        ui.label("Map").on_hover_text("The map the game starts on (--map)");
        let rows = map_rows(choices, st.lobby);
        let current = st.map.trim().to_string();
        let (_, picked) = crate::layout::search_combo(ui, map_picker_id(), button_text(&current, &choices.maps, NO_MAP), 220.0, "type to filter maps", |ui, f, enter| {
            pick_rows(ui, &current, f, enter, &rows)
        });
        if let Some(m) = picked {
            st.map = m;
        }
        if let Some(k) = choices.map(st.map.trim()).and_then(|c| c.kind) {
            ui.weak(k.label()).on_hover_text(k.how());
        }
    });
    if let Some(w) = unknown_warning("map", &st.map, &choices.maps) {
        ui.colored_label(ui.visuals().warn_fg_color, w);
    }
}

/// The Ship picker's row: the searchable list (with "No ship" first), then a warning for an id it does not have.
fn ship_row(ui: &mut egui::Ui, st: &mut State, choices: &Choices) {
    let why_not = st.ship_why_not();
    ui.horizontal(|ui| {
        let hover = if st.kind == Some(MapKind::Mission) { SHIP_MISSION } else { "Your ship in a battle straight on the map (--ship)" };
        ui.label("Ship").on_hover_text(hover);
        ui.add_enabled_ui(why_not.is_none(), |ui| ship_combo(ui, st, choices, why_not));
    });
    if let Some(w) = unknown_warning("ship", &st.ship, &choices.ships).filter(|_| why_not.is_none()) {
        ui.colored_label(ui.visuals().warn_fg_color, w);
    }
}

fn ship_combo(ui: &mut egui::Ui, st: &mut State, choices: &Choices, why_not: Option<&str>) {
    let rows: Vec<(&str, &Choice)> = choices.ships.iter().map(|c| (ship_group(c), c)).collect();
    let current = st.ship.trim().to_string();
    let none = if st.lobby_used() && st.kind == Some(MapKind::Open) { "No ship: the lobby's Auto Assign builds your fleet" } else { "No ship: the game's default" };
    let (r, picked) = crate::layout::search_combo(ui, ship_picker_id(), button_text(&current, &choices.ships, NO_SHIP), 220.0, "type to filter ships", |ui, f, enter| {
        if f.trim().is_empty() && !current.is_empty() && ui.selectable_label(false, none).clicked() {
            return Some(String::new());
        }
        pick_rows(ui, &current, f, enter, &rows)
    });
    if let Some(why) = why_not {
        r.on_disabled_hover_text(why);
    }
    if let Some(s) = picked {
        st.ship = s;
    }
}

/// What the game does with a ship chosen here on a mission (`campaign::human_ship` of the engine).
pub const SHIP_MISSION: &str =
    "A mission places its own ships; a ship chosen here replaces the class of the one you command (it keeps its name, place and the rules that name it).";
/// Why the Ship picker is greyed out with the lobby ticked on a skirmish map with its own fleets.
pub const SHIP_LOBBY: &str = "Through the lobby this map gives every player the fleet it places, so the ship is not used.";
/// The hover text of the line for an open map through the lobby: what the game does with the ship there (PROVISIONAL: read in the
/// engine's source, not played; see [`crate::launch::Lobby`]).
pub const LOBBY_FLEET_HOVER: &str = "Sent as the lobby's fleet (--lobby \"...;fleet=<ship>\"). The game takes the ship as it is: Points, Fleet limit and the ship's own skirmish setting do not hold it back. A ship the game does not have ends the launch with a message. Points and Fleet limit are the computers' budget.";
/// Why "Play through the skirmish lobby" is greyed out.
pub const LOBBY_ONLY_SKIRMISH: &str = "Only a skirmish map can be played through the skirmish lobby.";

/// What the game will do with the map and ship as chosen (PROVISIONAL: read in the engine's source, not played): one line in plain words, `None` when there is nothing to say (no map, or a
/// map the lists do not have). `kind` is the map's, `lobby` whether the run goes through the skirmish lobby.
pub fn what_happens(map: &str, ship: &str, kind: Option<MapKind>, lobby: bool) -> Option<String> {
    let (map, ship) = (map.trim(), ship.trim());
    let kind = kind.filter(|_| !map.is_empty())?;
    let way_out = |how: &str| if ship.is_empty() { String::new() } else { format!(" {how} to play {ship}.") };
    Some(match (kind, lobby) {
        (MapKind::Mission, _) if ship.is_empty() => "A mission: it places every ship, yours included.".to_string(),
        (MapKind::Mission, _) => format!("A mission: {ship} replaces the class of the ship you command; the mission places every other ship."),
        (MapKind::Open, true) if ship.is_empty() => "Through the skirmish lobby: its Auto Assign builds your fleet; the computers assemble theirs.".to_string(),
        (MapKind::Open, true) => format!("Through the skirmish lobby: {ship} is your fleet; the computers assemble theirs."),
        (MapKind::Fleets, true) => format!(
            "Through the skirmish lobby: every player gets the fleet {map} places for it{}.{}",
            if ship.is_empty() { "" } else { ", so the ship is not used" },
            way_out(&format!("Untick \"Play through the skirmish lobby\", or choose a map from \"{OPEN_LOBBY_GROUP}\",")),
        ),
        (_, _) => {
            let yours =
                if ship.is_empty() { format!("No ship chosen: the game uses its default ship, {}", openprocyon::authoring::DEFAULT_SHIP) } else { format!("{ship} is your ship") };
            let own = if kind == MapKind::Fleets { " The fleets the map places for its players are used only through the skirmish lobby." } else { "" };
            format!("A battle straight on {map}: {yours}, against the game's default enemy ships.{own}")
        }
    })
}

/// Keeps the map and ship of each mod for the session: when the open mod `dir` is another than the last one seen, the last one's
/// are put away and `dir`'s taken back (empty for a mod not played this session). The first mod seen keeps what the tab holds.
/// Not saved on disk. The editor calls it every frame; [`show`] too.
pub fn follow_mod(st: &mut State, dir: &Path) {
    if st.for_mod.as_deref() == Some(dir) {
        return;
    }
    if let Some(old) = st.for_mod.take() {
        st.remembered.insert(old, (std::mem::take(&mut st.map), std::mem::take(&mut st.ship)));
        (st.map, st.ship) = st.remembered.get(dir).cloned().unwrap_or_default();
    }
    st.for_mod = Some(dir.to_path_buf());
}

impl State {
    /// The lobby is ticked and the map can be played through it (a skirmish map, or one the lists do not have).
    fn lobby_used(&self) -> bool {
        self.lobby && !matches!(self.kind, Some(MapKind::Mission | MapKind::Other))
    }

    /// Why the game does not use the ship chosen here, `None` when it does (or the map is not known).
    fn ship_why_not(&self) -> Option<&'static str> {
        if self.lobby_used() && self.kind == Some(MapKind::Fleets) { Some(SHIP_LOBBY) } else { None }
    }

    fn launch(&self, dir: &Path, with_shot: bool) -> Launch {
        let mut l = Launch::new(dir, self.map.trim());
        // a ship the game does not use is not sent (a preview never goes through the lobby); through the lobby it is the human's
        // fleet, which the game reads on an open map only
        let used = with_shot || !self.lobby_used() || self.kind != Some(MapKind::Fleets);
        l.ship = Some(self.ship.trim().to_string()).filter(|s| used && !s.is_empty());
        l.only_mod = self.only_mod;
        if with_shot {
            l.shot = Some(preview::shot(self.map.trim(), l.ship.as_deref(), self.frame.trim().parse().unwrap_or(300)));
        } else if self.lobby_used() {
            l.lobby = Some(self.lobby_set.clone());
        }
        l
    }

    fn start(&mut self, l: &Launch) {
        self.failed = false;
        self.report = None;
        match launch::Game::spawn(l) {
            Ok(c) => {
                self.child = Some(c);
                self.status = format!("Game started on map {}.", l.map);
            }
            Err(e) => {
                self.failed = true;
                self.status = format!("cannot start {}: {e} ({LOCATE_HINT})", launch::game_bin().display());
            }
        }
    }

    /// Takes the result of the `--check-mod` run once it is in; launches the held game unless the check found errors.
    fn poll_check(&mut self) {
        let Some(job) = &self.check_job else { return };
        let result = match job.lock().map_or(Err(std::sync::mpsc::TryRecvError::Disconnected), |r| r.try_recv()) {
            Ok(r) => r,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(e) => Err(format!("the mod check stopped: {e}")),
        };
        self.check_job = None;
        // A check that could not run, or found only warnings, does not hold the launch back; errors do, until the player says go.
        let blocked = result.as_ref().is_ok_and(|c| c.errors() > 0);
        self.check = Some(result);
        if !blocked && let Some(l) = self.held.take() {
            self.start(&l);
        }
    }

    fn run(&mut self, dir: &Path, action: Action) {
        match action {
            Action::Play => {
                // The mod is checked by the game binary first (`--check-mod`), off the UI thread; the launch follows the result.
                self.held = Some(self.launch(dir, false));
                self.check = None;
                self.status = "Checking the mod...".into();
                let (tx, rx) = std::sync::mpsc::channel();
                let dir = dir.to_path_buf();
                std::thread::spawn(move || {
                    let _ = tx.send(launch::check_mod(&dir));
                });
                self.check_job = Some(std::sync::Mutex::new(rx));
            }
            Action::Preview => match self.preview.start(&self.launch(dir, true)) {
                // The status line of a preview is `Preview::phase()`, which follows the job; `status` is for the game run.
                Ok(()) => self.status.clear(),
                Err(e) => self.status = e,
            },
            Action::Export => {
                self.plan = Some(export::plan(dir));
                self.confirmed = false;
                self.export_status.clear();
            }
        }
    }
}

/// A play-test asked for by another tab (the Maps tab's lobby play, the Missions tab's mission): the Play-test tab runs it the one
/// way every play-test runs (save if asked, check the mod, launch) and shows its outcome and rule report.
#[derive(Clone, Debug, PartialEq)]
pub struct PlayRequest {
    pub map: String,
    pub ship: Option<String>,
    /// Through the skirmish lobby, with these settings.
    pub lobby: Option<Lobby>,
}

fn request_id() -> egui::Id {
    egui::Id::new("playtest_request")
}

/// Asks for a play-test from anywhere that has the egui context; the editor hands it to [`play_from`] and shows the Play-test tab.
pub fn request(ctx: &egui::Context, r: PlayRequest) {
    ctx.data_mut(|d| d.insert_temp(request_id(), r));
}

/// The play-test asked for since the last call, if any.
pub fn take_request(ctx: &egui::Context) -> Option<PlayRequest> {
    ctx.data_mut(|d| {
        let r = d.get_temp::<PlayRequest>(request_id());
        d.remove::<PlayRequest>(request_id());
        r
    })
}

/// Sets the tab up for `r` and starts it as the tab's own Play-test button does (saving first when "Save unsaved documents before
/// launching" is ticked and something is unsaved). Refused while a game started from the editor runs or the mod is being checked.
pub fn play_from(st: &mut State, r: PlayRequest, unsaved: usize) -> Result<(), String> {
    if st.child.is_some() || st.check_job.is_some() || st.pending.is_some() {
        return Err("A play-test is already running: close the game, or press Stop on the Play-test tab, first.".into());
    }
    st.map = r.map;
    // the request says the whole play: no ship is no `--ship` (a mission flies its own), not the one last typed in the tab. The
    // tab's own choices of how to run (only this mod, save first) are the user's and stay.
    st.ship = r.ship.unwrap_or_default();
    st.kind = None;
    st.lobby = r.lobby.is_some();
    if let Some(l) = r.lobby {
        st.lobby_set = l;
    }
    st.save_requested = st.save_first && unsaved > 0;
    st.pending = Some(Action::Play);
    Ok(())
}

/// Why the map or ship cannot go into `--lobby "key=value;..."`: an id with `;`, `=` or `,` would change the other settings.
fn lobby_id_why(st: &State) -> Option<&'static str> {
    let bad = |id: &str| id.contains([';', '=', ',']);
    (st.lobby_used() && (bad(&st.map) || bad(&st.ship))).then_some("Through the skirmish lobby the map and ship ids cannot hold \";\", \"=\" or \",\": choose them from the lists.")
}

/// Why "Play-test" and "Preview screenshot" cannot start now (the first thing to do, in plain words), `None` when they can.
fn blockers(st: &State) -> (Option<&'static str>, Option<&'static str>) {
    let no_game = matches!(&st.version, Some(Err(e)) if e == launch::GAME_NOT_FOUND);
    let common = if no_game {
        Some("Locate the game first: use \"Locate the game\" at the top of this tab.")
    } else if st.map.trim().is_empty() {
        Some("Pick a map first: choose one next to Map.")
    } else {
        None
    };
    let play = common.or(lobby_id_why(st)).or(if st.child.is_some() {
        Some("A game started from here is still running: close it, or press Stop, before starting another.")
    } else if st.check_job.is_some() {
        Some("The mod is being checked; the game starts when that is done.")
    } else {
        None
    });
    let preview = common.or(st.preview.running().then_some("A preview is being taken; wait for it to finish."));
    (play, preview)
}

/// The launch the Play-test button would start now for the mod in `dir` (tests read its arguments; nothing is started).
#[doc(hidden)]
pub fn planned_launch(st: &State, dir: &Path) -> Launch {
    st.launch(dir, false)
}

/// Takes `v` as what the game answered to `--version`, instead of asking it ("Check again" asks again). Tests have no game.
#[doc(hidden)]
pub fn set_game_version(st: &mut State, v: Result<String, String>) {
    st.version = Some(v);
}

/// Why "Locate the game" is greyed out.
const PICKING: &str = "The program you picked is being checked: wait for it.";

/// Where a failed start points the player.
pub const LOCATE_HINT: &str = "use \"Locate the game\" in the Play-test tab to pick openprocyon";

/// The game this tab runs: its path and where it was found, or that it is missing, with a button to pick it; and the version check.
fn game_line(ui: &mut egui::Ui, st: &mut State) {
    poll_locate(ui.ctx(), st);
    let (bin, source) = crate::game_path::current();
    let Some(version) = game_version(ui.ctx(), st) else {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label("Checking the game...");
        });
        return;
    };
    let found = !matches!(&version, Err(e) if e == launch::GAME_NOT_FOUND);
    let mut locate = false;
    ui.horizontal_wrapped(|ui| {
        if found {
            let name = match &version {
                Ok(v) => format!("OpenProcyon {v}"),
                Err(_) => bin.file_name().map_or_else(|| bin.display().to_string(), |n| n.to_string_lossy().into_owned()),
            };
            ui.label(format!("Game: {name} ({})", plain_source(source))).on_hover_text(format!("{} ({})", bin.display(), source.describe()));
            locate = crate::layout::add_if(ui, st.pick_job.is_none(), PICKING, egui::Button::new("Change...").small()).on_hover_text("Pick another openprocyon program").clicked();
        } else {
            ui.colored_label(ui.visuals().warn_fg_color, "Play-testing needs the OpenProcyon game, and it was not found.");
            locate = crate::layout::add_if(ui, st.pick_job.is_none(), PICKING, egui::Button::new(format!("Locate the game ({})...", crate::game_path::exe_name()))).clicked();
        }
        if ui.small_button("Check again").on_hover_text("Looks for the game and asks its version again").clicked() {
            recheck(st);
        }
    });
    if st.pick_job.is_some() {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label("Checking the program you picked...");
        });
    }
    match &version {
        Ok(v) if v != openprocyon::authoring::ENGINE_VERSION => {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                format!(
                    "Your OpenProcyon game is version {v}; this editor needs {}. With another version, mod files may not mean the same.",
                    openprocyon::authoring::ENGINE_VERSION
                ),
            );
        }
        Ok(_) => {}
        Err(e) if e == launch::GAME_NOT_FOUND => {
            ui.weak(format!(
                "Pick {} from the folder you unzipped the game into. Putting the game next to this editor, or on your PATH, also works.",
                crate::game_path::exe_name()
            ));
        }
        Err(e) => {
            ui.colored_label(ui.visuals().warn_fg_color, format!("Cannot check the game version: {e}"));
        }
    }
    if source == crate::game_path::Source::Env {
        ui.weak("A setting names this game, so a game picked here is not used.")
            .on_hover_text("PROCYON_GAME_BIN is set (in .env or your environment); it wins over a game picked here.");
    }
    if let Some(v) = crate::game_path::env_ignored() {
        ui.colored_label(
            ui.visuals().warn_fg_color,
            format!("PROCYON_GAME_BIN is set to {}, which does not exist, so it is ignored. Fix or remove it in .env or your environment.", v.display()),
        );
    }
    if locate {
        self::locate(st);
    }
    if let Some(Err(e)) = &st.game_pick {
        ui.colored_label(ui.visuals().warn_fg_color, e);
    }
}

/// Where the game in use was found, in the modder's words (the hover text has [`crate::game_path::Source::describe`]).
fn plain_source(source: crate::game_path::Source) -> &'static str {
    use crate::game_path::Source;
    match source {
        Source::Env => "named by a setting",
        Source::Saved => "picked in this editor",
        Source::BesideEditor => "found next to the editor",
        Source::Path => "found on this computer",
    }
}

/// "Locate the game" (the Play-test tab, the Start screen): the file dialog, then the check of the picked program off the UI thread
/// ([`poll_locate`] takes its result). Does nothing while a pick is being checked.
pub fn locate(st: &mut State) {
    if st.pick_job.is_some() {
        return;
    }
    let (bin, _) = crate::game_path::current();
    let mut dialog = rfd::FileDialog::new().set_title("Locate the OpenProcyon game");
    if cfg!(windows) {
        dialog = dialog.add_filter("OpenProcyon game", &["exe"]);
    }
    if let Some(dir) = bin.parent().filter(|d| d.is_dir()) {
        dialog = dialog.set_directory(dir);
    }
    if let Some(picked) = dialog.pick_file() {
        st.game_pick = None;
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(check_pick(&picked).map(|()| picked));
        });
        st.pick_job = Some(std::sync::Mutex::new(rx));
    }
}

/// Takes the result of a [`locate`] pick once it is in (and keeps the frames coming while it is not); call it each frame the game's
/// line is drawn.
pub fn poll_locate(ctx: &egui::Context, st: &mut State) {
    poll_pick(st);
    if st.pick_job.is_some() {
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }
}

/// The Start screen's setup line for the game ([`game_check`] on what this state knows).
pub fn setup_check(ctx: &egui::Context, st: &mut State) -> crate::project_panel::SetupCheck {
    let Some(version) = game_version(ctx, st) else {
        return crate::project_panel::SetupCheck { ok: false, text: "Checking the game...".into(), detail: String::new(), link: None, action: None };
    };
    let (bin, source) = crate::game_path::current();
    let pick_error = match &st.game_pick {
        Some(Err(e)) => Some(e.as_str()),
        _ => None,
    };
    game_check(&version, &bin, source, st.pick_job.is_some(), pick_error, crate::game_path::env_ignored().as_deref())
}

/// The setup line for the game binary `bin` (found by `source`) that answered `version` (`--version`); `picking`: a picked program
/// is being checked; `pick_error`: why the last pick was refused; `env_ignored`: a `PROCYON_GAME_BIN` that names nothing.
pub fn game_check(
    version: &Result<String, String>,
    bin: &Path,
    source: crate::game_path::Source,
    picking: bool,
    pick_error: Option<&str>,
    env_ignored: Option<&Path>,
) -> crate::project_panel::SetupCheck {
    use crate::project_panel::{SetupAction, SetupCheck};
    use openprocyon::authoring::ENGINE_VERSION;
    let exe = crate::game_path::exe_name();
    let in_use = format!("In use: {} ({}).", bin.display(), source.describe());
    // PROCYON_GAME_BIN wins over a picked game, which would be saved but never used: no Locate then
    let env = source == crate::game_path::Source::Env;
    let fix = |locate: &'static str| if env { "PROCYON_GAME_BIN chooses the game: change or remove it in .env or your environment." } else { locate };
    let action = (!env).then_some(SetupAction::LocateGame);
    let mut c = match version {
        _ if picking => SetupCheck { ok: false, text: "Checking the program you picked...".into(), detail: String::new(), link: None, action: None },
        Ok(v) if v == ENGINE_VERSION => SetupCheck { ok: true, text: format!("The OpenProcyon game {v} is found: play-testing works."), detail: in_use, link: None, action: None },
        Ok(v) => SetupCheck {
            ok: false,
            text: format!("Your OpenProcyon game is version {v}; this editor needs {ENGINE_VERSION}. {}", fix("Locate the matching game.")),
            detail: format!("{in_use} With another version, mod files may not mean the same."),
            link: None,
            action,
        },
        Err(e) if e == launch::GAME_NOT_FOUND => SetupCheck {
            ok: false,
            text: format!("The OpenProcyon game was not found, so you cannot play-test yet. {}", fix("Show the editor where it is.")),
            detail: format!(
                "Pick {exe} in the folder you unpacked the game into. A game next to the editor or on your PATH is found without it; PROCYON_GAME_BIN (.env or environment) wins over all."
            ),
            link: None,
            action,
        },
        Err(e) => {
            SetupCheck { ok: false, text: format!("The OpenProcyon game could not be checked. {}", fix("Locate it again.")), detail: format!("{in_use} {e}"), link: None, action }
        }
    };
    if let Some(v) = env_ignored {
        c.detail = format!("{} PROCYON_GAME_BIN is set to {}, which does not exist, so it is ignored.", c.detail, v.display()).trim_start().to_string();
    }
    if let Some(e) = pick_error {
        c.detail = format!("{e} {}", c.detail).trim_end().to_string();
    }
    c
}

/// Forgets what was found about the game, so the next frame looks again (and asks its version again).
pub fn recheck(st: &mut State) {
    crate::game_path::refresh();
    st.version = None;
    st.version_job = None;
    st.others = None;
    st.game_pick = None;
}

/// Takes the result of checking a picked program once it is in; saves it as the game when it passed.
fn poll_pick(st: &mut State) {
    let Some(job) = &st.pick_job else { return };
    let result = match job.lock().map_or(Err(std::sync::mpsc::TryRecvError::Disconnected), |r| r.try_recv()) {
        Ok(r) => r,
        Err(std::sync::mpsc::TryRecvError::Empty) => return,
        Err(e) => Err(format!("the check of the picked program stopped: {e}")),
    };
    st.pick_job = None;
    let saved = result.and_then(|picked| crate::game_path::remember(&picked).map_err(|e| format!("cannot save the game's path: {e}")));
    recheck(st);
    st.game_pick = saved.err().map(Err);
}

/// Checks that `picked` is the OpenProcyon game: named like it, and it answers `--version` (within [`launch::VERSION_TIMEOUT`]).
/// Blocks while the program answers: call it from a thread.
fn check_pick(picked: &std::path::Path) -> Result<(), String> {
    if !crate::game_path::looks_like_game(picked) {
        return Err(format!("{} is not the OpenProcyon game. Pick {} (the editor does not start other programs).", picked.display(), crate::game_path::exe_name()));
    }
    launch::version_of(picked).map(|_| ()).map_err(|e| format!("{} did not answer as the OpenProcyon game: {e}", picked.display()))
}

/// `<game> --version`, asked once on a thread and kept (the Play-test tab and the Start screen's setup checks); `None` until the game
/// answers, and the frames keep coming meanwhile.
pub fn game_version(ctx: &egui::Context, st: &mut State) -> Option<Result<String, String>> {
    if st.version.is_none() {
        let job = st.version_job.get_or_insert_with(|| {
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(launch::game_version());
            });
            std::sync::Mutex::new(rx)
        });
        match job.get_mut().map_or(Err(std::sync::mpsc::TryRecvError::Disconnected), |r| r.try_recv()) {
            Ok(v) => st.version = Some(v),
            Err(std::sync::mpsc::TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(100)),
            Err(e) => st.version = Some(Err(format!("the version check stopped: {e}"))),
        }
        if st.version.is_some() {
            st.version_job = None;
        }
    }
    st.version.clone()
}

/// What the tab says when a game ended without writing a rule report: the mission's reason, and for a run through the lobby that a
/// skirmish map reports (and has an outcome) only when it has a skirmish script.
pub fn no_report_text(lobby: bool) -> String {
    let base = crate::mission::report::end_text(&Ok(None));
    if lobby { format!("{base} A skirmish map writes one, and has an outcome, only when it has a skirmish script (script.json).") } else { base }
}

/// After the save a waiting action (Play, Check, Export) asked for: when documents are still unsaved, the save failed, and the action
/// is dropped (the game and the zip read the files on disk, which do not have the edits). Returns what to add to the status line.
pub fn save_done(st: &mut State, unsaved_left: usize) -> Option<&'static str> {
    if unsaved_left == 0 || st.pending.is_none() {
        return None;
    }
    st.pending = None;
    Some("Not started: the save did not write everything, and the game reads the files on disk.")
}

/// Starts the action that waited for a save (Play, Check or Export), once the save is done. Every frame, whichever tab is shown:
/// Export is on the Mod tab, the others on the Play-test tab.
pub fn run_pending(st: &mut State, mod_dir: Option<&Path>) {
    if st.save_requested {
        return;
    }
    if let (Some(dir), Some(a)) = (mod_dir, st.pending.take()) {
        st.run(dir, a);
    }
}

/// How many top entries of the mod folder the export lists before "and N more".
const EXPORT_TOP_SHOWN: usize = 12;

/// What the zip will hold, before a place to save it is chosen: the folder, the file count and size, and the top of the folder
/// (folders with their file counts, then files), so a wrong folder shows before a zip exists.
fn export_preview(ui: &mut egui::Ui, plan: &ExportPlan) {
    let n = plan.files.len();
    ui.label(format!("{n} file{} ({}) go into {}/ in the zip, from the folder:", if n == 1 { "" } else { "s" }, export::size_text(plan.bytes), plan.id));
    ui.add(egui::Label::new(egui::RichText::new(plan.mod_dir.display().to_string()).weak()).wrap());
    let top = plan.top();
    ui.indent("export-top", |ui| {
        for e in top.iter().take(EXPORT_TOP_SHOWN) {
            match e.files {
                Some(k) => ui.label(format!("{}/  ({k} file{})", e.name, if k == 1 { "" } else { "s" })),
                None => ui.label(&e.name),
            };
        }
        if top.len() > EXPORT_TOP_SHOWN {
            ui.weak(format!("and {} more", top.len() - EXPORT_TOP_SHOWN));
        }
    });
    if !plan.left_out.is_empty() {
        let k = plan.left_out.len();
        ui.weak(format!("Left out: {k} hidden or backup item{} (names starting with a dot, or ending in ~ or .tmp).", if k == 1 { "" } else { "s" }))
            .on_hover_text(export::some_of(&plan.left_out, 20));
    }
}

/// The Mod tab's Export section: plan the zip (saving first), read its warnings, choose where it goes. Saving is the caller's, as
/// for [`show`]. It also says what the last mod check found ([`crate::project_panel::State::last_check`]), with its Check button;
/// errors do not hold the export back.
pub fn export_section(ui: &mut egui::Ui, st: &mut State, project: &mut crate::project_panel::State) {
    let Some(dir) = project.project.as_ref().map(|p| p.dir.clone()) else { return };
    let (dir, unsaved) = (dir.as_path(), project.unsaved());
    ui.heading("Export");
    ui.horizontal(|ui| {
        ui.label(project.last_check());
        let why = project.checking().then_some("A check is running: wait for it to finish.");
        if crate::layout::add_unless(ui, why, egui::Button::new("Check the mod")).on_hover_text("Check the mod again (as the Check button of the status bar)").clicked() {
            project.check();
        }
    });
    // The zip holds the files on disk: unsaved edits are saved first, always, and a plan made before an edit is dropped.
    if unsaved > 0 && !st.save_requested {
        st.plan = None;
    }
    let export_hint = if unsaved > 0 { "Saves the unsaved documents first, then lists what goes into the zip" } else { "Lists what goes into the zip" };
    if ui.button("Export zip...").on_hover_text(export_hint).clicked() {
        if unsaved > 0 {
            st.save_requested = true;
            st.pending = Some(Action::Export);
        } else {
            st.run(dir, Action::Export);
        }
    }
    if unsaved > 0 {
        ui.weak(format!("{unsaved} unsaved document{} will be saved before the export.", if unsaved == 1 { "" } else { "s" }));
    }
    let mut finish = false;
    match &st.plan {
        None => {}
        Some(Err(e)) => {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
        Some(Ok(plan)) => {
            export_preview(ui, plan);
            for w in &plan.warnings {
                ui.colored_label(ui.visuals().warn_fg_color, w);
            }
            if plan.warnings.is_empty() {
                finish = ui.button("Choose where to save...").clicked();
            } else {
                ui.checkbox(&mut st.confirmed, "I have read the warnings and want to export anyway");
                finish = crate::layout::add_if(ui, st.confirmed, "Read the warnings above, then tick the box first.", egui::Button::new("Choose where to save...")).clicked();
            }
        }
    }
    if finish && let Some(Ok(plan)) = &st.plan {
        let out: Option<PathBuf> = rfd::FileDialog::new().set_file_name(format!("{}.zip", plan.id)).add_filter("zip", &["zip"]).save_file();
        if let Some(out) = out {
            st.export_status = match export::write_zip(plan, &out) {
                Ok(()) => format!("Exported {}", out.display()),
                Err(e) => e,
            };
        }
    }
    if !st.export_status.is_empty() {
        ui.label(&st.export_status);
    }
}

/// Draws the tab. `mod_dir` is the open project's folder, `unsaved` its number of unsaved documents, `choices` what the pickers
/// offer ([`choices`]). Saving is the caller's: when `save_requested` is set after this returns, save the project (the action that
/// asked for it starts on the next frame).
pub fn show(ui: &mut egui::Ui, st: &mut State, mod_dir: Option<&Path>, unsaved: usize, choices: &Choices) {
    ui.heading("Play-test");
    // The game line comes first, before a mod is needed: the Start screen sends a player without a game here to locate it.
    game_line(ui, st);
    let Some(dir) = mod_dir else {
        ui.label("No mod is open. Open or make one with the \"Mod:\" menu at the top left, then play-test it here.");
        return;
    };
    if let Some(g) = st.child.as_mut()
        && let launch::GameState::Ended(report) = g.poll()
    {
        st.report = Some(g.report());
        st.child = None;
        st.failed = report.is_some();
        st.status = report.unwrap_or_else(|| "The game ended.".into());
    }
    st.poll_check();
    if st.check_job.is_some() {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
    }
    st.preview.poll();

    follow_mod(st, dir);
    map_row(ui, st, choices);
    st.kind = choices.map(st.map.trim()).and_then(|c| c.kind);
    let lobby_why = matches!(st.kind, Some(MapKind::Mission | MapKind::Other)).then_some(LOBBY_ONLY_SKIRMISH);
    // A map the lobby does not take unticks the box: greyed out and ticked, it could not be unticked.
    if lobby_why.is_some() {
        st.lobby = false;
    }
    ship_row(ui, st, choices);
    ui.horizontal(|ui| {
        crate::layout::add_unless(ui, lobby_why, egui::Checkbox::new(&mut st.lobby, "Play through the skirmish lobby")).on_hover_text(
            "Runs the game with --lobby. The map must be a skirmish map. On an open map the ship above is your fleet (none chosen: the lobby's Auto Assign builds one) and the computers assemble theirs; on a map with its own fleets every player gets the fleet the map places. The game goes straight into the battle with these settings: the lobby screen itself is skipped.",
        );
        if let Some(why) = lobby_why {
            ui.weak(why);
        }
    });
    if let Some(line) = what_happens(&st.map, &st.ship, st.kind, st.lobby_used()) {
        let r = ui.label(line);
        if st.lobby_used() && st.kind == Some(MapKind::Open) && !st.ship.trim().is_empty() {
            r.on_hover_text(LOBBY_FLEET_HOVER);
        }
    }
    if st.lobby_used() {
        ui.horizontal(|ui| {
            ui.label("Computers");
            ui.add(egui::DragValue::new(&mut st.lobby_set.computers).update_while_editing(false).range(0..=7));
            ui.label("Points");
            ui.add(egui::DragValue::new(&mut st.lobby_set.points).update_while_editing(false).range(0..=100_000).speed(10));
            ui.label("Fleet limit");
            ui.add(egui::DragValue::new(&mut st.lobby_set.limit).update_while_editing(false).range(1..=100));
        });
        ui.weak("Points and limit follow the lobby's own steps and ranges; the game refuses a value it does not accept.");
    }
    ui.checkbox(&mut st.only_mod, "Leave out your other mods")
        .on_hover_text("Runs the game with --only-mod. The game loads this mod and none of the other mods you have enabled, so the run is of this mod alone.");
    ui.horizontal(|ui| {
        ui.checkbox(&mut st.save_first, "Save unsaved changes first").on_hover_text("The game reads the files on disk: unsaved changes are saved before it starts");
        if unsaved > 0 {
            ui.label(format!("({unsaved} unsaved)"));
        }
    });
    let (play_why, preview_why) = blockers(st);
    let mut clicked = None;
    ui.horizontal(|ui| {
        if crate::layout::add_unless(ui, play_why, egui::Button::new("Play-test")).on_hover_text(format!("runs {}", launch::game_bin().display())).clicked() {
            clicked = Some(Action::Play);
        }
        if st.child.is_some() && ui.button("Stop").on_hover_text("Ends the game this editor started").clicked() {
            if let Some(mut g) = st.child.take() {
                g.stop();
            }
            st.status = "The game was stopped.".into();
        }
        ui.label("Preview at frame").on_hover_text("The game runs this many frames on the map, then takes the picture");
        ui.add(egui::TextEdit::singleline(&mut st.frame).desired_width(50.0));
        if crate::layout::add_unless(ui, preview_why, egui::Button::new("Preview screenshot"))
            .on_hover_text("Starts the game on the map, takes one picture at that frame and closes it")
            .clicked()
        {
            clicked = Some(Action::Preview);
        }
    });
    // Why a button is greyed out, in sight and not only on hover: the first thing to do.
    if let Some(why) = play_why.or(preview_why) {
        ui.weak(why);
    }
    if let Some(a) = clicked {
        if st.save_first && unsaved > 0 {
            st.save_requested = true;
            st.pending = Some(a);
        } else {
            st.run(dir, a);
        }
    }
    if unsaved > 0 && !st.save_first {
        ui.label("The game reads the files on disk: unsaved documents are not in the test.");
    }
    if !st.status.is_empty() {
        if st.failed && st.child.is_none() {
            ui.colored_label(ui.visuals().error_fg_color, &st.status);
        } else {
            ui.label(&st.status);
        }
    }
    match &st.report {
        Some(Ok(Some(r))) if st.child.is_none() => crate::mission::report::draw(ui, r),
        Some(Ok(None)) if st.child.is_none() => {
            ui.label(no_report_text(st.lobby_used()));
        }
        Some(Err(e)) => {
            ui.colored_label(ui.visuals().warn_fg_color, e);
        }
        _ => {}
    }
    match &st.check {
        None => {}
        Some(Err(e)) => {
            ui.colored_label(ui.visuals().warn_fg_color, format!("Could not check the mod before launching: {e}"));
        }
        Some(Ok(c)) if c.findings.is_empty() => {
            ui.label("Mod check: no errors, no warnings.");
        }
        Some(Ok(c)) if c.own().next().is_none() => {
            ui.label("Mod check: no errors, no warnings.");
            inherited_group(ui, c);
        }
        Some(Ok(c)) => {
            ui.label(format!("Mod check: {} errors, {} warnings.", c.errors(), c.warnings())).on_hover_text("The game's own check of the mod (--check-mod)");
            egui::ScrollArea::vertical().id_salt("modcheck").max_height(160.0).show(ui, |ui| {
                for f in c.own() {
                    let color = if f.error { ui.visuals().error_fg_color } else { ui.visuals().warn_fg_color };
                    finding_line(ui, color, f);
                }
                inherited_group(ui, c);
            });
        }
    }
    if st.held.is_some() && st.check_job.is_none() {
        ui.label("The game was not started because the check found errors.");
        let mut go = false;
        ui.horizontal(|ui| {
            go = ui.button("Launch anyway").clicked();
            if ui.button("Cancel").clicked() {
                st.held = None;
                st.status.clear();
            }
        });
        if go && let Some(l) = st.held.take() {
            st.start(&l);
        }
    }
    let line = st.preview.phase().line();
    if !line.is_empty() {
        ui.label(line);
    }

    // Last of the controls and results: ticking "Leave out your other mods" removes this notice, and nothing above it may move when it goes
    // (only the preview picture below it does).
    let (others, bundled) = st
        .others
        .get_or_insert_with(|| {
            let bundled = launch::bundled_mods();
            (other_enabled_mods(&openprocyon::authoring::installed(bundled.as_deref()), dir), bundled)
        })
        .clone();
    if !others.is_empty() && !st.only_mod {
        ui.colored_label(
            ui.visuals().warn_fg_color,
            format!("Not this mod alone: the game also loads {} other enabled mods ({}) after its own files, so they can change what you see. Tick \"Leave out your other mods\" above to test this mod alone.", others.len(), others.join(", ")),
        )
        .on_hover_text(format!(
            "Read from your mods folder and the game's bundled mods ({}). PROVISIONAL: the bundled folder is looked up as the game does it (next to {}, else the source checkout found from this editor's working directory); if the game runs from elsewhere the list can differ.",
            bundled.as_ref().map_or("none found".to_string(), |b| b.display().to_string()),
            launch::game_bin().display()
        ));
        if ui.small_button("Read the mod list again").clicked() {
            st.others = None;
        }
    }
    // The picture goes last, scaled to fit under a maximum height, so nothing above it is pushed off screen.
    if st.preview.phase() != preview::Phase::Idle {
        ui.separator();
        st.preview.show(ui);
    }
}

/// One finding of the game's check: the entry it is about first, as in the problems drawer; the file, field and message on hover.
fn finding_line(ui: &mut egui::Ui, color: egui::Color32, f: &launch::ModFinding) {
    let place = crate::project_panel::finding_place(&f.file, &f.pointer);
    let text = if place.is_empty() { f.message.clone() } else { format!("{place}: {}", f.message) };
    ui.colored_label(color, text).on_hover_text(f.line());
}

/// The collapsed group of warnings the base game's own files have too (they never block the launch).
fn inherited_group(ui: &mut egui::Ui, c: &ModCheck) {
    let base = c.inherited();
    if base.is_empty() {
        return;
    }
    egui::CollapsingHeader::new(crate::project::problems::inherited_heading(base.len())).id_salt("modcheck-inherited").default_open(false).show(ui, |ui| {
        for f in base {
            finding_line(ui, ui.visuals().warn_fg_color, f);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_export_says_what_the_last_mod_check_found() {
        use egui_kittest::kittest::Queryable;
        let dir = std::env::temp_dir().join(format!("procyon-editor-exportcheck-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut project = crate::project_panel::State::default();
        project.open(&dir.join("m"), None, true);
        let mut h = egui_kittest::Harness::builder()
            .with_size(egui::vec2(900.0, 400.0))
            .build_ui_state(|ui, (st, project): &mut (State, crate::project_panel::State)| export_section(ui, st, project), (State::default(), project));
        h.run();
        assert!(h.query_by_label("Checking the mod...").is_some(), "the check opening the mod starts");
        h.state_mut().1.cancel_check();
        h.run();
        assert!(h.query_by_label("Not checked yet.").is_some());
        // a broken file in the mod: the check finds an error in it
        std::fs::create_dir_all(dir.join("m/ships")).unwrap();
        std::fs::write(dir.join("m/ships/Broken.json"), "{ not json").unwrap();
        h.get_by_label("Check the mod").click();
        h.run();
        assert!(h.state().1.checking(), "the Check button beside the line starts a check");
        let t = std::time::Instant::now();
        while h.state().1.checking() && t.elapsed().as_secs() < 60 {
            h.state_mut().1.tick(0.0);
            h.run();
        }
        let line = h.state().1.last_check();
        assert!(line.starts_with("Last check: ") && !line.starts_with("Last check: 0 errors"), "{line}");
        assert!(h.query_by_label(&line).is_some(), "shown in the export section");
        let edit = crate::edit::Edit::set("/description", serde_json::json!("changed"));
        h.state_mut().1.project.as_mut().unwrap().apply_form("mod.json", "Edit mod.json", vec![edit], false).unwrap();
        h.run();
        assert!(h.query_by_label("Not checked since the last change.").is_some());
        drop(h);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_play_test_asked_for_elsewhere_is_set_up_and_queued_like_the_tabs_own() {
        let mut st = State::default();
        let lobby = Lobby { points: 2000, limit: 5, computers: 2, seed: None };
        play_from(&mut st, PlayRequest { map: "duel".into(), ship: None, lobby: Some(lobby.clone()) }, 3).unwrap();
        assert_eq!((st.map.as_str(), st.lobby, &st.lobby_set), ("duel", true, &lobby));
        assert!(st.save_requested, "unsaved documents are saved first (the default)");
        assert_eq!(st.pending, Some(Action::Play));
        assert!(play_from(&mut st, PlayRequest { map: "m".into(), ship: None, lobby: None }, 0).is_err(), "one play-test at a time");
        let mut st = State { save_first: false, ..State::default() };
        play_from(&mut st, PlayRequest { map: "m1".into(), ship: Some("Ship_X".into()), lobby: None }, 3).unwrap();
        assert!(!st.lobby && !st.save_requested && st.ship == "Ship_X");
        assert!(no_report_text(true).contains("script.json") && !no_report_text(false).contains("script.json"));
        assert!(no_report_text(false).starts_with("The game wrote no rule report"));
        // a failed save drops the waiting play-test; a save that wrote everything lets it start
        assert!(save_done(&mut st, 0).is_none() && st.pending.is_some());
        assert!(save_done(&mut st, 1).is_some() && st.pending.is_none());
        assert!(save_done(&mut st, 1).is_none(), "nothing waits any more");
        // a request with no ship (a mission's play-test) does not keep the ship last picked in the tab
        st.pending = None;
        play_from(&mut st, PlayRequest { map: "m2".into(), ship: None, lobby: None }, 0).unwrap();
        assert!(st.ship.is_empty() && st.map == "m2");
    }

    #[test]
    fn the_map_and_ship_are_kept_per_mod_for_the_session() {
        let (a, b) = (Path::new("/mods/a"), Path::new("/mods/b"));
        let mut st = State { map: "kept".into(), ..State::default() };
        follow_mod(&mut st, a);
        assert_eq!(st.map, "kept", "the first mod keeps what the tab holds (a play-test asked for before the tab was shown)");
        st.ship = "Ship_A".into();
        follow_mod(&mut st, b);
        assert!(st.map.is_empty() && st.ship.is_empty(), "a mod not played yet starts empty");
        st.map = "other".into();
        follow_mod(&mut st, a);
        assert_eq!((st.map.as_str(), st.ship.as_str()), ("kept", "Ship_A"));
        follow_mod(&mut st, b);
        assert_eq!(st.map, "other");
    }

    #[test]
    fn an_id_the_list_does_not_have_is_warned_about_and_the_mods_own_come_first() {
        let c = |id: &str, tag| Choice { id: id.into(), tag, kind: None };
        let list = [c("a", ""), c("b", "added")];
        assert!(unknown_warning("map", "", &list).is_none() && unknown_warning("map", " a ", &list).is_none());
        assert_eq!(unknown_warning("map", "zz", &list).unwrap(), "\"zz\" is not a map of your game or of this mod, so the game may not find it.");
        let mut l = vec![c("a", ""), c("z", "changed"), c("m", "added"), c("b", "added")];
        sort_mod_first(&mut l);
        assert_eq!(l.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["b", "m", "z", "a"]);
        assert_eq!((row_text(&l[0]), row_text(&l[3])), ("b (added)".to_string(), "a".to_string()));
    }

    #[test]
    fn the_list_has_the_users_enabled_mods_and_the_bundled_default_mods_the_game_loads() {
        let d = std::env::temp_dir().join(format!("procyon-editor-gameloads-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (user, bundled) = (d.join("user"), d.join("bundled"));
        for (root, id, default) in [
            (user.join("mods"), "mine", false),
            (user.join("mods"), "off", false),
            (bundled.clone(), "speed", true),
            (bundled.clone(), "plain", false),
            (bundled.clone(), "cam", true),
        ] {
            std::fs::create_dir_all(root.join(id)).unwrap();
            std::fs::write(root.join(id).join("mod.json"), format!(r#"{{"id": "{id}", "default": {default}}}"#)).unwrap();
        }
        std::fs::write(user.join("mods.json"), r#"{"enabled": ["mine"], "disabled": ["cam"]}"#).unwrap();
        let all = openprocyon::authoring::installed_in(&user, Some(&bundled));
        // the user's `mine`, the bundled default `speed`; not `off`, `plain` (never switched on) or `cam` (switched off)
        assert_eq!(other_enabled_mods(&all, &d.join("editing")), ["mine", "speed"]);
        // without the bundled folder the editor used to show only the first
        assert_eq!(other_enabled_mods(&openprocyon::authoring::installed_in(&user, None), &d.join("editing")), ["mine"]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn other_enabled_mods_leave_out_this_one_and_the_switched_off() {
        use openprocyon::authoring::Installed;
        let d = std::env::temp_dir().join(format!("procyon-editor-others-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("mine")).unwrap();
        std::fs::write(d.join("mine/mod.json"), r#"{"id": "mine-id"}"#).unwrap();
        let m = |id: &str, name: &str, dir: &str, enabled: bool| Installed { id: id.into(), name: name.into(), dir: d.join(dir), enabled, ..Default::default() };
        let all = [m("a", "a", "a", true), m("b", "Bee", "b", true), m("c", "c", "c", false), m("mine-id", "Mine", "installed-copy", true), m("x", "x", "mine", true)];
        assert_eq!(other_enabled_mods(&all, &d.join("mine")), ["a", "b (Bee)"]);
        assert!(other_enabled_mods(&[], &d.join("mine")).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_launch_carries_map_ship_and_frame_from_the_fields() {
        let mut st = State { map: " m ".into(), ship: " ".into(), frame: "120".into(), ..State::default() };
        let l = st.launch(Path::new("/mods/x"), true);
        assert_eq!((l.map.as_str(), l.ship.clone()), ("m", None));
        assert_eq!(l.shot.unwrap().frames, [120]);
        st.ship = "Ship_X".into();
        st.frame = "junk".into();
        let l = st.launch(Path::new("/mods/x"), true);
        assert_eq!(l.ship.as_deref(), Some("Ship_X"));
        assert_eq!(l.shot.unwrap().frames, [300]);
        assert!(st.launch(Path::new("/mods/x"), false).shot.is_none());
    }

    #[test]
    fn a_maps_kind_comes_from_its_mission_file_then_its_campaign_and_assemble_keys() {
        use serde_json::json;
        assert_eq!(map_kind(&json!({"assemble": true}), true), MapKind::Mission, "a mission file wins, as in the game");
        assert_eq!(map_kind(&json!({"campaign": false}), true), MapKind::Mission);
        assert_eq!(map_kind(&json!({"assemble": true}), false), MapKind::Open);
        assert_eq!(map_kind(&json!({}), false), MapKind::Fleets);
        assert_eq!(map_kind(&json!({"assemble": false, "campaign": false}), false), MapKind::Fleets);
        assert_eq!(map_kind(&json!({"assemble": true, "campaign": true}), false), MapKind::Other);
        assert_eq!(map_kind(&json!({"skirmish": true, "campaign": true}), false), MapKind::Other, "`skirmish` is no longer read");
        assert_eq!(map_kind(&serde_json::Value::Null, false), MapKind::Other, "an unreadable map.json is not listed");
    }

    /// The arguments of the tab's own Play-test for the map of `kind` (and the lobby ticked when `lobby`), with Ship_X chosen.
    fn args_for(kind: Option<MapKind>, lobby: bool) -> Vec<String> {
        let st = State { map: "m".into(), ship: "Ship_X".into(), lobby, kind, ..State::default() };
        st.launch(Path::new("/mods/x"), false).args().iter().map(|a| a.to_string_lossy().into_owned()).collect()
    }

    #[test]
    fn the_ship_goes_to_the_game_only_where_it_uses_it() {
        let has = |a: &[String], s: &str| a.iter().any(|x| x == s);
        for kind in [None, Some(MapKind::Open), Some(MapKind::Fleets), Some(MapKind::Other)] {
            let a = args_for(kind, false);
            assert!(has(&a, "--map") && has(&a, "--ship") && has(&a, "Ship_X") && !has(&a, "--lobby"), "{kind:?}: {a:?}");
        }
        let a = args_for(Some(MapKind::Mission), false);
        assert!(has(&a, "--map") && has(&a, "--ship") && has(&a, "Ship_X"), "a mission: the human's ship becomes Ship_X {a:?}");
        // the lobby: only for a skirmish map (or one the lists do not have); a mission or another map is played straight
        for kind in [None, Some(MapKind::Open), Some(MapKind::Fleets)] {
            assert!(has(&args_for(kind, true), "--lobby") && !has(&args_for(kind, true), "--ship"), "{kind:?}");
        }
        // through the lobby the ship is the human's fleet, which the game reads on an open map only
        let spec = |kind| args_for(kind, true).into_iter().find(|a| a.starts_with("map=")).unwrap();
        assert!(spec(Some(MapKind::Open)).ends_with(";fleet=Ship_X") && spec(None).ends_with(";fleet=Ship_X"));
        assert!(!spec(Some(MapKind::Fleets)).contains("fleet="));
        assert!(!has(&args_for(Some(MapKind::Other), true), "--lobby") && has(&args_for(Some(MapKind::Other), true), "--ship"));
        let a = args_for(Some(MapKind::Mission), true);
        assert!(!has(&a, "--lobby") && has(&a, "--ship"), "{a:?}");
        // a preview never goes through the lobby, so it takes the ship; not on a mission
        let st = State { map: "m".into(), ship: "Ship_X".into(), lobby: true, kind: Some(MapKind::Open), ..State::default() };
        assert_eq!(st.launch(Path::new("/mods/x"), true).ship.as_deref(), Some("Ship_X"));
        let st = State { kind: Some(MapKind::Mission), ..st };
        assert_eq!(st.launch(Path::new("/mods/x"), true).ship.as_deref(), Some("Ship_X"), "a mission too");
    }

    #[test]
    fn the_map_groups_keep_the_mods_own_first_and_the_lobby_spec_takes_no_separators() {
        let c = |id: &str, tag, kind| Choice { id: id.into(), tag, kind: Some(kind) };
        let mut maps = vec![c("open_sea", "", MapKind::Open), c("mine2", "added", MapKind::Fleets), c("m01", "", MapKind::Mission), c("x", "", MapKind::Other)];
        sort_mod_first(&mut maps);
        let choices = Choices { maps, ships: vec![] };
        let ids = |lobby| map_rows(&choices, lobby).iter().map(|(_, c)| c.id.as_str()).collect::<Vec<_>>();
        assert_eq!(ids(false), ["mine2", "open_sea", "x", "m01"], "one skirmish group, the mod's map first");
        assert_eq!(ids(true), ["open_sea", "mine2", "x", "m01"]);
        assert_eq!(what_happens("red", "", Some(MapKind::Fleets), true).unwrap(), "Through the skirmish lobby: every player gets the fleet red places for it.");
        let st = State { map: "m".into(), ship: "Ship_X;points=9".into(), lobby: true, kind: Some(MapKind::Open), ..State::default() };
        assert!(lobby_id_why(&st).is_some() && lobby_id_why(&State { lobby: false, ..st }).is_none());
    }

    #[test]
    fn the_line_says_whether_the_chosen_ship_is_used_and_the_way_out_when_not() {
        let w = |kind, lobby, ship| what_happens("red", ship, Some(kind), lobby).unwrap();
        assert_eq!(w(MapKind::Open, false, "Ship_X"), "A battle straight on red: Ship_X is your ship, against the game's default enemy ships.");
        assert!(w(MapKind::Other, false, "").contains(&format!("No ship chosen: the game uses its default ship, {}", openprocyon::authoring::DEFAULT_SHIP)));
        assert!(w(MapKind::Fleets, false, "Ship_X").contains("used only through the skirmish lobby"));
        assert_eq!(w(MapKind::Mission, false, "Ship_X"), "A mission: Ship_X replaces the class of the ship you command; the mission places every other ship.");
        assert_eq!(w(MapKind::Mission, false, ""), "A mission: it places every ship, yours included.");
        assert_eq!(w(MapKind::Open, true, "Ship_X"), "Through the skirmish lobby: Ship_X is your fleet; the computers assemble theirs.");
        assert!(w(MapKind::Open, true, "").contains("Auto Assign builds your fleet"));
        let l = w(MapKind::Fleets, true, "Ship_X");
        assert!(
            l.contains("so the ship is not used.")
                && l.ends_with("Untick \"Play through the skirmish lobby\", or choose a map from \"Skirmish maps, open: your ship is used\", to play Ship_X."),
            "{l}"
        );
        assert!(what_happens("red", "Ship_X", None, false).is_none() && what_happens(" ", "", Some(MapKind::Open), false).is_none());
    }
}
