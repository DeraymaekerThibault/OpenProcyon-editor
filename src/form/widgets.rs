//! The egui drawing of the generic schema form. [`show`] draws one document against its schema and RETURNS the edits the user made
//! this frame (it never mutates the document), so the caller's undo stack owns every change. All decisions (what an action turns
//! into) are in [`super::model`]; this file only lays widgets out.

use bevy_egui::egui::{self, Align, Color32, RichText, Stroke};
use openprocyon::authoring::Level;
use serde_json::{Value, json};

use super::model::{self, Kind, Node, Origin};
use crate::edit::{self, Edit};

/// A finding to draw under the field it names (`pointer` is a JSON pointer, the engine finding's `pointer`).
#[derive(Clone, Debug, PartialEq)]
pub struct FieldNote {
    pub pointer: String,
    pub level: Level,
    pub message: String,
}

/// What the form needs besides the document and its schema.
pub struct FormCtx<'a> {
    /// What the document is laid over (the retail ship under an `extends`, the import's gun entry). The document is the MERGED result
    /// (what the game sees), so every field shows where its value comes from: a badge says inherited (equal to `base`), overridden
    /// (differs) or added (`base` has no such key), the last two with "Reset" (back to the base's value, or the key removed), and
    /// hovering the badge shows the base's value. Inherited fields have no Reset and no Remove. `None`: the document stands alone
    /// (`mod.json`, a ship new in the mod): no badges, and Reset removes the key.
    pub base: Option<&'a Value>,
    /// Findings drawn under their field (red for errors, yellow for warnings); those that name no drawn field are listed at the end.
    pub findings: &'a [FieldNote],
    /// A JSON pointer to bring into view: the sections on its path open once, the field scrolls into view and is outlined while this stays set.
    pub focus: Option<&'a str>,
    /// JSON pointers of fields not to draw because the caller draws them itself (the weapons tab's bullet pickers).
    pub hidden: &'a [String],
    /// The names a text marked `x-ref` may take, by kind ([`crate::refs`]): such a field is a picker of them that takes a name not
    /// listed too (typed). `None`, or a kind the lookup has no list for: a text box.
    pub refs: Option<crate::refs::Lookup<'a>>,
    /// Maps whose entries are made elsewhere, as `(JSON pointer of the map, where)`: the map has no "Add" row, only `where` (a ship's
    /// `guns`: a mount is added complete in the 3D ship view, never as an empty entry the game refuses).
    pub add_elsewhere: &'a [(&'a str, &'a str)],
    /// Shown but not editable (the game's own files with no mod open): every value and button is disabled, sections still open.
    pub read_only: bool,
    /// The document can remove a key its `base` has (an `extends` file: the project writes the key in `unset`), so an inherited map
    /// entry has Remove too. `false`: an inherited entry can be neither renamed nor removed (a merged table's entry).
    pub removes_inherited: bool,
    /// What the engine fills in for keys the document leaves out (the schema's `x-default-from`), as `(JSON pointer, value)`: the
    /// caller asks the engine (a gun's icon from its name, its lob cursor from its bullet). An unset field listed here shows that value
    /// and Set writes it; one not listed says only that the engine fills it in.
    pub derived: &'a [(String, Value)],
    /// Model fields name a `.glb` file here (the weapons tables' meshes, shells and lob markers): a pick writes the extension, and
    /// "Import..." beside the picker stores the field's pointer in the cell for the caller, which asks for the file and copies it into
    /// the mod ([`crate::weapons_panel::import_model`]). `None`: no button, and a picked model keeps the spelling the field had.
    pub import_model: Option<&'a std::cell::Cell<Option<String>>>,
}

/// A field that names another thing: a picker of `ids` that takes a name it does not list too (the engine reads any name: one a
/// later mod adds stays valid), with "(not in the list)" after a current name it does not list. A listed name is matched with case
/// ignored (sounds are listed in lower case), and picking the current name again keeps its spelling. A value that ends in `.glb` (a
/// model field that writes the extension) keeps the extension; an empty one gets the bare name (PROVISIONAL: the schema does not say
/// which model fields write it; [`model_reference`] writes it for the fields known to). `none`: a first row "(none)" that empties the field (a pick of it is an empty string). Returns the
/// name picked when it is not `current`.
pub fn reference(ui: &mut egui::Ui, id: egui::Id, current: &str, ids: &[String], none: bool) -> Option<String> {
    model_reference(ui, id, current, ids, none, &[], false)
}

/// [`reference`] for a model field: `paths` (the models' paths under the folder, `models/weapons/X.glb`) list each name under a heading
/// of its folder, and `glb` writes every pick with its `.glb` (a field that names the file). With `glb` the weapons folder comes first.
pub fn model_reference(ui: &mut egui::Ui, id: egui::Id, current: &str, ids: &[String], none: bool, paths: &[String], glb: bool) -> Option<String> {
    let glb = glb || current.to_lowercase().ends_with(".glb");
    let bare = if glb { &current[..current.len() - 4] } else { current };
    let listed = ids.iter().find(|i| i.eq_ignore_ascii_case(bare));
    let text = match (current.is_empty(), listed.is_some()) {
        (true, _) => "(none)".to_string(),
        (false, true) => current.to_string(),
        (false, false) => format!("{current} (not in the list)"),
    };
    let items = || model_items(ids, paths, glb);
    let mut picker = crate::picker::Picker::new(id).typed("not in the list");
    if none && !current.is_empty() {
        picker = picker.none("(none)");
    }
    let (_, picked) = picker.show(ui, &text, listed.map_or(bare, String::as_str), items);
    let picked = picked.filter(|p| !p.eq_ignore_ascii_case(bare) || current.is_empty())?;
    Some(if glb && !picked.is_empty() && !picked.to_lowercase().ends_with(".glb") { format!("{picked}.glb") } else { picked })
}

/// The rows of a model picker: each of `ids` under the folder its path in `paths` is in (`models/weapons/X.glb` is under "weapons"),
/// folders in name order with `weapons` first when `weapons_first`, names in list order within one. No `paths`: one plain list.
fn model_items(ids: &[String], paths: &[String], weapons_first: bool) -> Vec<crate::picker::Item> {
    let mut folder = std::collections::HashMap::new();
    for path in paths {
        let (dir, file) = path.strip_prefix("models/").unwrap_or(path).rsplit_once('/').unwrap_or(("models", path));
        folder.entry(file.strip_suffix(".glb").unwrap_or(file).to_lowercase()).or_insert(dir);
    }
    let mut rows: Vec<(String, &String)> = ids.iter().map(|id| (folder.get(&id.to_lowercase()).map_or(String::new(), |d| d.to_string()), id)).collect();
    rows.sort_by_key(|(f, _)| (!(weapons_first && f == "weapons"), f.clone()));
    rows.into_iter().map(|(f, id)| crate::picker::Item::new(id).group(f)).collect()
}

const ERROR: Color32 = crate::theme::DANGER;
/// The last entry of a text field's list of suggested values: any other text, typed in a box.
pub const CUSTOM: &str = "Custom...";
const WARNING: Color32 = crate::theme::WARNING;

/// Where a row sits, which decides its extra buttons.
#[derive(Clone, Copy)]
enum Slot<'a> {
    /// A named property of an object: Set / Reset against the parent document.
    Field,
    /// An entry of a map (parent pointer, key): rename and remove.
    Entry(&'a str, &'a str),
    /// An element of a list (parent pointer, index): move and remove.
    Item(&'a str, usize),
    /// An element of a list's fixed first part (`prefixItems`): it keeps its place, so it has no buttons of its own.
    Fixed,
}

struct St<'a> {
    ctx: &'a FormCtx<'a>,
    /// The document's resolved schema.
    root: &'a Node,
    doc: &'a Value,
    /// Unknown keys as `(pointer, keys the schema lists there)`.
    unknown: Vec<(String, Vec<String>)>,
    out: Vec<Edit>,
    /// How many of `out` came from a text box or a number box.
    typed: usize,
    drawn: Vec<bool>,
    /// The focus changed this frame: open its sections and scroll to it once.
    fresh: bool,
    id: egui::Id,
    /// Pointers of the fields a new document must set ([`model::required_new`]); empty when the document is laid over a parent
    /// (it inherits them) or is read-only.
    required: Vec<String>,
    /// "Show all fields" is on: optional fields that are not set are drawn too.
    show_all: bool,
    /// Fields drawn in an earlier frame while "Show all fields" was off: they stay, so a Reset does not make the rows below jump up.
    seen: std::collections::HashSet<String>,
    /// The order of the form's sections (`x-groups` of the schema); empty: one list, no headings.
    groups: Vec<String>,
}

/// Draws `doc` as a form for `schema` and returns the edits made this frame (JSON pointers relative to `doc`), empty when nothing changed.
/// `id` must be unique per open form (it keys the open sections and the text boxes of the form).
pub fn show(ui: &mut egui::Ui, schema: &Value, doc: &Value, ctx: &FormCtx, id: egui::Id) -> Vec<Edit> {
    show_typed(ui, schema, doc, ctx, id).0
}

/// [`show`], and whether the edits are typing or dragging one box (so they may join the step before); `false` for a button (Reset,
/// Set, add, remove, move, rename), which is always a step of its own.
pub fn show_typed(ui: &mut egui::Ui, schema: &Value, doc: &Value, ctx: &FormCtx, id: egui::Id) -> (Vec<Edit>, bool) {
    let root = Node::from_schema(schema);
    // the same keys in the same order: the findings carry the JSON pointer (unambiguous), `unknown_keys` the keys listed there
    let pointers = openprocyon::authoring::unknown_key_findings(schema, doc, "").into_iter().map(|f| f.pointer);
    let unknown = pointers.zip(openprocyon::authoring::unknown_keys(schema, doc)).map(|(p, (_, keys))| (p, keys)).collect();
    let focus_key = id.with("focus");
    let last: Option<String> = ui.data(|d| d.get_temp(focus_key));
    let fresh = ctx.focus.is_some() && last.as_deref() != ctx.focus;
    ui.data_mut(|d| match ctx.focus {
        Some(f) => {
            d.insert_temp(focus_key, f.to_string());
        }
        None => {
            d.remove_temp::<String>(focus_key);
        }
    });
    let required = if ctx.base.is_none() && !ctx.read_only { model::required_new(schema) } else { vec![] };
    let (all_key, seen_key) = (id.with("show all fields"), id.with("seen fields"));
    // the form's sections in order: the engine schema's `x-groups` (each key names its own in `x-group`)
    let groups: Vec<String> = model::root_annotation(schema, "x-groups").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(String::from).collect();
    // only forms with sections or required marks (ship, gun, bullet) hide the optional fields that are not set; others show them all
    let hides = !groups.is_empty() || !model::required_new(schema).is_empty();
    let mut show_all: bool = !hides || ui.data(|d| d.get_temp(all_key)).unwrap_or(false);
    let seen = ui.data(|d| d.get_temp(seen_key)).unwrap_or_default();
    let mut st = St { ctx, root: &root, doc, unknown, out: vec![], typed: 0, drawn: vec![false; ctx.findings.len()], fresh, id, required, show_all, seen, groups };
    // An explicit id (not `push_id`): egui derives the ids of the widgets inside from the parent's widget count, so a button that appears
    // above the form (the first edit makes "Revert file" show up) would give every box a new id and the box being typed in would
    // lose focus and its text state.
    ui.scope_builder(egui::UiBuilder::new().id(id), |ui| {
        if root.is_compound() {
            if hides && matches!(root.kind, Kind::Object { .. }) {
                // kept per form for the session (egui's memory); a change starts a new list of the rows that stay
                let r = ui.checkbox(&mut show_all, SHOW_ALL).on_hover_text(SHOW_ALL_HOVER);
                if r.changed() {
                    ui.data_mut(|d| {
                        d.insert_temp(all_key, show_all);
                        d.remove_temp::<std::collections::HashSet<String>>(seen_key);
                    });
                    st.show_all = show_all;
                    st.seen.clear();
                }
            }
            st.notes(ui, "");
            st.body(ui, &root, "");
        } else {
            st.field(ui, "", &root, "");
        }
        let rest: Vec<usize> = (0..ctx.findings.len()).filter(|i| !st.drawn[*i]).collect();
        if !rest.is_empty() {
            ui.separator();
            ui.label(RichText::new("Other findings").strong());
            for i in rest {
                let f = &ctx.findings[i];
                ui.colored_label(level_color(f.level), format!("{}: {}", edit::pointer_to_dotted(&f.pointer), f.message));
            }
        }
    });
    if !st.show_all {
        let seen = std::mem::take(&mut st.seen);
        ui.data_mut(|d| d.insert_temp(seen_key, seen));
    }
    if ctx.read_only {
        st.out.clear(); // a widget the disabled rows do not cover (an entry's "new name" box) changes nothing either
    }
    let typing = !st.out.is_empty() && st.typed == st.out.len();
    (st.out, typing)
}

