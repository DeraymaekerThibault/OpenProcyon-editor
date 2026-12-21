//! The details of the selected point in the 3D view's side panel: its name, a gun mount's gun, firing arc, weapon bank and heading,
//! its position, and "Delete point", so a mount is finished without the Form view. Every change goes through
//! [`ShipView::commit_typed`] (the project's undo stack); the decisions are the pure functions of [`super::place`] and
//! [`super::guns`].

use super::ShipView;
use super::guns::{SWAP_HOVER, gun_choices, mount_gun, swap_lines};
use super::place::{delete_hover, delete_point, move_point, name_lock, rename_point, set_gun, set_heading};
use super::points::{Hardpoint, Kind};
use super::scene::{AXIS_NAMES, axis_color, source_text};
use crate::edit::{Edit, escape};
use bevy_egui::egui;
use serde_json::{Value, json};

/// The ship schema's gun mount (`guns.<mount>`) as a schema of its own, for the generated form's rows of `arc_deg` and `bank`: the
/// engine's `MountDoc` with the ship schema's `$defs`, and a readable title on the two fields this block shows (presentation only).
pub fn mount_schema() -> &'static Value {
    static SCHEMA: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    SCHEMA.get_or_init(|| {
        let ship = crate::project_panel::schema_named("ship.schema.json");
        let target = ship.pointer("/properties/guns/additionalProperties/$ref").cloned().unwrap_or(Value::Null);
        let mut s = json!({"$defs": ship.get("$defs").cloned().unwrap_or(json!({})), "$ref": target});
        let root = crate::form::model::root_object_mut(&mut s);
        if let Some(props) = root.get_mut("properties").and_then(Value::as_object_mut) {
            for (key, title) in [("arc_deg", "Firing arc (degrees)"), ("bank", "Weapon bank")] {
                if let Some(p) = props.get_mut(key).and_then(Value::as_object_mut) {
                    p.insert("title".into(), json!(title));
                }
            }
        }
        s
    })
}

/// The fields of a mount this block draws itself (or leaves to the Form view): hidden in the embedded form.
const DRAWN_HERE: [&str; 4] = ["/gun", "/pos", "/rot", "/parent_layer"];

/// The details block of the selected point `h`.
pub fn show(ui: &mut egui::Ui, view: &mut ShipView, h: &Hardpoint) {
    let locked = view.is_locked(h);
    let lock = name_lock(&view.base, view.facts.as_ref(), h);
    let kind = if h.kind == Kind::Gun { "Gun mount".to_string() } else { capital(&h.kind.title()) };
    // the kind, and the name beside it when it cannot change (tow ends and homing have none to show)
    ui.horizontal_wrapped(|ui| {
        ui.label(egui::RichText::new(kind).strong()).on_hover_text(source_text(h));
        if lock.is_some() && !matches!(h.kind, Kind::TowTower | Kind::TowTowee | Kind::Homing) {
            ui.label(egui::RichText::new(&h.label).strong()).on_hover_text(source_text(h));
        }
    });
    if locked {
        ui.label("Fixed gun: part of the ship. Tick \"Edit fixed guns\" below to change it.");
    }
    ui.add_enabled_ui(!locked, |ui| {
        match &lock {
            Some(why) if !matches!(h.kind, Kind::TowTower | Kind::TowTowee | Kind::Homing | Kind::Boarding) => {
                ui.weak(why);
            }
            Some(_) => {}
            None => name_row(ui, view, h),
        }
        if h.kind == Kind::Gun {
            gun_row(ui, view, h);
            mount_form(ui, view, h);
        }
        position_rows(ui, view, h);
        delete_row(ui, view, h);
    });
}

