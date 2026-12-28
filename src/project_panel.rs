//! The mod project's panels: the left section (open, new, save, undo, layers, notices), the problems list at the bottom and the
//! "Mod" tab. Drawing only: the state and every rule live in [`crate::project`].

use bevy::prelude::{Res, ResMut, Resource, Time};
use bevy_egui::egui;
use openprocyon::authoring::{Finding, Level};
use std::path::{Path, PathBuf};

use crate::project::layers::LayerKind;
use crate::project::problems::{self, Checker};
use crate::project::{NewMod, Notice, Project};
#[cfg(test)]
use egui_kittest::kittest::Queryable;

/// What the user clicked in the problems list: later packages open the file and the field. `pointer` is the finding's JSON pointer.
#[derive(Resource, Default, Clone, Debug, PartialEq, Eq)]
pub struct Focus {
    pub rel: String,
    pub pointer: String,
}

/// Which tab edits the file a problem names, and what to open there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Destination {
    /// The Mod tab's `mod.json` form.
    ModJson,
    /// The Ships tab (it selects the ship and the field itself).
    Ships,
    /// The Weapons tab (it selects the entry and the field itself).
    Weapons,
    /// The Maps tab, showing map `id` (`maps/<id>/map.json`).
    Map(String),
    /// The Missions tab, with mission or skirmish script `id` open (any other file under `maps/<id>/`).
    Mission(String),
}

/// Where a click on a problem in file `rel` leads; `None` for a file no tab edits.
pub fn destination(rel: &str) -> Option<Destination> {
    if rel == "mod.json" {
        return Some(Destination::ModJson);
    }
    if crate::ships_panel::ship_id_of(rel).is_some() {
        return Some(Destination::Ships);
    }
    if crate::weapons_panel::Table::of_file(rel).is_some() {
        return Some(Destination::Weapons);
    }
    let (id, file) = rel.strip_prefix("maps/")?.split_once('/')?;
    if id.is_empty() || file.is_empty() {
        return None;
    }
    Some(if file == crate::map::doc::MAP_FILE { Destination::Map(id.into()) } else { Destination::Mission(id.into()) })
}

/// Where the open mod's unsaved documents are edited (one entry per document; files no tab edits are left out).
pub fn unsaved_places(st: &State) -> Vec<Destination> {
    st.project.as_ref().map_or(vec![], |p| p.dirty_rels().iter().filter_map(|r| destination(r)).collect())
}

/// The status line after a mod folder `dir` was opened, or made (`created`; its details file and licence are new).
fn opened_status(dir: &Path, created: bool) -> String {
    if created { format!("Made a new mod in {}.", dir.display()) } else { format!("Opened the mod in {}.", dir.display()) }
}

/// Why the folder `dir` cannot be opened as a mod: it has no `mod.json`. Opening any folder as a mod would make every file in it
/// "the mod's" (and pack them all in an export), and a save would write into it. `None` when it has one, or when `dir` is not a
/// folder at all (the open says so itself).
pub fn not_a_mod(dir: &Path) -> Option<String> {
    (dir.is_dir() && !dir.join("mod.json").is_file()).then(|| {
        let name = dir.file_name().map_or_else(|| dir.display().to_string(), |n| n.to_string_lossy().into_owned());
        format!("\"{name}\" is not a mod: it has no mod.json, so it was not opened. To start a mod, use \"New mod...\": it makes a new folder for it.")
    })
}

/// The open mod, its problems and the messages to show.
#[derive(Resource, Default)]
pub struct State {
    pub project: Option<Project>,
    checker: Checker,
    /// The latest `check_mod` result, errors first.
    pub findings: Vec<Finding>,
    /// [`Project::revision`] when the check under way started, and when the check `findings` come from started (`None`: no check
    /// of this mod has finished yet). A different revision now means the mod changed since ([`State::last_check`]).
    check_rev: Option<u64>,
    checked_rev: Option<u64>,
    notices: Vec<Notice>,
    pub(crate) status: String,
    seconds: f32,
    /// Counts the times the user opened or made a mod folder; the tabs forget their selection when it changes ([`forget_selection`]).
    pub opened: u64,
    /// The mod bar's "New mod" window while it is open (folder, id, author, licence).
    pub new_form: Option<crate::new_mod::NewForm>,
    /// Where the last new mod was made (the folder it was made in): the next "New mod" window starts there. For this run only.
    pub new_location: Option<PathBuf>,
    /// The problems drawer is closed. It closes when a check finds nothing and opens when one finds problems where there were none
    /// ([`problems::drawer_closed_after_check`]); the problem counts in the mod bar open and close it by hand.
    pub problems_hidden: bool,
    /// "Open mod..." was pressed outside the mod bar (the read-only bar): the mod bar shows the folder picker, as it knows the import.
    pub open_asked: bool,
    /// Where the recently opened mods are kept ([`crate::recent`]); `None` keeps no list (tests).
    pub recent_file: Option<PathBuf>,
    /// The recently opened mods, newest first.
    pub recent: Vec<PathBuf>,
    /// The Start screen's update-check option ([`crate::update_check`]); its file is `None` in tests and screenshot runs.
    pub updates: crate::update_check::Setting,
    /// [`Project::steps`] when the status line last looked: a new value is a new step.
    seen_steps: u64,
    /// The step the status line offers to undo, with its label: the last step, when it deleted or removed something.
    undo_offer: Option<(u64, String)>,
    /// Ctrl+S was pressed in a text field: the save waits one frame so the field's own commit (on losing focus) is in it.
    save_after: bool,
    /// The window's close button was pressed with unsaved documents: [`quit_dialog`] asks what to do.
    pub quit_asked: bool,
    /// The user chose to quit: the app exits on the next frame.
    pub quit_now: bool,
    /// A click in the problems list named a field of `mod.json`: the Mod tab outlines it and scrolls to it (a JSON pointer).
    pub mod_focus: Option<String>,
    /// A mod being opened or made on a worker thread ([`State::open_in_background`]); [`opening_window`] shows it.
    pub opening: Option<Opening>,
}

/// What [`Project::open`] / [`Project::create_with`] gave: the project and whether `mod.json` was written.
type Opened = Result<(Project, bool), String>;

/// A mod folder being opened off the UI thread: building the merged view over a large import takes seconds, and the window must
/// keep drawing meanwhile (a frozen window looks like a crash).
pub struct Opening {
    pub dir: PathBuf,
    pub since: std::time::Instant,
    /// Made from the "New mod" window: that window closes when it worked.
    from_form: bool,
    rx: std::sync::Mutex<std::sync::mpsc::Receiver<Opened>>,
}

impl State {
    /// Closes the open mod (the caller has made sure nothing is unsaved). The tabs forget their selection, as after opening another.
    pub fn close(&mut self) {
        if let Some(p) = self.project.take() {
            self.status = format!("Closed {}.", p.name());
        }
        // a check of the closed mod may still be running: its findings must not come back with no mod open
        self.checker.cancel();
        self.findings.clear();
        self.checked_rev = None;
        self.notices.clear();
        self.opened += 1;
    }

    /// Shows `text` as the mod's status message.
    pub fn set_status(&mut self, text: String) {
        self.status = text;
    }

    /// Adds `more` to the status line after what it says now (a save's error, then why what waited for it did not start).
    pub fn append_status(&mut self, more: &str) {
        self.status = if self.status.is_empty() { more.to_string() } else { format!("{} {more}", self.status.trim_end()) };
    }

    /// The number of documents with unsaved edits (0 with no mod open).
    pub fn unsaved(&self) -> usize {
        self.project.as_ref().map_or(0, |p| p.dirty_rels().len())
    }

    /// The window's close button was pressed: quit at once when nothing is unsaved, else ask first.
    pub fn close_requested(&mut self) {
        if self.unsaved() == 0 {
            self.quit_now = true;
        } else {
            self.quit_asked = true;
        }
    }

    /// Opens the mod folder `dir` (or makes one of it with `create`). Without `create`, a folder with no `mod.json` is refused
    /// ([`not_a_mod`]): it is not opened, and nothing is written there.
    pub fn open(&mut self, dir: &Path, import: Option<PathBuf>, create: bool) {
        if let Some(why) = (!create).then(|| not_a_mod(dir)).flatten() {
            self.status = why;
            return;
        }
        let made = if create { Project::create(dir, import) } else { Project::open(dir, import).map(|p| (p, false)) };
        match made {
            Ok((p, created)) => {
                let status = opened_status(dir, created);
                self.install(p, status);
                self.opened += 1;
            }
            Err(e) => self.status = e,
        }
    }

    /// [`State::open`] on a worker thread: the window keeps drawing and [`opening_window`] says what is happening. [`State::tick`]
    /// installs the project when it is ready. A second request while one runs is ignored.
    pub fn open_in_background(&mut self, dir: &Path, import: Option<PathBuf>, create: bool) {
        if let Some(why) = (!create).then(|| not_a_mod(dir)).flatten() {
            self.status = why;
            return;
        }
        let d = dir.to_path_buf();
        self.spawn_open(dir, false, move || if create { Project::create(&d, import) } else { Project::open(&d, import).map(|p| (p, false)) });
    }

    /// Opens the "New mod" window, starting at the place the last new mod was made in.
    pub fn new_mod_form(&mut self) {
        self.new_form = Some(crate::new_mod::NewForm::at(self.new_location.clone()));
    }

    /// The folder `form` makes the mod in, when it may: else the refusal is the status line and `None`.
    fn new_mod_target(&mut self, form: &crate::new_mod::NewForm, import: Option<&Path>) -> Option<PathBuf> {
        if let Some(why) = form.refusal(import) {
            self.status = why;
            return None;
        }
        form.target()
    }

    /// [`State::make_new`] on a worker thread, as [`State::open_in_background`]; the form closes once the mod is made.
    pub fn make_new_in_background(&mut self, form: &crate::new_mod::NewForm, import: Option<PathBuf>) {
        let Some(dir) = self.new_mod_target(form, import.as_deref()) else { return };
        let new = NewMod { id: Some(form.id.clone()), licence: form.licence, author: form.author.clone(), folders: Vec::new(), category: form.category.clone() };
        let d = dir.clone();
        self.spawn_open(&dir, true, move || Project::create_with(&d, import, &new));
    }

