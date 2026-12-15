//! Moving and adding hardpoints as edits of `ship.json` (docs/roadmap.md principle 7: placement lives in the editor and is saved to
//! `ship.json`, never written into the GLB). Pure: a ship value and the model's facts in, edits (or the reason there are none) out.
//!
//! Where the engine derives a value the editor cannot know, the editor does not guess: the move is refused with a message.
//! PROVISIONAL: engine requirement: a ship.json way to move one derived point without restating all of the array.

use super::coords::pos_value;
use super::points::{CrewKind, Hardpoint, Kind, Source, hardpoints};
use crate::edit::{Edit, escape};
use openprocyon::authoring::Facts;
use serde_json::{Value, json};

/// The edits that put `hp` at `new_pos` (game axes). One drag is one call, so one undo step. `new_mount` is the gun and firing arc
/// (degrees) picked for a new mount ("A new mount gets:"): a gun mount only the model has becomes a `guns` entry when moved, and
/// takes them where the ship's file does not give them already.
pub fn move_point(ship: &Value, facts: Option<&Facts>, hp: &Hardpoint, new_pos: [f64; 3], new_mount: (&str, f64)) -> Result<Vec<Edit>, String> {
    if !new_pos.iter().all(|v| v.is_finite()) {
        return Err("the position must be finite numbers".into());
    }
    match &hp.source {
        Source::Json(ptr) => Ok(vec![match hp.kind {
            Kind::TowTower | Kind::TowTowee | Kind::Homing | Kind::Boarding => Edit::set(ptr.clone(), pos_value(new_pos)),
            _ => Edit::set(format!("{ptr}/pos"), pos_value(new_pos)),
        }]),
        Source::Model(_) => from_model(ship, facts, hp, new_pos, new_mount),
    }
}

/// The edits that make gun mount `hp`, which only the model places, a whole `guns` entry (the game refuses one without `gun` and
/// `arc_deg`, and an entry needs both `pos` and `rot` to bypass the node): `pos` and `rot` are written when given, else kept from an
/// entry of this name or taken from the point. What an entry of this name (case ignored, as the engine matches mounts) already gives
/// is kept, the rest comes from the new-mount picker. The model's node carries neither a gun nor an arc the editor reads.
fn model_mount(ship: &Value, hp: &Hardpoint, pos: Option<[f64; 3]>, rot: Option<[f64; 3]>, (gun, arc_deg): (&str, f64)) -> Result<Vec<Edit>, String> {
    let guns = ship.get("guns").and_then(Value::as_object);
    let (name, entry) = guns.and_then(|g| g.iter().find(|(k, _)| k.eq_ignore_ascii_case(&hp.label))).map_or((hp.label.as_str(), None), |(k, v)| (k.as_str(), Some(v)));
    let has = |k: &str| entry.and_then(|e| e.get(k)).is_some();
    let gun = gun.trim();
    if !has("gun") && gun.is_empty() {
        return Err(NO_GUN.into());
    }
    if !has("arc_deg") && !arc_deg.is_finite() {
        return Err("the firing arc must be a number".into());
    }
    let base = format!("/guns/{}", escape(name));
    let mut edits = vec![];
    if !has("gun") {
        edits.push(Edit::set(format!("{base}/gun"), json!(gun)));
    }
    if !has("arc_deg") {
        edits.push(Edit::set(format!("{base}/arc_deg"), crate::map_view::short(arc_deg as f32)));
    }
    for (key, given, from_point) in [("pos", pos, hp.pos), ("rot", rot, hp.rot.unwrap_or([0.0; 3]))] {
        match given {
            Some(v) => edits.push(Edit::set(format!("{base}/{key}"), pos_value(v))),
            None if !has(key) => edits.push(Edit::set(format!("{base}/{key}"), pos_value(from_point))),
            None => {}
        }
    }
    Ok(edits)
}

/// A point only the model has: write the `ship.json` entry that wins over the node.
fn from_model(ship: &Value, facts: Option<&Facts>, hp: &Hardpoint, new_pos: [f64; 3], new_mount: (&str, f64)) -> Result<Vec<Edit>, String> {
    match hp.kind {
        Kind::Gun => model_mount(ship, hp, Some(new_pos), None, new_mount),
        Kind::Homing => Ok(vec![Edit::set("/homing", pos_value(new_pos))]),
        Kind::TowTower | Kind::TowTowee => Ok(vec![tow(ship, facts, hp.kind, new_pos)?]),
        Kind::Flag | Kind::Wake => {
            // Flags and wakes need only label and pos (the engine gives a wake without `fx` its hull size's effect), so the whole
            // array can be written from the nodes.
            let (mut list, what) = if hp.kind == Kind::Flag { (flags_from_model(facts), "flag") } else { (wakes_from_model(facts), "wake") };
            let at = list.iter().position(|e| e["label"] == hp.label.as_str()).ok_or_else(|| format!("{what} {} is not in the model", hp.label))?;
            list[at]["pos"] = pos_value(new_pos);
            Ok(vec![Edit::set(if hp.kind == Kind::Flag { "/flags" } else { "/wakes" }, Value::Array(list))])
        }
        Kind::Engine => {
            // The engine fills an engines entry's missing pos, rot and fx from the model node of the same label (game/src/data/ships/derive.rs:316-324),
            // so the whole array can be written as labels, with the moved one carrying its pos.
            let mut list = engines_from_model(facts);
            let at = list.iter().position(|e| e["label"] == hp.label.as_str()).ok_or_else(|| format!("engine {} is not in the model", hp.label))?;
            list[at]["pos"] = pos_value(new_pos);
            Ok(vec![Edit::set("/engines", Value::Array(list))])
        }
        Kind::Boarding => {
            // `boarding` replaces the model's nodes, so the whole list is written from them with this one moved
            let mut list = boarding_from_model(facts);
            let at = model_boarding_at(&list, hp)?;
            list[at] = pos_value(new_pos);
            Ok(vec![Edit::set("/boarding", Value::Array(list))])
        }
        Kind::Crew(_) => Err("this crew place comes only from the model: it has no entry in the ship's file to move".into()),
    }
}

/// One `{"label"}` entry per model engine port: the engine derives pos, rot, fx and layer of an entry from the node of that name.
fn engines_from_model(facts: Option<&Facts>) -> Vec<Value> {
    facts.into_iter().flat_map(|f| f.points.iter()).filter(|p| p.kind == "EnginePortPlacement").map(|p| json!({"label": p.name})).collect()
}

/// The model's boarding points as a `boarding` list (positions, ship frame, game axes), in the engine's order.
fn boarding_from_model(facts: Option<&Facts>) -> Vec<Value> {
    facts.into_iter().flat_map(|f| f.points.iter()).filter(|p| p.kind == "BoardingEffectPoint").map(|p| pos_value(p.pos)).collect()
}

/// The place of the model's boarding point `hp` in `list` (the model's boarding nodes), from its label: nodes may share a name.
fn model_boarding_at(list: &[Value], hp: &Hardpoint) -> Result<usize, String> {
    super::points::boarding_index(&hp.label).filter(|&i| i < list.len()).ok_or_else(|| format!("boarding {} is not in the model", hp.label))
}

/// Why a click-to-add of `kind` would be refused right now, whatever the position: shown before the click. `None` when it can work.
/// `gun` is the gun picked for a new mount (empty: none yet). A mount is tried under the name a click would give it
/// ([`free_name`]), so a mount the ship already has under some fixed probe name cannot block it; the other kinds keep a probe name
/// (no points list built for each button, each frame).
pub fn add_refusal(ship: &Value, facts: Option<&Facts>, kind: Kind, gun: &str) -> Option<String> {
    match kind {
        Kind::Gun => add_gun(ship, &free_name(ship, facts, kind), [0.0; 3], gun, DEFAULT_ARC_DEG).err(),
        // a crew place's name says its kind: probed under the name it will get
        Kind::Crew(_) => add_point(ship, facts, kind, &free_name(ship, facts, kind), [0.0; 3]).err(),
        _ => add_point(ship, facts, kind, "probe", [0.0; 3]).err(),
    }
}

fn flags_from_model(facts: Option<&Facts>) -> Vec<Value> {
    nodes_from_model(facts, "FlagAttachmentPoint")
}

/// One `{"label", "pos"}` entry per model wake node: the engine gives an entry without `fx` the effect of the hull's size.
fn wakes_from_model(facts: Option<&Facts>) -> Vec<Value> {
    nodes_from_model(facts, "WakePlacement")
}

fn nodes_from_model(facts: Option<&Facts>, kind: &str) -> Vec<Value> {
    facts.into_iter().flat_map(|f| f.points.iter()).filter(|p| p.kind == kind).map(|p| json!({"label": p.name, "pos": pos_value(p.pos)})).collect()
}

