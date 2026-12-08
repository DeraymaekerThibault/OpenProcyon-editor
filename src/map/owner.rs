//! Who a map object belongs to (`objects[].player`), and what kind of scenery a type is: the "Belongs to" row of the Maps tab's
//! "Selected" section, the owner's name in the plan's label, and the groups of the scenery browser. Names no map key: that is
//! [`super::doc`]; what is written goes through the project as one undo step.
//!
//! What the engine does with `player` on an object (read in its source at the pinned tag, v0.3.1):
//!
//! - `game/src/scenario/spawn.rs` `spawn_bases` and `base_owner` (skirmish and historical maps): an object with an `id` whose type
//!   starts with `Base_`, `Island_`, or `Asteroid_` and ends with `_Armed`, and is a ship class with guns, gets guns, hit points
//!   and boarding. A base (and an armed asteroid) belongs to `players[player].name` of the map, unless the map script's
//!   "Setup Island" names another owner; with no player (`-1`, a missing key, or an index past the list) it belongs to nobody
//!   ("NO PLAYER") and never fires. An `Island_` (the volcanoes) belongs to nobody whatever `player` says.
//! - `game/src/campaign.rs` (missions): a `Base_` object no "Setup Island" rule sets up belongs to `players[player]` of the
//!   mission's `mission.json` (a list of names), nobody without one.
//!
//! PROVISIONAL: the engine has no public function that says which types take an owner, so the prefixes above are restated here
//! ([`takes_owner`]); and a map with a `mission.json` is taken to be a mission map (its owners are the mission's players).

use super::doc;
use crate::edit::{Edit, pointer};
use crate::project::Project;
use serde_json::{Value, json};

/// What a scenery type is, for the browser's groups and for [`takes_owner`]. PROVISIONAL: read from the retail naming of the type
/// (`Base_...`, `Island...`, `Asteroid...`, `..._Wrecked`); the types carry no kind of their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Base,
    Island,
    Asteroid,
    Wreck,
    Other,
}

impl Kind {
    pub const ALL: [Kind; 5] = [Kind::Base, Kind::Island, Kind::Asteroid, Kind::Wreck, Kind::Other];

    /// The group's heading in the scenery browser.
    pub fn heading(self) -> &'static str {
        match self {
            Kind::Base => "Bases",
            Kind::Island => "Islands",
            Kind::Asteroid => "Asteroids",
            Kind::Wreck => "Wrecks",
            Kind::Other => "Other",
        }
    }
}

/// The kind of scenery type `ty`. A wreck is the engine's own test (`rules::refs::is_wrecked_hull`); the rest goes by prefix.
pub fn kind_of(ty: &str) -> Kind {
    if openprocyon::rules::refs::is_wrecked_hull(ty) {
        Kind::Wreck
    } else if ty.starts_with("Base_") {
        Kind::Base
    } else if ty.starts_with("Island") {
        Kind::Island
    } else if ty.starts_with("Asteroid") {
        Kind::Asteroid
    } else {
        Kind::Other
    }
}

/// Whether the game gives an object of type `ty` an owner: a base, or an armed asteroid (`Asteroid_..._Armed`, skirmish only).
/// PROVISIONAL (the module notes).
pub fn takes_owner(ty: &str) -> bool {
    ty.starts_with("Base_") || (ty.starts_with("Asteroid_") && ty.ends_with("_Armed"))
}

/// Where the names an object's `player` points into come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Owners {
    /// The map's own `players` (a skirmish or historical map): their names, "player N" for a slot with none.
    Map(Vec<String>),
    /// The players of the map's `mission.json` (a mission map).
    Mission(Vec<String>),
}

impl Owners {
    pub fn names(&self) -> &[String] {
        match self {
            Owners::Map(n) | Owners::Mission(n) => n,
        }
    }

    /// Where the list comes from, for hover text.
    pub fn source(&self) -> &'static str {
        match self {
            Owners::Map(_) => "the map's players (\"Players and teams\")",
            Owners::Mission(_) => "the players of the map's mission (mission.json, the Missions tab)",
        }
    }
}

/// The owners an object of the map `id` can have: the mission's players when the map has a mission, else the map's. One name per
/// entry, so positions stay those `player` counts ("player N" for a mission entry that is not text).
pub fn owners(project: &mut Project, id: &str) -> Owners {
    if let Some(m) = super::nebula::mission_view(project, id) {
        let entries = crate::mission::doc::player_entries(m);
        return Owners::Mission(entries.iter().enumerate().map(|(i, p)| p.as_str().map_or_else(|| format!("player {i}"), str::to_string)).collect());
    }
    let Some(map) = super::project::merged_view(project, id) else { return Owners::Map(vec![]) };
    Owners::Map((0..doc::players(map).len()).map(|i| super::players::player_label(map, i)).collect())
}

/// The edits that keep the owners of `map`'s objects right when player `index` (named `name`) is deleted from the list they point
/// into: an object that takes an owner ([`takes_owner`]) owned by a later player is renumbered; one owned by `index` refuses the
/// delete. Objects that take no owner keep their `player`, which the game ignores.
pub fn renumber_owners(map: &Value, index: usize, name: &str) -> Result<Vec<Edit>, String> {
    let mut edits = Vec::new();
    for (i, o) in doc::objects(map).iter().enumerate() {
        let Some(what) = doc::kind(o).filter(|k| takes_owner(k)) else { continue };
        match doc::object_player(o) {
            Some(p) if p == index as i64 => {
                return Err(format!("{name} owns {what} (objects #{i}): give it to someone else first (select it on the map, \"Belongs to\")"));
            }
            Some(p) if p > index as i64 => edits.push(Edit::set(pointer(&["objects", &i.to_string(), doc::OBJECT_PLAYER_KEY]), json!(p - 1))),
            _ => {}
        }
    }
    Ok(edits)
}

