use crate::session_data::{Fleets, ShipTemplateChangedEvent, Wars};
use crate::simulation_time::SimulationTimePlugin;
use crate::system_sets::SimulationSystemsPlugin;
use crate::types::map_layout::MapLayout;
use bevy::app::{App, Plugin};
use bevy::prelude::AppExtStates;

pub mod combat;
pub mod commands;
pub mod components;
pub mod constants;
pub mod enemy_search;
pub mod energy_demand;
pub mod events;
pub mod geometry;
pub mod interpolation;
pub mod producers;
pub mod sector_ownership;
pub mod sector_upgrades;
pub mod session_data;
pub mod shared_logic;
pub mod simulation_time;
pub mod states;
pub mod stock_planner;
pub mod system_sets;
pub mod types;
pub mod upgrade_rules;
pub mod workforce_demand;

/// Registers all the things inside the common crate.
pub struct CommonPlugin;
impl Plugin for CommonPlugin {
    fn build(&self, app: &mut App) {
        app.init_state::<states::ApplicationState>();
        app.add_sub_state::<states::SimulationState>();
        app.add_sub_state::<states::MenuState>();

        app.init_resource::<MapLayout>();
        app.init_resource::<Fleets>();
        app.init_resource::<Wars>();
        app.add_message::<ShipTemplateChangedEvent>();

        SimulationSystemsPlugin::ensure_is_added(app);
        app.add_plugins(SimulationTimePlugin);
    }
}
