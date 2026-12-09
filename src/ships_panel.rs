//! The "Ships & bases" tab: the list of ship classes (ships, bases, islands, asteroids, wrecks) of the import and the mod, the schema form of one ship (`ship.json`), new ships (extending
//! one, or from the player's own GLB), the comparison table, and the link to the 3D view (the view's edits go through the project's
//! undo stack, and the view follows undo and redo). The rules are the engine's: this module only lists, opens and edits documents.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use bevy::prelude::{ResMut, Resource};
use bevy_egui::egui;
use openprocyon::authoring::{ClassRole, ModEntry, SceneryKind, read_merged};
use openprocyon::data::derive;
use serde_json::{Value, json};

use crate::compare;
use crate::edit::escape;
use crate::project::{Doc, DocKind, Project};
use crate::project_panel::{self, Focus};
use crate::ship_view::{Loaded, ShipView};

/// Where a ship stands against the import and the mod.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShipStatus {
    /// Only in the import; the mod does not touch it.
    Retail,
    /// The mod has a `ship.json` that extends a ship.
    Extends,
    /// The mod's `ship.json` replaces the retail one whole.
    Overrides,
    /// A ship of the mod the import does not have.
    Added,
    /// Not written yet anywhere: a document started in this session.
    New,
}

impl ShipStatus {
    /// The word shown beside the ship, in the layer words every list uses (original, changed, added); "replaced" for a file that
    /// replaces the original ship whole rather than changing it.
    pub fn label(self) -> &'static str {
        match self {
            ShipStatus::Retail => "original",
            ShipStatus::Extends => "changed",
            ShipStatus::Overrides => "replaced",
            ShipStatus::Added | ShipStatus::New => "added",
        }
    }
}

/// One line of the ship list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShipRow {
    pub id: String,
    pub status: ShipStatus,
    /// The ship's document has edits not saved.
    pub unsaved: bool,
}

/// `ships/<id>/ship.json`.
pub fn ship_rel(id: &str) -> String {
    format!("ships/{id}/ship.json")
}

/// The ship id of a path `ships/<id>/ship.json`.
pub fn ship_id_of(rel: &str) -> Option<&str> {
    let rest = rel.strip_prefix("ships/")?.strip_suffix("/ship.json")?;
    (!rest.is_empty() && !rest.contains('/')).then_some(rest)
}

/// The kinds of ship class the tab lists apart, in the list's order: ships, then the classes of scenery objects (bases, islands,
/// asteroids, wrecks, and other scenery: a class of kind "other" the loader draws with a scenery model), as the engine's
/// `authoring::class_role` tells them (the class's `kind`, else the class it extends, else its name, PROVISIONAL as the engine marks
/// it; then the model it is drawn with).
pub const CLASS_ROLES: [ClassRole; 6] = [
    ClassRole::Ship,
    ClassRole::Scenery(SceneryKind::Base),
    ClassRole::Scenery(SceneryKind::Island),
    ClassRole::Scenery(SceneryKind::Asteroid),
    ClassRole::Scenery(SceneryKind::Wreck),
    ClassRole::Scenery(SceneryKind::Other),
];

/// The word for the classes of `role` in the list's kind switch.
pub fn role_word(role: ClassRole) -> &'static str {
    match role {
        ClassRole::Ship => "Ships",
        ClassRole::Scenery(SceneryKind::Base) => "Bases",
        ClassRole::Scenery(SceneryKind::Island) => "Islands",
        ClassRole::Scenery(SceneryKind::Asteroid) => "Asteroids",
        ClassRole::Scenery(SceneryKind::Wreck) => "Wrecks",
        ClassRole::Scenery(SceneryKind::Other) => "Other scenery",
    }
}

/// What each ship class is ([`CLASS_ROLES`]), by id.
pub type Roles = std::rc::Rc<std::collections::HashMap<String, ClassRole>>;

/// The role of `id` in `roles`; a class not in it (made since) is a ship until the roles are asked again.
pub fn role_of(roles: &Roles, id: &str) -> ClassRole {
    roles.get(id).copied().unwrap_or(ClassRole::Ship)
}

/// The engine's `authoring::class_role` of each class of the open project, for its merged `ship.json` (the open document, saved or
/// not, else the overlay's file). Memoised by the project's cache key ([`crate::memo`]): asked once per change, not per frame.
pub fn project_class_roles(project: &Project) -> Roles {
    thread_local! {
        static MEMO: crate::memo::Memo<crate::project::CacheKey, Roles> = Default::default();
    }
    MEMO.with(|m| {
        m.get(project.cache_key(), || {
            std::rc::Rc::new(
                project_ship_ids(project).into_iter().map(|id| (id.clone(), openprocyon::authoring::class_role(&project.root, &id, &project.view(&ship_rel(&id))))).collect(),
            )
        })
    })
}

/// [`project_class_roles`] of the player's import (no mod open), memoised as [`import_ship_ids`].
pub fn import_class_roles(import: &Path) -> Roles {
    thread_local! {
        static MEMO: crate::memo::Memo<(PathBuf, Option<std::time::SystemTime>), Roles> = Default::default();
    }
    MEMO.with(|m| {
        m.get((import.to_path_buf(), mtime(&import.join("ships"))), || {
            let role = |id: &str| openprocyon::authoring::class_role(import, id, &read_merged(import, &ship_rel(id)).unwrap_or(Value::Null));
            std::rc::Rc::new(list_ship_ids(import).into_iter().map(|id| (id.clone(), role(&id))).collect())
        })
    })
}

/// Whether the class `id` of the project is a ship (sails, is placed as a ship), not the class of a scenery object (a base, an
/// island, an asteroid, a wreck, other scenery), which a map places through the scenery browser.
pub fn is_ship_class(project: &Project, id: &str) -> bool {
    role_of(&project_class_roles(project), id) == ClassRole::Ship
}

/// The kinds the list can show and how many of `rows` each has (`roles`: [`project_class_roles`]): ships always, another kind when
/// it has a class.
pub fn kind_counts(rows: &[ShipRow], roles: &Roles) -> Vec<(ClassRole, usize)> {
    CLASS_ROLES.iter().map(|k| (*k, rows.iter().filter(|r| role_of(roles, &r.id) == *k).count())).filter(|(k, n)| *n > 0 || *k == ClassRole::Ship).collect()
}

/// The kind the list shows when `wanted` was picked and `kinds` ([`kind_counts`]) are there: `wanted`, or ships when it has no class
/// left (its last one deleted, another mod opened), so the list is not left empty with its switch hidden.
pub fn shown_kind(kinds: &[(ClassRole, usize)], wanted: ClassRole) -> ClassRole {
    if kinds.iter().any(|(k, _)| *k == wanted) { wanted } else { ClassRole::Ship }
}

/// Every ship id with a `ships/<id>/ship.json` below `root`, sorted: the engine's `authoring::ship_classes` (the loader's own list).
pub fn list_ship_ids(root: &Path) -> Vec<String> {
    openprocyon::authoring::ship_classes(root)
}

/// Every ship id of the open project ([`Project::ship_ids`]): [`list_ship_ids`] of the overlay and of the mod folder (a ship the
/// mod gained since the overlay was built is listed too), and the classes started in this session and not saved yet (a duplicate,
/// a new ship), so their role is known at once (#77); sorted, no repeats. Memoised by the project's cache key ([`crate::memo`]):
/// the tabs ask every frame, several times.
pub fn project_ship_ids(project: &crate::project::Project) -> Vec<String> {
    thread_local! {
        static MEMO: crate::memo::Memo<crate::project::CacheKey, Vec<String>> = Default::default();
    }
    MEMO.with(|m| m.get(project.cache_key(), || project.ship_ids()))
}

/// The ship classes the mod has ([`Project::own_ship_ids`]: its folder's, and those with unsaved edits, a class started in this
/// session included), memoised as [`project_ship_ids`].
pub fn mod_ship_ids(project: &crate::project::Project) -> Vec<String> {
    thread_local! {
        static MEMO: crate::memo::Memo<crate::project::CacheKey, Vec<String>> = Default::default();
    }
    MEMO.with(|m| m.get(project.cache_key(), || project.own_ship_ids()))
}

/// When `path` was last modified, if it can be read: part of the key of the import's caches, so that importing again is seen.
fn mtime(path: &Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// [`list_ship_ids`] of the player's import (no mod open), memoised by its path and the time its `ships` folder last changed (a new
/// import replaces the folder): the editor never writes the import.
pub fn import_ship_ids(import: &Path) -> Vec<String> {
    thread_local! {
        static MEMO: crate::memo::Memo<(PathBuf, Option<std::time::SystemTime>), Vec<String>> = Default::default();
    }
    MEMO.with(|m| m.get((import.to_path_buf(), mtime(&import.join("ships"))), || list_ship_ids(import)))
}

/// The files [`retail_file`] keeps, by import and relative path.
type RetailFiles = std::collections::HashMap<(PathBuf, String), (Option<std::time::SystemTime>, Result<std::rc::Rc<Value>, String>)>;

/// A file of the player's import as the engine reads it (`read_merged`), memoised by path and read again when the file's time
/// changes (a new import): the editor never writes the import, and with no mod open the tabs show it every frame.
pub fn retail_file(import: &Path, rel: &str) -> Result<std::rc::Rc<Value>, String> {
    thread_local! {
        static FILES: std::cell::RefCell<RetailFiles> = Default::default();
    }
    let stamp = mtime(&import.join(rel));
    FILES.with(|f| {
        let mut f = f.borrow_mut();
        if f.len() > 64 {
            f.clear();
        }
        let key = (import.to_path_buf(), rel.to_string());
        match f.get(&key) {
            Some((t, v)) if *t == stamp => v.clone(),
            _ => {
                let v = read_merged(import, rel).map(std::rc::Rc::new).map_err(|e| e.to_string());
                f.insert(key, (stamp, v.clone()));
                v
            }
        }
    })
}

/// The guns table, relative to the mod folder.
const GUNS_REL: &str = "data/weapons/guns.json";

/// The pointer shape of a gun mount's `gun` field.
const GUN_FIELD: &str = "/guns/*/gun";

/// The form's maps that have no "Add" row: a gun mount made in the form would lack its gun and arc, which the game refuses.
pub const ADD_ELSEWHERE: &[(&str, &str)] = &[("/guns", "Add gun mounts in the 3D ship view (\"Add gun\"): a mount is placed there complete, with its gun and firing arc.")];

/// The names in a guns table (its entries; keys that start with `$` are not guns).
pub fn gun_names(table: &Value) -> Vec<String> {
    table.as_object().map(|m| m.keys().filter(|k| !k.starts_with('$')).cloned().collect()).unwrap_or_default()
}

/// The rows of the ship list, sorted by id and filtered by `filter` (case-insensitive part of the id). `listing` is the ids found
/// in the overlay root (or the import alone), `entry` what the engine says the mod does, `unsaved` the relative paths of documents
/// with unsaved edits, `original` the ids your game has. A ship with only an unsaved document is `New`; an original ship with unsaved
/// edits is `Extends` already (its document is unsaved only while it differs from the original, so undoing every edit makes it
/// `Retail` again). A file that extends another ship under an id your game does not have is a ship only the mod has: `Added`.
pub fn ship_rows(listing: &[String], entry: Option<&ModEntry>, unsaved: &[String], original: &[String], filter: &str) -> Vec<ShipRow> {
    let mut ids: BTreeSet<String> = listing.iter().cloned().collect();
    ids.extend(unsaved.iter().filter_map(|r| ship_id_of(r)).map(str::to_string));
    let filter = filter.trim().to_lowercase();
    ids.into_iter()
        .filter(|id| filter.is_empty() || id.to_lowercase().contains(&filter))
        .map(|id| {
            let rel = ship_rel(&id);
            let has = |l: Option<&Vec<String>>| l.is_some_and(|l| l.contains(&rel));
            let status = if has(entry.map(|e| &e.added)) {
                ShipStatus::Added
            } else if has(entry.map(|e| &e.extends)) {
                if original.contains(&id) { ShipStatus::Extends } else { ShipStatus::Added }
            } else if has(entry.map(|e| &e.overrides)) {
                ShipStatus::Overrides
            } else if listing.contains(&id) && (original.contains(&id) || !unsaved.contains(&rel)) {
                if unsaved.contains(&rel) { ShipStatus::Extends } else { ShipStatus::Retail }
            } else {
                ShipStatus::New
            };
            ShipRow { unsaved: unsaved.contains(&rel), id, status }
        })
        .collect()
}

/// What a ship's document is, in words: a change to the original ship (saved as a diff), a ship based on another, a new ship, or a
/// replacement. The second string is the hover text: how the file is written, in the engine's words.
pub fn doc_note(doc: &Doc, id: &str) -> (String, String) {
    let file = ship_rel(id);
    match (doc.kind, doc.parent.as_deref()) {
        (DocKind::Extends, Some(p)) if p == id => {
            (format!("Changes the original ship {id}: only the changes are saved in the mod."), format!("{file}: an `extends` file over the original, with only the changes"))
        }
        (DocKind::Extends, Some(p)) => (format!("Based on {p}: only what differs from it is saved."), format!("{file}: extends {p}")),
        (DocKind::Extends, None) => ("A new ship of the mod.".into(), format!("{file}: a new file")),
        (DocKind::Replaced, _) => ("Replaces this ship's file whole.".into(), format!("{file}: replaces the file below")),
        (DocKind::Merged, _) => ("Changes this ship, value by value.".into(), format!("{file}: merged into the file below")),
    }
}

/// A ship id usable as a folder name (a path-safety check only; what the game accepts is the engine's rule).
pub fn check_new_id(id: &str) -> Result<(), String> {
    let ok = !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if ok { Ok(()) } else { Err(format!("'{id}': a ship id is letters, digits, '_' and '-'")) }
}

/// The id of the import's ship whose `model.glb` is byte for byte `bytes`, if any (a mod must not ship the game's own models).
pub fn retail_glb_match(bytes: &[u8], import: &Path) -> Option<String> {
    let ids = list_dirs(&import.join("ships"));
    let found = identical_file(bytes, ids.iter().map(|id| import.join("ships").join(id).join("model.glb")))?;
    found.parent().and_then(|d| d.file_name()).map(|n| n.to_string_lossy().into_owned())
}

/// The first of `files` whose content is byte for byte `bytes` (sizes are compared first); the game's own models are refused with it.
pub fn identical_file<P: AsRef<Path>>(bytes: &[u8], files: impl IntoIterator<Item = P>) -> Option<P> {
    files.into_iter().find(|p| std::fs::metadata(p).is_ok_and(|m| m.len() == bytes.len() as u64) && std::fs::read(p).is_ok_and(|b| b == bytes))
}

fn list_dirs(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir).map(|d| d.flatten().filter(|e| e.path().is_dir()).map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default()
}

/// The races the new-ship dialog offers for `race`: the `race` the engine's ship classes of each playable fleet type carry
/// (`authoring::Race::PLAYABLE`, `Race::class_name`), in the lobby's order.
pub fn new_ship_races() -> Vec<&'static str> {
    openprocyon::authoring::Race::PLAYABLE.into_iter().filter_map(openprocyon::authoring::Race::class_name).collect()
}

