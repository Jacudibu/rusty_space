use crate::task_creation::{TaskCreationErrorReason, TaskCreationParams};
use crate::task_lifecycle::TaskLifecycle;
use crate::task_plan::TaskPlan;
use crate::task_requirements::TaskRequirements;
use crate::tasks::move_next_to;
use crate::utility::task_result::TaskResult;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Entity, Query, Res};
use common::components::ship_task::ShipTask;
use common::components::task_kind::TaskKind;
use common::components::{ConstructionSite, Ship};
use common::constants::BevyResult;
use common::events::task_events::CancelledTaskState;
use common::sector_ownership::SectorOwnership;
use common::session_data::ShipConfigurationManifest;
use common::types::entity_wrappers::ShipEntity;
use common::types::sector_position::SectorPosition;
use common::types::ship_tasks::Construct;

#[derive(SystemParam)]
pub struct StartParams<'w, 's> {
    ships: Query<'w, 's, &'static Ship>,
    construction_sites: Query<'w, 's, &'static mut ConstructionSite>,
    ship_configurations: Res<'w, ShipConfigurationManifest>,
}

#[derive(SystemParam)]
pub struct UpdateParams<'w, 's> {
    ships: Query<'w, 's, (Entity, &'static ShipTask<Construct>)>,
    construction_sites: Query<'w, 's, &'static ConstructionSite>,
    ownership: SectorOwnership<'w, 's>,
}

impl TaskLifecycle for Construct {
    type StartParams = StartParams<'static, 'static>;
    type UpdateParams = UpdateParams<'static, 'static>;
    type CompletionParams = ();
    type CancellationParams = Query<'static, 'static, &'static mut ConstructionSite>;

    const CAN_BE_CANCELLED_WHILE_ACTIVE: bool = true;

    fn check(
        &self,
        ship: ShipEntity,
        requirements: &TaskRequirements,
    ) -> Result<SectorPosition, TaskCreationErrorReason> {
        if !requirements.equipment.can_construct(ship) {
            return Err(TaskCreationErrorReason::ShipIsNotEquippedForThis);
        }
        let position = requirements.find(self.target)?;
        if !requirements.has_power(self.target) {
            return Err(TaskCreationErrorReason::TargetHasNoPower);
        }
        if !requirements.needs_ships(self.target) {
            return Err(TaskCreationErrorReason::TargetNeedsNoShips);
        }
        Ok(position)
    }

    fn create_tasks(self, plan: &mut TaskPlan, _params: &mut TaskCreationParams) -> BevyResult {
        plan.move_to_entity(self.target.into())?;
        plan.push(self);
        Ok(())
    }

    fn on_started(ship: ShipEntity, task: &mut Self, params: &mut StartParams) -> BevyResult {
        let Ok(mut construction_site) = params.construction_sites.get_mut(task.target.into())
        else {
            // It has been completed while we were on our way. The next update is going to finish this task.
            return Ok(());
        };

        let config_id = params.ships.get(ship.into())?.config_id();
        let build_power = params
            .ship_configurations
            .get_by_id(&config_id)
            .ok_or("Ship configuration doesn't exist")?
            .computed_stats
            .build_power
            .ok_or("Ship doesn't have any build power")?;

        construction_site.register_ship(ship, build_power);
        Ok(())
    }

    /// Construction progress is handled by the construction site itself, which despawns once everything has been built.
    /// Nobody knows how long it's going to take until there's power again, so there's no point in waiting for that.
    fn update(params: UpdateParams) -> Vec<(ShipEntity, TaskResult)> {
        params
            .ships
            .iter()
            .filter_map(|(entity, task)| {
                let result = match params.construction_sites.get(task.target.into()) {
                    Ok(site) if params.ownership.has_power(site.station) => return None,
                    Ok(_) => TaskResult::Aborted,
                    Err(_) => TaskResult::Finished,
                };
                Some((entity.into(), result))
            })
            .collect()
    }

    fn on_cancelled(
        ship: ShipEntity,
        task: &Self,
        _state: CancelledTaskState,
        construction_sites: &mut Query<&mut ConstructionSite>,
    ) -> BevyResult {
        if let Ok(mut site) = construction_sites.get_mut(task.target.into()) {
            site.deregister_ship(ship);
        }
        Ok(())
    }

    fn create_tasks_to_resume(self) -> Vec<TaskKind> {
        vec![move_next_to(self.target), self.into()]
    }

