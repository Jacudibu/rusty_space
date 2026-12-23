use crate::task_lifecycle::TaskLifecycle;
use crate::task_plan::TaskPlan;
use crate::tasks::move_next_to;
use crate::utility::ship_task::ShipTask;
use crate::utility::task_result::TaskResult;
use bevy::ecs::system::SystemParam;
use bevy::math::Vec2;
use bevy::prelude::{Entity, Query, Res, With};
use common::components::task_kind::TaskKind;
use common::components::{ConstructionSite, Ship};
use common::constants::BevyResult;
use common::events::task_events::{CancelledTaskState, InsertTaskIntoQueueCommand};
use common::session_data::ShipConfigurationManifest;
use common::simulation_transform::SimulationTransform;
use common::types::entity_wrappers::ShipEntity;
use common::types::ship_tasks::Construct;

/// Registers a ship as an active worker for the provided [ConstructionSite].
pub fn register_ship(site: &mut ConstructionSite, entity: ShipEntity, build_power: u32) {
    deregister_ship(site, entity);
    site.construction_ships.insert(entity, build_power);
    site.total_build_power_of_ships += build_power;
}

/// Removes a ship registration from the provided [ConstructionSite]
pub fn deregister_ship(site: &mut ConstructionSite, entity: ShipEntity) {
    if let Some(build_power) = site.construction_ships.remove(&entity) {
        site.total_build_power_of_ships -= build_power;
    }
}

#[derive(SystemParam)]
pub struct StartParams<'w, 's> {
    ships: Query<'w, 's, &'static Ship>,
    construction_sites: Query<'w, 's, &'static mut ConstructionSite>,
    ship_configurations: Res<'w, ShipConfigurationManifest>,
}

#[derive(SystemParam)]
pub struct UpdateParams<'w, 's> {
    ships: Query<'w, 's, (Entity, &'static ShipTask<Construct>)>,
    construction_sites: Query<'w, 's, (), With<ConstructionSite>>,
}

impl TaskLifecycle for Construct {
    type CreationParams = ();
    type StartParams = StartParams<'static, 'static>;
    type UpdateParams = UpdateParams<'static, 'static>;
    type CompletionParams = ();
    type CancellationParams = Query<'static, 'static, &'static mut ConstructionSite>;

    const CAN_BE_CANCELLED_WHILE_ACTIVE: bool = true;

    fn create_tasks(
        command: &InsertTaskIntoQueueCommand<Self>,
        plan: &mut TaskPlan,
        _params: &mut (),
    ) -> BevyResult {
        plan.move_to_entity(command.task_data.target.into())?;
        plan.push(command.task_data.clone());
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

        register_ship(&mut construction_site, ship, build_power);
        Ok(())
    }

    /// Construction progress is handled by the construction site itself, which despawns once everything has been built.
    fn update(params: UpdateParams) -> Vec<(ShipEntity, TaskResult)> {
        params
            .ships
            .iter()
            .filter(|(_, task)| !params.construction_sites.contains(task.target.into()))
            .map(|(entity, _)| (entity.into(), TaskResult::Finished))
            .collect()
    }

    fn on_cancelled(
        ship: ShipEntity,
        task: &Self,
        _state: CancelledTaskState,
        construction_sites: &mut Query<&mut ConstructionSite>,
    ) -> BevyResult {
        if let Ok(mut site) = construction_sites.get_mut(task.target.into()) {
            deregister_ship(&mut site, ship);
        }
        Ok(())
    }

    fn create_tasks_to_resume(self) -> Vec<TaskKind> {
        vec![move_next_to(self.target), self.into()]
    }

    fn target_position(&self, all_transforms: &Query<&SimulationTransform>) -> Option<Vec2> {
        super::entity_position(all_transforms, self.target)
    }
}

#[cfg(test)]
mod test {
    use crate::task_cancellation::AbortTasksRequest;
    use crate::task_lifecycle::start_tasks;
    use crate::utility::ship_task::ShipTask;
    use bevy::prelude::{Entity, Update, With};
    use common::components::{ConstructionSite, Ship};
    use common::constants::BevyResult;
    use common::events::task_events::TaskStartedEvent;
    use common::game_data::{ConstructableModuleId, REFINED_METALS_PRODUCTION_MODULE_ID};
    use common::session_data::ShipConfigurationManifest;
    use common::session_data::ship_configs::MOCK_CONSTRUCTION_SHIP_CONFIG_ID;
    use common::types::local_hex_position::LocalHexPosition;
    use common::types::persistent_entity_id::PersistentFactionId;
    use common::types::ship_tasks::Construct;
    use hexx::Hex;
    use persistence::data::ShipBehaviorSaveData;
    use test_utils::test_app::TestApp;
    use universe_builder::sector_builder::SectorBuilder;
    use universe_builder::ship_builder::ShipBuilder;
    use universe_builder::station_builder::StationBuilder;

    #[test]
    fn starting_task_should_add_construction_power_to_site() -> BevyResult {
        let mut station_builder = StationBuilder::default();
        station_builder
            .add(
                LocalHexPosition::default(),
                "SomeStation",
                PersistentFactionId::next(),
            )
            .with_construction_site(
                vec![ConstructableModuleId::ProductionModule(
                    REFINED_METALS_PRODUCTION_MODULE_ID,
                )],
                0.0,
            );

        let mut ship_builder = ShipBuilder::default();
        ship_builder.add(
            MOCK_CONSTRUCTION_SHIP_CONFIG_ID,
            LocalHexPosition::default(),
            0.0,
            "Construction Ship",
            ShipBehaviorSaveData::HoldPosition,
            PersistentFactionId::next(),
        );

        let mut sector_builder = SectorBuilder::default();
        sector_builder.add(Hex::default());

        let mut app = TestApp::default()
            .with_sectors(sector_builder)
            .with_stations(station_builder)
            .with_ships(ship_builder)
            .build();

        app.add_message::<TaskStartedEvent<Construct>>();
        app.add_message::<AbortTasksRequest>();
        app.add_systems(Update, start_tasks::<Construct>);
        app.finish();

        let construction_site = app
            .world_mut()
            .query_filtered::<Entity, With<ConstructionSite>>()
            .single(app.world())?;

        let ship = app
            .world_mut()
            .query_filtered::<Entity, With<Ship>>()
            .single(app.world())?;

        app.world_mut()
            .commands()
            .get_entity(ship)?
            .insert(ShipTask::new(Construct {
                target: construction_site.into(),
            }));

        app.world_mut()
            .write_message(TaskStartedEvent::<Construct>::new(ship.into()));

        app.update();

        let construction_site = app
            .world_mut()
            .query::<&ConstructionSite>()
            .single(app.world())?;
        let (registered_ship, build_power) =
            construction_site.construction_ships.iter().next().unwrap();
        let expected_build_power = app
            .world()
            .resource::<ShipConfigurationManifest>()
            .get_by_id(&MOCK_CONSTRUCTION_SHIP_CONFIG_ID)
            .unwrap()
            .computed_stats
            .build_power
            .unwrap();

        assert_eq!(Entity::from(registered_ship), ship);
        assert_eq!(expected_build_power, *build_power);

        Ok(())
    }
}
