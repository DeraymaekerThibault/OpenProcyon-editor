//! The scenery and sky catalogue of a map editor, built from an overlay folder (the player's import with mods laid over it, see
//! [`crate::overlay::build`]). Reads files only; names no map key (that is [`super::doc`]'s job).
//!
//! - scenery types: the engine's own list (`authoring::scenery_types`): every `type` of the `objects` of every `maps/<id>/map.json`
//!   with the `scene`s the maps pair it with, and every key of `data/collision.json`, `data/docks.json` and `data/scenery.json`;
//!
//! What the editor scans itself, PROVISIONAL (the engine lists none of these):
//!
//! - the scene of a type no map pairs with one: the `scene` its ship class `ships/<type>/ship.json` names (a class's `scene` and a
//!   map object's are the same model name, `<scene>.glb` under `models/`), until the engine's `scenery_types` lists the scenery
//!   classes (DeraymaekerThibault/OpenProcyon#928); a scenery class (`authoring::class_role`) no map places and no table names is
//!   listed when its ship.json names a `scene`;
//! - scene names: `*.glb` under any `scenery` folder below `models/` (the layout of the import is not verified); a scene no map
//!   pairs with a type yet (a model of the mod's own, say) is offered as a type of the same name, with no uses: a new type named
//!   after its model (format 1, OpenProcyon#852: the model is found by `scene` only; a type named like a retail type would get that
//!   type's collision, docks and other per-type entries, which a model of the mod's own name does not);
//! - skies: `models/sky/*.glb` and `models/sky/<sky>_cube.png` names and the keys of `data/render/skies.json`, with a `_LayerN`
//!   suffix dropped (the engine drops it too);
//! - files that do not parse, for the problems list (the engine's list skips them quietly).

use super::doc;
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;

/// One scenery type (the part of the engine's `authoring::SceneryType` the map editor shows).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SceneryType {
    pub name: String,
    /// Every `scene` a map pairs with this type, sorted; usually one.
    pub scenes: Vec<String>,
    /// Objects of this type in all scanned maps; 0 for a model no map uses yet (see the module notes) or a type only a data table
    /// names.
    pub uses: usize,
    pub has_collision: bool,
    pub has_docks: bool,
}

