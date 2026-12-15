//! The guns of the 3D ship view: each mount's gun drawn from its own models, and the mounts whose gun is fixed (part of the ship).
//!
//! A mount (`ship.json` `guns.<label>`) names a gun of `data/weapons/guns.json`; the gun's `visual` names the GLB of its turning base
//! and of its pitching barrel, looked up by file name under `models/` as the engine does (`data::model`). The engine builds the turret
//! at the mount (`combat::spawn_gun`): the base at the mount's place and turn, the barrel under a node at `pivot` with its mesh at
//! minus `pivot`, so at rest (no pitch) both meshes sit at the mount's transform. That is what is drawn here.
//!
//! A gun whose `Mount Type` is a `Non-Selectable ...` mount is part of the ship: the Arms screen leaves it out and it cannot be swapped.
//! The editor lists those mounts apart, read-only, and their points can be picked but not dragged until the user asks. What a gun's
//! entry means on the Arms screen is the engine's `authoring::gun_mount`; nothing of it is restated here.
//!
//! The mount's rotation is the engine's `authoring::mount_rotation` ([`super::coords`]). PROVISIONAL: the guns are drawn with the
//! material's base colour only (no textures), as the 3D map view draws scenery.

use super::coords::{mount_rotation, to_bevy};
use super::points::{Hardpoint, Kind};
use bevy::prelude::*;
use openprocyon::authoring::{GunMount, gun_mount};
use serde_json::Value;

/// The `ship.json` entry of mount `label` (the engine matches a mount to its model node with the case ignored).
fn mount<'a>(ship: &'a Value, label: &str) -> Option<&'a Value> {
    let guns = ship.get("guns")?.as_object()?;
    guns.get(label).or_else(|| guns.iter().find(|(k, _)| k.eq_ignore_ascii_case(label)).map(|(_, v)| v))
}

/// The gun mount `label` names (`guns.<label>.gun`).
pub fn mount_gun<'a>(ship: &'a Value, label: &str) -> Option<&'a str> {
    mount(ship, label)?.get("gun")?.as_str()
}

/// The engine's [`GunMount`] of `gun` in the guns table; `None` when the table has no such gun.
pub fn mount_of(guns: &Value, gun: &str) -> Option<GunMount> {
    guns.get(gun).map(gun_mount)
}

/// The `Mount Type` of `gun` in the guns table, as the loader keeps it (whitespace normalised).
pub fn mount_type(guns: &Value, gun: &str) -> Option<String> {
    mount_of(guns, gun)?.mount_type
}

/// Whether `gun` is part of the ship: its `Mount Type` is a fixed (`Non-Selectable ...`) mount (`authoring::is_fixed_mount`).
pub fn is_fixed_gun(guns: &Value, gun: &str) -> bool {
    mount_type(guns, gun).is_some_and(|t| openprocyon::authoring::is_fixed_mount(&t))
}

/// Whether mount `label` of the ship carries a fixed gun.
pub fn is_fixed_mount(ship: &Value, guns: &Value, label: &str) -> bool {
    mount_gun(ship, label).is_some_and(|g| is_fixed_gun(guns, g))
}

/// The mounts with a fixed gun, as `(label, gun)` in the order of `ship.json`.
pub fn fixed_mounts(ship: &Value, guns: &Value) -> Vec<(String, String)> {
    let entries = ship.get("guns").and_then(Value::as_object).into_iter().flatten();
    entries.filter_map(|(label, m)| Some((label.clone(), m.get("gun")?.as_str()?.to_string()))).filter(|(_, g)| is_fixed_gun(guns, g)).collect()
}

/// The JSON pointers of the fixed mounts' entries (`/guns/<label>`), for a form that leaves them out.
pub fn fixed_pointers(ship: &Value, guns: &Value) -> Vec<String> {
    fixed_mounts(ship, guns).into_iter().map(|(label, _)| crate::edit::pointer(&["guns", &label])).collect()
}

/// What the hover text of the swap line says: where the list comes from, not the rule itself (that is the engine's).
pub const SWAP_HOVER: &str = "The guns the skirmish Arms screen offers in place of this one on a ship of this race (guns with the same bank are swapped together), as the engine's authoring::swap_candidates answers from your mod's guns table. The campaign's Arms screen offers only those with a Victory Point Cost, and of those only the ones the run has unlocked.";

