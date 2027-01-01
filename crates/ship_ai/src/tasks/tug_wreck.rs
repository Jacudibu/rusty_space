use crate::task_creation::{TaskCreationErrorReason, TaskCreationParams};
use crate::task_lifecycle::TaskLifecycle;
use crate::task_plan::TaskPlan;
use crate::task_requirements::TaskRequirements;
use crate::tasks::move_onto_wreck;
use crate::utility::task_result::TaskResult;
use crate::utility::tractor_beams::is_wreck_in_range;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Commands, Entity, Has, Query, Res, With};
use common::components::ship_task::ShipTask;
use common::components::task_kind::TaskKind;
use common::components::{PulledBy, TuggedBy, Wreck};
use common::constants;
use common::constants::BevyResult;
use common::simulation_time::SimulationTime;
use common::types::entity_wrappers::ShipEntity;
use common::types::sector_position::SectorPosition;
use common::types::ship_tasks::TugWreck;

#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
pub struct UpdateParams<'w, 's> {
    simulation_time: Res<'w, SimulationTime>,
    ships: Query<'w, 's, (Entity, &'static ShipTask<TugWreck>, &'static SectorPosition)>,
    wrecks: Query<
        'w,
        's,
        (
            &'static SectorPosition,
            Option<&'static TuggedBy>,
            Has<PulledBy>,
        ),
        With<Wreck>,
    >,
}

/// On its own, this isn't of any use, because ships let go of every wreck which they aren't going to recycle.
impl TaskLifecycle for TugWreck {
    type StartParams = Res<'static, SimulationTime>;
    type UpdateParams = UpdateParams<'static, 'static>;
    type CompletionParams = Commands<'static, 'static>;
    type CancellationParams = ();

    const CAN_BE_CANCELLED_WHILE_ACTIVE: bool = true;

    fn check(
        &self,
        ship: ShipEntity,
        requirements: &TaskRequirements,
    ) -> Result<SectorPosition, TaskCreationErrorReason> {
        requirements.find_wreck(ship, self.wreck)
    }

    fn create_tasks(self, plan: &mut TaskPlan, _params: &mut TaskCreationParams) -> BevyResult {
        plan.move_like(move_onto_wreck(self.wreck))?;
        plan.push(self);
        Ok(())
    }

    fn on_started(
        _ship: ShipEntity,
        task: &mut Self,
        simulation_time: &mut Res<SimulationTime>,
    ) -> BevyResult {
        let now = simulation_time.now();
        task.finishes_at = now.add_seconds(constants::SECONDS_TO_ATTACH_A_WRECK);
        Ok(())
    }

    fn update(params: UpdateParams) -> Vec<(ShipEntity, TaskResult)> {
        let now = params.simulation_time.now();
        let ships = params.ships.iter().filter_map(|(entity, task, position)| {
            let ship = ShipEntity::from(entity);
            let result = match params.wrecks.get(task.wreck.into()) {
                Err(_) => TaskResult::Aborted,
                Ok((_, tugged_by, is_pulled))
                    if is_pulled || tugged_by.is_some_and(|x| x.ship() != ship) =>
                {
                    // Somebody else was faster
                    TaskResult::Aborted
                }
                Ok((target, ..)) if !is_wreck_in_range(position, target) => {
                    TaskResult::NeedsNewPlan
                }
                Ok(_) if now.has_passed(task.finishes_at) => TaskResult::Finished,
                Ok(_) => return None,
            };
            Some((ship, result))
        });
        ships.collect()
    }

    /// If there's more than one ship at the same time, the last one wins. All the others notice that later on.
    fn on_completed(ship: ShipEntity, task: &Self, commands: &mut Commands) -> BevyResult {
        let mut wreck = commands.get_entity(task.wreck.into())?;
        wreck.insert(TuggedBy::new(ship));
        Ok(())
    }

    fn create_tasks_to_resume(self) -> Vec<TaskKind> {
        vec![move_onto_wreck(self.wreck).into(), self.into()]
    }
}
