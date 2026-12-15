//! The "Weapons" tab: the entries of `data/weapons/guns.json` and `bullets.json` (merged-path files: the mod's file holds only the
//! entries and keys it changes, which the project's save computes), one entry's schema form, new and duplicated entries, and a
//! bullet picker for a gun's `BulletTypeName_*` fields. The pure parts (entry sub-schema, pointer prefixing, rows) are tested headless.

use bevy::prelude::Resource;
use bevy_egui::egui;
use serde_json::{Value, json};

use crate::edit::{Edit, escape, tokens};
use crate::form::FieldNote;
use crate::project::{Doc, Project};
use crate::project_panel::{self, Focus};

/// Which of the two weapon tables is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Table {
    #[default]
    Guns,
    Bullets,
}

impl Table {
    /// The file, relative to the mod folder.
    pub fn rel(self) -> &'static str {
        match self {
            Table::Guns => "data/weapons/guns.json",
            Table::Bullets => "data/weapons/bullets.json",
        }
    }

    /// The engine's schema file for it.
    pub fn schema_name(self) -> &'static str {
        match self {
            Table::Guns => "guns.schema.json",
            Table::Bullets => "bullets.schema.json",
        }
    }

    /// The word for one entry.
    pub fn word(self) -> &'static str {
        match self {
            Table::Guns => "gun",
            Table::Bullets => "bullet",
        }
    }

    /// The table a finding's file is.
    pub fn of_file(rel: &str) -> Option<Table> {
        [Table::Guns, Table::Bullets].into_iter().find(|t| t.rel() == rel)
    }
}

/// The schema of ONE entry of a table whose schema is a map (`additionalProperties`): the schema document with its root replaced by
/// the entry node, keeping `$defs` so `$ref`s still resolve. `Null` when the schema has no entry schema.
pub fn entry_schema(table_schema: &Value) -> Value {
    let Some(entry) = table_schema.get("additionalProperties").filter(|e| e.is_object()) else { return Value::Null };
    let mut out = serde_json::Map::new();
    for key in ["$schema", "$defs", "definitions"] {
        if let Some(v) = table_schema.get(key) {
            out.insert(key.into(), v.clone());
        }
    }
    out.extend(entry.as_object().cloned().unwrap_or_default());
    Value::Object(out)
}

/// The schema the form of one entry of `table` is drawn with: [`entry_schema`] (the engine's schema carries the form's sections).
pub fn form_schema(table: Table) -> Value {
    entry_schema(&project_panel::schema_named(table.schema_name()))
}

/// Edits relative to the entry `name` turned into edits of the table: every pointer gets `/<escaped name>` in front.
pub fn prefix_edits(name: &str, edits: Vec<Edit>) -> Vec<Edit> {
    edits.iter().map(|e| crate::ships_panel::prefixed(name, e)).collect()
}

/// The findings (pointers into the table) that are about entry `name`, with the entry's pointer taken off the front.
pub fn entry_notes(notes: &[FieldNote], name: &str) -> Vec<FieldNote> {
    let prefix = format!("/{}", escape(name));
    notes
        .iter()
        .filter_map(|n| {
            let rest = n.pointer.strip_prefix(&prefix)?;
            (rest.is_empty() || rest.starts_with('/')).then(|| FieldNote { pointer: rest.to_string(), level: n.level, message: n.message.clone() })
        })
        .collect()
}

/// A finding's JSON pointer split into the entry name and the pointer inside it (`""` for the whole entry).
pub fn split_focus(ptr: &str) -> Option<(String, String)> {
    let toks = tokens(ptr);
    let (name, rest) = toks.split_first()?;
    Some((name.clone(), crate::edit::pointer(rest)))
}

/// One line of an entry list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntryRow {
    pub name: String,
    /// The mod changes this entry against what is below it (the import), or adds it.
    pub changed: bool,
    pub added: bool,
}

impl EntryRow {
    /// The tag shown after the name, like the ship list's: `[added]` (the import has no such entry), `[changed]` (the mod changes it)
    /// or `[original]` (the import's entry as it is).
    pub fn tag(&self) -> &'static str {
        if self.added {
            "[added]"
        } else if self.changed {
            "[changed]"
        } else {
            "[original]"
        }
    }
}

/// The entries of the table document `doc`, in file order, filtered by `filter` (case-insensitive part of the name). An entry is
/// `changed` when its edited value differs from the base's, `added` when the base has none.
pub fn entry_rows(doc: &Doc, filter: &str) -> Vec<EntryRow> {
    let filter = filter.trim().to_lowercase();
    let Some(map) = doc.edited.as_object() else { return vec![] };
    map.iter()
        .filter(|(k, _)| !k.starts_with('$') && (filter.is_empty() || k.to_lowercase().contains(&filter)))
        .map(|(k, v)| {
            let base = doc.base.get(k);
            EntryRow { name: k.clone(), changed: base != Some(v), added: base.is_none() }
        })
        .collect()
}

/// The edit that adds the entry `name` based on `parent` (a new gun or bullet, or a duplicate): `{"extends": "<parent>"}` and nothing
/// else, so the entry inherits every value of its parent, a later change of the parent included, and the mod saves only what is
/// changed in it. Refused for an empty or existing name, or a parent `table` does not have.
pub fn based_on_edits(table: &Value, name: &str, parent: &str) -> Result<Vec<Edit>, String> {
    let name = check_new_name(table, name)?;
    if parent.is_empty() {
        return Err(format!("Pick the entry '{name}' is based on."));
    }
    if table.get(parent).is_none() || parent.starts_with('$') {
        return Err(format!("'{parent}' is not in the table."));
    }
    Ok(vec![Edit::set(format!("/{}", escape(name)), json!({ "extends": parent }))])
}

/// `name` trimmed, refused when empty, starting with '$' (the engine's schema keys) or already an entry of `table`. The new-entry
/// row shows the refusal as the name is typed.
fn check_new_name<'a>(table: &Value, name: &'a str) -> Result<&'a str, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Give the new entry a name.".into());
    }
    if name.starts_with('$') {
        return Err("A name cannot start with '$'.".into());
    }
    if table.get(name).is_some() {
        return Err(format!("'{name}' exists already."));
    }
    Ok(name)
}

/// The edit that adds `new` as a copy of the entry `from`: an entry based on it ([`based_on_edits`]), for an original entry and the
/// mod's own alike, so the copy carries none of the game's data and a later change of `from` flows through to it.
pub fn duplicate_edits(table: &Value, from: &str, new: &str) -> Result<Vec<Edit>, String> {
    if table.get(from).is_none() {
        return Err(format!("'{from}' is not in the table."));
    }
    based_on_edits(table, new, from)
}

/// The parent an entry names (`extends`), if any.
pub fn parent_of(entry: &Value) -> Option<&str> {
    entry.get("extends").and_then(Value::as_str)
}

/// The entries of `table` (in file order) that the entry `name` may be based on: every entry but `name` itself and those based on
/// it, directly or through others (the engine refuses a circle). With `name` `None` (a new entry): every entry.
pub fn parent_choices(table: &Value, name: Option<&str>) -> Vec<String> {
    let Some(map) = table.as_object() else { return vec![] };
    let leads_to_name = |start: &str| {
        let mut at = start;
        let mut seen = 0;
        loop {
            if Some(at) == name {
                return true;
            }
            match map.get(at).and_then(parent_of) {
                Some(p) if seen < map.len() => {
                    at = p;
                    seen += 1;
                }
                _ => return false,
            }
        }
    };
    map.keys().filter(|k| !k.starts_with('$') && !leads_to_name(k)).cloned().collect()
}

