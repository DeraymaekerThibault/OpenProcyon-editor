//! The "Maps" tab (docs/phase4.md P2, P3, work item T5): a top-down plan of a map document of the open mod, drawn by
//! [`crate::map_edit::canvas`]. The map is the merged view of the project's document (the game's view of the mod over the import);
//! every change is one undo step of the project and the tab never keeps a copy of the map. Drawing and buttons only: what a drag,
//! a turn, a placement, a duplicate or a delete writes is in [`crate::map::view2d`] and [`crate::map::project`], and is tested there.

use bevy::prelude::Resource;
use bevy_egui::egui::{self, Color32, Pos2, Rect, Sense, vec2};
use std::path::PathBuf;

use crate::map::catalogue::{self, Catalogue};
use crate::map::doc::{self, Array};
use crate::map::owner;
use crate::map::players;
use crate::map::project::{self as maps, MapEntry};
use crate::map::settings;
use crate::map::skirmish;
use crate::map::view2d::{self, Ref, Scene, Shape};
use crate::map_edit::canvas::plan_canvas_under;
use crate::map_edit::plan_view::PlanView;
use crate::map_edit::select::Selection;
use crate::map_edit::snap::SnapSettings;
use crate::project::Project;
use crate::project_panel;

/// Why the toolbar's buttons for the selection are greyed out.
const NOTHING_SELECTED: &str = "Select something on the plan first: click it, or drag a box around several.";

/// Why the turn buttons are greyed out for a selection of only placed ships and mines.
const NOT_TURNABLE: &str = "Ships placed on the map face their player's start direction (turn the player's start), and mines have no heading.";

/// Distance of the turn handle above the selection's centre, screen pixels.
const HANDLE_DIST: f32 = 36.0;

#[derive(Resource)]
pub struct State {
    /// The map shown (its id); it is open in the project.
    pub map: Option<String>,
    /// A base was just placed: run the mod check, so the problems list shows the engine's warnings about it.
    check_after_place: bool,
    maps: Vec<MapEntry>,
    maps_stale: bool,
    view: PlanView,
    fit: bool,
    sel: Selection,
    shape: Shape,
    /// What to select once the next scene is built (the entries an add just made).
    select_next: Vec<Ref>,
    new_id: String,
    /// The scenery browser: the window "Scenery..." opens, its search, its preview and the footprints read for the ghost.
    pub browser: crate::map::browser::Browser,
    /// The placed scenery's outlines on the plan, made again only when the map or the footprints read change.
    outlines: crate::map::outline::Cache,
    /// The scenery type being placed: the next click on empty space adds one.
    place: Option<String>,
    /// "Add ship": the owner (a player index) and the class picked, and whether the next click on empty space places one.
    ship_owner: Option<usize>,
    ship_type: Option<String>,
    ship_armed: bool,
    /// The scenery catalogue: the project root it was scanned for, the [`Project::cache_key`] its collision flags follow, and it.
    cat: Option<(PathBuf, crate::project::CacheKey, Catalogue)>,
    turn_deg: f32,
    // T6 hook (map settings): the form's own state.
    settings: settings::State,
    /// The turn under way with the handle, radians.
    turning: Option<f64>,
    error: Option<String>,
    info: String,
    /// Where the canvas was drawn last frame.
    rect: Rect,
    /// [`project_panel::State::opened`] last seen: another mod folder resets the tab.
    seen_opened: u64,
    /// The mod's number of unsaved documents last frame: a drop is a save, which can change the list of maps.
    seen_dirty: usize,
    /// The map list's filter.
    list_filter: String,
    // T7 players, teams, starts
    players: players::Panel,
    // end T7
    // T8 begin
    t8: crate::map_edit::t8_tools::Tools,
    // T8 end
    // T10
    skirmish: skirmish::Panel,
    // end T10
    /// The plan's legend is open (stays as the user leaves it for the session, across maps and mods).
    pub legend: bool,
    // T9: the 3D view's state; the Bevy systems of `view3d::plugin` read and answer through it
    pub v3: crate::map::view3d::View3d,
    // T12: the scenery-points mode of the 3D view (dock points and crew places of a mod's own scenery)
    pub t12: crate::map::docks::State,
    /// The map being asked about in the delete window, and what the window shows.
    pub confirm: Option<(String, crate::delete::Confirm)>,
}

impl Default for State {
    fn default() -> Self {
        State {
            map: None,
            check_after_place: false,
            seen_dirty: 0,
            list_filter: String::new(),
            maps: vec![],
            maps_stale: true,
            view: PlanView::default(),
            fit: true,
            sel: Selection::new(),
            shape: [0; 4],
            select_next: vec![],
            new_id: String::new(),
            browser: Default::default(),
            outlines: Default::default(),
            place: None,
            ship_owner: None,
            ship_type: None,
            ship_armed: false,
            cat: None,
            turn_deg: 15.0,
            settings: settings::State::default(),
            turning: None,
            error: None,
            info: String::new(),
            rect: Rect::NOTHING,
            seen_opened: 0,
            // T7
            players: players::Panel::default(),
            // end T7
            t8: Default::default(), // T8
            // T10
            skirmish: skirmish::Panel::default(),
            // end T10
            legend: false,
            v3: Default::default(),  // T9
            t12: Default::default(), // T12
            confirm: None,
        }
    }
}

impl State {
    fn forget_map(&mut self) {
        self.sel.clear();
        self.select_next.clear();
        self.shape = [0; 4];
        self.fit = true;
        self.place = None;
        (self.ship_owner, self.ship_armed) = (None, false);
        self.browser.owner = None; // an index into this map's owners: another map's players differ
        self.turning = None;
        // T7
        self.players.reset();
        // end T7
        self.t8 = Default::default(); // T8
        self.settings = Default::default(); // the backdrop path and its message belong to the map they were typed for
        // T10
        self.skirmish.reset();
        // end T10
    }

    /// Shows the map `id` of `project` (opening it over the import): errors go to the tab's message line.
    /// After another mod was opened (`opened` is [`project_panel::State::opened`]): everything of the old one is forgotten. The tab
    /// does it when drawn; whoever shows a map from outside the tab ([`State::show_map`]) does it first, or the tab's next frame
    /// would forget the map just shown.
    pub fn catch_up(&mut self, opened: u64) {
        if self.seen_opened != opened {
            *self = State { seen_opened: opened, legend: self.legend, ..State::default() };
        }
    }

    pub fn show_map(&mut self, project: &mut Project, id: &str) {
        match maps::open_map(project, id) {
            Ok(_) => {
                self.map = Some(id.to_string());
                self.forget_map();
                self.error = None;
                self.info = format!("Opened map {id}.");
            }
            Err(e) => self.error = Some(e),
        }
    }

    /// `--select`: selects entries of the shown map when its scene is next built.
    pub fn select_at_start(&mut self, entries: &[(String, usize)]) {
        self.select_next = entries.iter().filter_map(|(a, i)| Array::ALL.into_iter().find(|x| x.key() == a).map(|x| Ref::new(x, *i))).collect();
    }

    /// The scenery catalogue of the project's overlay, scanned when first asked for (or after `rescan`).
    fn catalogue(&mut self, project: &Project, rescan: bool) -> &Catalogue {
        let fresh = rescan || self.cat.as_ref().is_none_or(|(root, _, _)| *root != project.root);
        // the disk is scanned again only on a rescan or another root; the collision flags follow every edit, undo and redo, as an
        // open collision document (an import's entry not saved yet, or one an undo took back) says more than the disk; so do the kinds
        // of the open ship classes (a new base under a free name, not saved yet)
        if fresh || self.cat.as_ref().is_some_and(|(_, key, _)| *key != project.cache_key()) {
            let mut cat = match self.cat.take() {
                Some((_, _, cat)) if !fresh => cat,
                _ => catalogue::scan(&project.root),
            };
            crate::map::browser::collision_as_edited(&mut cat, project);
            crate::map::browser::kinds_as_edited(&mut cat, project);
            self.cat = Some((project.root.clone(), project.cache_key(), cat));
        }
        &self.cat.as_ref().expect("scanned just now").2
    }
}

/// What the toolbar asked for this frame; done after the canvas, one at a time, against the scene that was drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Act {
    Duplicate,
    Delete,
    Turn(f64),
    /// Each selected entry turned about itself.
    TurnEach(f64),
}

/// The tab. Without a project there is nothing to edit: the mod bar opens or makes a mod.
pub fn tab(ui: &mut egui::Ui, st: &mut State, ps: &mut project_panel::State) {
    st.catch_up(ps.opened);
    let Some(project) = ps.project.as_mut() else {
        ui.label("Open or make a mod with the \"Mod:\" menu at the top left to edit its maps.");
        return;
    };
    body(ui, st, project);
    // a base was placed: the mod check shows what the engine says of it (a base with no class or no guns is only warned about)
    if std::mem::take(&mut st.check_after_place) {
        ps.check();
    }
    delete_window(ui.ctx(), st, ps);
}

/// Asks [`State::confirm`]'s question; on Delete deletes the map's folder, shows the next map in the list (as it was), lets the
/// Missions tab go of its mission, says what was removed and checks the mod again (as after a save).
fn delete_window(ctx: &egui::Context, st: &mut State, ps: &mut project_panel::State) {
    let Some((id, confirm)) = &st.confirm else { return };
    let Some(answer) = crate::delete::window(ctx, confirm) else { return };
    let id = id.clone();
    st.confirm = None;
    let Some(project) = ps.project.as_mut().filter(|_| answer == crate::delete::Answer::Delete) else { return };
    let shown: Vec<String> = st.maps.iter().map(|m| m.id.clone()).filter(|id| crate::picker::passes(&st.list_filter, id)).collect();
    match maps::delete_map(project, &id) {
        Ok(files) => {
            st.maps_stale = true;
            st.cat = None;
            if st.map.as_deref() == Some(id.as_str()) {
                st.map = None;
                st.forget_map();
                if let Some(next) = crate::ships_panel::neighbour(&shown, &id) {
                    st.show_map(project, &next);
                }
            }
            if let Ok(mut m) = crate::mission::rules_view::state(ctx).lock()
                && m.mission.as_deref() == Some(id.as_str())
            {
                m.mission = None;
            }
            st.error = None;
            st.info = match files.len() {
                0 => format!("Deleted the new map {id} (it was never saved)."),
                n => format!("Deleted map {id}: removed maps/{id} from the mod ({n} file{}).", if n == 1 { "" } else { "s" }),
            };
            ps.check();
        }
        Err(e) => st.error = Some(e),
    }
}

