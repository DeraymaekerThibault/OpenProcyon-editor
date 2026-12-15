//! The add-menu catalogue of rule Types (docs/phase5.md, T4): every condition and action `Type` of the engine's rule schema with its
//! area and origin (retail or engine), a search over them, and a small searchable egui menu grouped by area.
//!
//! The Types, their roles, origins, field names and areas come from the engine (`openprocyon::authoring::rule_schema()`, what
//! `--dump-rule-schema` prints: each Type's `area`, in the order of the schema's `areas`); nothing about them is written here. An
//! area the list lacks comes after the listed ones; a Type with no area lands in [`UNSORTED`], last.

use bevy_egui::egui;
use serde_json::Value;

/// Area of a Type the schema gives none.
pub const UNSORTED: &str = "Other";

/// Which role a menu or search lists.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    Condition,
    Action,
}

/// Filter on where a Type comes from.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum OriginFilter {
    #[default]
    Any,
    Retail,
    Engine,
}

/// One Type of the rule schema as the add menu lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    pub role: Role,
    pub area: String,
    /// `origin` of the schema is `"engine"` (an `OP ...` extension); otherwise retail.
    pub engine: bool,
    /// Field names, searchable.
    pub fields: Vec<String>,
}

/// What a search lists: the query plus the filters.
#[derive(Clone, Debug)]
pub struct Query {
    pub text: String,
    pub role: Role,
    pub origin: OriginFilter,
}

impl Query {
    pub fn new(role: Role) -> Query {
        Query { text: String::new(), role, origin: OriginFilter::Any }
    }
}

#[derive(Default)]
pub struct Catalogue {
    pub entries: Vec<Entry>,
    /// The areas in menu order: the schema's `areas`, any other area a Type names, then [`UNSORTED`].
    pub area_order: Vec<String>,
}

/// True when a word of `text` (split at anything not alphanumeric) begins with `token` (already lowercase).
fn word_start(text: &str, token: &str) -> bool {
    text.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(token))
}

impl Catalogue {
    /// The engine's rule schema, in-process (needs no assets).
    pub fn engine() -> Catalogue {
        Catalogue::from_json(&openprocyon::authoring::rule_schema())
    }

    /// From a rule schema value (`{"types": [{name, area, role, origin, fields: [{name}]}], "areas": [..]}`), schema order kept.
    pub fn from_json(v: &Value) -> Catalogue {
        let mut area_order: Vec<String> = v["areas"].as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect();
        let entries: Vec<Entry> = v["types"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|t| {
                let name = t["name"].as_str().unwrap_or_default().to_string();
                Entry {
                    area: t["area"].as_str().filter(|a| !a.is_empty()).unwrap_or(UNSORTED).to_string(),
                    role: if t["role"] == "condition" { Role::Condition } else { Role::Action },
                    engine: t["origin"] == "engine",
                    fields: t["fields"].as_array().into_iter().flatten().filter_map(|f| f["name"].as_str()).map(String::from).collect(),
                    name,
                }
            })
            .collect();
        // an area the schema's list lacks (an older or hand-made schema) is listed after the others, so no Type is lost
        for e in &entries {
            if e.area != UNSORTED && !area_order.contains(&e.area) {
                area_order.push(e.area.clone());
            }
        }
        area_order.push(UNSORTED.to_string());
        Catalogue { entries, area_order }
    }

