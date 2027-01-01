use crate::task_creation::{TaskCreationErrorReason, TaskCreationParams};
use crate::task_lifecycle::TaskLifecycle;
use crate::task_plan::TaskPlan;
use crate::task_requirements::TaskRequirements;
use crate::tasks::{move_onto_wreck, move_wreck_to};
use crate::utility::recycling_stations::RecyclingStations;
use crate::utility::task_result::TaskResult;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Commands, Entity, Query, With};
use common::components::ship_task::ShipTask;
use common::components::task_kind::TaskKind;
use common::components::{PulledBy, Ship, TuggedBy, Wreck};
use common::constants;
use common::constants::BevyResult;
use common::types::entity_wrappers::ShipEntity;
use common::types::sector_position::SectorPosition;
use common::types::ship_tasks::{RecycleWreck, TugWreck};

#[derive(SystemParam)]
pub struct UpdateParams<'w, 's> {
    ships: Query<'w, 's, (Entity, &'static ShipTask<RecycleWreck>), With<Ship>>,
    wrecks: Query<'w, 's, (&'static SectorPosition, Option<&'static TuggedBy>), With<Wreck>>,
    positions: Query<'w, 's, &'static SectorPosition>,
    stations: RecyclingStations<'w, 's>,
}

impl UpdateParams<'_, '_> {
    fn update_ship(&self, ship: ShipEntity, task: &RecycleWreck) -> TaskResult {
        let Ok((position, tugged_by)) = self.wrecks.get(task.wreck.into()) else {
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
        let Ok(station) = self.positions.get(task.station.into()) else {
            return TaskResult::Aborted;
        };
        if position.is_within(station, constants::TRACTOR_BEAM_RANGE_OF_STATIONS) {
            TaskResult::Finished
        } else {
            TaskResult::NeedsNewPlan
        }
    }
}

impl TaskLifecycle for RecycleWreck {
    type StartParams = ();
    type UpdateParams = UpdateParams<'static, 'static>;
    type CompletionParams = Commands<'static, 'static>;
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
            plan.move_like(move_onto_wreck(self.wreck))?;
            plan.push(TugWreck::new(self.wreck));
        }
        plan.move_like(move_wreck_to(self.station))?;
        plan.push(self);
        Ok(())
    }

    fn update(params: UpdateParams) -> Vec<(ShipEntity, TaskResult)> {
        let ships = params.ships.iter().map(|(entity, task)| {
            let ship = entity.into();
            (ship, params.update_ship(ship, task))
        });
        ships.collect()
    }

    /// That's always the station the ship was told to go to, even if another one is closer.
    fn on_completed(_ship: ShipEntity, task: &Self, commands: &mut Commands) -> BevyResult {
        let mut wreck = commands.get_entity(task.wreck.into())?;
        let station = task.station;
        wreck.remove::<TuggedBy>().insert(PulledBy { station });
        Ok(())
    }

    fn create_tasks_to_resume(self) -> Vec<TaskKind> {
        vec![move_wreck_to(self.station).into(), self.into()]
    }
}
