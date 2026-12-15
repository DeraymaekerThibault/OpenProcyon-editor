//! Missions as project documents (docs/phase5.md P1, work item T1): the missions of the mod and of the import, one opened as the game
//! would see it (the engine's overlay of the mod over the import, as maps are in `map::project`), a new mission, and the add and
//! delete of list entries as undo steps of [`Project`]. Saving is [`Project::save`]: a mission that extends a retail one is written as
//! `extends` plus the changed keys, with the keyed lists (`ships` by `id`, `rules` by `name`, `points` by `Name`, [`keyed`]) written
//! entry by entry; a mission of the mod's own is written whole. Names no mission key: that is [`super::doc`].
//!
//! A mission is the map folder `maps/<id>/` with `mission.json`, `media.json` and `map.json` (docs/missions.md section 1); the same id
//! in the mod and the import is one mission (the mod's files extend the import's, in place). The mod lists its missions in `mod.json`
//! `missions` (the campaign order, T12); a new mission is appended there.
//!
//! PROVISIONAL: the retail ids (`mission01`..`mission13`, `tutorial`, `basic_tutorial`, docs/missions.md section 1), that a mission
//! needs the three files, and the content of a new mission; the keyed lists are [`keyed`]'s PROVISIONAL copy of the engine's rule.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::doc::{self, MissionList};
use crate::edit::{Edit, pointer};
use crate::map::project::map_rel;
use crate::project::{DocKind, Project, keyed};

const MOD_FILE: &str = "mod.json";
use super::doc::MOD_MISSIONS;

/// Whether `id` is a retail mission: `missionNN` (two digits), `tutorial` or `basic_tutorial`. PROVISIONAL (docs/missions.md section 1).
pub fn is_retail_id(id: &str) -> bool {
    id.strip_prefix("mission").is_some_and(|n| n.len() == 2 && n.bytes().all(|b| b.is_ascii_digit())) || matches!(id, "tutorial" | "basic_tutorial")
}

/// Checks `id` is a plain folder name (letters, digits, `_`, `-`, `.`; the map folder rule).
pub fn check_id(id: &str) -> Result<(), String> {
    map_rel(id).map(|_| ()).map_err(|_| format!("'{id}' is not a mission id (letters, digits, _ - and . only)"))
}

/// The path of a mission's `mission.json` inside the mod.
pub fn mission_rel(id: &str) -> Result<String, String> {
    check_id(id).map(|_| format!("maps/{id}/{}", doc::MISSION_FILE))
}

/// The path of a mission's `media.json` inside the mod.
pub fn media_rel(id: &str) -> Result<String, String> {
    check_id(id).map(|_| format!("maps/{id}/{}", doc::MEDIA_FILE))
}

/// The path of a skirmish map's `script.json` inside the mod.
pub fn script_rel(id: &str) -> Result<String, String> {
    check_id(id).map(|_| format!("maps/{id}/{}", doc::SCRIPT_FILE))
}

/// The rules file of map folder `id`, as the engine picks it (`rules::cli::rules_file`): `mission.json` when there is one, else a
/// skirmish map's `script.json` when there is one, else `mission.json` (a mission not made yet). "There is" counts the mod, the import
/// and an open document that holds something, so a script made in the editor and not saved yet is found. The engine's order is held to
/// this function by `tests/mission_script.rs`. Every section of the Missions tab edits this file: a mission, or a skirmish script,
/// which has the same layout (`authoring::schemas()` `script.schema.json`).
pub fn rules_rel(project: &Project, id: &str) -> Result<String, String> {
    let (m, s) = (mission_rel(id)?, script_rel(id)?);
    Ok(if !exists(project, &m) && exists(project, &s) { s } else { m })
}

/// Whether the map folder `id` has a `mission.json` (the mod's, the import's, or a new one not saved yet): the game then plays the
/// map as a mission, and the skirmish lobby never lists it.
pub fn has_mission(project: &Project, id: &str) -> bool {
    mission_rel(id).is_ok_and(|rel| exists(project, &rel))
}

/// Whether the Missions tab edits `id`'s skirmish `script.json` (not a `mission.json`): see [`rules_rel`].
pub fn is_script(project: &Project, id: &str) -> bool {
    rules_rel(project, id).is_ok_and(|r| r.ends_with(doc::SCRIPT_FILE))
}

