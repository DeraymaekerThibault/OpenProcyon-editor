//! The scenery and sky catalogue of a map editor, built from an overlay folder (the player's import with mods laid over it, see
//! [`crate::overlay::build`]). Reads files only; names no map key (that is [`super::doc`]'s job).
//!
//! - scenery types: the engine's own list (`authoring::scenery_types`): every `type` of the `objects` of every `maps/<id>/map.json`
//!   with the `scene`s the maps pair it with, every key of the per-class tables and every scenery class, with what each is (its
//!   kind, whether it takes an owner); a type no map pairs with a scene is offered with its class's (`class_scene`);
//!
//! - scene names and skies: the engine's `authoring::scene_models` and `authoring::skies` (the sky a map draws: `authoring::map_sky`).
//!
//! PROVISIONAL (the editor's choice, not the engine's): a model under a `scenery` folder (the path `scene_models` gives) that no map
//! pairs with a type yet (a model of the mod's own, say) is offered as a type of the same name, with no uses: a new type named after
//! its model (format 1, OpenProcyon#852: the model is found by `scene` only; a type named like a retail type would get that type's
//! collision, docks and other per-type entries, which a model of the mod's own name does not). The other models (ships, bases, sky,
//! debris, weapons) are not offered as new types.

use openprocyon::authoring::ClassKind;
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
    /// Every model a map object's `scene` can name (`authoring::scene_models`), sorted, without extension; includes ones no map uses yet.
    pub scene_files: Vec<String>,
    /// The skies a map's `sky` can name (`authoring::skies`), sorted.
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

/// Scans `root` (an overlay folder: `maps/`, `models/`, `data/` below it). A missing folder or file is not an error: the catalogue is
/// just smaller.
pub fn scan(root: &Path) -> Catalogue {
    // the engine reads every map.json, class table and ship class for the types; what does not read is a problem
    let (types, findings) = openprocyon::authoring::scenery_types(root);
    let problems: Vec<String> = findings.into_iter().map(|f| problem(root, f)).collect();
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
    let models = openprocyon::authoring::scene_models(root);
    // A scenery model no map pairs with a type is the model of the type of its own name: a new type, or one only a data table names
    // (which has no scene of its own). A scene a map already pairs with a type is left alone. PROVISIONAL: see the module notes.
    for s in models.iter().filter(|(_, path)| is_scenery_path(path)).map(|(name, _)| name) {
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

    let scene_files = models.into_iter().map(|(name, _)| name).collect();
    Catalogue { scenery, scene_files, skies: openprocyon::authoring::skies(root), problems }
}

/// The names of the models of one folder (`authoring::scene_models`): the mod's own, or the import's.
pub fn scene_files_in(root: &Path) -> BTreeSet<String> {
    openprocyon::authoring::scene_models(root).into_iter().map(|(name, _)| name).collect()
}

/// The names of the models of one folder under a `scenery` folder (the module notes): what a new scenery type or base can be made of.
pub fn scenery_models_in(root: &Path) -> BTreeSet<String> {
    openprocyon::authoring::scene_models(root).into_iter().filter(|(_, path)| is_scenery_path(path)).map(|(name, _)| name).collect()
}

/// Whether a model's path (below the root, `/`-separated) lies in a `scenery` folder. PROVISIONAL: see the module notes.
fn is_scenery_path(path: &str) -> bool {
    path.split('/').any(|dir| dir == "scenery")
}

/// A finding of the engine's scan as a line of [`Catalogue::problems`]: the loader's text, which names the file, with the overlay
/// folder `root` taken off so the file reads as `maps/<id>/map.json`; a finding that does not name its file gets it in front.
fn problem(root: &Path, f: openprocyon::authoring::Finding) -> String {
    let prefix = format!("{}{}", root.display(), std::path::MAIN_SEPARATOR);
    let message = f.message.strip_prefix(&prefix).map_or_else(|| f.message.clone(), str::to_string);
    if f.file.is_empty() || message.replace('\\', "/").starts_with(&f.file) { message } else { format!("{}: {message}", f.file) }
}
