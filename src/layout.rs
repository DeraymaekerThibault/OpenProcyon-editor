//! Small layout helpers that keep controls where they are: things that come and go (a status message, an "(unsaved)" mark, a form)
//! keep their space, so a click aimed at a button never lands on what moved into its place.

use bevy_egui::egui::{self, Color32};

/// The status line (error or info). It always takes one line of height, empty or not, and is cut with "..." when long (the whole text
/// on hover), so that what is below it does not jump when a message comes or goes.
pub fn status_line(ui: &mut egui::Ui, text: &str, colour: Option<Color32>) {
    let mut rich = egui::RichText::new(text);
    if let Some(c) = colour {
        rich = rich.color(c);
    }
    status_line_parts(ui, &[rich]);
}

/// [`status_line`] of several pieces in a row, each with its own colour (the Maps tab's mode line: what a click does, then the last
/// message). One line of height always, cut with "..." when long; the whole text on hover.
pub fn status_line_parts(ui: &mut egui::Ui, parts: &[egui::RichText]) {
    let height = ui.text_style_height(&egui::TextStyle::Body);
    ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), height), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        let mut job = egui::text::LayoutJob::default();
        for p in parts {
            p.clone().append_to(&mut job, ui.style(), egui::FontSelection::Default, egui::Align::Center);
        }
        let whole: String = parts.iter().map(|p| p.text()).collect();
        ui.add(egui::Label::new(job).truncate()).on_hover_text(whole);
    });
}

/// Draws `add` (a combo box with `.width(width).truncate()`) in a block of exactly `width`: the combo box cuts its selected text to
/// the width it is given, so a longer label cannot widen it and push what follows.
pub fn fixed_width<R>(ui: &mut egui::Ui, width: f32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let size = egui::vec2(width, ui.spacing().interact_size.y);
    ui.allocate_ui_with_layout(size, egui::Layout::left_to_right(egui::Align::Center), add).inner
}

/// Draws `add` in all of the space `ui` has left, at that width exactly: a row that does not wrap is cut at the edge instead of
/// widening `ui` (a side panel grows to fit what it holds, which would narrow what is beside it and move it).
pub fn fixed_column<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let rect = ui.available_rect_before_wrap();
    ui.allocate_rect(rect, egui::Sense::hover());
    let mut col = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::top_down(egui::Align::Min)));
    col.set_clip_rect(rect.intersect(ui.clip_rect()));
    add(&mut col)
}

/// Whether Enter was pressed in the text field `r` this frame (the field lost focus to Enter). A "new name" box adds its entry on it.
pub fn entered(ui: &egui::Ui, r: &egui::Response) -> bool {
    r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
}

/// `title`, then "(unsaved)" when `dirty`. The mark's space is kept when it is not shown, so what follows in the row stays put.
pub fn title_with_unsaved(ui: &mut egui::Ui, title: impl Into<egui::WidgetText>, dirty: bool) {
    ui.label(title);
    let builder = if dirty { egui::UiBuilder::new() } else { egui::UiBuilder::new().invisible() };
    ui.scope_builder(builder, |ui| ui.label("(unsaved)"));
}

/// Draws `add` when `show`, in a block that is never shorter than the tallest it has been (`height` remembers it): showing or
/// hiding the content leaves everything below where it was (after the first time it was shown).
pub fn reserved(ui: &mut egui::Ui, height: &mut f32, show: bool, add: impl FnOnce(&mut egui::Ui)) {
    let keep = *height;
    let r = ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), keep), egui::Layout::top_down(egui::Align::Min), |ui| {
        ui.set_min_height(keep);
        if show {
            add(ui);
        }
    });
    *height = height.max(r.response.rect.height());
}

/// The width of a toolbar group's name ([`group_row`]): wide enough for "Selection", so the groups' controls line up.
pub const GROUP_NAME_W: f32 = 64.0;

/// One group of a toolbar: its `name` in weak text in a column of [`GROUP_NAME_W`] (`hover` says what the group is for), then the
/// group's controls, which wrap under each other when the row is too narrow.
pub fn group_row<R>(ui: &mut egui::Ui, name: &str, hover: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.horizontal(|ui| {
        let size = egui::vec2(GROUP_NAME_W, ui.spacing().interact_size.y);
        ui.allocate_ui_with_layout(size, egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_size(size);
            ui.weak(name).on_hover_text(hover);
        });
        ui.horizontal_wrapped(add).inner
    })
    .inner
}

/// `widget`, greyed out while `why_not` is given: then hovering it shows that text, which says in plain words what to do to enable
/// it. No control is disabled without a reason.
pub fn add_unless(ui: &mut egui::Ui, why_not: Option<&str>, widget: impl egui::Widget) -> egui::Response {
    let r = ui.add_enabled(why_not.is_none(), widget);
    match why_not {
        Some(why) => r.on_disabled_hover_text(why),
        None => r,
    }
}