/// Why the new-ship dialog refuses to create a ship yet, if it does: no race picked, or one that is not of [`new_ship_races`].
pub fn new_ship_refusal(race: &str) -> Option<&'static str> {
    if race.trim().is_empty() {
        Some("Pick the ship's race first: it picks its crew, outfits, sails and trails.")
    } else if !new_ship_races().contains(&race.trim()) {
        Some("The race is not one the game knows: pick Navy, Pirate or Procyon.")
    } else {
        None
    }
}

/// Starts a ship from a GLB of the player's own: copies it to `<mod>/ships/<id>/model.glb` and opens a minimal `ship.json` document
/// (`race`, `points`, `skirmish`, every required field the schema gives a default: [`crate::form::model::with_required_defaults`],
/// and `core_hp` as the engine's loader fills it for this model: [`with_loader_core_hp`]) saved with the next
/// save, so the new ship passes the mod check as it is. Refused without a race, for a model identical to one of the import's, and
/// for a file that is no readable binary glTF.
pub fn new_ship_from_glb(project: &mut Project, id: &str, glb: &Path, race: &str) -> Result<(), String> {
    // not [`class_name_refusal`]: a ship of its own inherits nothing, so a table entry under its name is its own (one left by a
    // deleted ship of that name, say); a class or folder of that name is refused below
    check_new_id(id)?;
    if let Some(why) = new_ship_refusal(race) {
        return Err(why.into());
    }
    let bytes = std::fs::read(glb).map_err(|e| format!("{}: {e}", glb.display()))?;
    if derive::read(&bytes).is_none() {
        return Err(format!("{}: not a readable binary glTF", glb.display()));
    }
    if let Some(import) = &project.import
        && let Some(other) = retail_glb_match(&bytes, import)
    {
        return Err(format!("{}: identical to the game's own model of {other}; use your own model, or extend {other} instead", glb.display()));
    }
    let rel = ship_rel(id);
    if project.docs.iter().any(|d| d.rel == rel) || project.root.join(&rel).exists() || project.dir.join("ships").join(id).exists() {
        return Err(format!("{id}: a ship of that id exists already"));
    }
    // everything that can refuse the ship runs before the model is copied: a refusal leaves nothing in the mod to block a retry
    let schema = form_schema(project_panel::schema_named("ship.schema.json"));
    let initial = crate::form::model::with_required_defaults(&schema, json!({"race": race.trim(), "points": 0, "skirmish": false}));
    let initial = with_loader_core_hp(id, &bytes, "", initial)?;
    let dest = project.dir.join("ships").join(id).join("model.glb");
    let made = crate::project::guard::write(&dest, &bytes, project.import.as_deref())
        // the editor's own write: take the file into the layer list now, so the next poll does not announce it as an outside change
        .and_then(|()| project.rebuild())
        .and_then(|()| project.open_new_doc(&rel, None, initial).map(|_| ()));
    if made.is_err() {
        // a failure after the copy takes the copy back, so the id stays free for a retry
        let _ = crate::project::guard::remove_dir_all(&project.dir.join("ships").join(id), project.import.as_deref());
    }
    made
}

/// `ship` (a new ship's `ship.json`, its model `model`) with `core_hp`, if unset, as the engine's loader fills it in for this model:
/// the value `authoring::resolved_ship` gives, read from a scratch folder holding only this ship. The engine's number, not the editor's.
/// (The other required fields, the physics numbers, have schema defaults: [`crate::form::model::with_required_defaults`].)
/// `model_rel` is where the model lies in that folder: empty for the ship's own `ships/<id>/model.glb`, else (a base drawn with its
/// scenery model, whose `ship.json` names it as `scene`) the scenery model's path, which the engine then finds by its `scene`.
pub(crate) fn with_loader_core_hp(id: &str, model: &[u8], model_rel: &str, mut ship: Value) -> Result<Value, String> {
    if !crate::form::model::is_empty_value(ship.get("core_hp")) {
        return Ok(ship);
    }
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let dir = crate::overlay::scratch(&format!("new-ship-{}", N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    let _ = crate::project::guard::remove_dir_all(&dir, None);
    let folder = dir.join("ships").join(id);
    let model_at = if model_rel.is_empty() { folder.join("model.glb") } else { dir.join(model_rel) };
    let resolved = crate::project::guard::write(&model_at, model, None)
        .and_then(|()| crate::project::guard::write(&folder.join("ship.json"), ship.to_string(), None))
        // the error names the scratch folder, which the player never chose: show the path from it, `ships/<id>/...`
        .and_then(|()| {
            openprocyon::authoring::resolved_ship(&dir, id).map_err(|e| {
                let e = e.to_string().replace(&format!("{}{}", dir.display(), std::path::MAIN_SEPARATOR), "");
                format!("the game cannot load your model as a ship: {e}")
            })
        });
    let _ = crate::project::guard::remove_dir_all(&dir, None);
    ship["core_hp"] = json!(resolved.map_err(|e| format!("{id}: {e}"))?.core_hp.value);
    Ok(ship)
}

/// Starts a ship that extends `parent` (written at the next save), under an id [`class_name_refusal`] does not refuse. The "New
/// ship..." section's Create ends here, and so does the list's Duplicate (it opens that section with the original as the parent).
pub fn new_ship_extending(project: &mut Project, id: &str, parent: &str) -> Result<(), String> {
    if let Some(why) = class_name_refusal(project, id) {
        return Err(why);
    }
    let i = project.open_new_doc(&ship_rel(id), Some(parent), Value::Null)?;
    // Part of the creation, not an undo step.
    for (key, v) in parent_folder_keys(project, parent, &project.docs[i].edited) {
        project.docs[i].edited[key] = v;
    }
    Ok(())
}

/// Every name a new class cannot take: a class's ([`project_ship_ids`]), a `ships/<name>` folder's (with or without a ship.json, in
/// the mod, the overlay or the import), and a key of a per-class table (`authoring::class_tables`): that entry would outrank the one
/// a copy inherits through `extends`. Memoised by the project's cache key, as the name box asks every frame.
pub fn taken_class_names(project: &Project) -> std::rc::Rc<BTreeSet<String>> {
    thread_local! {
        static MEMO: crate::memo::Memo<crate::project::CacheKey, std::rc::Rc<BTreeSet<String>>> = Default::default();
    }
    MEMO.with(|m| {
        m.get(project.cache_key(), || {
            let mut taken: BTreeSet<String> = project_ship_ids(project).into_iter().collect();
            for t in openprocyon::authoring::class_tables() {
                taken.extend(project.view(t).as_object().into_iter().flat_map(|o| o.keys().cloned()));
            }
            for dir in [Some(&project.dir), Some(&project.root), project.import.as_ref()].into_iter().flatten() {
                taken.extend(std::fs::read_dir(dir.join("ships")).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()));
            }
            std::rc::Rc::new(taken)
        })
    })
}

/// Why a new class may not be called `id`, if it may not: no name, characters a folder name cannot have ([`check_new_id`]), or a
/// name already taken ([`taken_class_names`]). The "New ship..." name box shows it as it is typed.
pub fn class_name_refusal(project: &Project, id: &str) -> Option<String> {
    if id.is_empty() {
        return Some("Type the new class's id first.".into());
    }
    if let Err(e) = check_new_id(id) {
        return Some(e);
    }
    if taken_class_names(project).contains(id) {
        return Some(format!("'{id}' is taken: a class, a ships/ folder or an entry of a per-class table (collision, docks, ...) has that name"));
    }
    None
}

/// The name the list's Duplicate suggests for a copy of `from`: the first free `<from>_copy`, `<from>_copy2`, ...
/// ([`taken_class_names`]). The copy is what the original is in the game under any name: the engine resolves a class's kind and its
/// per-class table entries through `extends` (`authoring::class_kind`, `authoring::class_tables`).
pub fn copy_suggestion(project: &Project, from: &str) -> String {
    let taken = taken_class_names(project);
    crate::entity_list::copy_name(from, "_", &taken.iter().map(String::as_str).collect::<Vec<_>>())
}

// ---------------------------------------------------------------- deleting a ship of the mod

/// The hover text of a Delete control's absence on one of your game's ships (the header shows no Delete there).
pub const ORIGINAL_NOT_DELETED: &str = "This is one of your game's ships: use Revert to original to drop the mod's changes";

/// Whether your game has the ship `id` (an original ship: never deleted, its changes are reverted). With no import to ask, a mod
/// file that extends its own id changes one of your game's ships.
pub fn is_original_ship(project: &Project, id: &str) -> bool {
    match &project.import {
        Some(i) => i.join(ship_rel(id)).is_file(),
        None => std::fs::read(project.dir.join(ship_rel(id))).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).is_some_and(|f| f["extends"] == id),
    }
}

/// The ids of [`project_ship_ids`] that are [`is_original_ship`] and those that [`can_delete`], memoised as [`project_ship_ids`]:
/// the list asks for every row, every frame.
pub fn original_and_deletable(project: &Project) -> (BTreeSet<String>, BTreeSet<String>) {
    thread_local! {
        static MEMO: crate::memo::Memo<crate::project::CacheKey, (BTreeSet<String>, BTreeSet<String>)> = Default::default();
    }
    MEMO.with(|m| {
        m.get(project.cache_key(), || {
            let ids = project_ship_ids(project);
            let pick = |f: &dyn Fn(&str) -> bool| ids.iter().filter(|id| f(id)).cloned().collect();
            (pick(&|id| is_original_ship(project, id)), pick(&|id| can_delete(project, id)))
        })
    })
}

/// Whether the ship `id` can be deleted: a ship only the mod has, saved in its folder or started in this session; never one of
/// your game's.
pub fn can_delete(project: &Project, id: &str) -> bool {
    check_new_id(id).is_ok() && !is_original_ship(project, id) && (project.dir.join("ships").join(id).is_dir() || project.doc(&ship_rel(id)).is_some_and(|d| !d.edited.is_null()))
}

/// What else in the mod uses the ship `id`, one sentence each: the mod's other ships whose file is based on it (`extends`) or names
/// it as `model` / `geometry`, and the mod's missions that place it (`ships` of `mission.json`, by `type`). Unsaved documents count
/// as they are now. PROVISIONAL: only these places are looked in (a ship id named elsewhere, e.g. a script, is not found).
pub fn ship_dependants(project: &Project, id: &str) -> Vec<String> {
    let mut out = vec![];
    let mut others: BTreeSet<String> = mod_ship_ids(project).into_iter().collect();
    others.remove(id);
    let raw = |rel: &str| std::fs::read(project.dir.join(rel)).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).unwrap_or(Value::Null);
    // as the project sees it, else the mod's own file: one the overlay refused (a bad `extends`) still counts, so the check never
    // fails open
    let read = |rel: &str| Some(project.view(rel)).filter(|v| !v.is_null()).unwrap_or_else(|| raw(rel));
    for o in &others {
        let rel = ship_rel(o);
        // `extends` is the mod's own file's (the merged view has none)
        let extends = match project.doc(&rel) {
            Some(d) => d.parent.clone(),
            None => raw(&rel).get("extends").and_then(Value::as_str).map(str::to_string),
        };
        let file = read(&rel);
        let names = |k: &str| file.get(k).and_then(Value::as_str) == Some(id);
        let how: Vec<&str> = [(extends.as_deref() == Some(id), "is based on it"), (names("model"), "uses its model"), (names("geometry"), "uses its geometry")]
            .into_iter()
            .filter_map(|(yes, s)| yes.then_some(s))
            .collect();
        if !how.is_empty() {
            out.push(format!("Ship {o} {}", crate::delete::and_list(&how)));
        }
    }
    let mut missions: BTreeSet<String> = std::fs::read_dir(project.dir.join("maps"))
        .map(|rd| rd.flatten().filter(|e| e.path().join(crate::mission::doc::MISSION_FILE).is_file()).map(|e| e.file_name().to_string_lossy().into_owned()).collect())
        .unwrap_or_default();
    let mission_id = |rel: &str| rel.strip_prefix("maps/")?.strip_suffix(&format!("/{}", crate::mission::doc::MISSION_FILE)).filter(|m| !m.contains('/')).map(str::to_string);
    missions.extend(project.docs.iter().filter(|d| d.dirty || !d.own.is_null()).filter_map(|d| mission_id(&d.rel)));
    for m in missions {
        let rel = format!("maps/{m}/{}", crate::mission::doc::MISSION_FILE);
        let mission = read(&rel);
        let n = mission.get("ships").and_then(Value::as_array).map_or(0, |s| s.iter().filter(|s| s.get("type").and_then(Value::as_str) == Some(id)).count());
        if n > 0 {
            out.push(format!("Mission {m} places it ({n} ship{})", if n == 1 { "" } else { "s" }));
        }
    }
    out
}

/// The confirmation window's content for deleting the ship `id`: its folder's files, unsaved changes, and what uses it.
pub fn delete_confirm(project: &Project, id: &str) -> crate::delete::Confirm {
    let folder = format!("ships/{id}");
    let files = project.files_under(&folder);
    let mut notes = vec![];
    if !files.is_empty() && project.doc(&ship_rel(id)).is_some_and(|d| d.dirty) {
        notes.push("Its unsaved changes are dropped too.".to_string());
    }
    crate::delete::Confirm { title: format!("Delete ship {id}?"), folder, files, notes, dependants: ship_dependants(project, id) }
}

