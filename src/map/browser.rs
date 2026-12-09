//! The scenery browser of the Maps tab: a window that stays open while placing, with a search box, the scenery types grouped so that
//! they can be found (the mod's own models first, then bases, islands, asteroids, wrecks and the rest, the engine's kind, [`super::catalogue::SceneryType::kind`]), a
//! top-down preview of the type picked, and the footprint the plan draws under the cursor while placing (the "ghost").
//!
//! The preview is the model's triangles seen from above at true scale, placed by the engine's own rule (`view3d::placement`, which
//! calls `authoring::scenery_transform`: the type's scene origin is where `pos` lands), rasterised to a small grid of cells with the
//! highest point of each. Models are read and rasterised on a worker thread each, so a large model does not stop the editor; only the
//! small grid is kept. PROVISIONAL: the cells are a coarse picture (at most [`RES`] across); textures and colours are not shown.

use super::catalogue::{Catalogue, SceneryType};
use super::glb::{self, Model};
use super::owner::{self, Kind};
use bevy::math::Vec3;
use bevy::prelude::Transform;
use bevy_egui::egui::{self, Color32, Pos2, Rect, Stroke, StrokeKind, pos2, vec2};
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Cells along the longer side of a footprint.
pub const RES: usize = 64;

// ---- groups ----

/// A heading of the browser's list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    /// Types whose model lies in the mod's own `models/` and not in your game's.
    Own,
    Kind(Kind),
}

impl Group {
    pub fn heading(self) -> &'static str {
        match self {
            Group::Own => "Your mod's models",
            Group::Kind(k) => owner::heading(k),
        }
    }
}

/// Whether `t`'s model is one of the mod's own (`own`: the mod's scene names that your game does not have).
pub fn is_own(t: &SceneryType, own: &BTreeSet<String>) -> bool {
    t.scenes.iter().any(|s| own.contains(s))
}

/// The types of `cat` that match `filter` (as [`super::view2d::filtered_types`]), in their groups, in the browser's order; groups
/// with nothing in them are left out.
pub fn grouped<'a>(cat: &'a Catalogue, own: &BTreeSet<String>, filter: &str) -> Vec<(Group, Vec<&'a SceneryType>)> {
    let found = super::view2d::filtered_types(cat, filter);
    let order = std::iter::once(Group::Own).chain(owner::KINDS.map(Group::Kind));
    order
        .map(|g| {
            let of = |t: &&SceneryType| match g {
                Group::Own => is_own(t, own),
                Group::Kind(k) => !is_own(t, own) && t.kind().kind == k,
            };
            (g, found.iter().copied().filter(of).collect::<Vec<_>>())
        })
        .filter(|(_, v)| !v.is_empty())
        .collect()
}

/// What the catalogue knows of `t`, in a few words: how often your maps use it, dock points, collision.
pub fn facts(t: &SceneryType) -> String {
    let mut v = vec![];
    match (t.scene(), t.uses) {
        (None, _) => v.push("no model known".to_string()),
        (Some(_), 0) => v.push("on no map yet".to_string()),
        (Some(_), n) => v.push(format!("{n} on maps")),
    }
    if t.has_docks {
        v.push("dock points".into());
    }
    if !t.has_collision {
        v.push("no collision".into());
    }
    v.join(", ")
}

// ---- the footprint ----

/// A model seen from above at true scale, around the point a map object's `pos` puts it at (game x, y). Cells are rows from
/// `min[1]` up, `w` across; each holds the highest point over it (game z), or `None`.
#[derive(Clone, Debug, PartialEq)]
pub struct Footprint {
    pub min: [f32; 2],
    pub cell: f32,
    pub w: usize,
    pub h: usize,
    pub cells: Vec<Option<f32>>,
    /// The lowest and highest point (game z).
    pub z: [f32; 2],
    pub triangles: usize,
    /// Rows of filled cells joined into world rectangles `[x0, y0, x1, y1]`, for the ghost.
    pub spans: Vec<[f32; 4]>,
    /// The convex hull of the filled cells (world x, y, counter-clockwise), for the outline the plan draws of a placed object.
    pub hull: Vec<[f32; 2]>,
}

impl Footprint {
    /// Width and depth in world units (game x and y).
    pub fn size(&self) -> [f32; 2] {
        [self.w as f32 * self.cell, self.h as f32 * self.cell]
    }

    /// The farthest the hull reaches from the placement point, world units.
    pub fn radius(&self) -> f32 {
        self.hull.iter().map(|p| p[0].hypot(p[1])).fold(0.0, f32::max)
    }

    pub fn filled(&self) -> usize {
        self.cells.iter().filter(|c| c.is_some()).count()
    }

    /// "40 x 40 units, 14 high".
    pub fn size_text(&self) -> String {
        let [x, y] = self.size();
        format!("{x:.0} x {y:.0} units, {:.0} high", self.z[1] - self.z[0])
    }
}