fn level_color(l: Level) -> Color32 {
    match l {
        Level::Error => ERROR,
        Level::Warning => WARNING,
    }
}

/// A value in a few characters, for greyed text and the raw value of an unknown key.
fn brief(v: &Value) -> String {
    let s = match v {
        Value::String(s) => s.clone(),
        v => v.to_string(),
    };
    if s.chars().count() > 48 { format!("{}...", s.chars().take(45).collect::<String>()) } else { s }
}

/// A value for a hover text: all of it up to a few hundred characters.
fn long(v: &Value) -> String {
    let s = v.to_string();
    if s.chars().count() > 300 { format!("{}...", s.chars().take(297).collect::<String>()) } else { s }
}

/// The part of an element that names it in a list's headings (`name`, `label`, ...: a generic guess at a readable name).
fn item_name(item: &Value) -> Option<&str> {
    ["name", "label", "id", "gun", "bullet", "layer", "fx"].iter().find_map(|k| item.get(*k)?.as_str())
}

impl<'a> St<'a> {
    /// `extends`, `set` and `unset` of a document laid over another are written by the project when it saves; they are not fields to edit.
    fn managed(&self, parent: &str, key: &str) -> bool {
        parent.is_empty() && self.ctx.base.is_some() && matches!(key, "extends" | "set" | "unset")
    }

    fn focus_on_path(&self, ptr: &str) -> bool {
        self.ctx.focus.is_some_and(|f| ptr.is_empty() || f == ptr || f.starts_with(&format!("{ptr}/")))
    }

    fn is_focus(&self, ptr: &str) -> bool {
        self.ctx.focus == Some(ptr)
    }

    /// Outline the focused field and scroll it into view the first frame.
    fn mark(&self, ui: &egui::Ui, rect: egui::Rect, ptr: &str) {
        if self.is_focus(ptr) {
            ui.painter().rect_stroke(rect.expand(2.0), 3.0, Stroke::new(1.5, crate::theme::FOCUS), egui::StrokeKind::Outside);
            if self.fresh {
                ui.scroll_to_rect(rect, Some(Align::Center));
            }
        }
    }