/// The `/tow` edit that sets one end; the other end is the ship's `tow`, else the model's node, else the edit is refused (the hull ends
/// the engine falls back to are not known here).
fn tow(ship: &Value, facts: Option<&Facts>, which: Kind, pos: [f64; 3]) -> Result<Edit, String> {
    let (this, other) = if which == Kind::TowTower { ("tower", Kind::TowTowee) } else { ("towee", Kind::TowTower) };
    let other_key = if this == "tower" { "towee" } else { "tower" };
    let existing = hardpoints(ship, facts).into_iter().find(|h| h.kind == other).map(|h| h.pos);
    let Some(other_pos) = existing else {
        return Err(format!("the tow needs both ends, and the {other_key} point is in neither the ship's file nor the model (the engine's hull-end default is not known here)"));
    };
    let mut tow = serde_json::Map::new();
    let (tower, towee) = if this == "tower" { (pos, other_pos) } else { (other_pos, pos) };
    tow.insert("tower".into(), pos_value(tower));
    tow.insert("towee".into(), pos_value(towee));
    Ok(Edit::set("/tow", Value::Object(tow)))
}

/// The node name for a new crew place: `Crew_<Kind>_<suffix>`. The suffix must be non-empty (`Count` takes the number).
pub fn crew_name(kind: CrewKind, suffix: &str) -> Result<String, String> {
    let suffix = suffix.trim();
    if suffix.is_empty() {
        return Err("give the crew place a name suffix (for example P_0)".into());
    }
    Ok(format!("Crew_{}_{suffix}", kind.word()))
}

/// The stem a new point of `kind` is numbered under when the ship has no numbered point of that kind to follow (`Mount_1`, ...).
fn fallback_stem(kind: Kind) -> String {
    match kind {
        Kind::Gun => "Mount_".into(),
        Kind::Engine => "Engine_".into(),
        Kind::Wake => "Wake_".into(),
        Kind::Flag => "Flag_".into(),
        Kind::Crew(k) => format!("Crew_{}_", k.word()),
        Kind::TowTower | Kind::TowTowee | Kind::Homing | Kind::Boarding => String::new(),
    }
}

/// `name` split into a stem and its trailing number (`Mount_07` is `("Mount_", "07")`); `None` without a trailing number.
fn numbered(name: &str) -> Option<(&str, &str)> {
    let stem = name.trim_end_matches(|c: char| c.is_ascii_digit());
    (stem.len() < name.len()).then(|| name.split_at(stem.len()))
}

/// A name that none of `taken` uses (case ignored): the next number of the stem most of the numbered names share (`Gun_Port_1`,
/// `Gun_Port_2` give `Gun_Port_3`; a zero-padded `M01` gives `M02`), else `fallback` numbered from 1.
pub fn next_free(taken: &[String], fallback: &str) -> String {
    let mut stems: Vec<(&str, usize, u64, usize)> = vec![]; // stem, how many, highest number, digits of a zero-padded number
    for (stem, digits) in taken.iter().filter_map(|n| numbered(n)) {
        let n = digits.parse::<u64>().unwrap_or(0);
        let pad = if digits.len() > 1 && digits.starts_with('0') { digits.len() } else { 0 };
        match stems.iter_mut().find(|s| s.0 == stem) {
            Some(s) => *s = (stem, s.1 + 1, s.2.max(n), s.3.max(pad)),
            None => stems.push((stem, 1, n, pad)),
        }
    }
    // the most used stem; on a tie the one met last (the newest naming)
    let (stem, mut n, pad) = stems.iter().rev().max_by_key(|s| s.1).map_or((fallback, 1, 0), |s| (s.0, s.2 + 1, s.3));
    let free = |c: &str| !taken.iter().any(|t| t.eq_ignore_ascii_case(c));
    loop {
        let candidate = format!("{stem}{n:0pad$}");
        if free(&candidate) {
            return candidate;
        }
        n += 1;
    }
}

/// The name a new point of `kind` gets when it is placed (the user renames it afterwards if they like): following the naming of the
/// ship's points of that kind ([`next_free`]). A gun mount's name is free among every mount and every model mount node, a crew place's
/// among all crew places and keeps the `Crew_<Kind>_` start the engine reads it by. Empty for tow ends and homing (one each, no name).
pub fn free_name(ship: &Value, facts: Option<&Facts>, kind: Kind) -> String {
    let points = hardpoints(ship, facts);
    let same = |h: &&Hardpoint| match kind {
        Kind::Crew(_) => matches!(h.kind, Kind::Crew(_)),
        _ => h.kind == kind,
    };
    // the labels made up for entries with no label ("wake 0") are no naming to follow
    let mut taken: Vec<String> = points.iter().filter(same).map(|h| h.label.clone()).filter(|l| !l.contains(' ')).collect();
    if kind == Kind::Gun {
        taken.extend(ship.get("guns").and_then(Value::as_object).into_iter().flat_map(|g| g.keys().cloned()));
        taken.extend(facts.into_iter().flat_map(|f| f.points.iter()).filter(|p| p.kind == "GunPlacement").map(|p| p.name.clone()));
    }
    match kind {
        Kind::TowTower | Kind::TowTowee | Kind::Homing => String::new(),
        // boarding points have no name: the one added is the last of the list
        Kind::Boarding => super::points::boarding_label(points.iter().filter(same).count()),
        Kind::Crew(_) => {
            // the pattern comes from the places of this crew kind (another kind's names start otherwise, so they never clash)
            let prefix = fallback_stem(kind);
            let own: Vec<String> = taken.into_iter().filter(|t| t.get(..prefix.len()).is_some_and(|s| s.eq_ignore_ascii_case(&prefix))).collect();
            next_free(&own, &prefix)
        }
        _ => next_free(&taken, &fallback_stem(kind)),
    }
}

/// Why a mount the parent has cannot be renamed or deleted: a mod's file is laid over its parent key by key, and cannot take a key
/// away (`project::diff`).
const INHERITED_MOUNT: &str = "The ship this one is based on (your game's original, or the ship it extends) has this mount. A mod cannot take a mount away, so it can be changed here but not renamed or deleted.";

/// The model's point of `kind` named `label` (the engine matches gun mounts with the case ignored), if any.
fn model_node<'a>(facts: Option<&'a Facts>, kind: Kind, label: &str) -> Option<&'a openprocyon::authoring::Point> {
    let model_kind = match kind {
        Kind::Gun => "GunPlacement",
        Kind::Engine => "EnginePortPlacement",
        _ => return None,
    };
    facts.into_iter().flat_map(|f| f.points.iter()).find(|p| p.kind == model_kind && p.name.eq_ignore_ascii_case(label))
}

/// Why `hp` keeps its name, or `None` when it can be renamed ([`rename_point`]).
/// - tow ends and homing have no name; boarding points and points only the model has are the model's;
/// - a gun mount or an engine with a model point of the same name takes what the ship's file leaves out from that point, so a new
///   name would detach it (the maintainer's call: such a mount keeps its name);
/// - a mount the parent has cannot be removed by a mod, so not renamed either.
pub fn name_lock(base: &Value, facts: Option<&Facts>, hp: &Hardpoint) -> Option<String> {
    match (&hp.source, hp.kind) {
        (_, Kind::Boarding) => Some("A boarding point has no name: it is a place in the ship's boarding list.".into()),
        (_, Kind::TowTower | Kind::TowTowee | Kind::Homing) => Some("A ship has one of these: it has no name to change.".into()),
        (Source::Model(n), _) => Some(format!("It is the model's own point {n}: the name is how the game finds that point, so it stays.")),
        (Source::Json(_), Kind::Gun | Kind::Engine) if model_node(facts, hp.kind, &hp.label).is_some() => Some(format!(
            "The model has a point of this name: the game takes what the ship's file leaves out ({}) from it, so a new name would detach the {} from it.",
            if hp.kind == Kind::Gun { "its place, its turn, the part of the hull it sits on" } else { "its place, its turn, its effect" },
            if hp.kind == Kind::Gun { "mount" } else { "engine" },
        )),
        (Source::Json(_), Kind::Gun) if base.pointer(&format!("/guns/{}", escape(&hp.label))).is_some() => Some(INHERITED_MOUNT.into()),
        _ => None,
    }
}

