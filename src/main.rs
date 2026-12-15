//! OpenProcyon Editor: the Bevy app and its egui panels (mod project, ships, weapons, 3D ship view, play-test and export).
//! It ships no game content and reads only what the player imported with the engine (docs/roadmap.md).

use openprocyon_editor::ship_view::{self, ShipView};
use openprocyon_editor::{maps_panel, missions_panel, playtest_panel, project_panel, ships_panel, startup, weapons_panel};

use bevy::prelude::*;
use bevy_egui::{EguiContexts, EguiGlobalSettings, EguiPlugin, EguiPrimaryContextPass, PrimaryEguiContext, egui};
use openprocyon::authoring::{Imported, imported};
use std::path::PathBuf;

/// The engine release the editor links; an import is stamped with the version that made it (`authoring::imported`).
use openprocyon::authoring::ENGINE_VERSION;

#[derive(Resource)]
struct Assets {
    dir: Option<PathBuf>,
    status: Imported,
    /// `PROCYON_ASSETS` when it names no folder: the game still uses it (and finds nothing), so the setup line is an error.
    env_missing: Option<PathBuf>,
}

/// The engine's rule (`run` in its lib.rs): only the per-user folder the download imports into must carry this version's stamp;
/// `PROCYON_ASSETS` and a checkout's `assets/` (made by the command-line importer, no stamp) are used as they are if they hold `ships/`.
fn status_of(dir: &std::path::Path, env_set: bool, user_assets: Option<&std::path::Path>, version: &str) -> Imported {
    let player = !env_set && user_assets.is_some_and(|u| u == dir);
    match player {
        true => imported(dir, version),
        false if dir.join("ships").is_dir() => Imported::Ready,
        false => Imported::Missing,
    }
}

/// The engine's own side-effect-free lookup (`authoring::base_assets`: `PROCYON_ASSETS`, the checkout's `assets/`, the per-user
/// folder); the stamp rule above needs to know whether the folder found is the per-user one.
fn find_assets() -> Assets {
    let env = std::env::var_os("PROCYON_ASSETS").map(PathBuf::from);
    let env_set = env.is_some();
    // the game uses PROCYON_ASSETS as it is even when it names no folder (and then finds no import): so does this check
    let env_missing = env.filter(|d| !d.is_dir());
    let user = openprocyon::authoring::user_dir().map(|d| d.join("assets"));
    let dir = env_missing.clone().or_else(openprocyon::authoring::base_assets).or_else(|| user.clone());
    let status = dir.as_deref().map_or(Imported::Missing, |d| status_of(d, env_set, user.as_deref(), ENGINE_VERSION));
    Assets { dir, status, env_missing }
}

/// The command-line flags (`startup::parse`), kept for the systems that act on them.
#[derive(Resource)]
struct Flags(startup::Args);

fn main() {
    // `.env` first, before anything reads the environment or starts a thread (the real environment wins).
    openprocyon_editor::dotenv::load();
    let flags = match startup::parse(std::env::args().skip(1)) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("procyon-editor: {e}");
            std::process::exit(2);
        }
    };
    // A scratch folder an editor that was killed left behind (symlinks into the import, merged files, pictures).
    openprocyon_editor::overlay::remove_stale();
    App::new()
        .insert_resource(find_assets())
        .insert_resource(Flags(flags))
        .init_resource::<maps_panel::State>()
        .init_resource::<project_panel::State>()
        .init_resource::<project_panel::Focus>()
        .init_resource::<playtest_panel::State>()
        .init_resource::<Tab>()
        .init_resource::<ships_panel::State>()
        .init_resource::<ships_panel::Linked>()
        .init_resource::<weapons_panel::State>()
        // The egui context belongs to the 2D camera, whichever camera spawns first (the 3D ship view has its own, below it).
        .insert_resource(EguiGlobalSettings { auto_create_primary_context: false, ..default() })
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window { title: "OpenProcyon Editor".into(), ..default() }),
            // The close button asks first when there are unsaved edits (`quit_guard`).
            close_when_requested: false,
            ..default()
        }))
        .add_plugins(EguiPlugin::default())
        .add_plugins(ship_view::scene::plugin)
        .add_plugins(openprocyon_editor::map::view3d::plugin) // T9
        .add_systems(Startup, |mut commands: Commands| {
            commands.spawn((Camera2d, PrimaryEguiContext));
        })
        .add_systems(PostStartup, (apply_flags, start_update_check).chain())
        .add_systems(Update, screenshot_and_exit)
        .add_systems(EguiPrimaryContextPass, panel)
        .add_systems(Update, project_panel::poll_system)
        .add_systems(Update, (quit_guard, window_title))
        // After the 3D view's own Update systems: its edits go to the undo stack, undo and redo show in the view.
        .add_systems(PostUpdate, ships_panel::sync_system)
        .run();
    // A normal quit: the projects have been dropped; what the previews and the map view made goes too.
    openprocyon_editor::overlay::remove_own();
}