    /// What the engine fills in at `ptr` when the document leaves it out ([`FormCtx::derived`]).
    fn derived_at(&self, ptr: &str) -> Option<&'a Value> {
        let ctx: &'a FormCtx<'a> = self.ctx;
        ctx.derived.iter().find(|(p, _)| p == ptr).map(|(_, v)| v)
    }

    /// What the base has at `ptr`.
    fn base_at(&self, ptr: &str) -> Option<&'a Value> {
        let base: &'a Value = self.ctx.base?;
        base.pointer(ptr)
    }

    /// Where the document's value at `ptr` comes from; `None` without a base or without a value.
    fn origin(&self, ptr: &str) -> Option<Origin> {
        self.ctx.base?;
        model::classify(self.doc.pointer(ptr), self.base_at(ptr))
    }

    /// The badge (inherited / overridden / added) with the base's value on hover; returns the origin.
    fn badge(&self, ui: &mut egui::Ui, ptr: &str) -> Option<Origin> {
        let o = self.origin(ptr)?;
        let color = match o {
            Origin::Inherited => ui.visuals().weak_text_color(),
            Origin::Overridden => crate::theme::LAYER_OVERRIDDEN,
            Origin::Added => crate::theme::LAYER_ADDED,
        };
        let hover = match (o, self.base_at(ptr)) {
            (Origin::Inherited, Some(b)) => format!("Same as the parent: {}", long(b)),
            (_, Some(b)) => format!("The parent (the original, or the ship this one extends) has: {}", long(b)),
            (_, None) => "The parent has no such key: the mod adds it".to_string(),
        };
        ui.label(RichText::new(o.label()).small().color(color)).on_hover_text(hover);
        Some(o)
    }

    /// "Reset" next to an overridden or added field: back to the base's value, or the key removed. An inherited field gets none.
    fn reset_button(&mut self, ui: &mut egui::Ui, ptr: &str, origin: Option<Origin>) {
        if matches!(origin, Some(Origin::Overridden | Origin::Added))
            && ui.small_button("Reset to parent").on_hover_text("Put the parent's value back (or remove the key the parent does not have)").clicked()
        {
            self.out.push(model::reset_to_base(ptr, self.base_at(ptr)));
        }
    }

    /// Findings that name exactly `ptr`, under the field.
    fn notes(&mut self, ui: &mut egui::Ui, ptr: &str) {
        let ctx = self.ctx;
        for (i, f) in ctx.findings.iter().enumerate() {
            if f.pointer == ptr {
                self.drawn[i] = true;
                ui.colored_label(level_color(f.level), &f.message);
            }
        }
    }

    fn label(&self, ui: &mut egui::Ui, text: &str, node: &Node, ptr: &str, slot: Slot) {
        let req = self.is_required(ptr);
        let r = ui.label(self.label_text(text, node, ptr, slot));
        label_hover(r, text, shown(text, node, slot), node, req);
    }

    /// Whether `ptr` is a field a new document must set, or holds one.
    fn is_required(&self, ptr: &str) -> bool {
        model::holds_required(&self.required, ptr)
    }

    /// Whether `ptr` is a required field that is still empty.
    fn missing(&self, ptr: &str) -> bool {
        self.required.iter().any(|r| r == ptr) && model::is_empty_value(self.doc.pointer(ptr))
    }

    /// The label of a field: its readable name, with [`REQUIRED_MARK`] after a required one (tinted while it is empty, or while a
    /// section holds an empty required field).
    fn label_text(&self, text: &str, node: &Node, ptr: &str, slot: Slot) -> RichText {
        let shown = shown(text, node, slot);
        if !self.is_required(ptr) {
            return RichText::new(shown);
        }
        let rich = RichText::new(format!("{shown} {REQUIRED_MARK}"));
        let empty = self.required.iter().any(|r| (r == ptr || r.starts_with(&format!("{ptr}/"))) && model::is_empty_value(self.doc.pointer(r)));
        if empty { rich.color(WARNING) } else { rich }
    }

    /// Whether the field at `ptr` is drawn: always with "Show all fields"; else when it has a value here or in the parent, is required,
    /// has a finding or the focus at or below it, or was drawn before (see [`St::seen`]). An optional field that is not set is not.
    fn visible(&self, ptr: &str) -> bool {
        let below = |p: &str| p == ptr || p.starts_with(&format!("{ptr}/"));
        self.show_all
            || self.doc.pointer(ptr).is_some()
            || self.base_at(ptr).is_some()
            || self.is_required(ptr)
            || self.ctx.findings.iter().any(|f| below(&f.pointer))
            || self.ctx.focus.is_some_and(below)
            || self.seen.contains(ptr)
    }

    /// One property: a collapsible section for a value with parts, else one row.
    fn field(&mut self, ui: &mut egui::Ui, label: &str, node: &Node, ptr: &str) {
        if self.ctx.hidden.iter().any(|h| h == ptr) {
            return;
        }
        if !self.show_all {
            self.seen.insert(ptr.to_string());
        }
        // The id from the form's id and the pointer alone (not `push_id`, whose child id also counts the widgets drawn before it): a
        // field or section heading that comes into view above a box being typed in does not change the box's id.
        let id = self.id.with(("field", ptr));
        ui.scope_builder(egui::UiBuilder::new().id(id), |ui| {
            if node.is_compound() { self.section(ui, label, node, ptr, Slot::Field) } else { self.row(ui, label, node, ptr, Slot::Field) }
        });
    }

    /// The contents of a compound value (no heading).
    fn body(&mut self, ui: &mut egui::Ui, node: &Node, ptr: &str) {
        let doc = self.doc;
        let value = doc.pointer(ptr);
        match &node.kind {
            Kind::Object { props } => {
                // inside an object the document has (a separation of a list, a gravity well), a property the schema does not let be left
                // out is drawn too: the object is not complete without it
                let needed = |n: &Node| !ptr.is_empty() && value.is_some() && !n.optional;
                let shown: Vec<&(String, Node)> =
                    props.iter().filter(|(name, n)| !self.managed(ptr, name) && (needed(n) || self.visible(&model::child_pointer(ptr, name)))).collect();
                // A new document's required fields first, then the sections (at the document's top level). The order never depends on
                // whether a field is set, so setting one does not move it from under the mouse.
                let required = |(name, _): &&(String, Node)| self.is_required(&model::child_pointer(ptr, name));
                let mut parts: Vec<(String, Vec<&(String, Node)>)> = vec![];
                if ptr.is_empty() && !self.groups.is_empty() {
                    let groups = &self.groups;
                    let fallback = groups.last().cloned().unwrap_or_default();
                    parts.push((REQUIRED_HEADING.to_string(), shown.iter().copied().filter(required).collect()));
                    for g in groups {
                        let in_group = |(_, n): &&(String, Node)| n.group.as_ref().filter(|x| groups.contains(x)).unwrap_or(&fallback) == g;
                        parts.push((g.clone(), shown.iter().copied().filter(|p| !required(p) && in_group(p)).collect()));
                    }
                } else {
                    let mut all = shown;
                    all.sort_by_key(|p| !required(p));
                    parts.push((String::new(), all));
                }
                for (heading, items) in parts.into_iter().filter(|(_, items)| !items.is_empty()) {
                    if !heading.is_empty() {
                        ui.add_space(6.0);
                        ui.label(RichText::new(heading).strong());
                    }
                    for (name, child) in items {
                        self.field(ui, name, child, &model::child_pointer(ptr, name));
                    }
                }
                for (up, known) in self.unknown.clone() {
                    if let Some((parent, key)) = model::split_pointer(&up)
                        && parent == ptr
                    {
                        self.unknown_row(ui, &parent, &key, &known);
                    }
                }
            }
            Kind::Map { value: vnode, hidden } => {
                if let Some(map) = value.and_then(Value::as_object) {
                    for (k, _) in map.iter().filter(|(k, _)| !hidden.contains(k)) {
                        let p = model::child_pointer(ptr, k);
                        // an entry the caller hides by pointer, as a property is (the Ships tab's fixed guns)
                        if self.ctx.hidden.contains(&p) {
                            continue;
                        }
                        let slot = Slot::Entry(ptr, k);
                        // keyed by pointer, as a field is ([`St::field`]): what comes into view above does not change its boxes' ids
                        ui.scope_builder(egui::UiBuilder::new().id(self.id.with(("field", &p))), |ui| {
                            if vnode.is_compound() { self.section(ui, k, vnode, &p, slot) } else { self.row(ui, k, vnode, &p, slot) }
                        });
                    }
                }
                if let Some((_, there)) = self.ctx.add_elsewhere.iter().find(|(p, _)| *p == ptr) {
                    if !self.ctx.read_only {
                        ui.weak(*there);
                    }
                } else if !self.ctx.read_only {
                    self.add_entry(ui, vnode, ptr, value);
                }
            }
            Kind::Array { items, prefix, max, .. } => {
                let arr = value.and_then(Value::as_array);
                for (i, item) in arr.into_iter().flatten().enumerate() {
                    let inode = prefix.get(i).or(items.as_deref());
                    let Some(inode) = inode else { continue };
                    let p = model::child_pointer(ptr, &i.to_string());
                    // an element of the fixed first part (`prefixItems`: a sound's name, volume, range) is named by its schema title and
                    // keeps its place: no move or remove
                    let fixed = i < prefix.len();
                    let slot = if fixed { Slot::Fixed } else { Slot::Item(ptr, i) };
                    let title = match item_name(item) {
                        _ if fixed && !inode.title.is_empty() => inode.title.clone(),
                        Some(n) => format!("[{i}] {n}"),
                        None => format!("[{i}]"),
                    };
                    ui.scope_builder(egui::UiBuilder::new().id(self.id.with(("field", &p))), |ui| {
                        if inode.is_compound() {
                            self.section(ui, &title, inode, &p, slot)
                        } else {
                            let label = if fixed { title.clone() } else { format!("[{i}]") };
                            self.row(ui, &label, inode, &p, slot)
                        }
                    });
                }
                let len = arr.map_or(0, Vec::len);
                let item_node = prefix.get(len).or(items.as_deref());
                // past the fixed first part of a list with no schema for more (`prefixItems` and no `items`) there is nothing to add
                if !self.ctx.read_only
                    && item_node.is_some()
                    && crate::layout::add_if(ui, max.is_none_or(|m| len < m), "The list is full: remove an item first.", egui::Button::new("Add item")).clicked()
                {
                    let item = item_node.map_or(Value::Null, model::new_value);
                    self.out.extend(model::array_add(ptr, value, item));
                }
            }
            _ => {}
        }
    }

    fn add_entry(&mut self, ui: &mut egui::Ui, vnode: &Node, ptr: &str, value: Option<&Value>) {
        let key = self.id.with(("add", ptr));
        let mut name: String = ui.data(|d| d.get_temp(key)).unwrap_or_default();
        ui.horizontal(|ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut name).hint_text("new entry name").desired_width(140.0));
            if r.changed() {
                ui.data_mut(|d| d.insert_temp(key, name.clone()));
            }
            let free = !name.is_empty() && !value.and_then(Value::as_object).is_some_and(|m| m.contains_key(&name));
            let enter = crate::layout::entered(ui, &r);
            let why = if name.is_empty() { "Type the new entry's name in the box first." } else { "An entry of that name exists already: type another." };
            if crate::layout::add_if(ui, free, why, egui::Button::new("Add")).clicked() || (enter && free) {
                self.out.extend(model::map_add(ptr, value, &name, model::new_value(vnode)));
                ui.data_mut(|d| d.remove_temp::<String>(key));
            }
        });
    }

    /// A collapsible section: the heading, its set/reset or entry buttons, findings, then the contents.
    fn section(&mut self, ui: &mut egui::Ui, label: &str, node: &Node, ptr: &str, slot: Slot) {
        let mut header = egui::CollapsingHeader::new(self.label_text(label, node, ptr, slot)).id_salt(ptr).default_open(self.is_required(ptr));
        if self.fresh && self.focus_on_path(ptr) {
            header = header.open(Some(true));
        }
        let r = header.show(ui, |ui| {
            if !self.ctx.read_only {
                self.controls(ui, node, ptr, slot);
            }
            self.notes(ui, ptr);
            self.body(ui, node, ptr);
        });
        label_hover(r.header_response.clone(), label, shown(label, node, slot), node, self.is_required(ptr));
        self.mark(ui, r.header_response.rect, ptr);
    }

    /// The buttons at the top of a section: Set / Reset against the parent document, or the entry's / element's own.
    fn controls(&mut self, ui: &mut egui::Ui, node: &Node, ptr: &str, slot: Slot) {
        let doc = self.doc;
        let present = doc.pointer(ptr);
        let inherited = self.ctx.base.and_then(|i| i.pointer(ptr));
        ui.horizontal(|ui| {
            let origin = self.badge(ui, ptr);
            match slot {
                Slot::Field => match (present, inherited) {
                    (None, Some(inh)) => {
                        ui.weak("not set here: the parent's value applies");
                        if ui.button("Set").on_hover_text("Copy the parent's value here to change it").clicked() {
                            self.out.push(model::set_from(ptr, inh));
                        }
                    }
                    (None, None) => {
                        let derived = self.derived_at(ptr);
                        let filled = derived.is_some() || node.default_from.is_some();
                        if filled {
                            let r = ui.weak(derived_text(node, derived));
                            if let Some(h) = unset_hover(node) {
                                r.on_hover_text(h);
                            }
                        }
                        if !matches!(node.kind, Kind::Object { .. }) {
                            if !filled {
                                ui.weak("not set");
                            }
                            if ui.button("Set").on_hover_text(set_hover(derived)).clicked() {
                                self.out.push(model::set_from(ptr, &derived.cloned().unwrap_or_else(|| model::default_value(node))));
                            }
                        }
                    }
                    (Some(_), _) if self.ctx.base.is_some() => self.reset_button(ui, ptr, origin),
                    (Some(_), _) => {}
                },
                Slot::Entry(parent, key) => self.entry_controls(ui, parent, key),
                Slot::Item(parent, i) => self.item_controls(ui, parent, i),
                Slot::Fixed => {}
            }
        });
    }

    fn entry_controls(&mut self, ui: &mut egui::Ui, parent: &str, key: &str) {
        let doc = self.doc;
        // an entry the document below already has (or retail, being its own base) cannot be renamed here, and is removed only where
        // the document can say so (an `extends` file's `unset`)
        if self.origin(&model::child_pointer(parent, key)) == Some(Origin::Inherited) {
            if self.ctx.removes_inherited
                && ui.button("Remove").on_hover_text("Leave out this entry the parent has (the mod's file lists it under `unset`)").clicked()
                && let Some(map) = doc.pointer(parent)
            {
                self.out.extend(model::map_remove(parent, map, key));
            }
            return;
        }
        let rkey = self.id.with(("rename", parent, key));
        let mut name: String = ui.data(|d| d.get_temp(rkey)).unwrap_or_else(|| key.to_string());
        let r = ui.add(egui::TextEdit::singleline(&mut name).desired_width(140.0));
        if r.changed() {
            ui.data_mut(|d| d.insert_temp(rkey, name.clone()));
        }
        let parent_value = doc.pointer(parent);
        let can = name != key && !name.is_empty() && !parent_value.and_then(Value::as_object).is_some_and(|m| m.contains_key(&name));
        if crate::layout::add_if(ui, can, "Type a new name, not used by another entry, in the box first.", egui::Button::new("Rename")).clicked()
            && let Some(obj) = parent_value
        {
            self.out.extend(model::rename_key(parent, obj, key, &name));
            ui.data_mut(|d| d.remove_temp::<String>(rkey));
        }
        let origin = self.origin(&model::child_pointer(parent, key));
        if origin == Some(Origin::Overridden) {
            self.reset_button(ui, &model::child_pointer(parent, key), origin);
        }
        if ui.button("Remove").clicked()
            && let Some(map) = parent_value
        {
            self.out.extend(model::map_remove(parent, map, key));
        }
    }

    fn item_controls(&mut self, ui: &mut egui::Ui, parent: &str, i: usize) {
        let doc = self.doc;
        let Some(arr) = doc.pointer(parent) else { return };
        let len = arr.as_array().map_or(0, Vec::len);
        // the fixed first part (`prefixItems`) keeps its places: a free item moves only among the free ones
        let (min, first) = match self.root.at(parent).map(|n| &n.kind) {
            Some(Kind::Array { min, prefix, .. }) => (min.unwrap_or(0), prefix.len()),
            _ => (0, 0),
        };
        if crate::layout::add_if(ui, i > first, "Already first.", egui::Button::new("Up")).clicked() {
            self.out.extend(model::array_move(parent, arr, i, -1));
        }
        if crate::layout::add_if(ui, i + 1 < len, "Already last.", egui::Button::new("Down")).clicked() {
            self.out.extend(model::array_move(parent, arr, i, 1));
        }
        if crate::layout::add_if(ui, len > min, "The list cannot be shorter.", egui::Button::new("Remove")).clicked() {
            self.out.extend(model::array_remove(parent, arr, i));
        }
    }

    /// One row: label, the editor (or the greyed parent value with Set), buttons, findings.
    fn row(&mut self, ui: &mut egui::Ui, label: &str, node: &Node, ptr: &str, slot: Slot) {
        let doc = self.doc;
        let value = doc.pointer(ptr);
        let inherited = self.ctx.base.and_then(|i| i.pointer(ptr));
        // wrapped: in a narrow column (the 3D ship view's details) a long "not set ..." goes to a next line instead of out of sight
        let r = ui.horizontal_wrapped(|ui| {
            if self.ctx.read_only {
                ui.disable();
            }
            self.label(ui, label, node, ptr, slot);
            match value {
                Some(v) => {
                    self.editor(ui, node, ptr, v);
                    if self.missing(ptr) {
                        ui.colored_label(WARNING, "required: empty");
                    }
                    let origin = self.badge(ui, ptr);
                    match slot {
                        Slot::Field => {
                            if self.ctx.base.is_some() {
                                self.reset_button(ui, ptr, origin);
                            } else if ui.small_button("Reset").on_hover_text("Remove this key so the default applies").clicked() {
                                self.out.push(model::reset(ptr));
                            }
                        }
                        Slot::Entry(parent, key) => {
                            if origin != Some(Origin::Inherited) || self.ctx.removes_inherited {
                                ui.menu_button("...", |ui| self.entry_controls(ui, parent, key));
                            }
                        }
                        Slot::Item(parent, i) => {
                            self.item_controls(ui, parent, i);
                        }
                        Slot::Fixed => {}
                    }
                }
                None => {
                    let derived = self.derived_at(ptr);
                    // the value Set writes, in the same order: the parent's, the engine's fill-in, the schema's default
                    let shown = match (inherited, derived, &node.default) {
                        (Some(v), _, _) => format!("{} (parent)", brief(v)),
                        (None, Some(_), _) => derived_text(node, derived),
                        (None, None, Some(d)) => format!("{} (default)", brief(d)),
                        (None, None, None) => unset_text(node),
                    };
                    if self.missing(ptr) {
                        let shown = match (inherited, &node.default) {
                            (None, Some(d)) => format!("required, not set (default {})", brief(d)),
                            _ => format!("required, {shown}"),
                        };
                        ui.colored_label(WARNING, shown);
                    } else {
                        let r = ui.weak(shown);
                        if inherited.is_none()
                            && let Some(h) = unset_hover(node)
                        {
                            r.on_hover_text(h);
                        }
                    }
                    let hint = if inherited.is_some() { "Copy the parent's value here to change it" } else { set_hover(derived) };
                    if ui.small_button("Set").on_hover_text(hint).clicked() {
                        let v = inherited.or(derived).cloned().unwrap_or_else(|| model::default_value(node));
                        self.out.push(model::set_from(ptr, &v));
                    }
                }
            }
        });
        self.mark(ui, r.response.rect, ptr);
        self.notes(ui, ptr);
    }

    /// The widget for the value of a one-row node.
    fn editor(&mut self, ui: &mut egui::Ui, node: &Node, ptr: &str, v: &Value) {
        match &node.kind {
            Kind::Boolean => {
                let mut b = v.as_bool().unwrap_or(false);
                if ui.checkbox(&mut b, "").changed() {
                    self.out.push(Edit::set(ptr, json!(b)));
                }
            }
            Kind::Integer(_) | Kind::Number(_) => {
                if let Some(e) = self.number(ui, &node.kind, ptr, v) {
                    self.typed += 1;
                    self.out.push(e);
                }
            }
            Kind::String if let Some(ids) = node.reference.as_deref().and_then(|k| self.ctx.refs.and_then(|r| r(k))) => {
                let model = node.reference.as_deref() == Some("model");
                let paths = if model { self.ctx.refs.and_then(|r| r(crate::refs::MODEL_PATHS)) } else { None };
                let import = self.ctx.import_model.filter(|_| model);
                let current = v.as_str().unwrap_or_default();
                if let Some(o) = model_reference(ui, self.id.with(("ref", ptr)), current, &ids, false, paths.as_deref().unwrap_or_default(), import.is_some()) {
                    self.out.push(Edit::set(ptr, json!(o)));
                }
                if let Some(cell) = import
                    && ui
                        .add_enabled(!self.ctx.read_only, egui::Button::new("Import...").small())
                        .on_hover_text("Pick a binary glTF (.glb) you made: it is copied into the mod's models/weapons/ and this field names it")
                        .clicked()
                {
                    cell.set(Some(ptr.to_string()));
                }
            }
            Kind::String if !node.examples.is_empty() => self.suggested(ui, node, ptr, v),
            Kind::String => {
                let mut s = v.as_str().unwrap_or_default().to_string();
                let edit = if node.multiline.unwrap_or_else(|| is_long_text(ptr)) {
                    egui::TextEdit::multiline(&mut s).desired_rows(3).desired_width(ui.available_width().max(180.0))
                } else {
                    egui::TextEdit::singleline(&mut s).desired_width(180.0)
                };
                if ui.add(edit).changed() {
                    self.typed += 1;
                    self.out.push(Edit::set(ptr, json!(s)));
                }
            }
            Kind::Enum(values) => {
                let current = values.iter().find(|x| *x == v);
                let text = if current.is_some() { brief(v) } else { format!("{} (not an allowed value)", brief(v)) };
                egui::ComboBox::from_id_salt(self.id.with(("enum", ptr))).selected_text(text).show_ui(ui, |ui| {
                    for x in values {
                        if ui.selectable_label(current == Some(x), brief(x)).clicked() {
                            self.out.push(Edit::set(ptr, x.clone()));
                        }
                    }
                });
            }
            Kind::OneOf(variants) => self.one_of(ui, node, variants, ptr, v),
            Kind::Array { items, min, max, .. } => {
                // a short list of numbers: one row of boxes, with + / - when its length may change
                let arr = v.as_array().cloned().unwrap_or_default();
                let item = items.as_deref();
                for (i, x) in arr.iter().enumerate() {
                    if let Some(item) = item
                        && let Some(e) = self.number(ui, &item.kind, &model::child_pointer(ptr, &i.to_string()), x)
                    {
                        self.typed += 1;
                        self.out.push(e);
                    }
                }
                let more = max.is_none_or(|m| arr.len() < m);
                let fewer = arr.len() > min.unwrap_or(0);
                if (more || fewer) && crate::layout::add_if(ui, more, "The list is full.", egui::Button::new("+").small()).clicked() {
                    let new = item.map_or(json!(0), model::default_value);
                    self.out.extend(model::array_add(ptr, Some(v), new));
                }
                if (more || fewer) && crate::layout::add_if(ui, fewer, "The list cannot be shorter.", egui::Button::new("-").small()).clicked() {
                    self.out.extend(model::array_remove(ptr, v, arr.len() - 1));
                }
            }
            _ => self.raw(ui, ptr, v),
        }
    }

    /// A value of one of several shapes ([`Kind::OneOf`]): a drop-down of the shapes (picking another writes that shape's new value),
    /// then the value in the shape it fits: nothing more for a constant, a box per property for an object (`{"time": 1.0}`), the
    /// shape's own editor otherwise. A value that fits no shape is raw JSON.
    fn one_of(&mut self, ui: &mut egui::Ui, node: &Node, variants: &[Node], ptr: &str, v: &Value) {
        let at = node.fitting(v);
        let text = at.map_or_else(|| "(other)".to_string(), |i| variant_label(&variants[i]));
        egui::ComboBox::from_id_salt(self.id.with(("one of", ptr))).selected_text(text).show_ui(ui, |ui| {
            for (i, n) in variants.iter().enumerate() {
                let mut r = ui.selectable_label(at == Some(i), variant_label(n));
                if !n.description.is_empty() {
                    r = r.on_hover_text(&n.description);
                }
                if r.clicked() && at != Some(i) {
                    self.out.push(Edit::set(ptr, model::new_value(n)));
                }
            }
        });
        let Some(i) = at else { return self.raw(ui, ptr, v) };
        let n = &variants[i];
        match &n.kind {
            Kind::Enum(values) if values.len() == 1 => {}
            Kind::Object { props } => {
                for (k, p) in props {
                    let cp = model::child_pointer(ptr, k);
                    match v.get(k) {
                        Some(x) if !p.is_compound() => {
                            // a one-property shape is named by the drop-down already (`Time`)
                            if props.len() > 1 {
                                ui.label(shown(k, p, Slot::Field));
                            }
                            self.editor(ui, p, &cp, x);
                        }
                        Some(x) => {
                            ui.label(shown(k, p, Slot::Field));
                            self.raw(ui, &cp, x);
                        }
                        None => {
                            if ui.small_button(format!("Set {}", shown(k, p, Slot::Field))).clicked() {
                                self.out.push(Edit::set(cp, model::new_value(p)));
                            }
                        }
                    }
                }
            }
            _ if !n.is_compound() => self.editor(ui, n, ptr, v),
            _ => self.raw(ui, ptr, v),
        }
    }

    /// A text field with suggested values (`examples`): a drop-down of them, then [`CUSTOM`], which shows a text box for any other
    /// text. A value that is not in the list shows as custom and is kept as it is. Picking a value is one step (not typing); the
    /// custom box types like any text box.
    fn suggested(&mut self, ui: &mut egui::Ui, node: &Node, ptr: &str, v: &Value) {
        let current = v.as_str().unwrap_or_default();
        let key = self.id.with(("custom", ptr));
        let listed = node.examples.iter().any(|e| e == current);
        let mut custom = (!listed && !current.is_empty()) || ui.data(|d| d.get_temp::<bool>(key)).unwrap_or(false);
        let text = if custom {
            CUSTOM.to_string()
        } else if current.is_empty() {
            "(none)".to_string()
        } else {
            current.to_string()
        };
        egui::ComboBox::from_id_salt(self.id.with(("suggested", ptr))).selected_text(text).show_ui(ui, |ui| {
            for e in &node.examples {
                if ui.selectable_label(!custom && e == current, e).clicked() {
                    custom = false;
                    ui.data_mut(|d| d.remove_temp::<bool>(key));
                    if e != current {
                        self.out.push(Edit::set(ptr, json!(e)));
                    }
                }
            }
            if ui.selectable_label(custom, CUSTOM).on_hover_text("Type your own value").clicked() {
                custom = true;
                ui.data_mut(|d| d.insert_temp(key, true));
            }
        });
        if custom {
            let mut s = current.to_string();
            if ui.add(egui::TextEdit::singleline(&mut s).desired_width(140.0).hint_text("your own")).changed() {
                self.typed += 1;
                self.out.push(Edit::set(ptr, json!(s)));
            }
        }
    }

    /// A number box for `v` (an integer stays an integer); the edit when it changed.
    fn number(&self, ui: &mut egui::Ui, kind: &Kind, ptr: &str, v: &Value) -> Option<Edit> {
        let range = match kind {
            Kind::Integer(r) | Kind::Number(r) => *r,
            _ => model::Range::default(),
        };
        let integer = matches!(kind, Kind::Integer(_));
        let mut x = v.as_f64().unwrap_or(0.0);
        let mut drag =
            egui::DragValue::new(&mut x).update_while_editing(false).range(range.min.unwrap_or(f64::MIN)..=range.max.unwrap_or(f64::MAX)).speed(if integer { 0.1 } else { 0.05 });
        if integer {
            drag = drag.max_decimals(0);
        }
        let r = ui.add(drag);
        r.changed().then(|| Edit::set(ptr, model::number_value(kind, x, r.dragged(), v.is_i64() || v.is_u64())))
    }

    /// Raw JSON text, committed when the box loses focus and the text parses.
    fn raw(&mut self, ui: &mut egui::Ui, ptr: &str, v: &Value) {
        let key = self.id.with(("raw", ptr));
        let mut text: String = ui.data(|d| d.get_temp(key)).unwrap_or_else(|| v.to_string());
        let parsed = serde_json::from_str::<Value>(&text);
        let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(200.0).text_color_opt(parsed.is_err().then_some(ERROR)));
        if parsed.is_err() {
            r.clone().on_hover_text("Not valid JSON: the change is kept only when it parses");
        }
        if r.changed() {
            ui.data_mut(|d| d.insert_temp(key, text.clone()));
        }
        if r.lost_focus() {
            ui.data_mut(|d| d.remove_temp::<String>(key));
            if let Ok(p) = parsed
                && p != *v
            {
                self.out.push(Edit::set(ptr, p));
            }
        }
    }

    /// A key the schema does not list: yellow row with its raw value, a "Rename to" list of the known keys and Remove.
    fn unknown_row(&mut self, ui: &mut egui::Ui, parent: &str, key: &str, known: &[String]) {
        if self.managed(parent, key) {
            return;
        }
        let doc = self.doc;
        let ptr = model::child_pointer(parent, key);
        let base_v = self.base_at(&ptr);
        // A key the file below has and the mod leaves alone (retail ships carry keys the schema does not list): shown, never a warning,
        // and there is nothing to remove or rename here.
        if base_v.is_some() && base_v == doc.pointer(&ptr) {
            let r = ui.horizontal(|ui| {
                ui.weak(format!("`{key}`"));
                if let Some(v) = doc.pointer(&ptr) {
                    ui.weak(brief(v));
                }
                ui.weak("unchanged, not a known field").on_hover_text("The parent has this key and the schema does not list it; it is kept as it is");
            });
            self.mark(ui, r.response.rect, &ptr);
            self.notes(ui, &ptr);
            return;
        }
        let obj = doc.pointer(parent);
        let taken = |k: &str| obj.and_then(Value::as_object).is_some_and(|m| m.contains_key(k));
        let r = ui.horizontal(|ui| {
            ui.colored_label(WARNING, format!("Unknown field: {key}"))
                .on_hover_text(format!("unknown key `{key}`: the schema does not list it. Rename it to a known field, or remove it"));
            if let Some(v) = doc.pointer(&ptr) {
                ui.weak(brief(v));
            }
            egui::ComboBox::from_id_salt(self.id.with(("unknown", &ptr))).selected_text("Rename to").show_ui(ui, |ui| {
                for k in known.iter().filter(|k| !taken(k)) {
                    if ui.selectable_label(false, k).clicked()
                        && let Some(o) = obj
                    {
                        self.out.extend(model::rename_key(parent, o, key, k));
                    }
                }
            });
            if ui.button(if base_v.is_some() { "Reset to parent" } else { "Remove" }).clicked() {
                self.out.push(model::reset_to_base(&ptr, base_v));
            }
        });
        self.mark(ui, r.response.rect, &ptr);
        self.notes(ui, &ptr);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::apply;

    /// Runs one frame of the form for `schema` (a headless egui context) and returns its edits.
    fn frame(schema: &Value, doc: &Value, ctx: &FormCtx) -> Vec<Edit> {
        let egui_ctx = egui::Context::default();
        let mut out = vec![];
        for _ in 0..2 {
            // two frames: the first lays out, the second sees the memory of the first
            let mut full = egui_ctx.run_ui(egui::RawInput::default(), |ui| {
                out = show(ui, schema, doc, ctx, egui::Id::new("form"));
            });
            full.textures_delta.clear();
        }
        out
    }

    fn schema(name: &str) -> Value {
        openprocyon::authoring::schemas().into_iter().find(|(n, _)| *n == name).unwrap().1
    }

    /// One frame at `t` with `events`; `above` draws that many buttons before the form, the way the panel's buttons come and go.
    fn run(
        egui_ctx: &egui::Context,
        doc: &Value,
        base: &Value,
        findings: &[FieldNote],
        above: usize,
        events: Vec<egui::Event>,
    ) -> (Vec<Edit>, Vec<(String, egui::Pos2, egui::Vec2)>) {
        let schema = crate::ships_panel::form_schema(schema("ship.schema.json"));
        let ctx = FormCtx {
            base: Some(base),
            findings,
            focus: None,
            hidden: &[],
            refs: None,
            add_elsewhere: &[],
            read_only: false,
            removes_inherited: false,
            import_model: None,
            derived: &[],
        };
        let mut out = vec![];
        let mut full = egui_ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| {
            for i in 0..above {
                let _ = ui.button(format!("above {i}"));
            }
            out = show(ui, &schema, doc, &ctx, egui::Id::new("ship form"));
        });
        full.textures_delta.clear();
        let mut texts = vec![];
        fn walk(shape: &egui::Shape, out: &mut Vec<(String, egui::Pos2, egui::Vec2)>) {
            match shape {
                egui::Shape::Text(t) => out.push((t.galley.text().to_string(), t.pos, t.galley.size())),
                egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                _ => {}
            }
        }
        full.shapes.iter().for_each(|c| walk(&c.shape, &mut texts));
        (out, texts)
    }

    #[test]
    fn a_field_coming_into_view_above_the_box_being_typed_in_does_not_take_its_focus() {
        // "Show all fields" is off: the ship's scene (listed before the points in Basics) is not set and hidden until a finding
        // names it; then it comes into view above the points box being typed in.
        let base = json!({"race": "Navy", "points": 10});
        let doc = base.clone();
        let egui_ctx = egui::Context::default();
        run(&egui_ctx, &doc, &base, &[], 0, vec![]);
        let (_, texts) = run(&egui_ctx, &doc, &base, &[], 0, vec![]);
        let (_, pos, size) = texts.iter().find(|(t, _, _)| t == "Victory point cost").cloned().expect("a points label");
        let click = egui::pos2(pos.x + size.x + 8.0 + 10.0, pos.y + size.y / 2.0);
        let button = |pressed| egui::Event::PointerButton { pos: click, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        run(&egui_ctx, &doc, &base, &[], 0, vec![egui::Event::PointerMoved(click), button(true)]);
        run(&egui_ctx, &doc, &base, &[], 0, vec![button(false)]);
        let focused = egui_ctx.memory(|m| m.focused()).expect("the click put the number box in edit mode");
        let findings = [FieldNote { pointer: "/scene".into(), level: Level::Warning, message: "w".into() }];
        run(&egui_ctx, &doc, &base, &findings, 0, vec![]);
        let (_, texts) = run(&egui_ctx, &doc, &base, &findings, 0, vec![]);
        let (_, moved, _) = texts.iter().find(|(t, _, _)| t == "Victory point cost").cloned().expect("a points label");
        assert!(moved.y > pos.y + 5.0, "the finding shows a field above the points: {} -> {}", pos.y, moved.y);
        run(&egui_ctx, &doc, &base, &findings, 0, vec![]);
        assert_eq!(egui_ctx.memory(|m| m.focused()), Some(focused), "the box being typed in keeps its focus");
        assert!(egui_ctx.read_response(focused).is_some(), "and its id");
    }

    #[test]
    fn a_box_in_a_map_entry_or_list_item_keeps_its_focus_when_something_appears_above_it() {
        // a map of numbers and a list of numbers: their rows are drawn by the map and the list, not as fields
        let schema = json!({"type": "object", "properties": {
            "m": {"type": "object", "additionalProperties": {"type": "integer"}},
            "l": {"type": "array", "items": {"type": "integer"}}
        }});
        let doc = json!({"m": {"a": 1, "b": 2}, "l": [3, 4]});
        for (label, above, open) in [("b", "/m/a", "/m"), ("[1]", "/l/0", "/l")] {
            let egui_ctx = egui::Context::default();
            let frame = |findings: &[FieldNote], events: Vec<egui::Event>| {
                // the focus opens the section of the map or list
                let ctx = FormCtx {
                    base: None,
                    findings,
                    focus: Some(open),
                    hidden: &[],
                    refs: None,
                    add_elsewhere: &[],
                    read_only: false,
                    removes_inherited: false,
                    import_model: None,
                    derived: &[],
                };
                let mut texts = vec![];
                let mut full = egui_ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| {
                    let _ = show(ui, &schema, &doc, &ctx, egui::Id::new("form"));
                });
                full.textures_delta.clear();
                fn walk(shape: &egui::Shape, out: &mut Vec<(String, egui::Pos2, egui::Vec2)>) {
                    match shape {
                        egui::Shape::Text(t) => out.push((t.galley.text().to_string(), t.pos, t.galley.size())),
                        egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                        _ => {}
                    }
                }
                full.shapes.iter().for_each(|c| walk(&c.shape, &mut texts));
                texts
            };
            frame(&[], vec![]);
            let texts = frame(&[], vec![]);
            let (_, pos, size) = texts.iter().find(|(t, _, _)| t == label).cloned().unwrap_or_else(|| panic!("{label}: {texts:?}"));
            let click = egui::pos2(pos.x + size.x + 8.0 + 10.0, pos.y + size.y / 2.0);
            let button = |pressed| egui::Event::PointerButton { pos: click, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            frame(&[], vec![egui::Event::PointerMoved(click), button(true)]);
            frame(&[], vec![button(false)]);
            let focused = egui_ctx.memory(|m| m.focused()).expect("the click put the number box in edit mode");
            // a finding on the entry above: its note comes into view above the box
            let findings = [FieldNote { pointer: above.into(), level: Level::Warning, message: "w".into() }];
            frame(&findings, vec![]);
            let texts = frame(&findings, vec![]);
            let (_, moved, _) = texts.iter().find(|(t, _, _)| t == label).cloned().unwrap();
            assert!(moved.y > pos.y + 5.0, "{label}: the note is above the box: {} -> {}", pos.y, moved.y);
            frame(&findings, vec![]);
            assert_eq!(egui_ctx.memory(|m| m.focused()), Some(focused), "{label}: the box being typed in keeps its focus");
        }
    }

    #[test]
    fn a_button_appearing_above_the_form_does_not_take_focus_from_the_box_being_typed_in() {
        let base = json!({"race": "Navy", "points": 10});
        let doc = json!({"race": "Navy", "points": 10});
        let egui_ctx = egui::Context::default();
        let (_, texts) = run(&egui_ctx, &doc, &base, &[], 0, vec![]);
        let (_, texts2) = run(&egui_ctx, &doc, &base, &[], 0, vec![]);
        assert_eq!(texts.len(), texts2.len());
        let (_, pos, size) = texts2.iter().find(|(t, _, _)| t == "Victory point cost").cloned().expect("a points label");
        let click = egui::pos2(pos.x + size.x + 8.0 + 10.0, pos.y + size.y / 2.0);
        let button = |pressed| egui::Event::PointerButton { pos: click, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        run(&egui_ctx, &doc, &base, &[], 0, vec![egui::Event::PointerMoved(click), button(true)]);
        run(&egui_ctx, &doc, &base, &[], 0, vec![button(false)]);
        run(&egui_ctx, &doc, &base, &[], 0, vec![]);
        let focused = egui_ctx.memory(|m| m.focused()).expect("the click put the number box in edit mode");
        assert!(egui_ctx.read_response(focused).is_some(), "the focused box exists");
        // the first edit makes a button appear above the form: the same box is still there, still focused
        for above in [1, 2, 0, 3] {
            run(&egui_ctx, &doc, &base, &[], above, vec![]);
            run(&egui_ctx, &doc, &base, &[], above, vec![]);
            assert_eq!(egui_ctx.memory(|m| m.focused()), Some(focused), "{above} buttons above");
            assert!(egui_ctx.read_response(focused).is_some(), "{above} buttons above: the box kept its id");
        }
    }

    #[test]
    fn the_ship_form_draws_and_returns_no_edits_without_input() {
        let ship: Value = serde_json::from_str(include_str!("../../tests/fixtures/form/ship.json")).unwrap();
        let parent = json!({"race": "Other", "sections": {"Hull": {"hp": 10}, "Keel": {"hp": 5}}, "guns": {"Gun_A": {"arc_deg": 10}}, "crew_posts": {"Gunners": 1}, "ring": 0.7, "tow": {"tower": [1, 1, 1]}});
        let findings = [
            FieldNote { pointer: "/guns/Gun_A/arc_deg".into(), level: Level::Error, message: "too wide".into() },
            FieldNote { pointer: "/engines/1/fx".into(), level: Level::Warning, message: "unknown effect".into() },
            FieldNote { pointer: "/nowhere".into(), level: Level::Warning, message: "not drawn".into() },
        ];
        for focus in [None, Some("/guns/Gun_B/arc_deg"), Some("/sections/Hull/destruct/fx"), Some("/sigth")] {
            for inherited in [None, Some(&parent)] {
                let ctx = FormCtx {
                    base: inherited,
                    findings: &findings,
                    focus,
                    hidden: &[],
                    refs: None,
                    add_elsewhere: &[],
                    read_only: false,
                    removes_inherited: false,
                    import_model: None,
                    derived: &[],
                };
                assert!(frame(&schema("ship.schema.json"), &ship, &ctx).is_empty(), "{focus:?}");
            }
        }
        // an empty document and a document of the wrong shape do not panic either
        let ctx = FormCtx {
            base: Some(&parent),
            findings: &[],
            focus: None,
            hidden: &[],
            refs: None,
            add_elsewhere: &[],
            read_only: false,
            removes_inherited: false,
            import_model: None,
            derived: &[],
        };
        for doc in [json!({}), json!(null), json!({"guns": [1], "engines": {"a": 1}, "points": "x", "physics": 5})] {
            assert!(frame(&schema("ship.schema.json"), &doc, &ctx).is_empty());
        }
    }

    #[test]
    fn the_other_schemas_draw_too() {
        let ctx = FormCtx {
            base: None,
            findings: &[],
            focus: None,
            hidden: &[],
            refs: None,
            add_elsewhere: &[],
            read_only: false,
            removes_inherited: false,
            import_model: None,
            derived: &[],
        };
        let guns = json!({"$schema": "guns.schema.json", "Test Gun": {"Mount Type": "Medium Mount", "MuzzleSpeed": 10, "BulletsPerBurst": 3, "BulletAffectedByGravity": false, "visual": {"base": "b", "pivot": [0, 0, 0], "muzzles": [[0, 1, 0], [1, 1, 0]]}, "beam": {"charge": 1}, "typo_key": 1}});
        assert!(frame(&schema("guns.schema.json"), &guns, &ctx).is_empty());
        let bullets =
            json!({"B": {"lifetime": 2.5, "impact_snd": {"Wood": ["a", "b"]}, "damage": {"Wood": [1, 2, 0, 0, 0]}, "blast": {"x": 1}, "physics": {"Mass": 3}, "oops": 1}});
        assert!(frame(&schema("bullets.schema.json"), &bullets, &ctx).is_empty());
        let crew = json!({"Ship": [{"name": "Crew_Walk_0_0", "pos": [1, 2, 3], "rot": null}]});
        assert!(frame(&schema("crew_nodes.schema.json"), &crew, &ctx).is_empty());
        let m = json!({"id": "m", "format": 1, "requires": ["a", "b"], "extra": true});
        let inh = json!({"id": "p", "name": "Parent"});
        let ctx = FormCtx {
            base: Some(&inh),
            findings: &[],
            focus: Some("/requires/1"),
            hidden: &[],
            refs: None,
            add_elsewhere: &[],
            read_only: false,
            removes_inherited: false,
            import_model: None,
            derived: &[],
        };
        assert!(frame(&schema("mod.schema.json"), &m, &ctx).is_empty());
    }

    #[test]
    fn the_unknown_key_rename_produces_a_working_edit() {
        let ship: Value = serde_json::from_str(include_str!("../../tests/fixtures/form/ship.json")).unwrap();
        let s = schema("ship.schema.json");
        let unknown = openprocyon::authoring::unknown_keys(&s, &ship);
        let sigth = unknown.iter().find(|(p, _)| p == "sigth").expect("the typo is reported");
        assert!(sigth.1.iter().any(|k| k == "sight"), "known keys are offered");
        let found = openprocyon::authoring::unknown_key_findings(&s, &ship, "");
        let ptr = found.iter().find(|f| f.path == "sigth").expect("the typo is a finding too").pointer.clone();
        assert_eq!(ptr, "/sigth");
        let (parent, key) = model::split_pointer(&ptr).unwrap();
        let mut doc = ship.clone();
        let edits = model::rename_key(&parent, doc.pointer(&parent).unwrap(), &key, "sight");
        let applied: Vec<Edit> = edits.iter().map(|e| apply(&mut doc, e).unwrap()).collect();
        assert_eq!(doc["sight"], 300);
        assert!(doc.get("sigth").is_none());
        for e in applied.iter().rev() {
            edit::undo(&mut doc, e).unwrap();
        }
        assert_eq!(doc, ship);
    }

    /// Every piece of text one frame of the form paints (labels, buttons, hover-less), in drawing order.
    fn painted(schema: &Value, doc: &Value, ctx: &FormCtx) -> Vec<String> {
        fn walk(shape: &egui::Shape, out: &mut Vec<String>) {
            match shape {
                egui::Shape::Text(t) => out.push(t.galley.text().to_string()),
                egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                _ => {}
            }
        }
        let egui_ctx = egui::Context::default();
        let mut texts = vec![];
        for _ in 0..2 {
            texts.clear();
            let mut full = egui_ctx.run_ui(egui::RawInput::default(), |ui| {
                show(ui, schema, doc, ctx, egui::Id::new("painted"));
            });
            full.textures_delta.clear();
            full.shapes.iter().for_each(|c| walk(&c.shape, &mut texts));
        }
        texts
    }

    fn has(texts: &[String], s: &str) -> bool {
        texts.iter().any(|t| t == s)
    }

    #[test]
    fn inherited_fields_show_a_badge_and_never_reset_while_changed_ones_can_go_back() {
        let ship = schema("ship.schema.json");
        let ship = crate::ships_panel::form_schema(ship);
        let base = json!({"race": "Navy", "points": 10, "extends": "x"});
        // the merged document: race inherited, points overridden, sight added; `extends` is the project's business
        let doc = json!({"race": "Navy", "points": 12, "sight": 300, "extends": "x"});
        let ctx = FormCtx {
            base: Some(&base),
            findings: &[],
            focus: None,
            hidden: &[],
            refs: None,
            add_elsewhere: &[],
            read_only: false,
            removes_inherited: false,
            import_model: None,
            derived: &[],
        };
        let t = painted(&ship, &doc, &ctx);
        assert!(has(&t, "unchanged") && has(&t, "changed") && has(&t, "added"), "{t:?}");
        assert_eq!(t.iter().filter(|x| *x == "Reset to parent").count(), 2, "points and sight, not race: {t:?}");
        assert!(!t.iter().any(|x| x.contains("Remove")), "{t:?}");
        // only inherited values: no Reset anywhere
        let same = json!({"race": "Navy", "points": 10});
        let t = painted(&ship, &same, &ctx);
        assert!(has(&t, "unchanged") && !t.iter().any(|x| x.contains("Reset") || x.contains("Remove")), "{t:?}");
        // `extends` is not a field (and not "not set")
        assert!(!t.iter().any(|x| x.contains("extends")), "{t:?}");
        let raw = schema("ship.schema.json");
        let t = painted(&raw, &same, &ctx);
        assert!(!t.iter().any(|x| x == "extends" || x == "set"), "managed keys are skipped when there is a base: {t:?}");
        // without a base the old behaviour stays: Reset on a set key, no badges
        let alone = FormCtx {
            base: None,
            findings: &[],
            focus: None,
            hidden: &[],
            refs: None,
            add_elsewhere: &[],
            read_only: false,
            removes_inherited: false,
            import_model: None,
            derived: &[],
        };
        let t = painted(&ship, &same, &alone);
        assert!(has(&t, "Reset") && !has(&t, "unchanged"), "{t:?}");
    }

    #[test]
    fn a_retail_key_the_schema_lacks_is_shown_read_only_and_only_the_mods_own_unknown_keys_warn() {
        let ship = crate::ships_panel::form_schema(schema("ship.schema.json"));
        let base = json!({"race": "Navy", "entity": 7, "skipped_guns": ["a"]});
        let doc = json!({"race": "Navy", "entity": 7, "skipped_guns": ["a"], "sigth": 3});
        let ctx = FormCtx {
            base: Some(&base),
            findings: &[],
            focus: None,
            hidden: &[],
            refs: None,
            add_elsewhere: &[],
            read_only: false,
            removes_inherited: false,
            import_model: None,
            derived: &[],
        };
        let t = painted(&ship, &doc, &ctx);
        assert!(has(&t, "`entity`") && has(&t, "`skipped_guns`"), "{t:?}");
        assert!(t.iter().any(|x| x.contains("Unknown field: sigth")), "{t:?}");
        assert!(!t.iter().any(|x| x.contains("Unknown field: entity") || x.contains("Unknown field: skipped_guns")), "{t:?}");
        assert_eq!(t.iter().filter(|x| *x == "Remove").count(), 1, "Remove only for the mod's own typo: {t:?}");
    }

    #[test]
    fn an_entry_of_a_map_hidden_by_its_pointer_is_not_drawn() {
        // the Ships tab leaves the fixed guns out of Guns this way
        let ship = crate::ships_panel::form_schema(schema("ship.schema.json"));
        let doc = json!({"guns": {"Front": {"gun": "Cannon"}, "Ram": {"gun": "Ram"}}});
        let hidden = ["/guns/Ram".to_string()];
        let shown = |hidden: &[String]| {
            painted(
                &ship,
                &doc,
                &FormCtx {
                    base: None,
                    findings: &[],
                    focus: Some("/guns/Front/gun"),
                    hidden,
                    refs: None,
                    add_elsewhere: &[],
                    read_only: false,
                    removes_inherited: false,
                    import_model: None,
                    derived: &[],
                },
            )
        };
        let t = shown(&hidden);
        assert!(has(&t, "Front") && !has(&t, "Ram"), "{t:?}");
        assert!(has(&shown(&[]), "Ram"));
    }

    #[test]
    fn with_no_mod_open_the_retail_file_is_its_own_base_so_every_field_is_inherited() {
        // what the ship and weapons tabs pass with no project: base == the document
        let ship = crate::ships_panel::form_schema(schema("ship.schema.json"));
        let doc = json!({"race": "Navy", "points": 10, "entity": 7, "skipped_guns": ["a"]});
        let t = painted(
            &ship,
            &doc,
            &FormCtx {
                base: Some(&doc),
                findings: &[],
                focus: None,
                hidden: &[],
                refs: None,
                add_elsewhere: &[],
                read_only: true,
                removes_inherited: false,
                import_model: None,
                derived: &[],
            },
        );
        assert!(has(&t, "unchanged") && has(&t, "`entity`") && has(&t, "`skipped_guns`"), "{t:?}");
        assert!(!t.iter().any(|x| x.contains("Reset") || x.contains("Remove") || x.contains("Rename") || x.contains("Unknown field")), "{t:?}");
        let guns = json!({"Test Gun": {"Mount Type": "Medium Mount", "MuzzleSpeed": 10, "response": 3}});
        let entry = &guns["Test Gun"];
        let t = painted(
            &schema("guns.schema.json"),
            entry,
            &FormCtx {
                base: Some(entry),
                findings: &[],
                focus: None,
                hidden: &[],
                refs: None,
                add_elsewhere: &[],
                read_only: true,
                removes_inherited: false,
                import_model: None,
                derived: &[],
            },
        );
        assert!(!t.iter().any(|x| x.contains("Reset") || x.contains("Remove") || x.contains("Unknown field")), "{t:?}");
    }

    #[test]
    fn a_read_only_form_changes_nothing_when_clicked() {
        use egui_kittest::kittest::Queryable;
        let ship = crate::ships_panel::form_schema(schema("ship.schema.json"));
        let doc = json!({"race": "Navy", "points": 10});
        let run = |read_only: bool| {
            let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(800.0, 2000.0)).build_ui_state(
                |ui, out: &mut Vec<Edit>| {
                    let ctx = FormCtx {
                        base: Some(&doc),
                        findings: &[],
                        focus: None,
                        hidden: &[],
                        refs: None,
                        add_elsewhere: &[],
                        read_only,
                        removes_inherited: false,
                        import_model: None,
                        derived: &[],
                    };
                    out.extend(show(ui, &ship, &doc, &ctx, egui::Id::new("ro")));
                },
                Vec::new(),
            );
            h.run();
            h.get_by_label(SHOW_ALL).click(); // the fields that are not set are behind it
            h.run();
            h.run();
            h.query_all_by_label("Set").next().expect("a field that is not set has Set").click();
            h.run();
            h.run();
            h.state().clone()
        };
        assert!(!run(false).is_empty(), "an editable form's Set writes the key");
        assert!(run(true).is_empty(), "a read-only form writes nothing");
    }

    /// The edits of each frame that had any, with whether they were typing.
    type EditLog = Vec<(Vec<Edit>, bool)>;

    /// A harness drawing `mod.json` with the Mod tab's schema: the state is the document (each frame's edits applied to it) and the
    /// edits of each frame that had any, with whether they were typing.
    fn mod_form(doc: Value, read_only: bool) -> egui_kittest::Harness<'static, (Value, EditLog)> {
        let schema = crate::project_panel::mod_schema();
        egui_kittest::Harness::builder().with_size(egui::vec2(900.0, 900.0)).build_ui_state(
            move |ui, (doc, log): &mut (Value, EditLog)| {
                let ctx = FormCtx {
                    base: None,
                    findings: &[],
                    focus: None,
                    hidden: &[],
                    refs: None,
                    add_elsewhere: &[],
                    read_only,
                    removes_inherited: false,
                    import_model: None,
                    derived: &[],
                };
                let (edits, typing) = show_typed(ui, &schema, doc, &ctx, egui::Id::new("mod"));
                for e in &edits {
                    apply(doc, e).unwrap();
                }
                if !edits.is_empty() {
                    log.push((edits, typing));
                }
            },
            (doc, Vec::new()),
        )
    }

    #[test]
    fn a_text_field_with_examples_is_a_drop_down_with_custom() {
        use egui_kittest::kittest::Queryable;
        let mut h = mod_form(json!({"id": "m", "category": "Other"}), false);
        h.run();
        let all = ["Ships", "Weapons", "Maps", "Missions", "Campaign", "Gameplay", "Visuals", "Sound", "Other", CUSTOM];
        let before: Vec<usize> = all.iter().map(|c| h.query_all_by_label(c).count()).collect();
        h.get_by_value("Other").click(); // the drop-down: its value is the text it shows
        h.run();
        for (c, n) in all.iter().zip(before) {
            assert_eq!(h.query_all_by_label(c).count(), n + 1, "{c} is offered"); // "Missions" is also the label of mod.json's missions
        }
        // choosing a value: one edit, a step of its own (not typing)
        h.get_all_by_label("Visuals").last().unwrap().click();
        h.run();
        h.run();
        assert_eq!(h.state().0["category"], "Visuals");
        assert_eq!(h.state().1.len(), 1);
        assert_eq!(h.state().1[0], (vec![Edit::set("/category", json!("Visuals"))], false));
        // "Custom..." writes nothing and shows a box; what is typed there is typing (it joins the step before, as any text box)
        h.get_by_value("Visuals").click();
        h.run();
        h.get_by_label(CUSTOM).click();
        h.run();
        h.run();
        assert_eq!(h.state().1.len(), 1, "choosing Custom... changes nothing yet");
        let boxed = h.get_all_by_value("Visuals").next().unwrap(); // the box: the drop-down now says Custom...
        boxed.focus();
        boxed.type_text("!");
        h.run();
        h.run();
        assert_eq!(h.state().0["category"], "Visuals!");
        assert!(h.state().1[1..].iter().all(|(_, typing)| *typing), "{:?}", h.state().1);
        assert!(h.query_by_value(CUSTOM).is_some(), "a value outside the list shows as custom");
    }

    #[test]
    fn a_value_outside_the_examples_is_shown_as_custom_and_kept() {
        use egui_kittest::kittest::Queryable;
        let doc = json!({"id": "m", "category": "Fan art"});
        for read_only in [false, true] {
            let mut h = mod_form(doc.clone(), read_only);
            h.run();
            h.run();
            assert!(h.query_by_value(CUSTOM).is_some() && h.query_all_by_value("Fan art").next().is_some(), "the drop-down says custom, the box holds the text");
            assert!(h.state().1.is_empty() && h.state().0 == doc, "drawing it changes nothing");
        }
        // read-only: choosing from the list writes nothing
        let mut h = mod_form(json!({"id": "m", "category": "Other"}), true);
        h.run();
        h.get_by_value("Other").click();
        h.run();
        if let Some(n) = h.query_by_label("Ships") {
            n.click();
        }
        h.run();
        assert!(h.state().1.is_empty());
    }

    #[test]
    fn an_inherited_map_entry_has_no_rename_and_remove_only_in_an_extends_file_but_the_mods_own_entry_has_both() {
        let ship = crate::ships_panel::form_schema(schema("ship.schema.json"));
        let doc = json!({"points": 10, "guns": {"M1": {"gun": "G1", "arc_deg": 90}}});
        let t = painted(
            &ship,
            &doc,
            &FormCtx {
                base: Some(&doc),
                findings: &[],
                focus: Some("/guns/M1"),
                hidden: &[],
                refs: None,
                add_elsewhere: &[],
                read_only: false,
                removes_inherited: false,
                import_model: None,
                derived: &[],
            },
        );
        assert!(!t.iter().any(|x| x.contains("Rename") || x == "Remove"), "{t:?}");
        // in an `extends` file the inherited entry can go (the save writes it in `unset`), but not be renamed
        let t = painted(
            &ship,
            &doc,
            &FormCtx {
                base: Some(&doc),
                findings: &[],
                focus: Some("/guns/M1"),
                hidden: &[],
                refs: None,
                add_elsewhere: &[],
                read_only: false,
                removes_inherited: true,
                import_model: None,
                derived: &[],
            },
        );
        assert!(has(&t, "Remove") && !t.iter().any(|x| x.contains("Rename")), "{t:?}");
        let base = json!({"points": 10, "guns": {}});
        let t = painted(
            &ship,
            &doc,
            &FormCtx {
                base: Some(&base),
                findings: &[],
                focus: Some("/guns/M1"),
                hidden: &[],
                refs: None,
                add_elsewhere: &[],
                read_only: false,
                removes_inherited: false,
                import_model: None,
                derived: &[],
            },
        );
        assert!(has(&t, "Rename") && has(&t, "Remove"), "{t:?}");
    }

    #[test]
    fn the_ship_forms_guns_have_no_add_row_and_point_to_the_3d_view() {
        let ship = crate::ships_panel::form_schema(schema("ship.schema.json"));
        let doc = json!({"points": 10, "guns": {"M1": {"gun": "G9", "arc_deg": 90}}});
        let ctx = |add_elsewhere| FormCtx {
            base: None,
            findings: &[],
            focus: Some("/guns/M1"),
            hidden: &[],
            refs: None,
            add_elsewhere,
            read_only: false,
            removes_inherited: false,
            import_model: None,
            derived: &[],
        };
        let adds = |t: &[String]| t.iter().filter(|x| *x == "Add").count();
        let plain = painted(&ship, &doc, &ctx(&[]));
        let t = painted(&ship, &doc, &ctx(crate::ships_panel::ADD_ELSEWHERE));
        assert_eq!(adds(&t) + 1, adds(&plain), "the guns map lost its Add: {t:?}");
        assert!(t.iter().any(|x| x.contains("3D ship view")), "{t:?}");
        assert!(!plain.iter().any(|x| x.contains("3D ship view")));
    }

    fn alone<'a>(focus: Option<&'a str>, derived: &'a [(String, Value)]) -> FormCtx<'a> {
        FormCtx { base: None, findings: &[], focus, hidden: &[], refs: None, add_elsewhere: &[], read_only: false, removes_inherited: false, import_model: None, derived }
    }

    /// A harness drawing `doc` with `schema` (each frame's edits applied to it; the state keeps every edit), focused on `focus`, laid
    /// over an empty parent (so no field is a new entry's required one).
    fn form_harness(schema: Value, doc: Value, focus: &'static str, derived: Vec<(String, Value)>) -> egui_kittest::Harness<'static, (Value, Vec<Edit>)> {
        let empty = json!({});
        egui_kittest::Harness::builder().with_size(egui::vec2(1200.0, 1600.0)).build_ui_state(
            move |ui, (doc, log): &mut (Value, Vec<Edit>)| {
                let ctx = FormCtx { base: Some(&empty), ..alone(Some(focus), &derived) };
                let edits = show(ui, &schema, doc, &ctx, egui::Id::new("weapon"));
                for e in &edits {
                    apply(doc, e).unwrap();
                }
                log.extend(edits);
            },
            (doc, Vec::new()),
        )
    }

    #[test]
    fn a_separations_moment_is_a_choice_of_shapes_and_each_shape_has_its_own_boxes() {
        use egui_kittest::kittest::Queryable;
        let bullets = crate::weapons_panel::entry_schema(&schema("bullets.schema.json"));
        let mut h = form_harness(bullets.clone(), json!({"cluster": [{"bullet": "B_Light", "at": "apex"}]}), "/cluster/0/at", vec![]);
        h.run();
        h.get_by_value("apex").click(); // the drop-down: its value is the text it shows
        h.run();
        h.get_by_label("Time").click();
        h.run();
        h.run();
        assert_eq!(h.state().0["cluster"][0]["at"], json!({"time": 0.0}), "the new shape, its number filled in");
        let t = painted(&bullets, &h.state().0, &alone(Some("/cluster/0/at"), &[]));
        assert!(has(&t, "Time") && has(&t, "[0] B_Light"), "the shape's box and the separation named by its bullet: {t:?}");
        // a value of no listed shape is raw JSON, not lost
        let t = painted(&bullets, &json!({"cluster": [{"bullet": "B", "at": "never"}]}), &alone(Some("/cluster/0/at"), &[]));
        assert!(has(&t, "(other)") && has(&t, "\"never\""), "{t:?}");
    }

    #[test]
    fn add_item_on_a_bullets_cluster_starts_a_separation_with_the_key_it_needs() {
        use egui_kittest::kittest::Queryable;
        let bullets = crate::weapons_panel::entry_schema(&schema("bullets.schema.json"));
        let mut h = form_harness(bullets, json!({"cluster": []}), "/cluster", vec![]);
        h.run();
        h.get_by_label("Add item").click();
        h.run();
        assert_eq!(h.state().0["cluster"], json!([{"bullet": ""}]));
    }

    #[test]
    fn a_separation_shows_the_bullet_it_needs_even_unset_and_a_fixed_list_names_its_parts() {
        let bullets = crate::weapons_panel::entry_schema(&schema("bullets.schema.json"));
        let t = painted(&bullets, &json!({"cluster": [{}]}), &alone(Some("/cluster/0"), &[]));
        assert!(has(&t, "Child bullet") && !has(&t, "Spread shape"), "the needed key, not the optional ones: {t:?}");
        let t = painted(&bullets, &json!({"travel_snd": ["whoosh", 1.0, 500.0]}), &alone(Some("/travel_snd"), &[]));
        for part in ["Sound", "Volume", "Range"] {
            assert!(has(&t, part), "{part}: {t:?}");
        }
        assert!(!has(&t, "Add item") && !has(&t, "Up") && !has(&t, "Remove"), "the parts keep their places: {t:?}");
    }

    #[test]
    fn an_unset_key_the_engine_fills_in_shows_the_engines_value_and_set_writes_it() {
        use egui_kittest::kittest::Queryable;
        let guns = crate::weapons_panel::entry_schema(&schema("guns.schema.json"));
        let derived = vec![("/icon".to_string(), json!("WeaponBar_GunIcon_Cannon_Heavy"))];
        let t = painted(&guns, &json!({}), &alone(Some("/icon"), &derived));
        assert!(has(&t, "WeaponBar_GunIcon_Cannon_Heavy (filled in from the gun name)"), "{t:?}");
        let t = painted(&guns, &json!({}), &alone(Some("/icon"), &[]));
        assert!(has(&t, "not set, the engine fills it in (gun name)"), "without the value, only where it comes from: {t:?}");
        let mut h = form_harness(guns, json!({}), "/icon", derived);
        h.run();
        h.get_by_label("Set").click();
        h.run();
        assert_eq!(h.state().0, json!({"icon": "WeaponBar_GunIcon_Cannon_Heavy"}));
    }

    #[test]
    fn model_rows_are_listed_under_their_folder_with_weapons_first_for_a_weapon() {
        let ids: Vec<String> = ["Isle", "Moon", "Shell", "Stray"].map(String::from).into();
        let paths: Vec<String> = ["models/scenery/Isle.glb", "models/scenery/sky/Moon.glb", "models/weapons/Shell.glb"].map(String::from).into();
        let rows = |first| model_items(&ids, &paths, first).into_iter().map(|i| (i.group, i.id)).collect::<Vec<_>>();
        let g = |g: &str, id: &str| (g.to_string(), id.to_string());
        assert_eq!(rows(true), [g("weapons", "Shell"), g("", "Stray"), g("scenery", "Isle"), g("scenery/sky", "Moon")]);
        assert_eq!(rows(false), [g("", "Stray"), g("scenery", "Isle"), g("scenery/sky", "Moon"), g("weapons", "Shell")]);
        assert!(model_items(&ids, &[], true).iter().all(|i| i.group.is_empty()), "no paths: one plain list");
    }

    #[test]
    fn a_weapon_model_field_has_import_which_hands_its_pointer_to_the_caller() {
        use egui_kittest::kittest::Queryable;
        let bullets = crate::weapons_panel::entry_schema(&schema("bullets.schema.json"));
        let ids: crate::refs::Ids = vec!["Shell".to_string()].into();
        let lookup = |kind: &str| (kind == "model").then(|| ids.clone());
        let doc = json!({"glb": "Shell.glb", "lifetime": 3});
        let cell = std::cell::Cell::new(None);
        let empty = json!({});
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1200.0, 1600.0)).build_ui(|ui| {
            let ctx = FormCtx { base: Some(&empty), refs: Some(&lookup), import_model: Some(&cell), ..alone(Some("/glb"), &[]) };
            let _ = show(ui, &bullets, &doc, &ctx, egui::Id::new("bullet"));
        });
        h.run();
        h.get_by_label("Import...").click();
        h.run();
        assert_eq!(cell.take().as_deref(), Some("/glb"));
        let t = painted(&bullets, &doc, &FormCtx { base: Some(&empty), refs: Some(&lookup), ..alone(Some("/glb"), &[]) });
        assert!(has(&t, "Shell.glb") && !has(&t, "Import..."), "without the cell no button: {t:?}");
    }

    #[test]
    fn a_field_that_names_another_thing_is_a_picker_of_its_kind() {
        let ship = crate::ships_panel::form_schema(schema("ship.schema.json"));
        let doc = json!({"points": 10, "guns": {"M1": {"gun": "G9", "arc_deg": 90}}});
        let ids: crate::refs::Ids = vec!["G1".to_string(), "G2".to_string()].into();
        let lookup = |kind: &str| (kind == "gun").then(|| ids.clone());
        let ctx = |refs| FormCtx {
            base: None,
            findings: &[],
            focus: Some("/guns/M1"),
            hidden: &[],
            refs,
            add_elsewhere: &[],
            read_only: false,
            removes_inherited: false,
            import_model: None,
            derived: &[],
        };
        let t = painted(&ship, &doc, &ctx(Some(&lookup)));
        assert!(has(&t, "G9 (not in the list)"), "{t:?}");
        let t = painted(&ship, &doc, &ctx(None));
        assert!(!has(&t, "G9 (not in the list)"), "without lists it stays a text box");
    }

    #[test]
    fn a_new_gun_shows_its_required_fields_first_marked_and_open() {
        let guns = crate::weapons_panel::entry_schema(&schema("guns.schema.json"));
        let alone = FormCtx {
            base: None,
            findings: &[],
            focus: None,
            hidden: &[],
            refs: None,
            add_elsewhere: &[],
            read_only: false,
            removes_inherited: false,
            import_model: None,
            derived: &[],
        };
        let t = painted(&guns, &json!({}), &alone);
        let at = |s: &str| t.iter().position(|x| x == s).unwrap_or_else(|| panic!("{s} not in {t:?}"));
        assert!(at("Muzzle speed *") < at("Highest elevation *") && !has(&t, "Mount type"), "required only, an unset optional field is hidden: {t:?}");
        assert!(has(&t, "Turret model *") && has(&t, "Barrel pivot *"), "the required section is open: {t:?}");
        assert!(t.iter().filter(|x| x.starts_with("required, not set")).count() >= 5, "{t:?}");
        // a finding at a required field is drawn next to it, not only in the bottom drawer
        let findings = [FieldNote { pointer: "/MuzzleSpeed".into(), level: Level::Error, message: "the game needs `MuzzleSpeed`".into() }];
        let t = painted(&guns, &json!({}), &FormCtx { findings: &findings, ..alone });
        let at = |s: &str| t.iter().position(|x| x == s).unwrap_or_else(|| panic!("{s} not in {t:?}"));
        assert_eq!(at("the game needs `MuzzleSpeed`"), at("Muzzle speed *") + 3, "label, state, Set, then the finding: {t:?}");
        assert!(!has(&t, "Other findings"));
        // a change to a retail entry needs nothing: no marks, the schema's order
        let base = json!({"MuzzleSpeed": 3});
        let t = painted(&guns, &base, &FormCtx { base: Some(&base), ..alone });
        assert!(!t.iter().any(|x| x.ends_with(" *") || x.starts_with("required")), "{t:?}");
        // read-only (the game's own entry): no marks either
        let t = painted(&guns, &base, &FormCtx { read_only: true, ..alone });
        assert!(!t.iter().any(|x| x.ends_with(" *")), "{t:?}");
    }

    /// [`painted`] of a form whose "Show all fields" is `all`, run for a few frames on one context, each frame's document from `docs`.
    fn frames(schema: &Value, docs: &[Value], ctx: &FormCtx, all: bool) -> Vec<Vec<String>> {
        fn walk(shape: &egui::Shape, out: &mut Vec<String>) {
            match shape {
                egui::Shape::Text(t) => out.push(t.galley.text().to_string()),
                egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                _ => {}
            }
        }
        let egui_ctx = egui::Context::default();
        let id = egui::Id::new("frames");
        egui_ctx.data_mut(|d| d.insert_temp(id.with("show all fields"), all));
        docs.iter()
            .map(|doc| {
                let mut texts = vec![];
                for _ in 0..2 {
                    texts.clear();
                    let mut full = egui_ctx.run_ui(egui::RawInput::default(), |ui| {
                        show(ui, schema, doc, ctx, id);
                    });
                    full.textures_delta.clear();
                    full.shapes.iter().for_each(|c| walk(&c.shape, &mut texts));
                }
                texts
            })
            .collect()
    }

    #[test]
    fn a_form_without_sections_or_required_marks_shows_every_field_and_no_show_all() {
        // mod.json's form: nothing is hidden, so there is nothing for the switch to show
        let plain = json!({"type": "object", "properties": {"id": {"type": "string"}, "description": {"type": "string"}}});
        let ctx = FormCtx {
            base: None,
            findings: &[],
            focus: None,
            hidden: &[],
            refs: None,
            add_elsewhere: &[],
            read_only: false,
            removes_inherited: false,
            import_model: None,
            derived: &[],
        };
        let t = &frames(&plain, &[json!({"id": "m"})], &ctx, false)[0];
        assert!(t.iter().any(|x| x == "Description") && !t.iter().any(|x| x == SHOW_ALL), "{t:?}");
    }

    #[test]
    fn unset_optional_fields_wait_behind_show_all_and_the_ship_form_has_sections() {
        let ship = crate::ships_panel::form_schema(schema("ship.schema.json"));
        let base = json!({"race": "Navy", "points": 10, "core_hp": 80, "physics": {"Mass": 4000}, "sight": 300});
        let doc = json!({"race": "Navy", "points": 12, "core_hp": 80, "physics": {"Mass": 4000}, "sight": 300});
        let ctx = FormCtx {
            base: Some(&base),
            findings: &[],
            focus: None,
            hidden: &[],
            refs: None,
            add_elsewhere: &[],
            read_only: false,
            removes_inherited: false,
            import_model: None,
            derived: &[],
        };
        let t = &frames(&ship, std::slice::from_ref(&doc), &ctx, false)[0];
        assert!(has(t, SHOW_ALL), "{t:?}");
        for shown in ["Race", "Victory point cost", "Core hit points", "Physics", "Sight range", "Basics", "Combat", "Movement"] {
            assert!(has(t, shown), "{shown}: {t:?}");
        }
        for hidden in ["Geometry from ship", "Model from ship", "Fleet screen scene", "Explosion effect", "Look and sound", "Advanced", REQUIRED_HEADING] {
            assert!(!has(t, hidden), "{hidden} is not set and optional, or a section with nothing in it: {t:?}");
        }
        let at = |t: &[String], s: &str| t.iter().position(|x| x == s).unwrap_or_else(|| panic!("{s} not in {t:?}"));
        assert!(at(t, "Basics") < at(t, "Race") && at(t, "Race") < at(t, "Combat") && at(t, "Combat") < at(t, "Core hit points") && at(t, "Movement") < at(t, "Physics"), "{t:?}");
        // all fields: every section, the engine's fill-in shown for a key it derives
        let t = &frames(&ship, std::slice::from_ref(&doc), &ctx, true)[0];
        for shown in ["Geometry from ship", "Explosion effect", "Look and sound", "Advanced"] {
            assert!(has(t, shown), "{shown}: {t:?}");
        }
        assert!(has(t, "not set, the engine fills it in (race and size)"), "explosion_fx: {t:?}");
        // a finding or the focus on an unset field shows it even when the rest is hidden
        let findings = [FieldNote { pointer: "/scene".into(), level: Level::Warning, message: "w".into() }];
        let t = &frames(&ship, std::slice::from_ref(&doc), &FormCtx { findings: &findings, focus: Some("/icon"), ..ctx }, false)[0];
        assert!(has(t, "Fleet screen scene") && has(t, "Icon") && !has(t, "Model from ship"), "{t:?}");
    }

    #[test]
    fn a_field_keeps_its_place_when_it_is_set_or_reset() {
        let ship = crate::ships_panel::form_schema(schema("ship.schema.json"));
        let alone = FormCtx {
            base: None,
            findings: &[],
            focus: None,
            hidden: &[],
            refs: None,
            add_elsewhere: &[],
            read_only: false,
            removes_inherited: false,
            import_model: None,
            derived: &[],
        };
        // all fields shown: setting `scene` does not move anything
        let before = json!({"race": "Navy", "points": 1, "core_hp": 5, "physics": {}});
        let mut after = before.clone();
        after["scene"] = json!("");
        let order = |t: &[String]| {
            t.iter().filter(|x| ["Fleet screen scene", "Name", "Icon", "On the fleet screen", "Basics", "Combat"].contains(&x.as_str())).cloned().collect::<Vec<_>>()
        };
        let f = frames(&ship, &[before.clone(), after.clone()], &alone, true);
        assert_eq!(order(&f[0]), order(&f[1]), "set: same order");
        // all fields hidden: a set field that is reset stays where it was, so the rows below it do not jump up
        let f = frames(&ship, &[after.clone(), before.clone()], &alone, false);
        assert!(has(&f[0], "Fleet screen scene") && has(&f[1], "Fleet screen scene"), "{:?}", f[1]);
        let f = frames(&ship, &[before], &alone, false);
        assert!(!has(&f[0], "Fleet screen scene"), "a fresh look hides it again");
    }

    #[test]
    fn the_schemas_title_is_the_label_and_its_long_text_hint_picks_the_box() {
        let s = json!({"type": "object", "properties": {
            "core_hp": {"title": "Core hit points", "type": "number"},
            "blurb": {"type": "string", "x-multiline": true},
            "description": {"type": "string", "x-multiline": false},
            "sight": {"type": "number"}
        }});
        let doc = json!({"core_hp": 1, "blurb": "a", "description": "b", "sight": 2});
        let t = painted(
            &s,
            &doc,
            &FormCtx {
                base: None,
                findings: &[],
                focus: None,
                hidden: &[],
                refs: None,
                add_elsewhere: &[],
                read_only: false,
                removes_inherited: false,
                import_model: None,
                derived: &[],
            },
        );
        assert!(has(&t, "Core hit points") && !has(&t, "Core HP") && has(&t, "Sight"), "the title, else the key made readable: {t:?}");
        // the box: a multi-line one is as wide as the form; counted through the rects egui paints
        let wide = |key: &str, prop: Value| {
            let s = json!({"type": "object", "properties": {key: prop}});
            let egui_ctx = egui::Context::default();
            let ctx = FormCtx {
                base: None,
                findings: &[],
                focus: None,
                hidden: &[],
                refs: None,
                add_elsewhere: &[],
                read_only: false,
                removes_inherited: false,
                import_model: None,
                derived: &[],
            };
            let mut n = 0;
            for _ in 0..2 {
                let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 600.0))), ..Default::default() };
                let mut full = egui_ctx.run_ui(input, |ui| {
                    show(ui, &s, &json!({key: "x"}), &ctx, egui::Id::new("ml"));
                });
                full.textures_delta.clear();
                n = full.shapes.iter().filter(|c| matches!(&c.shape, egui::Shape::Rect(r) if r.rect.width() > 500.0)).count();
            }
            n
        };
        assert_eq!(wide("t", json!({"type": "string", "x-multiline": true})), 1, "the schema's hint");
        assert_eq!(wide("t", json!({"type": "string"})), 0, "no hint, a key `t`: one line");
        assert_eq!(wide("description", json!({"type": "string"})), 1, "no hint: the fallback by key name");
        assert_eq!(wide("description", json!({"type": "string", "x-multiline": false})), 0, "the schema's false wins over the key name");
    }

    #[test]
    fn hidden_fields_are_not_drawn() {
        let ship = crate::ships_panel::form_schema(schema("ship.schema.json"));
        let doc = json!({"race": "Navy", "points": 10});
        let hidden = ["/race".to_string()];
        let t = painted(
            &ship,
            &doc,
            &FormCtx {
                base: None,
                findings: &[],
                focus: None,
                hidden: &hidden,
                refs: None,
                add_elsewhere: &[],
                read_only: false,
                removes_inherited: false,
                import_model: None,
                derived: &[],
            },
        );
        assert!(!has(&t, "race") && !has(&t, "Race *") && has(&t, "Victory point cost *"), "{t:?}");
    }
}