/// The footprint of `model` placed by `tf` (the engine's placement of a new object of the type at the origin, unturned), `res` cells
/// along its longer side. `None` for a model with no triangles.
pub fn footprint(model: &Model, tf: &Transform, res: usize) -> Option<Footprint> {
    let game = |p: &[f32; 3]| {
        let w = tf.transform_point(Vec3::from(*p));
        [w.x, -w.z, w.y]
    };
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for p in &model.positions {
        let g = game(p);
        for i in 0..3 {
            lo[i] = lo[i].min(g[i]);
            hi[i] = hi[i].max(g[i]);
        }
    }
    if model.triangle_count() == 0 || !lo[0].is_finite() {
        return None;
    }
    let res = res.max(1);
    let cell = ((hi[0] - lo[0]).max(hi[1] - lo[1]) / res as f32).max(1e-3);
    let w = (((hi[0] - lo[0]) / cell).ceil() as usize).clamp(1, res);
    let h = (((hi[1] - lo[1]) / cell).ceil() as usize).clamp(1, res);
    let mut cells: Vec<Option<f32>> = vec![None; w * h];
    let at = |x: f32, y: f32| (((x - lo[0]) / cell).floor().clamp(0.0, (w - 1) as f32) as usize, ((y - lo[1]) / cell).floor().clamp(0.0, (h - 1) as f32) as usize);
    let mut put = |cx: usize, cy: usize, z: f32| {
        let c = &mut cells[cy * w + cx];
        *c = Some(c.map_or(z, |o| o.max(z)));
    };
    for t in model.positions.as_chunks::<3>().0 {
        let [a, b, c] = [game(&t[0]), game(&t[1]), game(&t[2])];
        let top = a[2].max(b[2]).max(c[2]);
        // the corners always mark their cells, so a thin triangle still shows
        for v in [a, b, c] {
            let (x, y) = at(v[0], v[1]);
            put(x, y, top);
        }
        let edge = |p: [f32; 3], q: [f32; 3], x: f32, y: f32| (q[0] - p[0]) * (y - p[1]) - (q[1] - p[1]) * (x - p[0]);
        let area = edge(a, b, c[0], c[1]);
        if area.abs() < 1e-9 {
            continue;
        }
        let (x0, y0) = at(a[0].min(b[0]).min(c[0]), a[1].min(b[1]).min(c[1]));
        let (x1, y1) = at(a[0].max(b[0]).max(c[0]), a[1].max(b[1]).max(c[1]));
        for cy in y0..=y1 {
            for cx in x0..=x1 {
                let (x, y) = (lo[0] + (cx as f32 + 0.5) * cell, lo[1] + (cy as f32 + 0.5) * cell);
                let (e0, e1, e2) = (edge(a, b, x, y), edge(b, c, x, y), edge(c, a, x, y));
                if (e0 >= 0.0 && e1 >= 0.0 && e2 >= 0.0) || (e0 <= 0.0 && e1 <= 0.0 && e2 <= 0.0) {
                    put(cx, cy, top);
                }
            }
        }
    }
    let mut spans = vec![];
    for cy in 0..h {
        let mut cx = 0;
        while cx < w {
            if cells[cy * w + cx].is_none() {
                cx += 1;
                continue;
            }
            let start = cx;
            while cx < w && cells[cy * w + cx].is_some() {
                cx += 1;
            }
            spans.push([lo[0] + start as f32 * cell, lo[1] + cy as f32 * cell, lo[0] + cx as f32 * cell, lo[1] + (cy + 1) as f32 * cell]);
        }
    }
    // the last cell of a row or column may reach past the model: the hull stops at the model's own edge
    let (x1, y1) = (|x: f32| x.min(hi[0]), |y: f32| y.min(hi[1]));
    let corners: Vec<[f32; 2]> = spans.iter().flat_map(|s| [[s[0], s[1]], [x1(s[2]), s[1]], [x1(s[2]), y1(s[3])], [s[0], y1(s[3])]]).collect();
    let hull = convex_hull(corners);
    Some(Footprint { min: [lo[0], lo[1]], cell, w, h, cells, z: [lo[2], hi[2]], triangles: model.triangle_count(), spans, hull })
}

/// The convex hull of `pts`, counter-clockwise, without repeated or collinear points (Andrew's monotone chain).
pub fn convex_hull(mut pts: Vec<[f32; 2]>) -> Vec<[f32; 2]> {
    pts.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    pts.dedup();
    if pts.len() < 3 {
        return pts;
    }
    let cross = |o: [f32; 2], a: [f32; 2], b: [f32; 2]| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let mut out: Vec<[f32; 2]> = Vec::with_capacity(pts.len() * 2);
    for pass in 0..2 {
        let start = out.len();
        let iter: Box<dyn Iterator<Item = &[f32; 2]>> = if pass == 0 { Box::new(pts.iter()) } else { Box::new(pts.iter().rev()) };
        for &p in iter {
            while out.len() >= start + 2 && cross(out[out.len() - 2], out[out.len() - 1], p) <= 0.0 {
                out.pop();
            }
            out.push(p);
        }
        out.pop();
    }
    out
}

/// The placement of a new object of type `ty` at the origin, unturned: the engine's rule (`view3d::placement`).
pub fn new_object_placement(ty: &str, scenery: &Value) -> Transform {
    super::view3d::placement(&json!({"type": ty, "pos": [0.0, 0.0, 0.0]}), scenery)
}

// ---- a model of the mod's own ----

/// Where a new scenery model of the mod is copied, relative to the mod folder.
pub fn model_rel(name: &str) -> String {
    format!("models/scenery/{name}.glb")
}

/// A name a new scenery model can have: a plain file name of letters, digits, '_' and '-' (a path-safety check, not a game rule).
pub fn check_model_name(name: &str) -> Result<(), String> {
    if !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
        Ok(())
    } else {
        Err(format!("'{name}' cannot be a scenery name: use only letters, digits, '_' and '-'. Rename the file and pick it again."))
    }
}

/// Every name a scenery type or model goes by under the folder `dir` (your game's import, or the overlay of the mod over it): the
/// types and scenes of its maps, the file names of every `.glb` under its `models/` (the editor finds a model by its file name
/// anywhere there), and the types of the engine's per-class tables (`authoring::class_tables`) as `table` reads them; lower case.
fn names_in(dir: &Path, table: impl Fn(&str) -> Value) -> BTreeSet<String> {
    let cat = super::catalogue::scan(dir);
    let mut out: BTreeSet<String> = cat.scenery.iter().flat_map(|t| std::iter::once(&t.name).chain(&t.scenes)).map(|s| s.to_lowercase()).collect();
    let mut files = HashMap::new();
    super::view3d::walk_glb(&dir.join("models"), 0, &mut files);
    out.extend(files.keys().map(|f| Path::new(f).file_stem().map_or(f.as_str(), |s| s.to_str().unwrap_or(f)).to_lowercase()));
    for rel in openprocyon::authoring::class_tables() {
        out.extend(table(rel).as_object().into_iter().flat_map(|o| o.keys()).map(|k| k.to_lowercase()));
    }
    out
}

