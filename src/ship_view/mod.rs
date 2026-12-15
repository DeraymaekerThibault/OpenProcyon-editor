//! The 3D ship view (Phase 2, P5): the model's layers drawn from the hit triangles the engine itself sees, the ship's hardpoints as
//! gizmos, and moving or adding a hardpoint with the mouse. Placement lives here and is saved to `ship.json`, never written into the
//! GLB (docs/roadmap.md principle 7).
//!
//! `coords`, `points`, `place` and `pick` are pure and tested headless; `scene` (Bevy) and `panel` (egui) are thin. The project
//! (P3/P4) feeds [`ShipView`] and drains [`ShipView::pending`] into the undo stack; the panel loads a ship by its id or a path.

pub mod coords;
pub mod details;
pub mod guns;
pub mod panel;
pub mod pick;
pub mod place;
pub mod points;
pub mod scene;

use crate::edit::{Edit, apply};
use bevy::math::Vec2;
use bevy::prelude::Resource;
use openprocyon::authoring::{Facts, GunBank, Layer, read_model};
use points::{Hardpoint, Kind};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// What the panel tells the 3D systems about the pointer this frame (egui is the only reader of the mouse, so a window or a widget
/// in front of the view takes the input first). Positions are logical pixels of the window.
#[derive(Clone, Copy, Default, Debug)]
pub struct ViewInput {
    /// The central rect the 3D camera draws in: `(min, max)`; `None` while the tab is not shown.
    pub rect: Option<(Vec2, Vec2)>,
    /// Egui's pixels per point (logical to physical for the camera viewport).
    pub pixels_per_point: f32,
    pub hover: Option<Vec2>,
    pub primary_pressed: bool,
    pub primary_down: bool,
    pub primary_released: bool,
    /// Drag with the right or middle button, for orbiting.
    pub orbit_drag: Vec2,
    pub scroll: f32,
}

/// "10 layers (+2 damage variants)": the layers the view shows, and how many more are damage variants it does not draw (among the
/// layers or the `backdrop`: a ship whose `geometry.json` leaves its model's damage variants out has them there).
pub fn layers_summary(facts: Option<&Facts>, backdrop: &[Layer]) -> String {
    let all = facts.map_or(&[][..], |f| &f.layers[..]);
    let is_damage = |l: &&Layer| points::is_damage_layer(&l.name);
    let shown = all.len() - all.iter().filter(is_damage).count();
    let damage = all.iter().chain(backdrop).filter(is_damage).count();
    let plural = |n: usize, w: &str| format!("{n} {w}{}", if n == 1 { "" } else { "s" });
    if damage == 0 { plural(shown, "layer") } else { format!("{} (+{})", plural(shown, "layer"), plural(damage, "damage variant")) }
}

/// One user action of the view, for the project's undo stack.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    /// The undo step's name ("Move Mount_1", "Rename Mount_1 to Bow").
    pub label: String,
    pub edits: Vec<Edit>,
    /// Typing or dragging a box: may join the step before ([`crate::project::Project::apply_form`]).
    pub typing: bool,
}

/// What a click on the hull will add (set by the "Add" buttons). The new point's name is chosen when it is placed
/// ([`place::free_name`]); the user renames it afterwards if they like.
#[derive(Clone, Debug, PartialEq)]
pub struct Armed {
    pub kind: Kind,
}

impl ShipView {
    /// The name the armed point will get if it is placed now (empty for tow ends and homing).
    pub fn armed_name(&self) -> Option<String> {
        self.armed.as_ref().map(|a| place::free_name(&self.ship, self.facts.as_ref(), a.kind))
    }

    /// Places a point of `kind` at `pos` (game axes, on the hull where the click hit) under a free name, as one undo step, selects it
    /// and stops placing. A gun mount gets the gun and the firing arc chosen in the panel while "Add gun" was armed
    /// ([`ShipView::new_gun`], [`ShipView::new_arc`]); without a gun it is refused. A refusal goes to the status line.
    pub fn place_at(&mut self, kind: Kind, pos: [f64; 3]) {
        let label = place::free_name(&self.ship, self.facts.as_ref(), kind);
        let undo = format!("Add {} {label}", kind.title());
        let edits = match kind {
            Kind::Gun => place::add_gun(&self.ship, &label, pos, self.picked_gun(), self.new_arc),
            _ => place::add_point(&self.ship, self.facts.as_ref(), kind, &label, pos),
        };
        match edits.and_then(|e| self.commit(undo, e)) {
            Ok(()) => {
                let label = match kind {
                    Kind::TowTower => "tower".into(),
                    Kind::TowTowee => "towee".into(),
                    Kind::Homing => "homing".into(),
                    _ => label,
                };
                self.status = format!("Added {} {label}", kind.title());
                self.hidden.retain(|k| *k != kind);
                self.selected = Some((kind, label));
                self.armed = None;
            }
            Err(e) => self.status = e,
        }
    }

