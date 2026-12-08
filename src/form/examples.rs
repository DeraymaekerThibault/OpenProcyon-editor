//! PROVISIONAL: suggested values for text fields, until the engine's schemas carry them as JSON Schema `examples` (the engine's
//! mod schema has none on `category` yet; its Mods screen files a mod with no category under "Other", and the bundled mods use
//! "Ships", "Visuals" and "Gameplay"). This is presentation only, no data rule: any text stays valid, and the form offers the
//! values in a drop-down with "Custom..." ([`super::widgets::CUSTOM`]). [`annotate`] writes a table into the editor's copy of a
//! schema as `examples` on root properties, the shape the form reads, so the engine's own `examples` take over without a change
//! to the form: a property that already has `examples` keeps them.

use serde_json::Value;

use super::model;

/// Root properties of a schema and the values suggested for each.
pub type Table = &'static [(&'static str, &'static [&'static str])];

/// `mod.json`: the Mods screen's categories (PROVISIONAL list, the maintainer's).
pub const MOD: Table = &[("category", &["Ships", "Weapons", "Maps", "Missions", "Campaign", "Gameplay", "Visuals", "Sound", "Other"])];

/// Writes `table` into `schema` (see the module): `examples` on each named root property that has none.
pub fn annotate(schema: &mut Value, table: Table) {
    let root = model::root_object_mut(schema);
    let Some(props) = root.get_mut("properties").and_then(Value::as_object_mut) else { return };
    for (key, values) in table {
        if let Some(p) = props.get_mut(*key).and_then(Value::as_object_mut)
            && !p.contains_key("examples")
        {
            p.insert("examples".into(), values.iter().map(|v| Value::from(*v)).collect());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::form::model::Node;

    #[test]
    fn the_mod_schema_gets_the_categories_and_the_engines_own_examples_win() {
        let mut s = openprocyon::authoring::schemas().into_iter().find(|(n, _)| *n == "mod.schema.json").unwrap().1;
        annotate(&mut s, MOD);
        let node = Node::from_schema(&s);
        let cat = node.child("category").expect("mod.json has a category");
        assert_eq!(cat.examples, ["Ships", "Weapons", "Maps", "Missions", "Campaign", "Gameplay", "Visuals", "Sound", "Other"]);
        assert!(node.child("name").unwrap().examples.is_empty(), "only the fields in the table");
        // when the engine publishes its own list, it is used and the table is ignored
        let mut s = serde_json::json!({"type": "object", "properties": {"category": {"type": "string", "examples": ["Mine"]}}});
        annotate(&mut s, MOD);
        assert_eq!(Node::from_schema(&s).child("category").unwrap().examples, ["Mine"]);
    }
}
