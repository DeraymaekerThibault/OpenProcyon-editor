//! The guns of the 3D ship view: each mount's gun drawn from its own models, and the mounts whose gun is fixed (part of the ship).
//!
//! A mount (`ship.json` `guns.<label>`) names a gun of `data/weapons/guns.json`; the gun's `visual` names the GLB of its turning base
//! and of its pitching barrel, looked up by file name under `models/` as the engine does (`data::model`). The engine builds the turret
//! at the mount (`combat::spawn_gun`): the base at the mount's place and turn, the barrel under a node at `pivot` with its mesh at
//! minus `pivot`, so at rest (no pitch) both meshes sit at the mount's transform. That is what is drawn here.
//!
//! A gun whose `Mount Type` is a `Non-Selectable ...` mount is part of the ship: the Arms screen leaves it out and it cannot be swapped.
//! The editor lists those mounts apart, read-only, and leaves them out of the editable points until the user asks for them.
//!
//! PROVISIONAL: the mount's rotation is the editor's copy of the engine's private `mount_rotation` ([`super::coords`]); the guns are
//! drawn with the material's base colour only (no textures), as the 3D map view draws scenery.

use super::coords::{mount_rotation, to_bevy};
use super::points::{Hardpoint, Kind};
use bevy::prelude::*;
use serde_json::Value;

/// The `Mount Type` prefix of a gun that is part of the ship (the engine normalises the whitespace of the field on load).
const FIXED_PREFIX: &str = "Non-Selectable";

/// The `ship.json` entry of mount `label` (the engine matches a mount to its model node with the case ignored).
fn mount<'a>(ship: &'a Value, label: &str) -> Option<&'a Value> {
    let guns = ship.get("guns")?.as_object()?;
    guns.get(label).or_else(|| guns.iter().find(|(k, _)| k.eq_ignore_ascii_case(label)).map(|(_, v)| v))
}

/// The gun mount `label` names (`guns.<label>.gun`).
pub fn mount_gun<'a>(ship: &'a Value, label: &str) -> Option<&'a str> {
    mount(ship, label)?.get("gun")?.as_str()
}

/// The `Mount Type` of `gun` in the guns table, its whitespace normalised as the engine does.
pub fn mount_type(guns: &Value, gun: &str) -> Option<String> {
    let t = guns.get(gun)?.get("Mount Type")?.as_str()?;
    Some(t.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// Whether `gun` is part of the ship: its `Mount Type` is a `Non-Selectable ...` mount.
pub fn is_fixed_gun(guns: &Value, gun: &str) -> bool {
    mount_type(guns, gun).is_some_and(|t| t.starts_with(FIXED_PREFIX))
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