/// Where a mission comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// The mod's own mission.
    Mod,
    /// A retail mission the mod does not touch.
    Retail,
    /// A retail mission the mod changes (shown "changed"); the mod's files are saved as a diff.
    RetailChanged,
}

/// A mission found in the mod or the import, or started and not saved yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissionEntry {
    pub id: String,
    /// The mod has `maps/<id>/mission.json` (or it is new and unsaved).
    pub in_mod: bool,
    /// The import has it.
    pub in_import: bool,
    pub origin: Origin,
    /// The map's `name` (as the game lists it), `None` when the map has none or cannot be read.
    pub name: Option<String>,
    /// The id is in `mod.json` `missions` (the campaign order).
    pub listed: bool,
    /// A skirmish map's `script.json`, not a mission ([`rules_rel`]).
    pub script: bool,
}

/// The three documents of one mission, as indices in `project.docs`. `media` and `map` are `None` when the mission has no such file
/// (the game needs both; the problems list says so).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissionDocs {
    pub id: String,
    pub mission: usize,
    pub media: Option<usize>,
    pub map: Option<usize>,
}

/// The file `rel` exists in the mod, in the import, or as an open document that holds something (a mission started here).
fn exists(project: &Project, rel: &str) -> bool {
    project.doc(rel).is_some_and(|d| !d.edited.is_null()) || project.dir.join(rel).is_file() || project.import.as_ref().is_some_and(|i| i.join(rel).is_file())
}

/// The map folders under `root` with a rules file (`mission.json` or `script.json`).
fn scan(root: &std::path::Path) -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(root.join("maps")) else { return vec![] };
    rd.flatten().filter(|e| [doc::MISSION_FILE, doc::SCRIPT_FILE].iter().any(|f| e.path().join(f).is_file())).filter_map(|e| e.file_name().into_string().ok()).collect()
}

fn listed_in_mod_json(project: &Project) -> Vec<String> {
    let list = project.doc(MOD_FILE).and_then(|d| d.edited.get(MOD_MISSIONS)).and_then(Value::as_array);
    list.into_iter().flatten().filter_map(|v| v.as_str().map(str::to_string)).collect()
}

/// The missions of the mod and of the import, by id, and a new one not saved yet. A mod file is listed as the mod's even when it
/// only changes a retail mission ([`Origin::RetailChanged`]).
pub fn list_missions(project: &Project) -> Vec<MissionEntry> {
    // drawn three times a frame (the picker, the campaign rows, the unlisted missions), and each lists two folders and reads every
    // mission's map.json for its name
    thread_local! {
        static MEMO: crate::memo::Memo<crate::project::CacheKey, Vec<MissionEntry>> = Default::default();
    }
    MEMO.with(|m| m.get(project.cache_key(), || list_missions_now(project)))
}

fn list_missions_now(project: &Project) -> Vec<MissionEntry> {
    let mut found: BTreeMap<String, (bool, bool)> = BTreeMap::new();
    for id in scan(&project.dir) {
        found.entry(id).or_default().0 = true;
    }
    if let Some(import) = &project.import {
        for id in scan(import) {
            found.entry(id).or_default().1 = true;
        }
    }
    for d in &project.docs {
        let rest = d.rel.strip_prefix("maps/");
        let id = [doc::MISSION_FILE, doc::SCRIPT_FILE].iter().find_map(|f| rest.and_then(|r| r.strip_suffix(&format!("/{f}"))));
        // An open document is the mod's only when the mod has the file, the document has unsaved edits, or nothing lies below it (a new
        // one): merely opening a retail mission is no change.
        if let Some(id) = id.filter(|id| !id.contains('/') && !d.edited.is_null() && (!d.own.is_null() || d.dirty || d.base.is_null())) {
            found.entry(id.to_string()).or_default().0 = true;
        }
    }
    let listed = listed_in_mod_json(project);
    found
        .into_iter()
        .map(|(id, (in_mod, in_import))| {
            let origin = match (in_import || is_retail_id(&id), in_mod) {
                (true, true) => Origin::RetailChanged,
                (true, false) => Origin::Retail,
                (false, _) => Origin::Mod,
            };
            let name = map_name(project, &id);
            let listed = listed.contains(&id);
            let script = is_script(project, &id);
            MissionEntry { id, in_mod, in_import, origin, name, listed, script }
        })
        .collect()
}

