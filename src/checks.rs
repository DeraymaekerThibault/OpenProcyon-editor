//! The engine's `--check-mission`, in-process: `authoring::check_mission` on the edited mission, map and media ([`run`]), and
//! `authoring::check_mission_in`, which also looks up the ships, sounds and pictures they name as `--check-mission` does ([`run_in`]).
//! Findings carry their location as data (`file`, `rule_index`, `list`, `item`, `field`), so nothing here reads the printed text.

use std::rc::Rc;

use serde_json::Value;

pub use openprocyon::authoring::{Finding, Level};
use openprocyon::authoring::{MissionLookups, check_mission_in};

use crate::project::Project;

/// The engine's rule check of a mission, map and media in memory, nothing looked up.
pub fn run(mission: &Value, map: &Value, media: &Value) -> Vec<Finding> {
    mod_own(openprocyon::authoring::check_mission(mission, map, media, false))
}

/// `--check-mission` of map `id` on its documents in memory (`authoring::check_mission_in`): the rules file is a mission
/// (`mission.json`, `skirmish` false) or a skirmish map's `script.json` (`skirmish` true: the engine names that file in its findings
/// and does not ask for a `media.json`). Ships, sounds and pictures are looked up in `project` as the engine looks them up, its ship
/// classes not saved yet included; a `Value::Null` map or media is a missing file, as `--check-mission` reports it.
pub fn run_in(project: &Project, id: &str, rules: &Value, map: &Value, media: &Value, skirmish: bool) -> Vec<Finding> {
    mod_own(check_mission_in(&lookups(project), id, rules, map, media, skirmish, &crate::ships_panel::project_ship_ids(project)))
}

/// What [`run_in`]'s findings depend on besides the documents: the project's overlay build ([`Project::overlay_key`]: its ships,
/// sounds and pictures) and its ship classes (unsaved ones included). A cached check is made again when it changes.
pub type LookupKey = ((String, u64), Vec<String>);

pub fn lookup_key(project: &Project) -> LookupKey {
    (project.overlay_key(), crate::ships_panel::project_ship_ids(project))
}

/// The engine's lookups in the project's overlay, memoised by its overlay build ([`Project::overlay_key`]) and whether it has an
/// import: making them scans the sounds (over a thousand in a retail import), and an edit does not change them.
fn lookups(project: &Project) -> Rc<MissionLookups> {
    thread_local! {
        static MEMO: crate::memo::Memo<((String, u64), bool), Rc<MissionLookups>> = Default::default();
    }
    let imported = project.import.is_some();
    MEMO.with(|m| m.get((project.overlay_key(), imported), || Rc::new(MissionLookups::new(&project.root, imported))))
}

/// `found` without the warnings the base game's own files have too (`Finding::inherited`; `check_mission` sets none, `check_mod` does):
/// those are not the mod's and never block anything.
pub fn mod_own(found: Vec<Finding>) -> Vec<Finding> {
    found.into_iter().filter(|f| !f.inherited).collect()
}

/// The findings for one condition or action (`list` "conditions" / "actions", `index` in it) of rule `rule` (its index in `rules`),
/// nested conditions included (they belong to the item that holds them).
pub fn for_item<'a>(problems: &'a [Finding], rule: usize, list: &str, index: usize) -> Vec<&'a Finding> {
    problems.iter().filter(|p| p.rule_index == Some(rule) && p.list.as_deref() == Some(list) && p.item == Some(index)).collect()
}

/// The findings about rule `rule` as a whole (not one of its conditions or actions).
pub fn for_rule(problems: &[Finding], rule: usize) -> Vec<&Finding> {
    problems.iter().filter(|p| p.rule_index == Some(rule) && p.item.is_none()).collect()
}

#[cfg(test)]
pub(crate) mod tests {
    #[test]
    fn inherited_findings_are_dropped_from_the_mods_own() {
        let mut base = Finding::new(Level::Warning, "", "", "", "base");
        base.inherited = true;
        let own = Finding::new(Level::Warning, "", "", "", "own");
        let kept = super::mod_own(vec![base, own]);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].message, "own");
    }

    use super::*;

    /// The committed worked example (`tests/fixtures/gates`, the engine's `gate-ambush`): (mission, map, media). Only meaningful when
    /// running from a checkout.
    pub(crate) fn gates_fixture() -> (Value, Value, Value) {
        let at = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/gates/maps/gate_ambush");
        let read = |f: &str| serde_json::from_slice::<Value>(&std::fs::read(at.join(f)).unwrap()).unwrap();
        (read("mission.json"), read("map.json"), read("media.json"))
    }

    #[test]
    fn the_worked_example_has_no_errors() {
        let (mission, map, media) = gates_fixture();
        let p = run(&mission, &map, &media);
        assert!(p.iter().all(|p| p.level != Level::Error), "{p:?}");
    }

    #[test]
    fn a_broken_volume_name_is_a_problem_on_that_field() {
        let (mut mission, map, media) = gates_fixture();
        mission["rules"][1]["conditions"][0]["Volume Name"] = "Gate Aera".into();
        let p = run(&mission, &map, &media);
        let hit = p.iter().find(|p| p.field == "Volume Name").unwrap_or_else(|| panic!("no problem: {p:?}"));
        assert_eq!(hit.level, Level::Error);
        assert_eq!(hit.suggestion.as_deref(), Some("Gate Area"), "the near miss as data");
        assert_eq!((hit.rule_index, hit.list.as_deref(), hit.item), (Some(1), Some("conditions"), Some(0)));
        assert_eq!(for_item(&p, 1, "conditions", 0).len(), 1);
        assert!(for_item(&p, 1, "conditions", 1).is_empty());
        assert!(for_item(&p, 0, "conditions", 0).is_empty());
        assert!(for_rule(&p, 1).is_empty());
    }
}