/// Copies the model `file` into the mod as a new scenery type named after the file (`models/scenery/<name>.glb`) and returns the
/// name. Refused, with the reason, for a name that is not a plain file name, a name your game or the mod already uses for a scenery
/// type, a scene or a model (the new type would take that one's collision and dock points, or its model would not be found), a file
/// the editor cannot read as a model, one with no triangles or none the engine makes a collision of, and a model identical to one of
/// your game's. The model is written straight to the disk through the write guard, as "New ship from your own model" is: not an undo
/// step. In the same call the type's `data/collision.json` entry is made by the engine (`authoring::scenery_collision`, as "Generate
/// collision" does) as one undo step, saved with the next save.
pub fn import_model(project: &mut crate::project::Project, file: &Path) -> Result<String, String> {
    let name = file.file_stem().and_then(|s| s.to_str()).unwrap_or_default().to_string();
    import_model_as(project, file, &name)
}

/// [`import_model`] under the name `name` rather than the file's ("New base" names the type before the model is picked).
pub fn import_model_as(project: &mut crate::project::Project, file: &Path, name: &str) -> Result<String, String> {
    let name = name.to_string();
    check_model_name(&name)?;
    let key = name.to_lowercase();
    if let Some(import) = project.import.as_deref()
        && names_in(import, |rel| openprocyon::authoring::read_merged(import, rel).unwrap_or_default()).contains(&key)
    {
        return Err(format!("{name} is already a name of your game's scenery: give the file another name and pick it again."));
    }
    // the overlay holds the mod's files, and the tables are read as the project sees them now (unsaved entries included)
    if names_in(&project.root, |rel| project.view(rel)).contains(&key) {
        return Err(format!("{name} is already a name of the mod's scenery: give the file another name and pick it again."));
    }
    let bytes = std::fs::read(file).map_err(|e| format!("{}: cannot be read: {e}", file.display()))?;
    let model = glb::read(&bytes).map_err(|e| format!("{name}.glb cannot be read as a model ({e}): pick a binary glTF (.glb) file."))?;
    if model.triangle_count() == 0 {
        return Err(format!("{name}.glb has no triangles: there is nothing to draw or to collide with."));
    }
    if let Some(import) = project.import.as_deref() {
        let mut files = HashMap::new();
        super::view3d::walk_glb(&import.join("models"), 0, &mut files);
        if let Some(p) = crate::ships_panel::identical_file(&bytes, files.values()) {
            let other = p.file_stem().and_then(|s| s.to_str()).unwrap_or("?");
            return Err(format!("{name}.glb is identical to your game's own model {other}: use a model you made."));
        }
    }
    // the collision is the engine's, made before anything is written: a model it cannot make one of is refused whole
    let collision = super::docks::collision_edits(&name, &bytes).map_err(|e| format!("{name}.glb gives no collision ({e}): nothing was added."))?;
    let dest = project.dir.join(model_rel(&name));
    crate::project::guard::write(&dest, &bytes, project.import.as_deref())?;
    // the editor's own write: take the file into the overlay now, as a new ship's model is; when that or the collision entry fails
    // the copy is taken back, so the import can be tried again
    let rest = project.rebuild().and_then(|()| project.do_step(super::docks::COLLISION, &format!("Generate collision of {name}"), collision));
    if let Err(e) = rest {
        let _ = crate::project::guard::remove_file(&dest, project.import.as_deref());
        let _ = project.rebuild();
        return Err(format!("{name}.glb was not added: {e}"));
    }
    Ok(name)
}

/// Sets each type's `has_collision` from the open collision document, when there is one: its entries not saved yet (an import's,
/// or one an undo took back) say more than the disk the catalogue was scanned from. A type with no entry in the document, your
/// game's table or the mod's file keeps what the scan found: an entry its class inherits through `extends`.
pub fn collision_as_edited(cat: &mut Catalogue, project: &crate::project::Project) {
    if let Some(d) = project.doc(super::docks::COLLISION) {
        let named = |n: &str| d.own.get(n).is_some() || d.base.get(n).is_some();
        cat.scenery.iter_mut().for_each(|t| t.has_collision = d.edited.get(&t.name).is_some() || (t.scanned_collision && !named(&t.name)));
    }
}

/// Sets each type's `class_kind` from its open ship class document, when there is one: a class not saved yet (a new base under a
/// free name) or kind keys changed since the scan are what the engine will read (`authoring::class_kind`), not the disk's.
pub fn kinds_as_edited(cat: &mut Catalogue, project: &crate::project::Project) {
    for t in &mut cat.scenery {
        if let Some(d) = project.doc(&crate::ships_panel::ship_rel(&t.name)).filter(|d| d.edited.is_object()) {
            t.class_kind = Some(openprocyon::authoring::class_kind(&project.root, &t.name, &d.edited));
        }
    }
}

/// The window's line after an import of `name`: it speaks of the collision only while the type has one (an undo takes it back).
pub fn added_note(name: &str, has_collision: bool) -> String {
    let with = if has_collision { " with its collision; save to keep the collision" } else { "" };
    format!("Added {name} to the mod ({}){with}.", model_rel(name))
}

/// What a type of the mod's own still lacks, in plain words with where to do it (shown under its preview); empty when nothing.
pub fn own_type_todo(t: &SceneryType) -> Vec<&'static str> {
    let mut v = vec![];
    if !t.has_collision {
        v.push("No collision yet: ships and shells pass through it. To make it, place one, switch to \"3D view\", tick \"Scenery points\", select it and click \"Generate collision\".");
    }
    if !t.has_docks {
        v.push("No dock points yet: add them the same way with \"Add dock point\" (and crew places with \"Add crew place\").");
    }
    v
}

/// The hover of [`own_type_todo`]'s lines: where the claims come from and the files written.
const TODO_HOVER: &str = "Collision is data/collision.json's entry for the type, made from the model by the engine (authoring::scenery_collision): without it the object is only a picture (docs/phase4.md P9). Dock points go to data/docks.json, crew places to data/crew_nodes.json.";

// ---- reading on worker threads ----

#[derive(Clone, Debug)]
pub enum Slot {
    Loading,
    Ready(Arc<Footprint>),
    Failed(String),
}

