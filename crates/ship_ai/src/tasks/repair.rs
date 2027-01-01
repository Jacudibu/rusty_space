use crate::task_creation::{TaskCreationErrorReason, TaskCreationParams};
use crate::task_lifecycle::TaskLifecycle;
use crate::task_plan::TaskPlan;
use crate::task_requirements::TaskRequirements;
use crate::utility::item_exchange::InventoryParams;
use crate::utility::shipyards::Shipyards;
use crate::utility::task_result::TaskResult;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Entity, MessageWriter, Query, Res};
use common::components::ship_task::ShipTask;
use common::components::{Health, IsDocked, Owner, Ship};
use common::constants::BevyResult;
use common::events::InventoryForProductionChangedEvent;
use common::session_data::ShipConfigurationManifest;
use common::simulation_time::SimulationTime;
use common::types::entity_wrappers::ShipEntity;
use common::types::sector_position::SectorPosition;
use common::types::ship_tasks::Repair;

#[derive(SystemParam)]
pub struct StartParams<'w, 's> {
    simulation_time: Res<'w, SimulationTime>,
    configurations: Res<'w, ShipConfigurationManifest>,
    ships: Query<'w, 's, (&'static Ship, &'static Owner, &'static Health)>,
    shipyards: Shipyards<'w, 's>,
    inventories: InventoryParams<'w, 's>,
    inventory_update_writer: MessageWriter<'w, InventoryForProductionChangedEvent>,
}

#[derive(SystemParam)]
pub struct UpdateParams<'w, 's> {
    simulation_time: Res<'w, SimulationTime>,
    ships: Query<'w, 's, (Entity, &'static ShipTask<Repair>, Option<&'static IsDocked>)>,
}

impl TaskLifecycle for Repair {
    type StartParams = StartParams<'static, 'static>;
    type UpdateParams = UpdateParams<'static, 'static>;
    type CompletionParams = Query<'static, 'static, &'static mut Health>;
    // If this gets aborted, the materials are gone. That only happens if the same is true for the shipyard.
    type CancellationParams = ();

    fn check(
        &self,
        ship: ShipEntity,
        requirements: &TaskRequirements,
    ) -> Result<SectorPosition, TaskCreationErrorReason> {
        requirements.find_shipyard(ship, self.target)
    }

    /// Nobody knows what's going to be available once the ship is there, so nothing is reserved.
    fn create_tasks(self, plan: &mut TaskPlan, _params: &mut TaskCreationParams) -> BevyResult {
        plan.dock_at(self.target.into())?;
        plan.push(self);
        // There might be others who are waiting for their turn
        plan.undock_if_necessary();
        Ok(())
    }

    /// Repairs as much as possible with what's there. That might be nothing at all, but that's no reason to give up on
    /// whatever the ship wants to do afterwards.
    fn on_started(ship: ShipEntity, task: &mut Self, params: &mut StartParams) -> BevyResult {
        let (data, owner, health) = params.ships.get(ship.into())?;
        let configuration = params.configurations.get_by_id(&data.config_id());
        let stats = &configuration
            .ok_or("There's no configuration for this ship")?
            .computed_stats;

        let station = Entity::from(task.target);
        let inventory = params.inventories.inventories.get(station)?;
        task.hull_points = if params.shipyards.can_repair(owner.faction_id, task.target) {
            stats.affordable_repairs(health.missing_hull(), |x| inventory.available_right_now(&x))
        } else {
            0
        };
        let duration = stats.repair_time(task.hull_points);
        task.finishes_at = params.simulation_time.now().add_milliseconds(duration);

        let materials = stats.repair_materials(task.hull_points);
        if !materials.is_empty() {
            params.inventories.modify(station, |inventory, items| {
                for material in &materials {
                    inventory.remove_item(material.item_id, material.amount, items);
                }
            });
            let event = InventoryForProductionChangedEvent::new(station);
            params.inventory_update_writer.write(event);
        }
        Ok(())
    }

    fn update(params: UpdateParams) -> Vec<(ShipEntity, TaskResult)> {
        let now = params.simulation_time.now();
        let ships = params.ships.iter().filter_map(|(entity, task, docked)| {
            let is_docked = docked.is_some_and(|x| Entity::from(x.at) == Entity::from(task.target));
            if !is_docked {
                return Some((entity.into(), TaskResult::Aborted));
            }
            let is_done = now.has_passed(task.finishes_at);
            is_done.then_some((entity.into(), TaskResult::Finished))
        });
        ships.collect()
    }

    fn on_completed(
        ship: ShipEntity,
        task: &Self,
        health: &mut Query<&'static mut Health>,
    ) -> BevyResult {
        health.get_mut(ship.into())?.repair(task.hull_points);
        Ok(())
    }
}
