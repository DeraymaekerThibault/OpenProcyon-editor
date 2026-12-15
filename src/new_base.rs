//! "New base" (the Ships tab): an armed base of the mod's own, from a scenery model of the mod's own. A base on a map is a scenery type
//! and a ship class of the same name with no model of its own: the engine takes its layers and hardpoints from the scenery model its
//! `scene` names (the engine's docs/modding.md "A base from its scenery model"). What is made here:
//!
//! - the scenery model, `models/scenery/<Type>.glb`, with its `data/collision.json` entry made by the engine (the scenery browser's
//!   "Import scenery model", [`crate::map::browser::import_model_as`]); or a model the mod already has under the base's name;
//! - `ships/<Type>/ship.json`: `scene` (the model), `race`, `points`, `skirmish`, the required fields the schema gives a default and
//!   `core_hp` as the engine's loader fills it in, as a new ship from a model gets ([`crate::ships_panel::with_loader_core_hp`]);
//!   and the kind keys that make it an owned, armed base where its name does not say so already (`ClassKind::fill`).
//!
//! Guns and boarding points are added in the 3D ship view (it draws the base's scenery model), dock points in the Maps tab's 3D view
//! ("Scenery points"); the base is placed from the scenery browser with an owner ([`crate::map::owner::place_scenery`]).

use crate::map::{browser, docks};
use crate::project::Project;
use crate::ships_panel::{class_model, form_schema, new_ship_refusal, ship_rel, with_loader_core_hp};
use bevy_egui::egui;
use openprocyon::authoring::{ClassKind, SceneryKind};
use serde_json::json;
use std::path::Path;

/// What a new base is: an armed base that takes an owner.
const BASE: ClassKind = ClassKind { kind: SceneryKind::Base, takes_owner: true, armed: true };

/// Why "New base" refuses the name `name` and the race `race`, if it does: no name, one that cannot be a file name, or no race (one
/// of the engine's, [`new_ship_refusal`]).
pub fn base_refusal(name: &str, race: &str) -> Option<String> {
    let name = name.trim();
    if name.is_empty() {
        return Some("Type the base's name first.".into());
    }
    if let Err(e) = browser::check_model_name(name) {
        return Some(e);
    }
    new_ship_refusal(race).map(|w| if race.trim().is_empty() { "Pick the base's race first: it picks its crew's faces and voices.".into() } else { w.into() })
}

/// The mod's own scenery models a new base can be made of: those your game does not have and that no ship class has yet.
pub fn own_base_models(project: &Project) -> Vec<String> {
    let game = project.import.as_deref().map(crate::map::catalogue::scene_files_in).unwrap_or_default();
    crate::map::catalogue::scenery_models_in(&project.dir).into_iter().filter(|s| !game.contains(s) && !class_exists(project, s)).collect()
}

fn class_exists(project: &Project, id: &str) -> bool {
    let rel = ship_rel(id);
    project.doc(&rel).is_some_and(|d| !d.edited.is_null()) || project.root.join(&rel).exists() || project.dir.join("ships").join(id).exists()
}