/// The label shown for a key: for a named property the schema's `title` when it has one, else the key made readable ([`humanise`]);
/// map entries and list items keep their own names.
fn shown(key: &str, node: &Node, slot: Slot) -> String {
    match slot {
        Slot::Field if !node.title.is_empty() => node.title.clone(),
        Slot::Field => humanise(key),
        _ => key.to_string(),
    }
}

/// Hover text of a label: the raw key (when the shown label differs) and the schema description.
fn label_hover(r: egui::Response, key: &str, shown: String, node: &Node, required: bool) {
    let mut parts: Vec<String> = vec![];
    if required {
        parts.push(REQUIRED_HOVER.to_string());
    }
    if !node.description.is_empty() {
        parts.push(node.description.clone());
    }
    if node.engine_key {
        parts.push(ENGINE_KEY_HOVER.to_string());
    }
    if shown != key {
        parts.push(format!("Key: {key}"));
    }
    if !parts.is_empty() {
        r.on_hover_text(parts.join("\n\n"));
    }
}

/// What follows the label of a field a new document must set.
pub const REQUIRED_MARK: &str = "*";

/// The heading of a new document's required fields, above the form's sections.
pub const REQUIRED_HEADING: &str = "Required";

/// The switch at the top of a form.
pub const SHOW_ALL: &str = "Show all fields";