impl SceneryType {
    /// The scene a new object of this type gets: the first (sorted) one.
    pub fn scene(&self) -> Option<&str> {
        self.scenes.first().map(String::as_str)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Catalogue {
    /// Sorted by type name.
    pub scenery: Vec<SceneryType>,
    /// Scene names of `*.glb` files under a `scenery` folder, sorted, without extension; includes ones no map uses yet.
    pub scene_files: Vec<String>,
    /// Sky names, sorted and without a `_LayerN` suffix.
    pub skies: Vec<String>,
    /// Files that could not be read or parsed (relative, with the reason); the scan goes on.
    pub problems: Vec<String>,
}

impl Catalogue {
    pub fn find(&self, ty: &str) -> Option<&SceneryType> {
        self.scenery.iter().find(|t| t.name == ty)
    }
}

/// `skybox_05_Layer2` -> `skybox_05`.
pub fn sky_name(s: &str) -> &str {
    match s.rsplit_once("_Layer") {
        Some((base, n)) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => base,
        _ => s,
    }
}

/// Scans `root` (an overlay folder: `maps/`, `models/`, `data/` below it). A missing folder or file is not an error: the catalogue is
/// just smaller.
pub fn scan(root: &Path) -> Catalogue {
    let mut problems = Vec::new();
    for map_dir in sorted_entries(&root.join("maps")).into_iter().filter(|p| p.is_dir()) {
        read_json(root, &map_dir.join(doc::MAP_FILE), &mut problems);
    }
    for rel in ["data/collision.json", "data/docks.json", "data/scenery.json"] {
        read_json(root, &root.join(rel), &mut problems);
    }
    let keys = |rel: &str, problems: &mut Vec<String>| -> BTreeSet<String> {
        read_json(root, &root.join(rel), problems).and_then(|v| v.as_object().map(|o| o.keys().cloned().collect())).unwrap_or_default()
    };
    let mut scenery: Vec<SceneryType> = openprocyon::authoring::scenery_types(root)
        .into_iter()
        .map(|t| SceneryType { name: t.name, scenes: t.scenes, uses: t.uses, has_collision: t.has_collision, has_docks: t.has_docks })
        .collect();
    // A type no map pairs with a scene yet whose ship class names one (a duplicate of a scenery class, #79) is offered with it.
    for t in scenery.iter_mut().filter(|t| t.scenes.is_empty()) {
        let class = openprocyon::authoring::read_merged(root, &crate::ships_panel::ship_rel(&t.name)).unwrap_or(Value::Null);
        if let Some(s) = class["scene"].as_str().filter(|s| !s.is_empty()) {
            t.scenes.push(s.to_string());
        }
    }
    // A scenery class no map places and no table names (a duplicate of one) that names a scene: offered with it too.
    for id in openprocyon::authoring::ship_classes(root) {
        if scenery.iter().any(|t| t.name == id) {
            continue;
        }
        let class = openprocyon::authoring::read_merged(root, &crate::ships_panel::ship_rel(&id)).unwrap_or(Value::Null);
        if let Some(s) = class["scene"].as_str().filter(|s| !s.is_empty())
            && openprocyon::authoring::class_role(root, &id, &class) != openprocyon::authoring::ClassRole::Ship
        {
            scenery.push(SceneryType { name: id.clone(), scenes: vec![s.to_string()], ..SceneryType::default() });
        }
    }
    let mut scene_files = BTreeSet::new();
    glb_under_scenery(&root.join("models"), false, &mut scene_files);

    // A scene file no map pairs with a type is the model of the type of its own name: a new type, or one only a data table names
    // (which has no scene of its own). A scene a map already pairs with a type is left alone.
    for s in &scene_files {
        if scenery.iter().any(|t| t.scenes.contains(s)) {
            continue;
        }
        match scenery.iter_mut().find(|t| t.name == *s) {
            Some(t) if t.scenes.is_empty() => t.scenes.push(s.clone()),
            Some(_) => {}
            None => scenery.push(SceneryType { name: s.clone(), scenes: vec![s.clone()], ..SceneryType::default() }),
        }
    }
    scenery.sort_by(|a, b| a.name.cmp(&b.name));

    let mut skies = BTreeSet::new();
    for p in sorted_entries(&root.join("models/sky")) {
        let (Some(stem), Some(ext)) = (p.file_stem().and_then(|s| s.to_str()), p.extension().and_then(|e| e.to_str())) else { continue };
        match ext.to_ascii_lowercase().as_str() {
            "glb" => skies.insert(sky_name(stem).to_string()),
            "png" => stem.strip_suffix("_cube").is_some_and(|s| skies.insert(sky_name(s).to_string())),
            _ => false,
        };
    }
    skies.extend(keys("data/render/skies.json", &mut problems).iter().map(|k| sky_name(k).to_string()));

    Catalogue { scenery, scene_files: scene_files.into_iter().collect(), skies: skies.into_iter().collect(), problems }
}

fn sorted_entries(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut v: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
    v.sort();
    v
}

/// The scene names (`*.glb` stems under a `scenery` folder below `models/`) of one folder: the mod's own, or the import's.
pub fn scene_files_in(root: &Path) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    glb_under_scenery(&root.join("models"), false, &mut out);
    out
}

/// Collects `*.glb` stems in every folder named `scenery` (any depth) below `dir`.
fn glb_under_scenery(dir: &Path, inside: bool, out: &mut BTreeSet<String>) {
    for p in sorted_entries(dir) {
        if p.is_dir() {
            let here = inside || p.file_name().is_some_and(|n| n == "scenery");
            glb_under_scenery(&p, here, out);
        } else if inside
            && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("glb"))
            && let Some(s) = p.file_stem().and_then(|s| s.to_str())
        {
            out.insert(s.to_string());
        }
    }
}

/// A missing file is `None` without a problem; a file that does not parse is `None` with one.
fn read_json(root: &Path, file: &Path, problems: &mut Vec<String>) -> Option<Value> {
    let text = std::fs::read_to_string(file).ok()?;
    match serde_json::from_str(&text) {
        Ok(v) => Some(v),
        Err(e) => {
            problems.push(format!("{}: {e}", file.strip_prefix(root).unwrap_or(file).display()));
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::sky_name;

    #[test]
    fn layer_suffix_is_dropped_only_when_it_is_one() {
        assert_eq!(sky_name("skybox_05_Layer2"), "skybox_05");
        assert_eq!(sky_name("skybox_05"), "skybox_05");
        assert_eq!(sky_name("my_Layer"), "my_Layer");
        assert_eq!(sky_name("my_Layerx"), "my_Layerx");
    }
}
