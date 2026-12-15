//! The egui side of the 3D ship view: the controls on the right and the central area where the Bevy camera draws. The central area
//! is only a transparent rect that records the pointer for `scene`; nothing here edits `ship.json` except through
//! [`ShipView::commit`].

use super::points::{Hardpoint, Kind, section_for_layer};
use super::{ShipView, load};
use bevy::math::Vec2;
use bevy_egui::egui;
use std::path::Path;

/// Height of the status area: room for about two wrapped lines, scrolling beyond that.
const STATUS_HEIGHT: f32 = 44.0;

/// Called while another tab is shown: the 3D camera switches off.
pub fn hidden(view: &mut ShipView) {
    view.input = Default::default();
    view.hover_label = None;
    view.handle_labels.clear();
}

fn v2(p: egui::Pos2) -> Vec2 {
    Vec2::new(p.x, p.y)
}

/// The central area: reserves the rect, records the pointer for the 3D systems and paints the hovered point's label.
pub fn central(ui: &mut egui::Ui, view: &mut ShipView) {
    let rect = ui.available_rect_before_wrap();
    let response = ui.allocate_rect(rect, egui::Sense::click_and_drag());
    let pointer = ui.input(|i| i.pointer.latest_pos());
    let over = response.hovered() || response.dragged() || response.is_pointer_button_down_on();
    let (pressed, down, released, scroll) = ui.input(|i| {
        (i.pointer.button_pressed(egui::PointerButton::Primary), i.pointer.primary_down(), i.pointer.button_released(egui::PointerButton::Primary), i.smooth_scroll_delta.y)
    });
    let orbit = response.dragged_by(egui::PointerButton::Secondary) || response.dragged_by(egui::PointerButton::Middle);
    view.input = super::ViewInput {
        rect: Some((v2(rect.min), v2(rect.max))),
        pixels_per_point: ui.ctx().pixels_per_point(),
        hover: pointer.filter(|_| over).map(v2),
        primary_pressed: pressed && response.hovered(),
        primary_down: down,
        primary_released: released,
        orbit_drag: if orbit { Vec2::new(response.drag_delta().x, response.drag_delta().y) } else { Vec2::ZERO },
        scroll: if response.hovered() { scroll } else { 0.0 },
    };
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        view.armed = None;
    }
    if view.armed.is_some() && response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
    } else if view.hovered_handle.is_some() && response.hovered() {
        ui.ctx().set_cursor_icon(if down { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
    }
    // the names of the selected point's handles at their tips, in their colours
    for (at, text, [r, g, b]) in &view.handle_labels {
        if !rect.contains(egui::pos2(at.x, at.y)) {
            continue;
        }
        let color = egui::Color32::from_rgb((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8);
        let galley = ui.painter().layout_no_wrap(text.clone(), egui::FontId::proportional(12.0), color);
        let r = egui::Rect::from_min_size(egui::pos2(at.x + 4.0, at.y - 8.0), galley.size()).expand(2.0);
        ui.painter().rect_filled(r, 3.0, egui::Color32::from_black_alpha(150));
        ui.painter().galley(egui::pos2(at.x + 4.0, at.y - 8.0), galley, color);
    }
    if let Some((at, text)) = &view.hover_label {
        let galley = ui.painter().layout_no_wrap(text.clone(), egui::FontId::proportional(13.0), egui::Color32::WHITE);
        let r = egui::Rect::from_min_size(egui::pos2(at.x, at.y), galley.size()).expand(3.0);
        ui.painter().rect_filled(r, 3.0, egui::Color32::from_black_alpha(190));
        ui.painter().galley(egui::pos2(at.x, at.y), galley, egui::Color32::WHITE);
    }
}

/// The controls: load a ship, the point list, add buttons, what the pointer is over. They scroll as a whole when the window is too
/// low for them (the panel then stops at the problems drawer instead of running under it), and the point list takes the height left.
pub fn controls(ui: &mut egui::Ui, view: &mut ShipView) {
    let full = ui.available_height();
    egui::ScrollArea::vertical().id_salt("ship3d_controls").auto_shrink([false, false]).show(ui, |ui| controls_body(ui, view, full));
}

/// [`controls`] inside its scroll area; `full` is the panel's height.
fn controls_body(ui: &mut egui::Ui, view: &mut ShipView, full: f32) {
    ui.heading("3D ship");
    // a ship of the project or the import, or the path of a ship folder, a ship.json or a .glb typed in the filter box
    let text = if view.ship_id.is_empty() { "Load a ship...".to_string() } else { view.ship_id.clone() };
    let picker = crate::picker::Picker::new(egui::Id::new("ship3d-load")).width(ui.available_width().max(40.0)).hint("ship id, or a file path").typed("load this");
    let ids = view.ship_ids.clone();
    let (r, picked) = picker.show(ui, &text, &view.ship_id.clone(), || ids.iter().map(crate::picker::Item::new).collect());
    r.on_hover_text("Load a ship: one of the open mod or the import, or type the path of a ship folder (ship.json and model.glb), a ship.json or a .glb");
    if let Some(p) = picked {
        // a listed ship is an id whatever its spelling (a dot in it is no file extension); typed text is an id or a path
        if view.ship_ids.contains(&p) || super::looks_like_id(&p) {
            // looked up in the open mod and the import by the caller, which has the project
            view.load_id = Some(p.trim().to_string());
        } else {
            match load(Path::new(p.trim())) {
                Ok(l) => {
                    view.status = format!("Loaded {} ({})", l.ship_id, super::layers_summary(l.facts.as_ref(), &l.backdrop));
                    view.set(l);
                }
                Err(e) => view.status = e,
            }
        }
    }
    // A fixed-height area: the text may wrap to any number of lines without moving the controls below it.
    egui::ScrollArea::vertical().id_salt("ship3d_status").max_height(STATUS_HEIGHT).auto_shrink([false, false]).show(ui, |ui| {
        if let Some(line) = view.mode_line() {
            ui.colored_label(ui.visuals().strong_text_color(), line);
        }
        if !view.status.is_empty() {
            ui.label(&view.status);
        }
    });
    ui.label("Orbit: right or middle drag. Zoom: wheel. Click a point to select it.");
    ui.separator();
    ui.label(format!("Ship {}", if view.ship_id.is_empty() { "(none)" } else { &view.ship_id }));
    // The gun and arc of a new mount, picked before "Add gun" (which is refused until a gun is picked).
    if !view.ship_id.is_empty() {
        new_mount(ui, view);
    }
    add_control(ui, view);
    ui.separator();
    view.refresh_banks();
    let all = view.points();
    visibility(ui, view, &all);
    let points = view.shown();
    let selected = view.selected.as_ref().and_then(|(k, l)| points.iter().find(|h| h.kind == *k && h.label == *l)).cloned();
    ui.add(egui::TextEdit::singleline(&mut view.list_filter).hint_text("filter the points by name or kind").desired_width(f32::INFINITY));
    // The list takes what the panel has left above the rows below it (about 4, and the selected point's details as tall as they were
    // last frame), never less than 3 rows, never more than its rows.
    let details_key = egui::Id::new("ship3d details height");
    let details_h: f32 = if selected.is_some() { ui.data(|d| d.get_temp(details_key)).unwrap_or(0.0) } else { 0.0 };
    let used = ui.cursor().top() - ui.max_rect().top();
    let row = ui.spacing().interact_size.y + ui.spacing().item_spacing.y;
    let items = point_items(view, &points);
    let rows = crate::picker::filter(&items, &view.list_filter);
    let need = (rows.len() + crate::picker::groups(&items, &rows).len() + 1) as f32 * row;
    let list_h = (full - used - details_h - 4.0 * row).clamp(3.0 * row, 260.0).min(need.max(3.0 * row));
    // a point selected elsewhere (a click in the view, a point just placed or renamed) is scrolled into the list's sight, again when
    // the list's height changes under it (its details just appeared below)
    let seen_key = egui::Id::new("ship3d list selection");
    let shown_sel = (view.selected.as_ref().map(|(k, l)| format!("{}: {l}", k.title())), list_h.round() as i32);
    let fresh = ui.data(|d| d.get_temp::<(Option<String>, i32)>(seen_key)) != Some(shown_sel.clone());
    ui.data_mut(|d| d.insert_temp(seen_key, shown_sel));
    let current = view.selected.as_ref().map(|(k, l)| point_id(*k, l));
    let list = crate::picker::Picker::new(egui::Id::new("ship3d_points")).empty("No points: add one above, or show the kinds hidden.");
    let clicked = list.list(ui, &items, &view.list_filter, current.as_deref(), crate::picker::Height::Fill(list_h), |item, r| {
        if fresh && current.as_deref() == Some(item.id.as_str()) {
            r.scroll_to_me(None);
        }
    });
    if let Some(h) = clicked.and_then(|id| points.iter().find(|h| point_id(h.kind, &h.label) == id)) {
        view.selected = Some((h.kind, h.label.clone()));
    }
    if let Some(h) = selected {
        ui.separator();
        let top = ui.cursor().top();
        super::details::show(ui, view, &h);
        let height = ui.cursor().top() - top;
        ui.data_mut(|d| d.insert_temp(details_key, height));
    }
    let fixed = super::guns::fixed_mounts(&view.ship, &view.guns);
    let effect = "Drawn with the hull; their points are picked but not dragged.";
    fixed_guns_section(ui, "ship-fixed-guns", &fixed, &mut view.show_fixed, effect, "Drag the mounts of the fixed guns too, like any other point");
    ui.checkbox(&mut view.show_damage, "Show damage variants")
        .on_hover_text("Damaged copies of sections (...Damage_...) are not part of the hull the engine uses; drawn faint, never pickable.");
    ui.separator();
    if let Some(layer) = view.hovered_layer.and_then(|i| view.facts.as_ref()?.layers.get(i)) {
        ui.label(format!("Layer {}", layer.name));
        match section_for_layer(&view.ship, &layer.name) {
            Some((label, s)) => {
                ui.label(format!("Section {label}: {}", serde_json::to_string(s).unwrap_or_default()));
            }
            None => {
                ui.label("No section of the ship names this layer: the game works one out.").on_hover_text("No `sections` entry names this layer (the engine derives one)");
            }
        }
    }
}

/// The gun and the firing arc the next mount placed with "Add gun" gets, so it is placed complete: "Add gun" stays off until a gun
/// is picked. Moving a mount only the model has takes them too (`place::move_point`).
fn new_mount(ui: &mut egui::Ui, view: &mut ShipView) {
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.label("A new mount gets:").on_hover_text("Used when \"Add\" places a gun, and when a mount only the model has is moved (it becomes a whole mount in the ship's file).");
        // a gun no longer in the table (deleted, or another mod's) reads as unpicked
        let picked = view.picked_gun().to_string();
        ui.horizontal(|ui| {
            ui.label("Gun").on_hover_text("The gun fitted on the new mount (key: gun). Pick one before adding a gun: the game refuses a mount without a gun.");
            if let Some(g) = super::details::gun_picker(ui, egui::Id::new("ship3d new mount gun"), &picked, &view.guns, &view.guns_base, &[]) {
                view.new_gun = g;
            }
        });
        if !picked.is_empty() {
            super::details::gun_lines(ui, view, &picked);
        }
        ui.horizontal(|ui| {
            ui.label("Firing arc (degrees)")
                .on_hover_text("The width of the firing arc, centred on the mount's heading (key: arc_deg). It starts at the arc of the ship's last mount.");
            ui.add(egui::DragValue::new(&mut view.new_arc).speed(1.0).range(0.0..=360.0).max_decimals(1));
        });
    });
}