/// What the form of the entry `name` of `doc` shows and compares with: the entry as the game reads it (its `extends` resolved), and
/// what it is laid over: for an entry based on another, that parent as the game reads it (and its name); for an original entry, the
/// import's; for a whole entry of the mod, nothing.
pub struct EntryView {
    pub shown: Value,
    pub base: Option<Value>,
    pub parent: Option<String>,
}

/// The [`EntryView`] of the entry `name` of `doc`, an open table of `project`, resolved by [`Project::table`] (the engine's), the
/// read the 3D view and the Ships form use too (#78). The table is memoised by the project's cache key ([`crate::memo`]): the form
/// asks every frame, and an open table is laid over the import's file, read from disk.
pub fn entry_view(project: &Project, doc: &Doc, name: &str) -> EntryView {
    thread_local! {
        static MEMO: crate::memo::Memo<(crate::project::CacheKey, String), std::rc::Rc<Value>> = Default::default();
    }
    let raw = doc.edited.get(name).cloned().unwrap_or(Value::Null);
    match parent_of(&raw).map(str::to_string) {
        Some(p) => {
            let table = MEMO.with(|m| m.get((project.cache_key(), doc.rel.clone()), || std::rc::Rc::new(project.table(&doc.rel))));
            let shown = table.get(name).cloned().unwrap_or(raw);
            EntryView { shown, base: table.get(&p).cloned(), parent: Some(p) }
        }
        None => EntryView { shown: raw, base: doc.base.get(name).cloned(), parent: None },
    }
}

/// The form's `edits` of an entry based on `parent` (pointers inside the entry, made against `shown`, the entry as the game reads it)
/// turned into edits of the entry as written, `raw`: what differs from `parent_value` (the parent as the game reads it) is written,
/// what equals it is left out (the project's diff, as for a ship that extends another). Returns the edits (pointers inside the entry,
/// one per top-level key that changes, an inherited key removed going in the entry's `unset`) and the diff's warnings.
pub fn based_on_form_edits(raw: &Value, shown: &Value, parent: &str, parent_value: &Value, edits: &[Edit]) -> Result<(Vec<Edit>, Vec<String>), String> {
    let mut next = shown.clone();
    for e in edits {
        crate::edit::apply(&mut next, e)?;
    }
    let diff = crate::project::diff::compute(crate::project::DocKind::Extends, parent_value, &next, raw, Some(parent));
    let new_raw = diff.file.unwrap_or_else(|| json!({ "extends": parent }));
    let (old, new) = (raw.as_object().cloned().unwrap_or_default(), new_raw.as_object().cloned().unwrap_or_default());
    let mut out: Vec<Edit> = old.keys().filter(|k| !new.contains_key(*k)).map(|k| Edit::remove(format!("/{}", escape(k)))).collect();
    out.extend(new.iter().filter(|(k, v)| old.get(*k) != Some(*v)).map(|(k, v)| Edit::set(format!("/{}", escape(k)), v.clone())));
    Ok((out, diff.warnings))
}

/// What else uses the entry `name` of `table`, in the game the mod makes (the import under the mod, with the mod's unsaved edits,
/// unsaved new ship classes and maps included), one sentence each: the engine's list (`authoring::weapon_users_among`: mounts, guns
/// firing it, missions' Arms screens, mines laid by maps and rules, dragons, entries based on it, the computer captains' gun list) in
/// words. An entry something uses cannot be deleted: the game would refuse the mod.
pub fn users(project: &Project, table: Table, name: &str) -> Vec<String> {
    use openprocyon::authoring::{WeaponTable, WeaponUseKind as K, weapon_users_among};
    let read = |rel: &str| project.doc(rel).map(|d| d.edited.clone());
    let wt = match table {
        Table::Guns => WeaponTable::Guns,
        Table::Bullets => WeaponTable::Bullets,
    };
    // the classes and maps the unsaved ones included: one the mod made but has not saved has no folder in the overlay yet (the engine
    // counts an id that is also a folder once)
    let (classes, maps) = (crate::ships_panel::project_ship_ids(project), project.own_map_ids());
    let found = weapon_users_among(&project.root, &read, &classes, &maps, wt, name);
    let last = |ptr: &str| tokens(ptr).last().cloned().unwrap_or_default();
    // the bullets as the game reads them (`extends` resolved), for how a bullet splits into this one; read only when one does
    let bullets_read = if found.iter().any(|u| u.kind == K::Cluster) { project.table(Table::Bullets.rel()) } else { Value::Null };
    let mission = |file: &str, id: &str| if file.ends_with("script.json") { format!("The skirmish script of map {id}") } else { format!("Mission {id}") };
    let mut out: Vec<String> = vec![];
    let mut mounts: Vec<(String, Vec<String>)> = vec![];
    let mut fires: Vec<(String, Vec<String>)> = vec![];
    for u in &found {
        let line = match u.kind {
            K::Mount => {
                match mounts.iter_mut().find(|(o, _)| *o == u.owner) {
                    Some((_, l)) => l.push(tokens(&u.pointer).get(1).cloned().unwrap_or_default()),
                    None => mounts.push((u.owner.clone(), vec![tokens(&u.pointer).get(1).cloned().unwrap_or_default()])),
                }
                continue;
            }
            K::Fires => {
                let key = last(&u.pointer);
                let how = if openprocyon::authoring::BULLET_KEYS.contains(&key.as_str()) { bullet_word(&key) } else { "inherited from the gun it is based on".into() };
                match fires.iter_mut().find(|(o, _)| *o == u.owner) {
                    Some((_, l)) => l.push(how),
                    None => fires.push((u.owner.clone(), vec![how])),
                }
                continue;
            }
            K::ArmsPool => format!("{} offers it on the Arms screen", mission(&u.file, &u.owner)),
            K::Dragon => format!("{}: its dragons breathe it", mission(&u.file, &u.owner)),
            K::Mine => format!("Map {} lays it as a mine", u.owner),
            K::RuleMine => format!("{} lays it as mines (a Place Mines action)", mission(&u.file, &u.owner)),
            K::Extends => format!("{} {} is based on it", capitalised(table.word()), u.owner),
            // a `cluster` entry names it (written in the bullet, or inherited from the bullet it is based on: the engine's pointer is
            // then the entry); else the bullet's `kind` NovaMortar splits into it, as it has no `cluster` list
            K::Cluster => {
                let how = if u.pointer.ends_with("/bullet") {
                    "its cluster list"
                } else if bullets_read.get(&u.owner).is_some_and(|b| b.get("cluster").is_some_and(Value::is_array)) {
                    "the cluster list of the bullet it is based on"
                } else {
                    "its kind NovaMortar, which has no cluster list"
                };
                format!("Bullet {} splits into it ({how})", u.owner)
            }
            K::ComputerGuns => "The computer captains' gun list (data/ai/weapons.json) names it".to_string(),
        };
        if !out.contains(&line) {
            out.push(line);
        }
    }
    let mut lines: Vec<String> = mounts
        .into_iter()
        .map(|(id, mut m)| {
            m.sort();
            let m: Vec<&str> = m.iter().map(String::as_str).collect();
            format!("Ship {id} fits it on {} {}", if m.len() == 1 { "mount" } else { "mounts" }, crate::delete::and_list(&m))
        })
        .collect();
    lines.extend(fires.into_iter().map(|(gun, how)| format!("Gun {gun} fires it ({})", how.join(", "))));
    lines.extend(out);
    lines
}

/// [`users`], memoised by the project's cache key (the tab lists them under the entry's name every frame, and the engine reads the
/// overlay's ships and maps for them).
fn users_memo(project: &Project, table: Table, name: &str) -> Vec<String> {
    thread_local! {
        static MEMO: crate::memo::Memo<(crate::project::CacheKey, Table, String), Vec<String>> = Default::default();
    }
    MEMO.with(|m| m.get((project.cache_key(), table, name.to_string()), || users(project, table, name)))
}