const SHOW_ALL_HOVER: &str = "Also list the optional fields that are not set, to set one. Off: only the fields that are set (here or in the parent), \
     the required ones and those with a problem. Kept for this form until the editor closes.";

/// What an unset field without a parent value or default says: "not set", or, for a key the engine fills in when it is left out
/// (the schema's `x-default-from`), that the engine fills it in and from what (the engine's own word: `model`, `race and size`, ...).
fn unset_text(node: &Node) -> String {
    match &node.default_from {
        Some(from) => format!("not set, the engine fills it in ({})", fill_words(from)),
        None => "not set".to_string(),
    }
}

/// [`unset_text`], with the value the engine fills in when the caller knows it ([`FormCtx::derived`]).
fn derived_text(node: &Node, derived: Option<&Value>) -> String {
    match (derived, &node.default_from) {
        (Some(v), Some(from)) => format!("{} (filled in from the {})", brief(v), fill_words(from)),
        (Some(v), None) => format!("{} (filled in)", brief(v)),
        (None, _) => unset_text(node),
    }
}

/// The hover text of Set on an unset field.
fn set_hover(derived: Option<&Value>) -> &'static str {
    if derived.is_some() { "Write the value the engine fills in, to change it" } else { "Write this key" }
}

/// The name of a variant of a [`Kind::OneOf`] in its drop-down: its title, its value for a constant, its properties for an object
/// (`time`), else the kind of value.
fn variant_label(n: &Node) -> String {
    match &n.kind {
        _ if !n.title.is_empty() => n.title.clone(),
        Kind::Enum(values) if values.len() == 1 => brief(&values[0]),
        Kind::Object { props } if !props.is_empty() => props.iter().map(|(k, p)| shown(k, p, Slot::Field)).collect::<Vec<_>>().join(", "),
        Kind::Integer(_) => "whole number".into(),
        Kind::Number(_) => "number".into(),
        Kind::String => "text".into(),
        Kind::Boolean => "yes / no".into(),
        Kind::Array { .. } => "list".into(),
        Kind::Object { .. } | Kind::Map { .. } => "table".into(),
        _ => "value".into(),
    }
}