/// The map's `name`: the open document's, else the overlay's file.
fn map_name(project: &Project, id: &str) -> Option<String> {
    crate::map::doc::name(&project.view(&map_rel(id).ok()?)).map(str::to_string)
}

/// Opens the mission `id`: its rules file ([`rules_rel`]: `mission.json`, or a skirmish map's `script.json`), `media.json` and
/// `map.json`, each the mod's file laid over the import's, as the game sees them. Errors when neither the mod nor the import has a
/// rules file for it.
pub fn open_mission(project: &mut Project, id: &str) -> Result<MissionDocs, String> {
    let (m, md, mp) = (rules_rel(project, id)?, media_rel(id)?, map_rel(id)?);
    if !exists(project, &m) {
        return Err(format!("no mission '{id}' in the mod or the import"));
    }
    let mission = project.open_doc(&m)?;
    let media = if exists(project, &md) { Some(project.open_doc(&md)?) } else { None };
    let map = if exists(project, &mp) { Some(project.open_doc(&mp)?) } else { None };
    Ok(MissionDocs { id: id.to_string(), mission, media, map })
}

fn view(project: &Project, rel: Result<String, String>) -> Option<&Value> {
    project.doc(&rel.ok()?).map(|d| &d.edited).filter(|v| !v.is_null())
}

/// The mission (its rules file, [`rules_rel`]) as the game would see it (the merged view), when it is open.
pub fn merged_mission<'a>(project: &'a Project, id: &str) -> Option<&'a Value> {
    view(project, rules_rel(project, id))
}

/// The mission's `media.json` as the game would see it, when it is open.
pub fn merged_media<'a>(project: &'a Project, id: &str) -> Option<&'a Value> {
    view(project, media_rel(id))
}

/// The mission's `map.json` as the game would see it, when it is open.
pub fn merged_map<'a>(project: &'a Project, id: &str) -> Option<&'a Value> {
    view(project, map_rel(id))
}

/// The `mission.json` a new mission starts as: the keys the game stops without (`ships`, `rules`) and `players` (docs/missions.md
/// section 3). PROVISIONAL.
pub fn new_mission_json() -> Value {
    json!({doc::KEY_PLAYERS: [], doc::KEY_SHIPS: [], doc::KEY_RULES: []})
}

/// Starts a new mission `id` of the mod's own as ONE undo step: `maps/<id>/mission.json` ([`new_mission_json`]), `media.json` (the
/// three empty tables), `map.json` and the id appended to `mod.json` `missions`. The files are written, whole, by the next
/// [`Project::save`]. `map`:
///
/// - `None`: a minimal map ([`crate::map::doc::new_map`]) when the mod has no `maps/<id>/map.json` yet, else that map is kept.
/// - `Some(other)`: the new map `extends` the map `other` (of the mod or the import), saved as `extends` plus its own `id` and `name`
///   (the mission id; a file with nothing of its own is not written).
///
/// The map is marked `"campaign": true` (a kept map only when it has no `campaign` key), so it is a campaign map to everything that
/// reads only the map (the engine's `authoring::lobby_check`) as it is to the game; a mission deleted later leaves it unlisted.
///
/// Refused (nothing changes) for a retail id, an id the mod or the import has a mission or media under, an id the import has a map
/// under, a map to start from that does not exist, a mod with no `mod.json` (make the mod first) or a `missions` that is not a list.
pub fn new_mission(project: &mut Project, id: &str, map: Option<&str>) -> Result<MissionDocs, String> {
    new_mission_from(project, id, map, new_mission_json())
}

// ---- what "New mission" asks ----

/// The endings "New mission" offers: the engine's templates that are endings (`Template::is_ending`) and need nothing drawn on the
/// map (`Template::needs_geometry`), so a new mission with only players and ships can take them. A template that needs a volume or
/// a point waits until the mission has one ("+ Template" on the rules page). Nothing about the templates is written here.
pub fn endings() -> Vec<&'static openprocyon::authoring::Template> {
    super::templates::all().iter().filter(|t| t.is_ending() && !t.needs_geometry()).collect()
}