    /// Arms a click on the hull for `kind` (`None` stops placing). The gun and firing arc in the panel's boxes stay as typed: the arc
    /// box starts at the ship's last mount's arc when the ship is loaded ([`ShipView::set`]).
    pub fn arm(&mut self, kind: Option<Kind>) {
        self.armed = kind.map(|kind| Armed { kind });
    }

    /// The gun a mount placed with "Add gun" gets: [`ShipView::new_gun`] while the guns table has it, else none (a gun deleted
    /// since it was picked, or picked in another mod, is not written onto a new mount).
    pub fn picked_gun(&self) -> &str {
        if self.guns.get(&self.new_gun).is_some() { &self.new_gun } else { "" }
    }

    /// Why "Add `kind`" is refused right now ([`place::add_refusal`]); with no guns table, "Add gun" says so instead of asking for
    /// a gun the list cannot offer.
    pub fn add_refusal(&self, kind: Kind) -> Option<String> {
        if kind == Kind::Gun && !self.guns.is_object() {
            return Some("No guns table to pick the new mount's gun from: open a mod, or import your game.".into());
        }
        place::add_refusal(&self.ship, self.facts.as_ref(), kind, self.picked_gun())
    }

    /// The panel's line while an Add button is armed: what a click does, and how to stop.
    pub fn mode_line(&self) -> Option<String> {
        let a = self.armed.as_ref()?;
        let name = self.armed_name().unwrap_or_default();
        let gun = self.picked_gun();
        let with = if a.kind == Kind::Gun && !gun.is_empty() { format!(" with {gun}") } else { String::new() };
        Some(if name.is_empty() {
            format!("Click the hull to place {}. Esc stops.", a.kind.noun())
        } else {
            format!("Click the hull to place {}{with} (named {name}, rename it after). Esc stops.", a.kind.noun())
        })
    }
}

/// What the banks were asked for: the guns table's number, the ship's id and its text.
pub type BanksKey = (u64, String, Option<PathBuf>, Value);

