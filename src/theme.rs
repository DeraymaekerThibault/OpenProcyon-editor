//! The editor's colours for states, one value per meaning (the UI design system: one red for errors, one yellow for warnings, and
//! unsaved told by the [`UNSAVED_MARK`] glyph rather than by a colour). Everything else is egui's stock dark theme. [`apply`] runs once at start,
//! so `ui.visuals().error_fg_color` and `warn_fg_color` give the same values as the constants here.

use bevy_egui::egui::{self, Color32};

/// Errors: refusals, failed reads and writes, error findings. 7.1:1 on the panel background (egui's own #ff0000 is 4.3:1).
pub const DANGER: Color32 = Color32::from_rgb(255, 128, 128);
/// Warnings and cautions: warning findings, unknown keys, "the game ignores this". Never used to mean unsaved.
pub const WARNING: Color32 = Color32::from_rgb(225, 185, 60);
/// Success: saved, check passed.
pub const SUCCESS: Color32 = Color32::from_rgb(110, 200, 130);
/// A value or entry the mod changes from its parent.
pub const LAYER_OVERRIDDEN: Color32 = Color32::from_rgb(110, 170, 240);
/// A value or entry only the mod has.
pub const LAYER_ADDED: Color32 = Color32::from_rgb(110, 200, 130);
/// Unsaved: strong text, next to [`UNSAVED_MARK`].
pub const UNSAVED: Color32 = Color32::from_gray(240);
/// Keyboard focus and the field a problem points to (egui's own selection stroke).
pub const FOCUS: Color32 = Color32::from_rgb(192, 222, 255);
/// The glyph that marks unsaved work on tabs and before a name. The marks are glyphs egui's own fonts draw (Ubuntu Light and the
/// icon font; egui 0.36 does not load its Noto Emoji): `●`, `▲`, `✕`, `✖` and `⚠` draw as empty boxes. Tested below.
pub const UNSAVED_MARK: &str = "⏺";
/// The glyph before an error count or an error line.
pub const ERROR_MARK: &str = "⊗";
/// The glyph before something that is ready or passed (`✔` and `✓` are not in egui's fonts).
pub const OK_MARK: &str = "√";
/// The glyph before a warning count or a warning line.
pub const WARNING_MARK: &str = "⚑";

/// Puts the state colours into every egui style, so code that reads `ui.visuals()` agrees with the constants.
pub fn apply(ctx: &egui::Context) {
    ctx.all_styles_mut(|s| {
        s.visuals.error_fg_color = DANGER;
        s.visuals.warn_fg_color = WARNING;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_sets_the_state_colours() {
        let ctx = egui::Context::default();
        apply(&ctx);
        assert_eq!(ctx.global_style().visuals.error_fg_color, DANGER);
        assert_eq!(ctx.global_style().visuals.warn_fg_color, WARNING);
    }

    /// Every character in the editor's string literals is one egui's fonts can draw (a missing one draws as an empty box).
    #[test]
    fn every_glyph_the_editor_writes_is_in_eguis_fonts() {
        let ctx = egui::Context::default();
        ctx.run_ui(egui::RawInput::default(), |_| {}).textures_delta.clear(); // loads the fonts
        let font = egui::FontId::proportional(14.0);
        let mut missing = Vec::new();
        let mut files = vec![std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src")];
        while let Some(f) = files.pop() {
            if f.is_dir() {
                files.extend(std::fs::read_dir(&f).unwrap().map(|e| e.unwrap().path()));
                continue;
            }
            if f.extension().is_none_or(|e| e != "rs") {
                continue;
            }
            for (n, line) in std::fs::read_to_string(&f).unwrap().lines().enumerate() {
                // Code only: a comment may name a glyph to say it is not used.
                let code = line.split("//").next().unwrap_or("");
                for c in code.chars().filter(|c| !c.is_ascii()) {
                    if !ctx.fonts_mut(|fs| fs.has_glyph(&font, c)) {
                        missing.push(format!("{}:{}: {c} (U+{:04X})", f.display(), n + 1, c as u32));
                    }
                }
            }
        }
        assert!(missing.is_empty(), "glyphs egui cannot draw:\n{}", missing.join("\n"));
    }

    /// The editor writes "..." (three dots) on buttons, menus and "Checking..." lines, never the one-character ellipsis.
    #[test]
    fn the_editor_writes_three_dots_not_the_ellipsis_glyph() {
        let mut found = Vec::new();
        let mut files = vec![std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src")];
        while let Some(f) = files.pop() {
            if f.is_dir() {
                files.extend(std::fs::read_dir(&f).unwrap().map(|e| e.unwrap().path()));
                continue;
            }
            if f.extension().is_none_or(|e| e != "rs") {
                continue;
            }
            for (n, line) in std::fs::read_to_string(&f).unwrap().lines().enumerate() {
                if line.split("//").next().unwrap_or("").contains('\u{2026}') {
                    found.push(format!("{}:{}", f.display(), n + 1));
                }
            }
        }
        assert!(found.is_empty(), "write \"...\" instead of the ellipsis glyph:\n{}", found.join("\n"));
    }
}