/// `--mod`, `--tab`, `--ship` and `--map`, once at start.
#[allow(clippy::too_many_arguments)] // a Bevy system takes one parameter per resource it sets
fn apply_flags(
    flags: Res<Flags>,
    assets: Res<Assets>,
    mut project: ResMut<project_panel::State>,
    mut tab: ResMut<Tab>,
    mut ships: ResMut<ships_panel::State>,
    mut view: ResMut<ShipView>,
    mut link: ResMut<ships_panel::Linked>,
    mut maps: ResMut<maps_panel::State>,
    mut playtest: ResMut<playtest_panel::State>,
) {
    let f = &flags.0;
    // The recently opened mods (the Start screen). A screenshot run (scripts, tools/shot.sh) leaves the list alone.
    if f.screenshot.is_none()
        && let Some(file) = openprocyon_editor::recent::file()
    {
        project.recent = openprocyon_editor::recent::load(&file);
        project.recent_file = Some(file);
    }
    // The Start screen's update option (#34), left alone by a screenshot run like the list.
    if f.screenshot.is_none()
        && let Some(file) = openprocyon_editor::update_check::Setting::file()
    {
        project.updates = openprocyon_editor::update_check::Setting::load(&file);
    }
    if let Some(dir) = &f.mod_dir {
        project.open(dir, assets.dir.clone().filter(|d| d.is_dir()), false);
        // the start-up mod is not "another mod": `--ship` below selects in it, and the tabs must not clear that
        project.opened = 0;
    }
    if let Some(t) = f.tab.as_deref() {
        *tab = match t {
            "ships" => Tab::Ships,
            "weapons" => Tab::Weapons,
            "3d" => Tab::Ship3d,
            "playtest" => Tab::Playtest,
            "missions" => Tab::Missions,
            "maps" | "map" | "map3d" => Tab::Maps,
            _ => Tab::Mod,
        };
        maps.v3.on = t == "map3d";
    }
    if let Some(id) = &f.map
        && let Some(p) = &mut project.project
    {
        maps.show_map(p, id);
    }
    // the Play-test tab starts with them chosen too
    if *tab == Tab::Playtest {
        playtest.map = f.map.clone().unwrap_or_default();
        playtest.ship = f.ship.clone().unwrap_or_default();
    }
    maps.select_at_start(&f.select);
    maps.t12.on = f.points; // T12
    if let Some(id) = &f.ship {
        ships.select(id);
        if *tab == Tab::Ship3d
            && let Some(p) = &mut project.project
            && let Err(e) = p.open_doc(&ships_panel::ship_rel(id)).and_then(|_| ships_panel::show_in_3d(p, id, &mut view, &mut link))
        {
            eprintln!("procyon-editor: --ship {id}: {e}");
        }
    }
}

/// The update check (#34), once at start: a release of the editor (its `editor-release.json`) with the option on asks
/// GitHub on its own thread; the status bar shows the answer. Never in a `--screenshot` run (unless `PROCYON_UPDATE_FAKE` asks).
fn start_update_check(flags: Res<Flags>, project: Res<project_panel::State>, mut commands: Commands) {
    use openprocyon_editor::update_check;
    if let Some(notice) = update_check::start(update_check::plan_here(flags.0.screenshot.is_some(), project.updates.on)) {
        commands.insert_resource(notice);
    }
}