/// What the Arms screen lets a player do with mount's gun `gun`, in plain words: `(mount type line, swap line)`, from the engine's
/// [`GunMount`] (its `class` in brackets when it has one: Heavy, Medium, Light, Fixed) and `candidates`, what the engine's
/// `authoring::swap_candidates` offers in its place on the ship ([`super::ShipView::swap_candidates`]). `None` when the table has no
/// such gun.
pub fn swap_lines(guns: &Value, gun: &str, candidates: &[String]) -> Option<(String, String)> {
    let m = mount_of(guns, gun)?;
    let class = if m.class.is_empty() { String::new() } else { format!(" ({})", m.class) };
    let kind = m.mount_type.as_deref().map_or_else(|| "Mount type: none given".to_string(), |t| format!("Mount type: {t}{class}"));
    let others: Vec<&str> = candidates.iter().map(String::as_str).filter(|g| *g != gun).collect();
    let swap = match () {
        _ if m.point_defense => "Point defence: it fires by itself and has no bank on the Arms screen, so it cannot be swapped.".to_string(),
        _ if !m.swappable => "Fixed: cannot be swapped on the Arms screen.".to_string(),
        // the engine lists the stock gun itself whenever it can be swapped: none at all means its entry does not load
        _ if candidates.is_empty() => "The game cannot read this gun's entry (see the problems list), so the Arms screen cannot offer it.".to_string(),
        _ if others.is_empty() => "The Arms screen offers no other gun in its place.".to_string(),
        _ => format!("The Arms screen offers in its place: {}.", others.join(", ")),
    };
    Some((kind, swap))
}

/// One gun of the picker: its name, its `Mount Type` (normalised; empty when it has none) and how it stands against your game's table.
#[derive(Clone, Debug, PartialEq)]
pub struct GunChoice {
    pub name: String,
    pub mount_type: String,
    /// "added" (only the mod has it), "changed" (the mod changes your game's gun) or "" (your game's, unchanged).
    pub tag: &'static str,
}

/// The guns a mount can name (the merged table, your game's and the mod's), grouped by mount type (in the order the types first
/// appear) and in table order within a group; `filter` keeps the names or mount types that contain it (case ignored).
pub fn gun_choices(guns: &Value, base: &Value, filter: &str) -> Vec<GunChoice> {
    let needle = filter.trim().to_lowercase();
    let mut out: Vec<GunChoice> = guns
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(k, _)| !k.starts_with('$'))
        .map(|(name, g)| {
            let tag = match base.get(name) {
                _ if base.is_null() => "",
                None => "added",
                Some(b) if b != g => "changed",
                Some(_) => "",
            };
            GunChoice { name: name.clone(), mount_type: mount_type(guns, name).unwrap_or_default(), tag }
        })
        .filter(|c| needle.is_empty() || c.name.to_lowercase().contains(&needle) || c.mount_type.to_lowercase().contains(&needle))
        .collect();
    let order: Vec<String> = out.iter().fold(vec![], |mut seen, c| {
        if !seen.contains(&c.mount_type) {
            seen.push(c.mount_type.clone());
        }
        seen
    });
    out.sort_by_key(|c| order.iter().position(|t| *t == c.mount_type));
    out
}

/// The name [`crate::map::view3d::Models`] looks a model up by: the file name without `.glb`.
pub fn model_name(file: &str) -> &str {
    file.strip_suffix(".glb").unwrap_or(file)
}

/// One model of a gun to draw: which model, where, and the mount it belongs to.
#[derive(Clone, Debug, PartialEq)]
pub struct GunPart {
    pub label: String,
    /// The model's name for [`crate::map::view3d::Models`] (the `visual` file name without `.glb`).
    pub model: String,
    /// The mount's transform in the ship's frame, Bevy axes.
    pub tf: Transform,
    pub fixed: bool,
}

