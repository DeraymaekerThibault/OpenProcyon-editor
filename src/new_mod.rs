//! The "New mod" form: where mods are kept, an id, an author and a licence (the mod bar's "New mod..." window and the Start screen).
//! The mod is made in a NEW folder named after the id inside the chosen place, never in the chosen folder itself: picking a folder
//! that holds other files (Documents, say) must not turn those files into the mod's own. Making the mod is
//! [`crate::project_panel::State::make_new`].

use std::path::{Path, PathBuf};

use bevy_egui::egui;

use crate::project::licence::Licence;

/// The longest id the form takes (it names a folder; long paths are a trouble on Windows).
const MAX_ID: usize = 64;

/// What the form holds while it is open.
#[derive(Clone, Debug, Default)]
pub struct NewForm {
    /// Where the mod's folder is made: the folder mods are kept in, not the mod itself. The mod is [`NewForm::target`].
    pub location: Option<PathBuf>,
    pub id: String,
    pub licence: Licence,
    pub author: String,
    /// `mod.json` `category`: one of the Mod tab's suggested categories, or the user's own text (empty: "Other").
    pub category: String,
    /// "Custom..." was chosen for the category: its text box shows.
    pub custom_category: bool,
}

/// Why `id` cannot name the mod's folder, `None` when it can. The id must be a plain folder name on Windows and Linux alike:
/// ASCII letters, digits, `-`, `_` and `.`, not starting or ending with a dot, not a name Windows reserves (`CON`, `NUL`, `COM1`...).
/// This is the editor's own rule for the folder it makes (the engine takes any id; an id typed in `mod.json` later is not checked here).
pub fn id_problem(id: &str) -> Option<String> {
    if id.is_empty() {
        return Some("Type an id for the mod first.".into());
    }
    if id.len() > MAX_ID {
        return Some(format!("The id is too long: {MAX_ID} characters at most."));
    }
    if !id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')) {
        return Some("The id may use only letters (a to z), digits, - _ and . (no spaces): it names the mod's folder.".into());
    }
    if id.starts_with('.') || id.ends_with('.') {
        return Some("The id may not start or end with a dot.".into());
    }
    let stem = id.split('.').next().unwrap_or(id).to_ascii_uppercase();
    let reserved =
        ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str()) || ((stem.starts_with("COM") || stem.starts_with("LPT")) && stem.len() == 4 && stem.as_bytes()[3].is_ascii_digit());
    if reserved {
        return Some(format!("\"{id}\" cannot name a folder on Windows: choose another id."));
    }
    None
}

impl NewForm {
    /// A form that keeps the mod in `location` (the last place used this session), the rest empty.
    pub fn at(location: Option<PathBuf>) -> NewForm {
        NewForm { location, category: "Other".into(), ..NewForm::default() }
    }

    /// The folder the mod will be made in: `location/id`. `None` until a place is chosen and the id is valid.
    pub fn target(&self) -> Option<PathBuf> {
        let loc = self.location.as_ref()?;
        id_problem(&self.id).is_none().then(|| loc.join(&self.id))
    }

    /// Why "Create mod" is greyed out, in plain words; `None` when the mod can be made. `import` is the player's import: the mod's
    /// folder may not be in it (the write guard's rule, [`crate::project::guard::check_project_dir`]).
    pub fn refusal(&self, import: Option<&Path>) -> Option<String> {
        let Some(loc) = &self.location else { return Some("Choose where to keep the mod first: the \"Choose...\" button.".into()) };
        if let Some(why) = id_problem(&self.id) {
            return Some(why);
        }
        if !loc.is_dir() {
            return Some(format!("{} is not a folder (any more): choose another place.", loc.display()));
        }
        let target = loc.join(&self.id);
        if crate::project::guard::check_project_dir(&target, import).is_err() {
            return Some("That place is inside your game's import, which the editor never changes: choose a place outside it.".into());
        }
        if target.exists() {
            if !target.is_dir() {
                return Some(format!("A file named \"{}\" is already there: choose another id or place.", self.id));
            }
            match std::fs::read_dir(&target).map(|mut entries| entries.next().is_none()) {
                Ok(true) => {}
                Ok(false) => {
                    return Some(format!("A folder named \"{}\" is already there and holds files: choose another id, or open it with \"Open mod...\" if it is a mod.", self.id));
                }
                Err(_) => return Some(format!("The folder \"{}\" there cannot be read: choose another id or place.", self.id)),
            }
        }
        // PROVISIONAL: the permission bits only (nothing is written to find out); a place that refuses anyway says so on Create. Not
        // on Windows: there a folder's read-only flag is often set on folders that can be written (Documents) and means nothing.
        if cfg!(unix) && std::fs::metadata(loc).map(|m| m.permissions().readonly()).unwrap_or(true) {
            return Some("That place cannot be written to: choose another.".into());
        }
        None
    }
}

