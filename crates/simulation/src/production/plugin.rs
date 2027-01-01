use crate::generators::GeneratorSystems;
use crate::production::state::GlobalProductionState;
use crate::production::{
    inventory_update_event, production_runner, production_started_event, recycling, ship_orders,
    ships_for_fleets, state,
};
use crate::workforce;
use bevy::app::{App, Plugin};
use bevy::prelude::{FixedUpdate, IntoScheduleConfigs, OnEnter, on_message};
use common::commands::{ChangeShipOrdersCommand, SupplyFleetsCommand};
use common::events::{InventoryForProductionChangedEvent, ShipWasBuiltEvent};
use common::session_data::ShipTemplateChangedEvent;
use common::states::ApplicationState;
use common::system_sets::SimulationSystems;

/// Handles everything production related.
pub struct ProductionPlugin;
impl Plugin for ProductionPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<ChangeShipOrdersCommand>()
            .add_message::<SupplyFleetsCommand>()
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
                    ships_for_fleets::change_supply,
                    ship_orders::check_orders_of_changed_templates
                        .run_if(on_message::<ShipTemplateChangedEvent>),
                    workforce::update_workforce.run_if(workforce::is_time_to_update),
                    production_runner::check_if_production_is_finished_and_start_new_one,
                    inventory_update_event::start_production_in_new_facilities,
                    // Frees up some space, and adds new ingredients
                    recycling::recycle_wrecks,
                    inventory_update_event::handle_inventory_updates,
                    ships_for_fleets::build_ships_for_fleets.run_if(workforce::is_time_to_update),
                    ship_orders::update_stock_of_shipyards,
                    production_started_event::on_production_started,
                )
                    .chain()
                    .after(GeneratorSystems)
                    .in_set(SimulationSystems::Production),
            );
    }
}