    fn spawn_open(&mut self, dir: &Path, from_form: bool, work: impl FnOnce() -> Opened + Send + 'static) {
        if self.opening.is_some() {
            return;
        }
        // the open mod's unsaved edits would be dropped with it, as Close mod refuses to do
        if let Some(why) = self.open_refusal() {
            self.status = why.into();
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).unwrap_or_else(|_| Err("opening the mod stopped unexpectedly".into()));
            let _ = tx.send(r);
        });
        self.opening = Some(Opening { dir: dir.to_path_buf(), since: std::time::Instant::now(), from_form, rx: std::sync::Mutex::new(rx) });
    }

    /// Why another mod cannot be opened or made now: the open one has unsaved edits (they would be lost); `None` when it can.
    pub fn open_refusal(&self) -> Option<&'static str> {
        (self.unsaved() > 0).then_some("Save the unsaved files first (or undo them): opening another mod closes this one")
    }

    /// Takes in a background open that has finished (called by [`State::tick`]); returns whether one did.
    pub fn poll_opening(&mut self) -> bool {
        let Some(o) = &self.opening else { return false };
        let got = match o.rx.lock().map(|rx| rx.try_recv()) {
            Ok(Ok(r)) => r,
            Ok(Err(std::sync::mpsc::TryRecvError::Empty)) => return false,
            _ => Err("opening the mod stopped unexpectedly".into()),
        };
        let Some(o) = self.opening.take() else { return false };
        match got {
            Ok((p, created)) => {
                let status = opened_status(&o.dir, created);
                self.install(p, status);
                self.opened += 1;
                if o.from_form {
                    self.new_form = None;
                    self.new_location = o.dir.parent().map(Path::to_path_buf);
                }
            }
            Err(e) => self.status = e,
        }
        true
    }

    /// Makes the mod the form describes (in a new folder named after the id inside the chosen place; id, author and licence as
    /// chosen) and opens it, like [`State::open`] with `create`. The form stays open when it fails, so another place can be tried.
    pub fn make_new(&mut self, form: &crate::new_mod::NewForm, import: Option<PathBuf>) {
        let Some(dir) = self.new_mod_target(form, import.as_deref()) else { return };
        let new = NewMod { id: Some(form.id.clone()), licence: form.licence, author: form.author.clone(), folders: Vec::new(), category: form.category.clone() };
        match Project::create_with(&dir, import, &new) {
            Ok((p, created)) => {
                let status = opened_status(&dir, created);
                self.install(p, status);
                self.opened += 1;
                self.new_form = None;
                self.new_location = form.location.clone();
            }
            Err(e) => self.status = e,
        }
    }

    /// Makes `project` the open mod, showing `status`.
    pub fn install(&mut self, project: Project, status: String) {
        if let Some(file) = &self.recent_file {
            crate::recent::push(&mut self.recent, &project.dir);
            if let Err(e) = crate::recent::save(file, &self.recent) {
                eprintln!("procyon-editor: recent mods: {e}");
            }
        }
        self.status = status;
        self.project = Some(project);
        self.notices.clear();
        self.findings.clear();
        self.checked_rev = None;
        self.problems_hidden = true; // until the check finds something
        self.check();
    }

    /// Starts the mod check on a thread (`authoring::check_mod_in`).
    pub fn check(&mut self) {
        if let Some(p) = &mut self.project {
            // Unsaved documents are part of the check (the engine reads a scratch copy that has them written), not only the folder.
            match p.check_dir() {
                Ok(dir) => {
                    self.check_rev = Some(p.revision());
                    self.checker.start(dir, p.import.clone());
                }
                Err(e) => self.status = format!("cannot prepare the check: {e}"),
            }
        }
    }

    /// Drops the check under way: its findings are not taken in (tests).
    #[cfg(test)]
    pub fn cancel_check(&mut self) {
        self.checker.cancel();
    }

    /// A check of the mod is under way.
    pub fn checking(&self) -> bool {
        self.checker.running()
    }

    /// What the last finished mod check found, for the export: its error and warning counts ([`problems::counts`]), or that the
    /// mod changed since, or that it was not checked yet. Informational: the export does not wait for it.
    pub fn last_check(&self) -> String {
        let s = |n: usize| if n == 1 { "" } else { "s" };
        match (self.checked_rev, self.project.as_ref().map(Project::revision)) {
            _ if self.checker.running() => "Checking the mod...".into(),
            (None, _) => "Not checked yet.".into(),
            (Some(at), Some(now)) if at != now => "Not checked since the last change.".into(),
            _ => {
                let (errors, warnings) = problems::counts(&self.findings);
                format!("Last check: {errors} error{}, {warnings} warning{}.", s(errors), s(warnings))
            }
        }
    }

    /// Saves every changed document and checks again.
    pub fn save(&mut self) {
        let Some(p) = &mut self.project else { return };
        let report = p.save();
        self.status = match (report.written.len() + report.deleted.len(), report.errors.is_empty()) {
            (0, true) => "Nothing to save.".into(),
            (n, true) if report.deleted.is_empty() => format!("Saved {n} file{}.", if n == 1 { "" } else { "s" }),
            (n, true) => format!("Saved {n} file{} ({} deleted: back to the original).", if n == 1 { "" } else { "s" }, report.deleted.len()),
            (_, false) => report.errors.join("; "),
        };
        for w in report.warnings {
            self.notices.push(Notice { rel: String::new(), text: w, conflict: false });
        }
        if report.raised {
            let text = format!("game_version raised to {}: this editor saved the mod.", openprocyon::authoring::ENGINE_VERSION);
            self.notices.push(Notice { rel: "mod.json".into(), text, conflict: false });
        }
        self.check();
    }

    /// Called every frame: about once a second looks at the files on disk, and takes in a finished check.
    pub fn tick(&mut self, dt: f32) {
        self.poll_opening();
        if let Some(found) = self.checker.poll() {
            let total = |f: &[Finding]| {
                let (e, w) = problems::counts(f);
                e + w
            };
            self.problems_hidden = problems::drawer_closed_after_check(self.problems_hidden, total(&self.findings), total(&found));
            self.findings = found;
            self.checked_rev = self.check_rev;
        }
        self.seconds += dt;
        if self.seconds < 1.0 {
            return;
        }
        self.seconds = 0.0;
        if let Some(p) = &mut self.project {
            let notes = p.poll();
            if !notes.is_empty() {
                self.notices.extend(notes.into_iter().filter(|n| !n.conflict));
                self.check();
            }
        }
    }
}

/// After another mod folder was opened: the ships, weapons and 3D selections belong to the old project, so they are cleared.
/// `seen` is the caller's last [`State::opened`]; returns whether it cleared. ([`State::install`] alone does not count.)
pub fn forget_selection(
    seen: &mut u64,
    project: &State,
    ships: &mut crate::ships_panel::State,
    weapons: &mut crate::weapons_panel::State,
    view: &mut crate::ship_view::ShipView,
    link: &mut crate::ships_panel::Linked,
) -> bool {
    if *seen == project.opened {
        return false;
    }
    *seen = project.opened;
    ships.forget();
    weapons.forget();
    view.clear();
    *link = Default::default();
    true
}

/// The Bevy system that drives [`State::tick`].
pub fn poll_system(time: Res<Time>, mut state: ResMut<State>) {
    state.tick(time.delta_secs());
}

/// Ctrl+S, Ctrl+Z, Ctrl+Shift+Z and Ctrl+Y. Undo and redo are left to a focused text field; Ctrl+S is not: it is consumed here
/// (the field gets no key and no "s"), the field is let go of so that what it holds is taken in, and the save runs on the next frame.
pub fn shortcuts(ctx: &egui::Context, st: &mut State) {
    use egui::{Key, Modifiers};
    if st.opening.is_some() {
        return; // the modal is up: no save, undo or redo of the mod being replaced
    }
    if std::mem::take(&mut st.save_after) {
        st.save();
    }
    let typing = ctx.egui_wants_keyboard_input();
    let (save, redo, undo) = ctx.input_mut(|i| {
        let save = i.consume_key(Modifiers::COMMAND, Key::S);
        if save {
            // A text event for the same key press must not type the letter into the focused field.
            i.events.retain(|e| !matches!(e, egui::Event::Text(t) if t.eq_ignore_ascii_case("s")));
        }
        let redo = !typing && (i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z) || i.consume_key(Modifiers::COMMAND, Key::Y));
        let undo = !typing && i.consume_key(Modifiers::COMMAND, Key::Z);
        (save, redo, undo)
    });
    if save {
        if typing {
            if let Some(id) = ctx.memory(|m| m.focused()) {
                ctx.memory_mut(|m| m.surrender_focus(id));
            }
            st.save_after = true;
            ctx.request_repaint();
        } else {
            st.save();
        }
    }
    if let Some(p) = &mut st.project {
        if redo {
            p.redo();
        } else if undo {
            p.undo();
        }
    }
}

/// The window's title: the editor, then the open mod's name and `*` while it has unsaved documents (the usual mark in a title bar).
pub fn window_title(st: &State) -> String {
    match &st.project {
        None => "OpenProcyon Editor".into(),
        Some(p) if st.unsaved() > 0 => format!("OpenProcyon Editor — {} *", p.name()),
        Some(p) => format!("OpenProcyon Editor — {}", p.name()),
    }
}

/// Asks what to do with unsaved edits when the window is being closed: save and quit, quit without saving, or cancel. A save that
/// fails keeps the window open and shows why.
pub fn quit_dialog(ctx: &egui::Context, st: &mut State) {
    if !st.quit_asked {
        return;
    }
    let n = st.unsaved();
    egui::Modal::new(egui::Id::new("quit-unsaved")).show(ctx, |ui| {
        ui.set_width(360.0);
        ui.heading("Quit with unsaved changes?");
        let name = st.project.as_ref().map(|p| p.name()).unwrap_or_default();
        ui.label(format!("{name} has {n} unsaved file{}. Changes you do not save are lost.", if n == 1 { "" } else { "s" }));
        if !st.status.is_empty() && n > 0 {
            ui.colored_label(crate::theme::DANGER, &st.status);
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button("Save and quit").clicked() {
                st.save();
                if st.unsaved() == 0 {
                    st.quit_now = true;
                }
            }
            if ui.button("Quit without saving").clicked() {
                st.quit_now = true;
            }
            if ui.button("Cancel").clicked() {
                st.quit_asked = false;
            }
        });
    });
}

