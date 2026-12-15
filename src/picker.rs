//! One picker for every list of names (issue #82): a filter box with one matcher (prefix matches first), the rows grouped under
//! collapsible headings with their counts when the items name a group, a tag in the row's text and a badge beside it, an optional
//! "None" row and an optional row that takes the typed text as it is, and a list height the user drags, remembered per picker for
//! the session.
//!
//! Two forms: [`Picker::show`], a button that opens the list in a popup (a field, a toolbar), and [`Picker::list`], the list drawn
//! in place under a filter box the caller owns (the tabs' entity lists, the scenery browser). [`pick`] is the one-call form for a
//! plain list of names: a field whose value names another thing gets its picker from it.
//!
//! Ids, for tests and for code that scrolls to a field: the button is `id.with("btn")`, the popup's filter box `id.with("filter")`,
//! a row `id.with(("opt", item_id))`, the "None" row `id.with("none")`, the typed-text row `id.with("typed")`.

use bevy_egui::egui::{self, Color32};

/// One row of a picker.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    /// What a pick returns.
    pub id: String,
    /// The row's text: the id, with its tag in brackets ([`Item::tagged`]) or the caller's own. The filter does not match it.
    pub label: String,
    /// The heading the row is listed under; empty: no heading. Headings come in the order they first appear in the items.
    pub group: String,
    /// Weak text beside the row (what the catalogue knows of it, an engine badge).
    pub badge: String,
    pub hover: String,
    /// More text the filter matches (a gun's mount type, a scenery type's model names).
    pub keywords: String,
}

impl Item {
    pub fn new(id: impl Into<String>) -> Item {
        let id = id.into();
        Item { label: id.clone(), id, ..Default::default() }
    }

    /// The id with `tag` after it in brackets ("Gun_H (added)"); an empty tag adds nothing.
    pub fn tagged(id: impl Into<String>, tag: &str) -> Item {
        let mut i = Item::new(id);
        if !tag.is_empty() {
            i.label = format!("{} ({tag})", i.id);
        }
        i
    }

    pub fn label(mut self, label: impl Into<String>) -> Item {
        self.label = label.into();
        self
    }

    pub fn group(mut self, group: impl Into<String>) -> Item {
        self.group = group.into();
        self
    }

    pub fn badge(mut self, badge: impl Into<String>) -> Item {
        self.badge = badge.into();
        self
    }

    pub fn hover(mut self, hover: impl Into<String>) -> Item {
        self.hover = hover.into();
        self
    }

    pub fn keywords(mut self, keywords: impl Into<String>) -> Item {
        self.keywords = keywords.into();
        self
    }
}

/// How well `text` matches `needle` (case ignored): 0 it starts with it, 1 it contains it, 2 it contains every word of it, `None`
/// not at all. An empty needle matches everything at 0.
pub fn rank(needle: &str, text: &str) -> Option<u8> {
    let (n, t) = (needle.trim().to_lowercase(), text.to_lowercase());
    match () {
        _ if t.starts_with(&n) => Some(0),
        _ if t.contains(&n) => Some(1),
        _ if n.split_whitespace().all(|w| t.contains(w)) => Some(2),
        _ => None,
    }
}

/// The rank of an item: by its id, else (one step lower) by its keywords. The label is not matched: its tag ("[original]") would
/// keep every row for a short filter.
fn item_rank(needle: &str, item: &Item) -> Option<u8> {
    rank(needle, &item.id).or_else(|| rank(needle, &item.keywords).filter(|_| !item.keywords.is_empty()).map(|r| r + 3))
}

/// The ids of `ids` that pass `needle`, in the order a [`Picker`] lists them (best first).
pub fn filter_ids(ids: impl IntoIterator<Item = String>, needle: &str) -> Vec<String> {
    let items: Vec<Item> = ids.into_iter().map(Item::new).collect();
    filter(&items, needle).into_iter().map(|i| i.id.clone()).collect()
}

/// The items that match `needle`, best first (the order of `items` kept among equals).
pub fn filter<'a>(items: &'a [Item], needle: &str) -> Vec<&'a Item> {
    let mut hits: Vec<(u8, &Item)> = items.iter().filter_map(|i| item_rank(needle, i).map(|r| (r, i))).collect();
    hits.sort_by_key(|(r, _)| *r);
    hits.into_iter().map(|(_, i)| i).collect()
}