/// What the engine fills in for the keys the gun `name` leaves out (the guns schema's `x-default-from`: the engine's `GUN_FILLS`),
/// as `(pointer inside the entry, value)`, for the form to show ([`crate::form::FormCtx::derived`]). `guns` and `bullets` are the
/// tables as written (entries' `extends` not resolved: the engine reads a variant's name-rule defaults from its root's name,
/// `rule_names`). Read with the loader's own steps (`rule_names`, `resolve_entries`, `gun_from_entry`, `bullet_from_entry`,
/// `link_bullets`), so a variant shows its parent's icon and its own name, as the game does. Empty when the gun does not read (a
/// new whole gun that misses required fields).
/// PROVISIONAL: the engine has no `authoring` call for a gun's filled-in values yet; the key-to-field match below is the only part
/// written here and should move to the engine (proposed with #107).
pub fn gun_fills(guns: &Value, bullets: &Value, name: &str) -> Vec<(String, Value)> {
    use openprocyon::data;
    use std::collections::HashMap;
    let Some(mut entries) = guns.as_object().cloned() else { return vec![] };
    let rules = data::rule_names(&entries);
    data::resolve_entries(data::GUNS, &mut entries);
    let (Some(v), Some(rule)) = (entries.get(name), rules.get(name)) else { return vec![] };
    let Ok(gun) = data::gun_from_entry(name, rule, v.clone()) else { return vec![] };
    let bullet = gun.bullet.clone();
    let mut one = HashMap::from([(name.to_string(), gun)]);
    if let Some(mut b) = bullets.as_object().cloned() {
        let rules = data::rule_names(&b);
        data::resolve_entries(data::BULLETS, &mut b);
        if let (Some(v), Some(rule)) = (b.get(&bullet), rules.get(&bullet))
            && let Ok(def) = data::bullet_from_entry(&bullet, rule, v.clone())
        {
            data::link_bullets(&mut one, &HashMap::from([(bullet, def)]));
        }
    }
    let g = &one[name];
    data::GUN_FILLS
        .iter()
        .filter_map(|(key, _)| {
            let v = match *key {
                "icon" => json!(g.icon),
                "display_name" => json!(g.display_name),
                "lob_cursor" => json!(g.lob_cursor.as_ref()?),
                "lob_marker" => json!(g.lob_marker.as_ref()?),
                "Can Be Fired While Cloaked" => json!(g.cloak_fire),
                _ => return None,
            };
            Some((format!("/{}", escape(key)), v))
        })
        .collect()
}

/// What [`gun_fills`] is memoised by: the project's cache key (any edit), or with no mod open the import's two tables (the same
/// [`crate::ships_panel::retail_file`] reads, which it reads again only when the file changes); and the gun.
type FillsKey = (Option<crate::project::CacheKey>, Option<Same>, Option<Same>, String);

/// A table read by [`crate::ships_panel::retail_file`], equal only to the same read (held, so its address is not reused).
#[derive(Clone)]
struct Same(std::rc::Rc<Value>);

impl PartialEq for Same {
    fn eq(&self, other: &Self) -> bool {
        std::rc::Rc::ptr_eq(&self.0, &other.0)
    }
}

/// [`gun_fills`] memoised by `key`: the form asks every frame.
fn gun_fills_memo(key: FillsKey, guns: &Value, bullets: &Value) -> Vec<(String, Value)> {
    thread_local! {
        static MEMO: crate::memo::Memo<FillsKey, Vec<(String, Value)>> = Default::default();
    }
    let name = key.3.clone();
    MEMO.with(|m| m.get(key, || gun_fills(guns, bullets, &name)))
}

/// The tab's "Used by" list of an entry: what [`users`] found, collapsed under its count.
fn used_by(ui: &mut egui::Ui, lines: &[String], id: egui::Id) {
    if lines.is_empty() {
        ui.weak("Nothing else uses it.");
        return;
    }
    egui::CollapsingHeader::new(format!("Used by ({})", lines.len())).id_salt(id).show(ui, |ui| {
        for l in lines {
            ui.label(l);
        }
    });
}

