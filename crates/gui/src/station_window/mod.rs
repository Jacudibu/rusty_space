//! The window in which players decide which modules a station consists of.

mod draft;
mod module_table;
mod overview;
mod production_rates;

use crate::icons::UiIcons;
use crate::scroll_area::create_scroll_area;
use crate::station_window::draft::{Draft, PlanContext};
use bevy::app::{App, Plugin};
use bevy::ecs::system::SystemParam;
use bevy::prelude::{
    Commands, Entity, IntoScheduleConfigs, Name, OnEnter, OnExit, Query, Res, ResMut, Resource,
    in_state, not,
};
use bevy_egui::egui::{self, Align2, Color32, RichText};
use bevy_egui::{EguiContexts, EguiPrimaryContextPass};
use common::components::production_facility::ProductionFacility;
use common::components::shipyard::Shipyard;
use common::components::{
    ConstructionSite, InSector, Owner, Station, StationExtensions, Workforce,
};
use common::constants::BevyResult;
use common::states::ApplicationState;
use common::stock_planner::StockPlanner;
use common::types::entity_id_map::StationIdMap;
use common::types::entity_wrappers::SectorEntity;
use common::types::module_counts::ModuleCounts;
use common::types::module_plan::{ModuleChanges, ModulePlan};
use common::types::persistent_entity_id::PersistentStationId;
use game_data::{ConstructableModuleId, ConstructableModules, GameData};
use player_commands::{
    ModuleRequirements, PendingCommands, PlayerCommand, PlayerCommandWriter, SentCommand,
};
use player_input::{ConstructionMode, ConstructionSiteTarget, PlannedStation};

pub const WARNING_COLOR: Color32 = Color32::ORANGE;

/// There's going to be more of it.
const INCREASE_COLOR: Color32 = Color32::from_rgb(0x7c, 0xc4, 0xff);
/// There's going to be less of it, or the station needs it.
const DECREASE_COLOR: Color32 = Color32::from_rgb(0xff, 0xb0, 0x4d);

/// Provides a window for new stations, and for those that are already there.
pub struct StationWindowPlugin;
impl Plugin for StationWindowPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<StationWindow>()
            .add_systems(OnExit(ApplicationState::InGame), reset)
            // There's only space for one of them
            .add_systems(OnEnter(ConstructionMode::On), close)
            .add_systems(
                EguiPrimaryContextPass,
                (
                    draw_new_station.run_if(in_state(ConstructionMode::On)),
                    draw_existing_station.run_if(not(in_state(ConstructionMode::On))),
                )
                    .run_if(in_state(ApplicationState::InGame)),
            );
    }
}

/// Which station the player is working on right now, and what they want to change.
#[derive(Resource, Default)]
pub struct StationWindow {
    opened: Option<(PersistentStationId, Draft)>,
    /// Everything that was sent, but hasn't been executed yet. Until then, it should look as if it has already happened.
    sent: Vec<(SentCommand, PersistentStationId, ModuleChanges)>,
}

impl StationWindow {
    pub fn toggle(&mut self, station: PersistentStationId) {
        let is_open = self.is_open(station);
        self.opened = (!is_open).then(|| (station, Draft::default()));
    }

    pub fn is_open(&self, station: PersistentStationId) -> bool {
        self.opened.as_ref().is_some_and(|(x, _)| *x == station)
    }
}

/// Other universes have other stations.
fn reset(mut commands: Commands) {
    commands.insert_resource(StationWindow::default());
}

fn close(mut window: ResMut<StationWindow>) {
    window.opened = None;
}

/// Everything there is to know about modules, no matter which station they belong to.
#[derive(SystemParam)]
struct WindowContext<'w, 's> {
    game_data: GameData<'w>,
    modules: ConstructableModules<'w>,
    stock_planner: StockPlanner<'w>,
    requirements: ModuleRequirements<'w, 's>,
    icons: Res<'w, UiIcons>,
}

impl WindowContext<'_, '_> {
    /// Nobody knows yet where new stations are going to be, so there might be a star.
    fn is_available(&self, module: &ConstructableModuleId, sector: Option<SectorEntity>) -> bool {
        sector.is_none_or(|x| self.requirements.are_met(module, x))
    }
}

fn create_window(title: &str) -> egui::Window<'_> {
    egui::Window::new(title)
        // Buttons would move away while somebody clicks on them if it grew in both directions
        .anchor(Align2::RIGHT_TOP, egui::Vec2::ZERO)
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
}