/// [`add_unless`] for the usual case: disabled unless `ok`, with `why_not` as the reason.
pub fn add_if(ui: &mut egui::Ui, ok: bool, why_not: &str, widget: impl egui::Widget) -> egui::Response {
    add_unless(ui, (!ok).then_some(why_not), widget)
}

/// A searchable pick list: a combo box showing `text`, `width` wide; opened, a filter box (`hint`, focused when the list opens) above
/// a scrolled list that `list` draws for the filter typed (its third argument: Enter was pressed in the filter box this frame). What
/// `list` returns is the pick of this frame, which closes the list; the filter is forgotten when the list closes. Returns the combo
/// box's response (for hover text) and the pick. The gun picker of the 3D ship view and the Play-test tab's map and ship use it.
pub fn search_combo(
    ui: &mut egui::Ui,
    id: egui::Id,
    text: impl Into<egui::WidgetText>,
    width: f32,
    hint: &str,
    list: impl FnOnce(&mut egui::Ui, &str, bool) -> Option<String>,
) -> (egui::Response, Option<String>) {
    let filter_key = id.with("filter");
    let open_key = id.with("open");
    let mut filter: String = ui.data(|d| d.get_temp(filter_key)).unwrap_or_default();
    let was_open: bool = ui.data(|d| d.get_temp(open_key)).unwrap_or(false);
    let mut chosen = None;
    // The filter box is inside the popup: the default `CloseOnClick` would close it on a click in the box; a pick closes it.
    let r =
        egui::ComboBox::from_id_salt(id).selected_text(text).width(width).truncate().close_behavior(egui::containers::PopupCloseBehavior::CloseOnClickOutside).show_ui(ui, |ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut filter).hint_text(hint).desired_width(width.max(200.0)));
            if !was_open {
                r.request_focus();
            }
            let enter = entered(ui, &r);
            egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                chosen = list(ui, &filter, enter);
            });
            if chosen.is_some() {
                ui.close();
            }
        });
    let open = r.inner.is_some() && chosen.is_none();
    ui.data_mut(|d| {
        d.insert_temp(open_key, open);
        d.insert_temp(filter_key, if open { filter } else { String::new() });
    });
    (r.response, chosen)
}

/// A button with a fixed id, so tests and focus code can find it again across frames. It is drawn like egui's own button (padding,
/// height, fill, hover outline, corner radius from the style); `selected` draws it like a selected `Button::selectable`, and
/// `text_color` overrides the text (a refused action is drawn in the weak text colour, with its reason as hover text).
pub fn id_button(ui: &mut egui::Ui, id: egui::Id, text: &str, selected: bool, text_color: Option<Color32>) -> egui::Response {
    let pad = ui.spacing().button_padding;
    let font = egui::TextStyle::Button.resolve(ui.style());
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, Color32::PLACEHOLDER);
    let size = (galley.size() + pad * 2.0).max(egui::vec2(0.0, ui.spacing().interact_size.y));
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let resp = ui.interact(rect, id, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let v = ui.style().interact_selectable(&resp, selected);
        ui.painter().rect(rect, v.corner_radius, v.weak_bg_fill, v.bg_stroke, egui::StrokeKind::Inside);
        let col = text_color.unwrap_or(v.text_color());
        ui.painter().galley(rect.center() - galley.size() / 2.0, galley, col);
    }
    resp
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Pos2, Rect};

    fn frame(f: impl FnMut(&mut egui::Ui)) {
        let ctx = egui::Context::default();
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(500.0, 400.0))), ..Default::default() };
        ctx.run_ui(raw, f).textures_delta.clear();
    }

    #[test]
    fn what_follows_the_title_does_not_move_when_the_mark_comes() {
        let x_after = |dirty: bool| {
            let mut x = 0.0;
            frame(|ui| {
                ui.horizontal(|ui| {
                    title_with_unsaved(ui, "red_rover", dirty);
                    x = ui.button("Grid").rect.min.x;
                });
            });
            x
        };
        assert_eq!(x_after(false), x_after(true));
    }

    #[test]
    fn a_reserved_block_takes_the_same_height_shown_or_hidden_once_seen() {
        let (mut h, mut shown, mut hidden) = (0.0, 0.0, 0.0);
        let run = |show: bool, h: &mut f32| {
            let mut below = 0.0;
            frame(|ui| {
                reserved(ui, h, show, |ui| {
                    ui.label("one");
                    ui.label("two");
                });
                below = ui.cursor().min.y;
            });
            below
        };
        shown += run(true, &mut h);
        assert!(h > 20.0);
        hidden += run(false, &mut h);
        assert_eq!(shown, hidden);
    }

    #[test]
    fn the_status_line_takes_the_same_height_empty_or_full() {
        let height = |text: &str| {
            let mut h = 0.0;
            frame(|ui| {
                let before = ui.cursor().min.y;
                status_line(ui, text, None);
                h = ui.cursor().min.y - before;
            });
            h
        };
        let empty = height("");
        assert!(empty > 5.0);
        assert_eq!(height("short"), empty);
        assert_eq!(height(&"a very long refusal ".repeat(40)), empty);
    }
}