/// The edits that rename `hp` to `new` (one undo step; a gun mount keeps its place in the order of `guns`). Refused with the reason
/// when [`name_lock`] says so, or the name is empty or taken by another point of the same kind (gun mounts: any mount or model
/// mount point, case ignored as the engine matches them).
pub fn rename_point(ship: &Value, base: &Value, facts: Option<&Facts>, hp: &Hardpoint, new: &str) -> Result<Vec<Edit>, String> {
    if let Some(why) = name_lock(base, facts, hp) {
        return Err(why);
    }
    let new = new.trim();
    if new.is_empty() {
        return Err("Type a name first.".into());
    }
    if new == hp.label {
        return Ok(vec![]);
    }
    let points = hardpoints(ship, facts);
    let same_kind = |h: &&Hardpoint| match hp.kind {
        Kind::Crew(_) => matches!(h.kind, Kind::Crew(_)),
        k => h.kind == k,
    };
    let mut taken: Vec<String> = points.iter().filter(same_kind).map(|h| h.label.clone()).collect();
    if hp.kind == Kind::Gun {
        taken.extend(ship.get("guns").and_then(Value::as_object).into_iter().flat_map(|g| g.keys().cloned()));
        taken.extend(facts.into_iter().flat_map(|f| f.points.iter()).filter(|p| p.kind == "GunPlacement").map(|p| p.name.clone()));
    }
    // the point's own name does not count (a change of case only is allowed)
    if taken.iter().any(|t| t.eq_ignore_ascii_case(new) && !t.eq_ignore_ascii_case(&hp.label)) {
        return Err(format!("{new} is taken: another {} has that name.", hp.kind.title()));
    }
    let Source::Json(ptr) = &hp.source else { return Err("It has no entry in the ship's file to rename.".into()) };
    match hp.kind {
        Kind::Gun => {
            let edits = crate::form::model::rename_key("/guns", &ship["guns"], &hp.label, new);
            if edits.is_empty() { Err(format!("{new} is taken: another gun mount has that name.")) } else { Ok(edits) }
        }
        Kind::Crew(k) => {
            if CrewKind::of_name(new) != Some(k) {
                return Err(format!("A {} crew place's name starts with Crew_{}_ (the game reads its kind from the name).", k.word().to_lowercase(), k.word()));
            }
            Ok(vec![Edit::set(format!("{ptr}/name"), json!(new))])
        }
        Kind::Engine | Kind::Wake | Kind::Flag => Ok(vec![Edit::set(format!("{ptr}/label"), json!(new))]),
        Kind::TowTower | Kind::TowTowee | Kind::Homing | Kind::Boarding => Err("It has no name to change.".into()),
    }
}

/// The index of an array entry's pointer (`/engines/2` is 2).
fn index_of(ptr: &str) -> Option<usize> {
    ptr.rsplit('/').next()?.parse().ok()
}

/// The edits that delete `hp` (one undo step), or why it cannot be deleted. Consistent with [`move_point`]: a point only the model
/// has is taken out by writing the ship's list without it where the list can be written from the model (engines, flags, wakes), and
/// is refused where it cannot (a gun mount, tow end or homing point of the model has no list to leave it out of).
pub fn delete_point(ship: &Value, base: &Value, facts: Option<&Facts>, hp: &Hardpoint) -> Result<Vec<Edit>, String> {
    let model_only = |n: &str| format!("It is the model's own point {n}: the ship's file cannot take it away (remove it from the model instead).");
    match (&hp.source, hp.kind) {
        (Source::Json(ptr), Kind::Boarding) => {
            let i = index_of(ptr).ok_or("not a list entry")?;
            Ok(crate::form::model::array_remove("/boarding", ship.get("boarding").ok_or("the list is gone")?, i))
        }
        (Source::Model(_), Kind::Boarding) => {
            let mut list = boarding_from_model(facts);
            list.remove(model_boarding_at(&list, hp)?);
            Ok(vec![Edit::set("/boarding", Value::Array(list))])
        }
        (Source::Json(_), Kind::Gun) => {
            if base.pointer(&format!("/guns/{}", escape(&hp.label))).is_some() {
                return Err(INHERITED_MOUNT.into());
            }
            Ok(crate::form::model::map_remove("/guns", &ship["guns"], &hp.label))
        }
        (Source::Json(ptr), Kind::Engine | Kind::Wake | Kind::Flag | Kind::Crew(_)) => {
            let (list_ptr, _) = ptr.rsplit_once('/').ok_or("not a list entry")?;
            let i = index_of(ptr).ok_or("not a list entry")?;
            let list = ship.pointer(list_ptr).ok_or("the list is gone")?;
            Ok(crate::form::model::array_remove(list_ptr, list, i))
        }
        (Source::Json(_), Kind::TowTower | Kind::TowTowee | Kind::Homing) => {
            let key = if hp.kind == Kind::Homing { "/homing" } else { "/tow" };
            if base.pointer(key).is_some() {
                return Err("The ship this one is based on (your game's original, or the ship it extends) sets this point: a mod can move it but not take it away.".into());
            }
            Ok(vec![Edit::remove(key)])
        }
        (Source::Model(n), Kind::Engine) => {
            let list: Vec<Value> = engines_from_model(facts).into_iter().filter(|e| e["label"] != n.as_str()).collect();
            Ok(vec![Edit::set("/engines", Value::Array(list))])
        }
        (Source::Model(n), Kind::Flag) => {
            let list: Vec<Value> = flags_from_model(facts).into_iter().filter(|e| e["label"] != n.as_str()).collect();
            Ok(vec![Edit::set("/flags", Value::Array(list))])
        }
        (Source::Model(n), Kind::Wake) => {
            let list: Vec<Value> = wakes_from_model(facts).into_iter().filter(|e| e["label"] != n.as_str()).collect();
            Ok(vec![Edit::set("/wakes", Value::Array(list))])
        }
        (Source::Model(n), _) => Err(model_only(n)),
    }
}

/// What deleting `hp` does, for the hover text of "Delete point" (said before the click).
pub fn delete_hover(hp: &Hardpoint) -> String {
    match (&hp.source, hp.kind) {
        (_, Kind::TowTower | Kind::TowTowee) => "Takes both tow points out of the ship's file: the model's tow points (or the hull's ends) apply again. One step for Undo.".into(),
        (_, Kind::Homing) => "Takes the homing point out of the ship's file: the model's point (or the hull's centre) applies again. One step for Undo.".into(),
        (Source::Model(_), Kind::Engine) => "The model's engines are written into the ship's file without this one. One step for Undo.".into(),
        (Source::Model(_), Kind::Flag) => "The model's flags are written into the ship's file without this one. One step for Undo.".into(),
        (Source::Model(_), Kind::Wake) => "The model's wakes are written into the ship's file without this one. One step for Undo.".into(),
        (Source::Model(_), Kind::Boarding) => "The model's boarding points are written into the ship's file without this one. One step for Undo.".into(),
        (Source::Json(_), Kind::Gun) => "Takes the mount out of the ship's file (a model point of the same name stays). One step for Undo.".into(),
        _ => "Takes the point out of the ship's file. One step for Undo.".into(),
    }
}

/// The edits that turn gun mount `hp` to `degrees` from forward (stored as radians in the first number of its `rot`; the other two
/// numbers are kept). A mount only the model has becomes a whole `guns` entry, as when it is moved ([`move_point`]'s `new_mount`).
/// PROVISIONAL: which way a positive heading turns follows the editor's copy of the engine's mount rotation
/// ([`super::coords::mount_rotation`]: positive turns to port).
pub fn set_heading(ship: &Value, hp: &Hardpoint, degrees: f64, new_mount: (&str, f64)) -> Result<Vec<Edit>, String> {
    if hp.kind != Kind::Gun || !degrees.is_finite() {
        return Err("only a gun mount has a heading here".into());
    }
    let mut rot = hp.rot.unwrap_or([0.0; 3]);
    rot[0] = degrees.to_radians();
    match &hp.source {
        Source::Json(ptr) => Ok(vec![Edit::set(format!("{ptr}/rot"), pos_value(rot))]),
        Source::Model(_) => model_mount(ship, hp, None, Some(rot), new_mount),
    }
}

/// The edit that fits `gun` on mount `label`.
pub fn set_gun(label: &str, gun: &str) -> Edit {
    Edit::set(format!("/guns/{}/gun", escape(label)), json!(gun))
}

/// The firing arc a new mount starts with when the ship has no mount with an arc to copy. PROVISIONAL: the schema gives `arc_deg` no
/// default; 90 degrees is only a plain starting value for the user to change.
pub const DEFAULT_ARC_DEG: f64 = 90.0;

/// The firing arc a new mount starts with: the arc of the ship's last mount that has one (the last placed, as mounts are added at the
/// end of `guns`), else [`DEFAULT_ARC_DEG`].
pub fn default_arc(ship: &Value) -> f64 {
    let guns = ship.get("guns").and_then(Value::as_object);
    guns.and_then(|g| g.values().rev().find_map(|m| m.get("arc_deg").and_then(Value::as_f64))).unwrap_or(DEFAULT_ARC_DEG)
}

/// Why a mount cannot be added without its gun: the game refuses a mount that has no `gun` (or no `arc_deg`).
pub const NO_GUN: &str = "Pick the new mount's gun first: the game refuses a mount without one.";