/// The hover text's line for a key of the engine's own (`x-origin: engine`).
const ENGINE_KEY_HOVER: &str = "OpenProcyon's own key: the original game has no such setting, so an original entry never sets it.";

/// The engine's `x-default-from` word in plain words: `weapon_panel` (the slot nearest the gun on the weapon panel, the schema's
/// description of `bank`) reads "nearest free slot"; the others are the engine's word with spaces (`race and size`).
fn fill_words(from: &str) -> String {
    match from {
        "weapon_panel" => "nearest free slot".to_string(),
        f => f.replace('_', " "),
    }
}

/// The hover text of [`unset_text`] for a key the engine fills in.
fn unset_hover(node: &Node) -> Option<String> {
    node.default_from
        .as_ref()
        .map(|from| format!("Left out, the engine derives this value when it loads the file (x-default-from: {from}). Set writes the key, to use your own value instead."))
}

/// The hover text of a required field's label.
const REQUIRED_HOVER: &str = "* Required: a new ship, gun or bullet must set this (the mod check reports it while it is missing). A ship that extends another, or a change to an original entry, inherits it.";

/// A readable label for a JSON key: split on `_`, first word capitalised, known acronyms upper-case, known abbreviations spelled
/// out (`fx` effect, `snd` sound). Presentation only.
/// A key that is not a plain snake_case word list (digits-only, spaces, slashes: map keys, ids) is shown as it is.
pub fn humanise(key: &str) -> String {
    const ACRONYMS: [&str; 6] = ["hp", "id", "ai", "ui", "xp", "hud"];
    const WORDS: [(&str, &str); 2] = [("fx", "effect"), ("snd", "sound")];
    let plain = !key.is_empty() && key.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') && key.chars().any(|c| c.is_ascii_lowercase());
    if !plain {
        return key.to_string();
    }
    let words: Vec<&str> = key.split('_').filter(|w| !w.is_empty()).collect();
    words
        .iter()
        .enumerate()
        .map(|(i, w)| {
            let w: &str = WORDS.iter().find(|(a, _)| a == w).map_or(*w, |&(_, word)| word);
            if ACRONYMS.contains(&w) {
                w.to_uppercase()
            } else if i == 0 {
                let mut c = w.chars();
                c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
            } else {
                w.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether a string field holds prose and gets a multi-line box, judged by the last segment of its pointer: the fallback for a
/// field whose schema has no hint ([`Node::multiline`]; the engine's ship, gun, bullet and mod schemas carry it, the others do not).
/// PROVISIONAL key list.
pub fn is_long_text(ptr: &str) -> bool {
    const LONG: [&str; 6] = ["description", "text", "briefing", "summary", "notes", "intro"];
    ptr.rsplit('/').next().is_some_and(|k| LONG.contains(&k))
}

#[cfg(test)]
mod label_tests {
    use super::*;

    #[test]
    fn humanises_keys() {
        assert_eq!(humanise("core_hp"), "Core HP");
        assert_eq!(humanise("explosion_fx"), "Explosion effect");
        assert_eq!(humanise("engine_snd"), "Engine sound");
        assert_eq!(humanise("fx"), "Effect");
        assert_eq!(humanise("crew_posts"), "Crew posts");
        assert_eq!(humanise("game_version"), "Game version");
        assert_eq!(humanise("snd_id"), "Sound ID");
        assert_eq!(humanise("Cutter-1"), "Cutter-1");
        assert_eq!(humanise("12"), "12");
    }

    #[test]
    fn long_text_by_key_name() {
        assert!(is_long_text("/description"));
        assert!(is_long_text("/missions/m1/briefing"));
        assert!(!is_long_text("/name"));
        assert!(!is_long_text("/descriptions/a"));
    }
}