/// The headings of `items` in the order they first appear, each with its rows in `shown` (headings with none left out).
pub fn groups<'a>(items: &[Item], shown: &[&'a Item]) -> Vec<(String, Vec<&'a Item>)> {
    let mut out: Vec<(String, Vec<&Item>)> = vec![];
    for i in items {
        if !out.iter().any(|(g, _)| *g == i.group) {
            out.push((i.group.clone(), vec![]));
        }
    }
    for s in shown {
        if let Some((_, v)) = out.iter_mut().find(|(g, _)| *g == s.group) {
            v.push(s);
        }
    }
    out.retain(|(_, v)| !v.is_empty());
    out
}

/// How tall the list of [`Picker::list`] is.
#[derive(Clone, Copy, Debug)]
pub enum Height {
    /// Exactly this (the space left in the column).
    Fill(f32),
    /// This at first; the user drags the handle under the list to change it, and the picker remembers it.
    Resizable(f32),
}

/// The list height of a popup picker until the user drags it.
const POPUP_HEIGHT: f32 = 260.0;
/// The lowest a list can be dragged.
const MIN_HEIGHT: f32 = 60.0;

/// A picker: see the module's doc.
pub struct Picker<'a> {
    id: egui::Id,
    width: Option<f32>,
    none: Option<&'a str>,
    typed: Option<&'a str>,
    hint: &'a str,
    empty: &'a str,
}

