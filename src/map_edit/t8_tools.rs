//! The Maps tab's nebula and mine tools (docs/phase4.md P6, work item T8): the toolbar's "Mine..." and "New nebula", a side-column
//! section (pick a nebula; its form: rename, switches, delete) and an overlay on the plan (all nebula polygons; vertex drag, insert
//! and delete on the picked one; click-to-draw; click to place a mine). Drawing and input only: what a click writes is
//! [`crate::map::nebula`] and [`crate::map::mines`], one undo step each, and their refusals (a map that extends an original one) are
//! shown as they come. The tab hooks this in three calls ([`add_tools`], [`section`], [`overlay`]); while no tool is active the
//! overlay only paints and takes no input, so the plan behaves as before.

use bevy_egui::egui::{self, Color32, Pos2, Rect, Sense, Stroke, vec2};

use crate::map::doc::{self, NebulaFlag};
use crate::map::mines;
use crate::map::nebula::{self, Link};
use crate::map::project as maps;
use crate::map_edit::plan_view::PlanView;
use crate::map_edit::snap::snap_position;
use crate::project::Project;

/// Screen pixels within which a click grabs a vertex or an edge.
const GRAB_PX: f32 = 9.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Mode {
    #[default]
    Off,
    /// Clicking the points of a new nebula.
    Draw,
    /// Editing the picked nebula's points.
    Edit,
}

#[derive(Default)]
pub struct Tools {
    mode: Mode,
    /// The name typed for the next new nebula, and for a rename.
    name: String,
    rename: String,
    /// Points clicked so far while drawing.
    draft: Vec<[f64; 2]>,
    /// The picked nebula (index in `nebulae`) and its picked vertex.
    picked: Option<usize>,
    vertex: Option<usize>,
    /// A vertex under the pointer, and where it now is.
    dragging: Option<(usize, [f64; 2])>,
    /// The sound distance being edited, and what the document had when it was last read (a change there, such as an undo, resets it).
    sound: f64,
    sound_doc: (Option<usize>, f64),
    mine_type: String,
    /// The mine type armed for the next click.
    mine_armed: Option<String>,
    pub error: Option<String>,
    pub info: String,
    /// The side column's section is to open (a nebula was just started or picked from outside it).
    reveal: bool,
}

impl Tools {
    /// A tool is active: the overlay takes the pointer.
    pub fn active(&self) -> bool {
        self.mode != Mode::Off || self.mine_armed.is_some()
    }

    /// Starts drawing a nebula called `name` (what the New nebula button does).
    pub fn start_draw(&mut self, name: &str) {
        self.stop();
        self.name = name.to_string();
        self.mode = Mode::Draw;
        self.reveal = true;
    }

    /// `Some(true)` once after a nebula was started or picked for editing: the side column's section opens to show its form.
    pub fn reveal(&mut self) -> Option<bool> {
        std::mem::take(&mut self.reveal).then_some(true)
    }

    /// What a click on the plan does while a tool is on (the tab's mode line), `None` while none is.
    pub fn mode_text(&self) -> Option<String> {
        if let Some(ty) = &self.mine_armed {
            return Some(format!("Click the plan to place a mine {ty}. Shift places more than one; Esc stops."));
        }
        match self.mode {
            Mode::Off => None,
            Mode::Draw => {
                Some(format!("Click the points of nebula {} on the plan ({} so far); click the first point again to finish. Esc stops.", self.name.trim(), self.draft.len()))
            }
            Mode::Edit => {
                Some(format!("Nebula {}: drag a point to move it, click an edge to add one, Delete removes the picked point. Done (at the right) stops.", self.rename.trim()))
            }
        }
    }

    /// The error or the info of the last action, once: the tab shows it on its status line.
    pub fn take_message(&mut self) -> Option<Result<String, String>> {
        match self.error.take() {
            Some(e) => Some(Err(e)),
            None if !self.info.is_empty() => Some(Ok(std::mem::take(&mut self.info))),
            None => None,
        }
    }

    /// Arms mine type `ty` for the next click on the plan.
    pub fn arm_mine(&mut self, ty: &str) {
        self.stop();
        self.mine_armed = Some(ty.to_string());
    }

    /// Edits the points of nebula `index`.
    pub fn start_edit(&mut self, index: usize, name: &str) {
        self.stop();
        self.picked = Some(index);
        self.rename = name.to_string();
        self.mode = Mode::Edit;
        self.reveal = true;
    }

    fn say<T>(&mut self, r: Result<T, String>, ok: impl Into<String>) -> Option<T> {
        match r {
            Ok(v) => {
                self.error = None;
                self.info = ok.into();
                Some(v)
            }
            Err(e) => {
                self.error = Some(e);
                None
            }
        }
    }

