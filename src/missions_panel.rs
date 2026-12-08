//! The "Missions" tab (docs/phase5.md): the sections of the mission editor, each drawn by its own module under
//! [`crate::mission`]. This file only lays them out and passes the open project. The mission picker comes first; the open mission's
//! id is [`crate::mission::rules_view::selected_mission`]. Below it a strip of pages ([`Page`]) shows one section at a time, with
//! the play-test button at its end.

use bevy_egui::egui;

use crate::mission::project::retail_limits;
use crate::mission::{campaign, plan, report, rules_view, ships, speech, tasks};
use crate::project::Project;
use crate::project_panel;

/// The tab: needs an open mod, then the mission picker and one page of the open mission ([`Page`]).
pub fn tab(ui: &mut egui::Ui, ps: &mut project_panel::State) {
    let Some(project) = ps.project.as_mut() else {
        ui.label("Open or make a mod with the \"Mod:\" menu at the top left to edit its missions.");
        return;
    };
    sections(ui, project);
    if rules_view::take_deleted(ui.ctx()) {
        ps.check();
    }
}

/// The pages of an open mission. Only the page shown is drawn: the sections used to be stacked open one under the other, which was
/// a lot to scroll through and made every frame lay out (and read) all of them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    /// The rule list and the plan: where most of the work is.
    #[default]
    Rules,
    /// Players, alliances, the human's start, ships and groups.
    Ships,
    /// Tasks (objectives) and how the mission ends.
    Tasks,
    /// Speech lines, messages and ship names.
    Speech,
    /// The mod's mission order (`mod.json` `missions`).
    Campaign,
}

impl Page {
    pub const ALL: [(Page, &'static str); 5] = [
        (Page::Rules, "Rules and plan"),
        (Page::Ships, "Ships and players"),
        (Page::Tasks, "Tasks and the end"),
        (Page::Speech, "Speech and messages"),
        (Page::Campaign, "Campaign"),
    ];
}

fn page_id() -> egui::Id {
    egui::Id::new("missions-page")
}

/// The page the Missions tab shows.
pub fn page(ctx: &egui::Context) -> Page {
    ctx.data(|d| d.get_temp(page_id())).unwrap_or_default()
}

/// Shows `page` (a click on the page strip, a test, another tab sending the user to a part of the mission).
pub fn set_page(ctx: &egui::Context, page: Page) {
    ctx.data_mut(|d| d.insert_temp(page_id(), page));
}

/// Draws the picker, then the page strip and the page shown.
fn sections(ui: &mut egui::Ui, project: &mut Project) {
    rules_view::picker(ui, project);
    retail_notice(ui, project);
    ui.separator();
    // Campaign works without a mission; the other pages need one.
    if rules_view::selected_mission(ui.ctx()).is_none() {
        ui.label("Pick a mission above or make a new one.");
        ui.separator();
        ui.strong("Campaign");
        campaign::show(ui, project);
        return;
    }
    let mut shown = page(ui.ctx());
    ui.horizontal_wrapped(|ui| {
        for (p, label) in Page::ALL {
            ui.selectable_value(&mut shown, p, label);
        }
        ui.separator();
        report::show(ui);
    });
    set_page(ui.ctx(), shown);
    ui.separator();
    match shown {
        Page::Rules => rules_and_plan(ui, project),
        Page::Ships => ships::show(ui, project),
        Page::Tasks => tasks::show(ui, project),
        Page::Speech => speech::show(ui, project),
        Page::Campaign => campaign::show(ui, project),
    }
}

/// Width from which the rule list and the plan sit side by side; below it the plan is under the list. PROVISIONAL.
const SIDE_BY_SIDE: f32 = 800.0;

/// The rule list with the mission plan beside it (docs/phase5.md P6): the selected rule is drawn on the plan, a click on the plan
/// filters the list. The two share their state through egui memory ([`rules_view::state`]).
fn rules_and_plan(ui: &mut egui::Ui, project: &mut Project) {
    if ui.available_width() >= SIDE_BY_SIDE {
        ui.columns(2, |cols| {
            rules_view::show(&mut cols[0], project);
            plan::show(&mut cols[1], project);
        });
    } else {
        rules_view::show(ui, project);
        ui.separator();
        ui.strong("Plan");
        plan::show(ui, project);
    }
}

/// The limits of a retail mission saved as a diff (docs/phase5.md P11), shown while one is open, folded: the heading says there are
/// limits, the details are a click away. Only says what the engine's merge does.
fn retail_notice(ui: &mut egui::Ui, project: &Project) {
    let Some(id) = rules_view::selected_mission(ui.ctx()) else { return };
    let notes = retail_limits(project, &id);
    if notes.is_empty() {
        return;
    }
    egui::CollapsingHeader::new(format!("{id} changes an original mission: what is saved, and its limits")).default_open(false).show(ui, |ui| {
        for n in notes {
            ui.colored_label(crate::theme::WARNING, format!("- {n}"));
        }
    });
}
