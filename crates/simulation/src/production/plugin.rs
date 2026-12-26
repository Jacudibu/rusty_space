use crate::production::state::GlobalProductionState;
use crate::production::{
    inventory_update_event, production_runner, production_started_event, ship_orders, state,
};
use bevy::app::{App, Plugin};
use bevy::prelude::{FixedUpdate, IntoScheduleConfigs, OnEnter};
use common::commands::ChangeShipOrdersCommand;
use common::events::{InventoryForProductionChangedEvent, ShipWasBuiltEvent};
use common::states::ApplicationState;
use common::system_sets::SimulationSystems;

/// Handles everything production related.
pub struct ProductionPlugin;
impl Plugin for ProductionPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<ChangeShipOrdersCommand>()
            .add_message::<production_started_event::ProductionStartedEvent>()
            .add_message::<InventoryForProductionChangedEvent>()
            .add_message::<ShipWasBuiltEvent>()
            .insert_resource(GlobalProductionState::default())
            .add_systems(
                OnEnter(ApplicationState::InGame),
                state::rebuild_production_state,
            )
            .add_systems(
                FixedUpdate,
                (
                    ship_orders::change_ship_orders,
                    production_runner::check_if_production_is_finished_and_start_new_one,
                    inventory_update_event::start_production_in_new_facilities,
                    inventory_update_event::handle_inventory_updates,
                    production_started_event::on_production_started,
                )
                    .chain()
                    .in_set(SimulationSystems::Production),
            );
    }
}