impl<'a> Picker<'a> {
    pub fn new(id: egui::Id) -> Picker<'a> {
        Picker { id, width: None, none: None, typed: None, hint: "type to filter", empty: "Nothing to pick from." }
    }

    /// The button is exactly `width` wide and cuts a longer text with "...": a row of controls does not move when the pick changes.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// A first row `label` (while nothing is typed) that picks nothing: a pick of it returns an empty string.
    pub fn none(mut self, label: &'a str) -> Self {
        self.none = Some(label);
        self
    }

    /// A row above the list that takes the typed text as it is when no id is exactly that, read `Use "<text>" (<note>)`; Enter takes it too
    /// when nothing else matches. For names the list cannot know (a new flag, an id a script makes).
    pub fn typed(mut self, note: &'a str) -> Self {
        self.typed = Some(note);
        self
    }

    /// The filter box's hint.
    pub fn hint(mut self, hint: &'a str) -> Self {
        self.hint = hint;
        self
    }

    /// What the list says when it has no items at all.
    pub fn empty(mut self, empty: &'a str) -> Self {
        self.empty = empty;
        self
    }

    /// A button reading `text` (weak when `current` is empty); a click opens the filter box and the rows `items` gives (asked only
    /// while open) in a popup, which a pick, Escape or a click outside closes. Enter takes the id equal to the typed text (case
    /// ignored), else the typed text when [`Picker::typed`], else the best match. Returns the button (for hover text) and the pick.
    pub fn show(self, ui: &mut egui::Ui, text: &str, current: &str, items: impl FnOnce() -> Vec<Item>) -> (egui::Response, Option<String>) {
        let id = self.id;
        let btn = button(ui, id.with("btn"), text, self.width, current.is_empty());
        let popup = egui::Popup::from_toggle_button_response(&btn).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).width(btn.rect.width().max(240.0));
        let popup_id = popup.get_id();
        let (filter_id, focused_id) = (id.with("filter"), id.with("focused"));
        let mut out = None;
        let shown = popup.show(|ui| {
            let items = items();
            let mut needle: String = ui.data(|d| d.get_temp(filter_id)).unwrap_or_default();
            let r = ui.add(egui::TextEdit::singleline(&mut needle).id(filter_id).hint_text(self.hint).desired_width(f32::INFINITY));
            // focused once when the list opens (the first frame is a sizing pass, so until it has the focus), then left alone
            let focused = ui.data(|d| d.get_temp::<bool>(focused_id).unwrap_or(false)) || r.has_focus();
            if !focused {
                r.request_focus();
            }
            ui.data_mut(|d| {
                d.insert_temp(focused_id, focused);
                d.insert_temp(filter_id, needle.clone());
            });
            let typed = needle.trim();
            if crate::layout::entered(ui, &r) && !typed.is_empty() {
                let found = filter(&items, typed);
                // a picker that takes typed names takes the text unless an id is exactly that (a new timer "t1" is not "t10");
                // another takes the best match
                out = match (found.iter().find(|i| i.id.eq_ignore_ascii_case(typed)), found.first()) {
                    (Some(i), _) => Some(i.id.clone()),
                    _ if self.typed.is_some() => Some(typed.to_string()),
                    (None, best) => best.map(|i| i.id.clone()),
                };
            }
            if let Some(note) = self.typed
                && !typed.is_empty()
                && !items.iter().any(|i| i.id.eq_ignore_ascii_case(typed))
                && row(ui, id.with("typed"), &format!("Use \"{typed}\" ({note})"), "", false).on_hover_text("A name the list does not have").clicked()
            {
                out = Some(typed.to_string());
            }
            if let Some(p) = self.list(ui, &items, &needle, Some(current), Height::Resizable(POPUP_HEIGHT), |_, _| {}) {
                out = Some(p);
            }
        });
        if shown.is_none() || out.is_some() {
            egui::Popup::close_id(ui.ctx(), popup_id);
            ui.data_mut(|d| {
                d.remove::<String>(filter_id);
                d.remove::<bool>(focused_id);
            });
        }
        (btn, out)
    }

    /// The rows of `items` that pass `filter` (the caller's box), `height` high, with `current` selected; `on_row` is called with
    /// each row drawn and its response (for a row menu). Returns the id clicked.
    pub fn list(&self, ui: &mut egui::Ui, items: &[Item], filter: &str, current: Option<&str>, height: Height, mut on_row: impl FnMut(&Item, &egui::Response)) -> Option<String> {
        let key = self.id.with("height");
        let height = match height {
            Height::Resizable(d) => Height::Resizable(ui.data(|m| m.get_temp(key)).unwrap_or(d)),
            fill => fill,
        };
        let out = self.rows(ui, items, filter, current, height, &mut on_row);
        if let Height::Resizable(h) = height {
            handle(ui, key, h);
        }
        out
    }

    /// The scrolled rows (flat lists draw only the rows in view: a mod lists hundreds of entries). A resizable list is no taller than
    /// its rows; one that fills its space keeps all of it.
    fn rows(&self, ui: &mut egui::Ui, items: &[Item], needle: &str, current: Option<&str>, height: Height, on_row: &mut dyn FnMut(&Item, &egui::Response)) -> Option<String> {
        let id = self.id;
        let shown = filter(items, needle);
        let searching = !needle.trim().is_empty();
        let mut out = None;
        let (height, shrink) = match height {
            Height::Fill(h) => (h, false),
            Height::Resizable(h) => (h, true),
        };
        let area = egui::ScrollArea::vertical().id_salt(id.with("scroll")).max_height(height).min_scrolled_height(height.min(MIN_HEIGHT)).auto_shrink([false, shrink]);
        let mut draw = |ui: &mut egui::Ui, item: &Item| {
            let r = row(ui, id.with(("opt", item.id.as_str())), &item.label, &item.badge, current == Some(item.id.as_str()));
            let r = if item.hover.is_empty() { r } else { r.on_hover_text(&item.hover) };
            on_row(item, &r);
            r.clicked().then(|| item.id.clone())
        };
        let none = self.none.filter(|_| !searching);
        let grouped = items.iter().any(|i| !i.group.is_empty());
        if shown.is_empty() || grouped || none.is_some() {
            area.show(ui, |ui| {
                if let Some(label) = none
                    && row(ui, id.with("none"), label, "", current == Some("")).clicked()
                {
                    out = Some(String::new());
                }
                if shown.is_empty() {
                    ui.weak(if items.is_empty() { self.empty } else { "Nothing matches the filter." });
                }
                for (g, rows) in groups(items, &shown) {
                    let mut all = |ui: &mut egui::Ui| rows.iter().fold(None, |got, i| draw(ui, i).or(got));
                    let picked = if g.is_empty() {
                        all(ui)
                    } else {
                        // open while searching, under ids of their own: the headings the user folded stay folded after the search
                        let salt = id.with(("group", g.as_str(), searching));
                        let header = egui::CollapsingHeader::new(format!("{g} ({})", rows.len())).id_salt(salt).default_open(true);
                        header.open(searching.then_some(true)).show(ui, all).body_returned.flatten()
                    };
                    out = picked.or(out.take());
                }
            });
        } else {
            let row_h = ui.spacing().interact_size.y; // without the spacing, as show_rows wants
            out = area.show_rows(ui, row_h, shown.len(), |ui, range| shown[range].iter().fold(None, |got, i| draw(ui, i).or(got))).inner;
        }
        out
    }
}

/// A picker over `names` (no groups, no tags) that writes nothing until a name is clicked: the button reads `current`, or
/// "(none)" when it is empty. Returns the name picked when it is not `current`.
pub fn pick(ui: &mut egui::Ui, id: egui::Id, current: &str, names: &[String]) -> Option<String> {
    let text = if current.is_empty() { "(none)" } else { current };
    Picker::new(id).show(ui, text, current, || names.iter().map(Item::new).collect()).1.filter(|p| p != current)
}