/// Deletes the ship `id` of the mod (its folder `ships/<id>` and its document, see [`Project::delete_own_folder`]); refused for one
/// of your game's ships. Returns the files removed (none for a ship never saved).
pub fn delete_ship(project: &mut Project, id: &str) -> Result<Vec<String>, String> {
    if !can_delete(project, id) {
        return Err(if is_original_ship(project, id) { ORIGINAL_NOT_DELETED.to_string() } else { format!("{id}: no ship of the mod to delete") });
    }
    project.delete_own_folder(&format!("ships/{id}"))
}

/// What the status line says after `id` was deleted with `files`.
pub fn deleted_status(id: &str, files: &[String]) -> String {
    match files.len() {
        0 => format!("Deleted the new ship {id} (it was never saved)."),
        n => format!("Deleted ship {id}: removed ships/{id} from the mod ({n} file{}).", if n == 1 { "" } else { "s" }),
    }
}

/// The entry to select once `id` is gone from `ids` (the list as it was shown): the one after it, else the one before, else none.
pub fn neighbour(ids: &[String], id: &str) -> Option<String> {
    let at = ids.iter().position(|i| i == id)?;
    ids.get(at + 1).or_else(|| at.checked_sub(1).and_then(|b| ids.get(b))).cloned()
}

/// After a delete: the 3D view lets go of the deleted ship if it shows it (it is emptied and unlinked).
pub fn release_view(st: &mut State, view: &mut ShipView, link: &mut Linked) {
    let Some(rel) = st.released.take() else { return };
    if link.rel.as_deref() == Some(rel.as_str()) || ship_id_of(&rel) == Some(view.ship_id.as_str()) {
        view.clear();
        *link = Linked::default();
    }
}

/// The `model` / `geometry` a ship based on `parent` names so it uses the parent's files: `extends` copies the parent's keys, not its
/// folder, and a ship that names none uses its own folder's (docs/data-format.md, "ship.json keys"). Leaves out a key the parent
/// (`parent_ship`, its merged file) names already, which is inherited, and a key whose file (`model.glb`, `geometry.json`) the
/// parent's folder does not have: the engine then draws the ship with the scenery model its inherited `scene` names, or builds the
/// geometry from the model, as it does the parent's.
pub(crate) fn parent_folder_keys(project: &Project, parent: &str, parent_ship: &Value) -> Vec<(&'static str, Value)> {
    let dirs = [Some(&project.dir), Some(&project.root), project.import.as_ref()];
    let has = |file: &str| dirs.into_iter().flatten().any(|d| d.join("ships").join(parent).join(file).is_file());
    [("model", "model.glb"), ("geometry", "geometry.json")].into_iter().filter(|(k, file)| !parent_ship[*k].is_string() && has(file)).map(|(k, _)| (k, json!(parent))).collect()
}

/// What is below a ship's document, as Revert and the form's Reset take it back to: its `base`, plus, for a ship based on another,
/// the parent's [`parent_folder_keys`], which the ship cannot do without.
fn below(project: &Project, doc: &Doc) -> Value {
    let mut base = doc.base.clone();
    if let (Some(parent), false, true) = (doc.parent.as_deref(), doc.is_retail_layer(), base.is_object()) {
        for (key, v) in parent_folder_keys(project, parent, &doc.base) {
            base[key] = v;
        }
    }
    base
}

// ---------------------------------------------------------------- the 3D link

/// Which project ship the 3D view shows, so its edits go to that document. Cleared by loading anything else into the view.
#[derive(Resource, Default, Debug)]
pub struct Linked {
    pub rel: Option<String>,
    generation: u64,
}

/// The ship `id` of the project as the 3D view wants it: the document's merged `ship.json`, its hit layers as the engine builds the
/// class from them (`authoring::class_geometry`: its `geometry.json`, else its model's), and the models of [`class_models`]: the
/// model's points (its gun and engine nodes) are those of the model the engine derives them from, and the parts of the model the
/// class is drawn with that are no hit layer are the view's backdrop. For one of your game's bases (a `geometry.json` and a scenery
/// model, no `model.glb`) the layers are the geometry's, the scenery model's other parts (cranes, ...) the backdrop, and there are no
/// model points: its points are all in its `ship.json`.
pub fn loaded_from_project(project: &Project, id: &str) -> Result<Loaded, String> {
    let doc = project.doc(&ship_rel(id)).ok_or_else(|| format!("{id}: not open"))?;
    loaded_from(&[&project.root, &project.dir], id, &doc.edited)
}

/// [`loaded_from_project`] for the class `id` whose merged `ship.json` is `ship`, its files looked up in `roots` in turn. When the
/// engine cannot build the layers in any root from a model alone (no geometry and no readable points model: the game would not load
/// the class), the view falls back to the drawn model's parts as layers, so there is still something to look at. A geometry the
/// class has (its `geometry` names one, or its folder holds a `geometry.json`) that the engine cannot read is the engine's error.
fn loaded_from(roots: &[&Path], id: &str, ship: &Value) -> Result<Loaded, String> {
    let read = |p: &PathBuf| -> Result<derive::Facts, String> {
        let bytes = std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
        derive::read(&bytes).ok_or_else(|| format!("{}: not a readable binary glTF", p.display()))
    };
    let (drawn, points) = model_files(roots, id, ship);
    let same = points.is_some() && points == drawn;
    let drawn_facts = drawn.as_ref().map(read).transpose()?;
    let point_facts = if same { None } else { points.as_ref().map(read).transpose()? };
    let (model_layers, model_points) = match (drawn_facts, point_facts) {
        (Some(d), _) if same => (Some(d.layers), d.points),
        (Some(d), p) => (Some(d.layers), p.map(|f| f.points).unwrap_or_default()),
        (None, Some(p)) => (Some(p.layers), p.points),
        (None, None) => (None, vec![]),
    };
    let mut engine = Err(String::new());
    for r in roots {
        engine = openprocyon::authoring::class_geometry(r, id, ship);
        if engine.is_ok() {
            break;
        }
    }
    let has_geometry = ship.get("geometry").is_some_and(|g| !g.is_null()) || roots.iter().any(|r| r.join(format!("ships/{id}/geometry.json")).is_file());
    let engine = match engine {
        Err(e) if has_geometry => return Err(format!("{id}: {e}")),
        e => e.ok(),
    };
    let (facts, backdrop) = match (engine, model_layers) {
        (Some(g), drawn) => {
            let backdrop = drawn.unwrap_or_default().into_iter().filter(|m| !g.layers.iter().any(|l| l.name == m.name)).collect();
            (Some(derive::Facts { layers: g.layers, points: model_points }), backdrop)
        }
        (None, Some(layers)) => (Some(derive::Facts { layers, points: model_points }), vec![]),
        (None, None) => (None, vec![]),
    };
    Ok(Loaded { ship_id: id.to_string(), ship: ship.clone(), glb: drawn.or(points), facts, backdrop })
}

/// The model files of the ship class `id` whose merged `ship.json` is `ship` (saved or not), as the engine decides them
/// (`authoring::class_models`): the one it is drawn with (its own `ships/<model or id>/model.glb`, else the scenery model its `scene`
/// names) and the one its section layers and hardpoints are derived from (the drawn one for a base with no geometry of its own, else
/// its own `model.glb`). `None` for a file that is missing (the points model of your game's bases, whose points come from their
/// `geometry.json` and `ship.json`). Looked up in the overlay, then in the mod folder, for a model put there since the overlay was
/// last built.
pub fn class_models(project: &Project, id: &str, ship: &Value) -> (Option<PathBuf>, Option<PathBuf>) {
    model_files(&[&project.root, &project.dir], id, ship)
}

/// [`class_models`] looked up in `roots` in turn. The engine decides the points model by whether the class has a geometry of its
/// own in that root; one root having it (the game's base in the overlay) decides it for all, so a mod folder that holds only a copy of
/// the scenery model (and not the game's `geometry.json`) does not give points the game never takes.
fn model_files(roots: &[&Path], id: &str, ship: &Value) -> (Option<PathBuf>, Option<PathBuf>) {
    let decided: Vec<(&Path, openprocyon::authoring::ClassModels)> = roots.iter().map(|d| (*d, openprocyon::authoring::class_models(d, id, ship))).collect();
    let geometry_points = decided.iter().find(|(_, m)| m.points != m.drawn).map(|(_, m)| m.points.clone());
    let existing = |d: &Path, rel: &str| Some(d.join(rel)).filter(|p| p.is_file());
    let drawn = decided.iter().find_map(|(d, m)| existing(d, &m.drawn));
    let points = decided.iter().find_map(|(d, m)| existing(d, geometry_points.as_deref().unwrap_or(&m.points)));
    (drawn, points)
}

/// The model file the class `id` (`ship`, merged) is drawn with ([`class_models`]).
pub fn class_model(project: &Project, id: &str, ship: &Value) -> Option<PathBuf> {
    class_models(project, id, ship).0
}

/// Where the project's ship `id` comes from, for the 3D tab's status line: a ship only the mod has ("the mod's own ship"), a retail
/// ship the mod leaves alone ("original, from your game"), or a retail ship the mod's file changes ("original, changed by the mod").
pub fn ship_origin(project: &Project, id: &str) -> &'static str {
    let rel = ship_rel(id);
    let retail = project.doc(&rel).is_some_and(|d| !d.base.is_null());
    let mod_file = project.dir.join(&rel).is_file() || project.doc(&rel).is_some_and(|d| d.dirty);
    match (retail, mod_file) {
        (false, _) => "the mod's own ship",
        (true, false) => "original, from your game",
        (true, true) => "original, changed by the mod",
    }
}

/// The boarding table: the boarding points of the types it lists.
const BOARDING_REL: &str = "data/boarding.json";

/// Fills the 3D view with the project's ship `id` and links the two.
pub fn show_in_3d(project: &Project, id: &str, view: &mut ShipView, link: &mut Linked) -> Result<(), String> {
    let loaded = loaded_from_project(project, id)?;
    view.status = format!("{id} {} ({})", ship_origin(project, id), crate::ship_view::layers_summary(loaded.facts.as_ref(), &loaded.backdrop));
    // the engine takes the boarding points of a type its boarding table lists from the table, not from `boarding` (check_mod warns)
    if !project.view(BOARDING_REL)[id].is_null() {
        view.status.push_str(&format!(". {BOARDING_REL} lists {id}: the game takes its boarding points from there, so its `boarding` list is ignored"));
    }
    view.set(loaded);
    view.base = project.doc(&ship_rel(id)).map_or(Value::Null, |d| d.base.clone());
    view.guns_from = None;
    refresh_guns(project, view);
    *link = Linked { rel: Some(ship_rel(id)), generation: view.generation };
    Ok(())
}

/// The guns table as the project sees it now ([`Project::table`]: the open document with its unsaved edits, else the overlay's
/// file), each gun's `extends` resolved as the game reads it, so a gun based on another has that gun's model (`visual`) and Mount
/// Type (#78). Memoised by the project's cache key ([`crate::memo`]): the Ships form asks every frame.
pub fn project_guns(project: &Project) -> std::rc::Rc<Value> {
    thread_local! {
        static MEMO: crate::memo::Memo<crate::project::CacheKey, std::rc::Rc<Value>> = Default::default();
    }
    MEMO.with(|m| m.get(project.cache_key(), || std::rc::Rc::new(project.table(GUNS_REL))))
}

/// Gives the 3D view the guns table as the project sees it, resolved ([`project_guns`]), and the overlay as the root of the gun
/// models; read again only when the project changed.
fn refresh_guns(project: &Project, view: &mut ShipView) {
    let key = project.cache_key();
    if view.guns_from.as_ref() == Some(&key) {
        return;
    }
    view.set_guns((*project_guns(project)).clone(), Some(&project.root));
    // your game's guns, resolved alike, so the picker can tell the mod's own guns and changed ones
    let base = match project.doc(GUNS_REL) {
        Some(d) => d.base.clone(),
        None => project.import.as_deref().and_then(|i| read_merged(i, GUNS_REL).ok()).unwrap_or(Value::Null),
    };
    view.guns_base = crate::project::read::resolved(&base);
    view.guns_from = Some(key);
}

/// Fills the 3D view with ship `id`: from the open project (the mod's ship, or the import's as the mod sees it; the view is linked
/// to the document) or, with no project, from the import's `ships/<id>` folder. Opening a ship for viewing changes nothing.
pub fn load_by_id(project: Option<&mut Project>, import: Option<&Path>, id: &str, view: &mut ShipView, link: &mut Linked) -> Result<(), String> {
    match project {
        Some(p) => {
            let rel = ship_rel(id);
            if !p.dir.join(&rel).is_file() && !p.root.join(&rel).is_file() && !p.doc(&rel).is_some_and(|d| !d.edited.is_null()) {
                return Err(format!("no ship '{id}' in the open mod or the import"));
            }
            p.open_doc(&rel).map_err(|e| format!("ship '{id}': {e}"))?;
            show_in_3d(p, id, view, link)
        }
        None => {
            let import = import.filter(|i| i.join(ship_rel(id)).is_file()).ok_or_else(|| format!("no ship '{id}' in the import (open a mod to look in it too)"))?;
            let ship = read_merged(import, &ship_rel(id)).map_err(|e| e.to_string())?;
            let loaded = loaded_from(&[import], id, &ship)?;
            let import = Some(import);
            view.status = format!("{id} from your game ({})", crate::ship_view::layers_summary(loaded.facts.as_ref(), &loaded.backdrop));
            view.set(loaded);
            let guns = import.and_then(|i| retail_file(i, GUNS_REL).ok()).map_or(Value::Null, |g| crate::project::read::resolved(&g));
            view.guns_base = guns.clone();
            view.set_guns(guns, import);
            view.guns_from = None;
            *link = Linked::default();
            Ok(())
        }
    }
}