/// What the user asked for in the mod bar that the editor (not this module) carries out.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct BarAction {
    /// Show the Mod tab (a file changed on disk is resolved there).
    pub show_mod_tab: bool,
}

/// While a mod is opened in the background ([`State::open_in_background`]): a modal with a spinner, the folder and the seconds so
/// far, so a long open does not look like a hang. The modal blocks the panels behind it; the window keeps drawing.
pub fn opening_window(ctx: &egui::Context, st: &State) {
    let Some(o) = &st.opening else { return };
    let name = o.dir.file_name().map_or_else(|| o.dir.display().to_string(), |n| n.to_string_lossy().into_owned());
    let secs = o.since.elapsed().as_secs();
    egui::Modal::new(egui::Id::new("opening-mod")).show(ctx, |ui| {
        ui.set_width(380.0);
        ui.horizontal(|ui| {
            ui.spinner();
            ui.strong(format!("Opening {name}..."));
        });
        ui.weak(o.dir.display().to_string());
        ui.add_space(4.0);
        ui.label("Merging the mod over your imported game files. A large mod or import can take a little while; the editor is still working.");
        if secs >= 1 {
            ui.weak(format!("{secs} s"));
        }
    });
    // keep the spinner and the seconds moving while nothing else asks for a frame
    ctx.request_repaint_after(std::time::Duration::from_millis(100));
}

/// The mod bar across the top of the window: the open mod (a menu to open, make or close one), its unsaved count, Save, Undo and
/// Redo, then the problem counts (they show or hide the problems drawer) and Check. Every global action of the editor is here and
/// nowhere else.
pub fn mod_bar(ui: &mut egui::Ui, st: &mut State, import: Option<&Path>) -> BarAction {
    let mut act = BarAction::default();
    let unsaved = st.unsaved();
    let mut do_save = false;
    ui.horizontal(|ui| {
        let title = st.project.as_ref().map_or("No mod open".to_string(), |p| p.name());
        let mut close = false;
        if std::mem::take(&mut st.open_asked)
            && let Some(dir) = rfd::FileDialog::new().pick_folder()
        {
            st.open_in_background(&dir, import.map(Path::to_path_buf), false);
        }
        ui.menu_button(egui::RichText::new(format!("Mod: {title}")).strong(), |ui| {
            let refusal = st.open_refusal();
            if ui.add_enabled(refusal.is_none(), egui::Button::new("Open mod...")).on_disabled_hover_text(refusal.unwrap_or_default()).clicked()
                && let Some(dir) = rfd::FileDialog::new().pick_folder()
            {
                st.open_in_background(&dir, import.map(Path::to_path_buf), false);
            }
            if ui.add_enabled(refusal.is_none(), egui::Button::new("New mod...")).on_hover_text(NEW_MOD_HOVER).on_disabled_hover_text(refusal.unwrap_or_default()).clicked() {
                st.new_mod_form();
            }
            close = ui
                .add_enabled(st.project.is_some() && unsaved == 0, egui::Button::new("Close mod"))
                .on_disabled_hover_text(if st.project.is_none() { "No mod is open" } else { "Save the unsaved files first" })
                .clicked();
            ui.separator();
            update_option(ui, st);
        })
        .response
        .on_hover_text(st.project.as_ref().map_or("Open a mod folder or make a new one".to_string(), |p| p.dir.display().to_string()));
        if close {
            st.close();
        }
        if unsaved > 0 {
            ui.colored_label(crate::theme::UNSAVED, format!("{} {unsaved} unsaved", crate::theme::UNSAVED_MARK));
        }
        if let Some(p) = &mut st.project {
            let too_new = p.too_new();
            let refused = too_new.as_ref().filter(|t| t.refuse_save).map(|t| t.text.as_str());
            let why = refused.unwrap_or("Nothing to save: every file is as on disk.");
            do_save =
                crate::layout::add_if(ui, unsaved > 0 && refused.is_none(), why, egui::Button::new("Save")).on_hover_text("Ctrl+S: saves every changed file of the mod").clicked();
            let undo = p.undo_label().map(str::to_string);
            if crate::layout::add_if(ui, undo.is_some(), "Nothing to undo yet: change something first.", egui::Button::new("Undo"))
                .on_hover_text(undo.map_or("Ctrl+Z".into(), |u| format!("{u} (Ctrl+Z)")))
                .clicked()
            {
                p.undo();
            }
            let redo = p.redo_label().map(str::to_string);
            if crate::layout::add_if(ui, redo.is_some(), "Nothing to redo: Redo takes back an Undo.", egui::Button::new("Redo"))
                .on_hover_text(redo.map_or("Ctrl+Shift+Z".into(), |r| format!("{r} (Ctrl+Shift+Z)")))
                .clicked()
            {
                p.redo();
            }
            if let Some(t) = &too_new
                && ui
                    .button(egui::RichText::new(format!("{} Made with a newer OpenProcyon", crate::theme::WARNING_MARK)).color(crate::theme::WARNING))
                    .on_hover_text(&t.text)
                    .clicked()
            {
                act.show_mod_tab = true;
            }
            let conflicts = p.docs.iter().filter(|d| d.conflict.is_some()).count();
            if conflicts > 0
                && ui
                    .button(egui::RichText::new(format!("{} {conflicts} changed on disk", crate::theme::WARNING_MARK)).color(crate::theme::WARNING))
                    .on_hover_text("Choose which version to keep, in the Mod tab")
                    .clicked()
            {
                act.show_mod_tab = true;
            }
        }
        if import.is_none() {
            ui.colored_label(crate::theme::WARNING, format!("{} Your game is not imported", crate::theme::WARNING_MARK))
                .on_hover_text("No imported assets were found. The Mod tab says where the editor looked and how to import the game");
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let why = if st.project.is_none() {
                Some("Open a mod first: the \"Mod:\" menu at the top left.")
            } else {
                st.checker.running().then_some("A check is running: wait for it to finish.")
            };
            if crate::layout::add_unless(ui, why, egui::Button::new("Check")).on_hover_text("Check the mod again").clicked() {
                st.check();
            }
            let (errors, warnings) = problems::counts(&st.findings);
            let counts = egui::RichText::new(format!("{} {errors}   {} {warnings}", crate::theme::ERROR_MARK, crate::theme::WARNING_MARK));
            let counts = if errors > 0 {
                counts.color(crate::theme::DANGER)
            } else if warnings > 0 {
                counts.color(crate::theme::WARNING)
            } else {
                counts
            };
            let s = |n: usize| if n == 1 { "" } else { "s" };
            let hover = format!(
                "{errors} error{}, {warnings} warning{}. Click to {} the problems list. It opens by itself when a check finds problems, and is closed while there are none.",
                s(errors),
                s(warnings),
                if st.problems_hidden { "show" } else { "hide" }
            );
            if ui.selectable_label(!st.problems_hidden, counts).on_hover_text(hover).clicked() {
                st.problems_hidden = !st.problems_hidden;
            }
            if st.checker.running() {
                ui.weak("checking...");
            }
        });
    });
    if do_save {
        st.save();
    }
    act
}

/// The update-check option (#34): on the Start screen and in the mod bar's menu, so it can be turned off with a mod open too.
pub fn update_option(ui: &mut egui::Ui, st: &mut State) {
    let mut on = st.updates.on;
    let hover = "Once at start, a downloaded editor asks GitHub whether a newer release exists, and the status bar links to it. \
                 The request carries no personal data: its User-Agent is just \"OpenProcyon-editor\" (GitHub sees your address, as \
                 for any web request). Off: the editor asks nothing from the next start, and the line goes at once.";
    if ui.checkbox(&mut on, "Check GitHub for a newer editor at start").on_hover_text(hover).changed()
        && let Err(e) = st.updates.set(on)
    {
        st.set_status(format!("Could not save the update option: {e}"));
    }
}

/// The hover text of every "New mod..." button.
const NEW_MOD_HOVER: &str = "Choose where you keep your mods, an id and a licence: makes a new folder named after the id there, with mod.json and LICENSE in it";

/// The "New mod" window (from the mod bar's menu): where mods are kept, id, author and licence, then Create mod.
pub fn new_mod_window(ctx: &egui::Context, st: &mut State, import: Option<&Path>) {
    let Some(mut form) = st.new_form.clone() else { return };
    let (mut make, mut cancel) = (false, false);
    egui::Window::new("New mod").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO).show(ctx, |ui| {
        ui.set_max_width(440.0);
        crate::new_mod::new_form_fields(ui, &mut form, "bar-new-mod-licence");
        let why = form.refusal(import);
        ui.horizontal(|ui| {
            make = crate::layout::add_unless(ui, why.as_deref(), egui::Button::new("Create mod")).clicked();
            cancel = ui.button("Cancel").clicked();
        });
        if let Some(why) = &why {
            ui.add(egui::Label::new(egui::RichText::new(why).color(crate::theme::WARNING)).wrap());
        }
    });
    if cancel {
        st.new_form = None;
    } else {
        st.new_form = Some(form.clone());
        if make {
            st.make_new_in_background(&form, import.map(Path::to_path_buf)); // clears the form once the mod is made
        }
    }
}