/// The edit that adds gun mount `label` at `pos` facing forward, carrying `gun` and the firing arc `arc_deg` (degrees): the mount is
/// complete at once (`gun`, `arc_deg`, `pos`, `rot`), never half made. Refused without a gun, a name, a finite arc, or when the name
/// is taken (case ignored, as the engine matches mounts).
pub fn add_gun(ship: &Value, label: &str, pos: [f64; 3], gun: &str, arc_deg: f64) -> Result<Vec<Edit>, String> {
    let (label, gun) = (label.trim(), gun.trim());
    if label.is_empty() {
        return Err("give the new point a name".into());
    }
    if ship.get("guns").and_then(Value::as_object).is_some_and(|g| g.keys().any(|k| k.eq_ignore_ascii_case(label))) {
        return Err(format!("there is already a gun mount named {label}"));
    }
    if gun.is_empty() {
        return Err(NO_GUN.into());
    }
    if !arc_deg.is_finite() {
        return Err("the firing arc must be a number".into());
    }
    let entry = json!({"gun": gun, "arc_deg": crate::map_view::short(arc_deg as f32), "pos": pos_value(pos), "rot": pos_value([0.0; 3])});
    Ok(vec![Edit::set(format!("/guns/{}", escape(label)), entry)])
}

/// Why a wake cannot be added to a ship with no model: the engine gives a wake without `fx` the effect of the hull's size, and a ship
/// without a model gets no wake for such an entry.
const NO_WAKE_FX: &str = "this ship has no model, so a new wake needs an effect (fx) and no wake of the list has one to copy";

/// The edits that add a point of `kind` at `pos` (game axes) as the entry `label` (for a crew place the whole node name, see
/// [`crew_name`]; ignored for tow ends and homing).
pub fn add_point(ship: &Value, facts: Option<&Facts>, kind: Kind, label: &str, pos: [f64; 3]) -> Result<Vec<Edit>, String> {
    let label = label.trim();
    let need_label = || if label.is_empty() { Err("give the new point a name".to_string()) } else { Ok(()) };
    match kind {
        // a mount needs its gun: [`add_gun`] with the gun picked; without one the add is refused
        Kind::Gun => add_gun(ship, label, pos, "", DEFAULT_ARC_DEG),
        Kind::Engine | Kind::Wake | Kind::Flag => {
            need_label()?;
            let (key, model_kind) = match kind {
                Kind::Engine => ("engines", "EnginePortPlacement"),
                Kind::Wake => ("wakes", "WakePlacement"),
                _ => ("flags", "FlagAttachmentPoint"),
            };
            let mut entry = json!({"label": label, "pos": pos_value(pos)});
            let has_array = ship.get(key).is_some_and(Value::is_array);
            let model_nodes = facts.is_some_and(|f| f.points.iter().any(|p| p.kind == model_kind));
            if kind == Kind::Wake {
                // A wake with no `fx` gets the hull size's effect from the engine (from the model; none without a model). A wake
                // appended to a list still borrows the fx of the last entry that has one, so it looks like its neighbours.
                let list = ship.get(key).and_then(Value::as_array);
                let fx = list.and_then(|a| a.iter().rev().find_map(|w| w.get("fx").and_then(Value::as_str).filter(|f| !f.is_empty())));
                match fx {
                    Some(fx) => entry["fx"] = json!(fx),
                    None if facts.is_none() => return Err(NO_WAKE_FX.into()),
                    None => {}
                }
            }
            match (has_array, model_nodes, kind) {
                (true, _, _) => Ok(vec![Edit::set(format!("/{key}/-"), entry)]),
                (false, false, _) => Ok(vec![Edit::set(format!("/{key}"), Value::Array(vec![entry]))]),
                (false, true, _) if kind != Kind::Engine => {
                    let mut list = if kind == Kind::Flag { flags_from_model(facts) } else { wakes_from_model(facts) };
                    list.push(entry);
                    Ok(vec![Edit::set(format!("/{key}"), Value::Array(list))])
                }
                // The engine fills an entry's pos, rot and fx from the model node of the same label, so the nodes can be listed by label.
                (false, true, _) => {
                    let mut list = engines_from_model(facts);
                    list.push(entry);
                    Ok(vec![Edit::set("/engines", Value::Array(list))])
                }
            }
        }
        Kind::Crew(k) => {
            need_label()?;
            if CrewKind::of_name(label) != Some(k) {
                return Err(format!("{label} is not a Crew_{}_... node name", k.word()));
            }
            if hardpoints(ship, facts).iter().any(|h| matches!(h.kind, Kind::Crew(_)) && h.label == label) {
                return Err(format!("there is already a crew place named {label}"));
            }
            let entry = json!({"name": label, "pos": pos_value(pos)});
            Ok(vec![if ship.get("crew_nodes").is_some_and(Value::is_array) { Edit::set("/crew_nodes/-", entry) } else { Edit::set("/crew_nodes", Value::Array(vec![entry])) }])
        }
        Kind::TowTower | Kind::TowTowee => Ok(vec![tow(ship, facts, kind, pos)?]),
        Kind::Homing => Ok(vec![Edit::set("/homing", pos_value(pos))]),
        // `boarding` replaces the model's nodes: the first point added to a ship with nodes writes them with it
        Kind::Boarding => Ok(vec![if ship.get("boarding").is_some_and(Value::is_array) {
            Edit::set("/boarding/-", pos_value(pos))
        } else {
            let mut list = boarding_from_model(facts);
            list.push(pos_value(pos));
            Edit::set("/boarding", Value::Array(list))
        }]),
    }
}

#[cfg(test)]
mod tests {
    use super::super::points::fixtures::*;
    use super::*;
    use crate::edit::apply;

    /// The gun and arc picked in "A new mount gets:".
    const PICK: (&str, f64) = ("Gun_T", 45.0);

    fn run(ship: &Value, edits: &[Edit]) -> Value {
        let mut s = ship.clone();
        for e in edits {
            apply(&mut s, e).unwrap();
        }
        s
    }

    fn pick(ship: &Value, f: Option<&Facts>, kind: Kind, label: &str) -> Hardpoint {
        hardpoints(ship, f).into_iter().find(|h| h.kind == kind && h.label == label).unwrap_or_else(|| panic!("no {label}"))
    }

    /// Moves `hp` and checks that the result has the point at `to` and every other point where it was.
    fn moved_only(ship: &Value, f: Option<&Facts>, kind: Kind, label: &str, to: [f64; 3]) -> Value {
        let hp = pick(ship, f, kind, label);
        let before = hardpoints(ship, f);
        let edits = move_point(ship, f, &hp, to, PICK).unwrap();
        let after_ship = run(ship, &edits);
        let after = hardpoints(&after_ship, f);
        assert_eq!(before.len(), after.len(), "{before:?} -> {after:?}");
        for b in &before {
            // JSON entries are listed before model nodes, so a point may change place in the list: compare by kind and label.
            let a = after.iter().find(|a| a.kind == b.kind && a.label == b.label).unwrap_or_else(|| panic!("{} vanished", b.label));
            let tow_pair = matches!((b.kind, kind), (Kind::TowTower, Kind::TowTowee) | (Kind::TowTowee, Kind::TowTower));
            if b.kind == kind && b.label == label {
                assert_eq!(a.pos, to);
            } else {
                assert_eq!(a.pos, b.pos, "{label} moved {} {}{}", b.kind.title(), b.label, if tow_pair { " (tow pair)" } else { "" });
            }
        }
        after_ship
    }

    #[test]
    fn a_json_point_moves_its_pos_with_short_numbers() {
        let ship = json!({"guns": {"A/B": {"gun": "G", "arc_deg": 9, "pos": [0, 0, 0], "rot": [0, 0, 0]}},
            "engines": [{"label": "E", "pos": [1, 1, 1], "fx": "X"}], "wakes": [{"pos": [0, 0, 0], "fx": "W"}], "flags": [{"label": "Flag_Top", "pos": [0, 0, 1]}],
            "tow": {"tower": [0, -1, 0], "towee": [0, 1, 0]}, "homing": [0, 0, 0], "crew_nodes": [{"name": "Crew_Walk_P_0", "pos": [0, 0, 0]}]});
        let to = [1.5, -369.23077392578125, 2.0];
        let edits = move_point(&ship, None, &pick(&ship, None, Kind::Gun, "A/B"), to, PICK).unwrap();
        assert_eq!(edits, vec![Edit::set("/guns/A~1B/pos", json!([1.5, -369.23077, 2.0]))]);
        for (kind, label) in [
            (Kind::Engine, "E"),
            (Kind::Wake, "wake 0"),
            (Kind::Flag, "Flag_Top"),
            (Kind::TowTower, "tower"),
            (Kind::TowTowee, "towee"),
            (Kind::Homing, "homing"),
            (Kind::Crew(CrewKind::Walk), "Crew_Walk_P_0"),
        ] {
            let out = moved_only(&ship, None, kind, label, [3.0, 4.0, 5.0]);
            assert_ne!(out, ship, "{label}");
        }
        let e = move_point(&ship, None, &pick(&ship, None, Kind::Homing, "homing"), [1.0, 2.0, 3.0], PICK).unwrap();
        assert_eq!(e, vec![Edit::set("/homing", json!([1.0, 2.0, 3.0]))]);
        let e = move_point(&ship, None, &pick(&ship, None, Kind::TowTowee, "towee"), [1.0, 2.0, 3.0], PICK).unwrap();
        assert_eq!(e, vec![Edit::set("/tow/towee", json!([1.0, 2.0, 3.0]))]);
    }