/// Everything below the "no mod" check. Save, Undo and Redo are the mod bar's.
fn body(ui: &mut egui::Ui, st: &mut State, project: &mut Project) {
    if st.maps_stale {
        st.maps = maps::list_maps(project);
        st.maps_stale = false;
    }
    let mut act = None;
    // The nebula and mine tools' last message goes to the tab's status line, the one place messages are shown.
    match st.t8.take_message() {
        Some(Ok(info)) => {
            st.error = None;
            st.info = info;
        }
        Some(Err(e)) => st.error = Some(e),
        None => {}
    }
    // A save (the mod bar's) can change the list of maps: read it again when the unsaved count drops.
    let dirty = project.dirty_rels().len();
    if dirty < st.seen_dirty {
        st.maps_stale = true;
        st.cat = None;
    }
    st.seen_dirty = dirty;
    // The maps, in a column at the left (the shared entity list), with New map under them.
    egui::Panel::left(egui::Id::new("map-list")).resizable(true).default_size(220.0).size_range(160.0..=400.0).show(ui, |ui| {
        crate::layout::fixed_column(ui, |ui| map_list(ui, st, project));
    });
    let Some(id) = st.map.clone() else {
        ui.label("Pick a map in the list at the left, or make a new one there.");
        message(ui, st, "");
        return;
    };
    // The side column (the inspector): the map's settings, the skirmish section and the players, each folded away until asked for,
    // in a column of its own that scrolls, so nothing in it moves the canvas. Drawn before the map is read for this frame, as its
    // sections edit project documents.
    let t7_refusals = players::refusals(project, &id); // T7
    let mut t7_action: Option<players::Action> = None;
    let skies = st.catalogue(project, false).skies.clone();
    let owners = owner::owners(project, &id);
    let mut picked: Option<SelAct> = None;
    egui::Panel::right(egui::Id::new("map-inspector")).resizable(true).default_size(360.0).size_range(260.0..=640.0).show(ui, |ui| {
        // The column keeps the width the user gave it: a row that does not wrap is cut at its edge rather than widening it (a wider
        // column would narrow the canvas and make its toolbar rows wrap, moving them).
        crate::layout::fixed_column(ui, |col| {
            egui::ScrollArea::vertical().id_salt(("map-inspector", &id)).auto_shrink([false, false]).show(col, |ui| {
                // What is selected on the plan, and who a selected base belongs to.
                if let Some(map) = maps::merged_view(project, &id) {
                    let scene = view2d::build_scene(map);
                    st.catalogue(project, false);
                    let cat = &st.cat.as_ref().expect("scanned just now").2;
                    egui::CollapsingHeader::new("Selected")
                        .id_salt(("map-selected", &id))
                        .default_open(true)
                        .show(ui, |ui| picked = selected_section(ui, map, &scene, &st.sel, &owners, cat));
                }
                egui::CollapsingHeader::new("Map settings").id_salt(("map-settings", &id)).show(ui, |ui| settings::show(ui, &mut st.settings, project, &id, &skies)); // T6
                // T8: the picked nebula's form, here so that it never pushes the plan down
                let reveal = st.t8.reveal();
                egui::CollapsingHeader::new("Nebulae").id_salt(("nebulae", &id)).open(reveal).show(ui, |ui| crate::map_edit::t8_tools::section(ui, &mut st.t8, project, &id));
                egui::CollapsingHeader::new("Skirmish").id_salt(("skirmish", &id)).show(ui, |ui| skirmish::show(ui, &mut st.skirmish, project, &id)); // T10
                // T7: the players and teams section; what it asks for is done below with the other changes
                if let Some(map) = maps::merged_view(project, &id) {
                    let scene = view2d::build_scene(map);
                    st.players.follow_plan(&view2d::selected_refs(&scene, &st.sel));
                    egui::CollapsingHeader::new("Players and teams").default_open(false).show(ui, |ui| t7_action = players::show(ui, &mut st.players, map, &t7_refusals));
                }
            });
        });
    });
    match picked {
        Some(SelAct::Owner(index, to)) => {
            let r = owner::set_owner(project, &id, index, to, owners.names());
            let ok = match to.and_then(|p| owners.names().get(p)) {
                Some(n) => format!("It belongs to {n} now."),
                None => "It belongs to nobody now.".to_string(),
            };
            done(st, r, &ok);
        }
        Some(SelAct::Place(change, end)) => {
            // one drag of a box (or one typed number) is one step: it joins the step before it while the edit goes on
            if let Some((label, change)) = change {
                let r = maps::change_entries_typed(project, &id, &label, &[change], true);
                done(st, r, "");
            }
            if end {
                project.close_step();
            }
        }
        None => {}
    }
    // The toolbar: labelled groups, read left to right and top to bottom: View and Snap, Add, Selection. Drawn after the side
    // column, so that its rows wrap at the canvas's width rather than run under the column.
    crate::layout::group_row(ui, "View", "How the map is shown", |ui| {
        ui.selectable_value(&mut st.v3.on, false, "2D plan").on_hover_text("The map from above: click to select, drag to move");
        ui.selectable_value(&mut st.v3.on, true, "3D view").on_hover_text("The map with its models: click to select, drag the blue arrow to change the height");
        if ui.button("Fit").on_hover_text("Show the whole world square").clicked() {
            if st.v3.on {
                st.v3.fit();
            } else {
                st.fit = true;
            }
        }
        ui.separator();
        ui.weak("Snap").on_hover_text("Where moved and placed things land; untick one to switch it off");
        snap_row(ui, &mut st.view.snap);
    });
    // The Add group: drawn before the map is read for this frame, because the nebula and mine tools take the project mutably. One
    // placing tool at a time: choosing one switches the others off. The 3D view does not place: the group is greyed out there.
    // "Add ship": its owner and class are asked for before the button is enabled; a map with a mission refuses it.
    let ship_types = crate::mission::ships::ship_types(project);
    let (ship_owners, ship_refusal) = match maps::merged_view(project, &id) {
        Some(map) => (
            (0..doc::players(map).len()).map(|i| players::player_label(map, i)).collect::<Vec<_>>(),
            crate::map::ships::add_refusal(map, matches!(owners, owner::Owners::Mission(_)), st.ship_owner, st.ship_type.as_deref(), &ship_types),
        ),
        None => (vec![], Some("No map open.".to_string())),
    };
    if ship_refusal.is_some() {
        st.ship_armed = false;
    }
    crate::layout::group_row(ui, "Add", "Put something new on the map: choose what, then click the plan", |ui| {
        let in_3d = st.v3.on;
        ui.add_enabled_ui(!in_3d, |ui| {
            let r = ui
                .add(egui::Button::new("Scenery...").selected(st.browser.open))
                .on_hover_text("Open the scenery list: pick an island, a base or a rock, see it, then click the plan");
            if r.clicked() {
                st.browser.toggle();
            }
            // T8
            if crate::map_edit::t8_tools::add_tools(ui, &mut st.t8, project, &id) {
                st.place = None;
                st.players.armed = None;
                st.ship_armed = false;
            }
            // T7: a player and its start, as "Add player on plan" in "Players and teams" does
            let armed = st.players.armed == Some(players::Arm::NewPlayer);
            let r = crate::layout::add_unless(ui, t7_refusals.players.as_deref(), egui::Button::new("Player").selected(armed))
                .on_hover_text("Add a player: then click the plan where its start goes. Its team and ships are in \"Players and teams\" at the right");
            if r.clicked() {
                st.place = None;
                st.t8.stop();
                st.ship_armed = false;
                t7_action = Some(players::Action::Arm(players::Arm::NewPlayer));
            }
            // a ship of a set fleet: whose, which class, then the plan
            ui.separator();
            let whose = st.ship_owner.and_then(|p| ship_owners.get(p)).map_or("owner...", String::as_str);
            crate::layout::fixed_width(ui, 100.0, |ui| {
                egui::ComboBox::from_id_salt("map-ship-owner")
                    .selected_text(whose)
                    .width(100.0)
                    .truncate()
                    .show_ui(ui, |ui| {
                        for (i, n) in ship_owners.iter().enumerate() {
                            if ui.selectable_label(st.ship_owner == Some(i), n).clicked() {
                                st.ship_owner = Some(i);
                            }
                        }
                    })
                    .response
                    .on_hover_text("Whose ship: a player of the map (written as ships[].player)");
            });
            let ty = st.ship_type.clone().unwrap_or_default();
            if let Some(t) = crate::mission::ships::type_picker(ui, egui::Id::new("map-ship-type"), &ty, &ship_types, Some(110.0)) {
                st.ship_type = Some(t);
            }
            let r = crate::layout::add_unless(ui, ship_refusal.as_deref(), egui::Button::new("Ship").selected(st.ship_armed)).on_hover_text(
                "Place a ship of the owner and type picked beside it: then click the plan. A map that is not open (\"assemble\" off) gives each player the ships placed for it",
            );
            if r.clicked() {
                st.place = None;
                st.t8.stop();
                st.players.armed = None;
                st.ship_armed = true;
                st.error = None;
                st.info.clear();
            }
        })
        .response
        .on_disabled_hover_text("Switch to the 2D plan to place things");
    });
    if st.browser.open && !st.v3.on {
        browser_window(ui.ctx(), st, project, owners.names());
    }
    crate::map::docks::ensure_open(project, st.t12.on); // T12: opens the data files the scenery-points mode reads, before the map is borrowed
    let Some(map) = maps::merged_view(project, &id) else {
        st.map = None;
        return;
    };
    // The plan as the document is now: undo, redo and outside changes show at once. A base's label says whom it belongs to.
    let mut scene = view2d::build_scene(map);
    owner::label_owners(&mut scene, map, owners.names(), st.catalogue(project, false));
    crate::map::ships::label_owners(&mut scene, map);
    let now = view2d::shape(map);
    if now != st.shape {
        st.shape = now;
        st.sel.clear();
    }
    if !st.select_next.is_empty() {
        st.sel.clear();
        for i in view2d::markers_of(&scene, &std::mem::take(&mut st.select_next)) {
            st.sel.add(i);
        }
    }
    st.view.world_half = doc::world_half(map).unwrap_or(doc::DEFAULT_WORLD_HALF) as f32;
    let selection_text = view2d::describe(map, &scene, &st.sel, if st.v3.on { st.v3.preview_dz } else { 0.0 });
    let turnable = view2d::turnable(&scene, &st.sel);
    // the turn handle sits here: none when nothing selected turns
    let centre = view2d::selection_centre(map, &scene, &st.sel).filter(|_| turnable);

    // The Selection group: what acts on the things selected on the plan or in the 3D view.
    crate::layout::group_row(ui, "Selection", "Change what is selected: click a thing on the plan, or drag a box around several", |ui| {
        let any = !st.sel.is_empty();
        if crate::layout::add_if(ui, any, NOTHING_SELECTED, egui::Button::new("Duplicate")).on_hover_text("Copy the selection, a little to the side").clicked() {
            act = Some(Act::Duplicate);
        }
        if crate::layout::add_if(ui, any, NOTHING_SELECTED, egui::Button::new("Delete")).on_hover_text("Delete key. Starts are edited with the players, not here").clicked() {
            act = Some(Act::Delete);
        }
        ui.separator();
        ui.add(egui::DragValue::new(&mut st.turn_deg).update_while_editing(false).speed(1.0).range(-360.0..=360.0).suffix(" deg"))
            .on_hover_text("How far the Turn buttons turn, in degrees clockwise (negative turns the other way)");
        let yaw = f64::from(st.turn_deg).to_radians();
        // a placed ship (and a mine) has no heading of its own: the game turns a set fleet to its player's start direction
        let turn_why = if !any {
            Some(NOTHING_SELECTED)
        } else if turnable {
            None
        } else {
            Some(NOT_TURNABLE)
        };
        if st.sel.len() > 1 {
            // Several: turning each where it is is what ships and objects usually want; turning together swings them round their centre.
            if crate::layout::add_unless(ui, turn_why, egui::Button::new("Turn each"))
                .on_hover_text("Turn every selected entry clockwise where it stands (the positions stay)")
                .clicked()
            {
                act = Some(Act::TurnEach(yaw));
            }
            if crate::layout::add_unless(ui, turn_why, egui::Button::new("Turn together"))
                .on_hover_text("Turn the selection clockwise about its shared centre: the entries swing round it (or drag the handle above it)")
                .clicked()
            {
                act = Some(Act::Turn(yaw));
            }
        } else if crate::layout::add_unless(ui, turn_why, egui::Button::new("Turn"))
            .on_hover_text("Turn the selection clockwise about its centre (or drag the handle above it)")
            .clicked()
        {
            act = Some(Act::Turn(yaw));
        }
    });
    if st.v3.on {
        crate::layout::group_row(ui, "3D view", "The 3D view's own tools", |ui| {
            crate::map::view3d::toolbar(ui, &mut st.v3);
            crate::map::docks::toolbar(ui, &mut st.t12); // T12
        });
    }
    // The mode line: what a click on the plan does now, then the last message.
    let mode = mode_text(st, &selection_text, turnable);
    message(ui, st, &mode);
    // T7: a player picked in the side column selects its start on the plan
    if let Some(r) = st.players.take_plan_select() {
        st.select_next = vec![r];
    }
    if st.players.armed.is_some() {
        st.place = None;
        st.ship_armed = false;
    }
    // end T7

    // T9 begin: the 2D plan or the 3D view. The 3D branch does what the plan's does below (the buttons' actions, the players' action)
    // against the same selection and returns; everything after this block is the plan.
    if st.v3.on {
        st.v3.feed(&project.root, &crate::map::project::scenery(project), &id, map, &scene, &st.sel, (st.view.snap.grid, st.view.world_half));
        // T12 begin: the scenery-points panel above the canvas; what it asks the project to write is done below with the other changes
        crate::map::docks::feed(&mut st.t12, project, map, &scene, &mut st.v3);
        crate::map::docks::show(ui, &mut st.t12);
        // T12 end
        let response = crate::map::view3d::canvas(ui, &mut st.v3);
        if let Some(c) = st.v3.click.take() {
            st.sel.retain_below(scene.markers.len());
            st.sel.click(c.hit.filter(|h| *h < scene.markers.len()), crate::map_edit::select::Mode::from_modifiers(c.shift, c.ctrl));
        }
        let (typing, delete_key) = (ui.ctx().egui_wants_keyboard_input(), ui.input(|i| i.key_pressed(egui::Key::Delete)));
        if delete_key && !typing && response.hovered() {
            act = Some(Act::Delete);
        }
        if let Some(dz) = st.v3.height.take() {
            let changes = crate::map::view3d::height_changes(map, &scene, &st.sel, dz);
            let label = change_label("Set height of", &scene, &st.sel);
            done(st, maps::change_entries(project, &id, &label, &changes), "");
        } else if st.t12.action.is_some() {
            // T12: a point dragged, added or deleted: one undo step of data/docks.json or data/crew_nodes.json
            match crate::map::docks::apply(project, &mut st.t12) {
                Some(Ok(label)) => {
                    st.error = None;
                    st.info = label;
                }
                Some(Err(e)) => st.error = Some(e),
                None => {}
            }
        } else if let Some(a) = t7_action.take() {
            if let Some(r) = players::apply(&mut st.players, project, &id, a) {
                st.select_next = vec![r];
            }
        } else if let Some(Act::Turn(yaw)) = act {
            let changes = view2d::turn_changes(map, &scene, &st.sel, yaw);
            let label = change_label("Turn", &scene, &st.sel);
            done(st, maps::change_entries(project, &id, &label, &changes), "");
        } else if let Some(Act::TurnEach(yaw)) = act {
            let changes = view2d::turn_each_changes(map, &scene, &st.sel, yaw);
            let label = change_label("Turn each of", &scene, &st.sel);
            done(st, maps::change_entries(project, &id, &label, &changes), "");
        } else if act == Some(Act::Delete) {
            delete_selected(st, project, &id, &scene);
        } else if act == Some(Act::Duplicate) {
            duplicate_selected(st, project, &id, &scene);
        }
        return;
    }
    // T9 end

    if std::mem::take(&mut st.fit) {
        st.view.fit_world(ui.available_rect_before_wrap(), st.view.world_half, 24.0);
    }
    // each placed object at its true footprint, under the dots (footprints are read a few at a time off this thread)
    st.browser.previews.set_root(&project.root, &crate::map::project::scenery(project));
    st.browser.previews.pump();
    st.catalogue(project, false);
    let cat = &st.cat.as_ref().expect("scanned just now").2;
    let outlines = st.outlines.get((project.cache_key(), id.clone()), map, &scene, cat, &mut st.browser.previews);
    if st.browser.previews.busy() {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
    }
    let out = plan_canvas_under(ui, &mut st.view, &scene.markers, &mut st.sel, |p, view, rect, sel, d| crate::map::outline::paint(p, &outlines, view, rect, sel, d));
    let rect = out.response.rect;
    st.rect = rect;

    // The turn handle: above the selection's centre; a drag turns the selection, one step on release.
    let mut turn = None;
    if let Some(c) = centre.filter(|_| out.moving.is_none()) {
        turn = turn_handle(ui, st, rect, c);
    }
    // While placing scenery: its footprint at true size under the cursor, where a click would put it.
    if let (Some(ty), Some(cursor), None) = (st.place.clone(), out.cursor_world, out.hovered) {
        ghost(ui, st, project, &scene, &ty, cursor, rect);
    }
    // While placing a ship: a ring where a click would put it.
    if let (true, Some(cursor), None) = (st.ship_armed, out.cursor_world, out.hovered) {
        let at = view2d::placement_pos(cursor, &scene, &st.view.snap);
        ui.painter_at(rect).circle_stroke(st.view.to_screen(rect, at), 8.0, egui::Stroke::new(1.0, Color32::from_rgb(120, 200, 255)));
    }
    let (typing, hovering) = (ui.ctx().egui_wants_keyboard_input(), out.response.hovered());
    let (delete_key, escape) = ui.input(|i| (i.key_pressed(egui::Key::Delete), i.key_pressed(egui::Key::Escape)));
    if delete_key && !typing && hovering {
        act = Some(Act::Delete);
    }
    if escape && (st.place.take().is_some() || std::mem::take(&mut st.ship_armed)) {
        st.info = "Placing stopped.".into();
    }
    // T7: Esc stops a start being placed; the formation preview is drawn over the plan
    if escape && st.players.armed.take().is_some() {
        st.players.info = "Placing stopped.".into();
    }
    players::draw_formations(&ui.painter_at(rect), &st.view, rect, map, &st.players);
    // end T7

    // At most one change per frame, against the scene that was drawn.
    // T8: the toolbar above took the project mutably, so the map is read again here (only when a change happens)
    let map_now = || maps::merged_view(project, &id).cloned().unwrap_or_default();
    if let Some(delta) = out.committed {
        let changes = view2d::move_changes(&map_now(), &scene, &st.sel, delta);
        let label = change_label("Move", &scene, &st.sel);
        done(st, maps::change_entries(project, &id, &label, &changes), "");
    } else if let Some(yaw) = turn {
        let changes = view2d::turn_changes(&map_now(), &scene, &st.sel, yaw);
        let label = change_label("Turn", &scene, &st.sel);
        done(st, maps::change_entries(project, &id, &label, &changes), "");
    } else if let Some(a) = t7_action.take() {
        // T7
        if let Some(r) = players::apply(&mut st.players, project, &id, a) {
            st.select_next = vec![r];
        }
        // end T7
    } else if let Some(Act::Turn(yaw)) = act {
        let changes = view2d::turn_changes(&map_now(), &scene, &st.sel, yaw);
        let label = change_label("Turn", &scene, &st.sel);
        done(st, maps::change_entries(project, &id, &label, &changes), "");
    } else if let Some(Act::TurnEach(yaw)) = act {
        let changes = view2d::turn_each_changes(&map_now(), &scene, &st.sel, yaw);
        let label = change_label("Turn each of", &scene, &st.sel);
        done(st, maps::change_entries(project, &id, &label, &changes), "");
    } else if act == Some(Act::Delete) {
        delete_selected(st, project, &id, &scene);
    } else if act == Some(Act::Duplicate) {
        duplicate_selected(st, project, &id, &scene);
    } else if out.response.clicked_by(egui::PointerButton::Primary)
        && out.hovered.is_none()
        && st.players.armed.is_some()
        && let Some(at) = out.cursor_world
    {
        // T7: a click on empty plan adds a player's start (or moves the one being placed)
        let at = view2d::placement_pos(at, &scene, &st.view.snap);
        if let Some(r) = players::place_click(&mut st.players, project, &id, at) {
            st.select_next = vec![r];
        }
        // end T7
    } else if out.response.clicked_by(egui::PointerButton::Primary)
        && out.hovered.is_none()
        && let (Some(ty), Some(at)) = (st.place.clone(), out.cursor_world)
    {
        place_at(st, project, &id, &scene, &ty, at, ui.input(|i| i.modifiers.shift));
    } else if out.response.clicked_by(egui::PointerButton::Primary)
        && out.hovered.is_none()
        && st.ship_armed
        && let Some(cursor) = out.cursor_world
    {
        let at = view2d::placement_pos(cursor, &scene, &st.view.snap);
        match crate::map::ships::add_ship(project, &id, st.ship_owner, st.ship_type.as_deref(), at) {
            Ok(index) => {
                st.select_next = vec![Ref::new(Array::Ships, index)];
                st.error = None;
                st.info = format!("Placed {} at {:.0}, {:.0}.", st.ship_type.as_deref().unwrap_or_default(), at[0], at[1]);
                st.ship_armed = ui.input(|i| i.modifiers.shift);
            }
            Err(e) => st.error = Some(e),
        }
    }
    // T8 begin: nebula polygons and the nebula and mine tools, on top of the plan (they take the pointer only while a tool is on)
    crate::map_edit::t8_tools::overlay(ui, &mut st.t8, project, &id, &st.view, rect);
    // T8 end
    crate::map::legend::show(ui, &mut st.legend, rect);
}