/// The ship being edited and what the view shows of it.
#[derive(Resource)]
pub struct ShipView {
    pub ship_id: String,
    /// The merged `ship.json`; edits are applied here as they are made.
    pub ship: Value,
    pub glb: Option<PathBuf>,
    /// The hit layers (the engine's: `authoring::class_geometry`) and the model's points.
    pub facts: Option<Facts>,
    /// The mesh parts of the drawn model that are no hit layer (a base's cranes): drawn grey behind the layers, never hovered.
    pub backdrop: Vec<Layer>,
    /// The selected point, by kind and label.
    pub selected: Option<(Kind, String)>,
    pub hovered_layer: Option<usize>,
    pub hovered_point: Option<usize>,
    /// Edits made since the project last drained them, one entry per user action (one drag is one entry), as applied (`old` filled).
    pub pending: Vec<Step>,
    /// What the ship's document is laid over (the original, or the ship it extends; `Null` for a ship of the mod's own or with no
    /// project): the details block's badges and Reset compare with it, and what it has cannot be renamed or deleted (a mod cannot
    /// take a key away).
    pub base: Value,
    /// The ships the load picker offers (`x-ref: ship_class`, [`crate::refs`]), set by the caller that has the project or import.
    pub ship_ids: crate::refs::Ids,
    /// A ship id picked or typed in the load picker ([`looks_like_id`]); the caller that has the project looks it up and fills the view.
    pub load_id: Option<String>,
    pub status: String,
    pub armed: Option<Armed>,
    /// The gun the next mount placed with "Add gun" carries (empty: none yet, and "Add gun" is refused until one is picked).
    pub new_gun: String,
    /// The firing arc, in degrees, of the next mount placed with "Add gun" (set from the ship's last mount on load, then as typed).
    pub new_arc: f64,
    /// The kind the "Add" control places (its pick list).
    pub add_kind: Kind,
    /// Bumped when a model is loaded; the scene rebuilds its meshes.
    pub generation: u64,
    pub input: ViewInput,
    /// A label to paint at a window position (hovered point), set by the scene and painted by the panel.
    pub hover_label: Option<(Vec2, String)>,
    /// The names of the selected point's handles at their tips ("starboard", "forward", "up", "turn") with their colours (sRGB),
    /// set by the scene and painted by the panel.
    pub handle_labels: Vec<(Vec2, String, [f32; 3])>,
    /// The handle of the selected point under the pointer: it is drawn lighter, and the panel shows a grab cursor.
    pub hovered_handle: Option<pick::Grip>,
    /// Draw the damaged variants of sections too (faint, never pickable). Off by default: the engine drops them from the hull.
    pub show_damage: bool,
    /// The guns table the mounts name (`data/weapons/guns.json` as the project sees it; `Null` when unknown): which models a mount
    /// draws and which guns are fixed ([`guns`]).
    pub guns: Value,
    /// Your game's guns table (the guns table's base), to mark the mod's own and changed guns in the gun picker; `Null` when unknown.
    pub guns_base: Value,
    /// The gun models, read off-thread from `models/` of the root [`ShipView::set_guns`] gave.
    pub gun_models: crate::map::view3d::Models,
    /// The project state the guns table was read at ([`crate::project::Project::cache_key`]): a new one reads it again.
    pub guns_from: Option<crate::project::CacheKey>,
    /// A number unique to the guns table [`ShipView::set_guns`] gave last (no two tables share one): the key of what is derived from it.
    pub guns_gen: u64,
    /// List, draw and edit the mounts of fixed guns too (part of the ship: off by default, [`guns::is_fixed_mount`]).
    pub show_fixed: bool,
    /// The kinds of point not drawn and not listed (the panel's checklist).
    pub hidden: Vec<Kind>,
    /// Draw no names in the view: neither the handles' nor the hovered point's (what a drag reads out stays).
    pub hide_labels: bool,
    /// The point list's filter box.
    pub list_filter: String,
    /// A gun picked for a mount is fitted on every mount of its bank (the Arms screen swaps a whole bank); off: on that mount only.
    pub whole_bank: bool,
    /// The root the gun models are read from ([`ShipView::set_guns`]): the overlay or the import, where the engine reads the class
    /// for its banks.
    pub root: Option<PathBuf>,
    /// The engine's findings about this ship's file from the last check of the mod (`check_mod`), as the Ships form shows them.
    pub notes: Vec<crate::form::FieldNote>,
    /// Each mount's bank as the engine gives it ([`ShipView::refresh_banks`]), and what it was made from.
    pub bank_cache: (Option<BanksKey>, Result<Vec<GunBank>, String>),
}

impl Default for ShipView {
    fn default() -> Self {
        ShipView {
            ship_id: String::new(),
            ship: json!({}),
            glb: None,
            facts: None,
            backdrop: vec![],
            selected: None,
            hovered_layer: None,
            hovered_point: None,
            pending: vec![],
            base: Value::Null,
            ship_ids: Default::default(),
            load_id: None,
            status: String::new(),
            armed: None,
            new_gun: String::new(),
            new_arc: place::DEFAULT_ARC_DEG,
            add_kind: Kind::Gun,
            generation: 0,
            input: ViewInput::default(),
            hover_label: None,
            handle_labels: vec![],
            hovered_handle: None,
            show_damage: false,
            guns: Value::Null,
            guns_base: Value::Null,
            gun_models: Default::default(),
            guns_from: None,
            guns_gen: 0,
            show_fixed: false,
            hidden: vec![],
            hide_labels: false,
            list_filter: String::new(),
            whole_bank: true,
            root: None,
            notes: vec![],
            bank_cache: (None, Ok(vec![])),
        }
    }
}

impl ShipView {
    /// The ship's points as the loader will see them, the fixed guns' mounts included (listed and picked like any other).
    pub fn points(&self) -> Vec<Hardpoint> {
        points::hardpoints(&self.ship, self.facts.as_ref())
    }

    /// The points of the kinds shown ([`ShipView::hidden`]): what the view draws, picks and lists.
    pub fn shown(&self) -> Vec<Hardpoint> {
        self.points().into_iter().filter(|h| !self.hidden.contains(&h.kind)).collect()
    }

    /// Shows or hides the points of `kind`; a selected point of a kind hidden is let go.
    pub fn set_shown(&mut self, kind: Kind, shown: bool) {
        self.hidden.retain(|k| *k != kind);
        if !shown {
            self.hidden.push(kind);
            if self.selected.as_ref().is_some_and(|(k, _)| *k == kind) {
                self.selected = None;
            }
        }
    }

    /// Shows only the selected point's kind (nothing when no point is selected).
    pub fn isolate_selected(&mut self) {
        if let Some((kind, _)) = &self.selected {
            self.hidden = Kind::on_ships().into_iter().filter(|k| k != kind).collect();
        }
    }

