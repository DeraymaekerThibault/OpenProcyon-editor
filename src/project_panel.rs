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

/// What the user clicked in the problems list: later packages open the file and the field. `path` is the finding's dotted path.
#[derive(Resource, Default, Clone, Debug, PartialEq, Eq)]
pub struct Focus {
    pub rel: String,
    pub path: String,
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

/// The open mod, its problems and the messages to show.
#[derive(Resource, Default)]
pub struct State {
    pub project: Option<Project>,
    checker: Checker,
    /// The latest `check_mod` result, errors first.
    pub findings: Vec<Finding>,
    notices: Vec<Notice>,
    pub(crate) status: String,
    seconds: f32,
    /// A change made with no mod open, waiting for the answer to "which mod?" (see [`crate::which_mod`]).
    pub ask: crate::which_mod::Asking,
    /// Counts the times the user opened or made a mod folder; the tabs forget their selection when it changes ([`forget_selection`]).
    pub opened: u64,
    /// The left panel's "New mod..." form while it is open (folder, id, author, licence).
    pub new_form: Option<crate::which_mod::NewForm>,
    /// Where the left panel's Save/Undo row was drawn last (its top y); the layout test reads it.
    save_row_y: f32,
    /// Ctrl+S was pressed in a text field: the save waits one frame so the field's own commit (on losing focus) is in it.
    save_after: bool,
    /// The window's close button was pressed with unsaved documents: [`quit_dialog`] asks what to do.
    pub quit_asked: bool,
    /// The user chose to quit: the app exits on the next frame.
    pub quit_now: bool,
    /// A click in the problems list named a field of `mod.json`: the Mod tab outlines it and scrolls to it (a JSON pointer).
    pub mod_focus: Option<String>,
}

impl State {
    /// Shows `text` as the mod's status message.
    pub fn set_status(&mut self, text: String) {
        self.status = text;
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

    /// Opens the mod folder `dir` (or makes one of it with `create`).
    pub fn open(&mut self, dir: &Path, import: Option<PathBuf>, create: bool) {
        let made = if create { Project::create(dir, import) } else { Project::open(dir, import).map(|p| (p, false)) };
        match made {
            Ok((p, created)) => {
                let status = match created {
                    true => format!("Made {} with a new mod.json and LICENSE.", dir.display()),
                    false => format!("Opened {}.", dir.display()),
                };
                self.install(p, status);
                self.opened += 1;
            }
            Err(e) => self.status = e,
        }
    }

    /// Makes the mod the form describes (id, author and licence as chosen) and opens it, like [`State::open`] with `create`.
    /// The form stays open when it fails, so another folder can be tried.
    pub fn make_new(&mut self, form: &crate::which_mod::NewForm, import: Option<PathBuf>) {
        let Some(dir) = form.dir.as_deref().filter(|_| form.ready()) else { return };
        let new = NewMod { id: Some(form.id.clone()), licence: form.licence, author: form.author.clone(), folders: Vec::new() };
        match Project::create_with(dir, import, &new) {
            Ok((p, created)) => {
                let status = if created { format!("Made {} with a new mod.json and LICENSE.", dir.display()) } else { format!("Opened {}.", dir.display()) };
                self.install(p, status);
                self.opened += 1;
                self.new_form = None;
            }
            Err(e) => self.status = e,
        }
    }

    /// Makes `project` the open mod, showing `status`.
    pub fn install(&mut self, project: Project, status: String) {
        self.status = status;
        self.project = Some(project);
        self.notices.clear();
        self.findings.clear();
        self.check();
    }

    /// Starts the mod check on a thread (`authoring::check_mod`).
    pub fn check(&mut self) {
        if let Some(p) = &mut self.project {
            // Unsaved documents are part of the check (the engine reads a scratch copy that has them written), not only the folder.
            match p.check_dir() {
                Ok(dir) => self.checker.start(dir, p.import.clone()),
                Err(e) => self.status = format!("cannot prepare the check: {e}"),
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
            (n, true) => format!("Saved {n} file{} ({} deleted: back to retail).", if n == 1 { "" } else { "s" }, report.deleted.len()),
            (_, false) => report.errors.join("; "),
        };
        for w in report.warnings {
            self.notices.push(Notice { rel: String::new(), text: w, conflict: false });
        }
        self.check();
    }

    /// Called every frame: about once a second looks at the files on disk, and takes in a finished check.
    pub fn tick(&mut self, dt: f32) {
        if let Some(found) = self.checker.poll() {
            self.findings = found;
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
/// `seen` is the caller's last [`State::opened`]; returns whether it cleared. (Choosing a mod for a first edit made with none open
/// does not count: the selection is what the user is editing.)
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

/// The window's title: the editor, then the open mod's name and `●` while it has unsaved documents.
pub fn window_title(st: &State) -> String {
    match &st.project {
        None => "OpenProcyon Editor".into(),
        Some(p) if st.unsaved() > 0 => format!("OpenProcyon Editor — {} {}", p.name(), crate::theme::UNSAVED_MARK),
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

/// The left panel's mod section.
pub fn side(ui: &mut egui::Ui, st: &mut State, import: Option<&Path>) {
    ui.separator();
    ui.strong("Mod");
    ui.horizontal(|ui| {
        if ui.button("Open mod...").clicked()
            && let Some(dir) = rfd::FileDialog::new().pick_folder()
        {
            st.open(&dir, import.map(Path::to_path_buf), false);
        }
        if ui.button("New mod...").on_hover_text("Pick a folder, an id and a licence; writes mod.json and LICENSE there unless it has them").clicked() {
            st.new_form = Some(crate::which_mod::NewForm::default());
        }
    });
    if let Some(mut form) = st.new_form.clone() {
        crate::which_mod::new_form_fields(ui, &mut form, "side-new-mod-licence");
        let (mut make, mut cancel) = (false, false);
        ui.horizontal(|ui| {
            make = ui.add_enabled(form.ready(), egui::Button::new("Create mod")).clicked();
            cancel = ui.button("Cancel").clicked();
        });
        if cancel {
            st.new_form = None;
        } else {
            st.new_form = Some(form.clone());
            if make {
                st.make_new(&form, import.map(Path::to_path_buf)); // clears the form when the mod was made
            }
        }
    }
    // The status text is drawn under the Save/Undo row (it wraps to any number of lines, and must not push the row about); with no
    // mod open there is no row.
    if st.project.is_none() {
        if !st.status.is_empty() {
            ui.label(&st.status);
        }
        return;
    }
    let Some(p) = &mut st.project else { return };
    ui.label(format!("{} ({})", p.name(), p.dir.display()));
    let unsaved = p.dirty_rels().len();
    let mut do_save = false;
    st.save_row_y = ui.cursor().min.y;
    ui.horizontal(|ui| {
        do_save = ui.add_enabled(unsaved > 0, egui::Button::new(format!("Save (Ctrl+S) [{unsaved}]"))).clicked();
        let undo = p.undo_label().map(str::to_string);
        if ui.add_enabled(undo.is_some(), egui::Button::new("Undo")).on_hover_text(undo.unwrap_or_default()).clicked() {
            p.undo();
        }
        let redo = p.redo_label().map(str::to_string);
        if ui.add_enabled(redo.is_some(), egui::Button::new("Redo")).on_hover_text(redo.unwrap_or_default()).clicked() {
            p.redo();
        }
    });
    if !st.status.is_empty() {
        ui.label(&st.status);
    }
    // Files changed on disk while they have unsaved edits.
    let conflicts: Vec<String> = p.docs.iter().filter(|d| d.conflict.is_some()).map(|d| d.rel.clone()).collect();
    let mut resolve: Option<(String, bool)> = None;
    for rel in &conflicts {
        ui.colored_label(crate::theme::WARNING, format!("{rel} changed on disk and has unsaved edits"));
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
    if let Some(e) = error {
        st.status = e;
    }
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
    egui::CollapsingHeader::new(format!("Layers ({})", rows.len())).default_open(true).show(ui, |ui| {
        if rows.is_empty() {
            ui.label("The mod has no files yet.");
        }
        // A large mod has many files: the list scrolls in the height left in the side panel instead of running off its bottom.
        egui::ScrollArea::vertical().id_salt("mod-layers").auto_shrink([false, true]).show(ui, |ui| {
            for r in &rows {
                let color = match r.kind {
                    LayerKind::Skipped => crate::theme::DANGER,
                    LayerKind::Unsaved => crate::theme::UNSAVED,
                    _ => ui.visuals().text_color(),
                };
                let text = if r.note.is_empty() { format!("{}: {}", r.kind.label(), r.file) } else { format!("{}: {} ({})", r.kind.label(), r.file, r.note) };
                let can = matches!(r.kind, LayerKind::Extends | LayerKind::Merged | LayerKind::Unsaved) && p.open_doc(&r.file).is_ok_and(|i| p.docs[i].can_revert());
                if layer_row(ui, color, &text, can) {
                    revert = Some(r.file.clone());
                }
            }
        });
    });
    if let Some(rel) = revert
        && let Err(e) = p.revert_file(&rel)
    {
        st.status = e;
    }
    if do_save {
        st.save();
    }
}

/// One Layers row: the text (wrapped inside the panel, so a long path never widens it) and, when `can_revert`, the "Revert file"
/// button. Returns whether the button was clicked.
fn layer_row(ui: &mut egui::Ui, color: egui::Color32, text: &str, can_revert: bool) -> bool {
    let mut clicked = false;
    ui.horizontal_wrapped(|ui| {
        ui.add(egui::Label::new(egui::RichText::new(text).color(color)).wrap_mode(egui::TextWrapMode::Wrap));
        clicked = can_revert
            && ui
                .small_button("Revert file")
                .on_hover_text("Take every change of the mod in this file back (one undo step); saving deletes the file when nothing is left")
                .clicked();
    });
    clicked
}

/// The bottom panel's mod problems: errors first, a click sets [`Focus`].
pub fn problems_panel(ui: &mut egui::Ui, st: &mut State, focus: &mut Focus) {
    let (errors, warnings) = problems::counts(&st.findings);
    ui.horizontal(|ui| {
        ui.strong(format!("Problems: {errors} errors, {warnings} warnings"));
        if st.checker.running() {
            ui.label("checking...");
        }
        if ui.add_enabled(st.project.is_some() && !st.checker.running(), egui::Button::new("Check")).clicked() {
            st.check();
        }
    });
    ui.add_space(2.0);
    egui::ScrollArea::vertical().id_salt("mod-problems").max_height(140.0).show(ui, |ui| {
        for f in problems::own(&st.findings) {
            finding_row(ui, f, focus);
        }
        let base = problems::inherited(&st.findings);
        if !base.is_empty() {
            egui::CollapsingHeader::new(problems::inherited_heading(base.len())).id_salt("mod-problems-inherited").default_open(false).show(ui, |ui| {
                for f in base {
                    finding_row(ui, f, focus);
                }
            });
        }
    });
}

fn finding_row(ui: &mut egui::Ui, f: &Finding, focus: &mut Focus) {
    let color = if f.level == Level::Error { crate::theme::DANGER } else { crate::theme::WARNING };
    let place = match (f.file.is_empty(), f.path.is_empty()) {
        (true, _) => String::new(),
        (false, true) => format!("{}: ", f.file),
        (false, false) => format!("{} {}: ", f.file, f.path),
    };
    let text = egui::RichText::new(format!("{place}{}", f.message)).color(color);
    if ui.add(egui::Label::new(text).sense(egui::Sense::click())).clicked() && !f.file.is_empty() {
        *focus = Focus { rel: f.file.clone(), path: f.path.clone() };
    }
    if let Some(s) = suggestion_line(f) {
        ui.label(s);
    }
}

/// The "did you mean" line under a finding, only when its message does not say so already (the engine puts it in both).
pub fn suggestion_line(f: &Finding) -> Option<String> {
    let s = f.suggestion.as_deref()?;
    (!f.message.contains("did you mean")).then(|| format!("    did you mean \"{s}\"?"))
}

/// The "Mod" tab: `mod.json`.
pub fn tab(ui: &mut egui::Ui, st: &mut State) {
    ui.heading("Mod");
    let Some(p) = &mut st.project else {
        ui.label("Getting started:");
        ui.label("1. Click \"New mod...\" in the left panel (or \"Open mod...\" for one you have).");
        ui.label("2. Add or change ships and weapons.");
        ui.label("3. Build a map or a mission.");
        ui.label("4. Test it on the \"Play-test & export\" tab.");
        return;
    };
    match p.open_doc("mod.json") {
        Ok(i) => {
            ui.label(format!("{}/mod.json{}", p.dir.display(), if p.docs[i].dirty { " (unsaved)" } else { "" }));
            let schema = mod_schema();
            let notes = notes_for(&st.findings, "mod.json");
            let focus = st.mod_focus.take();
            let (edits, typing) = crate::form::show_typed(
                ui,
                &schema,
                &p.docs[i].edited,
                &crate::form::FormCtx { base: None, findings: &notes, focus: focus.as_deref(), hidden: &[], choices: &[] },
                egui::Id::new("mod.json form"),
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

/// The engine's schema of `mod.json` (`authoring::schemas`).
pub fn mod_schema() -> serde_json::Value {
    schema_named("mod.schema.json")
}

/// One of the engine's schemas by file name (`ship.schema.json`, `guns.schema.json`, ...); `Null` when the engine has no such schema.
pub fn schema_named(name: &str) -> serde_json::Value {
    openprocyon::authoring::schemas().into_iter().find(|(n, _)| *n == name).map(|(_, s)| s).unwrap_or_default()
}

/// The findings about file `rel` as form notes, located by JSON pointer (`edit::dotted_to_pointer`, PROVISIONAL until findings carry one).
pub fn notes_for(findings: &[Finding], rel: &str) -> Vec<crate::form::FieldNote> {
    findings
        .iter()
        .filter(|f| f.file == rel && !f.inherited)
        .map(|f| crate::form::FieldNote { pointer: crate::edit::dotted_to_pointer(&f.path), level: f.level, message: f.message.clone() })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_side_panels_new_mod_form_makes_the_mod_with_the_chosen_licence() {
        use crate::project::licence::Licence;
        use crate::which_mod::NewForm;
        let dir = std::env::temp_dir().join(format!("procyon-editor-sidenew-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut st = State::default();
        let mut form = NewForm { dir: Some(dir.join("m")), id: "  ".into(), licence: Licence::Cc0, author: "Ada".into() };
        st.new_form = Some(form.clone());
        st.make_new(&form, None);
        assert!(st.project.is_none() && !dir.exists(), "an empty id is not ready");
        form.id = "gates".into();
        st.new_form = Some(form.clone());
        st.make_new(&form, None);
        assert!(st.project.is_some() && st.new_form.is_none() && st.opened == 1);
        let licence = std::fs::read_to_string(dir.join("m/LICENSE")).unwrap();
        assert!(licence.contains("CC0-1.0"), "{licence}");
        assert!(licence.contains("Ada"), "{licence}");
        assert!(std::fs::read_to_string(dir.join("m/mod.json")).unwrap().contains("\"gates\""));
        drop(st);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_save_row_stays_where_it_is_whatever_the_status_says() {
        let dir = std::env::temp_dir().join(format!("procyon-editor-saverow-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut st = State::default();
        st.open(&dir.join("m"), None, true);
        assert!(st.project.is_some());
        let ctx = egui::Context::default();
        let mut y_with = |status: &str| {
            st.status = status.to_string();
            let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(300.0, 600.0))), ..Default::default() };
            ctx.run_ui(raw, |ui| side(ui, &mut st, None)).textures_delta.clear();
            st.save_row_y
        };
        let empty = y_with("");
        assert!(empty > 0.0);
        assert_eq!(y_with("Opened a mod."), empty);
        assert_eq!(y_with(&"a long message that wraps onto several lines in a narrow panel. ".repeat(6)), empty);
        drop(st);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_large_mods_layers_list_scrolls_inside_the_side_panel() {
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
        let mut bottom = 0.0;
        for _ in 0..2 {
            let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(300.0, 400.0))), ..Default::default() };
            ctx.run_ui(raw, |ui| {
                side(ui, &mut st, None);
                bottom = ui.min_rect().max.y;
            })
            .textures_delta
            .clear();
        }
        assert!(bottom <= 401.0, "the side panel runs to y = {bottom} in a 400 px window");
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
        // `install` (the which-mod answer) leaves the selection alone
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
        assert_eq!(window_title(&st), format!("OpenProcyon Editor — {name} ●"));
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
    fn a_long_layer_row_wraps_inside_the_panel_instead_of_widening_it() {
        let ctx = egui::Context::default();
        let mut widest = 0.0f32;
        for _ in 0..2 {
            let mut full = ctx.run_ui(egui::RawInput::default(), |ui| {
                egui::Frame::NONE.show(ui, |ui| {
                    ui.set_max_width(280.0);
                    let r = ui.scope(|ui| {
                        layer_row(ui, crate::theme::UNSAVED, "unsaved: ships/Ship_With_A_Rather_Long_Identifier/ship.json", true);
                        layer_row(ui, egui::Color32::WHITE, "merged: data/weapons/bullets.json", false);
                    });
                    widest = r.response.rect.width();
                });
            });
            full.textures_delta.clear();
        }
        assert!(widest <= 281.0, "the rows are {widest} px wide");
    }
}