/// The models of every gun mount in `points` (all of them, the fixed ones too: they are part of the ship's look): the base and the
/// barrel of the gun the mount names, at the mount's place and turn. A mount with no gun, a gun the table does not have, or a gun
/// with no models (a gun below deck) gives nothing.
pub fn gun_parts(points: &[Hardpoint], ship: &Value, guns: &Value) -> Vec<GunPart> {
    let mut out = vec![];
    for h in points.iter().filter(|h| h.kind == Kind::Gun) {
        let Some(gun) = mount_gun(ship, &h.label) else { continue };
        let Some(visual) = guns.get(gun).and_then(|g| g.get("visual")) else { continue };
        let tf = Transform { translation: to_bevy(h.pos), rotation: mount_rotation(h.rot.unwrap_or_default()), ..default() };
        let fixed = is_fixed_gun(guns, gun);
        for key in ["base", "barrel"] {
            if let Some(file) = visual.get(key).and_then(Value::as_str).filter(|f| !f.is_empty()) {
                out.push(GunPart { label: h.label.clone(), model: model_name(file).to_string(), tf, fixed });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ship_view::points::Source;
    use serde_json::json;

    fn guns() -> Value {
        json!({
            "Gun_Cannon": {"Mount Type": "Medium  Mount", "visual": {"base": "gun_cannon_base.glb", "barrel": "gun_cannon_barrel.glb", "pivot": [0, 0, 1], "muzzles": []}},
            "Gun_Ram": {"Mount Type": "Non-Selectable   Special Mount", "visual": {"base": "gun_ram.glb", "barrel": null, "pivot": [0, 0, 0], "muzzles": []}},
            "Gun_Hidden": {"Mount Type": "Non-Selectable Special Mount", "visual": {"pivot": [0, 0, 0], "muzzles": []}}
        })
    }

    fn ship() -> Value {
        json!({"guns": {
            "Front": {"gun": "Gun_Cannon", "arc_deg": 90, "pos": [1, 2, 3], "rot": [0, 0, 0]},
            "Ram": {"gun": "Gun_Ram"},
            "Below": {"gun": "Gun_Hidden", "pos": [0, 0, 0]},
            "Empty": {"pos": [0, 0, 0]}
        }})
    }

    fn point(label: &str, pos: [f64; 3]) -> Hardpoint {
        Hardpoint { kind: Kind::Gun, label: label.into(), pos, rot: Some([0.0; 3]), arc_deg: None, source: Source::Json(format!("/guns/{label}")) }
    }

    #[test]
    fn a_non_selectable_mount_type_is_a_fixed_gun_whatever_its_spacing() {
        let (s, g) = (ship(), guns());
        assert_eq!(mount_type(&g, "Gun_Ram").as_deref(), Some("Non-Selectable Special Mount"));
        assert!(is_fixed_gun(&g, "Gun_Ram") && !is_fixed_gun(&g, "Gun_Cannon") && !is_fixed_gun(&g, "Gun_Unknown"));
        assert!(is_fixed_mount(&s, &g, "Ram") && is_fixed_mount(&s, &g, "ram"), "the mount label matches with the case ignored");
        assert!(!is_fixed_mount(&s, &g, "Front") && !is_fixed_mount(&s, &g, "Empty") && !is_fixed_mount(&s, &g, "Nowhere"));
        assert_eq!(fixed_mounts(&s, &g), [("Ram".to_string(), "Gun_Ram".to_string()), ("Below".to_string(), "Gun_Hidden".to_string())]);
        assert_eq!(fixed_pointers(&s, &g), ["/guns/Ram", "/guns/Below"]);
    }

    #[test]
    fn the_swap_line_lists_what_the_engine_offers() {
        // each entry over the keys the loader needs of a gun, so the engine can read it
        let full = json!({"MuzzleSpeed": 1, "TimeBetweenBursts": 1, "BulletsPerBurst": 1, "DuringBurstReloadTime": 1, "EffectiveRange_Range": 100, "LongRange_Range": 1,
            "MaximumRange_Range": 1, "EffectiveRange_AccuracyDeviation": 1, "LongRange_AccuracyDeviation": 1, "MaximumRange_AccuracyDeviation": 1, "BulletAffectedByGravity": false,
            "BulletTypeName_Primary": "B", "visual": {"pivot": [0, 0, 0], "muzzles": [[0, 0, 0]]}, "HorizontalRotationSpeed": 1, "VerticalRotationSpeed": 1, "VerticalMinAngle": 0,
            "VerticalMaxAngle": 1});
        let mut g = json!({
            "Gun_Cannon": {"Mount Type": "Medium  Mount", "Victory Point Cost": 5},
            "Gun_Fire": {"Mount Type": "Medium Mount", "Victory Point Cost": 7},
            "Gun_Pirate": {"Mount Type": "Medium Mount", "Victory Point Cost": 7, "Exclusion Race": "Navy"},
            "Gun_Alone": {"Mount Type": "Odd Mount", "Victory Point Cost": 7},
            "Gun_Ram": {"Mount Type": "Non-Selectable Special Mount"},
            "Gun_PD": {"Mount Type": "Light Mount", "Is PointDefense Gun": true},
        });
        for (_, v) in g.as_object_mut().unwrap().iter_mut() {
            let mut entry = full.clone();
            entry.as_object_mut().unwrap().extend(v.as_object().unwrap().clone());
            *v = entry;
        }
        let line = |g: &Value, gun: &str, race: &str| swap_lines(g, gun, &openprocyon::authoring::swap_candidates(g, gun, race));
        assert_eq!(line(&g, "Gun_Cannon", "Navy").unwrap(), ("Mount type: Medium Mount (Medium)".into(), "The Arms screen offers in its place: Gun_Fire.".into()));
        assert_eq!(line(&g, "Gun_Cannon", "Pirate").unwrap().1, "The Arms screen offers in its place: Gun_Fire, Gun_Pirate.", "the race counts");
        assert_eq!(line(&g, "Gun_Alone", "Navy").unwrap().1, "The Arms screen offers no other gun in its place.");
        assert_eq!(line(&g, "Gun_Ram", "Navy").unwrap().1, "Fixed: cannot be swapped on the Arms screen.");
        assert!(line(&g, "Gun_PD", "Navy").unwrap().1.starts_with("Point defence"));
        let (kind, swap) = line(&json!({"G": {"Mount Type": "Medium Mount"}}), "G", "Navy").unwrap();
        assert_eq!(kind, "Mount type: Medium Mount (Medium)");
        assert!(swap.starts_with("The game cannot read this gun's entry"), "an entry the loader refuses: {swap}");
        assert_eq!(line(&json!({"G": {}}), "G", "Navy").unwrap().0, "Mount type: none given");
        assert_eq!(line(&g, "Gun_Unknown", "Navy"), None);
    }

    #[test]
    fn the_gun_choices_are_grouped_by_mount_type_and_mark_the_mods_guns() {
        let mut g = guns();
        g["Gun_Light"] = json!({"Mount Type": "Light Mount"});
        g["Gun_Medium2"] = json!({"Mount Type": "Medium Mount"});
        g["$schema"] = json!("x");
        let mut base = guns();
        base["Gun_Cannon"]["Mount Type"] = json!("Heavy Mount");
        let c = gun_choices(&g, &base, "");
        let names: Vec<(&str, &str, &str)> = c.iter().map(|c| (c.name.as_str(), c.mount_type.as_str(), c.tag)).collect();
        assert_eq!(
            names,
            [
                ("Gun_Cannon", "Medium Mount", "changed"),
                ("Gun_Medium2", "Medium Mount", "added"),
                ("Gun_Ram", "Non-Selectable Special Mount", ""),
                ("Gun_Hidden", "Non-Selectable Special Mount", ""),
                ("Gun_Light", "Light Mount", "added"),
            ]
        );
        assert_eq!(gun_choices(&g, &base, "light").len(), 1, "the filter matches the mount type");
        assert_eq!(gun_choices(&g, &base, "ram").len(), 1);
        assert!(gun_choices(&g, &Value::Null, "").iter().all(|c| c.tag.is_empty()), "no base: nothing marked");
    }

    #[test]
    fn each_mounted_gun_gives_its_base_and_barrel_at_the_mount() {
        let pts = [point("Front", [1.0, 2.0, 3.0]), point("Ram", [0.0, 5.0, 0.0]), point("Below", [0.0; 3]), point("Empty", [0.0; 3])];
        let parts = gun_parts(&pts, &ship(), &guns());
        let names: Vec<(&str, &str, bool)> = parts.iter().map(|p| (p.label.as_str(), p.model.as_str(), p.fixed)).collect();
        // a null barrel and a gun with no models (below deck) draw nothing; a mount with no gun neither
        assert_eq!(names, [("Front", "gun_cannon_base", false), ("Front", "gun_cannon_barrel", false), ("Ram", "gun_ram", true)]);
        assert_eq!(parts[0].tf.translation, to_bevy([1.0, 2.0, 3.0]));
        assert_eq!(parts[0].tf, parts[1].tf, "at rest the barrel sits at the mount, as the engine's pivot node and its minus-pivot mesh give");
        assert_eq!(model_name("x.glb"), "x");
        assert_eq!(model_name("x"), "x");
    }
}