/// The ship's fixed guns (mounts whose gun has a `Non-Selectable` mount type), read-only, and the switch "Edit fixed guns": one
/// component for the Ships form (`effect`: left out of Guns below) and the 3D view (drawn, not dragged). `salt` keeps the header's
/// open state apart; `hover` says what the switch does there.
pub fn fixed_guns_section(ui: &mut egui::Ui, salt: &str, fixed: &[(String, String)], edit: &mut bool, effect: &str, hover: &str) {
    if fixed.is_empty() {
        return;
    }
    egui::CollapsingHeader::new(format!("Fixed guns ({})", fixed.len())).id_salt(salt).default_open(false).show(ui, |ui| {
        ui.weak(format!("Part of the ship: their mount type is Non-Selectable, so players cannot change them in the game. {effect}"));
        for (label, gun) in fixed {
            ui.label(format!("{label}: {gun}"));
        }
    });
    ui.checkbox(edit, "Edit fixed guns").on_hover_text(hover);
}

/// "Add [kind]": one button that arms a click on the hull, and the kind it places beside it. The new point gets a free name (renamed
/// afterwards in its details); picking another kind while armed arms that one.
fn add_control(ui: &mut egui::Ui, view: &mut ShipView) {
    ui.horizontal(|ui| {
        let kind = view.add_kind;
        let armed = view.armed.as_ref().is_some_and(|a| a.kind == kind);
        let refusal = view.add_refusal(kind);
        let hover = format!("Then click on the hull to place {} there (Esc stops)", kind.noun());
        if crate::layout::add_unless(ui, refusal.as_deref(), egui::Button::selectable(armed, "Add")).on_hover_text(hover).clicked() {
            view.arm((!armed).then_some(kind));
        }
        egui::ComboBox::from_id_salt("ship3d add kind").selected_text(kind.title()).show_ui(ui, |ui| {
            for k in Kind::on_ships() {
                ui.selectable_value(&mut view.add_kind, k, k.title()).on_hover_text(capital(&k.noun()));
            }
        });
        // another kind picked while placing: that kind is placed instead, unless it cannot be added now
        if view.add_kind != kind && view.armed.is_some() {
            let next = view.add_kind;
            view.arm(view.add_refusal(next).is_none().then_some(next));
        }
    });
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

/// Which kinds of point are drawn and listed: a box per kind the ship has, "Only <kind>" (the selected point's), "Show all", and
/// "Hide labels".
fn visibility(ui: &mut egui::Ui, view: &mut ShipView, all: &[Hardpoint]) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for kind in Kind::on_ships().into_iter().filter(|k| all.iter().any(|h| h.kind == *k)) {
            let mut on = !view.hidden.contains(&kind);
            if ui.checkbox(&mut on, kind.title()).on_hover_text(format!("Draw and list {}s", kind.title())).changed() {
                view.set_shown(kind, on);
            }
        }
    });
    ui.horizontal_wrapped(|ui| {
        let only = view.selected.as_ref().map(|(k, _)| k.title());
        let text = format!("Only {}", only.as_deref().unwrap_or("the selected kind"));
        if ui.add_enabled(only.is_some(), egui::Button::new(text)).on_hover_text("Hide every kind but the selected point's").clicked() {
            view.isolate_selected();
        }
        if ui.add_enabled(!view.hidden.is_empty(), egui::Button::new("Show all")).clicked() {
            view.hidden.clear();
        }
        ui.checkbox(&mut view.hide_labels, "Hide labels").on_hover_text("Draw no names in the view: neither the arrows' nor the one of the point under the pointer");
    });
}

/// The id of a point's row in the list: its kind and its name, as points of two kinds may share a name.
fn point_id(kind: Kind, label: &str) -> String {
    format!("{}: {label}", kind.title())
}

/// The point list's rows: each point (its name) under its kind's heading, a gun mount with its bank; the filter matches the kind and
/// the name ([`point_id`]).
fn point_items(view: &ShipView, points: &[Hardpoint]) -> Vec<crate::picker::Item> {
    points
        .iter()
        .map(|h| {
            let bank = (h.kind == Kind::Gun).then(|| view.bank_of(&h.label)).flatten();
            let item = crate::picker::Item::new(point_id(h.kind, &h.label)).label(&h.label).group(h.kind.title()).keywords(&h.label);
            match bank {
                Some(b) => item.badge(format!("bank {b}")),
                None => item,
            }
        })
        .collect()
}