fn capitalised(word: &str) -> String {
    let mut c = word.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// The edit that deletes the entry `name`, which only the mod has: refused for an original entry (Revert takes the mod's change of
/// it back) and while anything uses it ([`users`]), with the list.
pub fn delete_edits(project: &Project, table: Table, name: &str) -> Result<Vec<Edit>, String> {
    let doc = project.doc(table.rel()).ok_or_else(|| format!("{} is not open", table.rel()))?;
    if doc.edited.get(name).is_none() {
        return Err(format!("'{name}' is not in the table."));
    }
    if doc.base.get(name).is_some() {
        return Err(format!("{name} is an original {} of your game: it cannot be deleted (Revert takes the mod's change of it back).", table.word()));
    }
    let users = users(project, table, name);
    if !users.is_empty() {
        return Err(format!("{name} cannot be deleted while it is used: the game would refuse the mod. {}.", users.join("; ")));
    }
    // the whole table without the entry, so Undo puts it back at its place (a plain remove is undone at the end of the table)
    Ok(crate::form::model::map_remove("", &doc.edited, name))
}

/// The keys of an entry that name a bullet that the tab draws as pickers: the engine's `authoring::BULLET_KEYS`, the first (the bullet
/// it fires) always, the others when the entry has them.
pub fn bullet_fields(gun: &Value) -> Vec<String> {
    let keys = openprocyon::authoring::BULLET_KEYS;
    keys.iter().enumerate().filter(|(i, k)| *i == 0 || gun.get(**k).is_some()).map(|(_, k)| k.to_string()).collect()
}

/// The pointers (inside the entry) of the fields the tab draws itself as pickers, so the form leaves them out: a gun's bullet fields
/// and the entry's parent (`extends`, picked from the table's entries); and `set` and `unset`, which the tab's save of an entry based
/// on another writes itself.
pub fn hidden_fields(table: Table, entry: &Value) -> Vec<String> {
    let mut out: Vec<String> = if table == Table::Guns { bullet_fields(entry).iter().map(|k| format!("/{}", escape(k))).collect() } else { vec![] };
    out.extend(["/extends", "/set", "/unset"].map(String::from));
    out
}

/// The label and hover text of the parent picker: the engine schema's title ("Based on") and description of `extends`.
pub fn parent_label(schema: &Value) -> (String, String) {
    let node = crate::form::model::Node::from_schema(schema);
    match node.at("/extends") {
        Some(n) if !n.title.is_empty() => (n.title.clone(), n.description.clone()),
        Some(n) => ("extends".into(), n.description.clone()),
        None => ("extends".into(), String::new()),
    }
}

/// The label of the bullet picker `key`: the key, with the required mark (tinted while no bullet is picked) when `required` (the
/// pointers a new entry must set) lists it.
pub fn bullet_label(key: &str, current: &str, required: &[String]) -> egui::RichText {
    let text = bullet_word(key);
    if !required.iter().any(|r| *r == format!("/{}", escape(key))) {
        return egui::RichText::new(text);
    }
    let rich = egui::RichText::new(format!("{text} {}", crate::form::widgets::REQUIRED_MARK));
    if current.is_empty() { rich.color(crate::theme::WARNING) } else { rich }
}

/// The visible name of bullet field `key`: "Bullet" for the primary one, "Bullet (<rest of the key>)" for another (the key itself is the
/// label's hover text).
pub fn bullet_word(key: &str) -> String {
    match key.strip_prefix("BulletTypeName").map(|r| r.trim_start_matches('_')) {
        Some("Primary") => "Bullet".into(),
        Some(rest) if !rest.is_empty() => format!("Bullet ({rest})"),
        _ => key.to_string(),
    }
}

/// The edit that sets bullet field `key` of gun `gun` to `bullet`.
pub fn bullet_pick_edit(gun: &str, key: &str, bullet: &str) -> Edit {
    Edit::set(format!("/{}/{}", escape(gun), escape(key)), json!(bullet))
}

/// The edits of a bullet pick in the form of gun `gun` shown as `view` (written as `raw`): for a gun based on another, through the
/// diff against its parent, as every other field ([`based_on_form_edits`]), so a pick equal to the parent's is left out and the gun
/// inherits the parent's bullet again; otherwise [`bullet_pick_edit`]. With the edits, the warnings [`based_on_form_edits`] gives.
pub fn bullet_pick_edits(view: &EntryView, raw: &Value, gun: &str, key: &str, bullet: &str) -> Result<(Vec<Edit>, Vec<String>), String> {
    match (&view.parent, &view.base) {
        (Some(p), Some(pv)) => {
            let (e, warnings) = based_on_form_edits(raw, &view.shown, p, pv, &[Edit::set(format!("/{}", escape(key)), json!(bullet))])?;
            Ok((prefix_edits(gun, e), warnings))
        }
        _ => Ok((vec![bullet_pick_edit(gun, key, bullet)], vec![])),
    }
}

/// The tab's own state.
#[derive(Resource, Default)]
pub struct State {
    pub table: Table,
    pub selected: Option<String>,
    filter: String,
    new_names: [String; 2],
    /// The "Based on" pick of the new-entry row, one per table.
    new_parents: [String; 2],
    /// The list's Duplicate filled the new-entry row this frame: its name box takes the focus.
    focus_name: bool,
    /// The entry asked about in the delete window: (table, name, what uses it).
    confirm: Option<(Table, String, Vec<String>)>,
    /// The last action's message; the editor moves it to the window's status line.
    pub status: String,
    focus: Option<String>,
    schemas: Option<[Value; 2]>,
}

impl State {
    /// Forgets the selected entry (another mod was opened: its form is not the new mod's).
    pub fn forget(&mut self) {
        self.selected = None;
        self.focus = None;
        self.status.clear();
        self.confirm = None;
        self.new_parents = Default::default();
        self.new_names = Default::default();
    }

    /// The name box of the table that is shown: guns and bullets each keep their own text.
    pub fn new_name(&mut self) -> &mut String {
        &mut self.new_names[self.table as usize]
    }

    /// The entry the new entry of the table that is shown is based on.
    pub fn new_parent(&mut self) -> &mut String {
        &mut self.new_parents[self.table as usize]
    }

    /// A click in the problems list: selects the entry and sets the field to focus. Returns whether the file is a weapon table.
    pub fn take_focus(&mut self, focus: &Focus) -> bool {
        let Some(table) = Table::of_file(&focus.rel) else { return false };
        self.table = table;
        match split_focus(&focus.pointer) {
            Some((name, rest)) => {
                self.selected = Some(name);
                self.focus = Some(rest);
            }
            None => self.focus = None,
        }
        true
    }
}

/// Draws the Weapons tab.
pub fn tab(ui: &mut egui::Ui, st: &mut State, ps: &mut project_panel::State, focus: &mut Focus, import: Option<&std::path::Path>) {
    ui.heading("Weapons");
    if Table::of_file(&focus.rel).is_some() && st.take_focus(focus) {
        *focus = Focus::default();
    }
    let schemas = st.schemas.get_or_insert_with(|| [Table::Guns, Table::Bullets].map(form_schema)).clone();
    if ps.project.is_none() {
        retail(ui, st, ps, import, &schemas);
        return;
    }
    let Some(project) = &mut ps.project else { return };
    ui.horizontal(|ui| {
        ui.selectable_value(&mut st.table, Table::Guns, "Guns");
        ui.selectable_value(&mut st.table, Table::Bullets, "Bullets");
    });
    let table = st.table;
    let rel = table.rel();
    let i = match project.open_doc(rel) {
        Ok(i) => i,
        Err(e) => {
            ui.colored_label(crate::theme::DANGER, e);
            return;
        }
    };
    let bullets: Vec<String> = match project.open_doc(Table::Bullets.rel()) {
        Ok(b) => project.docs[b].edited.as_object().map(|m| m.keys().filter(|k| !k.starts_with('$')).cloned().collect()).unwrap_or_default(),
        Err(_) => vec![],
    };
    let notes = project_panel::notes_for(&ps.findings, rel);
    let mut revert: Option<Option<String>> = None;
    ui.weak(format!("All {}s are saved in one file{}", table.word(), if project.docs[i].dirty { " (unsaved)" } else { "" })).on_hover_text(rel);
    if !project.docs[i].base.is_null() {
        // above the list, always drawn: it does not move when an entry is reverted
        if ui
            .add_enabled(project.docs[i].can_revert(), egui::Button::new(format!("Revert all {}s to original", table.word())))
            .on_disabled_hover_text("Nothing to revert: the mod changes nothing in this table yet.")
            .on_hover_text("Take every change of the mod in this table back (one undo step); saving deletes the file when nothing is left")
            .clicked()
        {
            revert = Some(None);
        }
    }
    // The list and the new-entry controls on the left, the entry's form on the right, each in its own scroll area at the height
    // left in the window.
    let mut edits: Vec<Edit> = vec![];
    let mut label = String::new();
    let mut typing = false;
    let mut ask_delete: Option<String> = None;
    let height = (crate::ships_panel::remaining_height(ui) - 8.0).max(300.0);
    let list_width = 300.0f32.min(ui.available_width() * 0.4);
    let (parent_word, parent_hover) = parent_label(&schemas[table as usize]);
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(egui::vec2(list_width, height), egui::Layout::top_down(egui::Align::Min), |ui| {
            let rows = entry_rows(&project.docs[i], "");
            let list: Vec<crate::entity_list::Row> =
                rows.iter().map(|r| crate::entity_list::Row { id: &r.name, tag: r.tag().trim_matches(['[', ']']), unsaved: false, deletable: r.added }).collect();
            let hover = "A new entry based on this one: fills the new-entry row below with a free name to change, and New makes it. It inherits every value, and only what you change in it is saved";
            let delete = format!("Delete {}...", table.word());
            let menu = crate::entity_list::Menu { duplicate: Some(hover), delete: Some(&delete) };
            match crate::entity_list::show(ui, "weapon-list", &list, &mut st.filter, st.selected.as_deref(), (height - 200.0).max(120.0), menu) {
                Some(crate::entity_list::Act::Select(name)) => {
                    st.selected = Some(name);
                    st.focus = None;
                }
                Some(crate::entity_list::Act::Duplicate(from)) => {
                    // fills the new-entry row below (based on `from`, a free name to change); "New ..." makes it
                    let taken: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
                    st.new_names[table as usize] = crate::entity_list::copy_name(&from, "_", &taken);
                    st.new_parents[table as usize] = from.clone();
                    st.focus_name = true;
                    st.status = format!("Name the copy of {from} below, then New {}.", table.word());
                }
                Some(crate::entity_list::Act::Delete(name)) => ask_delete = Some(name),
                None => {}
            }
            let choices = parent_choices(&project.docs[i].edited, None);
            // a pick that is gone (deleted, or undone) is no pick
            if !choices.contains(&st.new_parents[table as usize]) {
                st.new_parents[table as usize].clear();
            }
            ui.horizontal_wrapped(|ui| {
                ui.label("Name");
                let r = ui.add(egui::TextEdit::singleline(&mut st.new_names[table as usize]).id_salt(("new-name", table as usize)));
                if std::mem::take(&mut st.focus_name) {
                    r.request_focus();
                }
            });
            // why the name is refused, shown as it is typed (the button below is greyed out with it)
            let typed = st.new_names[table as usize].trim().to_string();
            let refusal = check_new_name(&project.docs[i].edited, &typed).err();
            if let Some(why) = refusal.as_deref().filter(|_| !typed.is_empty()) {
                ui.colored_label(crate::theme::DANGER, why);
            }
            ui.horizontal_wrapped(|ui| {
                ui.label(&parent_word).on_hover_text(&parent_hover);
                let current = st.new_parents[table as usize].clone();
                egui::ComboBox::from_id_salt(("new-parent", table as usize)).selected_text(if current.is_empty() { "(pick one)" } else { current.as_str() }).show_ui(ui, |ui| {
                    for c in &choices {
                        if ui.selectable_label(*c == current, c).clicked() {
                            st.new_parents[table as usize] = c.clone();
                        }
                    }
                });
            });
            ui.horizontal_wrapped(|ui| {
                let why_not = refusal.clone().or_else(|| st.new_parents[table as usize].is_empty().then(|| "Pick the entry it is based on first.".to_string()));
                if crate::layout::add_unless(ui, why_not.as_deref(), egui::Button::new(format!("New {}", table.word()))).clicked() {
                    let name = typed.clone();
                    match based_on_edits(&project.docs[i].edited, &name, &st.new_parents[table as usize]) {
                        Ok(e) => {
                            edits = e;
                            label = format!("New {} {name}", table.word());
                            st.selected = Some(name);
                            st.new_names[table as usize].clear();
                        }
                        Err(e) => st.status = e,
                    }
                }
                let why_not = refusal.clone().or_else(|| st.selected.is_none().then(|| "Select an entry in the list first.".to_string()));
                if crate::layout::add_unless(ui, why_not.as_deref(), egui::Button::new("Duplicate selected")).clicked()
                    && let Some(from) = st.selected.clone()
                {
                    match duplicate_edits(&project.docs[i].edited, &from, &typed) {
                        Ok(e) => {
                            edits = e;
                            label = format!("Duplicate {from} as {typed}");
                            st.selected = Some(typed.clone());
                            st.new_names[table as usize].clear();
                        }
                        Err(e) => st.status = e,
                    }
                }
            });
            ui.weak(format!("A new {0} starts with every value of the {0} it is based on; change what differs.", table.word()));
        });
        ui.separator();
        let width = ui.available_width();
        ui.allocate_ui_with_layout(egui::vec2(width, height), egui::Layout::top_down(egui::Align::Min), |ui| {
            egui::ScrollArea::vertical().id_salt("weapon-detail").max_height(height).auto_shrink([false, false]).show(ui, |ui| {
                if let Some(name) = st.selected.clone().filter(|n| project.docs[i].edited.get(n).is_some()) {
                    let doc = &project.docs[i];
                    ui.strong(&name);
                    used_by(ui, &users_memo(project, table, &name), egui::Id::new(("weapon users", rel, &name)));
                    let raw = &doc.edited[&name];
                    let view = entry_view(project, doc, &name);
                    let entry = &view.shown;
                    let pointer_of_entry = format!("/{}", escape(&name));
                    // The entry's own button stays where it is (disabled when there is nothing to take back); the file's is above the list.
                    if doc.base.get(&name).is_some() {
                        let changed = doc.base.get(&name).is_some_and(|b| b != raw);
                        if ui
                            .add_enabled(changed, egui::Button::new(format!("Revert {name} to original")))
                            .on_disabled_hover_text("Nothing to revert: this entry is as in the game.")
                            .on_hover_text("Put this entry back to the game's values (one undo step); the mod then holds no change of it")
                            .clicked()
                        {
                            revert = Some(Some(pointer_of_entry.clone()));
                        }
                    } else {
                        // only the mod has it: its parent is picked from the table, and it can be deleted
                        ui.horizontal(|ui| {
                            ui.label(&parent_word).on_hover_text(&parent_hover);
                            let current = parent_of(raw).unwrap_or("").to_string();
                            egui::ComboBox::from_id_salt(("parent-pick", &name))
                                .selected_text(if current.is_empty() { "(none: a whole entry)" } else { current.as_str() })
                                .show_ui(ui, |ui| {
                                    for c in parent_choices(&doc.edited, Some(&name)) {
                                        if ui.selectable_label(c == current, &c).clicked() && c != current {
                                            edits = vec![Edit::set(format!("{pointer_of_entry}/extends"), json!(c))];
                                            label = format!("Edit {name}");
                                        }
                                    }
                                });
                            if ui.button(format!("Delete {}...", table.word())).on_hover_text(format!("Remove {name} from the mod (Undo brings it back)")).clicked() {
                                ask_delete = Some(name.clone());
                            }
                        });
                    }
                    // a whole entry the import does not have must set the engine's required fields (`x-required-new`); one based on
                    // another inherits them
                    let required = if doc.base.get(&name).is_none() && view.parent.is_none() { crate::form::model::required_new(&schemas[table as usize]) } else { vec![] };
                    if table == Table::Guns {
                        for key in bullet_fields(entry) {
                            let current = entry.get(&key).and_then(Value::as_str).unwrap_or("");
                            ui.horizontal(|ui| {
                                ui.label(bullet_label(&key, current, &required)).on_hover_text(&key);
                                egui::ComboBox::from_id_salt(("bullet-pick", &name, &key)).selected_text(if current.is_empty() { "(none)" } else { current }).show_ui(ui, |ui| {
                                    for b in &bullets {
                                        if ui.selectable_label(b == current, b).clicked() && b != current {
                                            match bullet_pick_edits(&view, raw, &name, &key, b) {
                                                Ok((e, warnings)) => {
                                                    edits = e;
                                                    label = format!("Edit {name}");
                                                    if !warnings.is_empty() {
                                                        st.status = warnings.join(" ");
                                                    }
                                                }
                                                Err(e) => st.status = e,
                                            }
                                        }
                                    }
                                });
                            });
                        }
                    }
                    let pointer = st.focus.take();
                    let hidden = hidden_fields(table, entry);
                    let derived = match (table, project.doc(Table::Bullets.rel())) {
                        (Table::Guns, Some(b)) => gun_fills_memo((Some(project.cache_key()), None, None, name.clone()), &doc.edited, &b.edited),
                        _ => vec![],
                    };
                    let ctx = crate::form::FormCtx {
                        base: view.base.as_ref(),
                        findings: &entry_notes(&notes, &name),
                        focus: pointer.as_deref(),
                        hidden: &hidden,
                        choices: &[],
                        add_elsewhere: &[],
                        read_only: false,
                        removes_inherited: view.parent.is_some(),
                        derived: &derived,
                    };
                    let schema = &schemas[table as usize];
                    let (shown, shown_typing) = crate::form::show_typed(ui, schema, entry, &ctx, egui::Id::new(("weapon form", rel, &name)));
                    if !shown.is_empty() {
                        typing = shown_typing;
                        label = format!("Edit {name}");
                        match (&view.parent, &view.base) {
                            // based on another entry: what equals the parent is left out of the entry as written
                            (Some(p), Some(pv)) => match based_on_form_edits(raw, entry, p, pv, &shown) {
                                Ok((e, warnings)) => {
                                    edits = prefix_edits(&name, e);
                                    if !warnings.is_empty() {
                                        st.status = warnings.join(" ");
                                    }
                                }
                                Err(e) => st.status = e,
                            },
                            _ => edits = prefix_edits(&name, shown),
                        }
                    }
                } else {
                    ui.label(format!("Select a {}.", table.word()));
                }
            });
        });
    });
    if let Some(name) = ask_delete {
        st.confirm = Some((table, name.clone(), users(project, table, &name)));
    }
    if let Some(r) = revert {
        let done = match r {
            Some(pointer) => project.revert_at(rel, &pointer),
            None => project.revert_file(rel),
        };
        if let Err(e) = done {
            st.status = e;
        }
    }
    if !edits.is_empty()
        && let Err(e) = project.apply_form(rel, &label, edits, typing)
    {
        st.status = e;
    }
    delete_window(ui.ctx(), st, project);
}