    #[test]
    fn json_moves_change_only_that_value() {
        let ship = json!({"guns": {"A": {"gun": "G", "arc_deg": 9, "pos": [0, 0, 0], "rot": [0, 0, 0]}, "B": {"pos": [1, 1, 1]}}});
        let out = moved_only(&ship, None, Kind::Gun, "A", [9.0, 8.0, 7.0]);
        assert_eq!(out["guns"]["A"], json!({"gun": "G", "arc_deg": 9, "pos": [9.0, 8.0, 7.0], "rot": [0, 0, 0]}));
        assert_eq!(out["guns"]["B"], ship["guns"]["B"]);
    }

    #[test]
    fn a_model_gun_gets_a_pos_and_a_rot_and_keeps_its_facing() {
        let f = facts();
        let ship = json!({"guns": {"Gun_Mount_A": {"gun": "G", "arc_deg": 90}}});
        let out = moved_only(&ship, Some(&f), Kind::Gun, "Gun_Mount_A", [2.0, 2.0, 2.0]);
        assert_eq!(out["guns"]["Gun_Mount_A"], json!({"gun": "G", "arc_deg": 90, "pos": [2.0, 2.0, 2.0], "rot": [0.5, 0.0, 0.0]}), "the entry's gun and arc win over the picker");
        // a node no entry names gets a whole mount, its gun and arc from the picker; an existing rot is kept
        let out = moved_only(&json!({}), Some(&f), Kind::Gun, "Gun_Mount_B", [0.0, 1.0, 1.0]);
        assert_eq!(out["guns"]["Gun_Mount_B"], json!({"gun": PICK.0, "arc_deg": PICK.1, "pos": [0.0, 1.0, 1.0], "rot": [0.0, 0.0, 0.0]}));
        let kept = json!({"guns": {"Gun_Mount_A": {"gun": "G", "arc_deg": 1, "rot": [0.75, 0, 0]}}});
        let edits = move_point(&kept, Some(&f), &pick(&kept, Some(&f), Kind::Gun, "Gun_Mount_A"), [0.0; 3], PICK).unwrap();
        assert_eq!(edits.len(), 1);
        // an entry named with another case is the one completed (the engine matches mounts with the case ignored)
        let other_case = json!({"guns": {"gun_mount_a": {"gun": "G"}}});
        let hp = hardpoints(&other_case, Some(&f)).into_iter().find(|h| h.kind == Kind::Gun && h.label.eq_ignore_ascii_case("Gun_Mount_A")).unwrap();
        let out = run(&other_case, &move_point(&other_case, Some(&f), &hp, [1.0; 3], PICK).unwrap());
        assert_eq!(out["guns"].as_object().unwrap().len(), 1, "{}", out["guns"]);
        assert_eq!(out["guns"]["gun_mount_a"]["arc_deg"], json!(PICK.1));
    }

    #[test]
    fn moving_a_model_mount_without_a_gun_picked_is_refused_and_writes_nothing() {
        let f = facts();
        let hp = pick(&json!({}), Some(&f), Kind::Gun, "Gun_Mount_B");
        assert_eq!(move_point(&json!({}), Some(&f), &hp, [0.0, 1.0, 1.0], ("", 90.0)), Err(NO_GUN.to_string()));
        assert_eq!(move_point(&json!({}), Some(&f), &hp, [0.0, 1.0, 1.0], ("  ", 90.0)), Err(NO_GUN.to_string()));
        // an entry that names the gun already needs no pick
        let named = json!({"guns": {"Gun_Mount_B": {"gun": "G"}}});
        let hp = pick(&named, Some(&f), Kind::Gun, "Gun_Mount_B");
        assert!(move_point(&named, Some(&f), &hp, [0.0; 3], ("", 45.0)).is_ok());
    }

    #[test]
    fn model_homing_and_flags_become_json_and_the_others_stay_put() {
        let f = facts();
        let out = moved_only(&json!({}), Some(&f), Kind::Homing, "homing", [1.0, 1.0, 1.0]);
        assert_eq!(out["homing"], json!([1.0, 1.0, 1.0]));
        let out = moved_only(&json!({}), Some(&f), Kind::Flag, "Flag_Bottom", [0.0, 0.0, 6.0]);
        assert_eq!(out["flags"], json!([{"label": "Flag_Top", "pos": [0.0, 0.0, 9.0]}, {"label": "Flag_Bottom", "pos": [0.0, 0.0, 6.0]}]));
    }

    #[test]
    fn a_model_tow_end_writes_both_ends_and_refuses_when_the_other_is_unknown() {
        let f = facts();
        let out = moved_only(&json!({}), Some(&f), Kind::TowTower, "tower", [0.0, -8.0, 1.0]);
        assert_eq!(out["tow"], json!({"tower": [0.0, -8.0, 1.0], "towee": [0.0, 6.0, 1.0]}));
        let only_one = Facts { points: vec![super::super::points::fixtures::point("TowerPoint", "Tow_Back", [0.0, -6.0, 1.0], 0.0)], layers: vec![] };
        let hp = pick(&json!({}), Some(&only_one), Kind::TowTower, "tower");
        let err = move_point(&json!({}), Some(&only_one), &hp, [0.0; 3], PICK).unwrap_err();
        assert!(err.contains("towee"), "{err}");
    }

    #[test]
    fn model_boarding_points_of_the_same_name_are_moved_and_deleted_by_their_place() {
        let mut f = facts();
        f.points.push(point("BoardingEffectPoint", "Boarding_1", [3.0, 0.0, 1.0], 0.0));
        let out = moved_only(&json!({}), Some(&f), Kind::Boarding, "point 2", [5.0, 5.0, 5.0]);
        assert_eq!(out["boarding"], json!([[2.0, 0.0, 1.0], [5.0, 5.0, 5.0]]));
        let hp = pick(&json!({}), Some(&f), Kind::Boarding, "point 2");
        let gone = run(&json!({}), &delete_point(&json!({}), &Value::Null, Some(&f), &hp).unwrap());
        assert_eq!(gone["boarding"], json!([[2.0, 0.0, 1.0]]));
    }

    #[test]
    fn a_model_wake_and_boarding_point_move_as_the_model_list() {
        let f = facts();
        // `boarding` replaces the model's nodes: the move writes them all, this one moved, and the point keeps its label
        let out = moved_only(&json!({}), Some(&f), Kind::Boarding, "point 1", [1.0, 1.0, 1.0]);
        assert_eq!(out["boarding"], json!([[1.0, 1.0, 1.0]]));
        // the engine gives a wake without fx the hull size's effect, so the model's wakes are written as label and pos
        let out = moved_only(&json!({}), Some(&f), Kind::Wake, "Wake_1", [1.0, 1.0, 1.0]);
        assert_eq!(out["wakes"], json!([{"label": "Wake_1", "pos": [1.0, 1.0, 1.0]}]));
        let hp = pick(&json!({}), Some(&f), Kind::Wake, "Wake_1");
        assert!(move_point(&json!({}), Some(&f), &hp, [f64::NAN, 0.0, 0.0], PICK).is_err());
    }

    #[test]
    fn a_model_engine_moves_as_a_label_list_the_engine_fills_from_the_nodes() {
        let f = facts();
        let out = moved_only(&json!({}), Some(&f), Kind::Engine, "Engine_1", [2.0, 2.0, 2.0]);
        assert_eq!(out["engines"], json!([{"label": "Engine_1", "pos": [2.0, 2.0, 2.0]}]));
    }

    #[test]
    fn adding_a_gun_writes_a_complete_mount_and_refuses_duplicates() {
        let ship = json!({"guns": {"Gun_A": {"gun": "G", "arc_deg": 1, "pos": [0, 0, 0], "rot": [0, 0, 0]}}});
        let edits = add_gun(&ship, "Gun/B", [1.0, 2.0, 3.0], "G", 30.0).unwrap();
        assert_eq!(edits, vec![Edit::set("/guns/Gun~1B", json!({"gun": "G", "arc_deg": 30.0, "pos": [1.0, 2.0, 3.0], "rot": [0.0, 0.0, 0.0]}))]);
        let out = run(&ship, &edits);
        assert_eq!(pick(&out, None, Kind::Gun, "Gun/B").pos, [1.0, 2.0, 3.0]);
        assert!(add_gun(&ship, "gun_a", [0.0; 3], "G", 30.0).is_err());
        assert!(add_gun(&ship, "  ", [0.0; 3], "G", 30.0).is_err());
        assert!(add_gun(&ship, "C", [0.0; 3], "G", f64::NAN).is_err());
    }

