//! The editor's colours for states, one value per meaning (the UI design system: one red for errors, one yellow for warnings, and
//! unsaved told by the `●` glyph rather than by a colour). Everything else is egui's stock dark theme. [`apply`] runs once at start,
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
/// Unsaved: strong text, next to the `●` glyph.
pub const UNSAVED: Color32 = Color32::from_gray(240);
/// Keyboard focus and the field a problem points to (egui's own selection stroke).
pub const FOCUS: Color32 = Color32::from_rgb(192, 222, 255);
/// The glyph that marks unsaved work: in the window title, on tabs, before a name.
pub const UNSAVED_MARK: &str = "●";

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
}