fn draw_new_station(
    mut egui: EguiContexts,
    mut planned_station: ResMut<PlannedStation>,
    target: Option<Res<ConstructionSiteTarget>>,
    context: WindowContext,
) -> BevyResult {
    create_window("New Station").show(egui.ctx_mut()?, |ui| {
        create_scroll_area(ui).show(ui, |ui| {
            ui.heading("New Station");
            ui.horizontal(|ui| {
                ui.label("Name");
                ui.text_edit_singleline(&mut planned_station.entered_name);
            });

            let base = ModulePlan::default();
            let mut draft = Draft::new(planned_station.modules.clone());
            let plan_context = PlanContext {
                context: &context,
                base: &base,
                sector: None,
            };
            module_table::draw_modules(ui, &plan_context, &mut draft);
            ui.separator();
            overview::draw_overview(ui, &plan_context, None, &mut draft);

            let changes = draft.changes(&plan_context);
            if planned_station.modules != changes {
                planned_station.modules = changes;
            }

            ui.separator();
            if planned_station.is_empty() {
                ui.label("Add at least one module to place this station.");
                return;
            }
            match target.as_ref().and_then(|x| x.problem()) {
                Some(problem) if target.as_ref().is_some_and(|x| x.sector_pos.is_some()) => {
                    ui.colored_label(WARNING_COLOR, problem.to_string())
                }
                _ => ui.label("Click on the map to place it, press V to cancel."),
            };
        });
    });
    Ok(())
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn draw_existing_station(
    mut egui: EguiContexts,
    mut window: ResMut<StationWindow>,
    context: WindowContext,
    stations: Query<(
        &Name,
        &Station,
        &Owner,
        &InSector<Station>,
        &StationExtensions,
        Option<&ProductionFacility>,
        Option<&Shipyard>,
        &Workforce,
    )>,
    construction_sites: Query<&ConstructionSite>,
    station_ids: Res<StationIdMap>,
    pending_commands: Res<PendingCommands>,
    mut player_commands: PlayerCommandWriter,
) -> BevyResult {
    let window = &mut *window;
    window
        .sent
        .retain(|(command, ..)| pending_commands.contains(*command));
    let Some((id, draft)) = &mut window.opened else {
        return Ok(());
    };
    let id = *id;

    let station = station_ids.get_entity(&id);
    let station = station.and_then(|x| stations.get(Entity::from(*x)).ok());
    let Some((name, station, _, sector, extensions, production, shipyard, workforce)) =
        station.filter(|(_, _, owner, ..)| player_commands.owns(owner))
    else {
        // Somebody else might have claimed the sector
        window.opened = None;
        return Ok(());
    };

    let construction_site = station.construction_site;
    let mut base = ModulePlan::new(
        ModuleCounts::new(extensions, production, shipyard),
        construction_site.and_then(|x| construction_sites.get(x.into()).ok()),
    );
    for (_, _, changes) in window.sent.iter().filter(|(_, station, _)| *station == id) {
        draft::apply(&mut base, changes, &context.modules);
    }
    let plan_context = PlanContext {
        context: &context,
        base: &base,
        sector: Some(sector.sector()),
    };

    let mut is_open = true;
    create_window("Station").show(egui.ctx_mut()?, |ui| {
        create_scroll_area(ui).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading(name.as_str());
                ui.weak(describe_amounts(&base, &draft.plan(&plan_context)));
            });
            module_table::draw_modules(ui, &plan_context, draft);
            ui.separator();
            overview::draw_overview(ui, &plan_context, Some(workforce), draft);

            ui.separator();
            ui.horizontal(|ui| {
                let amount = draft.amount_of_changes(&plan_context);
                let text = match amount {
                    0 => "Apply".to_string(),
                    1 => "Apply 1 change".to_string(),
                    _ => format!("Apply {amount} changes"),
                };
                let apply = egui::Button::new(RichText::new(text).strong());
                if ui.add_enabled(amount > 0, apply).clicked() {
                    let changes = draft.changes(&plan_context);
                    let command = player_commands.send(PlayerCommand::ChangeModules {
                        station: id,
                        changes: changes.clone(),
                    });
                    window.sent.push((command, id, changes));
                    *draft = Draft::default();
                }
                let discard = egui::Button::new("Discard");
                if ui.add_enabled(amount > 0, discard).clicked() {
                    *draft = Draft::default();
                }
                is_open = !ui.button("Close").clicked();
            });
        });
    });
    if !is_open {
        window.opened = None;
    }
    Ok(())
}

fn describe_amounts(base: &ModulePlan, plan: &ModulePlan) -> String {
    let now = base.amount_built();
    let then: u32 = plan.amounts().values().sum();
    if now == then {
        format!("{now} modules")
    } else {
        format!("{now} modules now, {then} once everything is built")
    }
}

/// The color of something that's going to change. None if it isn't.
fn change_color(before: f32, after: f32) -> Option<Color32> {
    if after > before {
        Some(INCREASE_COLOR)
    } else if after < before {
        Some(DECREASE_COLOR)
    } else {
        None
    }
}

/// Large ones are hard to read without any separators, and nobody cares about more than one decimal.
fn format_number(number: f32) -> String {
    let tenths = (number * 10.0).round() as u64;
    let digits = (tenths / 10).to_string();
    let mut result = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            result.push(',');
        }
        result.push(digit);
    }
    match tenths % 10 {
        0 => result,
        decimal => format!("{result}.{decimal}"),
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case(0.0, "0")]
    #[case(7.5, "7.5")]
    #[case(59.99, "60")]
    #[case(999.0, "999")]
    #[case(50_000.0, "50,000")]
    #[case(1_234_567.0, "1,234,567")]
    fn numbers_are_easy_to_read(#[case] number: f32, #[case] expected: &str) {
        assert_eq!(expected, format_number(number));
    }
}