    /// Asks the engine for each mount's bank again when the ship, the guns table or the root changed since the last time
    /// (`authoring::effective_banks` on the ship as the view holds it, saved or not: it reads the class's model). The panel calls it
    /// each frame; the scene reads what it left ([`ShipView::banks`]).
    pub fn refresh_banks(&mut self) {
        // compared in place, cloned only when it changed
        if self.bank_cache.0.as_ref().is_some_and(|(g, id, root, ship)| (*g, id, root, ship) == (self.guns_gen, &self.ship_id, &self.root, &self.ship)) {
            return;
        }
        let key = (self.guns_gen, self.ship_id.clone(), self.root.clone(), self.ship.clone());
        let got = match &self.root {
            Some(root) if !self.ship_id.is_empty() => openprocyon::authoring::effective_banks(root, &self.ship_id, &self.ship).map_err(|f| f.message),
            _ => Err("no ship of a mod or of your game is loaded".into()),
        };
        self.bank_cache = (Some(key), got);
    }

    /// Each mount's bank as the engine gave it at the last [`ShipView::refresh_banks`], or why it could not tell.
    pub fn banks(&self) -> Result<&[GunBank], &str> {
        self.bank_cache.1.as_deref().map_err(String::as_str)
    }

    /// The bank of mount `label`, when known.
    pub fn bank_of(&self, label: &str) -> Option<usize> {
        self.banks().ok()?.iter().find(|b| b.name == label).map(|b| b.bank)
    }

    /// The mounts in mount `label`'s bank, in file order (`label` among them), when known.
    pub fn bank_mates(&self, label: &str) -> Vec<String> {
        let Some(bank) = self.bank_of(label) else { return vec![] };
        self.banks().unwrap_or_default().iter().filter(|b| b.bank == bank).map(|b| b.name.clone()).collect()
    }

    /// What "whole bank" fits a gun on: [`ShipView::bank_mates`] that have an entry in the ship's `guns` (a mount only the model has
    /// would need a whole entry, placed as a move places it) and are not locked fixed guns ([`ShipView::is_locked`]).
    pub fn bank_fit(&self, label: &str) -> Vec<String> {
        let points = self.points();
        let locked = |m: &str| points.iter().find(|h| h.kind == Kind::Gun && h.label == m).is_some_and(|h| self.is_locked(h));
        let in_file = |m: &str| self.ship.get("guns").and_then(|g| g.get(m)).is_some_and(Value::is_object);
        self.bank_mates(label).into_iter().filter(|m| m == label || (in_file(m) && !locked(m))).collect()
    }

    /// Whether `h` is a fixed gun's mount that is not to be moved: those are part of the ship, so they are picked and shown but not
    /// dragged unless [`ShipView::show_fixed`].
    pub fn is_locked(&self, h: &Hardpoint) -> bool {
        !self.show_fixed && h.kind == Kind::Gun && guns::is_fixed_mount(&self.ship, &self.guns, &h.label)
    }

    /// The ship's `race` (`ship.json`), empty when it names none: which guns the Arms screen offers depends on it.
    pub fn race(&self) -> &str {
        self.ship.get("race").and_then(Value::as_str).unwrap_or("")
    }

    /// The guns the Arms screen offers in place of `gun` on this ship (the engine's `authoring::swap_candidates`, the stock gun
    /// included; empty when the gun cannot be swapped or its entry does not load). Memoised: the details ask every frame.
    pub fn swap_candidates(&self, gun: &str) -> Vec<String> {
        thread_local! {
            static MEMO: crate::memo::Memo<(u64, String, String), Vec<String>> = Default::default();
        }
        let key = (self.guns_gen, gun.to_string(), self.race().to_string());
        MEMO.with(|m| m.get(key, || openprocyon::authoring::swap_candidates(&self.guns, gun, self.race())))
    }

    /// The guns table the mounts name, and the root whose `models/` holds the gun models (the overlay, or the import).
    pub fn set_guns(&mut self, guns: Value, root: Option<&Path>) {
        static GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        self.guns = guns;
        self.guns_gen = GEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.root = root.map(Path::to_path_buf);
        match root {
            Some(r) => self.gun_models.set_root(r),
            None => self.gun_models = Default::default(),
        }
    }

    /// Applies `edits` to the local ship and records them as one undo step named `label`. On an error nothing stays applied and
    /// nothing is recorded.
    pub fn commit(&mut self, label: impl Into<String>, edits: Vec<Edit>) -> Result<(), String> {
        self.commit_typed(label, edits, false)
    }