/// The one status line at the bottom of the window: what the last action did (opened, saved, deleted, could not ...). It is always
/// one row high, cut with "..." when long (the whole text on hover), so nothing moves when a message comes or goes. After a step
/// that deleted or removed something it says so and offers Undo, until another step is made or that one is undone. When a newer
/// editor release exists (`newer`, #34) and the Start screen's option is on, a badge opening its page sits at the right end.
pub fn status_bar(ui: &mut egui::Ui, st: &mut State, newer: Option<&openprocyon::update::Newer>) {
    if let Some(p) = &st.project
        && p.steps() != st.seen_steps
    {
        st.seen_steps = p.steps();
        st.undo_offer = p.undo_label().filter(|l| l.starts_with("Delete ") || l.starts_with("Remove ")).map(|l| (p.steps(), l.to_string()));
        if let Some((_, label)) = &st.undo_offer {
            st.status = format!("{label}: done.");
        }
    }
    let offer = st.undo_offer.clone().filter(|(n, label)| st.project.as_ref().is_some_and(|p| p.steps() == *n && p.undo_label() == Some(label.as_str())));
    let newer = newer.filter(|_| st.updates.on);
    let mut undo = false;
    ui.horizontal(|ui| {
        ui.set_min_height(ui.spacing().interact_size.y);
        if offer.is_some() || newer.is_some() {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(n) = newer {
                    // A filled badge in the selection colour, so it is seen in the plain status bar.
                    let text = egui::RichText::new(format!("{} available", n.version)).strong().color(ui.visuals().strong_text_color());
                    let badge = egui::Button::new(text).fill(ui.visuals().selection.bg_fill);
                    // No page without a release file (`PROCYON_UPDATE_FAKE` under `cargo run`): the badge opens nothing.
                    if n.url.is_empty() {
                        ui.add(badge).on_hover_text("A newer OpenProcyon Editor release");
                    } else {
                        let r = ui.add(badge).on_hover_text("A newer OpenProcyon Editor release: opens its page");
                        if r.clicked() {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(&n.url));
                        }
                    }
                }
                if offer.is_some() {
                    undo = ui.button("Undo").on_hover_text("Ctrl+Z").clicked();
                }
                crate::layout::status_line(ui, &st.status, None);
            });
        } else {
            crate::layout::status_line(ui, &st.status, None);
        }
    });
    if undo
        && let Some(p) = &mut st.project
        && let Some(label) = p.undo()
    {
        st.status = format!("Undid {label}.");
        st.undo_offer = None;
    }
}

/// The Mod tab's part about the open mod's files: files changed on disk with unsaved edits (which version to keep), the notices,
/// and the Layers list (what each file of the mod does, with Revert file).
fn files_section(ui: &mut egui::Ui, st: &mut State) {
    let Some(p) = &mut st.project else { return };
    if let Some(t) = p.too_new() {
        ui.colored_label(crate::theme::WARNING, format!("{} {}", crate::theme::WARNING_MARK, t.text));
    }
    // Files changed on disk while they have unsaved edits.
    let conflicts: Vec<String> = p.docs.iter().filter(|d| d.conflict.is_some()).map(|d| d.rel.clone()).collect();
    let mut resolve: Option<(String, bool)> = None;
    for rel in &conflicts {
        ui.colored_label(crate::theme::WARNING, format!("{} {rel} changed on disk and has unsaved edits", crate::theme::WARNING_MARK));
        ui.horizontal(|ui| {
            if ui.button("Reload from disk").clicked() {
                resolve = Some((rel.clone(), true));
            }
            if ui.button("Keep my edits").clicked() {
                resolve = Some((rel.clone(), false));
            }
        });
    }
    let mut error = None;
    if let Some((rel, reload)) = resolve {
        let r = if reload { p.resolve_reload(&rel) } else { p.resolve_keep(&rel) };
        error = r.err();
    }
    let rows = p.layer_rows();
    let mut dismiss = None;
    for (i, n) in st.notices.iter().enumerate() {
        ui.horizontal_wrapped(|ui| {
            ui.label(&n.text);
            if ui.small_button("Dismiss").clicked() {
                dismiss = Some(i);
            }
        });
    }
    if let Some(i) = dismiss {
        st.notices.remove(i);
    }
    let mut revert: Option<String> = None;
    let header = egui::CollapsingHeader::new(format!("Files of the mod ({})", rows.len())).default_open(false).show(ui, |ui| {
        if rows.is_empty() {
            ui.label("The mod has no files yet.");
        }
        // only the rows in view are drawn: a large mod has thousands of files
        let row_h = ui.spacing().interact_size.y; // without the spacing, as show_rows wants
        egui::ScrollArea::vertical().id_salt("mod-layers").max_height(360.0).show_rows(ui, row_h, rows.len(), |ui, range| {
            for r in &rows[range] {
                let color = match r.kind {
                    LayerKind::Skipped => crate::theme::DANGER,
                    LayerKind::Unsaved => crate::theme::UNSAVED,
                    _ => ui.visuals().text_color(),
                };
                let text = if r.note.is_empty() { format!("{}: {}", r.kind.label(), r.file) } else { format!("{}: {} ({})", r.kind.label(), r.file, r.note) };
                let hover = format!("{text}\nThe check's word for it: {}", r.kind.technical());
                // An open document says exactly; a file not opened yet is not read here (that would load every file of the mod):
                // an extends or merged file has something below it, and a click that finds nothing to revert says so.
                let can = matches!(r.kind, LayerKind::Extends | LayerKind::Merged | LayerKind::Unsaved) && p.doc(&r.file).is_none_or(|d| d.can_revert());
                if layer_row(ui, color, &text, &hover, can) {
                    revert = Some(r.file.clone());
                }
            }
        });
    });
    header.header_response.on_hover_text("What each file of the mod does to your game (the layers over your game's files)");
    if let Some(rel) = revert
        && let Err(e) = p.revert_file(&rel)
    {
        error = Some(e);
    }
    if let Some(e) = error {
        st.status = e;
    }
}

/// One Layers row: the text (wrapped inside the panel, so a long path never widens it) and, when `can_revert`, the "Revert file"
/// button. Returns whether the button was clicked.
fn layer_row(ui: &mut egui::Ui, color: egui::Color32, text: &str, hover: &str, can_revert: bool) -> bool {
    let mut clicked = false;
    // one line per row (the list draws only the rows in view, which needs a fixed height): a long name is cut, the button stays
    ui.horizontal(|ui| {
        let button_w = if can_revert { 90.0 } else { 0.0 };
        let size = egui::vec2((ui.available_width() - button_w).max(40.0), ui.spacing().interact_size.y);
        ui.allocate_ui_with_layout(size, egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.add(egui::Label::new(egui::RichText::new(text).color(color)).truncate()).on_hover_text(hover); // the whole name, and the check's word
        });
        clicked = can_revert
            && ui
                .small_button("Revert file")
                .on_hover_text("Take every change of the mod in this file back to your game's version (one undo step); saving deletes the file when nothing is left")
                .clicked();
    });
    clicked
}

/// The bottom panel's mod problems: errors first, a click sets [`Focus`].
/// The problems drawer: every finding of the last check, full width; it fills the drawer's height (the user drags its top edge).
/// Check and the counts are in the mod bar. A finding the editor can fix itself ([`fix_for`]) has a Fix button.
pub fn problems_panel(ui: &mut egui::Ui, st: &mut State, focus: &mut Focus) {
    let (errors, warnings) = problems::counts(&st.findings);
    ui.horizontal(|ui| {
        let s = |n: usize| if n == 1 { "" } else { "s" };
        ui.strong(format!("Problems: {errors} error{}, {warnings} warning{}", s(errors), s(warnings)));
        if st.checker.running() {
            ui.weak("checking...");
        }
        if errors + warnings == 0 && st.project.is_some() && !st.checker.running() {
            ui.weak("Nothing to fix.");
        }
    });
    ui.add_space(2.0);
    let own: Vec<Finding> = problems::own(&st.findings).into_iter().cloned().collect();
    let fixes = st.project.as_mut().map_or_else(|| vec![None; own.len()], |p| fixes(p, &own));
    let mut chosen: Option<Fix> = None;
    egui::ScrollArea::vertical().id_salt("mod-problems").auto_shrink([false, false]).show(ui, |ui| {
        for (f, fix) in own.iter().zip(&fixes) {
            if finding_row(ui, f, focus, fix.as_ref()) {
                chosen = fix.clone();
            }
        }
        let base = problems::inherited(&st.findings);
        if !base.is_empty() {
            egui::CollapsingHeader::new(problems::inherited_heading(base.len())).id_salt("mod-problems-inherited").default_open(false).show(ui, |ui| {
                for f in base {
                    finding_row(ui, f, focus, None);
                }
            });
        }
    });
    if let Some(fix) = chosen {
        apply_fix(st, fix);
    }
}

/// One finding: its place and message (a click goes there), and the Fix button when the editor can fix it. Returns whether Fix was
/// clicked.
fn finding_row(ui: &mut egui::Ui, f: &Finding, focus: &mut Focus, fix: Option<&Fix>) -> bool {
    let color = if f.level == Level::Error { crate::theme::DANGER } else { crate::theme::WARNING };
    let place = finding_place(&f.file, &f.pointer);
    let text = egui::RichText::new(if place.is_empty() { f.message.clone() } else { format!("{place}: {}", f.message) }).color(color);
    let mut fixed = false;
    let row = ui
        .horizontal_wrapped(|ui| {
            if let Some(fix) = fix {
                fixed = ui.small_button("Fix").on_hover_text(format!("{}, in {}. One Undo takes it back.", fix.label, fix.rel)).clicked();
            }
            ui.add(egui::Label::new(text).sense(egui::Sense::click()))
        })
        .inner;
    let row = match (f.file.is_empty(), f.path.is_empty()) {
        (true, _) => row,
        (false, true) => row.on_hover_text(format!("In {}. Click to go there.", f.file)),
        (false, false) => row.on_hover_text(format!("In {}, at {}. Click to go there.", f.file, f.path)),
    };
    if row.clicked() && !f.file.is_empty() {
        *focus = Focus { rel: f.file.clone(), pointer: f.pointer.clone() };
    }
    if let Some(s) = suggestion_line(f) {
        ui.label(s);
    }
    fixed
}

/// A change the editor can make for a finding, as an ordinary undoable step of the document `rel`; `label` says what it does
/// ("Rename sigth to sight") and is the step's name in Undo.
#[derive(Clone, Debug, PartialEq)]
pub struct Fix {
    pub rel: String,
    pub label: String,
    edits: Vec<crate::edit::Edit>,
}

/// The engine schema the editor's forms use for the file `rel` (ships, the weapons tables, `mod.json`); `None` for any other file.
pub fn schema_of_file(rel: &str) -> Option<&'static str> {
    match destination(rel)? {
        Destination::ModJson => Some("mod.schema.json"),
        Destination::Ships => Some("ship.schema.json"),
        Destination::Weapons => crate::weapons_panel::Table::of_file(rel).map(crate::weapons_panel::Table::schema_name),
        Destination::Map(_) | Destination::Mission(_) => None,
    }
}

