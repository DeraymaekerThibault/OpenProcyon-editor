//! Ships placed on a skirmish map (`ships`): the set fleets of a map that is not open (`assemble` false), where the lobby gives each
//! player the ships the map places for it. "Add ship" in the Maps tab asks for the owner (a player of the map) and the class (a ship
//! of your game or the mod, the list the Missions tab offers) before it places one; the plan shows each with its owner, and it is
//! selected, moved and deleted like any other entry ([`super::view2d`], [`super::project`]). Names no map key: that is [`super::doc`].
//!
//! What the engine does with them (the pinned engine, `menu/skirmish.rs` `new_slots` and `placed_fleet`, `scenario/spawn.rs`): a historical
//! map's slot gets the ships whose `player` is its index, placed at their `pos` and turned to the player's `forward`; a class the
//! game does not have is dropped. A mission's ships are in its `mission.json` (`campaign.rs`), never the map's: a map with a mission
//! refuses "Add ship" here.

use super::doc::{self, Array};
use super::project as maps;
use super::view2d::{self, Scene};
use crate::project::Project;
use serde_json::Value;

/// Why "Add ship" cannot place a ship now, or `None` when it can: `mission` says the map has a mission, `owner` is the player picked
/// (an index into the map's `players`), `ty` the class picked, `types` the classes your game and the mod have.
pub fn add_refusal(map: &Value, mission: bool, owner: Option<usize>, ty: Option<&str>, types: &[String]) -> Option<String> {
    if mission {
        return Some("This map has a mission: its ships are the mission's (Missions tab). The game reads a map's ships only in a skirmish.".into());
    }
    let players = doc::players(map).len();
    if players == 0 {
        return Some("The map has no players yet: add one with \"Player\" first.".into());
    }
    match owner {
        None => return Some("Pick whose ship it is first (the owner list beside it).".into()),
        Some(p) if p >= players => return Some(format!("The map has no player {p}: pick the owner again.")),
        Some(_) => {}
    }
    match ty.filter(|t| !t.is_empty()) {
        None if types.is_empty() => Some("No ship class found in your game or the mod: import your game first.".into()),
        None => Some("Pick the ship's type first (the type list beside it).".into()),
        Some(t) if !types.iter().any(|x| x == t) => Some(format!("'{t}' is no ship of your game or the mod: pick the type again.")),
        Some(_) => None,
    }
}

/// Places a ship of class `ty` for player `owner` of map `id` at `at` (x, y; on the sailing plane) as one undo step, written whole
/// ([`doc::new_ship`], the next free id), and returns its index in `ships`. Refused, with [`add_refusal`]'s reason, without an owner
/// or a type, on a map with a mission, or where [`maps::add_entry`] refuses (a map that extends another).
pub fn add_ship(project: &mut Project, id: &str, owner: Option<usize>, ty: Option<&str>, at: [f32; 2]) -> Result<usize, String> {
    maps::open_map(project, id)?;
    let mission = super::nebula::mission_view(project, id).is_some();
    let types = crate::mission::ships::ship_types(project);
    let map = maps::merged_view(project, id).ok_or_else(|| format!("map '{id}' is not open"))?;
    if let Some(why) = add_refusal(map, mission, owner, ty, &types) {
        return Err(why);
    }
    let (Some(owner), Some(ty)) = (owner, ty) else { unreachable!("add_refusal asks for both") };
    let pos = [view2d::short_f64(f64::from(at[0])), view2d::short_f64(f64::from(at[1])), 0.0];
    maps::add_entry(project, id, Array::Ships, doc::new_ship(ty, owner, pos))
}

/// Adds the owner's name to the plan's label of every placed ship: `Ship_A #3 (Alpha)`; "player N" for a player with no name, and
/// "nobody" for an owner the map does not have.
pub fn label_owners(scene: &mut Scene, map: &Value) {
    let count = doc::players(map).len();
    for (m, r) in scene.markers.iter_mut().zip(&scene.refs) {
        if r.array() == Array::Ships
            && let Some(s) = doc::ships(map).get(r.index)
        {
            let whose = doc::ship_player(s).map(|p| p as usize).filter(|&p| p < count).map_or_else(|| "nobody".to_string(), |p| super::players::player_label(map, p));
            m.label = format!("{} ({whose})", m.label);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_refusal_asks_for_owner_then_type_and_a_mission_map_refuses() {
        let map = json!({"players": [{"name": "A"}, {"name": "B"}]});
        let types = vec!["Ship_A".to_string()];
        assert!(add_refusal(&json!({}), false, Some(0), Some("Ship_A"), &types).unwrap().contains("no players"));
        assert!(add_refusal(&map, false, None, Some("Ship_A"), &types).unwrap().contains("whose ship"));
        assert!(add_refusal(&map, false, Some(2), Some("Ship_A"), &types).unwrap().contains("no player 2"));
        assert!(add_refusal(&map, false, Some(1), None, &types).unwrap().contains("type"));
        assert!(add_refusal(&map, false, Some(1), Some("Ship_Z"), &types).unwrap().contains("Ship_Z"));
        assert!(add_refusal(&map, true, Some(1), Some("Ship_A"), &types).unwrap().contains("mission"));
        assert_eq!(add_refusal(&map, false, Some(1), Some("Ship_A"), &types), None);
    }

    #[test]
    fn the_plan_labels_a_ship_with_its_owner() {
        let map = json!({"players": [{"name": "A"}, {}], "ships": [{"id": 1, "type": "S", "player": 1, "pos": [0, 0, 0]}, {"id": 2, "type": "S", "player": 7, "pos": [0, 0, 0]}]});
        let mut scene = view2d::build_scene(&map);
        label_owners(&mut scene, &map);
        let labels: Vec<&str> = scene.markers.iter().map(|m| m.label.as_str()).collect();
        assert_eq!(labels, ["S #1 (player 1)", "S #2 (nobody)"]);
    }
}