/// Moves what the 3D view did into the undo stack (one step per user action, labelled "Move <point>") and makes the view's ship
/// equal the document again, so undo and redo show in the view. Does nothing when the view is not linked to a project ship.
/// Returns a message when an edit failed (the view is then reset to the document).
pub fn sync_view(project: &mut Project, view: &mut ShipView, link: &Linked) -> Option<String> {
    let rel = link.rel.as_deref()?;
    if link.generation != view.generation || ship_id_of(rel) != Some(view.ship_id.as_str()) {
        return None;
    }
    let mut error = None;
    for step in std::mem::take(&mut view.pending) {
        if let Err(e) = project.apply_form(rel, &step.label, step.edits, step.typing) {
            error = Some(e);
            break;
        }
    }
    // the Weapons tab may have changed a gun's models or Mount Type
    refresh_guns(project, view);
    if let Some(doc) = project.doc(rel)
        && doc.edited != view.ship
    {
        view.ship = doc.edited.clone();
        // Undo or redo changed the ship under the view: what the status says happened (a move, an add) no longer holds.
        view.status = "Ship changed by undo or redo".into();
    }
    error
}

/// The Bevy system running [`sync_view`] every frame.
pub fn sync_system(mut ps: ResMut<project_panel::State>, mut view: ResMut<ShipView>, link: bevy::prelude::Res<Linked>) {
    if link.rel.is_none() {
        return;
    }
    let Some(project) = &mut ps.project else { return };
    if let Some(e) = sync_view(project, &mut view, &link) {
        view.status = e;
    }
}

// ---------------------------------------------------------------- the tab

/// The tab's own state.
#[derive(Resource, Default)]
pub struct State {
    pub selected: Option<String>,
    filter: String,
    new_id: String,
    new_parent: String,
    /// The list's Duplicate filled "New ship..." this frame: the section opens and its id box takes the focus.
    open_new: bool,
    /// The section was opened by Duplicate: it is headed "Copy of <new_parent>", with the original fixed and without the rows of a
    /// ship from your own model, until Create or until it is closed.
    copying: bool,
    /// The race of a ship made from your own model (one of [`new_ship_races`]); empty until picked.
    new_race: String,
    /// "New base...": the name and race typed.
    new_base: crate::new_base::Form,
    /// The height "New ship..." and "New base..." took under the list last frame: the list leaves them that room.
    below_list: f32,
    /// The last action's message; the editor moves it to the window's status line.
    pub status: String,
    compare_with: String,
    focus: Option<String>,
    schema: Option<Value>,
    /// Edit the mounts of fixed guns in the form too (off: listed read-only above it, [`crate::ship_view::guns`]).
    pub edit_fixed: bool,
    /// Which kind of class the list shows ([`CLASS_ROLES`]); `None`: the selected class's kind (ships with none selected).
    pub kind: Option<ClassRole>,
    /// The selected class and its role when the list was last drawn ([`State::follow_role`]).
    seen_role: Option<(String, ClassRole)>,
    /// The ship being asked about in the delete window, and what the window shows.
    pub confirm: Option<(String, crate::delete::Confirm)>,
    /// The document of a ship just deleted: the 3D view lets go of it ([`release_view`], called by the editor).
    pub released: Option<String>,
    /// The "Name in game" box while it is typed in: the ship and the text, written when the box is left ([`crate::ship_name::set`]).
    name_edit: Option<(String, String)>,
}

impl State {
    /// Selects the class `id`, and shows its kind in the list (the tab looks the kind up when it next draws).
    pub fn select(&mut self, id: &str) {
        self.kind = None;
        self.selected = Some(id.to_string());
    }

    /// Shows the kind of the selected class when an edit changed it (a `scene` that leaves it without a hull model of its own makes
    /// it scenery), so that the class does not drop out of the list while its form stays open.
    pub fn follow_role(&mut self, roles: &Roles) {
        let now = self.selected.as_deref().map(|s| (s.to_string(), role_of(roles, s)));
        if let (Some((id, role)), Some((seen, was))) = (&now, &self.seen_role)
            && id == seen
            && role != was
        {
            self.kind = Some(*role);
        }
        self.seen_role = now;
    }

    /// The list's Duplicate of `from`: fills "New ship..." with `from` as the class it is based on and a free name
    /// ([`copy_suggestion`]), and opens it. Nothing is made until Create ([`new_ship_extending`]).
    pub fn duplicate(&mut self, project: &Project, from: &str) {
        self.new_id = copy_suggestion(project, from);
        self.new_parent = from.to_string();
        self.open_new = true;
        self.copying = true;
        self.status = format!("Name the copy of {from} below, then Create.");
    }

    /// Ends what Duplicate started (Create, the section closed, another mod): "New ship..." starts empty again.
    fn end_copy(&mut self) {
        (self.copying, self.open_new) = (false, false);
        self.new_id.clear();
        self.new_parent.clear();
    }

    /// The kind of class the list shows.
    pub fn kind(&self) -> ClassRole {
        self.kind.unwrap_or(ClassRole::Ship)
    }

    /// Forgets the selected ship (another mod was opened: its form is not the new mod's).
    pub fn forget(&mut self) {
        self.selected = None;
        self.focus = None;
        self.status.clear();
        self.compare_with.clear();
        self.confirm = None;
        self.name_edit = None;
        self.end_copy();
    }

    /// A click in the problems list: selects the ship and focuses the field. Returns whether the file is a ship's.
    pub fn take_focus(&mut self, focus: &Focus) -> bool {
        let Some(id) = ship_id_of(&focus.rel) else { return false };
        self.select(id);
        self.focus = Some(focus.pointer.clone());
        true
    }
}

/// The height left for a list drawn at the cursor of `ui`.
pub fn remaining_height(ui: &egui::Ui) -> f32 {
    (ui.clip_rect().bottom() - ui.cursor().top()).max(0.0)
}

/// Draws the Ships tab's form view (the "3D view" switch above it is the caller's).
pub fn tab(ui: &mut egui::Ui, st: &mut State, ps: &mut project_panel::State, focus: &mut Focus, import: Option<&Path>) {
    ui.heading("Ships & bases");
    if ship_id_of(&focus.rel).is_some() && st.take_focus(focus) {
        *focus = Focus::default();
    }
    let schema = st.schema.get_or_insert_with(|| form_schema(project_panel::schema_named("ship.schema.json"))).clone();
    let (root, entry, unsaved): (Option<PathBuf>, Option<ModEntry>, Vec<String>) = match &ps.project {
        Some(p) => (Some(p.root.clone()), p.entry().cloned(), p.dirty_rels()),
        None => (import.map(Path::to_path_buf), None, vec![]),
    };
    let Some(root) = root else {
        ui.label("Your game is not imported yet: the Mod tab says how to import it.");
        return;
    };
    let listing = match &ps.project {
        Some(p) => project_ship_ids(p),
        None => import_ship_ids(&root),
    };
    let original: Vec<String> = match &ps.project {
        Some(p) => original_and_deletable(p).0.into_iter().collect(),
        None => listing.clone(),
    };
    let all_rows = ship_rows(&listing, entry.as_ref(), &unsaved, &original, "");
    let roles = match &ps.project {
        Some(p) => project_class_roles(p),
        None => import_class_roles(&root),
    };
    let kinds = kind_counts(&all_rows, &roles);
    st.follow_role(&roles);
    let wanted = st.kind.or_else(|| st.selected.as_deref().map(|s| role_of(&roles, s))).unwrap_or(ClassRole::Ship);
    st.kind = Some(shown_kind(&kinds, wanted));
    let rows: Vec<ShipRow> = all_rows.into_iter().filter(|r| role_of(&roles, &r.id) == st.kind()).collect();
    // The list on the left and the form on the right, each with its own scroll area at the height left in the window, so the form
    // starts at the top and uses the width.
    let height = (remaining_height(ui) - 8.0).max(300.0);
    let list_width = 260.0f32.min(ui.available_width() * 0.4);
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(egui::vec2(list_width, height), egui::Layout::top_down(egui::Align::Min), |ui| {
            list_column(ui, st, ps, &listing, &kinds, &rows, height);
        });
        ui.separator();
        let width = ui.available_width();
        ui.allocate_ui_with_layout(egui::vec2(width, height), egui::Layout::top_down(egui::Align::Min), |ui| {
            detail_column(ui, st, ps, &schema, &root, height);
        });
    });
    // the list as it is on screen, filter included: the next selection must be one the user sees
    let shown: Vec<String> = rows.into_iter().map(|r| r.id).filter(|id| crate::entity_list::passes(&st.filter, id)).collect();
    delete_window(ui.ctx(), st, ps, &shown);
}

/// Asks [`State::confirm`]'s question; on Delete deletes the ship, selects its neighbour in `shown` (the list as it was), lets the
/// 3D view go of it, says what was removed and checks the mod again (as after a save).
fn delete_window(ctx: &egui::Context, st: &mut State, ps: &mut project_panel::State, shown: &[String]) {
    let Some((id, confirm)) = &st.confirm else { return };
    let Some(answer) = crate::delete::window(ctx, confirm) else { return };
    let id = id.clone();
    st.confirm = None;
    if answer == crate::delete::Answer::Cancel {
        return;
    }
    let Some(p) = &mut ps.project else { return };
    match delete_ship(p, &id) {
        Ok(files) => {
            if st.selected.as_deref() == Some(id.as_str()) {
                st.selected = neighbour(shown, &id);
                st.focus = None;
            }
            st.released = Some(ship_rel(&id));
            st.status = deleted_status(&id, &files);
            ps.check();
        }
        Err(e) => st.status = e,
    }
}

/// The left column of the tab: filter, the ship list, and "New ship..." and "New base..." in their own scroll area under it (its
/// messages go to the window's status line).
fn list_column(ui: &mut egui::Ui, st: &mut State, ps: &mut project_panel::State, listing: &[String], kinds: &[(ClassRole, usize)], rows: &[ShipRow], height: f32) {
    let top = ui.cursor().top();
    if ps.project.is_none() {
        ui.weak("No mod open: the game's own ships, read-only.");
    }
    // ships, and the classes of scenery objects apart (bases, islands, ...: placed on a map through the scenery browser)
    if kinds.len() > 1 {
        ui.horizontal_wrapped(|ui| {
            for (k, n) in kinds {
                if ui.selectable_label(st.kind() == *k, format!("{} ({n})", role_word(*k))).clicked() {
                    st.kind = Some(*k);
                }
            }
        });
    }
    let deletable = ps.project.as_ref().map(|p| original_and_deletable(p).1).unwrap_or_default();
    let list: Vec<crate::entity_list::Row> =
        rows.iter().map(|r| crate::entity_list::Row { id: &r.id, tag: r.status.label(), unsaved: r.unsaved, deletable: deletable.contains(&r.id) }).collect();
    let menu = crate::entity_list::Menu {
        duplicate: ps.project.is_some().then_some(
            "A new class based on this one (it extends it: only what you change is saved): opens \"Copy of ...\" below with a free name to change, and Create makes it. It is what this one is in the game (base, asteroid, armed, ...) and shares its entries in the per-type tables (collision, docks, ...) until you give it its own",
        ),
        delete: Some("Delete ship..."),
    };
    // the filter box above the list (40 px: entity_list's filter row and gaps), and the sections below it at their last height:
    // an opened section pushes the list up (one frame late, while it opens)
    let list_height = (height - (ui.cursor().top() - top) - 40.0 - st.below_list).max(120.0);
    match crate::entity_list::show(ui, "ship-list", &list, &mut st.filter, st.selected.as_deref(), list_height, menu) {
        Some(crate::entity_list::Act::Select(id)) => {
            st.selected = Some(id);
            st.focus = None;
        }
        Some(crate::entity_list::Act::Duplicate(from)) => {
            if let Some(p) = &ps.project {
                st.duplicate(p, &from);
            }
        }
        Some(crate::entity_list::Act::Delete(id)) => {
            if let Some(p) = &ps.project {
                st.confirm = Some((id.clone(), delete_confirm(p, &id)));
            }
        }
        None => {}
    }
    // the sections scroll on their own when even the shortest list leaves them too little room
    let room = (height - (ui.cursor().top() - top)).max(0.0);
    let shown = egui::ScrollArea::vertical().id_salt("ship-new-sections").max_height(room).auto_shrink([false, true]).show(ui, |ui| {
        if ps.project.is_some() {
            new_ship_ui(ui, st, ps, listing);
        }
        if let Some(p) = &mut ps.project {
            match crate::new_base::ui(ui, &mut st.new_base, p) {
                Some(Ok(id)) => {
                    st.status =
                        format!("Made the base {id}: add its guns and boarding points in the 3D view, its dock points in the Maps tab's 3D view (\"Scenery points\"), and save.");
                    st.select(&id);
                    st.focus = None;
                }
                Some(Err(e)) => st.status = e,
                None => {}
            }
        }
    });
    let below = shown.content_size.y + ui.spacing().item_spacing.y;
    if (below - st.below_list).abs() > 0.5 {
        st.below_list = below;
        ui.ctx().request_repaint();
    }
}