/// The fix for `f`, made only of what the engine gives: a misspelt key whose finding names the nearest known key
/// ([`Finding::suggestion`]) is renamed to it. The finding counts as a misspelt key only when the engine's own
/// `unknown_key_findings` over the editor's document gives the same pointer and suggestion (the finding has no field that says
/// "rename this key" rather than "replace this value", and its message is never read). `None` for anything else: an inherited
/// warning, a document that is not open, a file no form edits, or a suggestion the object already has as a key.
pub fn fix_for(p: &Project, f: &Finding) -> Option<Fix> {
    let s = f.suggestion.as_deref()?;
    if f.inherited || f.pointer.is_empty() {
        return None;
    }
    let schema = schema_named(schema_of_file(&f.file)?);
    let doc = &p.doc(&f.file)?.edited;
    let engine = openprocyon::authoring::unknown_key_findings(&schema, doc, &f.file);
    if !engine.iter().any(|u| u.pointer == f.pointer && u.suggestion.as_deref() == Some(s)) {
        return None;
    }
    let (parent, key) = crate::form::model::split_pointer(&f.pointer)?;
    let edits = crate::form::model::rename_key(&parent, doc.pointer(&parent)?, &key, s);
    (!edits.is_empty()).then(|| Fix { rel: f.file.clone(), label: format!("Rename {key} to {s}"), edits })
}

/// [`fix_for`] each of `found`, in order. The documents the findings name are opened first (a fix is an edit of the document);
/// the result is kept until the project or the findings change.
pub fn fixes(p: &mut Project, found: &[Finding]) -> Vec<Option<Fix>> {
    for f in found.iter().filter(|f| f.suggestion.is_some() && schema_of_file(&f.file).is_some()) {
        let _ = p.open_doc(&f.file); // a file that does not open has no fix
    }
    type Key = (crate::project::CacheKey, Vec<(String, String, Option<String>)>);
    thread_local!(static MEMO: crate::memo::Memo<Key, Vec<Option<Fix>>> = Default::default());
    let key = (p.cache_key(), found.iter().map(|f| (f.file.clone(), f.pointer.clone(), f.suggestion.clone())).collect());
    MEMO.with(|m| m.get(key, || found.iter().map(|f| fix_for(p, f)).collect()))
}

/// Makes the fix as one undoable step and checks the mod again, as a Save does.
pub fn apply_fix(st: &mut State, fix: Fix) {
    let Some(p) = &mut st.project else { return };
    st.status = match p.do_step(&fix.rel, &fix.label, fix.edits) {
        Ok(()) => format!("{}: done.", fix.label),
        Err(e) => e,
    };
    st.check();
}

/// Where a finding is, in the modder's words: the entry it is about (the ship, the gun or bullet, the map or mission), or the file
/// when no tab edits it; empty for a finding about no file. `pointer` is the finding's JSON pointer. The file and the field are the
/// row's hover text.
pub fn finding_place(file: &str, pointer: &str) -> String {
    if file.is_empty() {
        return String::new();
    }
    let toks = crate::edit::tokens(pointer);
    let entry = toks.first().map_or("", String::as_str);
    match destination(file) {
        Some(Destination::ModJson) => "Mod details".into(),
        Some(Destination::Ships) => format!("Ship {}", crate::ships_panel::ship_id_of(file).unwrap_or_default()),
        Some(Destination::Weapons) => {
            let word = if crate::weapons_panel::Table::of_file(file) == Some(crate::weapons_panel::Table::Bullets) { "Bullet" } else { "Gun" };
            if entry.is_empty() { format!("{word}s") } else { format!("{word} {entry}") }
        }
        Some(Destination::Map(id)) => format!("Map {id}"),
        Some(Destination::Mission(id)) if file.ends_with("/mission.json") => format!("Mission {id}"),
        Some(Destination::Mission(id)) => format!("Map {id}, {}", file.rsplit('/').next().unwrap_or_default()),
        None => file.to_string(),
    }
}

/// The "did you mean" line under a finding, only when its message does not say so already (the engine puts it in both).
pub fn suggestion_line(f: &Finding) -> Option<String> {
    let s = f.suggestion.as_deref()?;
    (!f.message.contains("did you mean")).then(|| format!("    did you mean \"{s}\"?"))
}

/// The line above a tab's form with no mod open: what is shown is the game's own and cannot be changed until a mod is open (a change
/// is always saved in a mod, as a difference; the game's files are never written).
pub fn read_only_bar(ui: &mut egui::Ui, st: &mut State, what: &str) {
    ui.horizontal_wrapped(|ui| {
        ui.colored_label(crate::theme::WARNING, format!("Read-only: {what}. Make or open a mod to change it (the change is saved in the mod)."));
        if ui.button("New mod...").clicked() {
            st.new_mod_form();
        }
        if ui.button("Open mod...").clicked() {
            st.open_asked = true;
        }
    });
}

/// Where the Start screen sends a player whose game is not imported: the engine README's "Download and play" section (download the
/// game, start it once, its first run imports the player's own copy).
/// PROVISIONAL: the engine library exposes no download address of its own (`openprocyon::update` builds release pages only from the
/// repository a package's release file names, and the editor's file names the editor's repository), so this is the README heading
/// "Download and play", present in the README at the pinned engine and on the default branch. The link follows the default
/// branch, not the pinned engine: a renamed heading breaks the anchor (the page still opens).
pub const GAME_DOWNLOAD_HELP: &str = "https://github.com/DeraymaekerThibault/OpenProcyon#download-and-play";

/// What a setup line, or the Setup section, asks the caller to do (the Start screen does not own the game's state or the import).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetupAction {
    /// "Locate the game...": the Play-test tab's pick (`playtest_panel::locate`).
    LocateGame,
    /// "Check again": look for the import and the game again, without a restart.
    CheckAgain,
}

/// One line of the Start screen's setup checks: what is ready and what is not, with what to do about it.
pub struct SetupCheck {
    pub ok: bool,
    /// One short sentence: what is wrong and what to do first (or that it is ready).
    pub text: String,
    /// The detail (paths, environment variables): a weaker line under a line that is not ok, the hover text of one that is.
    pub detail: String,
    /// A page that says more: its link text and address.
    pub link: Option<(&'static str, &'static str)>,
    /// A button on the line.
    pub action: Option<SetupAction>,
}

/// The setup line of the imported assets in `dir` (`None`: the system has no per-user folder), whose state is `status`. The
/// editor never imports or writes to the import: the engine's first run does the import. `env_missing`: a `PROCYON_ASSETS` that
/// names no folder; the game uses it all the same and finds no import, so the line is an error whatever `status` says.
pub fn import_check(dir: Option<&Path>, status: &openprocyon::authoring::Imported, env_missing: Option<&Path>) -> SetupCheck {
    use openprocyon::authoring::ENGINE_VERSION;
    use openprocyon::authoring::Imported;
    if let Some(v) = env_missing {
        return SetupCheck {
            ok: false,
            text: "PROCYON_ASSETS names a folder that does not exist: play-tests will fail until you fix or remove it.".into(),
            detail: format!("PROCYON_ASSETS is set to {} (in .env or your environment); the game reads the import from there.", v.display()),
            link: None,
            action: None,
        };
    }
    let dir = dir.map_or("(no per-user folder on this system)".into(), |d| d.display().to_string());
    let link = Some(("Download OpenProcyon", GAME_DOWNLOAD_HELP));
    let elsewhere = "Imported somewhere else? Set PROCYON_ASSETS to that folder.";
    match status {
        Imported::Ready => {
            SetupCheck { ok: true, text: "Your game is imported.".into(), detail: format!("Imported assets: {dir}. The editor only reads them."), link: None, action: None }
        }
        Imported::Outdated { version, .. } => SetupCheck {
            ok: false,
            text: format!(
                "Your game was imported by {}; this editor needs an import by OpenProcyon {ENGINE_VERSION}. Start OpenProcyon {ENGINE_VERSION} once: it offers to import your game again.",
                version.as_deref().map_or("an older OpenProcyon".into(), |v| format!("OpenProcyon {v}"))
            ),
            detail: format!("Imported assets: {dir}. The editor never imports or changes them itself. {elsewhere}"),
            link,
            action: None,
        },
        Imported::Missing => SetupCheck {
            ok: false,
            text: format!("Your game is not imported yet. Install OpenProcyon {ENGINE_VERSION} and start it once: its first run imports your own copy of the game."),
            detail: format!("The editor reads the import from {dir} and never changes it. {elsewhere}"),
            link,
            action: None,
        },
    }
}

/// The Mod tab with no mod open: the setup checks, New mod / Open mod, the recently opened mods and the steps of making a mod.
/// Returns the setup action clicked, for the caller to carry out.
pub fn start_screen(ui: &mut egui::Ui, st: &mut State, import: Option<&Path>, checks: &[SetupCheck]) -> Option<SetupAction> {
    let mut action = None;
    ui.heading("Start");
    ui.add_space(4.0);
    ui.strong("Setup");
    for c in checks {
        ui.horizontal_wrapped(|ui| {
            if c.ok {
                ui.colored_label(crate::theme::SUCCESS, crate::theme::OK_MARK);
            } else {
                ui.colored_label(crate::theme::WARNING, crate::theme::WARNING_MARK);
            }
            let line = ui.label(&c.text);
            if c.ok && !c.detail.is_empty() {
                line.on_hover_text(&c.detail);
            }
            if c.action == Some(SetupAction::LocateGame)
                && ui.button("Locate the game...").on_hover_text("Pick the OpenProcyon game program; the Play-test tab uses it too").clicked()
            {
                action = Some(SetupAction::LocateGame);
            }
            if let Some((text, url)) = c.link {
                ui.hyperlink_to(text, url);
            }
        });
        if !c.ok && !c.detail.is_empty() {
            ui.weak(&c.detail);
        }
        ui.add_space(4.0);
    }
    if checks.iter().any(|c| !c.ok) && ui.small_button("Check again").on_hover_text("Looks for the imported game and the OpenProcyon game again (after an import, say)").clicked() {
        action = Some(SetupAction::CheckAgain);
    }
    update_option(ui, st);
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if ui.button("New mod...").on_hover_text(NEW_MOD_HOVER).clicked() {
            st.new_mod_form();
        }
        if ui.button("Open mod...").clicked()
            && let Some(dir) = rfd::FileDialog::new().pick_folder()
        {
            st.open_in_background(&dir, import.map(Path::to_path_buf), false);
        }
    });
    ui.add_space(8.0);
    ui.strong("Recent mods");
    if st.recent.is_empty() {
        ui.weak("None yet: the mods you open are listed here.");
    }
    let (mut open, mut forget) = (None, None);
    for (i, dir) in st.recent.iter().enumerate() {
        ui.horizontal(|ui| {
            let name = dir.file_name().map_or_else(|| dir.display().to_string(), |n| n.to_string_lossy().into_owned());
            if dir.join("mod.json").is_file() {
                if ui.button(&name).on_hover_text(dir.display().to_string()).clicked() {
                    open = Some(dir.clone());
                }
                ui.weak(dir.display().to_string());
            } else {
                ui.add_enabled(false, egui::Button::new(&name)).on_disabled_hover_text("No mod.json in this folder any more");
                ui.weak(format!("{} (missing)", dir.display()));
                if ui.small_button("Forget").clicked() {
                    forget = Some(i);
                }
            }
        });
    }
    if let Some(i) = forget {
        st.recent.remove(i);
        if let Some(file) = &st.recent_file {
            let _ = crate::recent::save(file, &st.recent);
        }
    }
    if let Some(dir) = open {
        st.open_in_background(&dir, import.map(Path::to_path_buf), false);
    }
    ui.add_space(8.0);
    ui.strong("Making a mod");
    ui.label("1. Make or open a mod (above, or the \"Mod:\" menu at the top left).");
    ui.label("2. Add or change ships and weapons.");
    ui.label("3. Build a map or a mission.");
    ui.label("4. Test it on the \"Play-test\" tab, then export it from the Mod tab.");
    ui.weak("Without a mod the Ships & bases and Weapons tabs show the game's own files, read-only.");
    action
}