    #[test]
    fn adding_a_gun_without_a_gun_is_refused() {
        let ship = json!({});
        assert_eq!(add_gun(&ship, "Mount_1", [0.0; 3], "", 90.0), Err(NO_GUN.to_string()));
        assert_eq!(add_gun(&ship, "Mount_1", [0.0; 3], "  ", 90.0), Err(NO_GUN.to_string()));
        assert_eq!(add_point(&ship, None, Kind::Gun, "Mount_1", [0.0; 3]), Err(NO_GUN.to_string()), "add_point has no gun to give");
        assert_eq!(add_refusal(&ship, None, Kind::Gun, ""), Some(NO_GUN.to_string()), "Add gun is off before a gun is picked");
        assert_eq!(add_refusal(&ship, None, Kind::Gun, "Gun_T"), None);
        let probe = json!({"guns": {"Probe": {"gun": "Gun_T", "arc_deg": 90}}});
        assert_eq!(add_refusal(&probe, None, Kind::Gun, "Gun_T"), None, "a mount named like the probe does not block Add gun");
    }

    #[test]
    fn adding_to_arrays_follows_the_replace_rule() {
        let f = facts();
        // array present: append
        let ship = json!({"engines": [{"label": "E", "pos": [0, 0, 0], "fx": "X"}]});
        let out = run(&ship, &add_point(&ship, Some(&f), Kind::Engine, "E2", [1.0, 1.0, 1.0]).unwrap());
        assert_eq!(out["engines"][1], json!({"label": "E2", "pos": [1.0, 1.0, 1.0]}));
        assert_eq!(out["engines"][0], ship["engines"][0]);
        // no array and model nodes: engines list the nodes by label (the engine fills the rest from the node of that name), wakes
        // and flags restate the nodes
        let out = run(&json!({}), &add_point(&json!({}), Some(&f), Kind::Engine, "E2", [1.0, 1.0, 1.0]).unwrap());
        assert_eq!(out["engines"], json!([{"label": "Engine_1"}, {"label": "E2", "pos": [1.0, 1.0, 1.0]}]));
        let out = run(&json!({}), &add_point(&json!({}), Some(&f), Kind::Wake, "W2", [0.0; 3]).unwrap());
        assert_eq!(out["wakes"].as_array().unwrap().last(), Some(&json!({"label": "W2", "pos": [0.0, 0.0, 0.0]})));
        let out = run(&json!({}), &add_point(&json!({}), Some(&f), Kind::Flag, "Flag_Mid", [0.0, 0.0, 8.0]).unwrap());
        assert_eq!(out["flags"].as_array().unwrap().len(), 3);
        // no array and no model nodes: a new array of one, except for wakes (no fx to give)
        let out = run(&json!({}), &add_point(&json!({}), None, Kind::Engine, "E", [0.0; 3]).unwrap());
        assert_eq!(out["engines"], json!([{"label": "E", "pos": [0.0, 0.0, 0.0]}]));
        assert!(add_point(&json!({}), None, Kind::Wake, "W", [0.0; 3]).is_err());
    }

    #[test]
    fn a_refusal_is_known_before_the_click() {
        let f = facts();
        let ship = json!({});
        assert_eq!(add_refusal(&ship, Some(&f), Kind::Wake, ""), None, "the engine fills a model ship's wake fx");
        assert_eq!(add_refusal(&ship, Some(&f), Kind::Engine, ""), None);
        assert_eq!(add_refusal(&ship, Some(&f), Kind::Gun, "G"), None);
        assert!(add_refusal(&ship, None, Kind::Wake, "").is_some_and(|m| m.contains("fx")), "no list, no model nodes: no fx to give");
        assert_eq!(add_refusal(&json!({"wakes": [{"pos": [0, 0, 0], "fx": "W"}]}), Some(&f), Kind::Wake, ""), None, "an array with an fx to copy: append");
        assert!(add_refusal(&json!({"wakes": []}), None, Kind::Wake, "").is_some_and(|m| m.contains("fx")), "no model and no fx to copy");
        assert!(add_refusal(&ship, None, Kind::TowTower, "").is_some(), "a tow end needs the other end");
        assert_eq!(add_refusal(&ship, None, Kind::Crew(CrewKind::Walk), ""), None, "a crew place is probed under the name it gets");
    }

    #[test]
    fn a_free_name_follows_the_ships_naming_and_is_never_taken() {
        let names = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(next_free(&[], "Mount_"), "Mount_1");
        assert_eq!(next_free(&names(&["Gun_Port_1", "Gun_Port_2", "Bow"]), "Mount_"), "Gun_Port_3");
        assert_eq!(next_free(&names(&["M01", "M02"]), "Mount_"), "M03", "zero padding is kept");
        assert_eq!(next_free(&names(&["A1", "B1", "B4"]), "Mount_"), "B5", "the stem most names share");
        assert_eq!(next_free(&names(&["Bow", "Stern"]), "Mount_"), "Mount_1", "no numbers to follow");
        assert_eq!(next_free(&names(&["Mount_1", "mount_2"]), "Mount_"), "Mount_3");
        // guns: free among the entries and the model's mount nodes
        let f = facts();
        assert_eq!(free_name(&json!({}), None, Kind::Gun), "Mount_1");
        assert_eq!(free_name(&json!({"guns": {"Front": {"gun": "G"}}}), Some(&f), Kind::Gun), "Mount_1", "Gun_Mount_A and _B have no number");
        assert_eq!(free_name(&json!({"guns": {"G1": {"pos": [0, 0, 0]}, "G2": {"pos": [0, 0, 0]}}}), None, Kind::Gun), "G3");
        assert_eq!(free_name(&json!({}), Some(&f), Kind::Engine), "Engine_2");
        assert_eq!(free_name(&json!({"wakes": [{"pos": [0, 0, 0], "fx": "W"}]}), None, Kind::Wake), "Wake_1", "a made-up label is no pattern");
        assert_eq!(free_name(&json!({}), Some(&f), Kind::Homing), "");
        assert_eq!(free_name(&json!({}), Some(&f), Kind::Boarding), "point 2", "the label the point added gets");
        // crew places: Crew_<Kind>_ and the suffix numbering of that kind
        let crew = json!({"crew_nodes": [{"name": "Crew_Walk_P_0", "pos": [0, 0, 0]}, {"name": "Crew_Gun_A", "pos": [0, 0, 0]}]});
        assert_eq!(free_name(&crew, None, Kind::Crew(CrewKind::Walk)), "Crew_Walk_P_1");
        assert_eq!(free_name(&crew, None, Kind::Crew(CrewKind::Gun)), "Crew_Gun_1");
        assert_eq!(CrewKind::of_name(&free_name(&crew, None, Kind::Crew(CrewKind::Post))), Some(CrewKind::Post));
        // the name works for add_gun
        let ship = json!({"guns": {"Mount_1": {"pos": [0, 0, 0]}}});
        let name = free_name(&ship, None, Kind::Gun);
        assert!(add_gun(&ship, &name, [0.0; 3], "G", 90.0).is_ok(), "{name}");
    }

    #[test]
    fn a_rename_is_one_edit_that_keeps_the_order_and_refuses_a_taken_or_empty_name() {
        let f = facts();
        let ship = json!({"guns": {"A": {"gun": "G", "pos": [0, 0, 0]}, "B": {"gun": "G", "pos": [1, 0, 0]}, "C": {"pos": [2, 0, 0]}}});
        let b = pick(&ship, Some(&f), Kind::Gun, "B");
        let edits = rename_point(&ship, &Value::Null, Some(&f), &b, " Bow ").unwrap();
        assert_eq!(edits.len(), 1, "one edit, one undo step");
        let out = run(&ship, &edits);
        assert_eq!(out["guns"].as_object().unwrap().keys().collect::<Vec<_>>(), ["A", "Bow", "C"], "the mount keeps its place");
        assert_eq!(out["guns"]["Bow"], ship["guns"]["B"]);
        assert!(rename_point(&ship, &Value::Null, Some(&f), &b, "c").unwrap_err().contains("taken"), "case ignored, as the engine matches");
        assert!(rename_point(&ship, &Value::Null, Some(&f), &b, "gun_mount_a").unwrap_err().contains("taken"), "a model mount point's name is taken");
        assert!(rename_point(&ship, &Value::Null, Some(&f), &b, "  ").is_err());
        assert_eq!(rename_point(&ship, &Value::Null, Some(&f), &b, "B").unwrap(), vec![], "the same name: nothing to do");
        assert_eq!(run(&ship, &rename_point(&ship, &Value::Null, Some(&f), &b, "b").unwrap())["guns"].as_object().unwrap().keys().nth(1).unwrap(), "b", "case only");
        // engines, flags and crew places rename their label or name
        let ship = json!({"engines": [{"label": "E1", "pos": [0, 0, 0]}], "crew_nodes": [{"name": "Crew_Walk_P_0", "pos": [0, 0, 0]}]});
        let e = pick(&ship, None, Kind::Engine, "E1");
        assert_eq!(rename_point(&ship, &Value::Null, None, &e, "Port").unwrap(), vec![Edit::set("/engines/0/label", json!("Port"))]);
        let c = pick(&ship, None, Kind::Crew(CrewKind::Walk), "Crew_Walk_P_0");
        assert_eq!(rename_point(&ship, &Value::Null, None, &c, "Crew_Walk_Deck_1").unwrap(), vec![Edit::set("/crew_nodes/0/name", json!("Crew_Walk_Deck_1"))]);
        assert!(rename_point(&ship, &Value::Null, None, &c, "Crew_Gun_1").is_err(), "a crew place keeps its kind");
    }

