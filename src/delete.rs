//! Deleting something only the mod has (a ship, a map, a mission): the confirmation window, shared by the tabs. It names the thing, lists the
//! files that go, says what else in the mod uses it, and that Undo cannot bring the files back. The deleting itself is
//! [`crate::project::Project::delete_own_folder`] (only the mod's own folder, through the write guard; never the import).

use bevy_egui::egui;

/// What the window shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Confirm {
    /// The heading, a question ("Delete ship Ship_A_copy?").
    pub title: String,
    /// The folder of the mod that goes, relative to the mod folder (`ships/<id>`); empty when only [`Confirm::files`] go (a mission,
    /// whose map stays).
    pub folder: String,
    /// Every file in that folder, relative to the mod folder; empty for a thing never saved.
    pub files: Vec<String>,
    /// More sentences to say (unsaved changes dropped, a mission that goes with its map, the campaign order).
    pub notes: Vec<String>,
    /// What else in the mod uses it, one sentence each. They are not changed; when there are any, Cancel is the default button.
    pub dependants: Vec<String>,
}

/// The user's answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Delete,
    Cancel,
}

/// The sentence under the file list.
pub const NO_UNDO: &str = "Deleted files cannot be brought back with Undo. Your game's own files are never touched.";

/// The sentence for a thing that was never saved.
pub const NEVER_SAVED: &str = "It was never saved, so the mod folder has no file of it: deleting drops it from the editor. This cannot be undone with Undo.";

/// Draws the window while `c` is asked about; returns the answer on the frame it is given (Escape is Cancel).
pub fn window(ctx: &egui::Context, c: &Confirm) -> Option<Answer> {
    let mut answer = None;
    let modal = egui::Modal::new(egui::Id::new("delete-confirm")).show(ctx, |ui| {
        ui.set_width(440.0);
        ui.heading(&c.title);
        if c.files.is_empty() {
            ui.label(NEVER_SAVED);
        } else {
            ui.label(if c.folder.is_empty() {
                "This removes these files from the mod:".to_string()
            } else {
                format!("This removes the folder {} from the mod, with every file in it:", c.folder)
            });
            egui::ScrollArea::vertical().id_salt("delete-confirm-files").max_height(160.0).show(ui, |ui| {
                for f in &c.files {
                    ui.monospace(f);
                }
            });
            ui.label(NO_UNDO);
        }
        for n in &c.notes {
            ui.label(n);
        }
        if !c.dependants.is_empty() {
            ui.add_space(4.0);
            ui.colored_label(
                crate::theme::WARNING,
                format!("{} Other parts of the mod use it. They are not changed, and the check will show what no longer works:", crate::theme::WARNING_MARK),
            );
            for d in &c.dependants {
                ui.label(format!("  • {d}"));
            }
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let delete = egui::Button::new(egui::RichText::new("Delete").color(crate::theme::DANGER));
            if c.dependants.is_empty() {
                if ui.add(delete).clicked() {
                    answer = Some(Answer::Delete);
                }
                if ui.button("Cancel").clicked() {
                    answer = Some(Answer::Cancel);
                }
            } else {
                // something depends on it: Cancel comes first and has the keyboard focus, so Enter keeps everything
                let cancel = ui.button("Cancel");
                if ui.memory(|m| m.focused().is_none()) {
                    cancel.request_focus();
                }
                if cancel.clicked() {
                    answer = Some(Answer::Cancel);
                }
                if ui.add(delete).clicked() {
                    answer = Some(Answer::Delete);
                }
            }
        });
    });
    if answer.is_none() && modal.should_close() {
        answer = Some(Answer::Cancel);
    }
    answer
}

/// `a`, `a and b`, `a, b and c`.
pub fn and_list(parts: &[&str]) -> String {
    match parts {
        [] => String::new(),
        [one] => one.to_string(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable;

    fn run(c: Confirm, click: &str) -> (Option<Answer>, Vec<String>) {
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(800.0, 600.0)).build_ui_state(
            move |ui, got: &mut Option<Answer>| {
                if let Some(a) = window(ui.ctx(), &c) {
                    *got = Some(a);
                }
            },
            None,
        );
        h.run();
        let texts: Vec<String> = ["Delete ship X?", "ships/X/ship.json", "ships/X/model.glb", NO_UNDO, NEVER_SAVED, "  • Ship Y is based on it"]
            .iter()
            .filter(|t| h.query_by_label(t).is_some())
            .map(|t| t.to_string())
            .collect();
        h.get_by_label(click).click();
        h.run();
        (*h.state(), texts)
    }

    fn confirm() -> Confirm {
        Confirm { title: "Delete ship X?".into(), folder: "ships/X".into(), files: vec!["ships/X/model.glb".into(), "ships/X/ship.json".into()], ..Default::default() }
    }

    #[test]
    fn the_window_lists_the_files_and_answers_delete_or_cancel() {
        let (a, texts) = run(confirm(), "Delete");
        assert_eq!(a, Some(Answer::Delete));
        assert_eq!(texts, ["Delete ship X?", "ships/X/ship.json", "ships/X/model.glb", NO_UNDO]);
        assert_eq!(run(confirm(), "Cancel").0, Some(Answer::Cancel));
    }

    #[test]
    fn a_thing_never_saved_lists_no_file_and_dependants_are_named() {
        let c = Confirm { files: vec![], dependants: vec!["Ship Y is based on it".into()], ..confirm() };
        let (a, texts) = run(c, "Cancel");
        assert_eq!(a, Some(Answer::Cancel));
        assert_eq!(texts, ["Delete ship X?", NEVER_SAVED, "  • Ship Y is based on it"]);
    }

    #[test]
    fn lists_read_with_and() {
        assert_eq!(and_list(&["a"]), "a");
        assert_eq!(and_list(&["a", "b"]), "a and b");
        assert_eq!(and_list(&["a", "b", "c"]), "a, b and c");
    }
}