/// The "Mod" tab with a mod open: files changed on disk, notices, Layers and `mod.json` (with no mod, [`start_screen`]).
pub fn tab(ui: &mut egui::Ui, st: &mut State) {
    ui.heading("Mod");
    files_section(ui, st);
    let Some(p) = &mut st.project else { return };
    match p.open_doc("mod.json") {
        Ok(i) => {
            let folder = p.dir.file_name().map_or_else(|| p.dir.display().to_string(), |n| n.to_string_lossy().into_owned());
            ui.weak(format!("The mod's details, in the folder {folder}{}", if p.docs[i].dirty { " (unsaved)" } else { "" }))
                .on_hover_text(p.dir.join("mod.json").display().to_string());
            let schema = mod_schema();
            let notes = notes_for(&st.findings, "mod.json");
            let focus = st.mod_focus.take();
            let (edits, typing) = crate::form::show_typed(
                ui,
                &schema,
                &p.docs[i].edited,
                &crate::form::FormCtx {
                    base: None,
                    findings: &notes,
                    focus: focus.as_deref(),
                    hidden: &[],
                    refs: None,
                    add_elsewhere: &[],
                    read_only: false,
                    removes_inherited: false,
                    import_model: None,
                    derived: &[],
                },
                egui::Id::new(("mod.json form", &p.dir)),
            );
            if !edits.is_empty()
                && let Err(e) = p.apply_form("mod.json", "Edit mod.json", edits, typing)
            {
                st.status = e;
            }
        }
        Err(e) => {
            ui.colored_label(crate::theme::DANGER, e);
        }
    }
}

/// The engine's schema of `mod.json` (`authoring::schemas`), with the editor's PROVISIONAL suggested categories
/// ([`crate::form::examples::MOD`]) where the engine gives none.
pub fn mod_schema() -> serde_json::Value {
    let mut s = schema_named("mod.schema.json");
    crate::form::examples::annotate(&mut s, crate::form::examples::MOD);
    s
}

/// One of the engine's schemas by file name (`ship.schema.json`, `guns.schema.json`, ...); `Null` when the engine has no such schema.
pub fn schema_named(name: &str) -> serde_json::Value {
    // the engine builds and annotates every schema on each call; they never change while the editor runs (the Mod tab asks every frame)
    static ALL: std::sync::OnceLock<Vec<(String, serde_json::Value)>> = std::sync::OnceLock::new();
    let all = ALL.get_or_init(|| openprocyon::authoring::schemas().into_iter().map(|(n, s)| (n.to_string(), s)).collect());
    all.iter().find(|(n, _)| n == name).map(|(_, s)| s.clone()).unwrap_or_default()
}