    /// Switches every tool off (another placing tool was chosen, or Esc).
    pub fn stop(&mut self) {
        self.mode = Mode::Off;
        self.draft.clear();
        self.vertex = None;
        self.dragging = None;
        self.mine_armed = None;
    }
}

/// The Add group's nebula and mine controls (the tab draws them in its toolbar's "Add" row): "Mine..." arms a mine type, "New
/// nebula" starts drawing one. `id` is the map shown. Returns whether a tool was switched on this frame (the tab then switches its
/// other placing tools off). The picked nebula's form is in the side column ([`section`]), and the messages go to the tab's status
/// line ([`Tools::take_message`]), so nothing here comes and goes above the plan.
pub fn add_tools(ui: &mut egui::Ui, t: &mut Tools, project: &mut Project, id: &str) -> bool {
    let Some(map) = maps::merged_view(project, id) else { return false };
    let names = nebula::names(map);
    let mut armed = mine_picker(ui, t, project, id);
    // One button, the same width while drawing (it closes the polygon then), so the row keeps its width and the plan stays put.
    let min = egui::vec2(90.0, 0.0);
    if t.mode == Mode::Draw {
        let enough = t.draft.len() >= nebula::MIN_POINTS;
        let why = format!("Click at least {} points on the plan first ({} so far). Esc stops.", nebula::MIN_POINTS, t.draft.len());
        if crate::layout::add_if(ui, enough, &why, egui::Button::new("Close nebula").min_size(min)).on_hover_text("Finish the nebula with the points clicked so far").clicked() {
            finish_draw(t, project, id);
        }
    } else if ui
        .add(egui::Button::new("New nebula").min_size(min))
        .on_hover_text("Draw a nebula (a cloud area): click its points on the plan, then the first point again. Name and switches are in \"Nebulae\" at the right")
        .clicked()
    {
        t.stop();
        t.mode = Mode::Draw;
        t.reveal = true;
        t.name = nebula::free_name(&names);
        t.error = None;
        t.info.clear();
        armed = true;
    }
    armed
}

/// The side column's "Nebulae" section: pick a nebula to edit its points, name and switches. It sits in the side column, which
/// scrolls on its own, so opening the form never moves the plan.
pub fn section(ui: &mut egui::Ui, t: &mut Tools, project: &mut Project, id: &str) {
    let Some(map) = maps::merged_view(project, id) else { return };
    let list: Vec<(usize, String)> = nebula::names(map).into_iter().enumerate().collect();
    if t.picked.is_some_and(|i| i >= list.len()) {
        t.picked = None;
        t.vertex = None;
        if t.mode == Mode::Edit {
            t.mode = Mode::Off;
        }
    }
    if t.mode == Mode::Draw {
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("Drawing {}: {} points so far.", t.name.trim(), t.draft.len()));
            if ui.button("Cancel").on_hover_text("Stop drawing; nothing is added (Esc on the plan does the same)").clicked() {
                t.stop();
            }
        });
    }
    if list.is_empty() {
        ui.weak("No nebulae yet: \"New nebula\" in the toolbar draws one on the plan.");
        return;
    }
    let shown = t.picked.and_then(|i| list.get(i)).map_or("Pick a nebula...".to_string(), |(_, n)| n.clone());
    crate::layout::fixed_width(ui, 200.0, |ui| {
        egui::ComboBox::from_id_salt("t8-nebula-picker").selected_text(shown).width(200.0).truncate().show_ui(ui, |ui| {
            for (i, n) in &list {
                if ui.selectable_label(t.picked == Some(*i), n).clicked() {
                    t.picked = Some(*i);
                    t.vertex = None;
                    t.mode = Mode::Edit;
                    t.mine_armed = None;
                    t.rename = n.clone();
                }
            }
        })
    })
    .response
    .on_hover_text("Pick one to drag its points on the plan and set its name and switches");
    if let Some(i) = if t.mode == Mode::Edit { t.picked } else { None } {
        form(ui, t, project, id, i);
    }
}