    #[test]
    fn a_mount_of_the_models_point_or_of_the_parent_keeps_its_name() {
        let f = facts();
        let ship = json!({"guns": {"Gun_Mount_A": {"gun": "G", "pos": [0, 0, 0], "rot": [0, 0, 0]}, "Mine": {"pos": [0, 0, 0]}}});
        let node = pick(&ship, Some(&f), Kind::Gun, "Gun_Mount_A");
        assert!(name_lock(&Value::Null, Some(&f), &node).is_some_and(|w| w.contains("detach")), "a JSON entry named after a model point");
        let model_only = pick(&ship, Some(&f), Kind::Gun, "Gun_Mount_B");
        assert!(name_lock(&Value::Null, Some(&f), &model_only).is_some_and(|w| w.contains("model's own point")));
        let mine = pick(&ship, Some(&f), Kind::Gun, "Mine");
        assert_eq!(name_lock(&Value::Null, Some(&f), &mine), None);
        let base = json!({"guns": {"Mine": {"gun": "G"}}});
        assert!(name_lock(&base, Some(&f), &mine).is_some_and(|w| w.contains("cannot take a mount away")), "the parent has it");
        assert!(rename_point(&ship, &base, Some(&f), &mine, "Other").is_err());
        for (k, l) in [(Kind::Homing, "homing"), (Kind::Boarding, "point 1")] {
            assert!(name_lock(&Value::Null, Some(&f), &pick(&json!({}), Some(&f), k, l)).is_some());
        }
    }