/// An sRGB triple as an egui colour.
fn rgb([r, g, b]: [f32; 3]) -> egui::Color32 {
    egui::Color32::from_rgb((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8)
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

/// Commits `edits` as one step named `label`; a refusal goes to the status line. Returns whether the edits were made.
fn commit(view: &mut ShipView, label: String, edits: Vec<Edit>, typing: bool) -> bool {
    if edits.is_empty() {
        return false;
    }
    match view.commit_typed(label, edits, typing) {
        Ok(_) => true,
        Err(e) => {
            view.status = e;
            false
        }
    }
}

/// The id of the Name box of point `label` (tests type into it).
pub fn name_box_id(kind: Kind, label: &str) -> egui::Id {
    egui::Id::new(("ship3d rename", kind.title(), label))
}

/// Name: a box and "Rename" (Enter too), for a point [`name_lock`] lets be renamed.
fn name_row(ui: &mut egui::Ui, view: &mut ShipView, h: &Hardpoint) {
    let key = name_box_id(h.kind, &h.label).with("text");
    let mut text: String = ui.data(|d| d.get_temp(key)).unwrap_or_else(|| h.label.clone());
    let refusal = match rename_point(&view.ship, &view.base, view.facts.as_ref(), h, &text) {
        Ok(e) if e.is_empty() => Some("Type a new name in the box first.".to_string()),
        Ok(_) => None,
        Err(e) => Some(e),
    };
    let mut go = false;
    ui.horizontal(|ui| {
        ui.label("Name").on_hover_text("The point's name in the ship's file (a gun mount's key under guns)");
        let r = ui.add(egui::TextEdit::singleline(&mut text).id(name_box_id(h.kind, &h.label)).desired_width(120.0));
        if r.changed() {
            ui.data_mut(|d| d.insert_temp(key, text.clone()));
        }
        go = crate::layout::add_unless(ui, refusal.as_deref(), egui::Button::new("Rename")).clicked() || (crate::layout::entered(ui, &r) && refusal.is_none());
    });
    // a name typed that cannot be used says why in sight
    if text.trim() != h.label
        && let Some(why) = &refusal
    {
        ui.colored_label(crate::theme::WARNING, why);
    }
    if go && let Ok(edits) = rename_point(&view.ship, &view.base, view.facts.as_ref(), h, &text) {
        let new = text.trim().to_string();
        if commit(view, format!("Rename {} to {new}", h.label), edits, false) {
            view.status = format!("Renamed {} to {new}", h.label);
            view.selected = Some((h.kind, new));
            ui.data_mut(|d| d.remove_temp::<String>(key));
        }
    }
}

/// The mount's bank as the engine gives it, in the bank's colour in the view, and the other mounts of the bank; or why the engine
/// cannot tell.
fn bank_line(ui: &mut egui::Ui, view: &ShipView, h: &Hardpoint) {
    let stated = view.ship.pointer(&format!("/guns/{}/bank", escape(&h.label))).is_some_and(|b| !b.is_null());
    match view.banks() {
        Ok(_) => {
            let Some(bank) = view.bank_of(&h.label) else { return };
            let mates: Vec<String> = view.bank_mates(&h.label).into_iter().filter(|m| *m != h.label).collect();
            let how = if stated { "as the game reads it" } else { "no bank given: the weapon-panel slot the game picks" };
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(rgb(super::scene::bank_color(bank)), format!("Bank {bank}"))
                    .on_hover_text("The mount's bank as the engine's loader gives it (authoring::effective_banks). Its gun spheres in the view have this colour.");
                ui.weak(format!("({how})"));
            });
            if !mates.is_empty() {
                ui.label(format!("Same bank: {}", mates.join(", ")));
            }
        }
        Err(why) => {
            ui.weak(format!("Bank unknown: {why}"));
        }
    }
}

/// The findings of the last mod check at `pointer` of the ship, in their level's colour.
fn notes_at(ui: &mut egui::Ui, view: &ShipView, pointer: &str) {
    for n in view.notes.iter().filter(|n| n.pointer == pointer) {
        let colour = if n.level == openprocyon::authoring::Level::Error { crate::theme::DANGER } else { crate::theme::WARNING };
        ui.colored_label(colour, &n.message);
    }
}

/// Gun: the picker, fitting the gun on this mount or on its whole bank, then the chosen gun's mount type and what the Arms screen lets
/// a player do with it.
fn gun_row(ui: &mut egui::Ui, view: &mut ShipView, h: &Hardpoint) {
    let current = mount_gun(&view.ship, &h.label).unwrap_or("").to_string();
    bank_line(ui, view, h);
    let mates = view.bank_fit(&h.label);
    let whole = view.whole_bank && mates.len() > 1;
    ui.horizontal(|ui| {
        let label = if current.is_empty() { egui::RichText::new("Gun *").color(crate::theme::WARNING) } else { egui::RichText::new("Gun") };
        ui.label(label).on_hover_text("The gun fitted on this mount, from the guns table (your game's and the mod's). Key: gun");
        let fits = if current.is_empty() { vec![] } else { view.swap_candidates(&current) };
        if let Some(g) = gun_picker(ui, egui::Id::new(("ship3d gun", &h.label)), &current, &view.guns, &view.guns_base, &fits) {
            let (undo, edits) = match (whole, view.bank_of(&h.label)) {
                (true, Some(bank)) => (format!("Fit {g} on bank {bank}"), mates.iter().map(|m| set_gun(m, &g)).collect()),
                _ => (format!("Fit {g} on {}", h.label), vec![set_gun(&h.label, &g)]),
            };
            commit(view, undo, edits, false);
        }
    });
    if mates.len() > 1 {
        ui.horizontal(|ui| {
            ui.label("Fit on").on_hover_text("The Arms screen swaps the gun of a whole bank at once");
            ui.radio_value(&mut view.whole_bank, true, format!("whole bank ({} mounts)", mates.len()));
            ui.radio_value(&mut view.whole_bank, false, "this mount");
        });
    }
    if current.is_empty() {
        ui.colored_label(crate::theme::WARNING, "Required: pick the gun this mount carries.");
    } else {
        gun_lines(ui, view, &current);
    }
    // the findings about the mount as a whole (a key it lacks) and about its gun (a bank of mixed guns)
    notes_at(ui, view, &format!("/guns/{}", escape(&h.label)));
    notes_at(ui, view, &format!("/guns/{}/gun", escape(&h.label)));
}