/// "Mine...": the mine types the game lists and, at the bottom of the list, a box for a type it does not list. Returns whether a
/// type was armed.
fn mine_picker(ui: &mut egui::Ui, t: &mut Tools, project: &Project, id: &str) -> bool {
    let types = mines::types(project, id);
    let shown = t.mine_armed.as_ref().map_or("Mine...".to_string(), |m| format!("Placing {m}"));
    let mut arm = None;
    crate::layout::fixed_width(ui, 140.0, |ui| {
        egui::ComboBox::from_id_salt("t8-mine-picker")
            .selected_text(shown)
            .width(140.0)
            .truncate()
            .close_behavior(egui::containers::PopupCloseBehavior::CloseOnClickOutside)
            .show_ui(ui, |ui| {
                for ty in &types {
                    if ui.selectable_label(false, ty).clicked() {
                        arm = Some(ty.clone());
                    }
                }
                if !types.is_empty() {
                    ui.separator();
                }
                ui.horizontal(|ui| {
                    let r = ui
                        .add(egui::TextEdit::singleline(&mut t.mine_type).hint_text("other mine type").desired_width(140.0))
                        .on_hover_text("A mine type is a bullet of the bullets table (data/weapons/bullets.json): type one the list does not offer");
                    let typed = !t.mine_type.trim().is_empty();
                    if crate::layout::add_if(ui, typed, "Type a mine type in the box first.", egui::Button::new("Place"))
                        .on_hover_text("Then click on the plan to place a mine of the typed type. PROVISIONAL: a typed type is not checked against the game")
                        .clicked()
                        || (typed && crate::layout::entered(ui, &r))
                    {
                        arm = Some(t.mine_type.trim().to_string());
                    }
                });
                if arm.is_some() {
                    ui.close();
                }
            })
            .response
            .on_hover_text("Place a mine: pick its type, then click the plan")
    });
    let Some(ty) = arm else { return false };
    t.stop();
    // what a click does now is on the mode line; a type the game does not list is said once
    t.info = if mines::is_known(project, id, &ty) { String::new() } else { format!("{ty} is not a mine type your game lists (PROVISIONAL): placed as typed.") };
    t.error = None;
    t.mine_armed = Some(ty);
    true
}

/// The form of the picked nebula: name, switches, sound distance, link state, delete.
fn form(ui: &mut egui::Ui, t: &mut Tools, project: &mut Project, id: &str, i: usize) {
    let Some(n) = maps::merged_view(project, id).and_then(|m| doc::nebulae(m).get(i).cloned()) else { return };
    let state = nebula::link(project, id, i);
    ui.horizontal_wrapped(|ui| {
        ui.add(egui::TextEdit::singleline(&mut t.rename).desired_width(110.0));
        if ui.button("Rename").clicked() {
            let r = nebula::rename(project, id, i, t.rename.trim());
            t.say(r, "Renamed.");
        }
        ui.separator();
        for (flag, text) in [
            (NebulaFlag::Cloud, "Cloud"),
            (NebulaFlag::Drain, "Drains"),
            (NebulaFlag::Occlusion, "Hides ships"),
            (NebulaFlag::Storm, "Storm"),
            (NebulaFlag::Lightning, "Lightning"),
            (NebulaFlag::Winds, "Winds"),
            (NebulaFlag::Meteors, "Meteors"),
        ] {
            let mut on = flag.get(&n);
            if ui.checkbox(&mut on, text).changed() {
                let r = nebula::set_flag(project, id, i, flag, on);
                t.say(r, format!("{text} {}.", if on { "on" } else { "off" }));
            }
        }
        ui.separator();
        let in_doc = (Some(i), doc::nebula_sound_distance(&n));
        if t.sound_doc != in_doc {
            t.sound_doc = in_doc;
            t.sound = in_doc.1;
        }
        ui.label("Sound distance");
        let r = ui.add(egui::DragValue::new(&mut t.sound).update_while_editing(false).speed(5.0).range(0.0..=100000.0));
        if r.drag_stopped() || r.lost_focus() {
            let res = nebula::set_sound_distance(project, id, i, t.sound);
            t.say(res, "Sound distance set.");
        }
        ui.separator();
        if ui.button("Delete nebula").on_hover_text("Its mission record and volume go with it").clicked() {
            let r = nebula::delete(project, id, i);
            if t.say(r, "Nebula deleted.").is_some() {
                t.picked = None;
                t.mode = Mode::Off;
            }
        }
        if ui.button("Done").clicked() {
            t.stop();
        }
    });
    ui.label(match state {
        Link::NoMission => "This map has no mission: only the map's own nebula is edited (a skirmish map).".to_string(),
        Link::Linked { polygon_name, in_sync: true, .. } => format!("Linked to the mission: record and volume '{polygon_name}' agree."),
        Link::Linked { polygon_name, .. } => format!("The mission's volume '{polygon_name}' differs from this polygon: the next polygon edit makes them equal."),
        Link::Missing => "The mission has no record of this nebula: only the map's entry is edited.".to_string(),
    });
}