/// The owner of `object` as an index into the owners' list: `None` for nobody (no key, -1, or an index past the list of `count`).
pub fn owner_of(object: &Value, count: usize) -> Option<usize> {
    doc::object_player(object).and_then(|p| usize::try_from(p).ok()).filter(|&p| p < count)
}

/// Sets the owner of object `index` of map `id` (`None`: nobody, written `-1` as the original maps do) as one undo step. Nothing is
/// written when it is already so (a missing key already means nobody).
pub fn set_owner(project: &mut Project, id: &str, index: usize, owner: Option<usize>, names: &[String]) -> Result<(), String> {
    let rel = super::project::map_rel(id)?;
    super::project::open_map(project, id)?;
    let map = super::project::merged_view(project, id).ok_or_else(|| format!("map '{id}' is not open"))?;
    let object = doc::objects(map).get(index).ok_or_else(|| format!("{rel}: no entry {index} in objects"))?;
    if owner_of(object, names.len()) == owner && (owner.is_some() || doc::object_player(object).is_none_or(|p| p < 0)) {
        return Ok(());
    }
    let what = match (doc::kind(object), doc::id(object)) {
        (Some(k), Some(i)) => format!("{k} #{i}"),
        (Some(k), None) => k.to_string(),
        _ => format!("objects {index}"),
    };
    let (value, whom) = match owner {
        Some(p) => (json!(p), names.get(p).cloned().unwrap_or_else(|| format!("player {p}"))),
        None => (json!(-1), "nobody".to_string()),
    };
    let label = format!("Give {what} to {whom}");
    project.do_step(&rel, &label, vec![Edit::set(pointer(&["objects", &index.to_string(), doc::OBJECT_PLAYER_KEY]), value)])
}

/// The plan's label of an object that takes an owner, with the owner's name: `Base_Grant #3 (Navy)`; `None` when the object does not
/// take one or belongs to nobody.
pub fn owned_label(object: &Value, names: &[String], label: &str) -> Option<String> {
    let ty = doc::kind(object)?;
    if !takes_owner(ty) {
        return None;
    }
    let p = owner_of(object, names.len())?;
    Some(format!("{label} ({})", names[p]))
}

/// Adds the owner's name to the plan's label of every object that belongs to someone ([`owned_label`]).
pub fn label_owners(scene: &mut super::view2d::Scene, map: &Value, names: &[String]) {
    for (m, r) in scene.markers.iter_mut().zip(&scene.refs) {
        if r.array() == doc::Array::Objects
            && let Some(o) = doc::objects(map).get(r.index)
            && let Some(l) = owned_label(o, names, &m.label)
        {
            m.label = l;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deleting_a_player_renumbers_and_refuses_only_for_objects_that_take_an_owner() {
        let map = json!({"objects": [
            {"type": "Island_Volcano01", "player": 0},
            {"type": "Base_Fort", "player": 2},
            {"type": "Asteroid_Rock_Armed", "player": 1},
            {"type": "Rock01", "player": 3}
        ]});
        let e = renumber_owners(&map, 0, "A").expect("an island's player is not an owner");
        assert_eq!(e.len(), 2, "the base and the armed asteroid move down; the island and the rock keep theirs");
        assert!(renumber_owners(&map, 1, "B").unwrap_err().contains("owns Asteroid_Rock_Armed"));
        assert!(renumber_owners(&map, 3, "D").unwrap().is_empty());
    }

    #[test]
    fn kinds_go_by_the_retail_names_and_a_wreck_is_the_engines_test() {
        assert_eq!(kind_of("Base_Grant"), Kind::Base);
        assert_eq!(kind_of("Island_Large01"), Kind::Island);
        assert_eq!(kind_of("Island04"), Kind::Island);
        assert_eq!(kind_of("Asteroid_Big_Armed"), Kind::Asteroid);
        assert_eq!(kind_of("Ship_Frigate_Wrecked"), Kind::Wreck);
        assert_eq!(kind_of("Terrain_BlackHole01"), Kind::Other);
        assert!(takes_owner("Base_Grant") && takes_owner("Asteroid_Big_Armed"));
        assert!(!takes_owner("Island_Volcano01") && !takes_owner("Asteroid_Big") && !takes_owner("Rock"));
    }

    #[test]
    fn the_owner_is_an_index_and_minus_one_or_past_the_list_is_nobody() {
        assert_eq!(owner_of(&json!({"player": 1}), 2), Some(1));
        assert_eq!(owner_of(&json!({"player": -1}), 2), None);
        assert_eq!(owner_of(&json!({"player": 5}), 2), None);
        assert_eq!(owner_of(&json!({}), 2), None);
        let names = vec!["Navy".to_string(), "Pirates".to_string()];
        assert_eq!(owned_label(&json!({"type": "Base_A", "player": 1}), &names, "Base_A #3").as_deref(), Some("Base_A #3 (Pirates)"));
        assert_eq!(owned_label(&json!({"type": "Base_A", "player": -1}), &names, "Base_A #3"), None);
        assert_eq!(owned_label(&json!({"type": "Rock", "player": 0}), &names, "Rock #3"), None, "a rock takes no owner");
    }
}