/// Makes the base `name` of race `race`: with `model`, that file is imported as the base's scenery model (copied to
/// `models/scenery/<name>.glb` with its collision, [`browser::import_model_as`]); without, the mod's own model of that name is used
/// (one of [`own_base_models`]) and given a collision entry when it has none. Then `ships/<name>/ship.json` is opened, saved with the
/// next save. Refused, with nothing written, for a name or race [`base_refusal`] refuses, a name a ship class has already, no model,
/// and a model the engine cannot load as the base's hull or that the import refuses.
pub fn new_base(project: &mut Project, name: &str, race: &str, model: Option<&Path>) -> Result<(), String> {
    let name = name.trim();
    if let Some(why) = base_refusal(name, race) {
        return Err(why);
    }
    if class_exists(project, name) {
        return Err(format!("{name}: a ship class of that name exists already"));
    }
    let bytes = match model {
        Some(file) => std::fs::read(file).map_err(|e| format!("{}: cannot be read: {e}", file.display()))?,
        None => {
            let own = own_base_models(project).iter().any(|s| s == name);
            let path = own.then(|| class_model(project, name, &json!({"scene": name}))).flatten().ok_or_else(|| {
                format!("No model for {name}: pick its scenery model (.glb) here, or import one named {name} first (Maps tab, Scenery..., \"Import scenery model\").")
            })?;
            let bytes = std::fs::read(&path).map_err(|e| format!("{}: cannot be read: {e}", path.display()))?;
            // as the import refuses it: a copy of one of your game's models is no model of the mod's own
            if let Some(import) = project.import.as_deref() {
                let mut files = std::collections::HashMap::new();
                crate::map::view3d::walk_glb(&import.join("models"), 0, &mut files);
                if let Some(p) = crate::ships_panel::identical_file(&bytes, files.values()) {
                    let other = p.file_stem().and_then(|s| s.to_str()).unwrap_or("?");
                    return Err(format!("{name}.glb is identical to your game's own model {other}: use a model you made."));
                }
            }
            bytes
        }
    };
    // the class first: a model the engine cannot load as the base's hull is refused before anything is written
    let schema = form_schema(crate::project_panel::schema_named("ship.schema.json"));
    let initial = crate::form::model::with_required_defaults(&schema, json!({"scene": name, "race": race.trim(), "points": 0, "skirmish": false}));
    let mut initial = with_loader_core_hp(name, &bytes, &browser::model_rel(name), initial)?;
    BASE.fill(name, &mut initial);
    match model {
        Some(file) => _ = browser::import_model_as(project, file, name)?,
        None if !has_collision(project, name) => {
            let edits = docks::collision_edits(name, &bytes).map_err(|e| format!("{name}.glb gives no collision ({e}): nothing was made."))?;
            project.do_step(docks::COLLISION, &format!("Generate collision of {name}"), edits)?;
        }
        None => {}
    }
    project.open_new_doc(&ship_rel(name), None, initial).map(|_| ())
}

/// Whether `data/collision.json` (the open document, else the overlay's file) has an entry for `ty`.
fn has_collision(project: &Project, ty: &str) -> bool {
    project.view(docks::COLLISION).get(ty).is_some_and(|v| !v.is_null())
}

// ---------------------------------------------------------------- the dialog

/// What the "New base..." section of the Ships tab holds while it is filled in.
#[derive(Default)]
pub struct Form {
    pub name: String,
    pub race: String,
    /// Whether the mod has a model of the name typed ([`own_base_models`] walks the models: asked again only when the project or
    /// the name changes): the project's revision, the name and the answer.
    has_own: Option<(u64, String, bool)>,
}