    /// [`ShipView::commit`] for typing or dragging one box (`typing`): such a step joins the one before when it sets the same value
    /// under the same label, as a number box of the Form view does.
    pub fn commit_typed(&mut self, label: impl Into<String>, edits: Vec<Edit>, typing: bool) -> Result<(), String> {
        let mut doc = self.ship.clone();
        let applied = edits.iter().map(|e| apply(&mut doc, e)).collect::<Result<Vec<_>, _>>()?;
        self.ship = doc;
        if !applied.is_empty() {
            self.pending.push(Step { label: label.into(), edits: applied, typing });
        }
        Ok(())
    }

    /// Empties the view (another mod was opened); what the user switched on for display stays.
    pub fn clear(&mut self) {
        let (generation, show_damage, show_fixed, hide_labels, whole_bank) = (self.generation + 1, self.show_damage, self.show_fixed, self.hide_labels, self.whole_bank);
        let hidden = std::mem::take(&mut self.hidden);
        *self = ShipView { generation, show_damage, show_fixed, hide_labels, whole_bank, hidden, ..ShipView::default() };
    }

    /// Replaces the ship with `loaded` (the pending edits of the old one are dropped by the caller's choice: they belong to it).
    pub fn set(&mut self, loaded: Loaded) {
        self.ship_id = loaded.ship_id;
        self.ship = loaded.ship;
        self.base = Value::Null;
        self.glb = loaded.glb;
        self.facts = loaded.facts;
        self.backdrop = loaded.backdrop;
        self.selected = None;
        self.hovered_layer = None;
        self.hovered_point = None;
        self.armed = None;
        self.notes.clear();
        self.new_arc = place::default_arc(&self.ship);
        self.pending.clear();
        self.generation += 1;
    }
}

/// Whether the text of the load box names a ship (`Ship_Cutter`) rather than a path: not empty, no folder separator, no file
/// extension, and no such file or folder in the working folder.
pub fn looks_like_id(text: &str) -> bool {
    let t = text.trim();
    !t.is_empty() && !t.contains(['/', '\\']) && Path::new(t).extension().is_none() && !Path::new(t).exists()
}

/// A ship read from disk.
pub struct Loaded {
    pub ship_id: String,
    pub ship: Value,
    pub glb: Option<PathBuf>,
    pub facts: Option<Facts>,
    /// [`ShipView::backdrop`].
    pub backdrop: Vec<Layer>,
}