/// Asks [`State::confirm`]'s question: an entry something uses is not deleted (the window lists what uses it and offers only Close);
/// otherwise Delete removes it from the table as one undoable step.
fn delete_window(ctx: &egui::Context, st: &mut State, project: &mut Project) {
    let Some((table, name, users)) = st.confirm.clone() else { return };
    let mut close = false;
    let mut delete = false;
    let modal = egui::Modal::new(egui::Id::new("weapon-delete-confirm")).show(ctx, |ui| {
        ui.set_width(440.0);
        if users.is_empty() {
            ui.heading(format!("Delete {} {name}?", table.word()));
            ui.label(format!("This removes {name} from the mod's {}. Undo brings it back.", table.rel()));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                delete = ui.add(egui::Button::new(egui::RichText::new("Delete").color(crate::theme::DANGER))).clicked();
                close = ui.button("Cancel").clicked();
            });
        } else {
            ui.heading(format!("{name} cannot be deleted"));
            ui.colored_label(crate::theme::WARNING, format!("{} It is used, and the game would refuse the mod without it:", crate::theme::WARNING_MARK));
            for u in &users {
                ui.label(format!("  • {u}"));
            }
            ui.label("Change or remove these first.");
            ui.add_space(8.0);
            close = ui.button("Close").clicked();
        }
    });
    if delete {
        match delete_edits(project, table, &name) {
            Ok(e) => match project.do_step(table.rel(), &format!("Delete {} {name}", table.word()), e) {
                Ok(()) => {
                    if st.selected.as_deref() == Some(name.as_str()) {
                        st.selected = None;
                    }
                    st.status = format!("Deleted {} {name}.", table.word());
                }
                Err(e) => st.status = e,
            },
            Err(e) => st.status = e,
        }
        st.confirm = None;
    } else if close || modal.should_close() {
        st.confirm = None;
    }
}