/// The "New base..." section: name, race, then the model (one of the mod's own of that name, or a file picked now). Returns the
/// base made (its id) or why not, when a button was clicked.
pub fn ui(ui: &mut egui::Ui, form: &mut Form, project: &mut Project) -> Option<Result<String, String>> {
    let mut out = None;
    egui::CollapsingHeader::new("New base...").default_open(false).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label("Name").on_hover_text("The base's type, a name of your own (the game's bases are named Base_...)");
            ui.add(egui::TextEdit::singleline(&mut form.name).hint_text("Base_...").desired_width(140.0));
        });
        ui.horizontal(|ui| {
            ui.label("Race").on_hover_text("Picks the base's crew faces and voices and its HUD");
            let shown = if form.race.is_empty() { "(pick a race)".to_string() } else { form.race.clone() };
            egui::ComboBox::from_id_salt("new-base-race").selected_text(shown).show_ui(ui, |ui| {
                for race in crate::ships_panel::new_ship_races() {
                    ui.selectable_value(&mut form.race, race.to_string(), race);
                }
            });
        });
        let why_not = base_refusal(&form.name, &form.race);
        let name = form.name.trim().to_string();
        let has_own = match &form.has_own {
            Some((rev, n, has)) if *rev == project.revision() && *n == name => *has,
            _ => {
                let has = own_base_models(project).contains(&name);
                form.has_own = Some((project.revision(), name.clone(), has));
                has
            }
        };
        let use_own = egui::Button::new(format!("Use the mod's model {name}"));
        let own_refusal = why_not.clone().or_else(|| (!has_own).then(|| format!("The mod has no scenery model named {name}: pick one with the button below.")));
        if crate::layout::add_unless(ui, own_refusal.as_deref(), use_own)
            .on_hover_text("Makes the base of the scenery model of that name the mod already has (\"Import scenery model\" in the Maps tab's scenery list)")
            .clicked()
        {
            out = Some(new_base(project, &name, &form.race, None).map(|()| name.clone()));
        }
        let import = egui::Button::new("New base from your own model (.glb)...");
        if crate::layout::add_unless(ui, why_not.as_deref(), import)
            .on_hover_text(
                "Pick a binary glTF (.glb) you made: it becomes the base's scenery model (models/scenery/<name>.glb) with its collision, and \
                 ships/<name>/ship.json is made for it. A model identical to one of the game's is refused",
            )
            .clicked()
            && let Some(file) = rfd::FileDialog::new().add_filter("glTF binary", &["glb"]).pick_file()
        {
            out = Some(new_base(project, &name, &form.race, Some(&file)).map(|()| name.clone()));
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ship_view::points::Kind;
    use crate::ship_view::{ShipView, test_glb};
    use openprocyon::authoring::{HardpointKind, Level};
    use serde_json::Value;
    use std::path::PathBuf;

    /// A synthetic base (no game content: an empty ship class and a guns table with one gun) and an empty mod, under a fresh folder.
    fn setup(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!("ope-new-base-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (assets, m) = (root.join("assets"), root.join("mod"));
        let put = |p: PathBuf, v: Value| {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, v.to_string()).unwrap();
        };
        put(assets.join("ships/Ship_T/ship.json"), json!({}));
        put(assets.join("ships/Ship_T/geometry.json"), json!({}));
        put(assets.join("data/weapons/guns.json"), json!({"Gun_T": {"Mount Type": "Medium Mount"}}));
        put(assets.join("data/weapons/bullets.json"), json!({}));
        put(m.join("mod.json"), json!({"id": "new_base_test"}));
        (root, assets, m)
    }

    /// The synthetic model with its mesh renamed, as a file `name` under `root/src`.
    fn model_file(root: &Path, name: &str) -> PathBuf {
        let mut model = test_glb::synthetic();
        let at = model.windows(9).position(|w| w == b"Hull_Main").unwrap();
        model[at..at + 9].copy_from_slice(b"Hull_Fort");
        let file = root.join("src").join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, model).unwrap();
        file
    }

    #[test]
    fn a_base_made_edited_and_placed_through_the_actions_passes_the_engines_check() {
        let (root, assets, m) = setup("done");
        let mut p = Project::open(&m, Some(assets.clone())).unwrap();
        // the scenery model, imported as the scenery browser does (with its collision)
        assert_eq!(browser::import_model(&mut p, &model_file(&root, "Base_Fort.glb")).unwrap(), "Base_Fort");
        assert_eq!(own_base_models(&p), ["Base_Fort"]);
        new_base(&mut p, "Base_Fort", "Pirate", None).unwrap();
        let class = p.doc(&ship_rel("Base_Fort")).unwrap().edited.clone();
        assert_eq!((class["scene"].as_str(), class["race"].as_str()), (Some("Base_Fort"), Some("Pirate")));
        assert!(class["core_hp"].as_f64().is_some_and(|v| v > 0.0), "{class}");
        assert!(own_base_models(&p).is_empty(), "the model has its class now");

        // the 3D ship view opens it, drawn with its scenery model
        let line = |f: &openprocyon::authoring::Finding| format!("{:?} {}: {}: {}", f.level, f.file, f.path, f.message);
        let (mut view, mut link) = (ShipView::default(), crate::ships_panel::Linked::default());
        crate::ships_panel::show_in_3d(&p, "Base_Fort", &mut view, &mut link).unwrap();
        assert!(view.facts.as_ref().is_some_and(|f| f.layers.iter().any(|l| l.name == "Hull_Fort")), "the scenery model is drawn");

        // a map with a player. A base with no guns, or with no class, is plain scenery to the game, which only warns: it is placed,
        // of nobody, and the mod check has the engine's warnings about it and nothing else
        crate::map::project::new_map(&mut p, "fortmap").unwrap();
        crate::map::players::add_player(&mut p, "fortmap", None, Some([0.0, 0.0])).unwrap();
        let t = crate::map::catalogue::scan(&p.root).find("Base_Fort").cloned().expect("the browser lists the base");
        let bare = crate::map::catalogue::SceneryType { name: "Base_Bare".into(), ..Default::default() };
        let gunless = crate::map::owner::place_scenery(&mut p, "fortmap", &t, [100.0, 50.0], None).unwrap();
        crate::map::owner::place_scenery(&mut p, "fortmap", &bare, [-100.0, 50.0], None).unwrap();
        let map = crate::map::project::merged_view(&p, "fortmap").unwrap().clone();
        assert_eq!(map["objects"][gunless]["player"], json!(-1), "nobody, as the original maps write it");
        assert!(crate::map::owner::place_refusal(&mut p, "fortmap", "Base_Fort", Some(9)).is_some_and(|e| e.contains("not one of")), "an owner out of range stays refused");
        assert!(p.save().errors.is_empty());
        let found = openprocyon::authoring::check_mod(&m, Some(&assets));
        let errors: Vec<String> = found.iter().filter(|f| f.level == Level::Error).map(line).collect();
        assert!(errors.is_empty(), "{errors:#?}");
        let mut about: Vec<String> = found.iter().filter(|f| f.file.contains("fortmap")).map(|f| f.message.clone()).collect();
        about.sort();
        assert_eq!(about.len(), 2, "{about:#?}");
        assert!(about.iter().any(|w| w.contains("'Base_Bare' is no ship class")) && about.iter().any(|w| w.contains("'Base_Fort' has no `guns`")), "{about:#?}");
        p.undo();
        p.undo();

        // a gun mount (gun picked first) and a boarding point, through the view's actions and into the undo stack
        view.new_gun = "Gun_T".into();
        view.arm(Some(Kind::Gun));
        view.place_at(Kind::Gun, [0.0, 1.0, 0.5]);
        view.arm(Some(Kind::Boarding));
        view.place_at(Kind::Boarding, [1.0, 0.5, 0.25]);
        assert_eq!(view.selected, Some((Kind::Boarding, "point 1".to_string())), "{}", view.status);
        assert_eq!(crate::ships_panel::sync_view(&mut p, &mut view, &link), None);
        let class = p.doc(&ship_rel("Base_Fort")).unwrap().edited.clone();
        assert_eq!(class["boarding"], json!([[1.0, 0.5, 0.25]]));

        // armed now: refused without an owner, then placed with one; it gets an id
        let err = crate::map::owner::place_scenery(&mut p, "fortmap", &t, [100.0, 50.0], None).unwrap_err();
        assert!(err.contains("Pick whom"), "{err}");
        let at = crate::map::owner::place_scenery(&mut p, "fortmap", &t, [100.0, 50.0], Some(0)).unwrap();
        let map = crate::map::project::merged_view(&p, "fortmap").unwrap().clone();
        let placed = &map["objects"][at];
        assert_eq!((placed["type"].as_str(), placed["scene"].as_str(), placed["player"].as_i64()), (Some("Base_Fort"), Some("Base_Fort"), Some(0)));
        assert!(placed["id"].as_i64().is_some(), "{placed}");

        let report = p.save();
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        let found = openprocyon::authoring::check_mod(&m, Some(&assets));
        let errors: Vec<String> = found.iter().filter(|f| f.level == Level::Error).map(line).collect();
        assert!(errors.is_empty(), "{errors:#?}");
        let about: Vec<String> = found.iter().filter(|f| f.message.contains("base") || f.message.contains("Base_Fort") || f.file.contains("Base_Fort")).map(line).collect();
        assert!(about.is_empty(), "no warning about the base: {about:#?}");

        // the engine's loader sees the gun and the boarding point
        let ship = openprocyon::authoring::resolved_ship(&m, "Base_Fort").unwrap();
        assert!(ship.mounts.iter().any(|g| g.gun == "Gun_T"), "{:?}", ship.mounts);
        assert!(ship.hardpoints.iter().any(|h| h.kind == HardpointKind::Boarding && h.pos == [1.0, 0.5, 0.25]), "{:?}", ship.hardpoints);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_game_style_base_is_drawn_with_its_scenery_model_but_takes_no_points_from_it() {
        let (root, assets, m) = setup("geometry");
        let put = |p: PathBuf, v: &[u8]| {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, v).unwrap();
        };
        // as your game's bases are: geometry.json and a scene, no model.glb; the engine takes their points from their own folder
        put(assets.join("ships/Base_Old/ship.json"), br#"{"scene": "Base_Old", "guns": {"Tower_1": {"gun": "G", "pos": [1, 2, 3], "rot": [0, 0, 0], "arc_deg": 90}}}"#);
        put(assets.join("ships/Base_Old/geometry.json"), br#"{"Hull_Fort": {"aabb": [[0, 0, 0], [1, 1, 1]], "tris": []}}"#);
        let scenery = assets.join("models/scenery/Base_Old.glb");
        put(scenery.clone(), &std::fs::read(model_file(&root, "Base_Old.glb")).unwrap());
        let mut p = Project::open(&m, Some(assets.clone())).unwrap();
        p.open_doc(&ship_rel("Base_Old")).unwrap();
        let loaded = crate::ships_panel::loaded_from_project(&p, "Base_Old").unwrap();
        // drawn with its scenery model (it was drawn with nothing before)...
        let facts = loaded.facts.as_ref().expect("the scenery model is drawn");
        assert!(loaded.glb.as_ref().is_some_and(|g| g.ends_with("models/scenery/Base_Old.glb")), "{:?}", loaded.glb);
        // its layers are its geometry.json's, as the engine takes them
        assert_eq!(facts.layers.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["Hull_Fort"]);
        assert!(loaded.backdrop.iter().all(|l| l.name != "Hull_Fort"));
        // ...but the model's own nodes are no points of it: they are its ship.json's
        assert!(facts.points.is_empty() && !openprocyon::authoring::read_model(&std::fs::read(&scenery).unwrap()).unwrap().points.is_empty(), "the test model has nodes");
        let hp = crate::ship_view::points::hardpoints(&loaded.ship, loaded.facts.as_ref());
        assert_eq!(hp.iter().map(|h| (h.label.as_str(), h.pos)).collect::<Vec<_>>(), [("Tower_1", [1.0, 2.0, 3.0])], "{hp:?}");
        // a mod with its own copy of the scenery model (but not the game's geometry.json) gives it no points either
        drop(p);
        put(m.join("models/scenery/Base_Old.glb"), &std::fs::read(&scenery).unwrap());
        let mut p = Project::open(&m, Some(assets.clone())).unwrap();
        p.open_doc(&ship_rel("Base_Old")).unwrap();
        let loaded = crate::ships_panel::loaded_from_project(&p, "Base_Old").unwrap();
        assert!(loaded.facts.as_ref().is_some_and(|f| !f.layers.is_empty() && f.points.is_empty()), "{:?}", loaded.glb);
        // with no mod open too (the game's own base, read-only)
        let (mut view, mut link) = (ShipView::default(), crate::ships_panel::Linked::default());
        crate::ships_panel::load_by_id(None, Some(&assets), "Base_Old", &mut view, &mut link).unwrap();
        assert!(view.facts.as_ref().is_some_and(|f| f.layers.iter().any(|l| l.name == "Hull_Fort") && f.points.is_empty()), "{}", view.status);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn new_base_is_refused_for_no_name_no_race_or_no_model_and_writes_nothing() {
        let (root, assets, m) = setup("refused");
        let mut p = Project::open(&m, Some(assets.clone())).unwrap();
        let file = model_file(&root, "fort.glb");
        for (name, race, want) in [("", "Navy", "name"), ("Base_Fort", "", "race")] {
            let err = new_base(&mut p, name, race, Some(&file)).unwrap_err();
            assert!(err.contains(want), "{name}/{race}: {err}");
            assert_eq!(base_refusal(name, race), Some(err));
        }
        assert!(base_refusal("Base_Fort", "Navy").is_none());
        assert!(base_refusal("Fort", "Navy").is_none(), "any name: the kind keys make it a base");
        let err = new_base(&mut p, "Base_Fort", "Navy", None).unwrap_err();
        assert!(err.contains("No model"), "{err}");
        assert!(!m.join("models").exists() && !m.join("ships").exists() && p.dirty_rels().is_empty(), "nothing made");
        // with a model picked in the same step it is made: the model under the base's name, its collision and its class
        new_base(&mut p, "Base_Fort", "Navy", Some(&file)).unwrap();
        assert!(m.join(browser::model_rel("Base_Fort")).is_file());
        assert!(p.doc(docks::COLLISION).is_some_and(|d| d.edited["Base_Fort"].is_object()));
        assert!(p.doc(&ship_rel("Base_Fort")).is_some());
        assert!(new_base(&mut p, "Base_Fort", "Navy", Some(&file)).unwrap_err().contains("exists already"));
        // the name says it is a base: no kind keys; a free name gets them, and the engine reads both as an owned, armed base
        new_base(&mut p, "Fort", "Navy", Some(&file)).unwrap();
        for id in ["Base_Fort", "Fort"] {
            let class = p.doc(&ship_rel(id)).unwrap().edited.clone();
            assert_eq!(class.get("kind").is_some(), id == "Fort", "{class}");
            assert_eq!(openprocyon::authoring::class_kind(&p.root, id, &class), BASE, "{id}");
        }
        // the mod's own model of that name, when it is a copy of one of your game's, is refused as the import refuses it
        let copy = std::fs::read(&file).unwrap();
        for dir in [assets.join("models/scenery/Game_Fort.glb"), m.join("models/scenery/Base_Copy.glb")] {
            std::fs::create_dir_all(dir.parent().unwrap()).unwrap();
            std::fs::write(dir, &copy).unwrap();
        }
        assert!(new_base(&mut p, "Base_Copy", "Navy", None).unwrap_err().contains("identical"));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A base under a name the engine's name rule does not read as a base's: its kind keys make it one everywhere the editor and the
    /// engine look (the Bases group, the scenery browser's owner, placing, the mod check).
    #[test]
    fn a_base_under_a_free_name_is_a_base_everywhere() {
        let (root, assets, m) = setup("free-name");
        let mut p = Project::open(&m, Some(assets.clone())).unwrap();
        new_base(&mut p, "Fort", "Navy", Some(&model_file(&root, "fort.glb"))).unwrap();
        let rel = ship_rel("Fort");
        p.do_edits(&rel, "Add a gun", vec![crate::edit::Edit::set("/guns", json!({"M1": {"gun": "Gun_T", "arc_deg": 90, "pos": [0, 1, 0.5], "rot": [0, 0, 0]}}))]).unwrap();
        // unsaved, the scenery browser already offers it as a base that takes an owner (the Maps tab's catalogue, as edited)
        let mut cat = crate::map::catalogue::scan(&p.root);
        assert!(!cat.kind("Fort").takes_owner, "the overlay has no class yet");
        browser::kinds_as_edited(&mut cat, &p);
        assert_eq!((cat.kind("Fort").kind, cat.kind("Fort").takes_owner), (SceneryKind::Base, true));
        crate::map::project::new_map(&mut p, "fortmap").unwrap();
        crate::map::players::add_player(&mut p, "fortmap", None, Some([0.0, 0.0])).unwrap();
        assert!(p.save().errors.is_empty());
        let roles = crate::ships_panel::project_class_roles(&p);
        assert_eq!(crate::ships_panel::role_of(&roles, "Fort"), openprocyon::authoring::ClassRole::Scenery(SceneryKind::Base), "listed under Bases");
        let cat = crate::map::catalogue::scan(&p.root);
        let t = cat.find("Fort").cloned().expect("the browser lists the base");
        assert_eq!((t.kind().kind, t.kind().takes_owner), (SceneryKind::Base, true), "grouped as a base, with \"Belongs to\"");
        assert!(crate::map::owner::place_scenery(&mut p, "fortmap", &t, [100.0, 50.0], None).unwrap_err().contains("Pick whom"));
        let at = crate::map::owner::place_scenery(&mut p, "fortmap", &t, [100.0, 50.0], Some(0)).unwrap();
        assert_eq!(crate::map::project::merged_view(&p, "fortmap").unwrap()["objects"][at]["player"], json!(0));
        assert!(p.save().errors.is_empty());
        let found = openprocyon::authoring::check_mod(&m, Some(&assets));
        let lines: Vec<String> = found.iter().map(|f| format!("{:?} {}: {}: {}", f.level, f.file, f.path, f.message)).collect();
        assert!(lines.is_empty(), "no finding, no warning about the kind keys: {lines:#?}");
        let _ = std::fs::remove_dir_all(&root);
    }
}