/// The picker's button: drawn as egui's combo box (a frame, the text, a small arrow at the right), `width` wide when given (the text
/// cut with "..." to fit), weak text when nothing is picked.
fn button(ui: &mut egui::Ui, id: egui::Id, text: &str, width: Option<f32>, weak: bool) -> egui::Response {
    let pad = ui.spacing().button_padding;
    let arrow = ui.spacing().icon_width;
    let colour = if weak { ui.visuals().weak_text_color() } else { Color32::PLACEHOLDER };
    let font = egui::TextStyle::Button.resolve(ui.style());
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, colour);
    if let Some(w) = width {
        job.wrap = egui::text::TextWrapping::truncate_at_width(w - 2.0 * pad.x - arrow);
    }
    let galley = ui.painter().layout_job(job);
    let w = width.unwrap_or(galley.size().x + 2.0 * pad.x + arrow);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, ui.spacing().interact_size.y.max(galley.size().y + 2.0 * pad.y)), egui::Sense::hover());
    let resp = ui.interact(rect, id, egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::ComboBox, ui.is_enabled(), text));
    if ui.is_rect_visible(rect) {
        let v = ui.style().interact(&resp);
        ui.painter().rect(rect, v.corner_radius, v.weak_bg_fill, v.bg_stroke, egui::StrokeKind::Inside);
        let text_colour = if weak { ui.visuals().weak_text_color() } else { v.text_color() };
        ui.painter().galley(egui::pos2(rect.left() + pad.x, rect.center().y - galley.size().y / 2.0), galley, text_colour);
        let c = egui::pos2(rect.right() - pad.x - arrow / 2.0, rect.center().y);
        let s = arrow / 4.0;
        ui.painter().add(egui::Shape::convex_polygon(
            vec![c + egui::vec2(-s, -s / 2.0), c + egui::vec2(s, -s / 2.0), c + egui::vec2(0.0, s / 2.0)],
            v.fg_stroke.color,
            egui::Stroke::NONE,
        ));
    }
    resp
}

/// One row: the whole width of the list, `text` with `badge` in weak text after it, drawn as a selectable label.
fn row(ui: &mut egui::Ui, id: egui::Id, text: &str, badge: &str, selected: bool) -> egui::Response {
    let pad = ui.spacing().button_padding;
    let font = egui::TextStyle::Button.resolve(ui.style());
    let galley = ui.painter().layout_no_wrap(text.to_string(), font.clone(), Color32::PLACEHOLDER);
    let badge = (!badge.is_empty()).then(|| ui.painter().layout_no_wrap(badge.to_string(), font, ui.visuals().weak_text_color()));
    let width = ui.available_width().max(galley.size().x + 2.0 * pad.x);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, ui.spacing().interact_size.y), egui::Sense::hover());
    let resp = ui.interact(rect, id, egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, ui.is_enabled(), selected, text));
    if ui.is_rect_visible(rect) {
        let v = ui.style().interact_selectable(&resp, selected);
        if selected || resp.hovered() || resp.has_focus() {
            ui.painter().rect(rect, v.corner_radius, v.weak_bg_fill, v.bg_stroke, egui::StrokeKind::Inside);
        }
        let left = egui::pos2(rect.left() + pad.x, rect.center().y - galley.size().y / 2.0);
        let after = left.x + galley.size().x + 2.0 * pad.x;
        ui.painter().galley(left, galley, v.text_color());
        if let Some(b) = badge {
            ui.painter().galley(egui::pos2(after, rect.center().y - b.size().y / 2.0), b, Color32::PLACEHOLDER);
        }
    }
    resp
}