/// The mode line and the message line under it, one line of height each always ([`crate::layout::status_line_parts`], so the plan
/// never moves): `mode` (what a click does now, [`mode_text`]), then the last error in red or the last message, weaker, on a line
/// of its own so that a long mode does not cut it.
fn message(ui: &mut egui::Ui, st: &State, mode: &str) {
    crate::layout::status_line_parts(ui, &[egui::RichText::new(mode)]);
    let last = match &st.error {
        Some(e) => egui::RichText::new(e).color(crate::theme::DANGER),
        None => egui::RichText::new(&st.info).weak(),
    };
    crate::layout::status_line_parts(ui, &[last]);
}

/// What a click on the plan (or in the 3D view) does right now, in one sentence: the placing tool that is on, else what selecting
/// and dragging do. `selection` is [`view2d::describe`] of the selection.
fn mode_text(st: &State, selection: &str, turnable: bool) -> String {
    let selected = !st.sel.is_empty();
    if st.v3.on {
        return if selected {
            format!("{selection}. Drag the blue arrow to change its height.")
        } else {
            "Click a thing to select it (Shift adds, Ctrl toggles); right drag orbits the camera.".into()
        };
    }
    if let Some(t) = st.t8.mode_text() {
        return t;
    }
    if st.ship_armed {
        return format!("Click the plan to place {} for the owner picked. Shift places more than one; Esc stops.", st.ship_type.as_deref().unwrap_or("a ship"));
    }
    match (st.players.armed, &st.place) {
        (Some(players::Arm::NewPlayer), _) => return "Click the plan where the new player's start goes. Esc stops.".into(),
        (Some(players::Arm::StartOf(_)), _) => return "Click the plan where the selected player's start goes. Esc stops.".into(),
        (None, Some(ty)) => return format!("Click the plan to place {ty}. Shift places more than one; Esc stops."),
        (None, None) => {}
    }
    if selected {
        // placed ships have no heading of their own: no handle to turn them
        format!("{selection}. Drag to move it{}.", if turnable { "; the orange handle turns it" } else { "" })
    } else {
        "Click something to select it; drag to move it, or drag on empty space to select several.".into()
    }
}

