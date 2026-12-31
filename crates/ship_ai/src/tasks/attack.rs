use crate::task_creation::{TaskCreationErrorReason, TaskCreationParams};
use crate::task_lifecycle::TaskLifecycle;
use crate::task_plan::TaskPlan;
use crate::task_requirements::TaskRequirements;
use crate::tasks::move_to_entity::{MovementTarget, approach_and_face};
use crate::utility::task_result::{ParallelTaskResults, TaskResult};
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Entity, Has, Query, Res, Time};
use common::components::ship_task::ShipTask;
use common::components::ship_velocity::ShipVelocity;
use common::components::{Engine, Guns, InSector, IsDocked, Owner, Rotation, Ship, Station};
use common::constants::BevyResult;
use common::session_data::Wars;
use common::types::entity_wrappers::ShipEntity;
use common::types::sector_position::SectorPosition;
use common::types::ship_tasks::Attack;
use economy::Inventory;
use game_data::AMMUNITION_ITEM_ID;

#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
pub struct UpdateParams<'w, 's> {
    time: Res<'w, Time>,
    wars: Res<'w, Wars>,
    targets: Query<
        'w,
        's,
        (
            &'static SectorPosition,
            &'static Owner,
            Has<InSector<Ship>>,
            Has<InSector<Station>>,
            Has<IsDocked>,
        ),
    >,
    ships: Query<
        'w,
        's,
        (
            Entity,
            &'static ShipTask<Attack>,
            &'static Owner,
            (&'static Guns, &'static Inventory),
            &'static SectorPosition,
            &'static Rotation,
            &'static Engine,
            &'static mut ShipVelocity,
        ),
    >,
}

impl TaskLifecycle for Attack {
    type StartParams = ();
    type UpdateParams = UpdateParams<'static, 'static>;
    type CompletionParams = ();
    type CancellationParams = ();

    const CAN_BE_CANCELLED_WHILE_ACTIVE: bool = true;

    fn check(
        &self,
        ship: ShipEntity,
        requirements: &TaskRequirements,
    ) -> Result<SectorPosition, TaskCreationErrorReason> {
        if !requirements.equipment.can_fight(ship) {
            return Err(TaskCreationErrorReason::ShipIsNotEquippedForThis);
        }
        requirements.find_enemy(ship, self.target)
    }

    fn create_tasks(self, plan: &mut TaskPlan, _params: &mut TaskCreationParams) -> BevyResult {
        let target = plan.position_of(self.target)?;
        plan.move_to_sector(target.sector, Some(target.local_position))?;
        plan.push(self);
        Ok(())
    }

    /// Only takes care of the movement, see `combat` (simulation) for everything else.
    fn update(mut params: UpdateParams) -> Vec<(ShipEntity, TaskResult)> {
        let results = ParallelTaskResults::default();
        let delta_seconds = params.time.delta_secs();

        params.ships.par_iter_mut().for_each(
            |(entity, task, owner, (guns, inventory), position, rotation, engine, mut velocity)| {
                let target = params.targets.get(task.target.into());
                let Ok((target_position, other, is_ship, is_station, is_docked)) = target else {
                    // Most likely, that's because there's nothing left of it
                    results.add(entity, TaskResult::Finished);
                    return;
                };
                if !params.wars.are_enemies(owner.faction_id, other.faction_id) {
                    // Stations get a new owner together with their sector
                    results.add(entity, TaskResult::Finished);
                    return;
                }
                let is_in_sector = is_ship || is_station;
                let has_left = target_position.sector != position.sector || !is_in_sector;
                if is_docked || (has_left && !task.pursue) {
                    // Nobody is able to reach it anymore
                    results.add(entity, TaskResult::Finished);
                    return;
                }
                if target_position.sector != position.sector {
                    results.add(entity, TaskResult::NeedsNewPlan);
                    return;
                }

                let ammunition = inventory.available_right_now(&AMMUNITION_ITEM_ID);
                let Some(combat_distance) = guns.combat_distance(ammunition) else {
                    // There's no point in getting any closer
                    results.add(entity, TaskResult::Finished);
                    return;
                };

                approach_and_face(
                    position,
                    rotation,
                    MovementTarget {
                        local_position: target_position.local_position,
                        desired_distance: combat_distance,
                        stop_at_target: true,
                    },
                    engine,
                    &mut velocity,
                    delta_seconds,
                );
            },
        );

        results.into_vec()
    }

    fn target_position(&self, positions: &Query<&SectorPosition>) -> Option<SectorPosition> {
        positions.get(self.target.into()).ok().copied()
    }
}