/// The close button: quits at once with nothing unsaved, else the Save / Quit without saving / Cancel question (drawn by `panel`)
/// decides; `quit_now` set by either ends the app.
fn quit_guard(mut requests: MessageReader<bevy::window::WindowCloseRequested>, mut project: ResMut<project_panel::State>, mut exit: MessageWriter<AppExit>) {
    if requests.read().count() > 0 {
        project.close_requested();
    }
    if project.quit_now {
        exit.write(AppExit::Success);
    }
}

/// Keeps the window title on the open mod and its unsaved mark.
fn window_title(project: Res<project_panel::State>, mut windows: Query<&mut Window, With<bevy::window::PrimaryWindow>>) {
    let title = project_panel::window_title(&project);
    for mut w in &mut windows {
        if w.title != title {
            w.title = title.clone();
        }
    }
}

/// `--screenshot <file> [--frame N]`: saves the window at frame N, then exits a few frames later (once the picture is written).
fn screenshot_and_exit(flags: Res<Flags>, mut frame: Local<u32>, mut commands: Commands, mut exit: MessageWriter<AppExit>) {
    let Some(path) = flags.0.screenshot.clone() else { return };
    *frame += 1;
    if *frame == flags.0.frame {
        commands.spawn(bevy::render::view::screenshot::Screenshot::primary_window()).observe(bevy::render::view::screenshot::save_to_disk(path));
    } else if *frame == flags.0.frame + 30 {
        exit.write(AppExit::Success);
    }
}

/// The central area's tabs, in the order of the modding workflow. The label is what the tab bar shows; `--tab` takes a short
/// lower-case word (`startup::TABS`: `ships` for "Ships & bases"). Ctrl+1 … Ctrl+6 select them in this order. `Ship3d` is the Ships tab with its 3D view on (the
/// "Form | 3D view" switch at its top; `--tab 3d`): it has no tab of its own.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq)]
enum Tab {
    #[default]
    Mod,
    Ships,
    Ship3d,
    Weapons,
    Maps,
    Missions,
    Playtest,
}

impl Tab {
    const ALL: [(Tab, &'static str); 6] =
        [(Tab::Mod, "Mod"), (Tab::Ships, "Ships & bases"), (Tab::Weapons, "Weapons"), (Tab::Maps, "Maps"), (Tab::Missions, "Missions"), (Tab::Playtest, "Play-test")];

    /// The tab that edits the files of `d`.
    fn of(d: &project_panel::Destination) -> Tab {
        use project_panel::Destination;
        match d {
            Destination::ModJson => Tab::Mod,
            Destination::Ships => Tab::Ships,
            Destination::Weapons => Tab::Weapons,
            Destination::Map(_) => Tab::Maps,
            Destination::Mission(_) => Tab::Missions,
        }
    }
}

/// Ctrl+1 … Ctrl+6: the tab at that place in the tab bar.
fn tab_shortcut(ctx: &egui::Context) -> Option<Tab> {
    use egui::Key;
    // Ctrl+digit belongs to a text field that has the keyboard (egui has no binding for it, but an editing widget may)
    if ctx.egui_wants_keyboard_input() {
        return None;
    }
    const KEYS: [Key; 6] = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6];
    ctx.input_mut(|i| KEYS.iter().position(|k| i.consume_key(egui::Modifiers::COMMAND, *k))).map(|n| Tab::ALL[n].0)
}

/// The Start screen's setup checks: the imported assets and the game binary (for play-testing).
fn setup_checks(ctx: &egui::Context, assets: &Assets, playtest: &mut playtest_panel::State) -> Vec<project_panel::SetupCheck> {
    vec![project_panel::import_check(assets.dir.as_deref(), &assets.status, assets.env_missing.as_deref()), playtest_panel::setup_check(ctx, playtest)]
}

/// The Mod tab's first lines: where the imported assets are and whether they can be used.
/// The same words as the Start screen's import line ([`project_panel::import_check`]).
fn import_status(ui: &mut egui::Ui, assets: &Assets) {
    let c = project_panel::import_check(assets.dir.as_deref(), &assets.status, assets.env_missing.as_deref());
    if c.ok {
        ui.weak(&c.text).on_hover_text(&c.detail); // the folder is in the hover text, as on the Start screen
    } else {
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(openprocyon_editor::theme::WARNING, format!("{} {}", openprocyon_editor::theme::WARNING_MARK, c.text));
            if let Some((text, url)) = c.link {
                ui.hyperlink_to(text, url);
            }
        });
        ui.weak(&c.detail);
    }
    ui.add_space(4.0);
}