type Inbox = Arc<Mutex<Vec<(String, Result<Footprint, String>)>>>;

/// Models read at the same time, at most: a map's hundred types are read a few at a time, not all at once.
const WORKERS: usize = 2;

/// A model waiting for a worker: the type, its file and the placement of a new object of the type.
/// The slot of type `t` drawn with `scene`: the type's name for its first scene (what the browser and the ghost show), else
/// `type/scene` (a type name holds no `/`).
fn slot_key(t: &SceneryType, scene: Option<&str>) -> String {
    match scene {
        Some(s) if t.scene() != Some(s) => format!("{}/{s}", t.name),
        _ => t.name.clone(),
    }
}

struct Job {
    name: String,
    scene: String,
    path: PathBuf,
    tf: Transform,
}

/// The footprints of scenery types, by type name, read on demand off the editor's thread (at most [`WORKERS`] at a time) and kept
/// until [`Previews::reset`].
#[derive(Default)]
pub struct Previews {
    root: Option<PathBuf>,
    files: Option<HashMap<String, PathBuf>>,
    scenery: Value,
    slots: HashMap<String, Slot>,
    queue: std::collections::VecDeque<Job>,
    running: usize,
    /// Counts the footprints taken in: what is derived from them is made again when it changes.
    generation: u64,
    inbox: Inbox,
}

impl Previews {
    /// Reads models under `root`, placed by `scenery` (`data/scenery.json` as the project sees it, [`super::project::scenery`]).
    /// Another root, another scenery or a rescan forgets everything read.
    pub fn set_root(&mut self, root: &Path, scenery: &Value) {
        if self.root.as_deref() == Some(root) && self.scenery == *scenery {
            return;
        }
        self.reset();
        self.root = Some(root.to_path_buf());
        self.scenery = scenery.clone();
    }

    /// Forgets everything; a model still being read goes to a mailbox nobody reads any more.
    pub fn reset(&mut self) {
        let generation = self.generation + 1;
        *self = Previews { generation, ..Previews::default() };
    }

    /// `data/scenery.json` as [`Previews::set_root`] was given it (each type's `scene_origin`), as [`super::view3d::placement`] wants it.
    pub fn scenery(&self) -> &Value {
        &self.scenery
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Starts reading the footprint of `t` when nobody has, before anything else waiting (the type the user is looking at).
    pub fn want(&mut self, t: &SceneryType) {
        self.ask(t, true);
    }

    /// [`Previews::want`] after everything already waiting (the plan's outlines).
    pub fn want_later(&mut self, t: &SceneryType) {
        self.ask(t, false);
    }

    /// [`Previews::want_later`] for an object drawn with `scene` (its own `scene`; `None`: the type's first, as the game does).
    pub fn want_scene_later(&mut self, t: &SceneryType, scene: Option<&str>) {
        self.ask_scene(t, scene, false);
    }

    /// The footprint of type `t` drawn with `scene` (`None`: the type's first), once read.
    pub fn ready_scene(&self, t: &SceneryType, scene: Option<&str>) -> Option<&Arc<Footprint>> {
        match self.slots.get(&slot_key(t, scene)) {
            Some(Slot::Ready(f)) => Some(f),
            _ => None,
        }
    }

    fn ask(&mut self, t: &SceneryType, first: bool) {
        self.ask_scene(t, None, first);
    }

    fn ask_scene(&mut self, t: &SceneryType, scene: Option<&str>, first: bool) {
        let key = slot_key(t, scene);
        if self.slots.contains_key(&key) {
            if first && let Some(i) = self.queue.iter().position(|j| j.name == key) {
                let job = self.queue.remove(i).expect("found just now");
                self.queue.push_front(job);
            }
            return;
        }
        let Some(root) = self.root.clone() else { return };
        let Some(scene) = scene.or(t.scene()).map(str::to_string) else {
            self.slots.insert(key, Slot::Failed("no model is known for this type".into()));
            return;
        };
        let files = self.files.get_or_insert_with(|| {
            let mut m = HashMap::new();
            super::view3d::walk_glb(&root.join("models"), 0, &mut m);
            m
        });
        let Some(path) = files.get(&format!("{scene}.glb")).cloned() else {
            self.slots.insert(key, Slot::Failed(format!("no {scene}.glb under models/")));
            return;
        };
        self.slots.insert(key.clone(), Slot::Loading);
        let job = Job { name: key, scene, path, tf: new_object_placement(&t.name, &self.scenery) };
        if first {
            self.queue.push_front(job);
        } else {
            self.queue.push_back(job);
        }
        self.start();
    }

    /// Hands waiting models to free workers.
    fn start(&mut self) {
        while self.running < WORKERS
            && let Some(Job { name, scene, path, tf }) = self.queue.pop_front()
        {
            self.running += 1;
            let inbox = self.inbox.clone();
            std::thread::spawn(move || {
                // a reader that panics on a bad model still answers, or its place in the pool would be held for good
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    std::fs::read(&path)
                        .map_err(|e| format!("{}: {e}", path.display()))
                        .and_then(|b| glb::read(&b).map_err(|e| format!("{scene}.glb: {e}")))
                        .and_then(|m| footprint(&m, &tf, RES).ok_or_else(|| format!("{scene}.glb has no triangles to draw")))
                }))
                .unwrap_or_else(|_| Err(format!("{scene}.glb could not be read")));
                inbox.lock().unwrap_or_else(|e| e.into_inner()).push((name, r));
            });
        }
    }

    /// Takes in what the workers finished and starts the next ones.
    pub fn pump(&mut self) {
        let done: Vec<_> = std::mem::take(&mut *self.inbox.lock().unwrap_or_else(|e| e.into_inner()));
        for (name, r) in done {
            self.running = self.running.saturating_sub(1);
            if matches!(self.slots.get(&name), Some(Slot::Loading)) {
                self.slots.insert(name, r.map_or_else(Slot::Failed, |f| Slot::Ready(Arc::new(f))));
                self.generation += 1;
            }
        }
        self.start();
    }

    /// Whether models are still waiting or being read.
    pub fn busy(&self) -> bool {
        self.running > 0 || !self.queue.is_empty()
    }

    pub fn get(&self, ty: &str) -> Option<&Slot> {
        self.slots.get(ty)
    }

    pub fn ready(&self, ty: &str) -> Option<&Arc<Footprint>> {
        match self.slots.get(ty) {
            Some(Slot::Ready(f)) => Some(f),
            _ => None,
        }
    }
}