/// What the "Selected" section asked for this frame.
#[derive(Clone, Debug, PartialEq)]
enum SelAct {
    /// The object (its index in `objects`) and the owner chosen (`None`: nobody).
    Owner(usize, Option<usize>),
    /// A number box: the step's label and the change when it changed the position or heading, and whether its edit ended (a drag
    /// let go, a typed number taken), which closes the undo step.
    Place(Option<(String, maps::Change)>, bool),
}

/// The "Selected" section of the side column: what is selected; for one entry, its position and heading in number boxes; for one
/// base, "Belongs to".
fn selected_section(ui: &mut egui::Ui, map: &serde_json::Value, scene: &Scene, sel: &Selection, owners: &owner::Owners, cat: &Catalogue) -> Option<SelAct> {
    let refs = view2d::selected_refs(scene, sel);
    if refs.is_empty() {
        // the mode line under the toolbar already says "Nothing selected" in its way: here only where to look
        ui.weak("Select something on the plan to see it here.");
        return None;
    }
    ui.add(egui::Label::new(view2d::describe(map, scene, sel, 0.0)).wrap());
    let [r] = refs.as_slice() else { return None };
    // the rest of the section is drawn while a box is dragged, so that it does not flicker out
    let placed = place_boxes(ui, map, *r);
    if r.array() != Array::Objects {
        return placed;
    }
    let Some(object) = doc::objects(map).get(r.index) else { return placed };
    let ty = doc::kind(object).unwrap_or_default();
    if !cat.kind(ty).takes_owner {
        ui.weak("Islands, rocks and other scenery belong to nobody: only a base has an owner.")
            .on_hover_text("The game gives an owner to the bases and the armed asteroids only: a class says so with its kind keys (kind, takes_owner) or inherits them from the class it is based on.");
        return placed;
    }
    let names = owners.names();
    let now = owner::owner_of(object, names.len());
    let mut chosen = None;
    let why_not = names.is_empty().then_some(match owners {
        owner::Owners::Map(_) => "The map has no players yet: add one with \"Player\" in the Add group.",
        owner::Owners::Mission(_) => "The mission has no players yet: add them in the Missions tab.",
    });
    ui.horizontal(|ui| {
        ui.label("Belongs to");
        let text = now.and_then(|p| names.get(p)).map_or("nobody", String::as_str);
        let combo = ui.add_enabled_ui(why_not.is_none(), |ui| {
            egui::ComboBox::from_id_salt(("base-owner", r.index)).selected_text(text).width(160.0).show_ui(ui, |ui| {
                if ui.selectable_label(now.is_none(), "nobody").clicked() {
                    chosen = Some(None);
                }
                for (i, n) in names.iter().enumerate() {
                    if ui.selectable_label(now == Some(i), n).clicked() {
                        chosen = Some(Some(i));
                    }
                }
            })
        });
        // PROVISIONAL: read in the engine's source, not played (map::owner's notes)
        let hover = format!(
            "Whose side the base fights for in the game, from {}. Nobody: it never fires. A map script's \"Setup Island\" rule can name another owner. Written as objects[{}].player",
            owners.source(),
            r.index
        );
        match why_not {
            Some(w) => combo.response.on_disabled_hover_text(w),
            None => combo.response.on_hover_text(hover),
        };
    });
    if doc::id(object).is_none() {
        ui.weak("It has no id: the game makes it a base only with one.");
    }
    chosen.map(|c| SelAct::Owner(r.index, c)).or(placed)
}

/// Number boxes for the position (x, y, height) and the heading of the one entry selected; a typed value is not snapped.
fn place_boxes(ui: &mut egui::Ui, map: &serde_json::Value, r: Ref) -> Option<SelAct> {
    let mut pos = view2d::position_of(map, r)?;
    let key = format!("{}[{}].{}", r.array().key(), r.index, doc::pos_key(r.array()));
    let name = format!("{} {}", r.array().key(), r.index);
    let (mut change, mut end) = (None, false);
    egui::Grid::new(("map-selected-place", r.array().key(), r.index)).num_columns(2).show(ui, |ui| {
        let before = pos;
        for (i, (label, hover)) in [
            ("x", "Across the map, west to east, in world units. Drag the box or type a number (not snapped to the grid)"),
            ("y", "Up the map, south to north, in world units. Drag the box or type a number (not snapped to the grid)"),
            ("Height", "Above (or below) the sailing plane, in world units: the 3D view's blue arrow sets it too"),
        ]
        .into_iter()
        .enumerate()
        {
            ui.label(label).on_hover_text(format!("{hover}. Written as {key}[{i}]"));
            let resp = ui.add(egui::DragValue::new(&mut pos[i]).speed(1.0).max_decimals(2).update_while_editing(false));
            end |= resp.drag_stopped() || resp.lost_focus();
            // leaving a box writes back the rounded number it shows: that is no edit
            if (pos[i] - before[i]).abs() < 0.005 {
                pos[i] = before[i];
            }
            ui.end_row();
        }
        if pos != before {
            change = Some((format!("Set position of {name}"), view2d::position_change(r, pos)));
        }
        if let Some(now) = view2d::heading_deg(map, r) {
            let mut deg = now;
            let stored = if r.array() == Array::Players { "forward" } else { "rot" };
            let mut hover = format!(
                "Which way it faces, in degrees clockwise from north (up the plan), as the plan's tick and turn handle show. Written as {}[{}].{stored}",
                r.array().key(),
                r.index
            );
            if !view2d::is_level(map, r) {
                hover.push_str(". It is tilted: a new heading turns it about the vertical and keeps the tilt");
            }
            ui.label("Heading").on_hover_text(&hover);
            let resp = ui.add(egui::DragValue::new(&mut deg).speed(1.0).max_decimals(1).suffix(" deg").update_while_editing(false)).on_hover_text(&hover);
            end |= resp.drag_stopped() || resp.lost_focus();
            // as for the position: the shown number written back on leaving the box is no edit
            if resp.changed()
                && (deg - now).abs() >= 0.05
                && let Some(ch) = view2d::heading_change(map, r, deg)
            {
                change = Some((format!("Set heading of {name}"), ch));
            }
            ui.end_row();
        }
    });
    (change.is_some() || end).then_some(SelAct::Place(change, end))
}

/// The result of a change: the error line, or the info line with `ok`.
fn done<T>(st: &mut State, r: Result<T, String>, ok: &str) {
    match r {
        Ok(_) => {
            st.error = None;
            st.info = ok.to_string();
        }
        Err(e) => st.error = Some(e),
    }
}

fn change_label(verb: &str, scene: &Scene, sel: &Selection) -> String {
    let refs = view2d::selected_refs(scene, sel);
    match refs.as_slice() {
        [r] => format!("{verb} {} {}", r.array().key(), r.index),
        many => format!("{verb} {} entries", many.len()),
    }
}