/// The findings about file `rel` as form notes, located by the finding's JSON pointer.
pub fn notes_for(findings: &[Finding], rel: &str) -> Vec<crate::form::FieldNote> {
    findings.iter().filter(|f| f.file == rel && !f.inherited).map(|f| crate::form::FieldNote { pointer: f.pointer.clone(), level: f.level, message: f.message.clone() }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ticks until the background open is taken in (a few seconds at most).
    fn wait_open(st: &mut State) {
        let t = std::time::Instant::now();
        while st.opening.is_some() && t.elapsed().as_secs() < 30 {
            st.tick(0.0);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(st.opening.is_none(), "the open finished");
    }

    #[test]
    fn a_mod_opens_in_the_background_and_a_failed_open_keeps_the_form_and_says_why() {
        let dir = std::env::temp_dir().join(format!("procyon-editor-bgopen-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut st = State::default();
        st.open_in_background(&dir.join("m"), None, true);
        assert!(st.opening.is_some() && st.project.is_none(), "nothing is installed until the worker is done");
        // a second request while one runs is ignored
        st.open_in_background(&dir.join("other"), None, true);
        wait_open(&mut st);
        assert_eq!(st.project.as_ref().map(|p| p.dir.clone()), Some(std::path::absolute(dir.join("m")).unwrap()));
        assert_eq!(st.opened, 1);
        assert!(st.status.starts_with("Made ") && !dir.join("other").exists(), "{}", st.status);
        // a folder that is not there: the open fails, the old mod stays and the status says why
        st.open_in_background(&dir.join("missing"), None, false);
        wait_open(&mut st);
        assert!(st.status.contains("not a folder") && st.opened == 1 && st.project.is_some(), "{}", st.status);
        // with unsaved edits another mod is not opened: they would be lost
        let p = st.project.as_mut().unwrap();
        p.do_edits("mod.json", "Edit", vec![crate::edit::Edit::set("/description", serde_json::json!("changed"))]).unwrap();
        st.open_in_background(&dir.join("other"), None, true);
        assert!(st.opening.is_none() && st.status.starts_with("Save the unsaved files first"), "{}", st.status);
        assert!(!dir.join("other").exists());
        st.project.as_mut().unwrap().undo();
        // the New mod form closes only when the mod was made
        let form = crate::new_mod::NewForm { location: Some(dir.clone()), id: "n".into(), ..Default::default() };
        st.new_form = Some(form.clone());
        st.make_new_in_background(&form, None);
        wait_open(&mut st);
        assert!(st.new_form.is_none() && dir.join("n/mod.json").is_file());
        // the next New mod window starts in the same place
        st.new_mod_form();
        assert_eq!(st.new_form.as_ref().and_then(|f| f.location.clone()), Some(std::path::absolute(&dir).unwrap()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_new_mod_form_makes_the_mod_in_a_new_folder_inside_the_place_chosen() {
        use crate::new_mod::NewForm;
        use crate::project::licence::Licence;
        let place = std::env::temp_dir().join(format!("procyon-editor-sidenew-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&place);
        std::fs::create_dir_all(&place).unwrap();
        std::fs::write(place.join("letter.txt"), "personal").unwrap();
        let listing = |d: &Path| {
            let mut v: Vec<String> = std::fs::read_dir(d).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
            v.sort();
            v
        };
        let mut st = State::default();
        let mut form = NewForm { location: Some(place.clone()), id: "  ".into(), licence: Licence::Cc0, author: "Ada".into(), category: "Ships".into(), ..Default::default() };
        st.new_form = Some(form.clone());
        st.make_new(&form, None);
        assert!(st.project.is_none() && st.new_form.is_some(), "an id with spaces is refused");
        assert_eq!(listing(&place), ["letter.txt"], "nothing is written");
        // a folder of that name that holds files is refused, and nothing is written in it
        std::fs::create_dir(place.join("gates")).unwrap();
        std::fs::write(place.join("gates/old.txt"), "x").unwrap();
        form.id = "gates".into();
        st.make_new(&form, None);
        assert!(st.project.is_none() && st.status.contains("holds files"), "{}", st.status);
        assert_eq!(listing(&place.join("gates")), ["old.txt"]);
        // a new id: the mod is made in place/<id>, and nothing lands in the place itself
        form.id = "gates2".into();
        st.make_new(&form, None);
        assert!(st.project.is_some() && st.new_form.is_none() && st.opened == 1, "{}", st.status);
        assert_eq!(st.project.as_ref().unwrap().dir, std::path::absolute(place.join("gates2")).unwrap());
        assert_eq!(listing(&place), ["gates", "gates2", "letter.txt"], "the mod is its own folder; nothing else is written in the place");
        assert_eq!(listing(&place.join("gates2")), ["LICENSE", "mod.json"]);
        let licence = std::fs::read_to_string(place.join("gates2/LICENSE")).unwrap();
        assert!(licence.contains("CC0-1.0") && licence.contains("Ada"), "{licence}");
        let meta: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(place.join("gates2/mod.json")).unwrap()).unwrap();
        assert_eq!((meta["id"].as_str(), meta["category"].as_str()), (Some("gates2"), Some("Ships")), "the id and the category chosen");
        assert_eq!(st.new_location, Some(place.clone()), "the next new mod starts in the same place");
        drop(st);
        let _ = std::fs::remove_dir_all(&place);
    }

    #[test]
    fn a_category_outside_the_list_survives_opening_drawing_and_saving() {
        let dir = std::env::temp_dir().join(format!("procyon-editor-category-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let text = r#"{"id": "m", "name": "M", "category": "Fan art", "format": 1}"#;
        std::fs::write(dir.join("mod.json"), text).unwrap();
        let mut st = State::default();
        st.open(&dir, None, false);
        assert!(st.project.is_some(), "{}", st.status);
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1000.0, 900.0)).build_ui_state(|ui, st: &mut State| tab(ui, st), st);
        for _ in 0..3 {
            h.run();
        }
        assert_eq!(h.state().unsaved(), 0, "drawing the custom category changes nothing");
        h.state_mut().save();
        assert_eq!(h.state().status, "Nothing to save.");
        assert_eq!(std::fs::read_to_string(dir.join("mod.json")).unwrap(), text);
        drop(h);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn open_mod_on_a_folder_without_mod_json_refuses_and_writes_nothing() {
        let dir = std::env::temp_dir().join(format!("procyon-editor-notamod-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("photos")).unwrap();
        std::fs::write(dir.join("letter.txt"), "personal").unwrap();
        let before = crate::project::layers::listing(&dir);
        let mut st = State::default();
        st.open_in_background(&dir, None, false);
        assert!(st.opening.is_none() && st.project.is_none(), "not opened");
        assert!(st.status.contains("is not a mod") && st.status.contains("New mod..."), "{}", st.status);
        st.status.clear();
        st.open(&dir, None, false);
        assert!(st.project.is_none() && st.status.contains("no mod.json"), "{}", st.status);
        assert_eq!(crate::project::layers::listing(&dir), before, "nothing is written");
        assert!(!dir.join("mod.json").exists() && !dir.join("LICENSE").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Draws the mod bar in a window `width` wide and returns its height.
    fn bar_height(st: &mut State, width: f32) -> f32 {
        let ctx = egui::Context::default();
        let mut h = 0.0;
        for _ in 0..2 {
            let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 600.0))), ..Default::default() };
            ctx.run_ui(raw, |ui| {
                egui::Panel::top("bar").show(ui, |ui| {
                    mod_bar(ui, st, None);
                    h = ui.min_rect().height();
                });
            })
            .textures_delta
            .clear();
        }
        h
    }

    #[test]
    fn the_mod_bar_stays_one_row_whatever_the_status_says() {
        let dir = std::env::temp_dir().join(format!("procyon-editor-modbar-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut st = State::default();
        let empty = bar_height(&mut st, 1000.0);
        st.open(&dir.join("m"), None, true);
        assert!(st.project.is_some());
        st.status = "a long message that would wrap onto several lines. ".repeat(6);
        let open = bar_height(&mut st, 1000.0);
        assert!(open > 0.0 && (open - empty).abs() < 1.0, "the bar is {empty} px high with no mod and {open} px with one");
        drop(st);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_problem_counts_show_and_hide_the_problems_drawer_and_close_needs_nothing_unsaved() {
        use egui_kittest::kittest::Queryable;
        let dir = std::env::temp_dir().join(format!("procyon-editor-drawer-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut st = State::default();
        st.open(&dir.join("m"), None, true);
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1000.0, 300.0)).build_ui_state(
            |ui, st: &mut State| {
                mod_bar(ui, st, None);
            },
            st,
        );
        h.run();
        assert!(h.state().problems_hidden, "the drawer is closed while the check has found nothing");
        h.get_by_label("⊗ 0   ⚑ 0").click();
        h.run();
        assert!(!h.state().problems_hidden, "the counts open it");
        h.get_by_label("⊗ 0   ⚑ 0").click();
        h.run();
        assert!(h.state().problems_hidden, "and close it");
        h.state_mut().close();
        h.run();
        assert!(h.state().project.is_none() && h.state().status.starts_with("Closed"), "{}", h.state().status);
        drop(h);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_status_line_links_a_newer_release_while_the_option_is_on() {
        use egui_kittest::kittest::Queryable;
        let newer = openprocyon::update::Newer { version: "v9.9.9".into(), url: "https://github.com/a/b/releases/tag/v9.9.9".into() };
        let mut h = egui_kittest::Harness::builder()
            .with_size(egui::vec2(800.0, 60.0))
            .build_ui_state(move |ui, st: &mut State| status_bar(ui, st, Some(&newer)), State { status: "Saved.".into(), ..Default::default() });
        h.run();
        assert!(h.query_by_label("v9.9.9 available").is_some(), "the link, on by default");
        assert!(h.query_by_label("Saved.").is_some(), "beside the status message");
        h.state_mut().updates.on = false;
        h.run();
        assert!(h.query_by_label("v9.9.9 available").is_none(), "the Start screen's option off hides it at once");
        // `PROCYON_UPDATE_FAKE` under `cargo run`: no page, still the words
        let fake = openprocyon::update::Newer { version: "v9.9.9".into(), url: String::new() };
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(800.0, 60.0)).build_ui_state(move |ui, st: &mut State| status_bar(ui, st, Some(&fake)), State::default());
        h.run();
        assert!(h.query_by_label("v9.9.9 available").is_some());
    }

    #[test]
    fn the_update_option_is_in_the_mod_menu_with_a_mod_open() {
        use egui_kittest::kittest::Queryable;
        let dir = std::env::temp_dir().join(format!("procyon-editor-updatemenu-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut st = State::default();
        st.open(&dir.join("m"), None, true);
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(900.0, 300.0)).build_ui_state(
            |ui, st: &mut State| {
                mod_bar(ui, st, None);
            },
            st,
        );
        h.run();
        h.get_by_label_contains("Mod: ").click();
        h.run();
        h.get_by_label("Check GitHub for a newer editor at start").click();
        h.run();
        assert!(!h.state().updates.on, "turned off without closing the mod");
        drop(h);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_mod_of_a_higher_format_shows_the_banner_and_greys_save_and_a_save_says_game_version_was_raised() {
        use crate::edit::Edit;
        use egui_kittest::kittest::{NodeT, Queryable};
        let dir = std::env::temp_dir().join(format!("procyon-editor-toonew-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("mod.json"), r#"{"id": "t", "format": 99, "game_version": "999.0.0"}"#).unwrap();
        let mut st = State::default();
        st.open(&dir, None, false);
        st.project.as_mut().unwrap().do_step("mod.json", "Edit mod.json", vec![Edit::set("/description", "x".into())]).unwrap();
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1200.0, 60.0)).build_ui_state(
            |ui, st: &mut State| {
                mod_bar(ui, st, None);
            },
            st,
        );
        h.run();
        assert!(h.query_by_label_contains("Made with a newer OpenProcyon").is_some(), "the banner");
        assert!(h.get_by_label("Save").accesskit_node().is_disabled(), "saving is off");
        // Lowered to this engine's format by hand: saving is on again, and raises nothing (999.0.0 is never lowered).
        h.state_mut().project.as_mut().unwrap().do_step("mod.json", "Edit mod.json", vec![Edit::set("/format", 1.into())]).unwrap();
        h.run();
        assert!(!h.get_by_label("Save").accesskit_node().is_disabled());
        drop(h);
        // A mod with an older game_version: the save says it raised it, once, in the Mod tab's notices.
        std::fs::write(dir.join("mod.json"), r#"{"id": "t", "game_version": "0.0.1"}"#).unwrap();
        let mut st = State::default();
        st.open(&dir, None, false);
        assert!(st.notices.is_empty());
        st.project.as_mut().unwrap().do_step("mod.json", "Edit mod.json", vec![Edit::set("/description", "x".into())]).unwrap();
        st.save();
        let raised = format!("game_version raised to {}", openprocyon::authoring::ENGINE_VERSION);
        assert_eq!(st.notices.iter().filter(|n| n.text.starts_with(&raised)).count(), 1, "{:?}", st.notices);
        st.project.as_mut().unwrap().do_step("mod.json", "Edit mod.json", vec![Edit::set("/description", "y".into())]).unwrap();
        st.save();
        assert_eq!(st.notices.iter().filter(|n| n.text.starts_with(&raised)).count(), 1, "said once");
        drop(st);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_status_line_offers_undo_after_a_delete_until_another_step() {
        use crate::edit::Edit;
        use egui_kittest::kittest::Queryable;
        let dir = std::env::temp_dir().join(format!("procyon-editor-undooffer-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut st = State::default();
        st.open(&dir.join("m"), None, true);
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(800.0, 60.0)).build_ui_state(|ui, st: &mut State| status_bar(ui, st, None), st);
        h.run();
        assert!(h.query_by_label("Undo").is_none(), "nothing to undo yet");
        // An edit that deletes nothing: no offer.
        h.state_mut().project.as_mut().unwrap().do_step("mod.json", "Edit mod.json", vec![Edit::set("/description", "x".into())]).unwrap();
        h.run();
        assert!(h.query_by_label("Undo").is_none());
        // A delete: the line says so and offers Undo, which takes back that step.
        h.state_mut().project.as_mut().unwrap().do_step("mod.json", "Remove description", vec![Edit::remove("/description")]).unwrap();
        h.run();
        assert_eq!(h.state().status, "Remove description: done.");
        h.get_by_label("Undo").click();
        h.run();
        assert_eq!(h.state().status, "Undid Remove description.");
        assert_eq!(h.state().project.as_ref().unwrap().undo_label(), Some("Edit mod.json"));
        assert!(h.query_by_label("Undo").is_none(), "the offer goes with the undone step");
        // Another step after a delete ends the offer too.
        h.state_mut().project.as_mut().unwrap().do_step("mod.json", "Remove description", vec![Edit::remove("/description")]).unwrap();
        h.run();
        assert!(h.query_by_label("Undo").is_some());
        h.state_mut().project.as_mut().unwrap().do_step("mod.json", "Edit mod.json", vec![Edit::set("/description", "y".into())]).unwrap();
        h.run();
        assert!(h.query_by_label("Undo").is_none());
        drop(h);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn opening_a_mod_puts_it_first_in_the_recent_mods() {
        let dir = std::env::temp_dir().join(format!("procyon-editor-recentopen-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("user/editor/recent.json");
        let mut st = State { recent_file: Some(file.clone()), ..Default::default() };
        st.open(&dir.join("a"), None, true);
        st.open(&dir.join("b"), None, true);
        st.open(&dir.join("a"), None, false);
        assert_eq!(st.recent, vec![dir.join("a"), dir.join("b")]);
        assert_eq!(crate::recent::load(&file), st.recent, "the list is written at once");
        drop(st);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_large_mods_layers_list_wraps_inside_the_mod_tab() {
        let dir = std::env::temp_dir().join(format!("procyon-editor-layers-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut st = State::default();
        st.open(&dir.join("m"), None, true);
        std::fs::create_dir_all(dir.join("m/data")).unwrap();
        for i in 0..80 {
            std::fs::write(dir.join(format!("m/data/extra_{i}.json")), "{}").unwrap();
        }
        st.open(&dir.join("m"), None, false);
        assert!(st.project.as_ref().unwrap().layer_rows().len() >= 80);
        let ctx = egui::Context::default();
        let mut right = 0.0;
        for _ in 0..2 {
            let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(300.0, 400.0))), ..Default::default() };
            ctx.run_ui(raw, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| files_section(ui, &mut st));
                right = ui.min_rect().max.x;
            })
            .textures_delta
            .clear();
        }
        assert!(right <= 301.0, "the Mod tab runs to x = {right} in a 300 px window");
        drop(st);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ctrl_s_saves_while_a_text_field_has_focus_and_types_nothing() {
        let dir = std::env::temp_dir().join(format!("procyon-editor-ctrls-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut st = State::default();
        st.open(&dir.join("m"), None, true);
        st.status.clear();
        let ctx = egui::Context::default();
        let mut text = String::new();
        let id = egui::Id::new("field");
        let frame = |st: &mut State, events: Vec<egui::Event>, text: &mut String| {
            let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(300.0, 200.0))), events, ..Default::default() };
            ctx.run_ui(raw, |ui| {
                shortcuts(ui.ctx(), st);
                ui.add(egui::TextEdit::singleline(text).id(id));
            })
            .textures_delta
            .clear();
        };
        frame(&mut st, vec![], &mut text);
        ctx.memory_mut(|m| m.request_focus(id));
        frame(&mut st, vec![], &mut text);
        assert!(ctx.egui_wants_keyboard_input(), "the field has focus");
        let key = egui::Event::Key { key: egui::Key::S, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND };
        frame(&mut st, vec![egui::Event::Text("s".into()), key], &mut text);
        assert_eq!(text, "", "no s is typed");
        assert!(st.save_after, "the save is queued");
        assert!(!ctx.egui_wants_keyboard_input(), "the field was let go of, so it commits");
        frame(&mut st, vec![], &mut text);
        assert!(!st.save_after && st.status == "Nothing to save.", "{:?}", st.status);
        drop(st);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn opening_another_mod_clears_the_selections_but_choosing_a_mod_for_an_edit_does_not() {
        let dir = std::env::temp_dir().join(format!("procyon-editor-forget-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut st = State::default();
        let (mut ships, mut weapons, mut view, mut link) =
            (crate::ships_panel::State::default(), crate::weapons_panel::State::default(), crate::ship_view::ShipView::default(), crate::ships_panel::Linked::default());
        ships.selected = Some("Ship_A".into());
        weapons.selected = Some("Gun_A".into());
        view.ship_id = "Ship_A".into();
        let mut seen = 0;
        assert!(!forget_selection(&mut seen, &st, &mut ships, &mut weapons, &mut view, &mut link), "nothing opened yet");
        st.open(&dir.join("one"), None, true);
        assert!(st.project.is_some());
        assert!(forget_selection(&mut seen, &st, &mut ships, &mut weapons, &mut view, &mut link));
        assert!((ships.selected.is_none(), weapons.selected.is_none(), view.ship_id.is_empty()) == (true, true, true));
        // `install` alone leaves the selection alone
        ships.selected = Some("Ship_B".into());
        let (p, _) = Project::create(&dir.join("two"), None).unwrap();
        st.install(p, String::new());
        assert!(!forget_selection(&mut seen, &st, &mut ships, &mut weapons, &mut view, &mut link));
        assert_eq!(ships.selected.as_deref(), Some("Ship_B"));
        st.open(&dir.join("three"), None, true);
        assert!(forget_selection(&mut seen, &st, &mut ships, &mut weapons, &mut view, &mut link));
        drop(st);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_window_title_names_the_mod_and_marks_unsaved_work() {
        let dir = std::env::temp_dir().join(format!("procyon-editor-title-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut st = State::default();
        assert_eq!(window_title(&st), "OpenProcyon Editor");
        st.open(&dir.join("m"), None, true);
        let name = st.project.as_ref().unwrap().name();
        assert_eq!(window_title(&st), format!("OpenProcyon Editor — {name}"));
        let edit = crate::edit::Edit::set("/description", serde_json::json!("changed"));
        st.project.as_mut().unwrap().apply_form("mod.json", "Edit mod.json", vec![edit], false).unwrap();
        assert_eq!(window_title(&st), format!("OpenProcyon Editor — {name} *"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn closing_asks_only_when_something_is_unsaved_and_each_answer_does_what_it_says() {
        let dir = std::env::temp_dir().join(format!("procyon-editor-quit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut st = State::default();
        st.close_requested();
        assert!(st.quit_now && !st.quit_asked, "no mod: quits at once");
        let mut st = State::default();
        st.open(&dir.join("m"), None, true);
        st.close_requested();
        assert!(st.quit_now && !st.quit_asked, "nothing unsaved: quits at once");
        let edit = || vec![crate::edit::Edit::set("/description", serde_json::json!("changed"))];
        // An unsaved mod with the question open; then the dialog's button `label` is clicked.
        let answer = |name: &str, label: &str| -> State {
            let mut st = State::default();
            st.open(&dir.join(name), None, true);
            st.project.as_mut().unwrap().apply_form("mod.json", "Edit mod.json", edit(), false).unwrap();
            st.close_requested();
            assert!(st.quit_asked && !st.quit_now, "unsaved: asks first");
            let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(800.0, 600.0)).build_ui_state(|ui, st: &mut State| quit_dialog(ui.ctx(), st), st);
            h.run();
            h.get_by_label(label).click();
            h.run();
            std::mem::take(h.state_mut())
        };
        let st = answer("cancel", "Cancel");
        assert!(!st.quit_asked && !st.quit_now && st.unsaved() == 1, "Cancel keeps the edits and the window");
        let st = answer("discard", "Quit without saving");
        assert!(st.quit_now && st.unsaved() == 1, "quits, nothing written");
        let st = answer("save", "Save and quit");
        assert!(st.quit_now && st.unsaved() == 0, "saved, then quits: {}", st.status);
        assert!(std::fs::read_to_string(dir.join("save/mod.json")).unwrap().contains("changed"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn every_file_a_problem_can_name_leads_to_the_tab_that_edits_it() {
        use Destination::*;
        assert_eq!(destination("mod.json"), Some(ModJson));
        assert_eq!(destination("ships/Ship_A/ship.json"), Some(Ships));
        assert_eq!(destination(crate::weapons_panel::Table::Guns.rel()), Some(Weapons));
        assert_eq!(destination("maps/isles/map.json"), Some(Map("isles".into())));
        assert_eq!(destination("maps/m1/mission.json"), Some(Mission("m1".into())));
        assert_eq!(destination("maps/m1/script.json"), Some(Mission("m1".into())));
        assert_eq!(destination("maps/m1/speech/intro.wav"), Some(Mission("m1".into())));
        assert_eq!(destination("LICENSE"), None);
        assert_eq!(destination("maps/"), None);
    }

    #[test]
    fn the_tabs_with_unsaved_work_are_the_ones_that_edit_the_dirty_files() {
        let dir = std::env::temp_dir().join(format!("procyon-editor-unsavedtabs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut st = State::default();
        assert!(unsaved_places(&st).is_empty(), "no mod");
        st.open(&dir.join("m"), None, true);
        assert!(unsaved_places(&st).is_empty(), "nothing edited");
        let edit = crate::edit::Edit::set("/description", serde_json::json!("changed"));
        st.project.as_mut().unwrap().apply_form("mod.json", "Edit mod.json", vec![edit], false).unwrap();
        assert_eq!(unsaved_places(&st), vec![Destination::ModJson]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn did_you_mean_is_printed_once() {
        let mut f = Finding::new(Level::Error, "", "", "", "gun 'Gunn' is not in guns.json (did you mean 'Gun'?)");
        f.suggestion = Some("Gun".into());
        assert_eq!(suggestion_line(&f), None, "the engine's message has it already");
        f.message = "gun 'Gunn' is not in guns.json".into();
        assert_eq!(suggestion_line(&f).as_deref(), Some("    did you mean \"Gun\"?"));
        f.suggestion = None;
        assert_eq!(suggestion_line(&f), None);
    }

    #[test]
    fn a_findings_note_is_placed_by_its_pointer_even_when_a_key_holds_a_dot() {
        let ship = serde_json::json!({"guns": {"Mount.1/a": {"arc_dge": 90}}});
        let found = openprocyon::authoring::unknown_key_findings(&schema_named("ship.schema.json"), &ship, "ships/S/ship.json");
        let notes = notes_for(&found, "ships/S/ship.json");
        assert_eq!(notes.iter().map(|n| n.pointer.as_str()).collect::<Vec<_>>(), ["/guns/Mount.1~1a/arc_dge"], "{found:#?}");
        assert!(notes_for(&found, "ships/T/ship.json").is_empty());
    }

    #[test]
    fn a_finding_names_its_entry_first() {
        assert_eq!(finding_place("ships/Ship_A/ship.json", "/sigth"), "Ship Ship_A");
        assert_eq!(finding_place("data/weapons/guns.json", "/Gun_A/range"), "Gun Gun_A");
        assert_eq!(finding_place("data/weapons/guns.json", "/Gun.A~1B/range"), "Gun Gun.A/B", "a name with a dot or a slash");
        assert_eq!(finding_place("data/weapons/bullets.json", ""), "Bullets");
        assert_eq!(finding_place("mod.json", "/version"), "Mod details");
        assert_eq!(finding_place("maps/red/map.json", ""), "Map red");
        assert_eq!(finding_place("maps/red/mission.json", "/rules"), "Mission red");
        assert_eq!(finding_place("data/render/look.json", ""), "data/render/look.json");
        assert_eq!(finding_place("", ""), "");
    }

    #[test]
    fn a_long_layer_row_wraps_inside_the_panel_instead_of_widening_it() {
        let ctx = egui::Context::default();
        let mut widest = 0.0f32;
        for _ in 0..2 {
            let mut full = ctx.run_ui(egui::RawInput::default(), |ui| {
                egui::Frame::NONE.show(ui, |ui| {
                    ui.set_max_width(280.0);
                    let r = ui.scope(|ui| {
                        layer_row(ui, crate::theme::UNSAVED, "unsaved: ships/Ship_With_A_Rather_Long_Identifier/ship.json", "", true);
                        layer_row(ui, egui::Color32::WHITE, "merged: data/weapons/bullets.json", "", false);
                    });
                    widest = r.response.rect.width();
                });
            });
            full.textures_delta.clear();
        }
        assert!(widest <= 281.0, "the rows are {widest} px wide");
    }
}
