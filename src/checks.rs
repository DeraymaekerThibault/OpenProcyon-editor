//! The engine's `--check-mission`, in-process: `authoring::check_mission` on the edited mission, map and media ([`run_in`]: and the
//! engine's lookup of the ships, sounds and pictures they name). Findings carry their
//! location as data (`rule_index`, `list`, `item`, `field`), so nothing here reads the printed text.

use serde_json::Value;

pub use openprocyon::authoring::{Finding, Level};
use openprocyon::rules::refs::{Lookups, check_references};

use crate::project::Project;

pub fn run(mission: &Value, map: &Value, media: &Value) -> Vec<Finding> {
    run_rules(mission, map, media, false)
}

/// [`run`] for a rules file that is a mission (`skirmish` false) or a skirmish map's `script.json` (`skirmish` true: the engine then
/// reports a campaign-only Type as an error, as `--check-mission` does for a script).
pub fn run_rules(rules: &Value, map: &Value, media: &Value, skirmish: bool) -> Vec<Finding> {
    mod_own(openprocyon::authoring::check_mission(rules, map, media, skirmish))
}

/// [`run_rules`] plus what `--check-mission` also looks up (the engine's `rules::cli::check_map_in`): the ship classes, sounds and
/// backdrop picture the rules of map `id` name, found in `project` (its overlay, and its ship classes not saved yet). As the engine
/// does, ships and sounds are looked up only with imported assets (`--check-mod`), ships only when the overlay has a `ships/` folder
/// and sounds only when it has a `sound/` folder. A sound is found as the game finds it (`audio::sound`): by name in the sound
/// index, else at `sound/<name>.ogg`.
pub fn run_in(project: &Project, id: &str, rules: &Value, map: &Value, media: &Value, skirmish: bool) -> Vec<Finding> {
    let root = &project.root;
    let imported = project.import.is_some();
    let ships = crate::ships_panel::project_ship_ids(project);
    let sounds = sound_names(project);
    let ship = |c: &str| ships.iter().any(|s| s == c);
    let sound = |f: &str| {
        let f = f.to_lowercase();
        sounds.contains(&f) || root.join(format!("sound/{f}.ogg")).is_file()
    };
    let picture = |f: &str| root.join("maps").join(id).join(f).is_file();
    let look = Lookups {
        ship: (imported && root.join("ships").is_dir()).then_some(&ship as &dyn Fn(&str) -> bool),
        sound: (imported && root.join("sound").is_dir()).then_some(&sound as &dyn Fn(&str) -> bool),
        picture: Some(&picture),
    };
    let mut found = openprocyon::authoring::check_mission(rules, map, media, skirmish);
    found.extend(check_references(rules, map, media, &look));
    mod_own(found)
}

/// What [`run_in`]'s findings depend on besides the documents: the project's overlay build ([`Project::overlay_key`]: its ships,
/// sounds and pictures) and its ship classes (unsaved ones included). A cached check is made again when it changes.
pub type LookupKey = ((String, u64), Vec<String>);

pub fn lookup_key(project: &Project) -> LookupKey {
    (project.overlay_key(), crate::ships_panel::project_ship_ids(project))
}

/// The sound names of the project's overlay (the engine's `data::AssetIndex::scan_sounds`, lower case), memoised by its overlay
/// build ([`Project::overlay_key`]): a retail import has over a thousand sounds, and an edit does not change them.
fn sound_names(project: &Project) -> std::rc::Rc<std::collections::HashSet<String>> {
    thread_local! {
        static MEMO: crate::memo::Memo<(String, u64), std::rc::Rc<std::collections::HashSet<String>>> = Default::default();
    }
    MEMO.with(|m| m.get(project.overlay_key(), || std::rc::Rc::new(openprocyon::data::AssetIndex::scan_sounds(&project.root).into_keys().collect())))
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