fn finish_draw(t: &mut Tools, project: &mut Project, id: &str) {
    let name = t.name.trim().to_string();
    let r = nebula::create(project, id, &name, &t.draft);
    if let Some(i) = t.say(r, format!("Nebula {name} made.")) {
        t.draft.clear();
        t.picked = Some(i);
        t.rename = name;
        t.name.clear();
        t.mode = Mode::Edit;
    }
}

fn to_screen(view: &PlanView, rect: Rect, p: [f64; 2]) -> Pos2 {
    view.to_screen(rect, [p[0] as f32, p[1] as f32])
}

fn world(view: &PlanView, rect: Rect, p: Pos2) -> [f64; 2] {
    let w = view.to_world(rect, p);
    [f64::from(w[0]), f64::from(w[1])]
}

fn snapped(view: &PlanView, w: [f64; 2]) -> [f64; 2] {
    let s = snap_position([w[0] as f32, w[1] as f32], &[], &view.snap).pos;
    [crate::map::view2d::short_f64(f64::from(s[0])), crate::map::view2d::short_f64(f64::from(s[1]))]
}

/// How a polygon is drawn: its colour, the label at its middle, whether it closes, and whether (and with which vertex picked) it has handles.
struct Style<'a> {
    col: Color32,
    name: &'a str,
    closed: bool,
    handles: Option<Option<usize>>,
}

/// The colour of a nebula on the plan.
const NEBULA: Color32 = Color32::from_rgb(170, 110, 220);

/// A closed area as the plan draws a nebula (points on screen).
fn paint_area(p: &egui::Painter, points: Vec<Pos2>, col: Color32) {
    p.add(egui::Shape::Path(egui::epaint::PathShape {
        points,
        closed: true,
        fill: Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 36),
        stroke: Stroke::new(1.5, col).into(),
    }));
}

/// A small nebula in `r`, as the plan draws one (the legend's sample).
pub fn paint_nebula_sample(p: &egui::Painter, r: Rect) {
    paint_area(p, vec![r.left_top() + vec2(2.0, 3.0), r.right_top() + vec2(-1.0, 0.0), r.right_bottom() + vec2(-3.0, -1.0), r.left_bottom() + vec2(0.0, -2.0)], NEBULA);
}

fn paint_polygon(p: &egui::Painter, view: &PlanView, rect: Rect, pts: &[[f64; 2]], style: Style) {
    let Style { col, name, closed, handles } = style;
    let s: Vec<Pos2> = pts.iter().map(|&q| to_screen(view, rect, q)).collect();
    if closed && s.len() >= 3 {
        paint_area(p, s.clone(), col);
    } else {
        p.add(egui::Shape::line(s.clone(), Stroke::new(1.5, col)));
    }
    if !name.is_empty() && !s.is_empty() {
        let c = s.iter().fold(vec2(0.0, 0.0), |a, q| a + q.to_vec2()) / s.len() as f32;
        p.text(c.to_pos2(), egui::Align2::CENTER_CENTER, name, egui::FontId::monospace(11.0), col);
    }
    if let Some(picked) = handles {
        for (i, q) in s.iter().enumerate() {
            let on = picked == Some(i);
            p.circle_filled(*q, if on { 6.0 } else { 4.5 }, if on { Color32::WHITE } else { col });
            p.circle_stroke(*q, 5.5, Stroke::new(1.0, Color32::BLACK));
        }
    }
}