/// The list of maps (the mod's and the import's) and, under it, New map and Refresh.
fn map_list(ui: &mut egui::Ui, st: &mut State, project: &mut Project) {
    ui.strong("Maps");
    let dirty = project.dirty_rels();
    let rows: Vec<(String, &'static str, bool)> = st
        .maps
        .iter()
        .map(|m| {
            let prefix = format!("maps/{}/", m.id);
            let unsaved = dirty.iter().any(|r| r.starts_with(&prefix));
            // an original map with unsaved edits is changed already (undoing them all makes it original again)
            let tag = match (m.in_mod || unsaved, m.in_import) {
                (true, true) => "changed",
                (true, false) => "added",
                _ => "original",
            };
            (m.id.clone(), tag, unsaved)
        })
        .collect();
    // memoised: the check looks at the disk, and the list is drawn every frame
    thread_local! {
        static DELETABLE: crate::memo::Memo<(crate::project::CacheKey, Vec<String>), Vec<bool>> = Default::default();
    }
    let ids: Vec<String> = rows.iter().map(|r| r.0.clone()).collect();
    let deletable = DELETABLE.with(|m| m.get((project.cache_key(), ids.clone()), || ids.iter().map(|id| maps::can_delete_map(project, id)).collect()));
    let list: Vec<crate::entity_list::Row> =
        rows.iter().zip(deletable).map(|((id, tag, unsaved), deletable)| crate::entity_list::Row { id, tag, unsaved: *unsaved, deletable }).collect();
    // room under the list: its right-click hint (two lines when a map can be deleted), New map, Refresh and the map's line
    let height = (ui.available_height() - if list.iter().any(|r| r.deletable) { 150.0 } else { 110.0 }).max(100.0);
    let menu = crate::entity_list::Menu { duplicate: None, delete: Some("Delete map...") };
    match crate::entity_list::show(ui, "map-list", &list, &mut st.list_filter, st.map.as_deref(), crate::entity_list::Height::Fill(height), menu) {
        Some(crate::entity_list::Act::Select(id)) => st.show_map(project, &id),
        Some(crate::entity_list::Act::Delete(id)) => st.confirm = Some((id.clone(), maps::map_delete_confirm(project, &id))),
        Some(crate::entity_list::Act::Duplicate(_)) | None => {}
    }
    ui.horizontal(|ui| {
        let r = ui.add(egui::TextEdit::singleline(&mut st.new_id).hint_text("new map id").desired_width(110.0));
        let enter = crate::layout::entered(ui, &r) && !st.new_id.trim().is_empty();
        if crate::layout::add_if(ui, !st.new_id.trim().is_empty(), "Type an id for the new map first.", egui::Button::new("New map")).clicked() || enter {
            let id = st.new_id.trim().to_string();
            match maps::new_map(project, &id) {
                Ok(_) => {
                    st.maps_stale = true;
                    st.new_id.clear();
                    st.show_map(project, &id);
                }
                Err(e) => st.error = Some(e),
            }
        }
    });
    ui.horizontal(|ui| {
        if ui.small_button("Refresh").on_hover_text("List the maps again").clicked() {
            st.maps_stale = true;
        }
        // only a map the mod has alone; one of your game's maps is changed, not deleted
        if let Some(id) = st.map.clone().filter(|id| maps::can_delete_map(project, id))
            && ui.small_button("Delete map...").on_hover_text(format!("Remove maps/{id} from the mod, with its mission: a window lists its files and asks first")).clicked()
        {
            st.confirm = Some((id.clone(), maps::map_delete_confirm(project, &id)));
        }
    });
    if let Some(m) = st.map.as_ref().and_then(|id| st.maps.iter().find(|m| &m.id == id)) {
        ui.weak(map_text(m));
    }
}

fn map_text(m: &MapEntry) -> String {
    let origin = match (m.in_mod, m.in_import) {
        (true, true) => "original, changed by the mod",
        (true, false) => "the mod's own",
        _ => "original",
    };
    match &m.name {
        Some(n) if n != &m.id => format!("{} - {n} ({origin})", m.id),
        _ => format!("{} ({origin})", m.id),
    }
}

/// An optional snap: a checkbox and, when on, its step.
/// The two stay together when the row wraps: the row breaks before the checkbox when both would not fit (a nested `horizontal`
/// does not wrap as one piece).
fn opt_step(ui: &mut egui::Ui, label: &str, hover: &str, v: &mut Option<f32>, default: f32, range: std::ops::RangeInclusive<f32>) {
    let text = ui.painter().layout_no_wrap(label.to_string(), egui::TextStyle::Button.resolve(ui.style()), Color32::PLACEHOLDER).size().x;
    let s = ui.spacing();
    let needed = s.icon_width + s.icon_spacing + text + s.item_spacing.x + s.interact_size.x + 8.0;
    if ui.available_size_before_wrap().x < needed {
        ui.end_row();
    }
    let mut on = v.is_some();
    if ui.checkbox(&mut on, label).on_hover_text(hover).changed() {
        *v = on.then_some(default);
    }
    if let Some(x) = v {
        ui.add(egui::DragValue::new(x).update_while_editing(false).range(range).speed(0.5)).on_hover_text(hover);
    }
}

fn snap_row(ui: &mut egui::Ui, snap: &mut SnapSettings) {
    opt_step(ui, "Grid", "Moved and placed things land on a grid of this many units", &mut snap.grid, 10.0, 1.0..=500.0);
    opt_step(ui, "Angle", "Turns with the handle go by steps of this many degrees", &mut snap.angle_deg, 15.0, 1.0..=90.0);
    opt_step(ui, "Objects", "A moved or placed thing lands on another one within this many units (before the grid)", &mut snap.object_radius, 12.0, 1.0..=200.0);
}

/// The scenery browser's window and what it asks for: a type picked arms placing (and stops the other placing tools).
fn browser_window(ctx: &egui::Context, st: &mut State, project: &mut Project, owners: &[String]) {
    st.browser.previews.set_root(&project.root, &crate::map::project::scenery(project));
    st.browser.previews.pump();
    st.catalogue(project, false);
    let cat = &st.cat.as_ref().expect("scanned just now").2;
    let own = own_scenes(project);
    let plan = if st.rect.is_positive() { st.rect } else { ctx.content_rect() };
    match crate::map::browser::window(ctx, &mut st.browser, cat, &own, st.place.as_deref(), plan, owners) {
        Some(crate::map::browser::Act::Pick(t)) => {
            st.t8.stop();
            st.players.armed = None;
            st.ship_armed = false;
            st.error = None;
            st.info.clear(); // what a click does now is on the mode line
            st.place = Some(t);
        }
        Some(crate::map::browser::Act::Rescan) => {
            st.cat = None;
            st.browser.previews.reset();
        }
        Some(crate::map::browser::Act::Import(file)) => import_scenery(st, project, &file),
        None => {}
    }
}

/// "Import scenery model (.glb)...": copies `file` into the mod with its collision, scans again and shows the new type in the browser (or says why not there).
fn import_scenery(st: &mut State, project: &mut Project, file: &std::path::Path) {
    let r = crate::map::browser::import_model(project, file);
    if let Ok(name) = &r {
        st.cat = None;
        st.browser.previews.reset();
        // the 3D view's index of model files was made before the copy ("Generate collision" looks the model up there)
        st.v3.models.reset();
        st.browser.shown = Some(name.clone());
        st.browser.filter.clear();
    }
    st.browser.note = Some(r);
}

/// The scene names of the mod's own scenery models: under the mod's `models/`, not under your game's.
fn own_scenes(project: &Project) -> std::collections::BTreeSet<String> {
    thread_local! {
        static OWN: crate::memo::Memo<crate::project::CacheKey, std::collections::BTreeSet<String>> = Default::default();
    }
    OWN.with(|m| {
        m.get(project.cache_key(), || {
            let game = project.import.as_deref().map(catalogue::scene_files_in).unwrap_or_default();
            catalogue::scenery_models_in(&project.dir).into_iter().filter(|s| !game.contains(s)).collect()
        })
    })
}

/// The footprint of the type being placed, under the cursor at the place a click would put it; a ring while its model is read, or
/// when it has none.
fn ghost(ui: &egui::Ui, st: &mut State, project: &Project, scene: &Scene, ty: &str, cursor: [f32; 2], rect: Rect) {
    st.browser.previews.set_root(&project.root, &crate::map::project::scenery(project));
    st.browser.previews.pump();
    let Some(t) = st.catalogue(project, false).find(ty).cloned() else { return };
    st.browser.previews.want(&t);
    let at = view2d::placement_pos(cursor, scene, &st.view.snap);
    let p = ui.painter_at(rect);
    let view = &st.view;
    let ring = |p: &egui::Painter| p.circle_stroke(view.to_screen(rect, at), 8.0, egui::Stroke::new(1.0, Color32::from_rgb(120, 200, 255)));
    match st.browser.previews.get(ty) {
        Some(crate::map::browser::Slot::Ready(fp)) => crate::map::browser::paint_ghost(&p, fp, at, |w| view.to_screen(rect, w)),
        // no model to read: the ring alone, nothing to wait for
        Some(crate::map::browser::Slot::Failed(_)) => {
            ring(&p);
        }
        _ => {
            ring(&p);
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        }
    }
}

/// Draws the handle and returns the turn to apply when it was just released.
fn turn_handle(ui: &mut egui::Ui, st: &mut State, rect: Rect, centre: [f32; 2]) -> Option<f64> {
    let cs = st.view.to_screen(rect, centre);
    let hp = cs + vec2(0.0, -HANDLE_DIST);
    if !rect.contains(hp) {
        return None;
    }
    let resp = ui.interact(Rect::from_center_size(hp, vec2(18.0, 18.0)), ui.id().with("turn-handle"), Sense::drag());
    let resp = resp.on_hover_text("Drag to turn the selection about its centre").on_hover_cursor(egui::CursorIcon::Grab);
    let now: Option<Pos2> = ui.input(|i| i.pointer.latest_pos());
    let p = ui.painter_at(rect);
    let col = crate::map_edit::canvas::TURN_HANDLE;
    let mut released = None;
    if resp.dragged()
        && let Some(now) = now
    {
        let yaw = view2d::turn_between(cs, hp, now, &st.view.snap);
        st.turning = Some(yaw);
        p.line_segment([cs, now], egui::Stroke::new(1.5, col));
        p.text(now + vec2(12.0, 0.0), egui::Align2::LEFT_CENTER, format!("{:+.0} deg", yaw.to_degrees()), egui::FontId::monospace(12.0), col);
    } else {
        p.line_segment([cs, hp], egui::Stroke::new(1.0, col.gamma_multiply(0.5)));
    }
    if resp.drag_stopped() {
        released = st.turning.take().filter(|y| *y != 0.0);
    }
    crate::map_edit::canvas::paint_turn_handle(&p, hp);
    released
}

fn place_at(st: &mut State, project: &mut Project, id: &str, scene: &Scene, ty: &str, cursor: [f32; 2], keep_armed: bool) {
    let found = st.catalogue(project, false).find(ty).cloned();
    let Some(found) = found else {
        st.error = Some(format!("'{ty}' is not in the catalogue any more: pick it again"));
        st.place = None;
        return;
    };
    let at = view2d::placement_pos(cursor, scene, &st.view.snap);
    // a base is placed with its owner, and only with a class with guns (owner::place_refusal)
    match owner::place_scenery(project, id, &found, at, st.browser.owner) {
        Ok(index) => {
            st.select_next = vec![Ref::new(Array::Objects, index)];
            st.error = None;
            st.info = format!("Placed {ty} at {:.0}, {:.0}.", at[0], at[1]);
            st.check_after_place = found.kind().takes_owner;
            if !keep_armed {
                st.place = None;
            }
        }
        // an extending map that cannot take an added entry says why: shown as it is
        Err(e) => st.error = Some(e),
    }
}

fn delete_selected(st: &mut State, project: &mut Project, id: &str, scene: &Scene) {
    let refs = view2d::deletable_in_order(&view2d::selected_refs(scene, &st.sel));
    if refs.is_empty() {
        st.info = "Starts are not deleted here: they belong to the players.".into();
        return;
    }
    let mut n = 0;
    for r in &refs {
        if let Err(e) = maps::delete_entry(project, id, r.array(), r.index) {
            st.error = Some(e);
            break;
        }
        n += 1;
    }
    if n > 0 {
        st.sel.clear();
        st.error = None;
        st.info = format!("Deleted {n} entr{}.", if n == 1 { "y" } else { "ies" });
    }
}

fn duplicate_selected(st: &mut State, project: &mut Project, id: &str, scene: &Scene) {
    let refs = view2d::selected_refs(scene, &st.sel);
    let copies: Vec<(Array, serde_json::Value)> = match maps::merged_view(project, id) {
        Some(map) => refs.iter().filter_map(|&r| view2d::duplicate_entry(map, r, [view2d::DUPLICATE_OFFSET; 2])).collect(),
        None => vec![],
    };
    if copies.is_empty() {
        st.info = "Nothing to duplicate: starts belong to the players.".into();
        return;
    }
    let mut added = vec![];
    for (which, entry) in copies {
        match maps::add_entry(project, id, which, entry) {
            Ok(i) => added.push(Ref::new(which, i)),
            Err(e) => {
                st.error = Some(e);
                break;
            }
        }
    }
    if !added.is_empty() {
        st.error = None;
        st.info = format!("Duplicated {} entr{}.", added.len(), if added.len() == 1 { "y" } else { "ies" });
        st.select_next = added;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use std::path::Path;

    fn put(root: &Path, rel: &str, v: &Value) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, serde_json::to_string_pretty(v).unwrap()).unwrap();
    }

    /// A project over a synthetic import with one map `red`; returns (root, project).
    fn setup(name: &str) -> (PathBuf, project_panel::State) {
        let root = std::env::temp_dir().join(format!("ope-maps-panel-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (assets, m) = (root.join("assets"), root.join("mod"));
        put(
            &assets,
            "maps/red/map.json",
            &json!({"name": "Red", "world_half": 400.0, "objects": [
                {"type": "Isle_A", "id": 1, "pos": [-100.0, 50.0, 0.0], "scene": "Isle_A"},
                {"type": "Rock_B", "id": 2, "pos": [100.0, 50.0, 0.0], "scene": "Rock_B"}
            ]}),
        );
        std::fs::create_dir_all(&m).unwrap();
        let mut ps = project_panel::State::default();
        ps.project = Some(Project::open(&m, Some(assets)).unwrap());
        (root, ps)
    }

    struct Rig {
        ctx: egui::Context,
        st: State,
        ps: project_panel::State,
        t: f64,
    }

    const SCREEN: Rect = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1000.0, 700.0));

    impl Rig {
        fn new(name: &str) -> (PathBuf, Rig) {
            let (root, ps) = setup(name);
            (root, Rig { ctx: egui::Context::default(), st: State::default(), ps, t: 0.0 })
        }

        fn frame(&mut self, mut events: Vec<egui::Event>) {
            self.t += 0.05;
            events.insert(0, egui::Event::ModifiersChanged(egui::Modifiers::NONE));
            let raw = egui::RawInput { screen_rect: Some(SCREEN), time: Some(self.t), events, ..Default::default() };
            let (st, ps) = (&mut self.st, &mut self.ps);
            let mut full = self.ctx.run_ui(raw, |ui| tab(ui, st, ps));
            full.textures_delta.clear();
        }

        fn project(&mut self) -> &mut Project {
            self.ps.project.as_mut().unwrap()
        }

        /// Opens map `red` in the tab and lays it out (the first frames fit the view and learn the canvas rect).
        fn open_red(&mut self) {
            self.frame(vec![]);
            let id = "red";
            let p = self.ps.project.as_mut().unwrap();
            self.st.show_map(p, id);
            self.st.view.snap = SnapSettings::off();
            for _ in 0..3 {
                self.frame(vec![]);
            }
        }

        fn at(&self, w: [f32; 2]) -> Pos2 {
            self.st.view.to_screen(self.st.rect, w)
        }

        fn drag(&mut self, from: Pos2, to: Pos2) {
            self.frame(vec![egui::Event::PointerMoved(from)]);
            self.frame(vec![button(from, true)]);
            self.frame(vec![egui::Event::PointerMoved(from + (to - from) * 0.5)]);
            self.frame(vec![egui::Event::PointerMoved(to)]);
            self.frame(vec![button(to, false)]);
            self.frame(vec![]);
        }

        fn click(&mut self, at: Pos2) {
            self.frame(vec![egui::Event::PointerMoved(at)]);
            self.frame(vec![button(at, true)]);
            self.frame(vec![button(at, false)]);
            self.frame(vec![]);
        }

        fn map(&mut self) -> Value {
            maps::merged_view(self.project(), "red").unwrap().clone()
        }
    }

    fn button(p: Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE }
    }

    #[test]
    fn the_status_line_takes_the_same_height_empty_or_full() {
        let height = |error: Option<&str>, info: &str| {
            let st = State { error: error.map(str::to_string), info: info.to_string(), ..State::default() };
            let ctx = egui::Context::default();
            let mut h = 0.0;
            ctx.run_ui(egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 300.0))), ..Default::default() }, |ui| {
                let before = ui.cursor().min.y;
                message(ui, &st, &mode_text(&st, "", true));
                h = ui.cursor().min.y - before;
            })
            .textures_delta
            .clear();
            h
        };
        let empty = height(None, "");
        assert!(empty > 5.0);
        assert_eq!(height(None, "Click on the plan to place Rock."), empty);
        assert_eq!(height(Some(&"a very long refusal ".repeat(40)), ""), empty, "a long text is cut, not wrapped onto more lines");
        // a long mode does not cut the message: it has its own line (the canvas's width at 1280 px with the right column open)
        let ctx = egui::Context::default();
        let st = State { info: "Placed Base_Fort at 120, -340.".into(), ..State::default() };
        let mode = "Scenery Base_Fort #12 (Pirates): x 120.0, y -340.0, z 0.0, heading 90 deg. Drag to move it; the orange handle turns it.";
        let mut out =
            ctx.run_ui(egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(680.0, 300.0))), ..Default::default() }, |ui| message(ui, &st, mode));
        out.textures_delta.clear();
        let texts: Vec<String> = out.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some(t.galley.text().to_string()) } else { None }).collect();
        assert!(texts.iter().any(|t| t == "Placed Base_Fort at 120, -340."), "{texts:?}");
    }

    #[test]
    fn a_click_in_the_map_list_shows_that_map_and_a_long_id_does_not_widen_the_column() {
        use egui_kittest::kittest::Queryable;
        let (root, ps) = setup("list");
        let mut h = egui_kittest::Harness::builder()
            .with_size(egui::vec2(1000.0, 700.0))
            .build_ui_state(|ui, (st, ps): &mut (State, project_panel::State)| tab(ui, st, ps), (State::default(), ps));
        h.run();
        h.get_by_label("red  [original]").click();
        h.run();
        assert_eq!(h.state().0.map.as_deref(), Some("red"));
        let width = |h: &egui_kittest::Harness<(State, project_panel::State)>| h.get_by_label("Maps").rect().min.x;
        let before = width(&h);
        let st = &mut h.state_mut().0;
        st.maps.push(MapEntry { id: "a_very_long_map_identifier_that_goes_on_and_on_and_on".into(), in_mod: true, in_import: false, name: None });
        h.run();
        assert_eq!(width(&h), before);
        assert!(h.state().0.rect.width() > 300.0, "the canvas keeps its room: {:?}", h.state().0.rect);
        drop(h);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_tab_draws_without_a_project_and_with_a_map_and_changes_nothing() {
        let mut st = State::default();
        let mut ps = project_panel::State::default();
        let ctx = egui::Context::default();
        let raw = egui::RawInput { screen_rect: Some(SCREEN), ..Default::default() };
        ctx.run_ui(raw, |ui| tab(ui, &mut st, &mut ps)).textures_delta.clear();
        let (root, mut rig) = Rig::new("draw");
        rig.open_red();
        assert_eq!(rig.st.map.as_deref(), Some("red"));
        assert!(rig.st.error.is_none(), "{:?}", rig.st.error);
        assert!(rig.project().dirty_rels().is_empty());
        assert_eq!(rig.st.view.world_half, 400.0);
        // the map list and the side column take about 580 of the 1000 points
        assert!(rig.st.rect.width() > 400.0 && rig.st.rect.height() > 300.0, "the canvas gets the space under the toolbars: {:?}", rig.st.rect);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_drag_on_the_plan_moves_the_object_as_one_undo_step_and_undo_follows() {
        let (root, mut rig) = Rig::new("drag");
        rig.open_red();
        let from = rig.at([-100.0, 50.0]);
        let k = rig.st.view.scale;
        rig.drag(from, from + vec2(40.0 * k, -20.0 * k)); // 40 right, 20 up in world units
        let m = rig.map();
        let pos = doc::pos(&doc::objects(&m)[0]).unwrap();
        assert!((pos[0] + 60.0).abs() < 0.2 && (pos[1] - 70.0).abs() < 0.2, "{pos:?}");
        let p = rig.project();
        assert_eq!(p.undo_label(), Some("Move objects 0"));
        p.undo();
        assert!(p.undo_label().is_none(), "the drag was ONE step");
        rig.frame(vec![]);
        let m = rig.map();
        assert_eq!(doc::pos(&doc::objects(&m)[0]).unwrap(), [-100.0, 50.0, 0.0], "the plan follows undo");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn placing_adds_an_object_on_an_extending_map_and_the_refusal_text_shows() {
        let (root, mut rig) = Rig::new("place");
        rig.open_red();
        // the import's map has keyed entries (every object has an id), so a placed object is a keyed add
        rig.st.cat = Some((rig.project().root.clone(), rig.project().cache_key(), catalogue::scan(&rig.project().root)));
        assert!(rig.st.cat.as_ref().unwrap().2.find("Isle_A").is_some(), "the catalogue comes from the overlay");
        rig.st.place = Some("Isle_A".into());
        let at = rig.at([0.0, -150.0]);
        rig.click(at);
        let m = rig.map();
        assert_eq!(doc::objects(&m).len(), 3, "{:?} {:?}", rig.st.error, rig.st.info);
        let new = &doc::objects(&m)[2];
        assert_eq!((doc::kind(new), doc::id(new), doc::scene(new)), (Some("Isle_A"), Some(3), Some("Isle_A")));
        assert_eq!(rig.st.place, None, "one click places one");
        assert_eq!(rig.st.sel.iter().count(), 1, "the new object is selected");
        // a retail entry with no id makes the list unkeyed: add and delete are refused with the project's text
        let (root2, mut rig2) = Rig::new("refuse");
        put(
            &root2.join("assets"),
            "maps/red/map.json",
            &json!({"name": "Red", "world_half": 400.0, "objects": [{"type": "Decor", "pos": [0.0, 0.0, 0.0]}, {"type": "Isle_A", "id": 1, "pos": [50.0, 50.0, 0.0], "scene": "Isle_A"}]}),
        );
        rig2.ps.project.as_mut().unwrap().rebuild().unwrap();
        rig2.open_red();
        rig2.st.cat = Some((rig2.project().root.clone(), rig2.project().cache_key(), catalogue::scan(&rig2.project().root)));
        rig2.st.place = Some("Isle_A".into());
        let at = rig2.at([0.0, -150.0]);
        rig2.click(at);
        assert!(rig2.st.error.is_some(), "the refusal is shown");
        assert_eq!(doc::objects(&rig2.map()).len(), 2);
        let _ = (std::fs::remove_dir_all(&root), std::fs::remove_dir_all(&root2));
    }

    #[test]
    fn a_model_of_the_mod_no_map_uses_can_be_placed() {
        let (root, mut rig) = Rig::new("own-model");
        // an empty stand-in for a model of the mod's own; the scan reads names only
        let glb = root.join("mod/models/scenery/Own_Isle.glb");
        std::fs::create_dir_all(glb.parent().unwrap()).unwrap();
        std::fs::write(&glb, b"").unwrap();
        rig.project().rebuild().unwrap();
        rig.open_red();
        rig.st.cat = Some((rig.project().root.clone(), rig.project().cache_key(), catalogue::scan(&rig.project().root)));
        let t = rig.st.cat.as_ref().unwrap().2.find("Own_Isle").cloned().expect("the model is offered as a type");
        assert_eq!((t.scene(), t.uses), (Some("Own_Isle"), 0));
        rig.st.place = Some("Own_Isle".into());
        let at = rig.at([0.0, -150.0]);
        rig.click(at);
        let m = rig.map();
        let new = &doc::objects(&m)[2];
        assert_eq!((doc::kind(new), doc::scene(new)), (Some("Own_Isle"), Some("Own_Isle")), "{:?}", rig.st.error);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_scenery_model_added_from_the_browser_is_shown_and_offered_as_a_type() {
        let (root, mut rig) = Rig::new("import");
        rig.open_red();
        rig.st.browser.toggle();
        rig.frame(vec![]);
        let f = root.join("src/Own_Rock.glb");
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(&f, crate::map::glb::fixtures::cube([0.0; 3], [1.0; 4])).unwrap();
        import_scenery(&mut rig.st, rig.ps.project.as_mut().unwrap(), &f);
        assert_eq!(rig.st.browser.note, Some(Ok("Own_Rock".into())));
        assert_eq!(rig.st.browser.shown.as_deref(), Some("Own_Rock"));
        assert!(root.join("mod/models/scenery/Own_Rock.glb").is_file());
        rig.frame(vec![]);
        let t = rig.st.cat.as_ref().unwrap().2.find("Own_Rock").cloned().expect("scanned again");
        assert!(own_scenes(rig.project()).contains("Own_Rock") && t.uses == 0);
        // the same name again is refused, the reason kept for the window
        import_scenery(&mut rig.st, rig.ps.project.as_mut().unwrap(), &f);
        assert!(matches!(&rig.st.browser.note, Some(Err(e)) if e.contains("already a name of the mod's scenery")));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn delete_and_duplicate_are_undo_steps_and_select_what_they_made() {
        let (root, mut rig) = Rig::new("dupdel");
        rig.open_red();
        let at = rig.at([100.0, 50.0]);
        rig.click(at);
        assert_eq!(rig.st.sel.iter().collect::<Vec<_>>(), [1]);
        let scene = view2d::build_scene(&rig.map());
        duplicate_selected(&mut rig.st, rig.ps.project.as_mut().unwrap(), "red", &scene);
        rig.frame(vec![]);
        let m = rig.map();
        let new = &doc::objects(&m)[2];
        assert_eq!((doc::kind(new), doc::id(new), doc::pos(new)), (Some("Rock_B"), Some(3), Some([130.0, 80.0, 0.0])));
        assert_eq!(rig.st.sel.iter().collect::<Vec<_>>(), [2], "the copy is selected");
        let scene = view2d::build_scene(&m);
        delete_selected(&mut rig.st, rig.ps.project.as_mut().unwrap(), "red", &scene);
        rig.frame(vec![]);
        assert_eq!(doc::objects(&rig.map()).len(), 2);
        assert!(rig.st.sel.is_empty());
        let p = rig.project();
        assert_eq!(p.undo_label(), Some("Delete objects 3"));
        p.undo();
        p.undo();
        assert_eq!(doc::objects(maps::merged_view(p, "red").unwrap()).len(), 2);
        let _ = std::fs::remove_dir_all(&root);
    }

    // T7
    #[test]
    fn an_armed_click_on_the_plan_adds_a_player_with_its_start_as_one_undo_step() {
        let (root, mut rig) = Rig::new("t7click");
        rig.open_red();
        rig.st.players.armed = Some(players::Arm::NewPlayer);
        let at = rig.at([60.0, -40.0]);
        rig.click(at);
        let m = rig.map();
        let p = &doc::players(&m)[0];
        let s = doc::player_start(p).unwrap();
        assert!((s[0] - 60.0).abs() < 0.5 && (s[1] + 40.0).abs() < 0.5, "{s:?}");
        assert_eq!((rig.st.players.armed, rig.st.players.selected, rig.st.error.clone()), (None, Some(0), None));
        assert_eq!(rig.st.sel.len(), 1, "the new start is selected on the plan");
        rig.project().undo();
        assert!(rig.project().undo_label().is_none(), "ONE step");
        let _ = std::fs::remove_dir_all(&root);
    }
    // end T7

    #[test]
    fn t8_draw_a_nebula_by_clicks_drag_a_point_insert_one_and_place_a_mine() {
        let (root, mut rig) = Rig::new("t8");
        rig.open_red();
        rig.st.t8.start_draw("Storm");
        rig.frame(vec![]); // the toolbar changes, the canvas moves: let it settle
        rig.frame(vec![]);
        for w in [[-100.0, -100.0], [100.0, -100.0], [100.0, -200.0]] {
            let at = rig.at(w);
            rig.click(at);
        }
        assert_eq!(rig.st.t8.error, None);
        let first = rig.at([-100.0, -100.0]);
        rig.click(first); // the first point again closes it
        let m = rig.map();
        assert_eq!(doc::nebulae(&m).len(), 1, "{:?} {:?}", rig.st.t8.error, rig.st.t8.info);
        let poly = doc::nebula_polygon(&doc::nebulae(&m)[0]);
        let want = [[-100.0, -100.0], [100.0, -100.0], [100.0, -200.0]];
        assert!(poly.len() == 3 && poly.iter().zip(want).all(|(p, w)| (p[0] - w[0]).abs() < 0.01 && (p[1] - w[1]).abs() < 0.01), "{poly:?}");
        assert_eq!(rig.project().undo_label(), Some("New nebula Storm"));
        // drag point 1 (now editing) 30 units right
        let (from, k) = (rig.at([100.0, -100.0]), rig.st.view.scale);
        rig.drag(from, from + vec2(30.0 * k, 0.0));
        let poly = doc::nebula_polygon(&doc::nebulae(&rig.map())[0]);
        assert!((poly[1][0] - 130.0).abs() < 0.2 && (poly[1][1] + 100.0).abs() < 0.2, "{poly:?}");
        assert_eq!(rig.project().undo_label(), Some("Move point 1 of nebula Storm"));
        // a click on an edge adds a point
        let mid = rig.at([0.0, -100.0]);
        rig.click(mid);
        assert_eq!(doc::nebula_polygon(&doc::nebulae(&rig.map())[0]).len(), 4, "{:?}", rig.st.t8.error);
        // a mine
        rig.st.t8.arm_mine("Bullet_StarMine_Med");
        rig.frame(vec![]);
        rig.frame(vec![]);
        let at = rig.at([0.0, 150.0]);
        rig.click(at);
        let m = rig.map();
        assert_eq!(doc::mines(&m).len(), 1, "{:?}", rig.st.t8.error);
        assert_eq!((doc::kind(&doc::mines(&m)[0]), doc::id(&doc::mines(&m)[0])), (Some("Bullet_StarMine_Med"), Some(3)));
        // with no tool on, a click on the plan selects as before
        rig.st.t8.start_edit(0, "Storm");
        rig.st.t8.start_draw("x");
        rig.st.t8.arm_mine("x");
        rig.frame(vec![]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_plan_starts_under_the_toolbar_and_a_nebula_picked_or_drawn_does_not_move_it() {
        let (root, mut rig) = Rig::new("band");
        rig.open_red();
        crate::map::nebula::create(rig.project(), "red", "Fog", &[[0.0, 0.0], [50.0, 0.0], [50.0, 50.0]]).unwrap();
        rig.frame(vec![]);
        rig.frame(vec![]);
        let top = rig.st.rect.min.y;
        assert!(top < 160.0, "no empty band between the toolbar and the plan: the plan starts at {top}");
        rig.st.t8.start_edit(0, "Fog");
        rig.frame(vec![]);
        rig.frame(vec![]);
        assert_eq!(rig.st.rect.min.y, top, "the picked nebula's form is in the side column, not above the plan");
        rig.st.t8.start_draw("Storm");
        rig.frame(vec![]);
        rig.frame(vec![]);
        assert_eq!(rig.st.rect.min.y, top, "drawing a nebula does not move the plan");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_mode_line_says_what_a_click_does_for_each_tool() {
        let (root, mut rig) = Rig::new("mode");
        rig.open_red();
        let mode = |rig: &Rig| mode_text(&rig.st, "Scenery Isle_A #1: x -100.0", true);
        assert!(mode(&rig).starts_with("Click something to select it"), "{}", mode(&rig));
        rig.st.place = Some("Rock_B".into());
        assert_eq!(mode(&rig), "Click the plan to place Rock_B. Shift places more than one; Esc stops.");
        rig.st.place = None;
        rig.st.t8.arm_mine("Bullet_StarMine_Med");
        assert!(mode(&rig).starts_with("Click the plan to place a mine Bullet_StarMine_Med."), "{}", mode(&rig));
        rig.st.t8.start_draw("Storm");
        assert!(mode(&rig).starts_with("Click the points of nebula Storm on the plan (0 so far)"), "{}", mode(&rig));
        rig.st.t8.stop();
        rig.st.players.armed = Some(players::Arm::NewPlayer);
        assert!(mode(&rig).contains("new player's start"), "{}", mode(&rig));
        rig.st.players.armed = None;
        rig.st.sel.add(0);
        assert!(mode(&rig).starts_with("Scenery Isle_A #1: x -100.0. Drag to move it"), "{}", mode(&rig));
        assert!(mode(&rig).contains("orange handle"), "{}", mode(&rig));
        assert_eq!(mode_text(&rig.st, "Ship 1", false), "Ship 1. Drag to move it.", "a placed ship has no handle to turn it");
        rig.st.v3.on = true;
        assert!(mode(&rig).contains("blue arrow"), "{}", mode(&rig));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_base_is_given_to_a_player_and_back_to_nobody_one_undo_step_each_and_the_plan_says_whose_it_is() {
        let (root, mut rig) = Rig::new("owner");
        put(
            &root.join("assets"),
            "maps/red/map.json",
            &json!({"name": "Red", "world_half": 400.0,
            "players": [{"name": "Navy", "start": [0.0, -200.0, 0.0]}, {"name": "Pirates", "start": [0.0, 200.0, 0.0]}],
            "objects": [
                {"type": "Base_Fort", "id": 1, "pos": [-100.0, 50.0, 0.0], "scene": "Fort", "player": -1},
                {"type": "Rock_B", "id": 2, "pos": [100.0, 50.0, 0.0], "scene": "Rock_B"}
            ]}),
        );
        rig.project().rebuild().unwrap();
        rig.open_red();
        let owners = owner::owners(rig.project(), "red");
        assert_eq!(owners, owner::Owners::Map(vec!["Navy".into(), "Pirates".into()]));
        owner::set_owner(rig.project(), "red", 0, Some(1), owners.names()).unwrap();
        assert_eq!(rig.map()["objects"][0]["player"], json!(1));
        assert_eq!(rig.project().undo_label(), Some("Give Base_Fort #1 to Pirates"));
        let mut scene = view2d::build_scene(&rig.map());
        owner::label_owners(&mut scene, &rig.map(), owners.names(), &Catalogue::default());
        assert_eq!(scene.markers[0].label, "Base_Fort #1 (Pirates)");
        assert_eq!(scene.markers[1].label, "Rock_B #2", "a rock takes no owner");
        owner::set_owner(rig.project(), "red", 0, None, owners.names()).unwrap();
        assert_eq!(rig.map()["objects"][0]["player"], json!(-1));
        // the same owner again writes nothing
        owner::set_owner(rig.project(), "red", 0, None, owners.names()).unwrap();
        let p = rig.project();
        p.undo();
        assert_eq!(maps::merged_view(p, "red").unwrap()["objects"][0]["player"], json!(1), "giving back was ONE step");
        p.undo();
        assert!(p.undo_label().is_none());
        // a player who owns a base is not deleted; a later one's base is renumbered with the delete
        owner::set_owner(rig.project(), "red", 0, Some(0), owners.names()).unwrap();
        assert!(players::delete_player(rig.project(), "red", 0).unwrap_err().contains("owns Base_Fort"));
        owner::set_owner(rig.project(), "red", 0, Some(1), owners.names()).unwrap();
        players::delete_player(rig.project(), "red", 0).unwrap();
        assert_eq!(rig.map()["objects"][0]["player"], json!(0), "Pirates is player 0 now");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_selected_section_offers_belongs_to_for_a_base_only() {
        use egui_kittest::kittest::Queryable;
        let map = json!({"players": [{"name": "Navy"}], "objects": [
            {"type": "Base_Fort", "id": 1, "pos": [0.0, 0.0, 0.0], "player": 0},
            {"type": "Rock", "id": 2, "pos": [50.0, 0.0, 0.0]}
        ]});
        let scene = view2d::build_scene(&map);
        let owners = owner::Owners::Map(vec!["Navy".into()]);
        for (pick, base) in [(0, true), (1, false)] {
            let mut sel = Selection::new();
            sel.add(pick);
            let (map, scene, owners) = (map.clone(), scene.clone(), owners.clone());
            let mut h = egui_kittest::Harness::new_ui(move |ui| {
                selected_section(ui, &map, &scene, &sel, &owners, &Catalogue::default());
            });
            h.run();
            assert_eq!(h.query_by_label("Belongs to").is_some(), base);
        }
        // a mission map with no players says where they are added
        let mission = owner::Owners::Mission(vec![]);
        let mut sel = Selection::new();
        sel.add(0);
        let mut h = egui_kittest::Harness::new_ui(move |ui| {
            selected_section(ui, &map, &scene, &sel, &mission, &Catalogue::default());
        });
        h.run();
        assert!(h.query_by_label("Belongs to").is_some());
    }

    #[test]
    fn the_selected_boxes_set_position_and_heading_one_undo_step_per_box_and_keep_the_tilt() {
        use egui_kittest::kittest::Queryable;
        let (root, mut rig) = Rig::new("boxes");
        rig.open_red();
        let r = Ref::new(Array::Objects, 0);
        // a drag of the x box: three frames' values, one step; the heading box the same; z and y left as they were
        for x in [-90.0, -80.0, -75.5] {
            let ch = view2d::position_change(r, [x, 50.0, 0.0]);
            maps::change_entries_typed(rig.project(), "red", "Set position of objects 0", &[ch], true).unwrap();
        }
        for deg in [10.0, 20.0, 45.0] {
            let ch = view2d::heading_change(&rig.map(), r, deg).unwrap();
            maps::change_entries_typed(rig.project(), "red", "Set heading of objects 0", &[ch], true).unwrap();
        }
        let m = rig.map();
        assert_eq!(doc::pos(&doc::objects(&m)[0]), Some([-75.5, 50.0, 0.0]));
        assert!((view2d::heading_deg(&m, r).unwrap() - 45.0).abs() < 1e-3);
        let p = rig.project();
        assert_eq!(p.undo_label(), Some("Set heading of objects 0"));
        p.undo();
        assert_eq!(p.undo_label(), Some("Set position of objects 0"), "the three headings were ONE step");
        p.undo();
        assert!(p.undo_label().is_none(), "the three positions were ONE step");
        // the boxes are there for an object, with no heading for a mine
        let map = json!({"objects": [{"type": "Rock", "pos": [0.0, 0.0, 0.0]}], "mines": [{"type": "M", "pos": [5.0, 0.0, 0.0]}]});
        for (pick, heading) in [(0, true), (1, false)] {
            let scene = view2d::build_scene(&map);
            let mut sel = Selection::new();
            sel.add(pick);
            let (map, owners) = (map.clone(), owner::Owners::Map(vec![]));
            let mut h = egui_kittest::Harness::new_ui(move |ui| {
                selected_section(ui, &map, &scene, &sel, &owners, &Catalogue::default());
            });
            h.run();
            assert!(h.query_by_label("x").is_some() && h.query_by_label("Height").is_some());
            assert_eq!(h.query_by_label("Heading").is_some(), heading);
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_map_lists_and_a_new_map_opens_on_a_mod_of_its_own() {
        let (root, mut rig) = Rig::new("new");
        rig.frame(vec![]);
        assert!(rig.st.maps.iter().any(|m| m.id == "red" && m.in_import && !m.in_mod));
        maps::new_map(rig.project(), "mine").unwrap();
        rig.st.maps_stale = true;
        let p = rig.ps.project.as_mut().unwrap();
        rig.st.show_map(p, "mine");
        rig.frame(vec![]);
        assert_eq!(rig.st.map.as_deref(), Some("mine"));
        assert!(rig.st.maps.iter().any(|m| m.id == "mine" && m.in_mod));
        assert_eq!(rig.st.view.world_half, 1000.0, "the new map's own world_half");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn switching_maps_clears_the_backdrop_path_and_its_message() {
        let (root, mut rig) = Rig::new("switch");
        rig.open_red();
        rig.st.settings.picture = "/tmp/other/backdrop.png".into();
        rig.st.settings.info = "Copied to maps/red/backdrop.png.".into();
        maps::new_map(rig.project(), "mine").unwrap();
        let p = rig.ps.project.as_mut().unwrap();
        rig.st.show_map(p, "mine");
        rig.frame(vec![]);
        assert!(rig.st.settings.picture.is_empty() && rig.st.settings.info.is_empty(), "{:?} {:?}", rig.st.settings.picture, rig.st.settings.info);
        let _ = std::fs::remove_dir_all(&root);
    }
}