    fn target_position(&self, positions: &Query<&SectorPosition>) -> Option<SectorPosition> {
        positions.get(self.target.into()).ok().copied()
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::test_helpers::*;
    use bevy::prelude::App;
    use common::session_data::ShipConfigId;
    use common::session_data::ship_configs::{
        MOCK_CONSTRUCTION_SHIP_CONFIG_ID, MOCK_TRANSPORT_SHIP_CONFIG_ID,
    };
    use common::types::persistent_entity_id::PersistentFactionId;
    use game_data::{ConstructableModuleId, REFINED_METALS_PRODUCTION_MODULE_T0_ID};

    fn create_app<const SHIPS: usize>(config: ShipConfigId) -> (App, Entity, [Entity; SHIPS]) {
        let mut universe = create_test_app();
        let faction = PersistentFactionId::next();
        universe.sectors.add(LEFT_SECTOR).with_owner(faction);
        universe
            .stations
            .add(left(0.0, 100.0), "Station", faction)
            .with_construction_site(
                vec![ConstructableModuleId::ProductionModule(
                    REFINED_METALS_PRODUCTION_MODULE_T0_ID,
                )],
                0.0,
            );
        add_ships(&mut universe, config, SHIPS);

        let mut app = universe.build();
        let site = single::<ConstructionSite>(&mut app);
        let ships = find_ships(&mut app);
        (app, site, ships)
    }

    fn construct(site: Entity) -> Construct {
        Construct {
            target: site.into(),
        }
    }

    fn build_power_of_a_single_ship(app: &App) -> u32 {
        app.world()
            .resource::<ShipConfigurationManifest>()
            .get_by_id(&MOCK_CONSTRUCTION_SHIP_CONFIG_ID)
            .unwrap()
            .computed_stats
            .build_power
            .unwrap()
    }

    /// Asserts that exactly these ships are working on the construction site.
    fn assert_workers(app: &App, site: Entity, ships: &[Entity]) {
        let build_power = build_power_of_a_single_ship(app);
        let site = get::<ConstructionSite>(app, site);

        let workers: Vec<_> = site.construction_ships.iter().collect();
        let mut expected: Vec<_> = ships.iter().map(ShipEntity::from).collect();
        expected.sort();
        assert_eq!(
            expected
                .iter()
                .map(|x| (x, &build_power))
                .collect::<Vec<_>>(),
            workers
        );
        assert_eq!(
            build_power * ships.len() as u32,
            site.total_build_power_of_ships
        );
    }

    #[test]
    fn creation_moves_to_the_construction_site_first() {
        let (mut app, site, [ship]) = create_app(MOCK_CONSTRUCTION_SHIP_CONFIG_ID);

        assert_eq!(
            vec!["MoveToEntity", "Construct"],
            plan(&mut app, ship, construct(site))
        );
        assert_workers(&app, site, &[]);
    }

    #[test]
    fn active_ships_add_their_build_power_to_the_site() {
        let (mut app, site, [first, second]) = create_app(MOCK_CONSTRUCTION_SHIP_CONFIG_ID);

        execute(&mut app, first, [construct(site).into()]);
        assert_workers(&app, site, &[first]);
        execute(&mut app, second, [construct(site).into()]);
        assert_workers(&app, site, &[first, second]);

        cancel(&mut app, first);
        assert!(is_idle(&app, first));
        assert_workers(&app, site, &[second]);
    }

    #[test]
    fn registering_a_ship_twice_only_counts_once() {
        let (mut app, site, [ship]) = create_app(MOCK_CONSTRUCTION_SHIP_CONFIG_ID);
        let build_power = build_power_of_a_single_ship(&app);

        let mut construction_site = app.world_mut().get_mut::<ConstructionSite>(site).unwrap();
        construction_site.register_ship(ship.into(), build_power);
        construction_site.register_ship(ship.into(), build_power);
        assert_workers(&app, site, &[ship]);
    }

    #[test]
    fn ships_keep_working_until_the_site_is_gone() {
        let (mut app, site, [ship]) = create_app(MOCK_CONSTRUCTION_SHIP_CONFIG_ID);
        execute(&mut app, ship, [construct(site).into(), wait(ship)]);
        run_ticks(&mut app, 50);
        assert!(is_executing::<Construct>(&app, ship));

        app.world_mut().entity_mut(site).despawn();
        app.update();
        assert_eq!(vec!["AwaitingSignal"], planned_tasks(&app, ship));
    }

    #[test]
    fn finishes_if_the_site_was_completed_before_the_ship_arrived() {
        let (mut app, site, [ship]) = create_app(MOCK_CONSTRUCTION_SHIP_CONFIG_ID);
        app.world_mut().entity_mut(site).despawn();

        execute(&mut app, ship, [construct(site).into(), wait(ship)]);
        app.update();
        assert_eq!(vec!["AwaitingSignal"], planned_tasks(&app, ship));
    }

    #[test]
    fn aborts_if_the_ship_is_not_able_to_construct_anything() {
        let (mut app, site, [ship]) = create_app(MOCK_TRANSPORT_SHIP_CONFIG_ID);

        execute(&mut app, ship, [construct(site).into(), wait(ship)]);
        app.update();
        assert!(is_idle(&app, ship));
        assert_workers(&app, site, &[]);
    }

    #[test]
    fn needs_to_return_to_the_site_after_an_interruption() {
        let tasks = construct(Entity::PLACEHOLDER).create_tasks_to_resume();
        assert_eq!(vec!["MoveToEntity", "Construct"], names(&tasks));
    }
}