/// The fields of the new-mod form: where the mod is kept (with a picker), id, the folder that will be made, author and licence.
/// `salt` keeps licence combo boxes apart.
pub fn new_form_fields(ui: &mut egui::Ui, f: &mut NewForm, salt: &str) {
    ui.horizontal(|ui| {
        ui.label("Keep it in").on_hover_text("The folder where you keep your mods. The mod gets a new folder of its own inside it, named after the id.");
        // The button comes first and the path takes what is left, cut with "..." (the whole path on hover): a long path must not
        // widen the panel it sits in, nor push "Choose..." out of sight.
        if ui.button("Choose...").on_hover_text("Choose the folder where you keep your mods").clicked()
            && let Some(dir) = rfd::FileDialog::new().pick_folder()
        {
            f.location = Some(dir);
        }
        let shown = f.location.as_ref().map_or("(not chosen)".to_string(), |d| d.display().to_string());
        ui.add(egui::Label::new(shown.as_str()).truncate()).on_hover_text(shown.as_str());
    });
    ui.horizontal(|ui| {
        ui.label("Id");
        ui.text_edit_singleline(&mut f.id).on_hover_text("Letters, digits, - _ and . only. It names the mod's folder and the mod in the game.");
    });
    match f.target() {
        Some(t) => ui.add(egui::Label::new(format!("The mod will be made in {}", t.display())).wrap()),
        None => ui.weak("The mod will be made in a new folder, named after the id, inside the place you choose."),
    };
    ui.horizontal(|ui| {
        ui.label("Author");
        ui.text_edit_singleline(&mut f.author);
    });
    ui.horizontal(|ui| category_field(ui, f, salt));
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

/// The category: the Mod tab's drop-down of suggested categories (the mod schema's `examples`), then "Custom..." and a text box.
fn category_field(ui: &mut egui::Ui, f: &mut NewForm, salt: &str) {
    use crate::form::widgets::CUSTOM;
    let schema = crate::project_panel::mod_schema();
    let node = crate::form::model::Node::from_schema(&schema);
    let examples = node.child("category").map(|n| n.examples.clone()).unwrap_or_default();
    ui.label("Category").on_hover_text("Where the game's Mods screen lists the mod (mod.json \"category\")");
    let custom = f.custom_category || !(f.category.is_empty() || examples.contains(&f.category));
    let shown = if custom {
        CUSTOM.to_string()
    } else if f.category.is_empty() {
        "Other".to_string()
    } else {
        f.category.clone()
    };
    egui::ComboBox::from_id_salt((salt, "category")).selected_text(shown).show_ui(ui, |ui| {
        for e in &examples {
            if ui.selectable_label(!custom && *e == f.category, e).clicked() {
                f.category = e.clone();
                f.custom_category = false;
            }
        }
        if ui.selectable_label(custom, CUSTOM).clicked() {
            f.custom_category = true;
        }
    });
    if custom {
        ui.add(egui::TextEdit::singleline(&mut f.category).desired_width(120.0).hint_text("your own"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("procyon-editor-newform-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_long_folder_path_does_not_widen_the_form() {
        let width = |location: Option<PathBuf>| {
            let mut f = NewForm { location, id: "my-mod".into(), ..NewForm::default() };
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
        let long = PathBuf::from("/home/someone/projects/a/very/deeply/nested/folder/structure/that/goes/on/and/on/for/a/long/while/mods");
        assert!(width(Some(long)) <= 280.5, "the path is cut or wrapped, not the panel widened");
        assert!(width(None) <= 280.5);
    }

    #[test]
    fn ids_that_cannot_name_a_folder_are_refused() {
        for ok in ["gates", "My_Mod-2", "a.b", "com10", "console"] {
            assert_eq!(id_problem(ok), None, "{ok}");
        }
        for bad in ["", "my mod", "a/b", "a\\b", "..", ".hidden", "end.", "CON", "nul.txt", "Com1", "lpt9", "é", &"x".repeat(65)] {
            assert!(id_problem(bad).is_some(), "{bad}");
        }
    }

    #[test]
    fn the_target_is_a_new_folder_named_after_the_id_inside_the_place() {
        let loc = temp("target");
        let mut f = NewForm::at(Some(loc.clone()));
        assert_eq!(f.target(), None);
        assert_eq!(f.refusal(None).as_deref(), Some("Type an id for the mod first."));
        f.id = "gates".into();
        assert_eq!(f.target(), Some(loc.join("gates")));
        assert_eq!(f.refusal(None), None);
        // an empty folder of that name is fine; one that holds anything is refused
        std::fs::create_dir(loc.join("gates")).unwrap();
        assert_eq!(f.refusal(None), None);
        std::fs::write(loc.join("gates/notes.txt"), "mine").unwrap();
        assert!(f.refusal(None).unwrap().contains("already there and holds files"));
        // a file of that name too
        f.id = "file".into();
        std::fs::write(loc.join("file"), "x").unwrap();
        assert!(f.refusal(None).unwrap().contains("A file named"));
        // no place chosen, or a place that is gone
        assert!(NewForm { id: "x".into(), ..NewForm::default() }.refusal(None).unwrap().contains("Choose where"));
        assert!(NewForm { location: Some(loc.join("gone")), id: "x".into(), ..NewForm::default() }.refusal(None).unwrap().contains("not a folder"));
        // inside the import: refused with the guard
        let import = loc.join("import");
        std::fs::create_dir(&import).unwrap();
        let inside = NewForm { location: Some(import.clone()), id: "x".into(), ..NewForm::default() };
        assert!(inside.refusal(Some(&import)).unwrap().contains("inside your game's import"));
        let _ = std::fs::remove_dir_all(&loc);
    }

    #[cfg(unix)]
    #[test]
    fn a_place_that_cannot_be_written_is_refused() {
        use std::os::unix::fs::PermissionsExt;
        let loc = temp("readonly");
        std::fs::set_permissions(&loc, std::fs::Permissions::from_mode(0o555)).unwrap();
        let f = NewForm { location: Some(loc.clone()), id: "x".into(), ..NewForm::default() };
        let why = f.refusal(None);
        std::fs::set_permissions(&loc, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(why.unwrap().contains("cannot be written"));
        let _ = std::fs::remove_dir_all(&loc);
    }
}
