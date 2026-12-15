//! The scenery and sky catalogue of a map editor, built from an overlay folder (the player's import with mods laid over it, see
//! [`crate::overlay::build`]). Reads files only; names no map key (that is [`super::doc`]'s job).
//!
//! - scenery types: the engine's own list (`authoring::scenery_types`): every `type` of the `objects` of every `maps/<id>/map.json`
//!   with the `scene`s the maps pair it with, every key of the per-class tables and every scenery class, with what each is (its
//!   kind, whether it takes an owner); a type no map pairs with a scene is offered with its class's (`class_scene`);
//!
//! What the editor scans itself, PROVISIONAL (the engine lists none of these):
//!
//! - scene names: `*.glb` under any `scenery` folder below `models/` (the layout of the import is not verified); a scene no map
//!   pairs with a type yet (a model of the mod's own, say) is offered as a type of the same name, with no uses: a new type named
//!   after its model (format 1, OpenProcyon#852: the model is found by `scene` only; a type named like a retail type would get that
//!   type's collision, docks and other per-type entries, which a model of the mod's own name does not);
//! - skies: `models/sky/*.glb` and `models/sky/<sky>_cube.png` names and the keys of `data/render/skies.json`, with a `_LayerN`
//!   suffix dropped (the engine drops it too);
//! - `data/render/skies.json` when it does not parse, for the problems list (the engine's scenery list returns the maps, tables and
//!   classes that do not read, also listed there).

use openprocyon::authoring::ClassKind;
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
    /// `has_collision` as the scan found it: an entry inherited through `extends` (the overlay writes it) counts.
    pub scanned_collision: bool,
    pub has_docks: bool,
    /// What the engine says the type is (`authoring::SceneryType::class_kind`: its class's kind, else its name);
    /// `None` for a type the engine does not list (a model of the mod's own), which is what its name says ([`SceneryType::kind`]).
    pub class_kind: Option<ClassKind>,
}

impl SceneryType {
    /// The scene a new object of this type gets: the first (sorted) one.
    pub fn scene(&self) -> Option<&str> {
        self.scenes.first().map(String::as_str)
    }

    /// What the type is: the engine's answer ([`SceneryType::class_kind`]), else the engine's name rule (`ClassKind::by_name`).
    pub fn kind(&self) -> ClassKind {
        self.class_kind.unwrap_or_else(|| ClassKind::by_name(&self.name))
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

    /// What the type `ty` is ([`SceneryType::kind`]); for a type the catalogue does not list, what its name says.
    pub fn kind(&self, ty: &str) -> ClassKind {
        self.find(ty).map_or_else(|| ClassKind::by_name(ty), SceneryType::kind)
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
    // the engine reads every map.json, class table and ship class for the types; what does not read is a problem
    let (types, findings) = openprocyon::authoring::scenery_types(root);
    let mut problems: Vec<String> = findings.into_iter().map(|f| problem(root, f)).collect();
    let keys = |rel: &str, problems: &mut Vec<String>| -> BTreeSet<String> {
        read_json(root, &root.join(rel), problems).and_then(|v| v.as_object().map(|o| o.keys().cloned().collect())).unwrap_or_default()
    };
    let mut scenery: Vec<SceneryType> = types
        .into_iter()
        .map(|t| SceneryType {
            class_kind: Some(t.class_kind),
            // a type no map pairs with a scene yet (a new scenery class) is offered with its class's
            scenes: if t.scenes.is_empty() { t.class_scene.into_iter().collect() } else { t.scenes },
            name: t.name,
            uses: t.uses,
            has_collision: t.has_collision,
            scanned_collision: t.has_collision,
            has_docks: t.has_docks,
        })
        .collect();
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

/// A finding of the engine's scan as a line of [`Catalogue::problems`]: the loader's text, which names the file, with the overlay
/// folder `root` taken off so the file reads as `maps/<id>/map.json`; a finding that does not name its file gets it in front.
fn problem(root: &Path, f: openprocyon::authoring::Finding) -> String {
    let prefix = format!("{}{}", root.display(), std::path::MAIN_SEPARATOR);
    let message = f.message.strip_prefix(&prefix).map_or_else(|| f.message.clone(), str::to_string);
    if f.file.is_empty() || message.replace('\\', "/").starts_with(&f.file) { message } else { format!("{}: {message}", f.file) }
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