/// What "New mission" asks besides the id: the human's player and how the mission ends.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewMission {
    /// The human's player (`player_start.name`, and the first of `players`).
    pub human: String,
    /// The ending: the id of one of [`endings`].
    pub ending: Option<String>,
    /// The ending's parameters as typed (a parameter left out takes its default). A `group` that names no player adds one.
    pub params: BTreeMap<String, String>,
}

impl NewMission {
    /// The chosen ending's template.
    pub fn template(&self) -> Option<&'static openprocyon::authoring::Template> {
        endings().into_iter().find(|t| Some(&t.id) == self.ending.as_ref())
    }

    /// Why "Create" cannot run yet (`None`: it can): no id, no human's player, no ending, or an ending parameter with neither a value
    /// nor a default.
    pub fn refusal(&self, id: &str) -> Option<String> {
        if id.trim().is_empty() {
            return Some("type an id for the new mission".into());
        }
        if self.human.trim().is_empty() {
            return Some("name your player (the human's side)".into());
        }
        if self.human.contains(',') {
            return Some("your player's name cannot hold a comma (a rule writes Group,Unit)".into());
        }
        let Some(t) = self.template() else { return Some("choose how the mission ends".into()) };
        let missing: Vec<&str> =
            t.parameters.iter().filter(|p| p.default.is_none() && self.params.get(&p.name).is_none_or(|v| v.trim().is_empty())).map(|p| p.label.as_str()).collect();
        if !missing.is_empty() {
            return Some(format!("fill in the ending: {}", missing.join(", ")));
        }
        // the groups the ending names: no comma, and two boxes never the same group (winning and losing would be one event)
        let mut groups: Vec<(&str, &str)> = vec![];
        for p in t.parameters.iter().filter(|p| p.kind == "group") {
            let Some(v) = self.params.get(&p.name).map(|v| v.trim()).filter(|v| !v.is_empty()) else { continue };
            if v.contains(',') {
                return Some(format!("{}: a player's name cannot hold a comma (a rule writes Group,Unit)", p.label));
            }
            if let Some((other, _)) = groups.iter().find(|(_, g)| *g == v) {
                return Some(format!("{} and {} name the same group '{v}'", other, p.label));
            }
            groups.push((p.label.as_str(), v));
        }
        None
    }

    /// The `mission.json` it makes: `players` (the human's, then every other name a `group` parameter gives), `player_start.name`,
    /// no ships, and the ending's rules, tasks and mission keys (the engine's expansion).
    pub fn mission_json(&self, id: &str) -> Result<Value, String> {
        if let Some(why) = self.refusal(id) {
            return Err(why);
        }
        let t = self.template().expect("refusal checks it");
        let params: BTreeMap<String, String> = self.params.iter().filter(|(_, v)| !v.trim().is_empty()).map(|(k, v)| (k.clone(), v.trim().to_string())).collect();
        let x = openprocyon::authoring::expand_template(t, &params)?;
        let human = self.human.trim().to_string();
        let mut players = vec![human.clone()];
        for p in t.parameters.iter().filter(|p| p.kind == "group") {
            if let Some(v) = params.get(&p.name).filter(|v| !players.contains(v)) {
                players.push(v.clone());
            }
        }
        let mut m = new_mission_json();
        m[doc::KEY_PLAYERS] = json!(players);
        m[doc::KEY_PLAYER_START] = json!({doc::START_NAME: human});
        m[doc::KEY_RULES] = Value::Array(x.rules);
        if !x.tasks.is_empty() {
            m[doc::KEY_TASKS] = Value::Array(x.tasks);
        }
        for (k, v) in x.mission {
            m[k] = v;
        }
        Ok(m)
    }
}

/// [`new_mission`] as "New mission" makes it: complete, with the human's player and the ending of `ask` ([`NewMission::mission_json`]).
/// Refused, with nothing changed, while [`NewMission::refusal`] says why.
pub fn new_mission_asked(project: &mut Project, id: &str, map: Option<&str>, ask: &NewMission) -> Result<MissionDocs, String> {
    let m = ask.mission_json(id)?;
    new_mission_from(project, id, map, m)
}

/// Whether the mod, the import or the project (a new map, not saved yet) has the map `id`.
pub fn has_map(project: &Project, id: &str) -> bool {
    map_rel(id).is_ok_and(|rel| exists(project, &rel))
}