/// The mount type and the swap line of `gun` on the view's ship, or that the guns table has no such gun.
pub fn gun_lines(ui: &mut egui::Ui, view: &ShipView, gun: &str) {
    let guns = &view.guns;
    match swap_lines(guns, gun, &view.swap_candidates(gun)) {
        Some((kind, swap)) => {
            ui.label(kind).on_hover_text("The gun's own Mount Type, from the guns table. Light, medium, heavy and the rest are the gun's, not the mount's: the mount takes the size of the gun fitted on it.");
            ui.label(swap).on_hover_text(SWAP_HOVER);
        }
        None if guns.is_null() => {}
        None => {
            ui.colored_label(crate::theme::WARNING, format!("{gun} is not in the guns table."));
        }
    }
}

/// The heading of the gun picker's first group: the guns the engine swaps for the mount's gun on the Arms screen.
pub const FITS_MOUNT: &str = "Fit this mount";

/// A [`crate::picker`] of the guns grouped by mount type, the guns in `fits` first under [`FITS_MOUNT`]; the mod's own guns read
/// "(added)", those it changes "(changed)", and the filter matches the mount type too. Returns the gun picked this frame.
pub fn gun_picker(ui: &mut egui::Ui, id: egui::Id, current: &str, guns: &Value, base: &Value, fits: &[String]) -> Option<String> {
    let text = if current.is_empty() { "(pick a gun)" } else { current };
    let empty = "No guns table: open a mod, or import your game.";
    let picker = crate::picker::Picker::new(id).width(150.0).hint("filter by name or mount type").empty(empty);
    let (_, chosen) = picker.show(ui, text, current, || gun_items(guns, base, fits));
    chosen.filter(|g| g != current)
}

/// The rows of [`gun_picker`]: the guns in `fits` under [`FITS_MOUNT`] first, then the others under their mount type.
pub fn gun_items(guns: &Value, base: &Value, fits: &[String]) -> Vec<crate::picker::Item> {
    let mut items: Vec<crate::picker::Item> = gun_choices(guns, base)
        .into_iter()
        .map(|c| {
            let group = if fits.contains(&c.name) {
                FITS_MOUNT
            } else if c.mount_type.is_empty() {
                "(no mount type)"
            } else {
                &c.mount_type
            };
            crate::picker::Item::tagged(&c.name, c.tag).group(group).keywords(&c.mount_type)
        })
        .collect();
    items.sort_by_key(|i| i.group != FITS_MOUNT);
    items
}

/// Firing arc and weapon bank: the generated form's own rows for the mount (badges, Reset and typing as in the Form view).
fn mount_form(ui: &mut egui::Ui, view: &mut ShipView, h: &Hardpoint) {
    let ptr = format!("/guns/{}", escape(&h.label));
    let entry = view.ship.pointer(&ptr).cloned().unwrap_or_else(|| json!({}));
    let base = view.base.pointer(&ptr).cloned();
    let hidden: Vec<String> = DRAWN_HERE.iter().map(|s| s.to_string()).collect();
    // the last check's findings about the mount's own fields (a bank written "3"), under the field they name
    let mut notes: Vec<crate::form::FieldNote> = view
        .notes
        .iter()
        .filter_map(|n| Some(crate::form::FieldNote { pointer: n.pointer.strip_prefix(&ptr)?.to_string(), ..n.clone() }))
        .filter(|n| n.pointer.starts_with('/') && n.pointer != "/gun")
        .collect();
    if entry.get("arc_deg").is_none() && base.as_ref().and_then(|b| b.get("arc_deg")).is_none() {
        notes.push(crate::form::FieldNote {
            pointer: "/arc_deg".into(),
            level: openprocyon::authoring::Level::Warning,
            message: "Required: a gun mount needs a firing arc.".into(),
        });
    }
    let ctx = crate::form::FormCtx {
        base: base.as_ref(),
        findings: &notes,
        focus: None,
        hidden: &hidden,
        refs: None,
        add_elsewhere: &[],
        read_only: false,
        removes_inherited: false,
        import_model: None,
        derived: &[],
    };
    let (edits, typing) = crate::form::show_typed(ui, mount_schema(), &entry, &ctx, egui::Id::new(("ship3d mount form", &view.ship_id, &h.label)));
    let edits: Vec<Edit> = edits.into_iter().map(|e| Edit { pointer: format!("{ptr}{}", e.pointer), ..e }).collect();
    commit(view, format!("Edit {}", h.label), edits, typing);
}

