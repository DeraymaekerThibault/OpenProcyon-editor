//! The "New mod" form: a folder, an id, an author and a licence (the mod bar's "New mod..." window and the Start screen). Making
//! the mod is [`crate::project_panel::State::make_new`].

use std::path::PathBuf;

use bevy_egui::egui;

use crate::project::licence::Licence;

/// What the form holds while it is open.
#[derive(Clone, Debug, Default)]
pub struct NewForm {
    pub dir: Option<PathBuf>,
    pub id: String,
    pub licence: Licence,
    pub author: String,
}

impl NewForm {
    /// A folder is picked and the id is not empty: the mod can be made.
    pub fn ready(&self) -> bool {
        self.dir.is_some() && !self.id.trim().is_empty()
    }

    /// What is still to do before the mod can be made (the reason "Create mod" is greyed out), `None` when [`NewForm::ready`].
    pub fn missing(&self) -> Option<&'static str> {
        if self.dir.is_none() {
            Some("Pick a folder first: the \"Pick...\" button next to Folder.")
        } else if self.id.trim().is_empty() {
            Some("Type an id for the mod first.")
        } else {
            None
        }
    }
}

/// The fields of the new-mod form: folder (with a picker), id, author and licence. `salt` keeps licence combo boxes apart.
pub fn new_form_fields(ui: &mut egui::Ui, f: &mut NewForm, salt: &str) {
    ui.horizontal(|ui| {
        ui.label("Folder");
        // The button comes first and the path takes what is left, cut with "..." (the whole path on hover): a long path must not
        // widen the panel it sits in, nor push "Pick..." out of sight.
        if ui.button("Pick...").clicked()
            && let Some(dir) = rfd::FileDialog::new().pick_folder()
        {
            if f.id.is_empty() {
                f.id = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            }
            f.dir = Some(dir);
        }
        let shown = f.dir.as_ref().map_or("(none picked)".to_string(), |d| d.display().to_string());
        ui.add(egui::Label::new(shown.as_str()).truncate()).on_hover_text(shown.as_str());
    });
    ui.horizontal(|ui| {
        ui.label("Id");
        ui.text_edit_singleline(&mut f.id);
    });
    ui.horizontal(|ui| {
        ui.label("Author");
        ui.text_edit_singleline(&mut f.author);
    });
    ui.horizontal(|ui| {
        ui.label("Licence");
        egui::ComboBox::from_id_salt(salt).selected_text(f.licence.label()).show_ui(ui, |ui| {
            for l in Licence::ALL {
                ui.selectable_value(&mut f.licence, l, l.label());
            }
        });
    });
    ui.weak("LICENSE is a notice, not the full text: replace it before you share the mod (PROVISIONAL).");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_folder_path_does_not_widen_the_form() {
        let width = |dir: Option<PathBuf>| {
            let mut f = NewForm { dir, ..NewForm::default() };
            let ctx = egui::Context::default();
            let mut w = 0.0;
            ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 600.0))), ..Default::default() }, |ui| {
                let r = ui.scope(|ui| {
                    ui.set_max_width(280.0);
                    new_form_fields(ui, &mut f, "t");
                });
                w = r.response.rect.width();
            })
            .textures_delta
            .clear();
            w
        };
        let long = PathBuf::from("/home/someone/projects/a/very/deeply/nested/folder/structure/that/goes/on/and/on/for/a/long/while/my-mod");
        assert!(width(Some(long)) <= 280.5, "the path is cut, not the panel widened");
        assert!(width(None) <= 280.5);
    }
}