/// Why the new mission `id` cannot be put on the existing map `other` ("On map" of "New mission"), if it cannot: no such map, the
/// mission's own id, a mod that has a map under `id` already, or a map with unsaved changes (the new map is built from the parent's
/// files, so a map not saved yet, or its unsaved edits, would be missing from it).
pub fn on_map_refusal(project: &Project, id: &str, other: &str) -> Option<String> {
    if other == id || !has_map(project, other) {
        return Some(format!("no map '{other}' in the mod or the import to start from"));
    }
    if map_rel(id).is_ok_and(|mp| exists(project, &mp)) {
        return Some(format!("the mod has a map '{id}' already: leave the map choice empty to use it"));
    }
    if map_rel(other).is_ok_and(|rel| project.doc(&rel).is_some_and(|d| d.dirty)) {
        return Some(format!("the map '{other}' has unsaved changes: save the mod first"));
    }
    None
}

fn new_mission_from(project: &mut Project, id: &str, map: Option<&str>, mission_json: Value) -> Result<MissionDocs, String> {
    let (m, md, mp) = (mission_rel(id)?, media_rel(id)?, map_rel(id)?);
    if is_retail_id(id) {
        return Err(format!("'{id}' is an original mission's id: open it (only your changes are saved in the mod) or pick another id"));
    }
    if exists(project, &m) || exists(project, &md) {
        return Err(format!("the mod or the import has a mission '{id}' already: open it"));
    }
    // The engine reads `mission.json` before `script.json` (`rules_rel`): a mission here would silently replace the map's script.
    if exists(project, &script_rel(id)?) {
        return Err(format!("the map '{id}' has a skirmish script: open it to edit its rules, or pick another id"));
    }
    if project.import.as_ref().is_some_and(|i| i.join(&mp).is_file()) {
        return Err(format!("'{id}' is an original map: pick another id (a mission of its own can extend it)"));
    }
    let parent = match map {
        Some(other) => {
            if let Some(why) = on_map_refusal(project, id, other) {
                return Err(why);
            }
            Some(other)
        }
        None => None,
    };
    // mod.json: the campaign list.
    if project.doc(MOD_FILE).is_none() && !project.dir.join(MOD_FILE).is_file() {
        return Err("the mod has no mod.json: make the mod first".into());
    }
    project.open_doc(MOD_FILE)?;
    let meta = &project.doc(MOD_FILE).expect("opened").edited;
    if !meta.is_object() {
        return Err("mod.json is not an object: fix it first".into());
    }
    let missions_edit = match meta.get(MOD_MISSIONS) {
        None => Some(Edit::set(pointer(&[MOD_MISSIONS]), json!([id]))),
        Some(Value::Array(a)) if a.iter().any(|v| v.as_str() == Some(id)) => None,
        Some(Value::Array(a)) => Some(Edit::set(pointer(&[MOD_MISSIONS, &a.len().to_string()]), json!(id))),
        Some(_) => return Err("mod.json 'missions' is not a list: fix it first".into()),
    };

    // The documents start empty and one group step fills them, so Undo takes the whole mission back.
    let before = project.docs.len();
    let result = (|| -> Result<MissionDocs, String> {
        let mission = project.open_new_doc(&m, None, Value::Null)?;
        let media = project.open_new_doc(&md, None, Value::Null)?;
        let mut steps = vec![(m.clone(), vec![Edit::set("", mission_json)]), (md.clone(), vec![Edit::set("", doc::new_media())])];
        let map_doc = match parent {
            Some(other) => {
                let i = project.open_new_doc(&mp, Some(other), Value::Null)?;
                // `id` and `name` of the new map: the file then has something of its own to say (a bare `extends` is not written), and the
                // mission is not listed under the name of the map it starts from.
                let mut base = std::mem::replace(&mut project.docs[i].edited, Value::Null);
                if let Some(o) = base.as_object_mut() {
                    o.insert("id".into(), json!(id));
                    o.insert("name".into(), json!(id));
                    o.insert(crate::map::doc::KEY_CAMPAIGN.into(), json!(true));
                }
                steps.push((mp.clone(), vec![Edit::set("", base)]));
                Some(i)
            }
            None if !exists(project, &mp) => {
                let i = project.open_new_doc(&mp, None, Value::Null)?;
                let mut map = crate::map::doc::new_map(id);
                map[crate::map::doc::KEY_CAMPAIGN] = json!(true);
                steps.push((mp.clone(), vec![Edit::set("", map)]));
                Some(i)
            }
            None => {
                let i = project.open_doc(&mp).ok();
                // the mod's map becomes a mission's: marked a campaign map unless it says otherwise already
                if i.map(|i| &project.docs[i].edited).is_some_and(|m| m.is_object() && crate::map::doc::campaign(m).is_none()) {
                    steps.push((mp.clone(), vec![Edit::set(pointer(&[crate::map::doc::KEY_CAMPAIGN]), json!(true))]));
                }
                i
            }
        };
        steps.push((MOD_FILE.to_string(), missions_edit.into_iter().collect()));
        project.do_group(&format!("New mission {id}"), steps)?;
        Ok(MissionDocs { id: id.to_string(), mission, media: Some(media), map: map_doc })
    })();
    if result.is_err() {
        project.docs.truncate(before);
    }
    result
}