// ---- drawing ----

const GHOST: Color32 = Color32::from_rgb(120, 200, 255);

/// The ghost of `fp` with its placement point at `at` (world), drawn with the plan's `to_screen`.
pub fn paint_ghost(p: &egui::Painter, fp: &Footprint, at: [f32; 2], to_screen: impl Fn([f32; 2]) -> Pos2) {
    let fill = Color32::from_rgba_unmultiplied(GHOST.r(), GHOST.g(), GHOST.b(), 70);
    for s in &fp.spans {
        p.rect_filled(Rect::from_two_pos(to_screen([at[0] + s[0], at[1] + s[1]]), to_screen([at[0] + s[2], at[1] + s[3]])), 0.0, fill);
    }
    let [x0, y0] = fp.min;
    let [w, h] = fp.size();
    p.rect_stroke(Rect::from_two_pos(to_screen([at[0] + x0, at[1] + y0]), to_screen([at[0] + x0 + w, at[1] + y0 + h])), 0.0, Stroke::new(1.0, GHOST), StrokeKind::Middle);
    let c = to_screen(at);
    p.line_segment([c - vec2(5.0, 0.0), c + vec2(5.0, 0.0)], Stroke::new(1.0, Color32::WHITE));
    p.line_segment([c - vec2(0.0, 5.0), c + vec2(0.0, 5.0)], Stroke::new(1.0, Color32::WHITE));
}

/// The preview picture of `fp` in `r`: the cells from above, lighter where the model is higher, a cross at the placement point.
pub fn paint_preview(p: &egui::Painter, fp: &Footprint, r: Rect) {
    p.rect_filled(r, 2.0, Color32::from_rgb(12, 16, 32));
    let [w, h] = fp.size();
    let k = ((r.width() - 12.0) / w).min((r.height() - 12.0) / h);
    let origin = r.center() - vec2(w * k / 2.0, -h * k / 2.0);
    let to = |x: f32, y: f32| pos2(origin.x + (x - fp.min[0]) * k, origin.y - (y - fp.min[1]) * k);
    let span = (fp.z[1] - fp.z[0]).max(1e-3);
    for cy in 0..fp.h {
        for cx in 0..fp.w {
            let Some(z) = fp.cells[cy * fp.w + cx] else { continue };
            let t = ((z - fp.z[0]) / span).clamp(0.0, 1.0);
            let v = 90.0 + 150.0 * t;
            let (x, y) = (fp.min[0] + cx as f32 * fp.cell, fp.min[1] + cy as f32 * fp.cell);
            p.rect_filled(Rect::from_two_pos(to(x, y), to(x + fp.cell, y + fp.cell)).expand(0.5), 0.0, Color32::from_rgb((v * 0.5) as u8, (v * 0.75) as u8, v as u8));
        }
    }
    let c = to(0.0, 0.0);
    p.line_segment([c - vec2(6.0, 0.0), c + vec2(6.0, 0.0)], Stroke::new(1.0, Color32::WHITE));
    p.line_segment([c - vec2(0.0, 6.0), c + vec2(0.0, 6.0)], Stroke::new(1.0, Color32::WHITE));
}

// ---- the window ----

#[derive(Default)]
pub struct Browser {
    pub open: bool,
    pub filter: String,
    /// The type shown in the preview (the one picked last).
    pub shown: Option<String>,
    pub previews: Previews,
    /// The search box takes the focus when the window opens.
    focus: bool,
    /// What the last "Import scenery model (.glb)..." did: the name added, or why not.
    pub note: Option<Result<String, String>>,
    /// Whom a base placed next belongs to ("Belongs to" under the preview of a type that takes an owner): an index into the map's
    /// owners; `None` for nobody, which an armed base is not placed with ([`super::owner::place_refusal`]).
    pub owner: Option<usize>,
}

/// What the window asked for this frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    /// A type was picked: show it and arm placing.
    Pick(String),
    Rescan,
    /// "Import scenery model (.glb)...": the file picked.
    Import(PathBuf),
}

impl Browser {
    pub fn toggle(&mut self) {
        self.open = !self.open;
        self.focus = self.open;
    }
}