    pub fn find(&self, role: Role, name: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.role == role && e.name == name)
    }

    /// The areas in menu order with the number of entries of `role` in each (areas with none are left out; [`UNSORTED`] last).
    pub fn areas(&self, role: Role) -> Vec<(&str, usize)> {
        let count = |a: &str| self.entries.iter().filter(|e| e.role == role && e.area == a).count();
        self.area_order.iter().map(|a| (a.as_str(), count(a))).filter(|(_, n)| *n > 0).collect()
    }

    /// The entries matching `q`, best first: every whitespace-separated token of the text must match, by substring in the Type
    /// name, or at the start of a word of the area or of a field name. Word-start name matches come first, then name substring
    /// matches, then area and field matches, each group in schema order. An empty text lists every filtered entry in schema order.
    pub fn search(&self, q: &Query) -> Vec<&Entry> {
        let tokens: Vec<String> = q.text.split_whitespace().map(str::to_lowercase).collect();
        let mut hits: Vec<(u8, &Entry)> = Vec::new();
        for e in &self.entries {
            if e.role != q.role || (q.origin == OriginFilter::Retail && e.engine) || (q.origin == OriginFilter::Engine && !e.engine) {
                continue;
            }
            let name = e.name.to_lowercase();
            let mut rank = 0u8;
            let mut all = true;
            for t in &tokens {
                let r = if word_start(&e.name, t) {
                    0
                } else if name.contains(t.as_str()) {
                    1
                } else if word_start(&e.area, t) || e.fields.iter().any(|f| word_start(f, t)) {
                    2
                } else {
                    all = false;
                    break;
                };
                rank = rank.max(r);
            }
            if all {
                hits.push((rank, e));
            }
        }
        hits.sort_by_key(|(r, _)| *r);
        hits.into_iter().map(|(_, e)| e).collect()
    }
}

/// State of one open add menu: the query and the filters. Keep it between frames while the menu is open.
pub struct MenuState {
    pub query: Query,
    /// The menu was just opened: the search box takes the keyboard focus on its first frame.
    fresh: bool,
}

impl MenuState {
    pub fn new(role: Role) -> MenuState {
        MenuState { query: Query::new(role), fresh: true }
    }
}

/// The searchable add menu: a search box, the origin filter, then the matching Types grouped by area (collapsible; all
/// open while a query is typed), each with an `OP` badge for engine Types. Returns the picked Type name.
pub fn show_menu(ui: &mut egui::Ui, cat: &Catalogue, st: &mut MenuState) -> Option<String> {
    let mut picked = None;
    ui.horizontal(|ui| {
        let r = ui.add(egui::TextEdit::singleline(&mut st.query.text).hint_text("Search types, areas, fields").desired_width(180.0));
        if std::mem::take(&mut st.fresh) {
            r.request_focus();
        }
        egui::ComboBox::from_id_salt("catalogue-origin")
            .selected_text(match st.query.origin {
                OriginFilter::Any => "All",
                OriginFilter::Retail => "Original",
                OriginFilter::Engine => "Engine",
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut st.query.origin, OriginFilter::Any, "All");
                ui.selectable_value(&mut st.query.origin, OriginFilter::Retail, "Original");
                ui.selectable_value(&mut st.query.origin, OriginFilter::Engine, "Engine (OP)");
            });
    });
    let hits = cat.search(&st.query);
    if hits.is_empty() {
        ui.weak("No matching type");
        return None;
    }
    let searching = !st.query.text.trim().is_empty();
    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
        for area in &cat.area_order {
            let group: Vec<&&Entry> = hits.iter().filter(|e| e.area == *area).collect();
            if group.is_empty() {
                continue;
            }
            egui::CollapsingHeader::new(format!("{area} ({})", group.len())).id_salt(("catalogue-area", area)).open(searching.then_some(true)).show(ui, |ui| {
                for e in group {
                    ui.horizontal(|ui| {
                        if ui.selectable_label(false, &e.name).clicked() {
                            picked = Some(e.name.clone());
                        }
                        if e.engine {
                            ui.weak("OP");
                        }
                    });
                }
            });
        }
    });
    picked
}

#[cfg(test)]
mod menu_tests {
    use super::*;

    #[test]
    fn the_search_box_takes_the_focus_when_the_menu_opens() {
        let cat = Catalogue::engine();
        let mut st = MenuState::new(Role::Action);
        let ctx = egui::Context::default();
        let mut frame = || {
            let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(500.0, 500.0))), ..Default::default() };
            ctx.run_ui(raw, |ui| {
                show_menu(ui, &cat, &mut st);
            })
            .textures_delta
            .clear();
        };
        frame();
        frame();
        assert!(ctx.egui_wants_keyboard_input(), "the search box has the keyboard");
    }
}
