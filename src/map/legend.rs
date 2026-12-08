//! The plan's legend (UX review): what each symbol on the Maps tab's plan means, each drawn by the same painter as the plan, so the
//! two cannot drift. A small "Legend" button at the plan's top right corner opens and closes it; it is closed at first and stays
//! as the user leaves it for the session.

use bevy_egui::egui::{self, Color32, Rect, Sense, vec2};

use crate::map::owner::Kind;
use crate::map::view2d;
use crate::map_edit::canvas::{self, MarkerKind};

/// A symbol of the plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Symbol {
    Marker(MarkerKind),
    /// A placed object's outline at true size, in its kind's colour.
    Outline(crate::map::owner::Kind),
    /// A ship's place of a player's formation preview.
    Formation,
    Nebula,
    WorldEdge,
    Selected,
    TurnHandle,
}

/// Every symbol the plan draws, with its meaning, in the legend's order.
pub const ENTRIES: [(Symbol, &str); 14] = [
    (Symbol::Marker(MarkerKind::Scenery), "Scenery; the tick shows which way it faces"),
    (Symbol::Outline(Kind::Base), "A base, at its true size from above"),
    (Symbol::Outline(Kind::Island), "An island, at its true size"),
    (Symbol::Outline(Kind::Asteroid), "An asteroid, at its true size"),
    (Symbol::Outline(Kind::Wreck), "A wreck, at its true size"),
    (Symbol::Outline(Kind::Other), "Other scenery, at its true size"),
    (Symbol::Marker(MarkerKind::Ship), "A ship, pointing where it faces"),
    (Symbol::Marker(MarkerKind::Mine), "A mine"),
    (Symbol::Marker(MarkerKind::Start), "A player's start, pointing where the fleet faces"),
    (Symbol::Formation, "A player's other ships (a preview)"),
    (Symbol::Nebula, "A nebula"),
    (Symbol::WorldEdge, "The edge of the world"),
    (Symbol::Selected, "Selected"),
    (Symbol::TurnHandle, "Drag it to turn the selection"),
];

/// Draws `sym` in the sample box `r` with the plan's own painter for it.
pub fn paint(p: &egui::Painter, sym: Symbol, r: Rect) {
    match sym {
        Symbol::Marker(kind) => canvas::paint_marker(p, kind, r.center()),
        Symbol::Outline(kind) => crate::map::outline::paint_sample(p, kind, r),
        Symbol::Formation => crate::map::players::paint_slot(p, r.left_center(), r.right_center() - vec2(6.0, 0.0), 4.0, None),
        Symbol::Nebula => crate::map_edit::t8_tools::paint_nebula_sample(p, r.shrink(1.0)),
        Symbol::WorldEdge => canvas::paint_world_edge(p, r.shrink(3.0)),
        Symbol::Selected => {
            canvas::paint_marker(p, MarkerKind::Scenery, r.center());
            canvas::paint_selected(p, r.center());
        }
        Symbol::TurnHandle => canvas::paint_turn_handle(p, r.center()),
    }
}

/// The plan's background, behind the samples, so that they look as on the plan.
const BACKGROUND: Color32 = Color32::from_rgba_premultiplied(12, 16, 32, 235);

/// The "Legend" button at the top right corner of the plan drawn in `plan`, and the legend under it while `open`.
pub fn show(ui: &egui::Ui, open: &mut bool, plan: Rect) {
    egui::Area::new(ui.id().with("plan-legend"))
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::RIGHT_TOP)
        .fixed_pos(plan.right_top() + vec2(-6.0, 6.0))
        .constrain_to(plan)
        .show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).fill(BACKGROUND).show(ui, |ui| {
                // narrower than the plan, so that the area is not pushed out of it (it is clipped to the plan)
                ui.set_max_width((plan.width() - 40.0).clamp(120.0, 260.0));
                if ui.selectable_label(*open, "Legend").on_hover_text("What the symbols on the plan mean").clicked() {
                    *open = !*open;
                }
                if !*open {
                    return;
                }
                for (sym, text) in ENTRIES {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(26.0, 18.0), Sense::hover());
                        paint(ui.painter(), sym, r);
                        ui.add(egui::Label::new(text).wrap());
                    });
                }
            });
        });
}

/// The kinds of marker the plan draws for a map's entries.
pub fn drawn_kinds() -> Vec<MarkerKind> {
    view2d::DRAWN.iter().map(|&a| view2d::marker_kind(a)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_legend_lists_every_kind_of_marker_the_plan_draws_and_each_symbol_once() {
        for k in drawn_kinds() {
            assert!(ENTRIES.iter().any(|(s, _)| *s == Symbol::Marker(k)), "{k:?} is drawn on the plan but not in the legend");
        }
        for (i, (s, text)) in ENTRIES.iter().enumerate() {
            assert!(!text.is_empty());
            assert!(ENTRIES[..i].iter().all(|(t, _)| t != s), "{s:?} twice");
        }
    }

    #[test]
    fn every_symbol_paints_and_the_legend_opens_and_closes() {
        let ctx = egui::Context::default();
        let plan = Rect::from_min_size(egui::pos2(228.0, 170.0), vec2(331.0, 700.0));
        let mut open = true;
        // the texts drawn, all inside the plan (the legend is clipped to it)
        let run = |open: &mut bool| {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 900.0))), ..Default::default() };
            let mut out = ctx.run_ui(raw, |ui| show(ui, open, plan));
            out.textures_delta.clear();
            let mut texts = vec![];
            for s in &out.shapes {
                if let egui::Shape::Text(t) = &s.shape {
                    assert!(plan.contains_rect(Rect::from_min_size(t.pos, t.galley.size())), "{:?} is inside the plan", t.galley.text());
                    texts.push(t.galley.text().replace('\n', " "));
                }
            }
            texts
        };
        run(&mut open);
        let texts = run(&mut open);
        for (_, m) in ENTRIES {
            assert!(texts.iter().any(|t| t == m), "{m:?} is drawn: {texts:?}");
        }
        open = false;
        assert_eq!(run(&mut open), ["Legend"]);
    }
}