/// The browser window, over `plan` (the canvas's rect); `placing` is the type the plan places now.
pub fn window(ctx: &egui::Context, br: &mut Browser, cat: &Catalogue, own: &BTreeSet<String>, placing: Option<&str>, plan: Rect, owners: &[String]) -> Option<Act> {
    let mut act = None;
    let mut open = br.open;
    egui::Window::new("Scenery")
        .id(egui::Id::new("scenery-browser"))
        .open(&mut open)
        .default_pos(plan.left_top() + vec2(8.0, 8.0))
        .default_size(vec2(300.0, plan.height().max(300.0) - 16.0))
        .resizable(true)
        .collapsible(false)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                let r = ui.add(egui::TextEdit::singleline(&mut br.filter).hint_text("search").desired_width(180.0));
                if std::mem::take(&mut br.focus) {
                    r.request_focus();
                }
                if ui.small_button("Rescan").on_hover_text("Look for scenery types and models again (after adding a model to the mod by hand)").clicked() {
                    act = Some(Act::Rescan);
                }
            });
            if ui
                .button("Import scenery model (.glb)...")
                .on_hover_text(
                    "Pick a binary glTF (.glb) you made: it becomes a scenery type of the mod named after the file, copied to the mod's \
                     models/scenery/<name>.glb, with its collision made from the model by the engine (data/collision.json, saved with \
                     the next save). Undo takes back the collision only: delete the file (and its saved data/collision.json entry) to remove the model",
                )
                .clicked()
                && let Some(file) = rfd::FileDialog::new().add_filter("glTF binary", &["glb"]).pick_file()
            {
                act = Some(Act::Import(file));
            }
            match &br.note {
                Some(Ok(name)) => _ = ui.add(egui::Label::new(added_note(name, cat.find(name).is_some_and(|t| t.has_collision))).wrap()),
                Some(Err(e)) => _ = ui.add(egui::Label::new(egui::RichText::new(e).color(crate::theme::DANGER)).wrap()),
                None => {}
            }
            preview(ui, br, cat, own, placing);
            owner_row(ui, br, owners, cat);
            ui.separator();
            egui::ScrollArea::vertical().id_salt("scenery-list").auto_shrink([false, false]).show(ui, |ui| {
                let groups = grouped(cat, own, &br.filter);
                for (g, types) in &groups {
                    egui::CollapsingHeader::new(format!("{} ({})", g.heading(), types.len())).id_salt(("scenery-group", g.heading())).default_open(true).show(ui, |ui| {
                        for t in types {
                            let picked = br.shown.as_deref() == Some(t.name.as_str());
                            let r = ui.horizontal(|ui| {
                                let r = ui.selectable_label(picked, &t.name);
                                ui.weak(facts(t));
                                r
                            });
                            let hover = format!("type {} with model {}.glb", t.name, t.scene().unwrap_or("?"));
                            if r.inner.on_hover_text(hover).clicked() {
                                act = Some(Act::Pick(t.name.clone()));
                            }
                        }
                    });
                }
                if cat.scenery.is_empty() {
                    ui.label("No scenery found: the types come from your game's maps and from the mod's own scenery models.")
                        .on_hover_text("The maps of the import hold the types; models/scenery/ holds the mod's own models");
                } else if groups.is_empty() {
                    ui.weak("Nothing matches the search.");
                }
            });
        });
    br.open = open;
    if let Some(Act::Pick(t)) = &act {
        br.shown = Some(t.clone());
        br.note = None;
    }
    act
}

/// "Belongs to" for a type shown that takes an owner (a base): whom the next one placed belongs to, from the map's owners.
fn owner_row(ui: &mut egui::Ui, br: &mut Browser, owners: &[String], cat: &Catalogue) {
    let Some(ty) = br.shown.as_deref().filter(|t| cat.kind(t).takes_owner) else { return };
    if br.owner.is_some_and(|p| p >= owners.len()) {
        br.owner = None;
    }
    ui.horizontal(|ui| {
        ui.label("Belongs to");
        let text = br.owner.and_then(|p| owners.get(p)).map_or("nobody", String::as_str);
        let r = ui.add_enabled_ui(!owners.is_empty(), |ui| {
            egui::ComboBox::from_id_salt("browser-base-owner").selected_text(text).width(160.0).show_ui(ui, |ui| {
                ui.selectable_value(&mut br.owner, None, "nobody");
                for (i, n) in owners.iter().enumerate() {
                    ui.selectable_value(&mut br.owner, Some(i), n);
                }
            })
        });
        let hover = format!(
            "Whose side {ty} fights for, written as the object's player. A base whose ship class has guns needs one (of nobody it never fires); one with no guns is plain scenery and may belong to nobody"
        );
        if owners.is_empty() {
            r.response.on_disabled_hover_text("The map has no players yet: add one with \"Player\" in the Add group.");
        } else {
            r.response.on_hover_text(hover);
        }
    });
}