// ---- deleting a mission of the mod, keeping its map ----

/// Whether the mission `id` can be deleted: a `mission.json` only the mod has (saved, or new and not saved yet), never an original
/// mission's.
pub fn can_delete_mission(project: &Project, id: &str) -> bool {
    let Ok(rel) = mission_rel(id) else { return false };
    let original = is_retail_id(id) || project.import.as_ref().is_some_and(|i| i.join(&rel).is_file());
    !original && (project.dir.join(&rel).is_file() || project.doc(&rel).is_some_and(|d| !d.edited.is_null()))
}

/// The files "Delete mission" removes: the engine's `authoring::mission_files` (`mission.json`, and `media.json` unless the folder
/// has a skirmish `script.json`, which reads it too) of `maps/<id>/` of the merged view (the import and the mod: a `script.json` the
/// import provides counts, which the mod's own folder lacks). The map (`map.json`) and every other file of the folder stay. A
/// `script.json` the project holds unsaved is handed to the engine too: it asks only whether the folder has one.
pub fn mission_files(project: &Project, id: &str) -> Result<Vec<String>, String> {
    let (rel, script) = (mission_rel(id)?, script_rel(id)?);
    let dir = std::path::Path::new(&rel).parent().map(|d| project.root.join(d)).unwrap_or_default();
    let unsaved = match !dir.join(doc::SCRIPT_FILE).is_file() && exists(project, &script) {
        true => Some(scratch_with_script(project, id).ok_or_else(|| format!("{script}: could not read the mission's files (no scratch folder)"))?),
        false => None,
    };
    let names = openprocyon::authoring::mission_files(unsaved.as_deref().unwrap_or(&dir));
    let folder = rel.rsplit_once('/').map_or(String::new(), |(f, _)| format!("{f}/"));
    Ok(names.into_iter().map(|n| format!("{folder}{n}")).collect())
}

/// A scratch folder holding only an empty `script.json`, for [`mission_files`] of a map whose `script.json` is not on disk yet.
fn scratch_with_script(project: &Project, id: &str) -> Option<std::path::PathBuf> {
    let dir = crate::overlay::scratch("mission-files").join(id);
    let import = project.import.as_deref();
    crate::project::guard::create_dir_all(&dir, import).ok()?;
    crate::project::guard::write(&dir.join(doc::SCRIPT_FILE), "{}", import).ok()?;
    Some(dir)
}

/// The confirmation window's content for deleting the mission `id`: the files that go, what stays, the campaign order.
pub fn mission_delete_confirm(project: &Project, id: &str) -> crate::delete::Confirm {
    let rels = mission_files(project, id).unwrap_or_default();
    let files: Vec<String> = rels.iter().filter(|r| project.dir.join(r).is_file()).cloned().collect();
    let mut notes = vec![format!(
        "The map stays: maps/{id}/{} and the folder's other files (speech, pictures) are kept, to use again for another mission or as a map. Delete it on the Maps tab.",
        crate::map::doc::MAP_FILE
    )];
    if project.docs.iter().any(|d| d.dirty && rels.contains(&d.rel)) {
        notes.push("Its unsaved changes are dropped too.".to_string());
    }
    if super::campaign::order(project).iter().any(|m| m == id) {
        notes.push(format!("The campaign order lists {id}: it is taken out of the list (an unsaved change of the mod's details; save to keep it)."));
    }
    crate::delete::Confirm { title: format!("Delete mission {id}?"), folder: String::new(), files, notes, dependants: vec![] }
}