/// Paints every nebula polygon of the map over the plan and, while a tool is active, takes the pointer: draw clicks, vertex drag,
/// insert and delete, mine placement. Call after the plan canvas, with the rect it was drawn in.
pub fn overlay(ui: &mut egui::Ui, t: &mut Tools, project: &mut Project, id: &str, view: &PlanView, rect: Rect) {
    let Some(map) = maps::merged_view(project, id) else { return };
    let polys: Vec<(String, Vec<[f64; 2]>)> = doc::nebulae(map).iter().map(|n| (doc::nebula_name(n).unwrap_or("").to_string(), doc::nebula_polygon(n))).collect();
    let painter = ui.painter_at(rect);
    let editing = (t.mode == Mode::Edit).then_some(t.picked).flatten();
    for (i, (name, pts)) in polys.iter().enumerate() {
        if editing == Some(i) {
            continue;
        }
        paint_polygon(&painter, view, rect, pts, Style { col: NEBULA, name, closed: true, handles: None });
    }
    if !t.active() {
        return;
    }
    let resp = ui.interact(rect, ui.id().with("t8-overlay"), Sense::click_and_drag());
    let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
    let hover = resp.hover_pos().map(|p| world(view, rect, p));
    let reach = f64::from(GRAB_PX / view.scale.max(1e-6));
    if esc {
        if t.mode == Mode::Edit {
            t.vertex = None;
        } else {
            t.stop();
        }
        t.info = "Stopped.".into();
        return;
    }
    if let Some(ty) = t.mine_armed.clone() {
        if resp.clicked_by(egui::PointerButton::Primary)
            && let Some(p) = resp.interact_pointer_pos()
        {
            let w = snapped(view, world(view, rect, p));
            let r = mines::place(project, id, &ty, [w[0] as f32, w[1] as f32]);
            t.say(r, format!("Placed {ty} at {:.0}, {:.0}.", w[0], w[1]));
            if !ui.input(|i| i.modifiers.shift) {
                t.mine_armed = None;
            }
        }
        return;
    }
    match t.mode {
        Mode::Draw => {
            let col = Color32::from_rgb(255, 210, 120);
            paint_polygon(&painter, view, rect, &t.draft, Style { col, name: "", closed: false, handles: Some(None) });
            if let (Some(h), Some(last)) = (hover, t.draft.last()) {
                painter.line_segment([to_screen(view, rect, *last), to_screen(view, rect, snapped(view, h))], Stroke::new(1.0, col.gamma_multiply(0.6)));
            }
            if resp.clicked_by(egui::PointerButton::Primary)
                && let Some(p) = resp.interact_pointer_pos()
            {
                let w = world(view, rect, p);
                if t.draft.len() >= nebula::MIN_POINTS && nebula::nearest_vertex(&t.draft[..1], w, reach).is_some() {
                    finish_draw(t, project, id);
                } else {
                    t.draft.push(snapped(view, w));
                }
            }
        }
        Mode::Edit => {
            let Some(i) = editing else { return };
            let Some((name, pts)) = polys.get(i) else { return };
            let mut shown = pts.clone();
            if let Some((v, now)) = t.dragging
                && let Some(p) = shown.get_mut(v)
            {
                *p = now;
            }
            paint_polygon(&painter, view, rect, &shown, Style { col: Color32::from_rgb(230, 170, 255), name, closed: true, handles: Some(t.vertex) });
            let press = ui.input(|i| i.pointer.press_origin());
            if resp.drag_started_by(egui::PointerButton::Primary)
                && let Some(v) = press.and_then(|p| nebula::nearest_vertex(pts, world(view, rect, p), reach))
            {
                t.dragging = Some((v, pts[v]));
                t.vertex = Some(v);
            }
            if let Some((v, _)) = t.dragging {
                if let Some(h) = hover {
                    t.dragging = Some((v, snapped(view, h)));
                }
                if resp.drag_stopped() {
                    let to = t.dragging.take().map(|d| d.1).unwrap_or(pts[v]);
                    let r = nebula::move_vertex(project, id, i, v, to);
                    t.say(r, "Point moved.");
                }
            } else if resp.clicked_by(egui::PointerButton::Primary)
                && let Some(p) = resp.interact_pointer_pos()
            {
                let w = world(view, rect, p);
                if let Some(v) = nebula::nearest_vertex(pts, w, reach) {
                    t.vertex = Some(v);
                } else if let Some((after, at)) = nebula::nearest_edge(pts, w, reach) {
                    let r = nebula::insert_vertex(project, id, i, after, snapped(view, at));
                    if t.say(r, "Point added.").is_some() {
                        t.vertex = Some(after + 1);
                    }
                } else {
                    t.vertex = None;
                }
            }
            let del = ui.input(|i| i.key_pressed(egui::Key::Delete));
            if del
                && !ui.ctx().egui_wants_keyboard_input()
                && let Some(v) = t.vertex
            {
                let r = nebula::remove_vertex(project, id, i, v);
                if t.say(r, "Point deleted.").is_some() {
                    t.vertex = None;
                }
            }
        }
        Mode::Off => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tool_is_active_while_drawing_editing_or_armed() {
        let mut t = Tools::default();
        assert!(!t.active());
        t.mode = Mode::Draw;
        assert!(t.active());
        t.stop();
        assert!(!t.active());
        t.mine_armed = Some("Bullet_StarMine_Med".into());
        assert!(t.active());
        t.stop();
        assert!(!t.active());
    }

    #[test]
    fn say_keeps_the_error_or_the_info() {
        let mut t = Tools::default();
        assert_eq!(t.say::<u8>(Err("no".into()), "ok"), None);
        assert_eq!(t.error.as_deref(), Some("no"));
        assert_eq!(t.say(Ok(3), "done"), Some(3));
        assert!(t.error.is_none() && t.info == "done");
    }
}