/// The handle under a list (id `key.with("handle")`): drag it to make the list taller or shorter; the height is kept under `key`.
fn handle(ui: &mut egui::Ui, key: egui::Id, height: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 6.0), egui::Sense::hover());
    let resp = ui.interact(rect, key.with("handle"), egui::Sense::drag());
    let resp = resp.on_hover_cursor(egui::CursorIcon::ResizeVertical).on_hover_text("Drag to make the list taller or shorter");
    let colour = if resp.hovered() || resp.dragged() { ui.visuals().strong_text_color() } else { ui.visuals().weak_text_color() };
    ui.painter().hline(rect.center().x - 12.0..=rect.center().x + 12.0, rect.center().y, egui::Stroke::new(2.0, colour));
    if resp.dragged() {
        let h = (height + resp.drag_delta().y).max(MIN_HEIGHT);
        ui.data_mut(|d| d.insert_temp(key, h));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(items: &[&Item]) -> Vec<String> {
        items.iter().map(|i| i.id.clone()).collect()
    }

    #[test]
    fn prefix_matches_come_first_then_contains_then_every_word() {
        let items: Vec<Item> = ["Far Gate", "Gate Area", "Other", "Ship_Test"].map(Item::new).to_vec();
        assert_eq!(names(&filter(&items, "gate")), ["Gate Area", "Far Gate"]);
        assert_eq!(names(&filter(&items, "test ship")), ["Ship_Test"], "every word, in any order");
        assert_eq!(filter(&items, "").len(), 4);
        assert!(rank("TEST", "Ship_Test").is_some() && rank("ship frigate", "Ship_Test").is_none());
    }

    #[test]
    fn keywords_match_after_the_id_and_labels_not_at_all() {
        let items = [Item::tagged("Gun_H", "added").keywords("Heavy Mount"), Item::new("Heavy_Gun")];
        assert_eq!(items[0].label, "Gun_H (added)");
        assert_eq!(names(&filter(&items, "heavy")), ["Heavy_Gun", "Gun_H"]);
        assert!(filter(&items, "added").is_empty(), "the label's tag is not matched");
        assert_eq!(filter_ids(["Big_Gun".to_string(), "Gun_A".to_string()], "gun"), ["Gun_A", "Big_Gun"], "as the list shows them");
    }

    #[test]
    fn groups_keep_the_order_they_first_appear_in() {
        let items = [Item::new("a").group("B"), Item::new("b").group("A"), Item::new("c").group("B")];
        let shown = filter(&items, "");
        let g: Vec<(String, Vec<String>)> = groups(&items, &shown).into_iter().map(|(g, v)| (g, names(&v))).collect();
        assert_eq!(g, [("B".to_string(), vec!["a".to_string(), "c".to_string()]), ("A".to_string(), vec!["b".to_string()])]);
    }

    #[test]
    fn dragging_the_handle_makes_the_list_taller_and_the_picker_remembers_it() {
        let ctx = egui::Context::default();
        let items: Vec<Item> = (0..50).map(|i| Item::new(format!("item {i}"))).collect();
        let id = egui::Id::new("list");
        let frame = |events: Vec<egui::Event>| {
            let mut bottom = 0.0;
            let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 800.0))), events, ..Default::default() };
            ctx.run_ui(raw, |ui| {
                Picker::new(id).list(ui, &items, "", None, Height::Resizable(100.0), |_, _| {});
                bottom = ui.cursor().min.y;
            })
            .textures_delta
            .clear();
            bottom
        };
        let before = frame(vec![]);
        let at = ctx.read_response(id.with("height").with("handle")).expect("the handle").rect.center();
        let press = |pressed, pos| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        frame(vec![egui::Event::PointerMoved(at), press(true, at)]);
        let to = at + egui::vec2(0.0, 50.0);
        frame(vec![egui::Event::PointerMoved(to)]);
        frame(vec![press(false, to)]);
        let bottom = frame(vec![]);
        assert_eq!(ctx.data(|d| d.get_temp::<f32>(id.with("height"))), Some(150.0));
        assert!(bottom > before + 40.0, "the list is taller: {before} -> {bottom}");
    }

    #[test]
    fn a_pick_closes_the_popup_and_none_and_typed_rows_pick_too() {
        use egui_kittest::kittest::Queryable;
        let items = || vec![Item::new("Alpha").group("First"), Item::new("Beta").group("Second")];
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(500.0, 500.0)).build_ui_state(
            |ui, picks: &mut Vec<String>| {
                let (_, p) = Picker::new(egui::Id::new("p")).none("Nothing").typed("new").show(ui, "(pick)", "", items);
                picks.extend(p);
            },
            Vec::new(),
        );
        h.run();
        h.get_by_label("(pick)").click();
        h.run();
        assert!(h.query_by_label("First (1)").is_some() && h.query_by_label("Second (1)").is_some(), "headings with counts");
        h.get_by_label("Beta").click();
        h.run();
        assert!(h.query_by_label("Alpha").is_none(), "the pick closed the list");
        h.get_by_label("(pick)").click();
        h.run();
        h.get_by_label("Nothing").click();
        h.run();
        h.get_by_label("(pick)").click();
        h.run();
        h.get_by_role(egui::accesskit::Role::TextInput).type_text("brand");
        h.run();
        h.get_by_label("Use \"brand\" (new)").click();
        h.run();
        // Enter takes the typed text, not the one name it is the start of
        h.get_by_label("(pick)").click();
        h.run();
        h.get_by_role(egui::accesskit::Role::TextInput).type_text("Alp");
        h.run();
        h.key_press(egui::Key::Enter);
        h.run();
        assert_eq!(h.state(), &["Beta".to_string(), String::new(), "brand".to_string(), "Alp".to_string()]);
    }
}
