//! The rule report of a play-test (docs/phase5.md P10, T13): how the play ended, for how long, and per rule whether it fired and how
//! often (rules that never fired are highlighted). The game writes it with `--rule-report <file>`; the Play-test tab runs every
//! play-test and draws the report ([`draw`]). The Missions tab's section here only asks for the play-test of the open mission.

use bevy_egui::egui;
use openprocyon::authoring::{RuleReport, RuleReportOutcome};

use super::rules_view;

/// The Missions tab's "Play-test" section: plays the open mission through the Play-test tab (saving first when that tab says so),
/// which then shows how it ended and which rules fired.
pub fn show(ui: &mut egui::Ui) {
    let id = rules_view::selected_mission(ui.ctx());
    let tip = if id.is_some() { "Opens the Play-test tab and plays this mission there; the report shows when the game ends" } else { "Choose a mission above." };
    if crate::layout::add_if(ui, id.is_some(), "Choose a mission above first.", egui::Button::new("Play-test this mission")).on_hover_text(tip).clicked()
        && let Some(id) = id
    {
        crate::playtest_panel::request(ui.ctx(), crate::playtest_panel::PlayRequest { map: id, ship: None, lobby: None });
    }
}

/// `m:ss` of a number of game seconds.
pub fn clock(seconds: f32) -> String {
    let s = seconds.max(0.0).round() as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

/// How the play ended, in words.
pub fn outcome_text(o: RuleReportOutcome) -> &'static str {
    match o {
        RuleReportOutcome::Victory => "Victory",
        RuleReportOutcome::Defeat => "Defeat",
        RuleReportOutcome::Quit => "Left before the rules ended it",
    }
}

/// What to tell the author when a play-test ended and its rule report was read: the summary line (outcome included), or why there is
/// none.
pub fn end_text(report: &Result<Option<RuleReport>, String>) -> String {
    match report {
        Ok(Some(r)) => summary(r),
        Ok(None) => "The game wrote no rule report: it ended before the rules ran.".into(),
        Err(e) => format!("The rule report could not be read: {e}"),
    }
}

/// The one-line summary: outcome, play time, how many rules fired.
pub fn summary(r: &RuleReport) -> String {
    let fired = r.rules.iter().filter(|e| e.fired).count();
    format!("{}: {} after {}; {fired} of {} rules fired, {} never", r.mission, outcome_text(r.outcome), clock(r.play_time), r.rules.len(), r.rules.len() - fired)
}

/// Draws a report: the summary line and one row per rule (name, fired or never fired, runs, first and last run, still active).
pub fn draw(ui: &mut egui::Ui, r: &RuleReport) {
    ui.strong(summary(r));
    egui::Grid::new(("rule_report", &r.mission)).striped(true).show(ui, |ui| {
        for h in ["Rule", "Fired", "Runs", "First", "Last", "Active"] {
            ui.strong(h);
        }
        ui.end_row();
        for e in &r.rules {
            let name = egui::RichText::new(&e.name);
            if e.fired {
                ui.label(name);
                ui.label("yes");
            } else {
                let warn = ui.visuals().warn_fg_color;
                ui.label(name.color(warn));
                ui.colored_label(warn, "never");
            }
            ui.label(e.runs.to_string());
            ui.label(e.first_run.map_or("-".into(), clock));
            ui.label(e.last_run.map_or("-".into(), clock));
            ui.label(if e.active { "on" } else { "off" });
            ui.end_row();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clock_is_minutes_and_seconds() {
        assert_eq!(clock(0.0), "0:00");
        assert_eq!(clock(61.4), "1:01");
        assert_eq!(clock(-3.0), "0:00");
        assert_eq!(clock(754.6), "12:35");
    }
}