/// The preview of the type shown: its picture, its size and what a click on the plan does.
fn preview(ui: &mut egui::Ui, br: &mut Browser, cat: &Catalogue, own: &BTreeSet<String>, placing: Option<&str>) {
    let size = vec2(ui.available_width().max(200.0), (ui.available_height() * 0.35).clamp(90.0, 170.0));
    let (r, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let p = ui.painter_at(r);
    let t = br.shown.as_deref().and_then(|n| cat.find(n));
    let line = match t {
        None => {
            p.rect_filled(r, 2.0, Color32::from_rgb(12, 16, 32));
            p.text(r.center(), egui::Align2::CENTER_CENTER, "Pick a type below to see it here", egui::FontId::proportional(13.0), Color32::GRAY);
            "Pick a type, then click the plan where it goes.".to_string()
        }
        Some(t) => {
            br.previews.want(t);
            match br.previews.get(&t.name) {
                Some(Slot::Ready(fp)) => {
                    paint_preview(&p, fp, r);
                    format!("{}: {}", t.name, fp.size_text())
                }
                Some(Slot::Failed(e)) => {
                    p.rect_filled(r, 2.0, Color32::from_rgb(12, 16, 32));
                    p.text(r.center(), egui::Align2::CENTER_CENTER, "No picture", egui::FontId::proportional(13.0), Color32::GRAY);
                    format!("{}: no picture ({e})", t.name)
                }
                _ => {
                    p.rect_filled(r, 2.0, Color32::from_rgb(12, 16, 32));
                    p.text(r.center(), egui::Align2::CENTER_CENTER, "Reading the model...", egui::FontId::proportional(13.0), Color32::GRAY);
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
                    format!("{}: reading the model...", t.name)
                }
            }
        }
    };
    crate::layout::status_line(ui, &line, None);
    let armed = t.is_some_and(|t| placing == Some(t.name.as_str()));
    let hint = match (t, armed) {
        (Some(t), true) => format!("Click the plan to place {}. Shift keeps placing; Esc stops.", t.name),
        (Some(_), false) => "Not placing now: click its name to place one.".to_string(),
        (None, _) => "Seen from above at true size; the cross is where you click.".to_string(),
    };
    crate::layout::status_line(ui, &hint, Some(Color32::GRAY));
    if let Some(t) = t.filter(|t| is_own(t, own)) {
        for line in own_type_todo(t) {
            ui.add(egui::Label::new(egui::RichText::new(line).color(crate::theme::WARNING)).wrap()).on_hover_text(TODO_HOVER);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_object_drawn_with_another_scene_than_its_types_first_gets_a_footprint_of_its_own() {
        let t = SceneryType {
            name: "Base_Fort".into(),
            scenes: vec!["Fort".into(), "Fort_Big".into()],
            uses: 2,
            has_collision: false,
            scanned_collision: false,
            has_docks: false,
            class_kind: None,
        };
        assert_eq!((slot_key(&t, None), slot_key(&t, Some("Fort"))), ("Base_Fort".to_string(), "Base_Fort".to_string()));
        assert_eq!(slot_key(&t, Some("Fort_Big")), "Base_Fort/Fort_Big");
    }
    use crate::map::glb::fixtures::cube;

    fn ty(n: &str, scene: &str, uses: usize) -> SceneryType {
        SceneryType { name: n.into(), scenes: vec![scene.into()], uses, ..Default::default() }
    }

    #[test]
    fn the_list_groups_own_models_first_then_by_kind_and_the_search_filters() {
        let cat = Catalogue {
            scenery: vec![
                ty("Asteroid_A", "AstA", 2),
                ty("Base_Fort", "Fort", 1),
                ty("Island04", "Isle", 3),
                ty("My_Rock", "My_Rock", 0),
                ty("Ship_X_Wrecked", "Wreck", 1),
                ty("Zz", "Zz", 1),
            ],
            ..Default::default()
        };
        let own = BTreeSet::from(["My_Rock".to_string()]);
        let heads = |f: &str| grouped(&cat, &own, f).iter().map(|(g, v)| (g.heading(), v.iter().map(|t| t.name.as_str()).collect::<Vec<_>>())).collect::<Vec<_>>();
        assert_eq!(
            heads(""),
            vec![
                ("Your mod's models", vec!["My_Rock"]),
                ("Bases", vec!["Base_Fort"]),
                ("Islands", vec!["Island04"]),
                ("Asteroids", vec!["Asteroid_A"]),
                ("Wrecks", vec!["Ship_X_Wrecked"]),
                ("Other", vec!["Zz"])
            ]
        );
        assert_eq!(heads("fort"), vec![("Bases", vec!["Base_Fort"])]);
        assert!(heads("nothing").is_empty());
        assert_eq!(facts(&ty("A", "A", 0)), "on no map yet, no collision");
        assert_eq!(facts(&SceneryType { has_docks: true, has_collision: true, ..ty("A", "A", 3) }), "3 on maps, dock points");
    }

    #[test]
    fn the_footprint_is_the_model_from_above_at_true_size_around_the_placement_point() {
        // a cube of side 2 at the origin: 2 x 2 across, 2 high, every cell filled
        let m = glb::read(&cube([0.0; 3], [1.0; 4])).unwrap();
        let fp = footprint(&m, &new_object_placement("T", &json!({})), 8).unwrap();
        assert_eq!((fp.w, fp.h, fp.triangles), (8, 8, 12));
        assert!((fp.size()[0] - 2.0).abs() < 1e-4 && (fp.min[0] + 1.0).abs() < 1e-4, "{fp:?}");
        assert_eq!(fp.filled(), 64);
        assert!((fp.z[1] - fp.z[0] - 2.0).abs() < 1e-4);
        assert_eq!(fp.spans.len(), 8, "one span per row");
        // the type's scene origin (game axes) is the model point that lands on `pos`: x 5 moves the picture 5 left
        let fp = footprint(&m, &new_object_placement("T", &json!({"T": {"scene_origin": [5.0, 0.0, 0.0]}})), 8).unwrap();
        assert!((fp.min[0] + 6.0).abs() < 1e-4, "{:?}", fp.min);
        // glTF -z is game +y: a cube moved to glTF z -10 lies at game y 10
        let m = glb::read(&cube([0.0, 0.0, -10.0], [1.0; 4])).unwrap();
        let fp = footprint(&m, &new_object_placement("T", &json!({})), 8).unwrap();
        assert!((fp.min[1] - 9.0).abs() < 1e-4, "{:?}", fp.min);
        assert!(footprint(&Model::default(), &Transform::IDENTITY, 8).is_none());
        assert_eq!(fp.size_text(), "2 x 2 units, 2 high");
    }

    #[test]
    fn a_model_is_added_to_the_mod_and_refused_with_the_reason() {
        let root = std::env::temp_dir().join(format!("ope-browser-import-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (assets, m, src) = (root.join("assets"), root.join("mod"), root.join("src"));
        let put = |p: PathBuf, b: &[u8]| {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b).unwrap();
        };
        let game = cube([0.0; 3], [1.0; 4]);
        put(assets.join("models/scenery/Isle_A.glb"), &game);
        put(assets.join("maps/red/map.json"), br#"{"objects": [{"type": "Base_Fort", "scene": "Fort", "pos": [0, 0, 0]}]}"#);
        put(assets.join("data/docks.json"), br#"{"Hidden_Dock": {"points": []}}"#);
        std::fs::create_dir_all(&m).unwrap();
        let mut p = crate::project::Project::open(&m, Some(assets)).unwrap();
        let mine = cube([3.0, 0.0, 0.0], [1.0, 0.0, 0.0, 1.0]);
        let file = |n: &str, b: &[u8]| {
            let f = src.join(n);
            put(f.clone(), b);
            f
        };
        let err = |p: &mut crate::project::Project, f: PathBuf| import_model(p, &f).unwrap_err();
        assert!(err(&mut p, file("my rock.glb", &mine)).contains("only letters, digits"));
        for taken in ["Base_Fort", "fort", "Isle_A", "hidden_dock"] {
            assert!(err(&mut p, file(&format!("{taken}.glb"), &mine)).contains("your game's scenery"), "{taken}");
        }
        assert!(err(&mut p, file("Junk.glb", b"not a model")).contains("cannot be read as a model"));
        let empty = glb::fixtures::glb(&json!({"asset": {"version": "2.0"}, "scenes": [{"nodes": []}], "nodes": []}), &[]);
        assert!(err(&mut p, file("Empty.glb", &empty)).contains("no triangles"));
        assert!(err(&mut p, file("Copy.glb", &game)).contains("identical to your game's own model Isle_A"));
        assert!(!m.join("models").exists(), "nothing written for a refusal");
        // a good one lands in the mod's models/scenery, is a type of the mod's own, and cannot be added twice
        assert_eq!(import_model(&mut p, &file("My_Rock.glb", &mine)).unwrap(), "My_Rock");
        assert_eq!(std::fs::read(m.join("models/scenery/My_Rock.glb")).unwrap(), mine);
        let cat = crate::map::catalogue::scan(&p.root);
        let t = cat.find("My_Rock").expect("a type of the new model");
        assert!(is_own(t, &crate::map::catalogue::scene_files_in(&m)));
        assert_eq!(own_type_todo(t).len(), 2, "no collision on disk before the save, no dock points yet");
        assert!(err(&mut p, file("my_rock.glb", &mine)).contains("the mod's scenery"));
        assert_eq!(p.undo_label(), Some("Generate collision of My_Rock"), "the copy is not an undo step, its collision entry is");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_imported_model_gets_its_collision_is_placed_and_the_engine_finds_no_error() {
        use crate::ship_view::test_glb;
        let root = std::env::temp_dir().join(format!("ope-browser-import-check-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (assets, m, src) = (root.join("assets"), root.join("mod"), root.join("src"));
        let put = |p: PathBuf, b: &[u8]| {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b).unwrap();
        };
        // a synthetic base (check_mod takes a folder with ships/ as an import) and an empty mod
        put(assets.join("ships/Ship_T/ship.json"), b"{}");
        put(assets.join("models/scenery/Isle_A.glb"), &cube([0.0; 3], [1.0; 4]));
        put(m.join("mod.json"), br#"{"id": "scenery_import_test"}"#);
        put(src.join("My_Rock.glb"), &test_glb::synthetic());
        let mut p = crate::project::Project::open(&m, Some(assets.clone())).unwrap();
        assert_eq!(import_model(&mut p, &src.join("My_Rock.glb")).unwrap(), "My_Rock");
        // the collision is the engine's entry for the model, one undo step in the same import
        let want = openprocyon::authoring::scenery_collision(&test_glb::synthetic()).unwrap();
        assert_eq!(p.doc(super::super::docks::COLLISION).unwrap().edited["My_Rock"], want);
        assert_eq!(p.undo_label(), Some("Generate collision of My_Rock"));
        // the type is in the browser's catalogue, of the mod's own, and is placed on a new map of the mod
        let mut cat = crate::map::catalogue::scan(&p.root);
        collision_as_edited(&mut cat, &p);
        assert!(cat.find("My_Rock").unwrap().has_collision, "the unsaved entry counts");
        p.undo();
        collision_as_edited(&mut cat, &p);
        assert!(!cat.find("My_Rock").unwrap().has_collision, "and an undo takes it back");
        assert!(!added_note("My_Rock", cat.find("My_Rock").unwrap().has_collision).contains("collision"), "so does the window's note");
        p.redo();
        collision_as_edited(&mut cat, &p);
        let t = cat.find("My_Rock").expect("the browser lists the new type").clone();
        assert!(is_own(&t, &crate::map::catalogue::scene_files_in(&m)));
        crate::map::project::new_map(&mut p, "mine").unwrap();
        crate::map::project::add_entry(&mut p, "mine", crate::map::doc::Array::Objects, crate::map::view2d::scenery_entry(&t, [10.0, 20.0])).unwrap();
        let report = p.save();
        assert!(report.errors.is_empty(), "{report:?}");
        assert!(read_json(&m.join("data/collision.json"))["My_Rock"]["indices"].is_array(), "the collision is saved");
        let found = openprocyon::authoring::check_mod(&m, Some(&assets));
        let line = |f: &openprocyon::authoring::Finding| format!("{}: {}: {}", f.file, f.path, f.message);
        let errors: Vec<String> = found.iter().filter(|f| f.level == openprocyon::authoring::Level::Error).map(line).collect();
        assert!(errors.is_empty(), "{errors:?}");
        let about: Vec<String> = found.iter().filter(|f| f.file.contains("collision") || f.message.contains("My_Rock")).map(line).collect();
        assert!(about.is_empty(), "nothing said of the new type or its collision: {about:?}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_copy_of_a_game_model_is_refused_and_nothing_is_written() {
        use crate::ship_view::test_glb;
        let root = std::env::temp_dir().join(format!("ope-browser-import-same-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (assets, m, src) = (root.join("assets"), root.join("mod"), root.join("src"));
        let put = |p: PathBuf, b: &[u8]| {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b).unwrap();
        };
        put(assets.join("models/scenery/sub/Rock_B.glb"), &test_glb::synthetic());
        put(src.join("Mine.glb"), &test_glb::synthetic());
        std::fs::create_dir_all(&m).unwrap();
        let mut p = crate::project::Project::open(&m, Some(assets)).unwrap();
        let err = import_model(&mut p, &src.join("Mine.glb")).unwrap_err();
        assert!(err.contains("identical to your game's own model Rock_B"), "{err}");
        assert!(!m.join("models").exists() && !m.join("data").exists(), "nothing copied");
        assert!(p.undo_label().is_none() && p.dirty_rels().is_empty(), "no collision entry either");
        let _ = std::fs::remove_dir_all(&root);
    }

    fn read_json(p: &Path) -> Value {
        serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap()
    }

    #[test]
    fn previews_are_read_off_thread_and_a_missing_model_says_why() {
        let root = std::env::temp_dir().join(format!("ope-browser-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("models/scenery")).unwrap();
        std::fs::write(root.join("models/scenery/Box.glb"), cube([0.0; 3], [1.0; 4])).unwrap();
        let mut p = Previews::default();
        p.set_root(&root, &Value::Null);
        p.want(&ty("Box", "Box", 0));
        p.want(&ty("Gone", "Gone", 0));
        assert!(matches!(p.get("Gone"), Some(Slot::Failed(e)) if e.contains("no Gone.glb")));
        for _ in 0..500 {
            p.pump();
            if p.ready("Box").is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(p.ready("Box").map(|f| f.triangles), Some(12));
        let _ = std::fs::remove_dir_all(&root);
    }
}