/// The tab with no mod open: the import's table, read-only (a change needs a mod to be saved in).
fn retail(ui: &mut egui::Ui, st: &mut State, ps: &mut project_panel::State, import: Option<&std::path::Path>, schemas: &[Value; 2]) {
    let Some(import) = import else {
        ui.label("Your game is not imported yet: the Mod tab says how to import it.");
        return;
    };
    project_panel::read_only_bar(ui, ps, "the game's own guns and bullets");
    ui.horizontal(|ui| {
        ui.selectable_value(&mut st.table, Table::Guns, "Guns");
        ui.selectable_value(&mut st.table, Table::Bullets, "Bullets");
    });
    let table = st.table;
    let rel = table.rel();
    let Ok(doc) = crate::ships_panel::retail_file(import, rel) else {
        ui.label(format!("Your game has no {}s.", table.word())).on_hover_text(format!("{rel} is not in the import"));
        return;
    };
    let height = (crate::ships_panel::remaining_height(ui) - 8.0).max(300.0);
    let list_width = 300.0f32.min(ui.available_width() * 0.4);
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(egui::vec2(list_width, height), egui::Layout::top_down(egui::Align::Min), |ui| {
            let names: Vec<&str> = doc.as_object().into_iter().flat_map(|m| m.keys()).map(String::as_str).filter(|k| !k.starts_with('$')).collect();
            // every entry of the import is retail
            let list: Vec<crate::entity_list::Row> = names.iter().map(|k| crate::entity_list::Row { id: k, tag: "original", unsaved: false, deletable: false }).collect();
            if let Some(crate::entity_list::Act::Select(name)) =
                crate::entity_list::show(ui, "weapon-list-retail", &list, &mut st.filter, st.selected.as_deref(), (height - 40.0).max(120.0), Default::default())
            {
                st.selected = Some(name);
                st.focus = None;
            }
        });
        ui.separator();
        let width = ui.available_width();
        ui.allocate_ui_with_layout(egui::vec2(width, height), egui::Layout::top_down(egui::Align::Min), |ui| {
            let Some(name) = st.selected.clone().filter(|n| doc.get(n).is_some()) else {
                ui.label(format!("Select a {}.", table.word()));
                return;
            };
            egui::ScrollArea::vertical().id_salt("weapon-detail-retail").max_height(height).auto_shrink([false, false]).show(ui, |ui| {
                ui.strong(&name);
                let pointer = st.focus.take();
                let derived = match (table, crate::ships_panel::retail_file(import, Table::Bullets.rel())) {
                    (Table::Guns, Ok(b)) => gun_fills_memo((None, Some(Same(doc.clone())), Some(Same(b.clone())), name.clone()), &doc, &b),
                    _ => vec![],
                };
                // no mod: the retail entry is both the base and what is shown, so every field reads "inherited"
                let ctx = crate::form::FormCtx {
                    base: Some(&doc[&name]),
                    findings: &[],
                    focus: pointer.as_deref(),
                    hidden: &[],
                    choices: &[],
                    add_elsewhere: &[],
                    read_only: true,
                    removes_inherited: false,
                    derived: &derived,
                };
                crate::form::show(ui, &schemas[table as usize], &doc[&name], &ctx, egui::Id::new(("weapon form retail", rel, &name)));
            });
        });
    });
}