/// The right column: the selected ship's form in its own scroll area.
fn detail_column(ui: &mut egui::Ui, st: &mut State, ps: &mut project_panel::State, schema: &Value, root: &Path, height: f32) {
    let Some(id) = st.selected.clone() else {
        ui.label("Select a ship.");
        return;
    };
    let rel = ship_rel(&id);
    let scroll = |salt: &str| egui::ScrollArea::vertical().id_salt(salt.to_string()).max_height(height).auto_shrink([false, false]);
    let Some(project) = &mut ps.project else {
        match retail_file(root, &rel) {
            Ok(v) => {
                let v = &*v;
                let guns = gun_names(retail_file(root, GUNS_REL).as_deref().unwrap_or(&Value::Null));
                project_panel::read_only_bar(ui, ps, "the game's own ship");
                scroll("ship-detail-retail").show(ui, |ui| {
                    ui.strong(&id);
                    // no mod: the retail file is both the base and what is shown, so every field reads "inherited"
                    let choices = [crate::form::Choice { pattern: GUN_FIELD, options: &guns }];
                    let ctx = crate::form::FormCtx {
                        base: Some(v),
                        findings: &[],
                        focus: None,
                        hidden: &[],
                        choices: &choices,
                        add_elsewhere: &[],
                        read_only: true,
                        removes_inherited: false,
                    };
                    crate::form::show(ui, schema, v, &ctx, egui::Id::new(("ship form retail", &id)));
                });
            }
            Err(e) => {
                ui.colored_label(crate::theme::DANGER, e.to_string());
            }
        }
        return;
    };
    let notes = project_panel::notes_for(&ps.findings, &rel);
    let i = match project.open_doc(&rel) {
        Ok(i) => i,
        Err(e) => {
            ui.colored_label(crate::theme::DANGER, e);
            return;
        }
    };
    // the guns a mount can name: the mod's guns table as edited (the import's guns and the mod's own)
    let guns_doc = project.open_doc(GUNS_REL).ok();
    let guns = guns_doc.map(|g| gun_names(&project.docs[g].edited)).unwrap_or_default();
    // mounts whose gun is part of the ship: listed apart, out of the editable form unless asked for
    let fixed = guns_doc.map(|_| crate::ship_view::guns::fixed_mounts(&project.docs[i].edited, &project_guns(project))).unwrap_or_default();
    let ids = project_ship_ids(project);
    let mut edits = vec![];
    let mut typing = false;
    let mut revert = false;
    let mut ask_delete = false;
    let deletable = can_delete(project, &id);
    let below = below(project, &project.docs[i]);
    let name = crate::ship_name::current(project, &id);
    let shown = crate::ship_name::shown(project, &id);
    let mut name_commit = None;
    scroll("ship-detail").show(ui, |ui| {
        let doc = &project.docs[i];
        ui.strong(format!("{id}{}", if doc.dirty { " (unsaved)" } else { "" }));
        let (note, how) = doc_note(doc, &id);
        ui.label(note).on_hover_text(how);
        let can_revert = {
            let mut d = doc.clone();
            d.base = below.clone();
            d.can_revert()
        };
        if can_revert || deletable {
            ui.horizontal(|ui| {
                if can_revert
                    && ui
                        .button(if doc.is_retail_layer() { "Revert to original" } else { "Revert to parent" })
                        .on_hover_text("Take every change of the mod in this ship back to the ship below it (one undo step); saving deletes the mod's file when nothing is left")
                        .clicked()
                {
                    revert = true;
                }
                // only a ship the mod has alone; one of your game's ships has Revert to original instead
                if deletable && ui.button("Delete ship...").on_hover_text(format!("Remove ships/{id} from the mod: a window lists its files and asks first")).clicked() {
                    ask_delete = true;
                }
            });
        }
        name_commit = name_ui(ui, st, &id, name.as_deref(), &shown);
        egui::CollapsingHeader::new("Compare").default_open(false).show(ui, |ui| compare_ui(ui, st, project, doc, &id, &ids));
        let pointer = st.focus.take();
        fixed_guns_section(ui, &fixed, &mut st.edit_fixed);
        // a problem that points into a fixed mount shows that mount
        let hidden: Vec<String> = match st.edit_fixed {
            true => vec![],
            false => fixed
                .iter()
                .map(|(label, _)| crate::edit::pointer(&["guns", label]))
                .filter(|p| !pointer.as_deref().is_some_and(|f| f == p || f.starts_with(&format!("{p}/"))))
                .collect(),
        };
        let inherited = (!below.is_null()).then_some(&below);
        let choices = [crate::form::Choice { pattern: GUN_FIELD, options: &guns }];
        let ctx = crate::form::FormCtx {
            base: inherited,
            findings: &notes,
            focus: pointer.as_deref(),
            hidden: &hidden,
            choices: &choices,
            add_elsewhere: ADD_ELSEWHERE,
            read_only: false,
            removes_inherited: doc.kind == crate::project::DocKind::Extends,
        };
        (edits, typing) = crate::form::show_typed(ui, schema, &doc.edited, &ctx, egui::Id::new(("ship form", &id)));
    });
    if !edits.is_empty()
        && let Err(e) = project.apply_form(&rel, &format!("Edit {id}"), edits, typing)
    {
        st.status = e;
    }
    // the box may hand over text typed for the ship shown before (left by picking another): it is written to that ship
    if let Some((ship, text)) = name_commit
        && text.trim() != crate::ship_name::current(project, &ship).unwrap_or_default()
        && let Err(e) = crate::ship_name::set(project, &ship, &text)
    {
        st.status = e;
    }
    // `below`, not `revert_file`: a ship based on another keeps the parent's model
    let label = if project.docs[i].is_retail_layer() { format!("Revert {rel} to the original") } else { format!("Revert {rel} to its parent") };
    if revert && let Err(e) = project.do_step(&rel, &label, vec![crate::edit::Edit::set("", below)]) {
        st.status = e;
    }
    if ask_delete {
        st.confirm = Some((id.clone(), delete_confirm(project, &id)));
    }
}

/// The "Name in game" box: shows the ship's name as the game shows it; returns the ship and the text to write once the box is left
/// (Enter, a click elsewhere, or another ship picked; Esc drops the typed text). The caller writes it when it differs from that
/// ship's name.
fn name_ui(ui: &mut egui::Ui, st: &mut State, id: &str, name: Option<&str>, shown: &str) -> Option<(String, String)> {
    let pending = typed_for_another(&mut st.name_edit, id);
    let left = ui.horizontal(|ui| {
        ui.label("Name in game").on_hover_text("The name the game's menus show. Writes the ship's display_name and its text in the mod's menu/strings.json (one undo step)");
        let mut text = match &st.name_edit {
            Some((_, t)) => t.clone(),
            None => name.unwrap_or_default().to_string(),
        };
        // one box per ship: the focus of another ship's box is not carried over to this one
        let r = ui.add(egui::TextEdit::singleline(&mut text).id(egui::Id::new(("ship name in game", id))).hint_text(format!("not set: the menus show {shown}")));
        let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
        name_box_step(&mut st.name_edit, id, text, r.has_focus(), r.lost_focus(), escape)
    });
    pending.or(left.inner)
}

/// The text typed in the "Name in game" box for a ship other than `id`, the one now shown: that box was left by picking another
/// ship, so the text is that ship's to write. Takes it out of `edit`.
fn typed_for_another(edit: &mut Option<(String, String)>, id: &str) -> Option<(String, String)> {
    edit.take_if(|(at, _)| at != id)
}

/// One frame of ship `id`'s "Name in game" box after it is drawn with `text`: kept in `edit` while focused; once left, the ship and
/// the text to write, unless the box was left with Esc, which drops it. Typed text in a box that lost its focus unseen (in a frame
/// the box was not drawn) counts as left.
fn name_box_step(edit: &mut Option<(String, String)>, id: &str, text: String, focused: bool, left: bool, escape: bool) -> Option<(String, String)> {
    if focused {
        *edit = Some((id.to_string(), text));
        return None;
    }
    let typed = edit.take().is_some();
    if !(left || typed) {
        return None;
    }
    (!escape).then(|| (id.to_string(), text))
}

/// The ship's fixed guns (mounts whose gun has a `Non-Selectable` mount type), read-only, and the switch that puts them back in the form.
fn fixed_guns_section(ui: &mut egui::Ui, fixed: &[(String, String)], edit: &mut bool) {
    if fixed.is_empty() {
        return;
    }
    egui::CollapsingHeader::new(format!("Fixed guns ({})", fixed.len())).id_salt("ship-form-fixed-guns").default_open(false).show(ui, |ui| {
        ui.weak("Part of the ship: their mount type is Non-Selectable, so players cannot change them in the game. Left out of Guns below.");
        for (label, gun) in fixed {
            ui.label(format!("{label}: {gun}"));
        }
    });
    ui.checkbox(edit, "Edit fixed guns").on_hover_text("Show the fixed guns' mounts in Guns below, to change them like any other mount");
}

fn compare_ui(ui: &mut egui::Ui, st: &mut State, project: &Project, doc: &Doc, id: &str, ids: &[String]) {
    ui.horizontal(|ui| {
        ui.label("Against");
        let shown = if st.compare_with.is_empty() { "its base (the original or the parent)".to_string() } else { st.compare_with.clone() };
        egui::ComboBox::from_id_salt("compare-with").selected_text(shown).show_ui(ui, |ui| {
            ui.selectable_value(&mut st.compare_with, String::new(), "its base (the original or the parent)");
            for other in ids.iter().filter(|o| *o != id) {
                ui.selectable_value(&mut st.compare_with, other.clone(), other);
            }
        });
    });
    let other = reference_ship(project, doc, &st.compare_with);
    match other {
        Some(o) => {
            compare::table(ui, &compare::compare(&doc.edited, &o), &compare::gun_lists(&doc.edited, &o), id, if st.compare_with.is_empty() { "base" } else { &st.compare_with })
        }
        None => {
            ui.label("Nothing to compare with: pick a ship.");
        }
    }
}

/// The ship to compare against: the one the user picked (as the project sees it), else the document's base (the parent of an
/// `extends` file, or the import's own file for a retail ship), else the import's file of the same id.
pub fn reference_ship(project: &Project, doc: &Doc, picked: &str) -> Option<Value> {
    if !picked.is_empty() {
        return Some(project.view(&ship_rel(picked))).filter(|v| !v.is_null());
    }
    if !doc.base.is_null() {
        return Some(doc.base.clone());
    }
    let id = ship_id_of(&doc.rel)?;
    project.import.as_deref().and_then(|i| read_merged(i, &ship_rel(id)).ok())
}

fn new_ship_ui(ui: &mut egui::Ui, st: &mut State, ps: &mut project_panel::State, listing: &[String]) {
    // the list's Duplicate filled the section this frame: open it, with the id box focused
    let opened = std::mem::take(&mut st.open_new);
    let heading = if st.copying { format!("Copy of {}", st.new_parent) } else { "New ship...".to_string() };
    let section = egui::CollapsingHeader::new(heading).id_salt("new-ship").default_open(false).open(opened.then_some(true)).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label("Id");
            let r = ui.add(egui::TextEdit::singleline(&mut st.new_id).id_salt("new-ship-id"));
            if opened {
                r.request_focus();
            }
        });
        // why the id is refused, shown as it is typed (the buttons below are greyed out with it)
        let id = st.new_id.trim().to_string();
        let refusal = ps.project.as_ref().and_then(|p| class_name_refusal(p, &id));
        if let Some(why) = refusal.as_deref().filter(|_| !id.is_empty()) {
            ui.colored_label(crate::theme::DANGER, why);
        }
        ui.horizontal(|ui| {
            let (word, hover) = crate::weapons_panel::parent_label(&project_panel::schema_named("ship.schema.json"));
            ui.label(word).on_hover_text(hover);
            if st.copying {
                // the original Duplicate was asked on (a base, an asteroid, ...): fixed
                ui.label(&st.new_parent);
            } else {
                let shown = if st.new_parent.is_empty() { "(pick a ship)".to_string() } else { st.new_parent.clone() };
                egui::ComboBox::from_id_salt("new-ship-parent").selected_text(shown).show_ui(ui, |ui| {
                    for id in listing.iter().filter(|i| ps.project.as_ref().is_none_or(|p| is_ship_class(p, i))) {
                        ui.selectable_value(&mut st.new_parent, id.clone(), id);
                    }
                });
            }
            let why_not = refusal.clone().or_else(|| st.new_parent.is_empty().then(|| "Pick the ship to base it on first.".to_string()));
            if crate::layout::add_unless(ui, why_not.as_deref(), egui::Button::new("Create")).clicked()
                && let Some(p) = &mut ps.project
            {
                match new_ship_extending(p, &id, &st.new_parent) {
                    Ok(()) => {
                        st.select(&id);
                        st.status = format!("{id} is based on {}: only what you change is saved; save to add it to the mod.", st.new_parent);
                        st.new_id.clear();
                        if st.copying {
                            st.end_copy();
                        }
                    }
                    Err(e) => st.status = e,
                }
            }
        });
        if st.copying {
            return;
        }
        ui.horizontal(|ui| {
            ui.label("Race").on_hover_text("For a ship from your own model: picks its crew faces and voices, outfits, sails and trails");
            let shown = if st.new_race.is_empty() { "(pick a race)".to_string() } else { st.new_race.clone() };
            egui::ComboBox::from_id_salt("new-ship-race").selected_text(shown).show_ui(ui, |ui| {
                for race in new_ship_races() {
                    ui.selectable_value(&mut st.new_race, race.to_string(), race);
                }
            });
        });
        // a taken name is refused when the file is picked (a table entry under it is no reason here: see new_ship_from_glb)
        let why_not = refusal.filter(|_| check_new_id(&id).is_err()).or_else(|| new_ship_refusal(&st.new_race).map(str::to_string));
        let button = egui::Button::new("New ship from your own model (.glb)...");
        if crate::layout::add_unless(ui, why_not.as_deref(), button)
            .on_hover_text("Pick a binary glTF (.glb) you made. Copies your model into the mod; a model identical to one of the game's is refused")
            .clicked()
            && let Some(file) = rfd::FileDialog::new().add_filter("glTF binary", &["glb"]).pick_file()
            && let Some(p) = &mut ps.project
        {
            let id = st.new_id.trim().to_string();
            match new_ship_from_glb(p, &id, &file, &st.new_race) {
                Ok(()) => {
                    st.select(&id);
                    st.status = "Copied the model into the mod; set the ship's values and save.".into();
                }
                Err(e) => st.status = e,
            }
        }
    });
    // closing the section backs out of the copy
    if st.copying && section.header_response.clicked() {
        st.end_copy();
    }
}

/// Prefixes the pointer of `edit`, relative to a ship's part, with `/<escaped key>` (shared with the weapons tab's entries).
pub fn prefixed(key: &str, edit: &crate::edit::Edit) -> crate::edit::Edit {
    crate::edit::Edit { pointer: format!("/{}{}", escape(key), edit.pointer), old: edit.old.clone(), new: edit.new.clone() }
}

