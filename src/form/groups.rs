//! PROVISIONAL: the sections the ship, gun and bullet forms are split into, until the engine's schemas carry them (issue #10 asks the
//! engine for an `x-group` annotation on each property). This is presentation only, no data rule: it says under which heading a key
//! is drawn, nothing about its value. [`annotate`] writes it into the editor's copy of a schema as `x-group` on each property and
//! `x-groups` (the order of the headings) on the root object, which is the shape the form reads, so the engine's own annotations
//! take over without a change to the form: a property that already has an `x-group` keeps it, and a schema that has `x-groups` is
//! left alone. A key the table does not name goes under [`OTHER`].

use serde_json::Value;

use super::model;

/// A form's sections in order, each with the keys it holds.
pub type Table = &'static [(&'static str, &'static [&'static str])];

/// The heading of the keys a table does not name.
pub const OTHER: &str = "Advanced";

/// `ship.json`.
pub const SHIP: Table = &[
    ("Basics", &["display_name", "race", "points", "skirmish", "icon", "scene"]),
    ("Combat", &["core_hp", "sections", "guns", "sight", "cloakable", "crew_posts", "lifeboats", "is_lifeboat"]),
    ("Movement", &["physics", "engines", "fuel"]),
    ("Look and sound", &["model", "wakes", "flags", "lights", "explosion_fx", "repair_fx", "engine_snd", "ring"]),
    (OTHER, &["geometry", "sphere", "crew_nodes", "tow", "homing", "merge"]),
];

/// An entry of `data/weapons/guns.json`.
pub const GUN: Table = &[
    ("Basics", &["Mount Type", "Victory Point Cost", "Exclusion Race", "Is PointDefense Gun", "Is TorpedoLauncher Gun", "BulletTypeName_Primary"]),
    (
        "Firing",
        &[
            "MuzzleSpeed",
            "TimeBetweenBursts",
            "BulletsPerBurst",
            "DuringBurstReloadTime",
            "BulletAffectedByGravity",
            "Is Lobbing Gun",
            "LobAngle",
            "Can Be Fired While Cloaked",
            "beam",
        ],
    ),
    (
        "Range and accuracy",
        &[
            "EffectiveRange_Range",
            "LongRange_Range",
            "MaximumRange_Range",
            "EffectiveRange_AccuracyDeviation",
            "LongRange_AccuracyDeviation",
            "MaximumRange_AccuracyDeviation",
            "CalculateAccuracyDeviationDuringBurst",
            "EffectiveRange_RicochetFactor",
            "LongRange_RicochetFactor",
            "MaximumRange_RicochetFactor",
        ],
    ),
    ("Aiming", &["HorizontalRotationSpeed", "VerticalRotationSpeed", "VerticalMinAngle", "VerticalMaxAngle"]),
    ("Look and sound", &["visual", "MuzzleFlashEffect", "SoundName", "SoundVolume", "SoundMaxDistance"]),
];

/// An entry of `data/weapons/bullets.json`.
pub const BULLET: Table = &[
    ("Basics", &["kind", "lifetime", "hitpoints", "damage"]),
    ("Look and sound", &["glb", "hit_fx", "bullet_fx", "decal", "impact_vol", "impact_max", "impact_snd", "travel_snd", "ricochet_snd"]),
    (OTHER, &["physics", "net", "blast", "mine"]),
];

/// Writes `table` into `schema` (see the module): `x-group` on each property of the root object that has none, and `x-groups`.
/// Does nothing when the schema has its own `x-groups`.
pub fn annotate(schema: &mut Value, table: Table) {
    let root = model::root_object_mut(schema);
    if root.get("x-groups").is_some() {
        return;
    }
    let Some(props) = root.get_mut("properties").and_then(Value::as_object_mut) else { return };
    for (key, prop) in props.iter_mut() {
        if key == "$schema" || prop.get("x-group").is_some() {
            continue;
        }
        let group = table.iter().find(|(_, keys)| keys.contains(&key.as_str())).map_or(OTHER, |(g, _)| *g);
        if let Some(p) = prop.as_object_mut() {
            p.insert("x-group".into(), group.into());
        }
    }
    let mut order: Vec<&str> = table.iter().map(|(g, _)| *g).collect();
    if !order.contains(&OTHER) {
        order.push(OTHER);
    }
    root["x-groups"] = order.into();
}

/// The order of a schema's sections (`x-groups` of the root object); empty when it has none.
pub fn order(schema: &Value) -> Vec<String> {
    model::root_annotation(schema, "x-groups").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(String::from).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::form::model::{Kind, Node};

    fn schema(name: &str) -> Value {
        openprocyon::authoring::schemas().into_iter().find(|(n, _)| *n == name).unwrap().1
    }

    /// Every property of the root object of `s` and its group.
    fn groups_of(s: &Value) -> Vec<(String, Option<String>)> {
        match Node::from_schema(s).kind {
            Kind::Object { props } => props.into_iter().map(|(k, n)| (k, n.group)).collect(),
            _ => panic!("not an object"),
        }
    }

    #[test]
    fn every_key_of_the_ship_gun_and_bullet_schemas_is_in_a_table_so_none_falls_to_advanced_unseen() {
        for (name, table, entry) in [("ship.schema.json", SHIP, false), ("guns.schema.json", GUN, true), ("bullets.schema.json", BULLET, true)] {
            let mut s = schema(name);
            if entry {
                s = crate::weapons_panel::entry_schema(&s);
            }
            annotate(&mut s, table);
            let listed: Vec<&str> = table.iter().flat_map(|(_, k)| k.iter().copied()).collect();
            for (key, group) in groups_of(&s) {
                assert!(group.is_some(), "{name} {key}");
                // a new key of the engine lands under Advanced; this keeps the table up to date (`extends` and `set` are the project's)
                assert!(listed.contains(&key.as_str()) || ["extends", "set"].contains(&key.as_str()), "{name}: `{key}` is in no group of the table");
            }
            assert_eq!(order(&s).first().map(String::as_str), Some("Basics"), "{name}");
        }
    }

    #[test]
    fn the_engines_own_groups_win() {
        let mut s = serde_json::json!({"type": "object", "properties": {"a": {"type": "string", "x-group": "Mine"}, "b": {"type": "string"}}});
        annotate(&mut s, &[("Basics", &["a", "b"])]);
        assert_eq!(groups_of(&s), [("a".to_string(), Some("Mine".to_string())), ("b".to_string(), Some("Basics".to_string()))]);
        let mut s = serde_json::json!({"type": "object", "x-groups": ["X"], "properties": {"b": {"type": "string"}}});
        annotate(&mut s, &[("Basics", &["b"])]);
        assert_eq!(groups_of(&s), [("b".to_string(), None)], "a schema with its own x-groups is left alone");
    }
}