/// Position as three boxes in ship terms (coloured as the arrows in the view), and a gun mount's heading in degrees.
fn position_rows(ui: &mut egui::Ui, view: &mut ShipView, h: &Hardpoint) {
    // the legend of the handles in the view, in their colours
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.label("Arrows:").on_hover_text("Drag an arrow of the selected point in the view to move it along that line only: the up arrow lifts it above the hull or sinks it below. Seen from straight above, the up arrow points at you: turn the view to the side to drag it.");
        for (axis, name) in AXIS_NAMES.iter().enumerate() {
            ui.colored_label(rgb(axis_color(axis)), *name);
        }
        if h.kind == Kind::Gun {
            ui.label("; the ring turns it.");
        }
    });
    let mut pos = h.pos;
    let mut changed = false;
    egui::Grid::new(("ship3d position", h.kind.title(), &h.label)).num_columns(2).show(ui, |ui| {
        for (axis, name) in AXIS_NAMES.iter().enumerate() {
            ui.colored_label(rgb(axis_color(axis)), capital(name)).on_hover_text(format!(
                "{} of the ship's frame: the {} number of pos (x starboard, y forward, z up). Drag the box or type.",
                capital(name),
                ["first", "second", "third"][axis]
            ));
            let r = ui.add(egui::DragValue::new(&mut pos[axis]).speed(0.05).max_decimals(3).update_while_editing(false));
            changed |= r.changed();
            ui.end_row();
        }
        if h.kind == Kind::Gun {
            let mut deg = h.rot.map_or(0.0, |r| r[0].to_degrees());
            ui.label("Heading").on_hover_text("Degrees the mount turns from facing forward; positive turns to port. Stored as radians, the first number of rot.");
            let r = ui.add(egui::DragValue::new(&mut deg).speed(1.0).max_decimals(1).suffix(" degrees").update_while_editing(false));
            if r.changed() {
                match set_heading(&view.ship, h, deg, (view.picked_gun(), view.new_arc)) {
                    Ok(e) => _ = commit(view, format!("Turn {}", h.label), e, true),
                    Err(e) => view.status = e,
                }
            }
            ui.end_row();
        }
    });
    if changed {
        match move_point(&view.ship, view.facts.as_ref(), h, pos, (view.picked_gun(), view.new_arc)) {
            Ok(e) => _ = commit(view, format!("Move {}", h.label), e, true),
            Err(e) => view.status = e,
        }
    }
}

/// "Delete point": one undo step, greyed out with the reason when the point cannot be deleted.
fn delete_row(ui: &mut egui::Ui, view: &mut ShipView, h: &Hardpoint) {
    let result = delete_point(&view.ship, &view.base, view.facts.as_ref(), h);
    let why = result.as_ref().err().cloned();
    if crate::layout::add_unless(ui, why.as_deref(), egui::Button::new("Delete point")).on_hover_text(delete_hover(h)).clicked()
        && let Ok(edits) = result
        && commit(view, format!("Delete {} {}", h.kind.title(), h.label), edits, false)
    {
        view.status = format!("Deleted {} {}", h.kind.title(), h.label);
        view.selected = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_guns_that_fit_the_mount_come_first_then_the_mount_types_in_table_order() {
        let guns = json!({"Gun_L": {"Mount Type": "Light Mount"}, "Gun_M": {"Mount Type": "Medium Mount"}, "Gun_M2": {"Mount Type": "Medium Mount"}, "Gun_X": {}});
        let items = gun_items(&guns, &json!({"Gun_L": {"Mount Type": "Light Mount"}}), &["Gun_M".into(), "Gun_M2".into()]);
        let rows: Vec<(&str, &str)> = items.iter().map(|i| (i.label.as_str(), i.group.as_str())).collect();
        assert_eq!(rows, [("Gun_M (added)", FITS_MOUNT), ("Gun_M2 (added)", FITS_MOUNT), ("Gun_L", "Light Mount"), ("Gun_X (added)", "(no mount type)")]);
        assert_eq!(crate::picker::filter(&items, "light").len(), 1, "the filter matches the mount type");
    }
}