/// The ship schema as the form shows it: without `extends`, `set` and `unset`, the merge keywords. The form edits the merged ship
/// (what the game sees); the project writes them itself when it saves the diff, so offering them as fields would only confuse.
pub fn form_schema(mut schema: Value) -> Value {
    if let Some(props) = schema["properties"].as_object_mut() {
        for k in ["extends", "set", "unset"] {
            props.shift_remove(k);
        }
    }
    schema
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Edit;
    use crate::ship_view::test_glb;

    #[test]
    fn the_ship_gun_and_bullet_forms_have_the_engines_sections() {
        let ship = form_schema(crate::project_panel::schema_named("ship.schema.json"));
        let gun = crate::weapons_panel::form_schema(crate::weapons_panel::Table::Guns);
        let bullet = crate::weapons_panel::form_schema(crate::weapons_panel::Table::Bullets);
        for s in [ship, gun, bullet] {
            let order = crate::form::model::root_annotation(&s, "x-groups").and_then(serde_json::Value::as_array).cloned().unwrap_or_default();
            assert_eq!(order.first().and_then(serde_json::Value::as_str), Some("Basics"));
            let crate::form::model::Kind::Object { props } = crate::form::model::Node::from_schema(&s).kind else { panic!("not an object") };
            for (key, node) in props {
                assert!(node.group.is_some(), "`{key}` is in no section");
            }
        }
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("procyon-editor-ships-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn write(dir: &Path, rel: &str, text: &str) {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    #[test]
    fn an_import_file_is_read_again_once_it_changes() {
        let dir = tmp("retail-again");
        write(&dir, "data/x.json", r#"{"a": 1}"#);
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
        std::fs::File::options().write(true).open(dir.join("data/x.json")).unwrap().set_modified(old).unwrap();
        assert_eq!(retail_file(&dir, "data/x.json").unwrap()["a"], 1);
        write(&dir, "data/x.json", r#"{"a": 2}"#);
        assert_eq!(retail_file(&dir, "data/x.json").unwrap()["a"], 2, "a new import is seen");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_name_box_writes_to_the_ship_it_was_typed_for_and_esc_drops_the_text() {
        let mut edit = None;
        assert_eq!(name_box_step(&mut edit, "Ship_A", "Alpha Prime".into(), true, false, false), None, "kept while typed");
        // Ship_B is picked before the box is left: the text is Ship_A's, whatever Ship_B's box shows
        assert_eq!(typed_for_another(&mut edit, "Ship_B"), Some(("Ship_A".into(), "Alpha Prime".into())));
        assert_eq!((edit.clone(), typed_for_another(&mut edit, "Ship_B")), (None, None), "handed over once");
        name_box_step(&mut edit, "Ship_B", "Oops".into(), true, false, false);
        assert_eq!(typed_for_another(&mut edit, "Ship_B"), None, "the shown ship's own text stays in its box");
        assert_eq!(name_box_step(&mut edit, "Ship_B", "Oops".into(), false, true, true), None, "Esc writes nothing");
        assert_eq!(edit, None, "and drops the text");
        name_box_step(&mut edit, "Ship_B", "Bravo".into(), true, false, false);
        assert_eq!(name_box_step(&mut edit, "Ship_B", "Bravo".into(), false, true, false), Some(("Ship_B".into(), "Bravo".into())), "Enter or a click elsewhere writes");
        // focus lost in a frame the box was not drawn: the next frame shows the box unfocused with the typed text, which is written
        name_box_step(&mut edit, "Ship_B", "Charlie".into(), true, false, false);
        assert_eq!(name_box_step(&mut edit, "Ship_B", "Charlie".into(), false, false, false), Some(("Ship_B".into(), "Charlie".into())));
        assert_eq!(edit, None);
        assert_eq!(name_box_step(&mut edit, "Ship_B", "Bravo".into(), false, false, false), None, "an untouched box writes nothing");
    }

    /// A synthetic import with two ships, one with a model, and an empty mod folder.
    fn setup(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let root = tmp(name);
        let (assets, m) = (root.join("assets"), root.join("mod"));
        write(&assets, "ships/Ship_A/ship.json", r#"{"points": 10, "physics": {"MaxSpeed": 8}, "sight": 400, "guns": {"M1": {"gun": "G1", "arc_deg": 90}}}"#);
        write(&assets, "ships/Ship_B/ship.json", r#"{"points": 5}"#);
        std::fs::create_dir_all(assets.join("ships/Ship_A")).unwrap();
        std::fs::write(assets.join("ships/Ship_A/model.glb"), test_glb::synthetic()).unwrap();
        std::fs::create_dir_all(&m).unwrap();
        (root, assets, m)
    }

    #[test]
    fn the_list_follows_the_selected_class_when_an_edit_changes_its_kind() {
        let roles = |r: ClassRole| std::rc::Rc::new(std::collections::HashMap::from([("Pillar".to_string(), r)]));
        let mut st = State::default();
        st.select("Pillar");
        st.follow_role(&roles(ClassRole::Ship));
        st.kind = Some(ClassRole::Ship);
        st.follow_role(&roles(ClassRole::Ship));
        assert_eq!(st.kind, Some(ClassRole::Ship), "nothing changed");
        st.follow_role(&roles(ClassRole::Scenery(SceneryKind::Other)));
        assert_eq!(st.kind, Some(ClassRole::Scenery(SceneryKind::Other)), "its scene made it scenery");
        // a kind picked by hand stays while the selected class's kind does not change
        st.kind = Some(ClassRole::Ship);
        st.follow_role(&roles(ClassRole::Scenery(SceneryKind::Other)));
        assert_eq!(st.kind, Some(ClassRole::Ship));
    }

    /// One of your game's bases: a `geometry.json` and a scenery model with more mesh parts than the geometry has layers. The view's
    /// layers (hover, sections, the "N layers" line) are exactly the geometry's, as the engine builds the class; the model's other
    /// parts are the grey backdrop.
    #[test]
    fn a_game_base_shows_its_geometrys_layers_and_its_scenery_model_behind() {
        let (root, assets, _) = setup("basegeometry");
        write(&assets, "ships/Base_X/ship.json", r#"{"points": 0, "scene": "BaseX"}"#);
        let tri = json!({"aabb": [[-1, 0, 0], [1, 0, 2]], "tris": [-1, 0, 0, 1, 0, 0, 0, 0, 2]});
        write(&assets, "ships/Base_X/geometry.json", &json!({"Tower_Layer2": tri, "Hull_Main": tri}).to_string());
        std::fs::create_dir_all(assets.join("models/bases")).unwrap();
        std::fs::write(assets.join("models/bases/BaseX.glb"), test_glb::synthetic_with(&["Crane_Layer1", "Tower_Layer2", "Tower_Layer3"])).unwrap();
        let ship = read_merged(&assets, &ship_rel("Base_X")).unwrap();
        let loaded = loaded_from(&[&assets], "Base_X", &ship).unwrap();
        let facts = loaded.facts.as_ref().expect("layers");
        let names: Vec<&str> = facts.layers.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["Hull_Main", "Tower_Layer2"], "the geometry's layers, sorted as the engine sorts them");
        assert_eq!(crate::ship_view::layers_summary(loaded.facts.as_ref(), &loaded.backdrop), "2 layers");
        let backdrop: Vec<&str> = loaded.backdrop.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(backdrop, ["Crane_Layer1", "Tower_Layer3"]);
        assert!(facts.points.is_empty(), "no model of its own: its points are in ship.json");
        assert_eq!(loaded.glb.as_deref(), Some(assets.join("models/bases/BaseX.glb").as_path()), "drawn with its scenery model");
        // a ship with no geometry.json: its model's parts are its layers, nothing behind
        let ship = read_merged(&assets, &ship_rel("Ship_A")).unwrap();
        let loaded = loaded_from(&[&assets], "Ship_A", &ship).unwrap();
        assert_eq!(loaded.facts.as_ref().map(|f| f.layers.len()), Some(1));
        assert!(loaded.backdrop.is_empty() && !loaded.facts.unwrap().points.is_empty());
        // a geometry.json the game cannot read is said, not hidden behind the model's parts
        write(&assets, "ships/Base_X/geometry.json", "not json");
        let ship = read_merged(&assets, &ship_rel("Base_X")).unwrap();
        let err = loaded_from(&[&assets], "Base_X", &ship).err().expect("the engine's error");
        assert!(err.starts_with("Base_X: "), "{err}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn gun_names_skip_the_schema_key() {
        assert_eq!(gun_names(&json!({"$schema": "x", "G1": {}, "G2": {}})), ["G1", "G2"]);
        assert!(gun_names(&Value::Null).is_empty());
    }

    #[test]
    fn rows_mark_what_the_mod_does_and_filter_and_sort() {
        // Ship_A_copy extends Ship_A under an id your game does not have: a ship only the mod has
        let entry =
            ModEntry { extends: vec![ship_rel("Ship_A"), ship_rel("Ship_A_copy")], overrides: vec![ship_rel("Ship_C")], added: vec![ship_rel("Ship_N")], ..Default::default() };
        let listing: Vec<String> = ["Ship_N", "Ship_C", "Ship_B", "Ship_A", "Ship_A_copy"].iter().map(|s| s.to_string()).collect();
        let original: Vec<String> = ["Ship_A", "Ship_B", "Ship_C"].iter().map(|s| s.to_string()).collect();
        let rows = ship_rows(&listing, Some(&entry), &[ship_rel("Ship_B"), ship_rel("Ship_Z"), "mod.json".into()], &original, "");
        let got: Vec<(&str, ShipStatus, bool)> = rows.iter().map(|r| (r.id.as_str(), r.status, r.unsaved)).collect();
        assert_eq!(
            got,
            [
                ("Ship_A", ShipStatus::Extends, false),
                ("Ship_A_copy", ShipStatus::Added, false),
                ("Ship_B", ShipStatus::Extends, true),
                ("Ship_C", ShipStatus::Overrides, false),
                ("Ship_N", ShipStatus::Added, false),
                ("Ship_Z", ShipStatus::New, true),
            ]
        );
        // a class started in this session is in the listing too now (#77): still new, not a changed original
        let with_new: Vec<String> = listing.iter().cloned().chain(["Ship_Z".to_string()]).collect();
        let z = ship_rows(&with_new, Some(&entry), &[ship_rel("Ship_Z")], &original, "z");
        assert_eq!(z.iter().map(|r| (r.id.as_str(), r.status)).collect::<Vec<_>>(), [("Ship_Z", ShipStatus::New)]);
        let f = ship_rows(&listing, None, &[], &original, " b");
        assert_eq!(f.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["Ship_B"]);
        assert!(f.iter().all(|r| r.status == ShipStatus::Retail));
    }

    #[test]
    fn the_listing_reads_ship_folders_with_a_ship_json() {
        let (root, assets, _) = setup("list");
        std::fs::create_dir_all(assets.join("ships/Empty")).unwrap();
        assert_eq!(list_ship_ids(&assets), ["Ship_A", "Ship_B"]);
        assert!(list_ship_ids(&root.join("nowhere")).is_empty());
        assert_eq!(ship_id_of("ships/X/ship.json"), Some("X"));
        assert_eq!((ship_id_of("ships/X/model.glb"), ship_id_of("ships/a/b/ship.json")), (None, None));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn editing_a_retail_ship_saves_an_extends_file_with_only_the_change() {
        let (root, assets, m) = setup("edit");
        let mut p = Project::open(&m, Some(assets.clone())).unwrap();
        let rel = ship_rel("Ship_A");
        p.open_doc(&rel).unwrap();
        assert!(doc_note(p.doc(&rel).unwrap(), "Ship_A").0.contains("original ship Ship_A"));
        p.do_edits(&rel, "Edit Ship_A", vec![Edit::set("/points", json!(7))]).unwrap();
        let report = p.save();
        assert_eq!((report.written.as_slice(), report.errors.len()), ([rel.clone()].as_slice(), 0));
        let text = std::fs::read_to_string(m.join(&rel)).unwrap().replace([' ', '\n'], "");
        assert_eq!(text, r#"{"extends":"Ship_A","points":7}"#);
        let rows = ship_rows(&list_ship_ids(&p.root), p.entry(), &[], &list_ship_ids(&assets), "");
        assert_eq!(rows[0].status, ShipStatus::Extends);
        assert_eq!(rows[1].status, ShipStatus::Retail);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_new_ship_extends_a_parent_and_is_written_after_a_change() {
        let (root, assets, m) = setup("extend");
        let mut p = Project::open(&m, Some(assets.clone())).unwrap();
        assert!(new_ship_extending(&mut p, "bad/id", "Ship_A").is_err());
        assert!(new_ship_extending(&mut p, "Ship_A", "Ship_B").is_err(), "exists");
        new_ship_extending(&mut p, "Ship_A2", "Ship_A").unwrap();
        let rel = ship_rel("Ship_A2");
        assert_eq!(doc_note(p.doc(&rel).unwrap(), "Ship_A2").0, "Based on Ship_A: only what differs from it is saved.");
        assert_eq!(p.doc(&rel).unwrap().edited["points"], 10);
        let rows = ship_rows(&list_ship_ids(&p.root), p.entry(), &p.dirty_rels(), &list_ship_ids(&assets), "");
        assert!(rows.iter().any(|r| r.id == "Ship_A2" && r.status == ShipStatus::New && r.unsaved));
        // the parent names no model: the new ship names the parent's, or its own (empty) folder would be looked in; the parent has
        // no geometry.json, so none is named (the engine builds it from the model)
        assert_eq!((&p.doc(&rel).unwrap().edited["model"], &p.doc(&rel).unwrap().edited["geometry"]), (&json!("Ship_A"), &Value::Null));
        // what Revert and Reset go back to keeps the model
        assert_eq!(below(&p, p.doc(&rel).unwrap()), p.doc(&rel).unwrap().edited);
        p.do_edits(&rel, "Edit", vec![Edit::set("/physics/MaxSpeed", json!(12))]).unwrap();
        p.save();
        let saved: Value = serde_json::from_str(&std::fs::read_to_string(m.join(&rel)).unwrap()).unwrap();
        assert_eq!(saved, json!({"extends": "Ship_A", "model": "Ship_A", "physics": {"MaxSpeed": 12}}));
        // saved, it is in the mod's extends list, yet a ship only the mod has: "added", not "changed"
        assert_eq!(p.entry().unwrap().extends, std::slice::from_ref(&rel));
        let rows = ship_rows(&list_ship_ids(&p.root), p.entry(), &p.dirty_rels(), &list_ship_ids(&assets), "");
        assert!(rows.iter().any(|r| r.id == "Ship_A2" && r.status == ShipStatus::Added && r.status.label() == "added"), "{rows:?}");
        // its header still says what it is based on and offers Revert to parent, not Revert to original
        let doc = p.doc(&rel).unwrap();
        assert_eq!(doc_note(doc, "Ship_A2").0, "Based on Ship_A: only what differs from it is saved.");
        assert!(doc.can_revert() && !doc.is_retail_layer());
        // a parent with its own geometry.json: it is named too
        std::fs::write(assets.join("ships/Ship_B/geometry.json"), "{}").unwrap();
        new_ship_extending(&mut p, "Ship_B2", "Ship_B").unwrap();
        assert_eq!(p.doc(&ship_rel("Ship_B2")).unwrap().edited["geometry"], json!("Ship_B"));
        // Duplicate suggests the first free `_copy` name (a folder of that name is taken) and Create makes the copy
        std::fs::create_dir_all(m.join("ships/Ship_A_copy")).unwrap();
        assert_eq!(copy_suggestion(&p, "Ship_A"), "Ship_A_copy2");
        assert!(class_name_refusal(&p, "Ship_A_copy").is_some_and(|w| w.contains("taken")), "the folder takes the name");
        assert!(class_name_refusal(&p, "Ship A").is_some_and(|w| w.contains("letters, digits")));
        new_ship_extending(&mut p, "Ship_A_copy2", "Ship_A").unwrap();
        assert_eq!(p.doc(&ship_rel("Ship_A_copy2")).unwrap().parent.as_deref(), Some("Ship_A"));
        assert!(new_ship_extending(&mut p, "Ship_X", "Nope").is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A copy of an armed asteroid under a name the engine reads otherwise inherits `takes_owner` and `armed` (the engine's
    /// `authoring::extend`): they are below its document, so the file never repeats them, a key set to another value is written, and
    /// one set back to the inherited value leaves the file. Reopened, nothing is unsaved.
    #[test]
    fn a_copy_saves_only_the_kind_keys_it_sets_itself() {
        let (root, assets, m) = setup("kind-keys");
        write(&assets, "ships/Asteroid_Rock_Armed/ship.json", r#"{"points": 0, "scene": "rock"}"#);
        let mut p = Project::open(&m, Some(assets.clone())).unwrap();
        let id = copy_suggestion(&p, "Asteroid_Rock_Armed");
        new_ship_extending(&mut p, &id, "Asteroid_Rock_Armed").unwrap();
        let rel = ship_rel(&id);
        let file = || -> Value { serde_json::from_str(&std::fs::read_to_string(m.join(&rel)).unwrap()).unwrap() };
        let edited = p.doc(&rel).unwrap().edited.clone();
        assert_eq!((&edited["takes_owner"], &edited["armed"]), (&json!(true), &json!(true)), "inherited: {edited}");
        p.do_edits(&rel, "Edit", vec![Edit::set("/points", json!(3))]).unwrap();
        assert!(p.save().errors.is_empty());
        assert_eq!(file(), json!({"extends": "Asteroid_Rock_Armed", "points": 3}));
        // reopened: nothing to save, and the inherited keys are still shown
        let mut p = Project::open(&m, Some(assets)).unwrap();
        p.open_doc(&rel).unwrap();
        assert!(p.dirty_rels().is_empty() && !p.doc(&rel).unwrap().dirty);
        assert_eq!(p.doc(&rel).unwrap().edited["takes_owner"], json!(true));
        let report = p.save();
        assert!(report.written.is_empty() && report.errors.is_empty(), "{report:?}");
        // a kind key of its own is written; undo takes it out of the file, redo puts it back
        p.do_edits(&rel, "Edit", vec![Edit::set("/kind", json!("base")), Edit::set("/takes_owner", json!(false))]).unwrap();
        assert!(p.save().errors.is_empty());
        assert_eq!(file(), json!({"extends": "Asteroid_Rock_Armed", "points": 3, "kind": "base", "takes_owner": false}));
        p.undo();
        assert!(p.save().errors.is_empty());
        assert_eq!(file(), json!({"extends": "Asteroid_Rock_Armed", "points": 3}));
        p.redo();
        assert!(p.save().errors.is_empty());
        assert_eq!(file()["kind"], json!("base"));
        // set back to what it inherits: the key leaves the file
        p.do_edits(&rel, "Edit", vec![Edit::set("/takes_owner", json!(true))]).unwrap();
        assert!(p.save().errors.is_empty());
        assert_eq!(file(), json!({"extends": "Asteroid_Rock_Armed", "points": 3, "kind": "base"}));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The collision entry a copy inherits (the overlay writes it) is not the mod's: opening and saving the mod's collision table
    /// leaves it out, and the scenery browser still says the copy has collision. A name with a table entry is not offered to a copy.
    #[test]
    fn a_copys_inherited_table_entry_stays_out_of_the_mods_table() {
        let (root, assets, m) = setup("inherited-entry");
        write(&assets, "ships/Asteroid_Rock_Armed/ship.json", r#"{"points": 0, "scene": "rock"}"#);
        write(&assets, "data/collision.json", r#"{"Asteroid_Rock_Armed": {"min": [-3, -3, -3], "max": [3, 3, 3]}}"#);
        // the mod's own table, with a leftover entry under the name a copy would get first
        write(&m, "data/collision.json", r#"{"Asteroid_Rock_Armed_copy": {"min": [-1, -1, -1], "max": [1, 1, 1]}}"#);
        let mut p = Project::open(&m, Some(assets.clone())).unwrap();
        let id = copy_suggestion(&p, "Asteroid_Rock_Armed");
        assert_eq!(id, "Asteroid_Rock_Armed_copy2");
        assert!(new_ship_extending(&mut p, "Asteroid_Rock_Armed_copy", "Asteroid_Rock_Armed").is_err(), "a table key is taken");
        new_ship_extending(&mut p, &id, "Asteroid_Rock_Armed").unwrap();
        p.do_edits(&ship_rel(&id), "Edit", vec![Edit::set("/points", json!(3))]).unwrap();
        assert!(p.save().errors.is_empty());
        assert!(p.view("data/collision.json").get(&id).is_some(), "the overlay gives the copy the original's entry");
        let mut cat = crate::map::catalogue::scan(&p.root);
        let i = p.open_doc("data/collision.json").unwrap();
        assert!(p.docs[i].edited.get(&id).is_none(), "not the mod's own entry");
        crate::map::browser::collision_as_edited(&mut cat, &p);
        assert!(cat.find(&id).is_some_and(|t| t.has_collision), "inherited");
        p.do_edits("data/collision.json", "Edit", vec![Edit::set("/Rock_New", json!({"min": [0, 0, 0], "max": [1, 1, 1]}))]).unwrap();
        assert!(p.save().errors.is_empty());
        let saved: Value = serde_json::from_str(&std::fs::read_to_string(m.join("data/collision.json")).unwrap()).unwrap();
        assert_eq!(saved.as_object().unwrap().keys().collect::<Vec<_>>(), ["Asteroid_Rock_Armed_copy", "Rock_New"], "{saved}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_glb_identical_to_a_retail_model_is_refused_and_another_is_copied() {
        let (root, assets, m) = setup("glb");
        let mut p = Project::open(&m, Some(assets.clone())).unwrap();
        let same = root.join("same.glb");
        std::fs::write(&same, test_glb::synthetic()).unwrap();
        let err = new_ship_from_glb(&mut p, "Mine", &same, "Navy").unwrap_err();
        assert!(err.contains("identical") && err.contains("Ship_A"), "{err}");
        assert!(!m.join("ships/Mine").exists(), "nothing copied");
        assert_eq!(retail_glb_match(&test_glb::synthetic(), &assets).as_deref(), Some("Ship_A"));
        // The same bytes with one more padding byte in the JSON chunk's trailing space is not byte-identical: use a different node name.
        let mut other = test_glb::synthetic();
        let at = other.windows(9).position(|w| w == b"Hull_Main").unwrap();
        other[at..at + 9].copy_from_slice(b"Hull_Mine");
        let own = root.join("own.glb");
        std::fs::write(&own, &other).unwrap();
        new_ship_from_glb(&mut p, "Mine", &own, "Navy").unwrap();
        assert_eq!(std::fs::read(m.join("ships/Mine/model.glb")).unwrap(), other);
        assert!(p.poll().iter().all(|n| !n.text.contains("mod folder changed")), "the editor's own copy is not announced");
        // the minimal ship, and every required field that has a default in the schema: those defaults, none other
        let schema = form_schema(project_panel::schema_named("ship.schema.json"));
        let defaults = crate::form::model::with_required_defaults(&schema, json!({"race": "Navy", "points": 0, "skirmish": false}));
        let want = with_loader_core_hp("Mine", &other, "", defaults).unwrap();
        assert_eq!(p.doc(&ship_rel("Mine")).unwrap().edited, want);
        let node = crate::form::model::Node::from_schema(&schema);
        for ptr in crate::form::model::required_new(&schema) {
            let default = node.at(&ptr).and_then(|n| n.default.clone()).filter(|d| d != "");
            if let Some(d) = default {
                assert_eq!(want.pointer(&ptr), Some(&d), "{ptr} starts at its schema default");
            }
        }
        p.save();
        let saved: Value = serde_json::from_str(&std::fs::read_to_string(m.join("ships/Mine/ship.json")).unwrap()).unwrap();
        assert_eq!(saved, want);
        let bad = root.join("bad.glb");
        std::fs::write(&bad, b"nope").unwrap();
        assert!(new_ship_from_glb(&mut p, "Bad", &bad, "Navy").is_err());
        assert!(new_ship_from_glb(&mut p, "Mine", &own, "Navy").is_err(), "id taken");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_new_ship_from_a_model_passes_the_engines_mod_check_as_created() {
        let (root, assets, m) = setup("newcheck");
        write(&assets, "data/weapons/guns.json", "{}");
        write(&assets, "data/weapons/bullets.json", "{}");
        write(&m, "mod.json", r#"{"id": "new_ship_test"}"#);
        let mut model = test_glb::synthetic();
        let at = model.windows(9).position(|w| w == b"Hull_Main").unwrap();
        model[at..at + 9].copy_from_slice(b"Hull_Mine");
        let own = root.join("own.glb");
        std::fs::write(&own, &model).unwrap();
        let mut p = Project::open(&m, Some(assets.clone())).unwrap();
        new_ship_from_glb(&mut p, "Mine", &own, "Pirate").unwrap();
        let ship = p.doc(&ship_rel("Mine")).unwrap().edited.clone();
        assert_eq!(ship["race"], "Pirate");
        let resolved = {
            let dir = root.join("resolved");
            write(&dir, "ships/Mine/ship.json", &json!({"race": "Pirate"}).to_string());
            std::fs::write(dir.join("ships/Mine/model.glb"), &model).unwrap();
            openprocyon::authoring::resolved_ship(&dir, "Mine").unwrap()
        };
        assert_eq!(ship["core_hp"], json!(resolved.core_hp.value), "core_hp is the engine's value for the model");
        let report = p.save();
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        let errors: Vec<String> = openprocyon::authoring::check_mod(&m, Some(&assets))
            .into_iter()
            .filter(|f| f.level == openprocyon::authoring::Level::Error)
            .map(|f| format!("{}: {}: {}", f.file, f.path, f.message))
            .collect();
        assert!(errors.is_empty(), "{errors:#?}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_new_ship_dialog_refuses_without_a_race() {
        assert!(new_ship_refusal("").is_some_and(|w| w.contains("race")));
        assert!(new_ship_refusal("  ").is_some());
        assert!(new_ship_refusal("navy").is_some() && new_ship_refusal("Civilian").is_some(), "only the engine's races");
        assert_eq!(new_ship_races(), ["Navy", "Pirate", "Procyon"], "the engine's playable fleet types");
        assert!(new_ship_races().iter().all(|r| new_ship_refusal(r).is_none()));
        let (root, assets, m) = setup("norace");
        let own = root.join("own.glb");
        std::fs::write(&own, b"not checked: the race is asked first").unwrap();
        let mut p = Project::open(&m, Some(assets)).unwrap();
        let err = new_ship_from_glb(&mut p, "Mine", &own, "").unwrap_err();
        assert!(err.contains("race"), "{err}");
        assert!(!m.join("ships/Mine").exists() && p.doc(&ship_rel("Mine")).is_none(), "nothing made");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_3d_view_and_the_form_read_a_gun_based_on_another_with_its_model_and_mount_type() {
        let (root, assets, m) = setup("gun-extends");
        write(&assets, GUNS_REL, r#"{"$schema": "x", "G1": {"visual": "Mortar_A", "Mount Type": "Heavy Mount"}}"#);
        let mut p = Project::open(&m, Some(assets.clone())).unwrap();
        p.do_edits(GUNS_REL, "Add", vec![Edit::set("/G2", json!({"extends": "G1", "Range": 9}))]).unwrap();
        p.do_edits(&ship_rel("Ship_A"), "Fit", vec![Edit::set("/guns/M1/gun", json!("G2"))]).unwrap();
        let (mut view, mut link) = (ShipView::default(), Linked::default());
        load_by_id(Some(&mut p), Some(&assets), "Ship_A", &mut view, &mut link).unwrap();
        assert_eq!((view.guns["G2"]["visual"].as_str(), view.guns["G2"]["Mount Type"].as_str()), (Some("Mortar_A"), Some("Heavy Mount")), "resolved: #78");
        let choices = crate::ship_view::guns::gun_choices(&view.guns, &view.guns_base, "");
        let got: Vec<(&str, &str, &str)> = choices.iter().map(|c| (c.name.as_str(), c.mount_type.as_str(), c.tag)).collect();
        assert_eq!(got, [("G1", "Heavy Mount", ""), ("G2", "Heavy Mount", "added")], "the original stays unchanged, the new one is added");
        assert_eq!(project_guns(&p)["G2"]["visual"], "Mortar_A", "the form's fixed-mount list reads the same table");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_ship_id_in_the_load_box_is_looked_up_in_the_mod_and_the_import() {
        use crate::ship_view::looks_like_id;
        assert!(looks_like_id("Ship_A") && looks_like_id("  Ship_A ") && !looks_like_id("") && !looks_like_id("a/b") && !looks_like_id("x.glb") && !looks_like_id("C:\\x"));
        let (root, assets, m) = setup("byid");
        let mut p = Project::open(&m, Some(assets.clone())).unwrap();
        let (mut view, mut link) = (ShipView::default(), Linked::default());
        load_by_id(Some(&mut p), Some(&assets), "Ship_A", &mut view, &mut link).unwrap();
        assert_eq!((view.ship_id.as_str(), link.rel.as_deref()), ("Ship_A", Some(ship_rel("Ship_A").as_str())));
        assert!(p.dirty_rels().is_empty(), "looking at a ship changes nothing");
        let e = load_by_id(Some(&mut p), Some(&assets), "Ship_Nope", &mut view, &mut link).unwrap_err();
        assert!(e.contains("no ship 'Ship_Nope'"), "{e}");
        // with no project open the import's folder is read
        let (mut view, mut link) = (ShipView::default(), Linked::default());
        load_by_id(None, Some(&assets), "Ship_A", &mut view, &mut link).unwrap();
        assert_eq!(view.ship_id, "Ship_A");
        assert!(load_by_id(None, Some(&assets), "Ship_Nope", &mut view, &mut link).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_view_is_filled_from_the_project_and_its_edits_go_through_the_undo_stack() {
        let (root, assets, m) = setup("view");
        let mut p = Project::open(&m, Some(assets)).unwrap();
        let rel = ship_rel("Ship_A");
        p.open_doc(&rel).unwrap();
        let (mut view, mut link) = (ShipView::default(), Linked::default());
        show_in_3d(&p, "Ship_A", &mut view, &mut link).unwrap();
        assert!(view.status.starts_with("Ship_A original, from your game"), "a ship loaded from the import says so: {}", view.status);
        assert_eq!((view.ship_id.as_str(), view.facts.is_some(), view.ship["points"].as_i64()), ("Ship_A", true, Some(10)));
        // The view moves the homing point: one pending step.
        view.commit("Move homing", vec![Edit::set("/homing", json!([1, 2, 3]))]).unwrap();
        view.selected = Some((crate::ship_view::points::Kind::Homing, "homing".into()));
        assert_eq!(sync_view(&mut p, &mut view, &link), None);
        assert!(view.pending.is_empty());
        view.status = "Moved Homing homing".into();
        assert_eq!(sync_view(&mut p, &mut view, &link), None);
        assert_eq!(view.status, "Moved Homing homing", "nothing changed under the view: the status stays");
        assert_eq!(p.doc(&rel).unwrap().edited["homing"], json!([1, 2, 3]));
        assert_eq!(p.undo_label(), Some("Move homing"));
        // Undo: the view follows.
        p.undo();
        assert_eq!(sync_view(&mut p, &mut view, &link), None);
        assert!(view.ship.get("homing").is_none() && !p.doc(&rel).unwrap().dirty);
        assert!(!view.status.contains("Moved"), "the status no longer claims the undone move: {}", view.status);
        p.redo();
        sync_view(&mut p, &mut view, &link);
        assert_eq!(view.ship["homing"], json!([1, 2, 3]));
        // Typing in one box of the details is one step; a rename is a step of its own, and undo shows in the view.
        let steps = p.steps();
        view.commit_typed("Move homing", vec![Edit::set("/homing", json!([1, 2, 4]))], true).unwrap();
        sync_view(&mut p, &mut view, &link);
        view.commit_typed("Move homing", vec![Edit::set("/homing", json!([1, 2, 5]))], true).unwrap();
        sync_view(&mut p, &mut view, &link);
        assert_eq!(p.steps(), steps + 1, "the typing joined into one step");
        p.undo();
        sync_view(&mut p, &mut view, &link);
        assert_eq!(view.ship["homing"], json!([1, 2, 3]), "one undo takes the typing back");
        // Loading anything else into the view unlinks it.
        view.set(Loaded { ship_id: "Ship_A".into(), ship: json!({}), glb: None, facts: None, backdrop: vec![] });
        view.commit("Move homing", vec![Edit::set("/homing", json!([9, 9, 9]))]).unwrap();
        sync_view(&mut p, &mut view, &link);
        assert_eq!(p.doc(&rel).unwrap().edited["homing"], json!([1, 2, 3]), "an unlinked view is left alone");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Every file below `dir`, relative, sorted (to see the import is untouched).
    fn snapshot(dir: &Path) -> Vec<(String, Vec<u8>)> {
        fn walk(d: &Path, base: &Path, out: &mut Vec<(String, Vec<u8>)>) {
            for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
                if e.path().is_dir() {
                    walk(&e.path(), base, out);
                } else {
                    out.push((e.path().strip_prefix(base).unwrap().display().to_string(), std::fs::read(e.path()).unwrap()));
                }
            }
        }
        let mut out = vec![];
        walk(dir, dir, &mut out);
        out.sort();
        out
    }

    #[test]
    fn an_added_ship_is_deleted_with_its_folder_and_an_original_one_never() {
        let (root, assets, m) = setup("delete");
        let before = snapshot(&assets);
        let mut p = Project::open(&m, Some(assets.clone())).unwrap();
        new_ship_extending(&mut p, "Ship_A2", "Ship_A").unwrap();
        p.do_edits(&ship_rel("Ship_A2"), "Edit", vec![Edit::set("/points", json!(11))]).unwrap();
        p.do_edits(&ship_rel("Ship_A"), "Edit A", vec![Edit::set("/points", json!(12))]).unwrap();
        p.save();
        write(&m, "ships/Ship_A2/model.glb", "own model");
        p.do_edits(&ship_rel("Ship_A2"), "Edit again", vec![Edit::set("/points", json!(13))]).unwrap();
        // one of your game's ships, even changed by the mod, is never deleted
        assert!(!can_delete(&p, "Ship_A") && !can_delete(&p, "Ship_B") && !can_delete(&p, "Nope"));
        assert_eq!(delete_ship(&mut p, "Ship_A").unwrap_err(), ORIGINAL_NOT_DELETED);
        assert!(p.delete_own_folder("ships/Ship_A").is_err(), "the project refuses a folder your game has too");
        assert!(m.join(ship_rel("Ship_A")).is_file(), "the mod's change to the original is kept");
        // the ship only the mod has
        assert!(can_delete(&p, "Ship_A2"));
        let c = delete_confirm(&p, "Ship_A2");
        assert_eq!((c.title.as_str(), c.folder.as_str()), ("Delete ship Ship_A2?", "ships/Ship_A2"));
        assert_eq!(c.files, ["ships/Ship_A2/model.glb", "ships/Ship_A2/ship.json"]);
        assert_eq!(c.notes, ["Its unsaved changes are dropped too."]);
        assert!(c.dependants.is_empty(), "{:?}", c.dependants);
        let files = delete_ship(&mut p, "Ship_A2").unwrap();
        assert_eq!(files, c.files);
        assert_eq!(deleted_status("Ship_A2", &files), "Deleted ship Ship_A2: removed ships/Ship_A2 from the mod (2 files).");
        assert!(!m.join("ships/Ship_A2").exists() && p.doc(&ship_rel("Ship_A2")).is_none());
        assert!(!p.dirty_rels().contains(&ship_rel("Ship_A2")));
        assert!(!project_ship_ids(&p).contains(&"Ship_A2".to_string()), "gone from the list");
        assert!(p.poll().iter().all(|n| !n.text.contains("mod folder changed")), "the editor's own delete is not announced");
        // undo takes back only what is left: the original ship's edit; the deleted ship does not come back
        assert_eq!(p.undo_label(), Some("Edit A"));
        while p.undo().is_some() {}
        while p.redo().is_some() {}
        assert!(p.doc(&ship_rel("Ship_A2")).is_none() && !m.join("ships/Ship_A2").exists());
        assert_eq!(snapshot(&assets), before, "the import is untouched");
        drop(p);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn with_no_import_a_file_extending_its_own_id_is_an_original_ship() {
        let (root, _, m) = setup("delete-noimport");
        write(&m, "ships/Ship_A/ship.json", r#"{"extends": "Ship_A", "points": 3}"#);
        write(&m, "ships/Mine/ship.json", r#"{"points": 3}"#);
        let p = Project::open(&m, None).unwrap();
        assert!(is_original_ship(&p, "Ship_A") && !can_delete(&p, "Ship_A"));
        assert!(!is_original_ship(&p, "Mine") && can_delete(&p, "Mine"));
        let (original, deletable) = original_and_deletable(&p);
        assert!(original.contains("Ship_A") && !deletable.contains("Ship_A") && deletable.contains("Mine"));
        drop(p);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_ship_never_saved_is_dropped_without_a_file() {
        let (root, assets, m) = setup("delete-new");
        let mut p = Project::open(&m, Some(assets)).unwrap();
        new_ship_extending(&mut p, "Ship_N", "Ship_B").unwrap();
        assert!(can_delete(&p, "Ship_N"));
        let c = delete_confirm(&p, "Ship_N");
        assert!(c.files.is_empty() && c.notes.is_empty());
        assert!(delete_ship(&mut p, "Ship_N").unwrap().is_empty());
        assert_eq!(deleted_status("Ship_N", &[]), "Deleted the new ship Ship_N (it was never saved).");
        assert!(p.doc(&ship_rel("Ship_N")).is_none() && p.dirty_rels().is_empty() && !m.join("ships").exists());
        drop(p);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn what_uses_a_ship_is_named_and_left_alone() {
        let (root, assets, m) = setup("delete-deps");
        let mut p = Project::open(&m, Some(assets)).unwrap();
        new_ship_extending(&mut p, "Ship_A2", "Ship_A").unwrap();
        p.do_edits(&ship_rel("Ship_A2"), "Edit", vec![Edit::set("/points", json!(11))]).unwrap();
        p.save();
        // a saved ship that names its model and geometry, an unsaved one based on it, a mission that places it twice
        write(&m, "ships/Ship_M/ship.json", r#"{"extends": "Ship_B", "model": "Ship_A2", "geometry": "Ship_A2"}"#);
        write(&m, "maps/m/mission.json", r#"{"players": ["P"], "ships": [{"id": 1, "type": "Ship_A2"}, {"id": 2, "type": "Ship_A2"}, {"id": 3, "type": "Ship_B"}]}"#);
        // a mission the overlay refuses (it extends a map nobody has) still counts: the check does not fail open
        write(&m, "maps/broken/mission.json", r#"{"extends": "nowhere", "ships": [{"id": 1, "type": "Ship_A2"}]}"#);
        p.rebuild().unwrap();
        new_ship_extending(&mut p, "Ship_A3", "Ship_A2").unwrap();
        let deps = ship_dependants(&p, "Ship_A2");
        assert_eq!(deps, ["Ship Ship_A3 is based on it", "Ship Ship_M uses its model and uses its geometry", "Mission broken places it (1 ship)", "Mission m places it (2 ships)"]);
        assert!(ship_dependants(&p, "Ship_M").is_empty());
        delete_ship(&mut p, "Ship_A2").unwrap();
        assert!(m.join("ships/Ship_M/ship.json").is_file() && m.join("maps/m/mission.json").is_file(), "dependants are not deleted");
        assert!(p.doc(&ship_rel("Ship_A3")).is_some(), "nor dropped");
        drop(p);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn after_a_delete_the_neighbour_is_selected_and_the_view_lets_go() {
        let ids: Vec<String> = ["A", "B", "C"].iter().map(|s| s.to_string()).collect();
        assert_eq!((neighbour(&ids, "B").as_deref(), neighbour(&ids, "C").as_deref(), neighbour(&ids[..1], "A")), (Some("C"), Some("B"), None));
        let (root, assets, m) = setup("delete-view");
        let mut p = Project::open(&m, Some(assets)).unwrap();
        new_ship_extending(&mut p, "Ship_N", "Ship_A").unwrap();
        let (mut view, mut link) = (ShipView::default(), Linked::default());
        show_in_3d(&p, "Ship_N", &mut view, &mut link).unwrap();
        let mut st = State::default();
        delete_ship(&mut p, "Ship_N").unwrap();
        release_view(&mut st, &mut view, &mut link);
        assert_eq!(link.rel.as_deref(), Some(ship_rel("Ship_N").as_str()), "nothing released: nothing asked");
        st.released = Some(ship_rel("Ship_N"));
        release_view(&mut st, &mut view, &mut link);
        assert!(link.rel.is_none() && view.ship_id.is_empty() && st.released.is_none());
        drop(p);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_reference_is_the_base_a_picked_ship_or_the_import() {
        let (root, assets, m) = setup("ref");
        let mut p = Project::open(&m, Some(assets)).unwrap();
        p.open_doc(&ship_rel("Ship_A")).unwrap();
        p.do_edits(&ship_rel("Ship_A"), "Edit", vec![Edit::set("/points", json!(12)), Edit::set("/guns/M2", json!({"gun": "G2", "arc_deg": 30}))]).unwrap();
        let doc = p.doc(&ship_rel("Ship_A")).unwrap().clone();
        let base = reference_ship(&p, &doc, "").unwrap();
        let rows = compare::compare(&doc.edited, &base);
        let find = |l: &str| rows.iter().find(|r| r.label == l).unwrap().diff.clone();
        assert_eq!((find("Points").as_str(), find("Gun mounts").as_str(), find("Max speed").as_str()), ("+2", "+1", "same"));
        assert_eq!(reference_ship(&p, &doc, "Ship_B").unwrap()["points"], 5);
        assert!(reference_ship(&p, &doc, "Nope").is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn focus_from_the_problems_list_selects_the_ship_and_the_field() {
        let mut st = State::default();
        assert!(!st.take_focus(&Focus { rel: "data/weapons/guns.json".into(), pointer: "/G/range".into() }));
        assert!(st.take_focus(&Focus { rel: ship_rel("Ship_A"), pointer: "/guns/M1/arc_deg".into() }));
        assert_eq!((st.selected.as_deref(), st.focus.as_deref()), (Some("Ship_A"), Some("/guns/M1/arc_deg")));
    }

    #[test]
    fn the_form_schema_has_no_merge_keywords() {
        let full = project_panel::schema_named("ship.schema.json");
        assert!(full["properties"].get("extends").is_some(), "the engine's schema has them");
        let f = form_schema(full);
        assert!(f["properties"].get("extends").is_none() && f["properties"].get("set").is_none());
        assert!(f["properties"].get("points").is_some());
        // a file that has them is not flagged as having unknown keys by the form (the engine's own schema knows them)
        assert!(openprocyon::authoring::unknown_keys(&project_panel::schema_named("ship.schema.json"), &serde_json::json!({"extends": "X"})).is_empty());
    }
}