    #[test]
    fn delete_is_one_edit_and_refuses_what_the_ships_file_cannot_take_away() {
        let f = facts();
        let ship = json!({"guns": {"A": {"pos": [0, 0, 0]}, "B": {"pos": [1, 0, 0]}}, "homing": [0, 0, 1], "crew_nodes": [{"name": "Crew_Walk_P_0", "pos": [0, 0, 0]}]});
        let a = pick(&ship, Some(&f), Kind::Gun, "A");
        let edits = delete_point(&ship, &Value::Null, Some(&f), &a).unwrap();
        assert_eq!(edits.len(), 1);
        assert_eq!(run(&ship, &edits)["guns"], json!({"B": {"pos": [1, 0, 0]}}));
        assert!(delete_point(&ship, &json!({"guns": {"A": {}}}), Some(&f), &a).is_err(), "the parent's mount");
        let node = pick(&ship, Some(&f), Kind::Gun, "Gun_Mount_A");
        assert!(delete_point(&ship, &Value::Null, Some(&f), &node).unwrap_err().contains("model"), "the model's own mount point");
        let h = pick(&ship, Some(&f), Kind::Homing, "homing");
        assert!(run(&ship, &delete_point(&ship, &Value::Null, Some(&f), &h).unwrap()).get("homing").is_none());
        let c = pick(&ship, Some(&f), Kind::Crew(CrewKind::Walk), "Crew_Walk_P_0");
        assert_eq!(run(&ship, &delete_point(&ship, &Value::Null, Some(&f), &c).unwrap())["crew_nodes"], json!([]));
        // a model engine or wake is left out of the list written from the model
        let e = pick(&json!({}), Some(&f), Kind::Engine, "Engine_1");
        assert_eq!(delete_point(&json!({}), &Value::Null, Some(&f), &e).unwrap(), vec![Edit::set("/engines", json!([]))]);
        let w = pick(&json!({}), Some(&f), Kind::Wake, "Wake_1");
        assert_eq!(delete_point(&json!({}), &Value::Null, Some(&f), &w).unwrap(), vec![Edit::set("/wakes", json!([]))]);
        let fl = pick(&json!({}), Some(&f), Kind::Flag, "Flag_Top");
        assert_eq!(run(&json!({}), &delete_point(&json!({}), &Value::Null, Some(&f), &fl).unwrap())["flags"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn the_heading_is_degrees_on_screen_and_radians_in_rot() {
        let ship = json!({"guns": {"A": {"pos": [0, 0, 0], "rot": [0, 0.25, 0]}}});
        let a = pick(&ship, None, Kind::Gun, "A");
        let out = run(&ship, &set_heading(&ship, &a, 90.0, PICK).unwrap());
        let rot = out["guns"]["A"]["rot"].as_array().unwrap();
        assert!((rot[0].as_f64().unwrap() - std::f64::consts::FRAC_PI_2).abs() < 1e-5 && rot[1] == 0.25, "{rot:?}");
        assert_eq!(set_gun("A/B", "G"), Edit::set("/guns/A~1B/gun", json!("G")));
    }

    #[test]
    fn adding_crew_nodes_checks_the_name_grammar() {
        assert_eq!(crew_name(CrewKind::Walk, " P_0 ").unwrap(), "Crew_Walk_P_0");
        assert!(crew_name(CrewKind::Walk, "").is_err());
        let ship = json!({});
        let edits = add_point(&ship, None, Kind::Crew(CrewKind::Gun), "Crew_Gun_A", [1.0, 0.0, 2.0]).unwrap();
        let out = run(&ship, &edits);
        assert_eq!(out["crew_nodes"], json!([{"name": "Crew_Gun_A", "pos": [1.0, 0.0, 2.0]}]));
        let edits = add_point(&out, None, Kind::Crew(CrewKind::Gun), "Crew_Gun_B", [1.0, 0.0, 2.0]).unwrap();
        assert_eq!(run(&out, &edits)["crew_nodes"].as_array().unwrap().len(), 2);
        assert!(add_point(&out, None, Kind::Crew(CrewKind::Gun), "Crew_Gun_A", [0.0; 3]).is_err(), "duplicate");
        assert!(add_point(&out, None, Kind::Crew(CrewKind::Walk), "Crew_Gun_Z", [0.0; 3]).is_err(), "kind mismatch");
        assert!(add_point(&out, None, Kind::Crew(CrewKind::Walk), "Walk_A", [0.0; 3]).is_err());
    }

    #[test]
    fn adding_tow_ends_and_homing_and_boarding() {
        let f = facts();
        let out = run(&json!({}), &add_point(&json!({}), Some(&f), Kind::TowTowee, "", [0.0, 7.0, 1.0]).unwrap());
        assert_eq!(out["tow"], json!({"tower": [0.0, -6.0, 1.0], "towee": [0.0, 7.0, 1.0]}));
        assert!(add_point(&json!({}), None, Kind::TowTower, "", [0.0; 3]).is_err());
        let out = run(&json!({}), &add_point(&json!({}), None, Kind::Homing, "", [1.0, 2.0, 3.0]).unwrap());
        assert_eq!(out["homing"], json!([1.0, 2.0, 3.0]));
        // the ship's `boarding` list (ship frame, game axes): the first point written with the model's nodes, then appended
        let out = run(&json!({}), &add_point(&json!({}), Some(&f), Kind::Boarding, "", [0.0, 3.0, 1.0]).unwrap());
        assert_eq!(out["boarding"], json!([[2.0, 0.0, 1.0], [0.0, 3.0, 1.0]]));
        let out = run(&out, &add_point(&out, Some(&f), Kind::Boarding, "", [1.0, 1.0, 1.0]).unwrap());
        assert_eq!(out["boarding"].as_array().unwrap().len(), 3);
        let hp = pick(&out, Some(&f), Kind::Boarding, "point 2");
        assert_eq!((hp.pos, &hp.source), ([0.0, 3.0, 1.0], &Source::Json("/boarding/1".into())));
        let moved = moved_only(&out, Some(&f), Kind::Boarding, "point 2", [5.0, 5.0, 5.0]);
        assert_eq!(moved["boarding"][1], json!([5.0, 5.0, 5.0]));
        let gone = run(&out, &delete_point(&out, &Value::Null, Some(&f), &hp).unwrap());
        assert_eq!(gone["boarding"], json!([[2.0, 0.0, 1.0], [1.0, 1.0, 1.0]]));
        // a model point is deleted by writing the model's list without it
        let node = pick(&json!({}), Some(&f), Kind::Boarding, "point 1");
        assert_eq!(delete_point(&json!({}), &Value::Null, Some(&f), &node).unwrap(), vec![Edit::set("/boarding", json!([]))]);
        assert_eq!(add_refusal(&json!({}), None, Kind::Boarding, ""), None);
    }

    #[test]
    fn a_wake_added_to_a_list_copies_the_last_fx_and_without_a_model_is_refused_without_one() {
        let ship = json!({"wakes": [{"pos": [0, 0, 0], "fx": "Wake_A"}, {"pos": [1, 0, 0]}, {"pos": [2, 0, 0], "fx": "Wake_B"}, {"pos": [3, 0, 0]}]});
        let edits = add_point(&ship, None, Kind::Wake, "W", [4.0, 5.0, 6.0]).unwrap();
        assert_eq!(edits, vec![Edit::set("/wakes/-", json!({"label": "W", "pos": [4.0, 5.0, 6.0], "fx": "Wake_B"}))]);
        assert_eq!(run(&ship, &edits)["wakes"][4]["fx"], "Wake_B");
        for list in [json!([]), json!([{"pos": [0, 0, 0]}]), json!([{"pos": [0, 0, 0], "fx": ""}])] {
            let ship = json!({"wakes": list});
            let err = add_point(&ship, None, Kind::Wake, "W", [0.0; 3]).unwrap_err();
            assert!(err.contains("fx"), "{err}");
            assert_eq!(add_refusal(&ship, None, Kind::Wake, ""), Some(err));
        }
        // with a model the engine gives the hull size's effect: no fx needed
        let f = facts();
        assert_eq!(add_refusal(&json!({"wakes": []}), Some(&f), Kind::Wake, ""), None);
        // engines are unchanged: no fx is invented
        let e = add_point(&json!({"engines": [{"label": "E", "pos": [0, 0, 0], "fx": "X"}]}), None, Kind::Engine, "E2", [0.0; 3]).unwrap();
        assert_eq!(e, vec![Edit::set("/engines/-", json!({"label": "E2", "pos": [0.0, 0.0, 0.0]}))]);
    }

    /// The engine's own `check_mod` on a synthetic mod over a synthetic base (no game content: a ship with no model and no sections).
    /// Returns the error findings as `file: path: message`.
    fn engine_errors(ship: &Value) -> Vec<String> {
        engine_errors_with(ship, &json!({}))
    }

    /// [`engine_errors`] with `guns` as the base's guns table.
    fn engine_errors_with(ship: &Value, guns: &Value) -> Vec<String> {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static N: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!("openprocyon-editor-wake-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&root);
        let (base, mod_dir) = (root.join("base"), root.join("mod"));
        let put = |dir: &std::path::Path, rel: &str, v: &Value| {
            let p = dir.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, v.to_string()).unwrap();
        };
        for rel in ["data/weapons/bullets.json", "ships/Ship_T/geometry.json"] {
            put(&base, rel, &json!({}));
        }
        put(&base, "data/weapons/guns.json", guns);
        put(&mod_dir, "mod.json", &json!({"id": "wake_test"}));
        put(&mod_dir, "ships/Ship_T/ship.json", ship);
        let found = openprocyon::authoring::check_mod(&mod_dir, Some(&base));
        let _ = std::fs::remove_dir_all(&root);
        found.into_iter().filter(|f| f.level == openprocyon::authoring::Level::Error).map(|f| format!("{}: {}: {}", f.file, f.path, f.message)).collect()
    }

    #[test]
    fn a_mount_placed_with_a_gun_chosen_is_complete_and_the_engine_finds_nothing_missing() {
        assert_eq!(default_arc(&json!({})), DEFAULT_ARC_DEG);
        assert_eq!(default_arc(&json!({"guns": {"A": {"arc_deg": 30}, "B": {"arc_deg": 120}, "C": {}}})), 120.0, "the last mount with an arc");
        let ship = json!({"race": "Navy", "core_hp": 10, "points": 5,
            "physics": {"Mass": 1, "MaxThrust": 1, "MaxSpeed": 1, "RotationalFriction": 1, "MaxAngularAcceleration": 1}});
        let edits = add_gun(&ship, "Mount_1", [1.0, 2.0, 3.0], "Gun_T", 45.0).unwrap();
        let out = run(&ship, &edits);
        assert_eq!(out["guns"]["Mount_1"], json!({"gun": "Gun_T", "arc_deg": 45.0, "pos": [1.0, 2.0, 3.0], "rot": [0.0, 0.0, 0.0]}));
        let guns = json!({"Gun_T": {"Mount Type": "Medium Mount"}});
        let errs = engine_errors_with(&out, &guns);
        assert_eq!(errs, Vec::<String>::new(), "the engine finds no error in the ship with the added mount");
        // a second mount added through the view's action (the free name, the default arc) is complete too
        let name = free_name(&out, None, Kind::Gun);
        let two = run(&out, &add_gun(&out, &name, [0.0; 3], "Gun_T", default_arc(&out)).unwrap());
        assert_eq!(engine_errors_with(&two, &guns), Vec::<String>::new(), "{}", two["guns"]);
        // what the old action wrote without a gun picked: the engine refuses it, and the action now refuses to write it
        let mut bare = out.clone();
        bare["guns"]["Mount_1"].as_object_mut().unwrap().remove("gun");
        assert!(engine_errors_with(&bare, &guns).iter().any(|e| e.contains("gun")), "{:?}", engine_errors_with(&bare, &guns));
        assert!(add_point(&ship, None, Kind::Gun, "Mount_1", [0.0; 3]).is_err());
        // moving a mount only the model has writes a whole mount too, with the picked gun and arc
        let f = facts();
        let hp = pick(&ship, Some(&f), Kind::Gun, "Gun_Mount_B");
        let moved = run(&ship, &move_point(&ship, Some(&f), &hp, [0.0, 1.0, 1.0], PICK).unwrap());
        assert_eq!(engine_errors_with(&moved, &guns), Vec::<String>::new(), "{}", moved["guns"]);
        // what the move wrote before (pos and rot only): the engine refuses it; without a gun picked the move writes nothing
        let mut half = moved.clone();
        half["guns"]["Gun_Mount_B"] = json!({"pos": [0.0, 1.0, 1.0], "rot": [0.0, 0.0, 0.0]});
        assert!(!engine_errors_with(&half, &guns).is_empty());
        assert_eq!(move_point(&ship, Some(&f), &hp, [0.0, 1.0, 1.0], ("", 45.0)), Err(NO_GUN.to_string()));
    }

    #[test]
    fn turning_a_mount_only_the_model_has_writes_a_whole_mount_or_nothing() {
        let ship = json!({"race": "Navy", "core_hp": 10, "points": 5,
            "physics": {"Mass": 1, "MaxThrust": 1, "MaxSpeed": 1, "RotationalFriction": 1, "MaxAngularAcceleration": 1}});
        let guns = json!({"Gun_T": {"Mount Type": "Medium Mount"}});
        let f = facts();
        let hp = pick(&ship, Some(&f), Kind::Gun, "Gun_Mount_B");
        let turned = run(&ship, &set_heading(&ship, &hp, 90.0, PICK).unwrap());
        let m = &turned["guns"]["Gun_Mount_B"];
        assert_eq!((&m["gun"], &m["arc_deg"], &m["pos"]), (&json!(PICK.0), &json!(PICK.1), &pos_value(hp.pos)), "{m}");
        assert!((m["rot"][0].as_f64().unwrap() - std::f64::consts::FRAC_PI_2).abs() < 1e-5, "{m}");
        assert_eq!(engine_errors_with(&turned, &guns), Vec::<String>::new(), "{}", turned["guns"]);
        // without a gun picked the turn is refused and writes nothing
        assert_eq!(set_heading(&ship, &hp, 90.0, ("", 45.0)), Err(NO_GUN.to_string()));
        // an entry named with another case is the one completed, and what it gives wins over the picker
        let other_case = json!({"guns": {"gun_mount_b": {"gun": "G", "arc_deg": 10}}});
        let hp = hardpoints(&other_case, Some(&f)).into_iter().find(|h| h.kind == Kind::Gun && h.label.eq_ignore_ascii_case("Gun_Mount_B")).unwrap();
        let out = run(&other_case, &set_heading(&other_case, &hp, 0.0, ("", 45.0)).unwrap());
        assert_eq!(out["guns"].as_object().unwrap().len(), 1, "{}", out["guns"]);
        assert_eq!(out["guns"]["gun_mount_b"], json!({"gun": "G", "arc_deg": 10, "pos": pos_value(hp.pos), "rot": [0.0, 0.0, 0.0]}));
    }

    #[test]
    fn the_engine_loads_a_ship_with_the_added_wake_and_one_without_fx() {
        let ship_with = |wakes: Value| {
            json!({"race": "Navy", "core_hp": 10, "points": 5, "wakes": wakes,
                "physics": {"Mass": 1, "MaxThrust": 1, "MaxSpeed": 1, "RotationalFriction": 1, "MaxAngularAcceleration": 1}})
        };
        let ship = ship_with(json!([{"pos": [0, 0, 0], "fx": "Wake_A"}]));
        assert_eq!(engine_errors(&ship), Vec::<String>::new());
        let added = run(&ship, &add_point(&ship, None, Kind::Wake, "W", [1.0, 2.0, 3.0]).unwrap());
        assert_eq!(engine_errors(&added), Vec::<String>::new(), "the added wake loads: {}", added["wakes"]);
        // an entry with no fx loads too (the engine gives it the hull size's effect, none on a ship with no model)
        let mut bare = added.clone();
        bare["wakes"][1].as_object_mut().unwrap().remove("fx");
        assert_eq!(engine_errors(&bare), Vec::<String>::new());
    }
}
