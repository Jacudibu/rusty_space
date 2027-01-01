use crate::task_creation::{TaskCreationErrorReason, TaskCreationParams};
use crate::task_lifecycle::TaskLifecycle;
use crate::task_plan::TaskPlan;
use crate::task_requirements::TaskRequirements;
use crate::tasks::move_next_to;
use crate::utility::recycling_stations::RecyclingStations;
use crate::utility::task_result::TaskResult;
use crate::utility::tractor_beams::is_station_in_range;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Entity, MessageWriter, Query, Res, With};
use common::components::ship_task::ShipTask;
use common::components::task_kind::TaskKind;
use common::components::{Ship, TuggedBy, Wreck};
use common::constants;
use common::constants::BevyResult;
use common::events::WreckWasDeliveredEvent;
use common::simulation_time::SimulationTime;
use common::types::entity_wrappers::ShipEntity;
use common::types::sector_position::SectorPosition;
use common::types::ship_tasks::{RecycleWreck, TugWreck};

#[derive(SystemParam)]
pub struct UpdateParams<'w, 's> {
    simulation_time: Res<'w, SimulationTime>,
    ships: Query<'w, 's, (Entity, &'static ShipTask<RecycleWreck>), With<Ship>>,
    wrecks: Query<'w, 's, Option<&'static TuggedBy>, With<Wreck>>,
    positions: Query<'w, 's, &'static SectorPosition>,
    stations: RecyclingStations<'w, 's>,
}

impl UpdateParams<'_, '_> {
    fn update_ship(&self, ship: ShipEntity, task: &RecycleWreck) -> TaskResult {
        let Ok(tugged_by) = self.wrecks.get(task.wreck.into()) else {
            return TaskResult::Aborted;
        };
        if !self.stations.may_be_used_by(ship, task.station) {
            return TaskResult::Aborted;
        }
        match tugged_by {
            Some(x) if x.ship() != ship => return TaskResult::Aborted,
            // It has been lost on the way
            None => return TaskResult::NeedsNewPlan,
            Some(_) => {}
        }
        let positions = [ship.into(), task.station.into()].map(|x: Entity| self.positions.get(x));
        let [Ok(position), Ok(station)] = positions else {
            return TaskResult::Aborted;
        };
        if !is_station_in_range(position, station) {
            return TaskResult::NeedsNewPlan;
        }
        if self.simulation_time.now().has_passed(task.finishes_at) {
            TaskResult::Finished
        } else {
            TaskResult::Ongoing
        }
    }
}

impl TaskLifecycle for RecycleWreck {
    type StartParams = Res<'static, SimulationTime>;
    type UpdateParams = UpdateParams<'static, 'static>;
    type CompletionParams = MessageWriter<'static, WreckWasDeliveredEvent>;
    type CancellationParams = ();

    const CAN_BE_CANCELLED_WHILE_ACTIVE: bool = true;

    fn check(
        &self,
        ship: ShipEntity,
        requirements: &TaskRequirements,
    ) -> Result<SectorPosition, TaskCreationErrorReason> {
        if !requirements.stations.may_be_used_by(ship, self.station) {
            return Err(TaskCreationErrorReason::TargetDoesNotRecycle);
        }
        requirements.find(self.station)?;
        requirements.find_wreck(ship, self.wreck)
    }

    fn create_tasks(self, plan: &mut TaskPlan, params: &mut TaskCreationParams) -> BevyResult {
        if !(params.requirements).is_tugging(plan.ship(), self.wreck) {
            plan.move_onto_wreck(self.wreck)?;
            plan.push(TugWreck::new(self.wreck));
        }
        plan.move_to_entity(self.station.into())?;
        plan.push(self);
        Ok(())
    }

    fn on_started(
        _ship: ShipEntity,
        task: &mut Self,
        simulation_time: &mut Res<SimulationTime>,
    ) -> BevyResult {
        let now = simulation_time.now();
        task.finishes_at = now.add_seconds(constants::SECONDS_TO_MOVE_A_WRECK);
        Ok(())
    }

    fn update(params: UpdateParams) -> Vec<(ShipEntity, TaskResult)> {
        let ships = params.ships.iter().map(|(entity, task)| {
            let ship = entity.into();
            (ship, params.update_ship(ship, task))
        });
        ships.collect()
    }

    fn on_completed(
        _ship: ShipEntity,
        task: &Self,
        writer: &mut MessageWriter<WreckWasDeliveredEvent>,
    ) -> BevyResult {
        writer.write(WreckWasDeliveredEvent {
            wreck: task.wreck,
            station: task.station,
        });
        Ok(())
    }

    fn create_tasks_to_resume(self) -> Vec<TaskKind> {
        vec![move_next_to(self.station), self.into()]
    }
}