/// Deletes the mission `id` of the mod and keeps its map: takes the id out of the campaign order when it is listed there (an undo step
/// of `mod.json`, as [`crate::map::project::delete_map`] does), then removes [`mission_files`] and their open documents
/// ([`Project::delete_own_files`]). Refused for an original mission. Returns the files removed (none for a mission never saved).
pub fn delete_mission(project: &mut Project, id: &str) -> Result<Vec<String>, String> {
    if !can_delete_mission(project, id) {
        return Err(format!("{id}: not a mission only the mod has (an original mission is changed, not deleted: revert its files instead)"));
    }
    let rels = mission_files(project, id)?;
    if project.dir.join(MOD_FILE).is_file() {
        project.open_doc(MOD_FILE)?;
    }
    // the campaign first: a refused edit there leaves the files in place; a refused delete puts the campaign back unless a file is
    // already gone (the campaign must not list a mission without its file)
    let listed = super::campaign::order(project).iter().position(|m| m == id);
    if let Some(at) = listed {
        super::campaign::remove_at(project, at)?;
    }
    let on_disk: Vec<bool> = rels.iter().map(|r| project.dir.join(r).is_file()).collect();
    project.delete_own_files(&rels).inspect_err(|_| {
        let removed_some = rels.iter().zip(&on_disk).any(|(r, was)| *was && !project.dir.join(r).is_file());
        if listed.is_some() && !removed_some {
            project.undo();
        }
    })
}

// ---- the limits of a retail mission saved as a diff ----

/// What the user must know before changing a mission that extends a retail one (docs/phase5.md P11, open question 1), one sentence
/// each; empty for a mission of the mod's own and for one that is not open. The editor only SAYS these: it changes nothing about how
/// the engine merges (`modding.rs:154-199` of the engine, PROVISIONAL until the maintainer decides on engine requirement 2).
pub fn retail_limits(project: &Project, id: &str) -> Vec<String> {
    let Ok(rel) = rules_rel(project, id) else { return vec![] };
    let Some(d) = project.doc(&rel).filter(|d| !d.edited.is_null() && !whole(project, &rel)) else { return vec![] };
    let mut out = vec![
        "A rule you add runs after all original rules (the engine appends; there is no \"insert after\" yet).".to_string(),
        "Changing one action or condition of an original rule saves that rule's whole actions list (or conditions list): arrays inside an entry replace.".to_string(),
        "Renaming an original rule is a removal plus a new rule appended at the end.".to_string(),
    ];
    // every list the engine merges by key (`doc::list_key`, the engine's `keyed_lists`: ships, points, tasks, rules)
    for (ptr, field, noun) in doc::MissionList::ALL.into_iter().filter_map(|l| Some((doc::list_pointer(l), doc::list_key(l)?, doc::list_noun(l)))) {
        if let Some(list) = d.base.pointer(&ptr).and_then(Value::as_array)
            && let Err(e) = keyed::keys_of(list, field)
        {
            out.push(format!(
                "The original {noun} list has a {noun} with a repeated or missing '{field}' ({e}): the engine keeps those original entries as they are and merges the rest by key, but which entry a repeated name would change is not certain, so the editor refuses keyed edits of this list (PROVISIONAL, to loosen)."
            ));
        }
    }
    out
}

// ---- list entries on an extending mission ----

fn whole(project: &Project, rel: &str) -> bool {
    project.doc(rel).is_some_and(|d| d.kind == DocKind::Replaced || d.parent.is_none())
}

/// Whether `list` of mission `id` can take an added or a deleted entry. A mission that is whole in the mod (a new one) always can
/// (`Ok(None)`). One that extends another can when the list merges by key ([`keyed`]: `ships` by `id`, `rules` by `name`, `points`
/// and `tasks` by `Name`, PROVISIONAL, held to the engine by `tests/keyed_engine.rs`) and every entry below has a unique key; the key field is
/// returned and an added entry must carry it. Otherwise the error says why (`environment.nebulae`, `environment.animals`,
/// `map_text`, `players`, `alliances` are not keyed by the engine: a change restates the whole list, which the form says,
/// docs/phase5.md requirement 2).
pub fn check_add_delete(project: &mut Project, id: &str, list: MissionList) -> Result<Option<String>, String> {
    let rel = rules_rel(project, id)?;
    check_add_delete_in(project, &rel, list)
}