#[allow(clippy::too_many_arguments)] // a Bevy system takes one parameter per resource it draws
fn panel(
    mut contexts: EguiContexts,
    mut assets: ResMut<Assets>,
    mut tab: ResMut<Tab>,
    mut map: ResMut<maps_panel::State>,
    mut project: ResMut<project_panel::State>,
    mut focus: ResMut<project_panel::Focus>,
    mut ship: ResMut<ShipView>,
    mut ships: ResMut<ships_panel::State>,
    mut link: ResMut<ships_panel::Linked>,
    mut weapons: ResMut<weapons_panel::State>,
    mut playtest: ResMut<playtest_panel::State>,
    update: Option<Res<openprocyon::update::Notice>>,
    mut seen_opened: Local<u64>,
    mut themed: Local<bool>,
) -> Result {
    if !std::mem::replace(&mut *themed, true) {
        openprocyon_editor::theme::apply(contexts.ctx_mut()?);
    }
    project_panel::shortcuts(contexts.ctx_mut()?, &mut project);
    if let Some(t) = tab_shortcut(contexts.ctx_mut()?)
        && !(t == Tab::Ships && *tab == Tab::Ship3d)
    {
        *tab = t;
    }
    project_panel::forget_selection(&mut seen_opened, &project, &mut ships, &mut weapons, &mut ship, &mut link);
    let ctx = contexts.ctx_mut()?;
    project_panel::quit_dialog(ctx, &mut project);
    project_panel::opening_window(ctx, &project);
    let mut root = egui::Ui::new(ctx.clone(), "root".into(), egui::UiBuilder::new().layer_id(egui::LayerId::background()).max_rect(ctx.viewport_rect()));
    let import = assets.dir.as_deref().filter(|d| d.is_dir());
    // The Play-test tab's map and ship are kept per mod; first, so that a play-test asked for below is the open mod's.
    if let Some(p) = project.project.as_ref() {
        playtest_panel::follow_mod(&mut playtest, &p.dir);
    }
    // Every play-test runs the Play-test tab's way: a tab that asks for one (Maps, Missions) is sent there.
    if let Some(r) = playtest_panel::take_request(ctx) {
        match playtest_panel::play_from(&mut playtest, r, project.unsaved()) {
            Ok(()) => *tab = Tab::Playtest,
            Err(e) => project.set_status(e),
        }
    }
    // Play, Check and Export ask for a save first (on the frame before); the action starts once it is done.
    if std::mem::take(&mut playtest.save_requested) {
        project.save();
        if let Some(why) = playtest_panel::save_done(&mut playtest, project.unsaved()) {
            project.append_status(why);
        }
    }
    playtest_panel::run_pending(&mut playtest, project.project.as_ref().map(|p| p.dir.as_path()));
    // Panels in order: the first takes its edge of the window, full width.
    egui::Panel::top("modbar").show(&mut root, |ui| {
        if project_panel::mod_bar(ui, &mut project, import).show_mod_tab {
            *tab = Tab::Mod;
        }
    });
    let newer = update.as_deref().and_then(openprocyon::update::Notice::newer);
    egui::Panel::bottom("status").show(&mut root, |ui| project_panel::status_bar(ui, &mut project, newer));
    if !project.problems_hidden && project.project.is_some() {
        egui::Panel::bottom("problems").resizable(true).default_size(160.0).size_range(60.0..=600.0).show(&mut root, |ui| {
            project_panel::problems_panel(ui, &mut project, &mut focus);
        });
    }
    project_panel::new_mod_window(ctx, &mut project, import);
    // A click in the problems list names a file: show the tab that edits it. Ships and Weapons select the entry and the field
    // themselves (they take `focus`); the others are opened here.
    if !focus.rel.is_empty() {
        use project_panel::Destination;
        match project_panel::destination(&focus.rel) {
            Some(Destination::Ships) => *tab = Tab::Ships,
            Some(Destination::Weapons) => *tab = Tab::Weapons,
            Some(Destination::ModJson) => {
                *tab = Tab::Mod;
                project.mod_focus = Some(focus.pointer.clone());
                *focus = Default::default();
            }
            Some(Destination::Map(id)) => {
                *tab = Tab::Maps;
                map.catch_up(project.opened);
                if let Some(p) = &mut project.project {
                    map.show_map(p, &id);
                }
                *focus = Default::default();
            }
            Some(Destination::Mission(id)) => {
                // Asks for the Missions tab itself (`take_tab_request` below).
                if let Some(p) = &mut project.project
                    && let Err(e) = openprocyon_editor::mission::rules_view::open_from_elsewhere(ctx, p, &id)
                {
                    project.set_status(e);
                }
                *focus = Default::default();
            }
            None => *focus = Default::default(),
        }
    }
    // The Maps tab's "Edit in the Missions tab" (a skirmish script) asked for the Missions tab.
    if openprocyon_editor::mission::rules_view::take_tab_request(root.ctx()) {
        *tab = Tab::Missions;
    }
    egui::Panel::top("tabs").show(&mut root, |ui| {
        ui.horizontal(|ui| {
            let unsaved: Vec<Tab> = project_panel::unsaved_places(&project).iter().map(Tab::of).collect();
            for (n, (t, label)) in Tab::ALL.into_iter().enumerate() {
                let text = if unsaved.contains(&t) { format!("{label} {}", openprocyon_editor::theme::UNSAVED_MARK) } else { label.to_string() };
                let hover = if unsaved.contains(&t) { format!("Ctrl+{}. Has unsaved changes.", n + 1) } else { format!("Ctrl+{}", n + 1) };
                // The Ships tab is selected in its 3D view too, and clicking it there keeps the view.
                let selected = *tab == t || (t == Tab::Ships && *tab == Tab::Ship3d);
                if ui.selectable_label(selected, text).on_hover_text(hover).clicked() && !selected {
                    *tab = t;
                }
            }
        });
    });
    if matches!(*tab, Tab::Ships | Tab::Ship3d) {
        egui::Panel::top("ships_view").show(&mut root, |ui| {
            ui.horizontal(|ui| {
                if ui.selectable_label(*tab == Tab::Ships, "Form").on_hover_text("Every field of the selected ship").clicked() {
                    *tab = Tab::Ships;
                }
                let hover = "The selected ship in 3D: place and move its guns, engines, wakes and flags with the mouse";
                if ui.selectable_label(*tab == Tab::Ship3d, "3D view").on_hover_text(hover).clicked() && *tab != Tab::Ship3d {
                    *tab = Tab::Ship3d;
                    // The selected ship, unless the view shows it already (the camera stays where it was).
                    if let Some(id) = ships.selected.clone()
                        && link.rel.as_deref() != Some(ships_panel::ship_rel(&id).as_str())
                    {
                        ship.load_id = Some(id);
                    }
                }
            });
        });
    }
    if *tab == Tab::Ship3d {
        // the ships the load picker offers: the open mod's (over the import), else the import's
        ship.ship_ids = match (project.project.as_ref(), assets.dir.as_deref()) {
            (Some(p), _) => openprocyon_editor::refs::of_project(p, "ship_class"),
            (None, Some(dir)) => openprocyon_editor::refs::of_import(dir, "ship_class"),
            (None, None) => None,
        }
        .unwrap_or_default();
        egui::Panel::right("ship3d_controls").resizable(true).default_size(330.0).show(&mut root, |ui| ship_view::panel::controls(ui, &mut ship));
        if let Some(id) = ship.load_id.take()
            && let Err(e) = ships_panel::load_by_id(project.project.as_mut(), assets.dir.as_deref(), &id, &mut ship, &mut link)
        {
            ship.status = e;
        }
        // Transparent: the 3D camera draws underneath, in this panel's rect.
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(&mut root, |ui| ship_view::panel::central(ui, &mut ship));
        return Ok(());
    }
    ship_view::panel::hidden(&mut ship);
    if *tab == Tab::Maps {
        // No scroll area: the plan fills the space left under its toolbars.
        // T9: with the 3D map view on, the 3D camera draws underneath this panel, so it is transparent; the toolbar rows above the
        // canvas get their background here (the strip above the canvas of the last frame).
        let mut central = egui::CentralPanel::default();
        if map.v3.on && project.project.is_some() {
            let strip = map.v3.bar_rect(root.available_rect_before_wrap());
            root.painter().rect_filled(strip, 0.0, ctx.global_style().visuals.panel_fill);
            // Transparent but with the panel's own margin, so switching 2D/3D does not move the controls.
            central = central.frame(egui::Frame::central_panel(&ctx.global_style()).fill(egui::Color32::TRANSPARENT));
        }
        central.show(&mut root, |ui| maps_panel::tab(ui, &mut map, &mut project));
        return Ok(());
    }
    egui::CentralPanel::default().show(&mut root, |ui| {
        egui::ScrollArea::vertical().show(ui, |ui| match *tab {
            Tab::Mod if project.project.is_none() => {
                playtest_panel::poll_locate(ui.ctx(), &mut playtest);
                let checks = setup_checks(ui.ctx(), &assets, &mut playtest);
                match project_panel::start_screen(ui, &mut project, assets.dir.as_deref().filter(|d| d.is_dir()), &checks) {
                    Some(project_panel::SetupAction::LocateGame) => playtest_panel::locate(&mut playtest),
                    Some(project_panel::SetupAction::CheckAgain) => {
                        // the import may have been made since the start (the game's first run): the same lookup as at start
                        *assets = find_assets();
                        playtest_panel::recheck(&mut playtest);
                    }
                    None => {}
                }
            }
            Tab::Mod => {
                import_status(ui, &assets);
                project_panel::tab(ui, &mut project);
                if project.project.is_some() {
                    ui.separator();
                    playtest_panel::export_section(ui, &mut playtest, &mut project);
                }
            }
            Tab::Ships => ships_panel::tab(ui, &mut ships, &mut project, &mut focus, assets.dir.as_deref().filter(|d| d.is_dir())),
            Tab::Weapons => weapons_panel::tab(ui, &mut weapons, &mut project, &mut focus, assets.dir.as_deref().filter(|d| d.is_dir())),
            Tab::Missions => missions_panel::tab(ui, &mut project),
            Tab::Maps => {}
            Tab::Ship3d => {}
            Tab::Playtest => {
                // The mod's maps and ships too, when a mod is open.
                let choices = playtest_panel::choices(project.project.as_ref());
                let unsaved = project.project.as_ref().map_or(0, |p| p.dirty_rels().len());
                playtest_panel::show(ui, &mut playtest, project.project.as_ref().map(|p| p.dir.as_path()), unsaved, &choices);
            }
        });
    });
    // A ship deleted in the Ships tab: the 3D view lets go of it.
    ships_panel::release_view(&mut ships, &mut ship, &mut link);
    // One status line: the Ships and Weapons tabs' messages go to it.
    for status in [&mut ships.status, &mut weapons.status] {
        if !status.is_empty() {
            project.set_status(std::mem::take(status));
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("procyon-editor-main-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("ships")).unwrap();
        d
    }

    #[test]
    fn unstamped_developer_import_is_ready_like_in_the_engine() {
        let d = tmp("dev");
        assert_eq!(status_of(&d, true, None, "0.2.0"), Imported::Ready); // PROCYON_ASSETS
        assert_eq!(status_of(&d, false, Some(Path::new("/elsewhere")), "0.2.0"), Imported::Ready); // checkout assets/
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn per_user_folder_needs_a_matching_stamp() {
        let d = tmp("user");
        assert!(matches!(status_of(&d, false, Some(&d), "0.2.0"), Imported::Outdated { version: None, .. }));
        std::fs::write(d.join("import.json"), r#"{"version": "0.1.0"}"#).unwrap();
        assert!(matches!(status_of(&d, false, Some(&d), "0.2.0"), Imported::Outdated { version: Some(_), .. }));
        std::fs::write(d.join("import.json"), r#"{"version": "0.2.0"}"#).unwrap();
        assert_eq!(status_of(&d, false, Some(&d), "0.2.0"), Imported::Ready);
        // the same folder named by PROCYON_ASSETS is a developer's: no stamp needed
        std::fs::remove_file(d.join("import.json")).unwrap();
        assert_eq!(status_of(&d, true, Some(&d), "0.2.0"), Imported::Ready);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn missing_ships_folder_is_missing() {
        let d = std::env::temp_dir().join("procyon-editor-main-none");
        assert_eq!(status_of(&d, true, None, "0.2.0"), Imported::Missing);
    }
}
