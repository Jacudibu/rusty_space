use crate::task_creation::{TaskCreationErrorReason, TaskCreationParams};
use crate::task_lifecycle::TaskLifecycle;
use crate::task_plan::TaskPlan;
use crate::task_requirements::TaskRequirements;
use crate::utility::task_result::TaskResult;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Entity, Query, Vec2};
use common::components::ship_task::ShipTask;
use common::components::{InSector, Ship};
use common::constants::BevyResult;
use common::types::entity_wrappers::ShipEntity;
use common::types::sector_position::SectorPosition;
use common::types::ship_tasks::MoveToSector;

#[derive(SystemParam)]
pub struct UpdateParams<'w, 's> {
    ships: Query<
        'w,
        's,
        (
            Entity,
            &'static ShipTask<MoveToSector>,
            &'static InSector<Ship>,
        ),
    >,
}

impl TaskLifecycle for MoveToSector {
    type StartParams = ();
    type UpdateParams = UpdateParams<'static, 'static>;
    type CompletionParams = ();
    type CancellationParams = ();

    const CAN_BE_CANCELLED_WHILE_ACTIVE: bool = true;

    fn check(
        &self,
        _ship: ShipEntity,
        _requirements: &TaskRequirements,
    ) -> Result<SectorPosition, TaskCreationErrorReason> {
        Ok(SectorPosition::new(self.sector, Vec2::ZERO))
    }

    /// This only adds the tasks required to travel through the necessary gates, but not this task itself.
    fn create_tasks(self, plan: &mut TaskPlan, _params: &mut TaskCreationParams) -> BevyResult {
        plan.move_to_sector(self.sector, None)
    }

    /// As this task is never added to a queue by [Self::create_tasks], all we need to do is to verify that we are where we want to be.
    fn update(params: UpdateParams) -> Vec<(ShipEntity, TaskResult)> {
        params
            .ships
            .iter()
            .map(|(entity, task, in_sector)| {
                let result = if in_sector.sector() == task.sector {
                    TaskResult::Finished
                } else {
                    TaskResult::Aborted
                };
                (entity.into(), result)
            })
            .collect()
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::test_helpers::*;
    use bevy::prelude::Vec2;
    use common::session_data::ship_configs::MOCK_TRANSPORT_SHIP_CONFIG_ID;
    use common::types::local_hex_position::LocalHexPosition;
    use hexx::Hex;

    fn move_to(sector: Entity) -> MoveToSector {
        MoveToSector {
            sector: sector.into(),
        }
    }

    #[test]
    fn creation_uses_all_gates_along_the_way() {
        let far_right = Hex::new(2, 0);
        let mut universe = create_test_app();
        for sector in [LEFT_SECTOR, RIGHT_SECTOR, far_right] {
            universe.sectors.add(sector);
        }
        universe
            .gate_pairs
            .add(left(100.0, 0.0), right(-100.0, 0.0));
        universe.gate_pairs.add(
            right(100.0, 0.0),
            LocalHexPosition::new(far_right, Vec2::new(-100.0, 0.0)),
        );
        add_ships(&mut universe, MOCK_TRANSPORT_SHIP_CONFIG_ID, 1);
        let mut app = universe.build();
        let [ship] = find_ships(&mut app);
        let target = find_sector(&mut app, far_right);

        assert_eq!(
            vec!["MoveToEntity", "UseGate", "MoveToEntity", "UseGate"],
            plan(&mut app, ship, move_to(target))
        );
        run_until(&mut app, 3000, "the ship to arrive", |app| {
            is_idle(app, ship)
        });
        assert_eq!(target, sector_of(&app, ship));
    }

    #[test]
    fn creation_does_nothing_if_already_there() {
        let mut universe = ConnectedSectors::new();
        let task = move_to(universe.left_sector);

        assert!(plan(&mut universe.app, universe.ship, task).is_empty());
    }

    #[test]
    fn creation_fails_if_there_is_no_path() {
        let mut universe = create_test_app();
        universe.sectors.add(LEFT_SECTOR);
        universe.sectors.add(RIGHT_SECTOR);
        add_ships(&mut universe, MOCK_TRANSPORT_SHIP_CONFIG_ID, 1);
        let mut app = universe.build();
        let [ship] = find_ships(&mut app);
        let target = find_sector(&mut app, RIGHT_SECTOR);

        assert!(plan(&mut app, ship, move_to(target)).is_empty());
    }

    #[test]
    fn execution_only_verifies_that_we_are_in_the_correct_sector() {
        let ConnectedSectors {
            mut app,
            ship,
            left_sector,
            right_sector,
        } = ConnectedSectors::new();

        execute(&mut app, ship, [move_to(left_sector).into(), wait(ship)]);
        app.update();
        assert_eq!(vec!["AwaitingSignal"], planned_tasks(&app, ship));

        cancel(&mut app, ship);
        execute(&mut app, ship, [move_to(right_sector).into(), wait(ship)]);
        app.update();
        assert!(is_idle(&app, ship));
    }
}
