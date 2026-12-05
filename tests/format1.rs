//! Format 1 (the v0.3 freeze, editor#28, OpenProcyon#852): what the editor holds to the engine's schemas. Synthetic data only.

use openprocyon::authoring::{schemas, unknown_keys};
use openprocyon_editor::project::UNREAD_MAP_FILE_KEYS;
use serde_json::Value;

fn schema(name: &str) -> Value {
    schemas().into_iter().find(|(n, _)| *n == name).unwrap_or_else(|| panic!("the engine has {name}")).1
}

#[test]
fn the_scenery_tables_the_editor_writes_have_schemas() {
    // "Generate collision" writes data/collision.json, the dock points data/docks.json.
    for name in ["collision.schema.json", "docks.schema.json"] {
        assert!(schema(name).is_object(), "{name}");
    }
}

#[test]
fn the_keys_saving_leaves_out_are_the_ones_format_1_does_not_read() {
    for name in ["mission.schema.json", "script.schema.json", "media.schema.json"] {
        let props = &schema(name)["properties"];
        assert!(props.is_object(), "{name} lists its keys");
        for k in UNREAD_MAP_FILE_KEYS {
            assert!(props.get(k).is_none(), "{name} still has {k}: the editor must not drop it");
        }
    }
}

#[test]
fn the_files_a_new_mission_or_skirmish_script_starts_as_have_no_unknown_key() {
    let cases = [
        ("mission.schema.json", openprocyon_editor::mission::project::new_mission_json()),
        ("media.schema.json", openprocyon_editor::mission::doc::new_media()),
        ("script.schema.json", openprocyon_editor::map::skirmish::new_script()),
        ("media.schema.json", openprocyon_editor::map::skirmish::new_media()),
    ];
    for (name, doc) in cases {
        assert!(unknown_keys(&schema(name), &doc).is_empty(), "{name}: {:?}", unknown_keys(&schema(name), &doc));
    }
}