/// Reads a ship from a folder (`ship.json` and `model.glb` in it), a `ship.json`, or a `.glb` (with a `ship.json` beside it if there
/// is one). A missing `ship.json` is an empty ship; a missing or unreadable model is no facts (the points of `ship.json` still show).
/// PROVISIONAL: the ship's `model` key (another ship's folder) is not followed; the project will resolve it.
pub fn load(path: &Path) -> Result<Loaded, String> {
    let (dir, json_file, glb_file) = if path.is_dir() {
        (path.to_path_buf(), path.join("ship.json"), path.join("model.glb"))
    } else {
        let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
        match path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() {
            Some("json") => (dir.clone(), path.to_path_buf(), dir.join("model.glb")),
            Some("glb") => (dir.clone(), dir.join("ship.json"), path.to_path_buf()),
            _ => return Err(format!("{}: not a ship folder, ship.json or .glb", path.display())),
        }
    };
    let ship = if json_file.is_file() {
        let text = std::fs::read_to_string(&json_file).map_err(|e| format!("{}: {e}", json_file.display()))?;
        let v: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", json_file.display()))?;
        if !v.is_object() {
            return Err(format!("{}: not a JSON object", json_file.display()));
        }
        v
    } else {
        json!({})
    };
    let (glb, facts) = match std::fs::read(&glb_file) {
        Ok(bytes) => (Some(glb_file.clone()), Some(read_model(&bytes).ok_or_else(|| format!("{}: not a readable binary glTF", glb_file.display()))?)),
        Err(_) => (None, None),
    };
    if !json_file.is_file() && glb.is_none() {
        return Err(format!("{}: no ship.json and no model.glb found", dir.display()));
    }
    let ship_id = std::path::absolute(&dir).ok().and_then(|d| d.file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_default();
    Ok(Loaded { ship_id, ship, glb, facts, backdrop: vec![] })
}

#[cfg(test)]
pub(crate) mod test_glb {
    use serde_json::json;

    /// A minimal binary glTF: one triangle mesh node `Hull_Main` and the empty nodes the hardpoint rules know, in glTF axes.
    pub fn synthetic() -> Vec<u8> {
        synthetic_with(&[])
    }

    /// [`synthetic`] with more mesh nodes, named `extra`, each the same triangle.
    pub fn synthetic_with(extra: &[&str]) -> Vec<u8> {
        let mut bin = vec![];
        for v in [[-1.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 2.0, 0.0]] {
            for c in v {
                bin.extend(c.to_le_bytes());
            }
        }
        let mut nodes = vec![
            json!({"name": "Hull_Main", "mesh": 0}),
            json!({"name": "Gun_Mount_A", "translation": [1.0, 3.0, -2.0], "extras": {"kind": "GunPlacement"}}),
            json!({"name": "Engine_1", "translation": [0.0, 1.0, 5.0]}),
            json!({"name": "Tow_Front", "translation": [0.0, 1.0, -6.0]}),
            json!({"name": "Homing", "translation": [0.0, 2.0, 0.0]}),
        ];
        nodes.extend(extra.iter().map(|n| json!({"name": n, "mesh": 0})));
        let doc = json!({
            "asset": {"version": "2.0"}, "scene": 0, "scenes": [{"nodes": (0..nodes.len()).collect::<Vec<_>>()}],
            "nodes": nodes,
            "meshes": [{"primitives": [{"attributes": {"POSITION": 0}}]}],
            "accessors": [{"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3", "min": [-1.0, 0.0, 0.0], "max": [1.0, 2.0, 0.0]}],
            "bufferViews": [{"buffer": 0, "byteOffset": 0, "byteLength": 36}],
            "buffers": [{"byteLength": 36}]
        });
        let mut text = serde_json::to_vec(&doc).unwrap();
        while !text.len().is_multiple_of(4) {
            text.push(b' ');
        }
        let total = 12 + 8 + text.len() + 8 + bin.len();
        let mut out = b"glTF".to_vec();
        out.extend(2u32.to_le_bytes());
        out.extend((total as u32).to_le_bytes());
        out.extend((text.len() as u32).to_le_bytes());
        out.extend(0x4E4F534Au32.to_le_bytes());
        out.extend(text);
        out.extend((bin.len() as u32).to_le_bytes());
        out.extend(0x004E4942u32.to_le_bytes());
        out.extend(bin);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::points::{Kind, Source};
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("procyon-editor-shipview-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn fixed_guns_are_pickable_but_locked_until_asked_for() {
        let mut view = ShipView { ship: json!({"guns": {"Front": {"gun": "Cannon", "pos": [0, 1, 0]}, "Ram": {"gun": "Ram", "pos": [0, 9, 0]}}}), ..ShipView::default() };
        let locked = |v: &ShipView| v.points().into_iter().filter(|h| v.is_locked(h)).map(|h| h.label).collect::<Vec<_>>();
        // no guns table yet: nothing is known to be fixed
        assert!(locked(&view).is_empty());
        view.set_guns(json!({"Cannon": {"Mount Type": "Medium Mount"}, "Ram": {"Mount Type": "Non-Selectable Special Mount"}}), None);
        assert_eq!(view.points().len(), 2, "fixed mounts stay listed and pickable");
        assert_eq!(locked(&view), ["Ram"]);
        view.show_fixed = true;
        assert!(locked(&view).is_empty());
        view.clear();
        assert!(view.show_fixed && view.guns.is_null(), "the switch outlives the ship, the guns table does not");
    }

    #[test]
    fn kinds_hidden_leave_the_shown_points_and_a_point_placed_shows_its_kind_again() {
        let mut v = ShipView { ship: json!({"homing": [0, 0, 1], "tow": {"tower": [0, 1, 0]}}), selected: Some((Kind::Homing, "homing".into())), ..ShipView::default() };
        v.isolate_selected();
        assert_eq!(v.shown().iter().map(|h| h.kind).collect::<Vec<_>>(), [Kind::Homing]);
        v.set_shown(Kind::Homing, false);
        assert!(v.shown().is_empty() && v.selected.is_none(), "the selected point's kind hidden: let go");
        v.set_shown(Kind::TowTower, true);
        assert_eq!(v.shown().len(), 1);
        v.place_at(Kind::Homing, [1.0, 1.0, 1.0]);
        assert!(!v.hidden.contains(&Kind::Homing), "the kind just placed is shown");
        v.clear();
        assert!(!v.hidden.is_empty(), "the checklist outlives the ship");
    }

    #[test]
    fn a_whole_bank_fit_leaves_out_mounts_only_the_model_has_and_locked_fixed_guns() {
        let facts = Facts { layers: vec![], points: vec![points::fixtures::point("GunPlacement", "Node_Mount", [0.0; 3], 0.0)] };
        let ship = json!({"guns": {"A": {"gun": "G", "pos": [0, 0, 0]}, "Ram": {"gun": "R", "pos": [0, 1, 0]}, "Other": {"gun": "G", "pos": [0, 2, 0]}}});
        let mut v = ShipView { ship, facts: Some(facts), ..ShipView::default() };
        v.set_guns(json!({"G": {"Mount Type": "Medium Mount"}, "R": {"Mount Type": "Non-Selectable Special Mount"}}), None);
        let bank = |name: &str, bank: usize| GunBank { name: name.into(), bank };
        v.bank_cache = (None, Ok(vec![bank("A", 2), bank("Ram", 2), bank("Node_Mount", 2), bank("Other", 3)]));
        assert_eq!(v.bank_mates("A"), ["A", "Ram", "Node_Mount"]);
        assert_eq!(v.bank_fit("A"), ["A"], "no bare entry for a model's mount, no change to a locked fixed gun");
        v.show_fixed = true;
        assert_eq!(v.bank_fit("A"), ["A", "Ram"]);
        assert_eq!(v.bank_of("Other"), Some(3));
    }

    #[test]
    fn the_engine_reads_the_synthetic_model_into_a_layer_and_points() {
        let facts = read_model(&test_glb::synthetic()).expect("a readable glb");
        assert_eq!(facts.layers.len(), 1);
        assert_eq!(facts.layers[0].name, "Hull_Main");
        assert_eq!(facts.layers[0].tris.len(), 9);
        let by_name = |n: &str| facts.points.iter().find(|p| p.name == n).unwrap_or_else(|| panic!("no point {n}"));
        assert_eq!((by_name("Gun_Mount_A").kind.as_str(), by_name("Gun_Mount_A").pos), ("GunPlacement", [1.0, 2.0, 3.0]));
        assert_eq!((by_name("Engine_1").kind.as_str(), by_name("Engine_1").pos), ("EnginePortPlacement", [0.0, -5.0, 1.0]));
        assert_eq!((by_name("Tow_Front").kind.as_str(), by_name("Tow_Front").pos), ("ToweePoint", [0.0, 6.0, 1.0]));
        assert_eq!((by_name("Homing").kind.as_str(), by_name("Homing").pos), ("TorpedoHomingPoint", [0.0, 0.0, 2.0]));
    }

    #[test]
    fn hardpoints_of_the_synthetic_model_with_a_ship_json_overriding_one() {
        let facts = read_model(&test_glb::synthetic()).unwrap();
        let ship = json!({"guns": {"Gun_Mount_A": {"gun": "G", "arc_deg": 60, "pos": [9, 9, 9], "rot": [0, 0, 0]}}, "homing": [0, 1, 1]});
        let hp = points::hardpoints(&ship, Some(&facts));
        let get = |k: Kind| hp.iter().find(|h| h.kind == k).unwrap();
        assert_eq!((get(Kind::Gun).pos, &get(Kind::Gun).source), ([9.0, 9.0, 9.0], &Source::Json("/guns/Gun_Mount_A".into())));
        assert_eq!((get(Kind::Homing).pos, &get(Kind::Homing).source), ([0.0, 1.0, 1.0], &Source::Json("/homing".into())));
        assert_eq!(get(Kind::Engine).source, Source::Model("Engine_1".into()));
        assert_eq!(get(Kind::TowTowee).pos, [0.0, 6.0, 1.0]);
        assert_eq!(hp.len(), 4);
    }

    #[test]
    fn load_reads_a_folder_a_ship_json_or_a_glb_and_refuses_the_rest() {
        let d = tmp("load").join("Ship_Test");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("model.glb"), test_glb::synthetic()).unwrap();
        std::fs::write(d.join("ship.json"), r#"{"homing": [1, 2, 3]}"#).unwrap();
        for p in [d.clone(), d.join("ship.json"), d.join("model.glb")] {
            let l = load(&p).unwrap();
            assert_eq!((l.ship_id.as_str(), l.ship["homing"][2].as_i64(), l.facts.as_ref().map(|f| f.layers.len())), ("Ship_Test", Some(3), Some(1)), "{p:?}");
        }
        std::fs::remove_file(d.join("ship.json")).unwrap();
        assert_eq!(load(&d).unwrap().ship, json!({}), "no ship.json: an empty ship");
        std::fs::write(d.join("ship.json"), "[1]").unwrap();
        assert!(load(&d).is_err());
        std::fs::write(d.join("ship.json"), "{").unwrap();
        assert!(load(&d).is_err());
        std::fs::write(d.join("model.glb"), b"nope").unwrap();
        assert!(load(&d).is_err(), "an unreadable model is reported");
        assert!(load(&d.join("x.txt")).is_err());
        assert!(load(&tmp("empty")).is_err(), "nothing there");
        let _ = std::fs::remove_dir_all(d.parent().unwrap());
        let _ = std::fs::remove_dir_all(tmp("empty"));
    }

    #[test]
    fn commit_applies_edits_records_one_undo_step_and_is_all_or_nothing() {
        let mut v = ShipView { ship: json!({"homing": [0, 0, 0]}), ..Default::default() };
        v.commit("Move homing", vec![Edit::set("/homing", json!([1, 2, 3])), Edit::set("/tow", json!({}))]).unwrap();
        assert_eq!(v.pending.len(), 1);
        assert_eq!((v.pending[0].edits[0].old.clone(), v.pending[0].label.as_str(), v.pending[0].typing), (Some(json!([0, 0, 0])), "Move homing", false));
        let before = v.ship.clone();
        assert!(v.commit("x", vec![Edit::set("/homing", json!(1)), Edit::set("/homing/x/y", json!(1))]).is_err());
        assert_eq!((v.ship, v.pending.len()), (before, 1));
    }

    #[test]
    fn placing_a_mount_without_a_gun_picked_is_refused_and_with_one_is_complete() {
        let mut v = ShipView { ship: json!({}), ..Default::default() };
        v.arm(Some(Kind::Gun));
        v.place_at(Kind::Gun, [1.0, 2.0, 3.0]);
        assert_eq!((v.status.as_str(), v.pending.len(), v.ship.get("guns")), (place::NO_GUN, 0, None), "nothing written");
        assert!(v.add_refusal(Kind::Gun).is_some_and(|r| r.contains("No guns table")), "no table: the real cause");
        v.set_guns(json!({"Gun_T": {"Mount Type": "Medium Mount"}}), None);
        v.new_gun = "Gun_T".into();
        assert_eq!(v.add_refusal(Kind::Gun), None);
        v.place_at(Kind::Gun, [1.0, 2.0, 3.0]);
        assert_eq!(v.pending.len(), 1);
        assert_eq!(v.ship["guns"]["Mount_1"], json!({"gun": "Gun_T", "arc_deg": 90.0, "pos": [1.0, 2.0, 3.0], "rot": [0.0, 0.0, 0.0]}));
    }

    #[test]
    fn a_picked_gun_gone_from_the_guns_table_is_not_written_on_a_new_mount() {
        let mut v = ShipView { ship: json!({}), new_gun: "Gun_X".into(), ..Default::default() };
        // picked in another mod, or deleted on the Weapons tab since
        v.set_guns(json!({"Gun_T": {"Mount Type": "Medium Mount"}}), None);
        assert_eq!((v.picked_gun(), v.add_refusal(Kind::Gun)), ("", Some(place::NO_GUN.to_string())));
        v.arm(Some(Kind::Gun));
        v.place_at(Kind::Gun, [0.0; 3]);
        assert_eq!((v.pending.len(), v.ship.get("guns")), (0, None), "nothing written");
    }

    #[test]
    fn the_arc_typed_before_add_gun_is_the_arc_placed() {
        let mut v = ShipView::default();
        v.set(Loaded { ship_id: "S".into(), ship: json!({"guns": {"A": {"gun": "G", "arc_deg": 45}}}), glb: None, facts: None, backdrop: vec![] });
        assert_eq!(v.new_arc, 45.0, "the box starts at the ship's last arc");
        v.set_guns(json!({"G": {}}), None);
        (v.new_arc, v.new_gun) = (120.0, "G".into());
        v.arm(Some(Kind::Gun));
        assert_eq!(v.new_arc, 120.0, "arming keeps the typed arc");
        v.place_at(Kind::Gun, [0.0; 3]);
        let name = v.selected.clone().unwrap().1;
        assert_eq!(v.ship["guns"][name.as_str()]["arc_deg"], json!(120.0));
    }

    #[test]
    fn set_replaces_the_ship_and_clears_the_selection() {
        let step = Step { label: "x".into(), edits: vec![], typing: false };
        let mut v = ShipView { selected: Some((Kind::Homing, "homing".into())), pending: vec![step], ..Default::default() };
        v.set(Loaded { ship_id: "S".into(), ship: json!({"a": 1}), glb: None, facts: None, backdrop: vec![] });
        assert_eq!((v.ship_id.as_str(), v.selected.is_none(), v.pending.len(), v.generation), ("S", true, 0, 1));
    }
}