/// [`check_add_delete`] for the rules document `rel` (a `mission.json` or a `script.json`), named directly: the Maps tab's Skirmish
/// section edits a map's `script.json` whatever else the folder has.
pub fn check_add_delete_in(project: &mut Project, rel: &str, list: MissionList) -> Result<Option<String>, String> {
    let rel = rel.to_string();
    project.open_doc(&rel)?;
    if whole(project, &rel) {
        return Ok(None);
    }
    let d = project.doc(&rel).expect("opened");
    let ptr = doc::list_pointer(list);
    keyed::can_add_delete(&keyed::EngineRule, &rel, d.own.get("merge"), &ptr, d.base.pointer(&ptr))?;
    Ok(keyed::key_field(&keyed::EngineRule, &rel, d.own.get("merge"), &ptr))
}

/// Whether a key of an object table (`groups`, `volumes`, `paths`, `point_sets`, `speech`...) can be removed from the document `rel`:
/// only in a file that is whole. A file that extends another has no way to say "remove this key" (docs/phase5.md P1), so a key can
/// be added and changed there, not removed.
pub fn check_remove_key(project: &Project, rel: &str) -> Result<(), String> {
    if whole(project, rel) { Ok(()) } else { Err(format!("{rel} extends another file, which has no way to remove a key: set it to something else, or leave it")) }
}

fn entry_label(prefix: &str, list: MissionList, entry: &Value, index: usize) -> String {
    let key = doc::list_key(list).and_then(|k| keyed::key_text(entry.get(k)));
    let noun = doc::list_noun(list);
    match key {
        Some(k) => format!("{prefix} {noun} {}", k.trim_matches('"')),
        None => format!("{prefix} {noun} #{index}"),
    }
}

/// Adds `entry` to the end of `list` of mission `id` as one undo step and returns its index. Refused on an extending mission unless
/// the list merges by key ([`check_add_delete`]), and for a keyed list when the entry has no key or the list has it already.
pub fn add_entry(project: &mut Project, id: &str, list: MissionList, entry: Value) -> Result<usize, String> {
    let rel = rules_rel(project, id)?;
    let field = check_add_delete(project, id, list)?;
    let mission = &project.doc(&rel).expect("opened").edited;
    let entries = doc::list_entries(mission, list);
    let name = doc::list_path(list).join("/");
    if let Some(field) = field {
        let key = keyed::key_text(entry.get(&field)).ok_or_else(|| format!("an entry of {name} in a mission that extends another needs a '{field}' to be told apart"))?;
        if entries.iter().any(|e| keyed::key_text(e.get(&field)).as_deref() == Some(key.as_str())) {
            return Err(format!("{name} already has an entry with '{field}' {key}"));
        }
    }
    let at = entries.len();
    let label = entry_label("Add", list, &entry, at);
    let ptr = doc::list_pointer(list);
    let edit = if mission.pointer(&ptr).is_some_and(Value::is_array) { Edit::set(format!("{ptr}/{at}"), entry) } else { Edit::set(ptr, Value::Array(vec![entry])) };
    project.do_step(&rel, &label, vec![edit])?;
    Ok(at)
}

/// Deletes entry `index` of `list` of mission `id` as one undo step and returns it. Refused on an extending mission unless the list
/// merges by key ([`check_add_delete`]).
pub fn delete_entry(project: &mut Project, id: &str, list: MissionList, index: usize) -> Result<Value, String> {
    let rel = rules_rel(project, id)?;
    check_add_delete(project, id, list)?;
    let mission = &project.doc(&rel).expect("opened").edited;
    let entry = doc::list_entries(mission, list).get(index).cloned().ok_or_else(|| format!("{rel}: no entry {index} in {}", doc::list_path(list).join("/")))?;
    let label = entry_label("Delete", list, &entry, index);
    project.do_step(&rel, &label, vec![Edit::remove(format!("{}/{index}", doc::list_pointer(list)))])?;
    Ok(entry)
}
