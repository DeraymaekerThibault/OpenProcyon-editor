//! The map catalogue scan on a synthetic overlay folder built here (empty stand-in files, no game content).

use openprocyon_editor::map::catalogue::{Catalogue, scan};
use serde_json::json;
use std::path::{Path, PathBuf};

fn put(root: &Path, rel: &str, data: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, data).unwrap();
}

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ope-catalogue-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn synthetic(root: &Path) {
    put(
        root,
        "maps/alpha/map.json",
        &json!({"objects": [
            {"type": "Isle_A", "scene": "Isle_A_Model", "id": 1, "pos": [0, 0, 0]},
            {"type": "Isle_A", "scene": "Isle_A_Model", "id": 2, "pos": [5, 0, 0]},
            {"type": "Rock_B", "scene": "Rock_B_Model", "id": 3},
            {"scene": "NoType"}
        ]})
        .to_string(),
    );
    put(root, "maps/beta/map.json", &json!({"objects": [{"type": "Rock_B", "scene": "Rock_B_Alt", "id": 1}, {"type": "Base_C", "id": 2}]}).to_string());
    put(root, "maps/gamma/map.json", "{ not json");
    put(root, "maps/delta/notes.txt", "no map here");
    put(root, "data/collision.json", &json!({"Isle_A": {}, "Other": {}}).to_string());
    put(root, "data/docks.json", &json!({"Base_C": {"points": []}, "Isle_A": {"points": []}}).to_string());
    for f in ["models/scenery/Isle_A_Model.glb", "models/deep/scenery/Rock_B_Model.glb", "models/scenery/readme.txt", "models/ships/Ship_X.glb"] {
        put(root, f, "");
    }
    for f in ["models/sky/skybox_05.glb", "models/sky/skybox_05_cube.png", "models/sky/skybox_07.glb", "models/sky/own_cube.png", "models/sky/other.png"] {
        put(root, f, "");
    }
    // look blocks, not skies a battle can draw
    put(root, "data/render/skies.json", &json!({"mine": {}, "skybox_07": {}}).to_string());
}

#[test]
fn scenery_pairs_flags_and_counts() {
    let root = folder("scenery");
    synthetic(&root);
    let c = scan(&root);
    let names: Vec<&str> = c.scenery.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["Base_C", "Isle_A", "Other", "Rock_B"], "sorted, objects without a type skipped, the data tables' types in");

    let isle = c.find("Isle_A").unwrap();
    assert_eq!((isle.scenes.as_slice(), isle.scene(), isle.uses), (["Isle_A_Model".to_string()].as_slice(), Some("Isle_A_Model"), 2));
    assert!(isle.has_collision && isle.has_docks);

    let rock = c.find("Rock_B").unwrap();
    assert_eq!(rock.scenes, ["Rock_B_Alt", "Rock_B_Model"], "one type, two scenes across maps");
    assert_eq!(rock.uses, 2);
    assert!(!rock.has_collision && !rock.has_docks);

    let base = c.find("Base_C").unwrap();
    assert_eq!((base.scene(), base.has_collision, base.has_docks), (None, false, true));
    let other = c.find("Other").unwrap();
    assert_eq!((other.scene(), other.uses, other.has_collision), (None, 0, true), "a collision key no map uses is a type (the engine's list)");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn scene_files_skies_and_problems() {
    let root = folder("files");
    synthetic(&root);
    let c = scan(&root);
    assert_eq!(c.scene_files, ["Isle_A_Model", "Rock_B_Model", "Ship_X", "skybox_05", "skybox_07"], "every model under models/ (the engine's scene_models)");
    assert_eq!(c.skies, ["own", "skybox_05", "skybox_07"], "the engine's skies: models and cube PNGs, not other PNGs or skies.json keys");
    assert_eq!(c.problems.len(), 1);
    assert!(c.problems[0].replace('\\', "/").starts_with("maps/gamma/map.json"), "{:?}", c.problems); // native separators
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_model_no_map_uses_is_a_type_of_its_own_name() {
    let root = folder("own");
    synthetic(&root);
    put(&root, "models/scenery/Own_Isle.glb", "");
    put(&root, "data/collision.json", &json!({"Own_Isle": {}}).to_string());
    let c = scan(&root);
    let own = c.find("Own_Isle").unwrap();
    assert_eq!((own.scenes.as_slice(), own.uses, own.has_collision), (["Own_Isle".to_string()].as_slice(), 0, true));
    let names: Vec<&str> = c.scenery.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(
        names,
        ["Base_C", "Isle_A", "Own_Isle", "Rock_B"],
        "sorted in; a scene a map already pairs with a type is not listed again, a model outside a scenery folder is no type"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn an_empty_or_missing_folder_gives_an_empty_catalogue() {
    let root = folder("empty");
    assert_eq!(scan(&root), Catalogue::default());
    assert_eq!(scan(&root.join("does-not-exist")), Catalogue::default());
    let _ = std::fs::remove_dir_all(&root);
}