/// The tab's edits applied through the project, for tests and scripts: `edits` relative to entry `name` of `table`.
pub fn edit_entry(project: &mut Project, table: Table, name: &str, edits: Vec<Edit>) -> Result<(), String> {
    project.do_edits(table.rel(), &format!("Edit {name}"), prefix_edits(name, edits))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::form::model::{Kind, Node};
    use std::path::{Path, PathBuf};

    /// The guns table `doc` as the game reads it, nothing below it (the engine's `resolve_doc`).
    fn resolved(doc: &Value) -> Value {
        openprocyon::authoring::resolve_doc(Path::new("/nonexistent"), "data/weapons/guns.json", doc).unwrap()
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("procyon-editor-weapons-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn write(dir: &Path, rel: &str, text: &str) {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    fn setup(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let root = tmp(name);
        let (assets, m) = (root.join("assets"), root.join("mod"));
        write(&assets, "data/weapons/guns.json", r#"{"Gun_A": {"MuzzleSpeed": 10, "BulletTypeName_Primary": "B1"}, "Gun_B": {"MuzzleSpeed": 20}}"#);
        write(&assets, "data/weapons/bullets.json", r#"{"B1": {"lifetime": 3}, "B2": {"lifetime": 4}}"#);
        std::fs::create_dir_all(&m).unwrap();
        (root, assets, m)
    }

    #[test]
    fn every_entry_row_has_a_tag_like_the_ship_list() {
        let row = |changed, added| EntryRow { name: "G".into(), changed, added };
        assert_eq!((row(false, false).tag(), row(true, false).tag(), row(true, true).tag()), ("[original]", "[changed]", "[added]"));
    }

    #[test]
    fn the_entry_schema_is_the_map_value_and_resolves_to_an_object() {
        for t in [Table::Guns, Table::Bullets] {
            let s = project_panel::schema_named(t.schema_name());
            let e = entry_schema(&s);
            assert!(matches!(Node::from_schema(&e).kind, Kind::Object { .. }), "{t:?}");
        }
        assert_eq!(entry_schema(&json!({"type": "object"})), Value::Null);
        let n = Node::from_schema(&entry_schema(&project_panel::schema_named("guns.schema.json")));
        assert!(n.at("/MuzzleSpeed").is_some() || n.at("/BulletTypeName_Primary").is_some());
    }

    #[test]
    fn pointers_are_prefixed_with_the_escaped_entry_name() {
        let edits = prefix_edits("Gun/A~1", vec![Edit::set("/range", json!(5)), Edit::set("", json!({}))]);
        assert_eq!(edits[0].pointer, "/Gun~1A~01/range");
        assert_eq!(edits[1].pointer, "/Gun~1A~01");
        let mut doc = json!({"Gun/A~1": {"range": 1}});
        crate::edit::apply(&mut doc, &edits[0]).unwrap();
        assert_eq!(doc["Gun/A~1"]["range"], 5);
        let notes = vec![
            FieldNote { pointer: "/Gun~1A~01/range".into(), level: openprocyon::authoring::Level::Error, message: "m".into() },
            FieldNote { pointer: "/Gun~1A~01x/range".into(), level: openprocyon::authoring::Level::Error, message: "other".into() },
        ];
        let got = entry_notes(&notes, "Gun/A~1");
        assert_eq!((got.len(), got[0].pointer.as_str()), (1, "/range"));
        assert_eq!(split_focus("/Gun_A/arc_deg"), Some(("Gun_A".into(), "/arc_deg".into())));
        assert_eq!(split_focus("/Gun_A"), Some(("Gun_A".into(), "".into())));
    }

    #[test]
    fn a_gun_edit_saves_a_guns_json_with_only_that_entry_and_key() {
        let (root, assets, m) = setup("save");
        let mut p = Project::open(&m, Some(assets)).unwrap();
        edit_entry(&mut p, Table::Guns, "Gun_A", vec![Edit::set("/MuzzleSpeed", json!(12))]).unwrap();
        let report = p.save();
        assert_eq!(report.written, [Table::Guns.rel()]);
        let text = std::fs::read_to_string(m.join(Table::Guns.rel())).unwrap().replace([' ', '\n'], "");
        assert_eq!(text, r#"{"Gun_A":{"MuzzleSpeed":12}}"#);
        assert!(!m.join(Table::Bullets.rel()).exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn rows_mark_changed_and_added_entries_and_new_entries_are_checked() {
        let (root, assets, m) = setup("rows");
        let mut p = Project::open(&m, Some(assets)).unwrap();
        let i = p.open_doc(Table::Guns.rel()).unwrap();
        assert!(entry_rows(&p.docs[i], "").iter().all(|r| !r.changed && !r.added));
        let table = p.docs[i].edited.clone();
        assert!(based_on_edits(&table, " ", "Gun_A").is_err() && based_on_edits(&table, "Gun_A", "Gun_B").is_err());
        p.do_edits(Table::Guns.rel(), "new", based_on_edits(&table, "Gun_N", "Gun_A").unwrap()).unwrap();
        p.do_edits(Table::Guns.rel(), "dup", duplicate_edits(&table, "Gun_B", "Gun_C").unwrap()).unwrap();
        edit_entry(&mut p, Table::Guns, "Gun_A", vec![Edit::set("/MuzzleSpeed", json!(11))]).unwrap();
        let rows = entry_rows(&p.docs[i], "gun");
        let got: Vec<_> = rows.iter().map(|r| (r.name.as_str(), r.changed, r.added)).collect();
        assert_eq!(got, [("Gun_A", true, false), ("Gun_B", false, false), ("Gun_N", true, true), ("Gun_C", true, true)]);
        assert_eq!(entry_rows(&p.docs[i], "_c").len(), 1);
        assert!(duplicate_edits(&table, "Nope", "X").is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn rows_stay_marked_after_saving_and_reopening_the_mod() {
        let (root, assets, m) = setup("rows_saved");
        let mut p = Project::open(&m, Some(assets.clone())).unwrap();
        let i = p.open_doc(Table::Bullets.rel()).unwrap();
        let table = p.docs[i].edited.clone();
        edit_entry(&mut p, Table::Bullets, "B1", vec![Edit::set("/lifetime", json!(9))]).unwrap();
        p.do_edits(Table::Bullets.rel(), "new", duplicate_edits(&table, "B2", "B3").unwrap()).unwrap();
        p.save();
        let got = |p: &Project, i: usize| entry_rows(&p.docs[i], "").iter().map(|r| r.tag()).collect::<Vec<_>>();
        assert_eq!(got(&p, i), ["[changed]", "[original]", "[added]"], "after the save");
        drop(p);
        let mut p = Project::open(&m, Some(assets)).unwrap();
        let i = p.open_doc(Table::Bullets.rel()).unwrap();
        assert_eq!(got(&p, i), ["[changed]", "[original]", "[added]"], "after reopening the mod");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_bullet_picker_sets_the_gun_field() {
        let gun = json!({"BulletTypeName_Primary": "B1", "BulletTypeName_Secondary": "B2", "BulletTypeName_Alt": "B3", "range": 3});
        assert_eq!(bullet_fields(&gun), ["BulletTypeName_Primary", "BulletTypeName_Secondary"], "the engine's keys only");
        assert_eq!(bullet_fields(&json!({})), ["BulletTypeName_Primary"]);
        let mut doc = json!({"G/1": {}});
        crate::edit::apply(&mut doc, &bullet_pick_edit("G/1", "BulletTypeName_Primary", "B2")).unwrap();
        assert_eq!(doc["G/1"]["BulletTypeName_Primary"], "B2");
    }

    #[test]
    fn focus_selects_the_table_entry_and_field() {
        let mut st = State::default();
        assert!(!st.take_focus(&Focus { rel: "ships/A/ship.json".into(), pointer: String::new() }));
        assert!(st.take_focus(&Focus { rel: Table::Bullets.rel().into(), pointer: "/B1/lifetime".into() }));
        assert_eq!((st.table, st.selected.as_deref(), st.focus.as_deref()), (Table::Bullets, Some("B1"), Some("/lifetime")));
    }

    #[test]
    fn guns_and_bullets_keep_their_own_new_name_and_the_bullet_field_is_drawn_once() {
        let mut st = State::default();
        *st.new_name() = "Gun_N".into();
        st.table = Table::Bullets;
        assert_eq!(st.new_name(), "", "the bullet box does not show the gun's text");
        *st.new_name() = "B_N".into();
        st.table = Table::Guns;
        assert_eq!(st.new_name(), "Gun_N");
        let gun = json!({"BulletTypeName_Primary": "B1", "BulletTypeName_Secondary": "B2", "MuzzleSpeed": 1});
        assert_eq!(
            hidden_fields(Table::Guns, &gun),
            ["/BulletTypeName_Primary", "/BulletTypeName_Secondary", "/extends", "/set", "/unset"],
            "the combo boxes draw these, the form skips them"
        );
        assert_eq!(hidden_fields(Table::Bullets, &gun), ["/extends", "/set", "/unset"]);
        assert_eq!(hidden_fields(Table::Guns, &json!({})), ["/BulletTypeName_Primary", "/extends", "/set", "/unset"], "the primary picker is always there");
    }

    #[test]
    fn a_bullet_field_reads_bullet() {
        assert_eq!(bullet_word("BulletTypeName_Primary"), "Bullet");
        assert_eq!(bullet_word("BulletTypeName_Secondary"), "Bullet (Secondary)");
        assert_eq!(bullet_word("Other"), "Other");
    }

    #[test]
    fn a_duplicate_is_based_on_its_original_whether_the_game_or_the_mod_has_it() {
        let table = json!({"Gun_A": {"MuzzleSpeed": 10}, "Gun_N": {"extends": "Gun_A", "MuzzleSpeed": 3}});
        let mut doc = table.clone();
        for from in ["Gun_A", "Gun_N"] {
            for e in duplicate_edits(&table, from, &format!("{from} copy")).unwrap() {
                crate::edit::apply(&mut doc, &e).unwrap();
            }
        }
        assert_eq!((&doc["Gun_A copy"], &doc["Gun_N copy"]), (&json!({"extends": "Gun_A"}), &json!({"extends": "Gun_N"})));
        assert_eq!(resolved(&doc)["Gun_N copy"], json!({"MuzzleSpeed": 3}), "a later change of the original flows through");
    }

    #[test]
    fn a_bullet_pick_equal_to_the_parents_is_left_out_of_a_gun_based_on_another() {
        let doc = json!({"Gun_A": {"MuzzleSpeed": 10, "BulletTypeName_Primary": "B1"}, "Gun_N": {"extends": "Gun_A", "BulletTypeName_Primary": "B2"}});
        let table = resolved(&doc);
        let view = EntryView { shown: table["Gun_N"].clone(), base: Some(table["Gun_A"].clone()), parent: Some("Gun_A".into()) };
        let mut after = doc.clone();
        let (edits, warnings) = bullet_pick_edits(&view, &doc["Gun_N"], "Gun_N", "BulletTypeName_Primary", "B1").unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        for e in edits {
            crate::edit::apply(&mut after, &e).unwrap();
        }
        assert_eq!(after["Gun_N"], json!({"extends": "Gun_A"}), "the gun inherits its parent's bullet again");
        let whole = EntryView { shown: doc["Gun_A"].clone(), base: None, parent: None };
        assert_eq!(
            bullet_pick_edits(&whole, &doc["Gun_A"], "Gun_A", "BulletTypeName_Primary", "B2").unwrap(),
            (vec![bullet_pick_edit("Gun_A", "BulletTypeName_Primary", "B2")], vec![])
        );
    }

    #[test]
    fn undoing_a_delete_puts_the_entry_back_at_its_place_and_a_dollar_name_is_refused() {
        let (root, assets, m) = setup("delete_order");
        let mut p = Project::open(&m, Some(assets)).unwrap();
        let i = p.open_doc(Table::Guns.rel()).unwrap();
        for n in ["Gun_N", "Gun_K", "Gun_Z"] {
            let table = p.docs[i].edited.clone();
            p.do_step(Table::Guns.rel(), "new", based_on_edits(&table, n, "Gun_A").unwrap()).unwrap();
        }
        let keys = |p: &Project| p.docs[i].edited.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
        let before = keys(&p);
        p.do_step(Table::Guns.rel(), "Delete gun Gun_K", delete_edits(&p, Table::Guns, "Gun_K").unwrap()).unwrap();
        assert!(p.docs[i].edited.get("Gun_K").is_none());
        p.undo();
        assert_eq!(keys(&p), before);
        assert!(based_on_edits(&p.docs[i].edited, "$x", "Gun_A").unwrap_err().contains("cannot start with '$'"));
        drop(p);
        let _ = std::fs::remove_dir_all(root);
    }

    /// A gun entry the loader reads (our own numbers) firing `bullet`.
    fn whole_gun(bullet: &str) -> Value {
        json!({
            "MuzzleSpeed": 900, "TimeBetweenBursts": 2.5, "BulletsPerBurst": 1, "DuringBurstReloadTime": 0.2,
            "EffectiveRange_Range": 100, "LongRange_Range": 200, "MaximumRange_Range": 300,
            "EffectiveRange_AccuracyDeviation": 0.01, "LongRange_AccuracyDeviation": 0.02, "MaximumRange_AccuracyDeviation": 0.03,
            "BulletAffectedByGravity": true, "BulletTypeName_Primary": bullet, "visual": {"pivot": [0, 0, 0], "muzzles": [[0, 1, 0]]},
            "HorizontalRotationSpeed": 1, "VerticalRotationSpeed": 1, "VerticalMinAngle": -0.1, "VerticalMaxAngle": 0.5
        })
    }

    #[test]
    fn the_filled_in_values_are_the_engine_loaders_and_a_variant_follows_its_parent() {
        let bullet = json!({"lifetime": 4, "impact_vol": 1, "impact_max": 2, "impact_snd": {"Wood": ["hit"]}, "damage": {"Wood": [1, 2, 0, 0, 0]}});
        let mut shell = bullet.clone();
        shell["blast"] = json!({"radius": 10, "duration": 1});
        let bullets = json!({"B_Plain": bullet, "B_Shell": shell});
        let guns = json!({
            "Gun_CannonBall_Heavy": whole_gun("B_Plain"),
            "Gun_Canister_Heavy": {"extends": "Gun_CannonBall_Heavy", "BulletTypeName_Primary": "B_Shell"},
            "Gun_Lancer_Light_Own": {"extends": "Gun_CannonBall_Heavy", "icon": "Mine", "display_name": "Mine"},
            "Gun_Thing": whole_gun("B_Shell")
        });
        let dir = tmp("fills");
        write(&dir, "data/weapons/guns.json", &guns.to_string());
        write(&dir, "data/weapons/bullets.json", &bullets.to_string());
        let (loaded, _) = openprocyon::data::try_load_weapons(&dir).unwrap();
        for name in ["Gun_CannonBall_Heavy", "Gun_Canister_Heavy", "Gun_Lancer_Light_Own", "Gun_Thing"] {
            let fills: std::collections::HashMap<String, Value> = gun_fills(&guns, &bullets, name).into_iter().collect();
            let g = &loaded[name];
            assert_eq!(fills["/icon"], json!(g.icon), "{name}");
            assert_eq!(fills["/display_name"], json!(g.display_name), "{name}");
            assert_eq!(fills.get("/lob_cursor"), g.lob_cursor.as_ref().map(|c| json!(c)).as_ref(), "{name}");
            assert_eq!(fills.get("/lob_marker"), g.lob_marker.as_ref().map(|c| json!(c)).as_ref(), "{name}");
            assert_eq!(fills["/Can Be Fired While Cloaked"], json!(g.cloak_fire), "{name}");
        }
        // a variant takes its parent's icon (its root's name) and keeps its own name; its blast shell gives it a lob cursor
        let fills: std::collections::HashMap<String, Value> = gun_fills(&guns, &bullets, "Gun_Canister_Heavy").into_iter().collect();
        assert_eq!(fills["/icon"], json!(loaded["Gun_CannonBall_Heavy"].icon));
        assert_eq!(fills["/display_name"], json!("Canister Heavy"));
        assert!(fills.contains_key("/lob_cursor") && !gun_fills(&guns, &bullets, "Gun_CannonBall_Heavy").iter().any(|(p, _)| p == "/lob_cursor"));
        // a gun that does not read (no such entry, a whole gun missing its fields) has none
        assert!(gun_fills(&guns, &bullets, "Nope").is_empty() && gun_fills(&json!({"G": {}}), &bullets, "G").is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_parent_picker_reads_the_engine_schema_and_the_form_hides_extends_and_set() {
        for t in [Table::Guns, Table::Bullets] {
            let (word, hover) = parent_label(&form_schema(t));
            assert!(word == "Based on" && !hover.is_empty(), "{t:?}: the engine's title and description: {word:?}");
            let hidden = hidden_fields(t, &json!({}));
            assert!(["/extends", "/set", "/unset"].iter().all(|k| hidden.contains(&k.to_string())));
        }
    }
}
