//! The list of a tab's entries (ships, guns, bullets): a filter box, one row per entry with its layer tag and the unsaved mark, the
//! selection, and a row menu (right click) with Duplicate. One component, so every list looks and behaves the same.

use bevy_egui::egui;

/// One entry of the list.
pub struct Row<'a> {
    pub id: &'a str,
    /// What the mod does with it, in the layer words: `original`, `changed`, `added` ... (shown in brackets).
    pub tag: &'a str,
    /// Its document has edits not saved.
    pub unsaved: bool,
}

/// What the user did in the list this frame.
#[derive(Debug, PartialEq, Eq)]
pub enum Act {
    /// Picked this entry.
    Select(String),
    /// Asked for a copy of this entry (the row menu).
    Duplicate(String),
}

/// Whether `id` passes the filter: every word of it appears in the id, case ignored.
pub fn passes(filter: &str, id: &str) -> bool {
    let id = id.to_lowercase();
    filter.split_whitespace().all(|w| id.contains(&w.to_lowercase()))
}

/// The first of `<from><sep>copy`, `<from><sep>copy2`, ... that `taken` does not have.
pub fn copy_name(from: &str, sep: &str, taken: &[&str]) -> String {
    (1..).map(|n| if n == 1 { format!("{from}{sep}copy") } else { format!("{from}{sep}copy{n}") }).find(|c| !taken.contains(&c.as_str())).expect("a free name exists")
}

/// Draws the filter box and the rows in a scroll area `height` high. `duplicate` is the hover text of the row menu's Duplicate, or
/// `None` where entries cannot be copied. The selection is the caller's (it changes with [`Act::Select`]).
pub fn show(ui: &mut egui::Ui, salt: &str, rows: &[Row], filter: &mut String, selected: Option<&str>, height: f32, duplicate: Option<&str>) -> Option<Act> {
    let mut act = None;
    ui.horizontal(|ui| {
        ui.label("Filter");
        ui.add(egui::TextEdit::singleline(filter).hint_text("part of a name"));
    });
    let shown: Vec<&Row> = if filter.trim().is_empty() { rows.iter().collect() } else { rows.iter().filter(|r| passes(filter, r.id)).collect() };
    let area = egui::ScrollArea::vertical().id_salt(salt).max_height(height).auto_shrink([false, false]);
    if shown.is_empty() {
        area.show(ui, |ui| {
            ui.weak(if rows.is_empty() { "Nothing here yet." } else { "Nothing matches the filter." });
        });
    } else {
        // only the rows in view are laid out: a large mod lists hundreds of entries, and this runs every frame
        let row_h = ui.spacing().interact_size.y; // without the spacing, as show_rows wants
        area.show_rows(ui, row_h, shown.len(), |ui, range| {
            for r in &shown[range] {
                let mark = if r.unsaved { format!("{} ", crate::theme::UNSAVED_MARK) } else { String::new() };
                let resp = ui.selectable_label(selected == Some(r.id), format!("{mark}{}  [{}]", r.id, r.tag));
                if resp.clicked() {
                    act = Some(Act::Select(r.id.to_string()));
                }
                if let Some(hover) = duplicate {
                    resp.context_menu(|ui| {
                        if ui.button("Duplicate").on_hover_text(hover).clicked() {
                            act = Some(Act::Duplicate(r.id.to_string()));
                            ui.close();
                        }
                    });
                }
            }
        });
    }
    if duplicate.is_some() && !rows.is_empty() {
        ui.weak("Right-click an entry to duplicate it.");
    }
    act
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_filter_keeps_ids_with_every_word_case_ignored() {
        assert!(passes("", "Ship_Test"));
        assert!(passes("ship test", "Ship_Test"));
        assert!(passes("TEST", "Ship_Test"));
        assert!(!passes("ship frigate", "Ship_Test"));
    }

    #[test]
    fn a_copy_gets_the_first_free_name() {
        assert_eq!(copy_name("Gun", " ", &[]), "Gun copy");
        assert_eq!(copy_name("Gun", " ", &["Gun copy"]), "Gun copy2");
        assert_eq!(copy_name("Ship_A", "_", &["Ship_A_copy", "Ship_A_copy2"]), "Ship_A_copy3");
    }

    #[test]
    fn a_click_selects_and_the_row_menu_duplicates() {
        use egui_kittest::kittest::Queryable;
        let rows = [Row { id: "Alpha", tag: "original", unsaved: false }, Row { id: "Beta", tag: "added", unsaved: true }];
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(400.0, 300.0)).build_ui_state(
            |ui, (filter, acts): &mut (String, Vec<Act>)| {
                if let Some(a) = show(ui, "t", &rows, filter, None, 200.0, Some("Copy it")) {
                    acts.push(a);
                }
            },
            (String::new(), Vec::new()),
        );
        h.run();
        h.get_by_label("Alpha  [original]").click();
        h.run();
        assert!(h.query_by_label(&format!("{} Beta  [added]", crate::theme::UNSAVED_MARK)).is_some(), "the unsaved mark leads the row");
        h.get_by_label("Alpha  [original]").click_secondary();
        h.run();
        h.get_by_label("Duplicate").click();
        h.run();
        assert_eq!(h.state().1, vec![Act::Select("Alpha".into()), Act::Duplicate("Alpha".into())]);
        h.state_mut().0 = "bet".into();
        h.run();
        assert!(h.query_by_label("Alpha  [retail]").is_none() && h.query_by_label("Nothing matches the filter.").is_none());
    }
}
