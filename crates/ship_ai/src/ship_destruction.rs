//! Ships are destroyed in two steps:
//! At first, all of their tasks are cancelled just like any other task, which already reverts everything they
//! requested or reserved. Once that's done, there's nothing left to do except for removing the ship itself.

use crate::task_cancellation::clear_task_queue;
use bevy::ecs::entity::EntityHashSet;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{
    Commands, MessageReader, MessageWriter, Query, Res, ResMut, With, Without, info,
};
use common::commands::DestroyShipCommand;
use common::commands::SendSignalCommand;
use common::components::task_queue::TaskQueue;
use common::components::{DockingBay, InSector, IsDocked, Ship};
use common::events::CargoWasDroppedEvent;
use common::events::task_events::AllTaskCancelledMessageWriters;
use common::session_data::ShipConfigurationManifest;
use common::types::entity_id_map::ShipIdMap;
use common::types::entity_wrappers::ShipEntity;
use common::types::persistent_entity_id::ComponentWithPersistentId;
use common::types::sector_position::SectorPosition;
use common::types::universe_seed::{RandomNumbersFor, UniverseSeed};
use economy::Inventory;
use game_data::{ItemId, RecipeElement};
use rand::RngExt;
use std::collections::BTreeMap;

/// Cancels everything the ship is doing. Also removes its [TaskQueue], so it won't receive any new tasks.
pub(crate) fn cancel_tasks_of_destroyed_ships(
    mut commands: Commands,
    mut messages: MessageReader<DestroyShipCommand>,
    mut task_queues: Query<&mut TaskQueue>,
    mut cancelled_writers: AllTaskCancelledMessageWriters,
) {
    for message in messages.read() {
        let Ok(mut queue) = task_queues.get_mut(message.ship.into()) else {
            continue;
        };

        clear_task_queue(
            &mut commands,
            message.ship,
            &mut queue,
            &mut cancelled_writers,
        );
        commands.entity(message.ship.into()).remove::<TaskQueue>();
    }
}

/// Decides what's left of a ship.
#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
pub(crate) struct Wrecks<'w, 's> {
    /// There's no space for a crate inside a docking bay or a gate.
    ships: Query<
        'w,
        's,
        (&'static Ship, &'static SectorPosition, &'static Inventory),
        (With<InSector<Ship>>, Without<IsDocked>),
    >,
    configurations: Res<'w, ShipConfigurationManifest>,
    seed: Res<'w, UniverseSeed>,
    drop_writer: MessageWriter<'w, CargoWasDroppedEvent>,
}

impl Wrecks<'_, '_> {
    fn leave_behind(&mut self, ship: ShipEntity) {
        let Ok((data, position, inventory)) = self.ships.get(ship.into()) else {
            return;
        };

        let configuration = self.configurations.get_by_id(&data.config_id());
        let materials = configuration.map(|x| x.computed_stats.building_materials.as_slice());
        let rng = self.seed.for_ship(data.id(), RandomNumbersFor::Wrecks);
        let items = choose_remains(inventory, materials.unwrap_or_default(), rng);
        if !items.is_empty() {
            self.drop_writer.write(CargoWasDroppedEvent {
                position: *position,
                items,
            });
        }
    }
}

/// Removes the ships from everything that's still referencing them, and then despawns them. Some of it is left behind.
pub(crate) fn despawn_destroyed_ships(
    mut commands: Commands,
    mut messages: MessageReader<DestroyShipCommand>,
    ships: Query<Option<&IsDocked>, With<Ship>>,
    mut wrecks: Wrecks,
    mut docking_bays: Query<&mut DockingBay>,
    mut ship_id_map: ResMut<ShipIdMap>,
    mut signal_writer: MessageWriter<SendSignalCommand>,
) {
    let mut already_destroyed = EntityHashSet::default();

    for message in messages.read() {
        let ship = message.ship;
        let Ok(is_docked) = ships.get(ship.into()) else {
            // Has already been destroyed during a previous tick
            continue;
        };
        if !already_destroyed.insert(ship.into()) {
            continue;
        }

        if let Some(is_docked) = is_docked
            && let Ok(mut docking_bay) = docking_bays.get_mut(is_docked.at.into())
        {
            docking_bay.remove_docked_ship(ship, &mut signal_writer);
        }
        wrecks.leave_behind(ship);

        ship_id_map.remove_by_entity(&ship);
        commands.entity(ship.into()).despawn();
        info!("Ship {ship} has been destroyed.");
    }
}

/// A random part of the cargo and of whatever the ship was made of survives, up to half of each item.
///
/// The random numbers only depend on the ship, so all players end up with the same result.
fn choose_remains(
    inventory: &Inventory,
    materials: &[RecipeElement],
    mut rng: impl RngExt,
) -> Vec<(ItemId, u32)> {
    let cargo = inventory.inventory().iter().map(|(x, y)| (*x, y.current));
    let materials = materials.iter().map(|x| (x.item_id, x.amount));

    let mut remains = BTreeMap::new();
    for items in [cargo.collect::<BTreeMap<_, _>>(), materials.collect()] {
        for (item, amount) in items {
            *remains.entry(item).or_default() += rng.random_range(0..=amount / 2);
        }
    }
    remains.into_iter().filter(|(_, x)| *x > 0).collect()
}

#[cfg(test)]
mod test {
    use super::choose_remains;
    use crate::test_helpers::*;
    use bevy::prelude::{App, Entity, With};
    use common::commands::DestroyShipCommand;
    use common::commands::TaskInsertionMode;
    use common::components::{CargoCrate, DockingBay, SectorContents, Ship};
    use common::types::entity_id_map::ShipIdMap;
    use common::types::entity_wrappers::{ShipEntity, TypedEntity};
    use common::types::persistent_entity_id::PersistentShipId;
    use common::types::ship_tasks::*;
    use common::types::universe_seed::{RandomNumbersFor, UniverseSeed};
    use economy::{ExchangeWareData, Inventory};
    use game_data::{
        IRON_ORE_ITEM_ID, ItemId, ItemManifest, RecipeElement, SILICA_ITEM_ID, WAFER_ITEM_ID,
    };
    use rstest::rstest;

    fn destroy(app: &mut App, ship: Entity) {
        app.world_mut()
            .write_message(DestroyShipCommand { ship: ship.into() });
        app.update();
    }

    fn assert_is_gone(app: &mut App, ship: Entity) {
        assert!(app.world().get_entity(ship).is_err());

        let ship = ShipEntity::from(ship);
        assert!(app.world().resource::<ShipIdMap>().get_id(&ship).is_none());
        for contents in app
            .world_mut()
            .query::<&SectorContents<Ship>>()
            .iter(app.world())
        {
            assert!(!contents.contains(ship));
        }
        for bay in app.world_mut().query::<&DockingBay>().iter(app.world()) {
            assert!(!bay.docked().contains(&ship));
        }
    }

    #[test]
    fn idle_ships_disappear() {
        let (mut app, _, [ship, other_ship]) = create_app_with_station();
        let sector = sector_of(&app, ship);

        // Pressing a button twice shouldn't be an issue
        app.world_mut()
            .write_message(DestroyShipCommand { ship: ship.into() });
        destroy(&mut app, ship);
        assert_is_gone(&mut app, ship);
        destroy(&mut app, ship);

        let remaining: Vec<_> = get::<SectorContents<Ship>>(&app, sector).iter().collect();
        assert_eq!(vec![ShipEntity::from(other_ship)], remaining);
    }

    #[rstest]
    #[case::docking(RequestAccessGoal::Docking)]
    #[case::undocking(RequestAccessGoal::Undocking)]
    fn the_next_ship_gets_its_spot(#[case] goal: RequestAccessGoal) {
        let (mut app, station, [ship, next_ship]) = create_app_with_station();
        limit_access_to_one_ship(&mut app, station);
        let target = TypedEntity::Station(station.into());

        assert!(request_access(&mut app, ship, station, goal));
        let task = match goal {
            RequestAccessGoal::Docking => DockAtEntity { target }.into(),
            _ => Undock {
                from: target,
                start_position: None,
            }
            .into(),
        };
        execute(&mut app, ship, [task]);
        wait_for_access(&mut app, next_ship, station, RequestAccessGoal::Docking);
        app.update();
        assert!(!is_idle(&app, next_ship));

        destroy(&mut app, ship);
        assert_is_gone(&mut app, ship);
        run_ticks(&mut app, 2);
        assert!(is_idle(&app, next_ship));
    }

    #[test]
    fn ships_waiting_in_line_are_skipped() {
        let (mut app, station, [ship, waiting_ship, next_ship]) = create_app_with_station();
        limit_access_to_one_ship(&mut app, station);
        let target = TypedEntity::Station(station.into());

        assert!(request_access(
            &mut app,
            ship,
            station,
            RequestAccessGoal::Docking
        ));
        execute(&mut app, ship, [DockAtEntity { target }.into()]);
        for x in [waiting_ship, next_ship] {
            wait_for_access(&mut app, x, station, RequestAccessGoal::Docking);
        }

        // Both during the same tick, so the first one might pass its spot to the second one
        app.world_mut()
            .write_message(DestroyShipCommand { ship: ship.into() });
        destroy(&mut app, waiting_ship);
        assert_is_gone(&mut app, ship);
        assert_is_gone(&mut app, waiting_ship);

        run_ticks(&mut app, 2);
        assert!(is_idle(&app, next_ship));
    }

    #[test]
    fn docked_ships_make_room() {
        let (mut app, station, [ship, next_ship]) = create_app_with_station();
        app.world_mut()
            .entity_mut(station)
            .insert(DockingBay::new(1, 1));
        dock(&mut app, ship, station);
        wait_for_access(&mut app, next_ship, station, RequestAccessGoal::Docking);

        destroy(&mut app, ship);
        assert_is_gone(&mut app, ship);
        run_ticks(&mut app, 2);
        assert!(is_idle(&app, next_ship));
    }

    #[test]
    fn trades_are_cancelled() {
        let (mut app, station, [ship]) = create_app_with_station();
        let stored_before = stored(&app, station, IRON_ORE_ITEM_ID);
        let trade = ExchangeWares::new(
            TypedEntity::Station(station.into()),
            ExchangeWareData::Buy(IRON_ORE_ITEM_ID, 10),
        );
        plan(&mut app, ship, trade);
        assert!(total_planned(&mut app, IRON_ORE_ITEM_ID) > 0);

        destroy(&mut app, ship);
        assert_is_gone(&mut app, ship);
        assert_eq!(0, total_planned(&mut app, IRON_ORE_ITEM_ID));
        assert_eq!(stored_before, stored(&app, station, IRON_ORE_ITEM_ID));
    }

    /// New tasks would reserve something that's never going to be released again.
    #[test]
    fn new_tasks_are_ignored() {
        let (mut app, station, [ship]) = create_app_with_station();
        let trade = ExchangeWares::new(
            TypedEntity::Station(station.into()),
            ExchangeWareData::Buy(IRON_ORE_ITEM_ID, 10),
        );
        command(&mut app, ship, trade, TaskInsertionMode::Append);

        destroy(&mut app, ship);
        assert_is_gone(&mut app, ship);
        assert_eq!(0, total_planned(&mut app, IRON_ORE_ITEM_ID));
    }

    #[rstest]
    #[case::just_entered(0)]
    #[case::inside(5)]
    fn ships_inside_gates_do_not_arrive(#[case] ticks: usize) {
        let mut sectors = ConnectedSectors::new();
        let (enter_gate, _) = sectors.gates();
        let task = UseGate::new(enter_gate.into(), sectors.right_sector.into());
        execute(&mut sectors.app, sectors.ship, [task.into()]);
        run_ticks(&mut sectors.app, ticks);

        destroy(&mut sectors.app, sectors.ship);
        assert_is_gone(&mut sectors.app, sectors.ship);
    }

    /// Tasks become active before they are started, so the ship is still part of its old sector.
    #[test]
    fn ships_which_are_about_to_enter_a_gate_do_not_arrive() {
        let mut sectors = ConnectedSectors::new();
        let (enter_gate, _) = sectors.gates();
        let already_built = Construct {
            target: Entity::from_raw_u32(1_000_000).unwrap().into(),
        };
        let use_gate = UseGate::new(enter_gate.into(), sectors.right_sector.into());
        execute(
            &mut sectors.app,
            sectors.ship,
            [already_built.into(), use_gate.into()],
        );
        assert!(is_executing::<Construct>(&sectors.app, sectors.ship));

        destroy(&mut sectors.app, sectors.ship);
        assert_is_gone(&mut sectors.app, sectors.ship);
    }

    fn contents_of_crates(app: &mut App) -> Vec<(ItemId, u32)> {
        let mut crates = app
            .world_mut()
            .query_filtered::<&Inventory, With<CargoCrate>>();
        let mut contents: Vec<_> = (crates.iter(app.world()))
            .flat_map(|x| x.inventory().iter().map(|(item, x)| (*item, x.current)))
            .collect();
        contents.sort_unstable();
        contents
    }

    #[test]
    fn some_of_the_cargo_survives() {
        let (mut app, _, [ship]) = create_app_with_station();
        set_storage_space(&mut app, ship, IRON_ORE_ITEM_ID, 10_000);
        give(&mut app, ship, IRON_ORE_ITEM_ID, 10_000);
        let position = position_of(&app, ship);

        destroy(&mut app, ship);
        assert_is_gone(&mut app, ship);
        let cargo_crate = single::<CargoCrate>(&mut app);
        assert_eq!(position, position_of(&app, cargo_crate));
        assert!((1..=5_000).contains(&stored(&app, cargo_crate, IRON_ORE_ITEM_ID)));
    }

    #[test]
    fn docked_ships_leave_nothing_behind() {
        let (mut app, station, [ship]) = create_app_with_station();
        set_storage_space(&mut app, ship, IRON_ORE_ITEM_ID, 10_000);
        give(&mut app, ship, IRON_ORE_ITEM_ID, 10_000);
        dock(&mut app, ship, station);

        destroy(&mut app, ship);
        assert_is_gone(&mut app, ship);
        assert!(contents_of_crates(&mut app).is_empty());
    }

    fn remains_of(items: &ItemManifest, seed: u64, ship: PersistentShipId) -> Vec<(ItemId, u32)> {
        let mut inventory = Inventory::new(u32::MAX);
        inventory.add_item(IRON_ORE_ITEM_ID, 1_001, items);
        inventory.add_item(SILICA_ITEM_ID, 1, items);
        let materials = [(IRON_ORE_ITEM_ID, 1_000), (WAFER_ITEM_ID, 100)];
        let materials = materials.map(|(item_id, amount)| RecipeElement { item_id, amount });
        let seed = UniverseSeed::from_seed(seed);
        let rng = seed.for_ship(ship, RandomNumbersFor::Wrecks);
        choose_remains(&inventory, &materials, rng)
    }

    /// Nobody sends the result to the other players, so all of them need to come up with the same one.
    #[test]
    fn remains_only_depend_on_the_ship() {
        let app = create_test_app().build();
        let items = app.world().resource::<ItemManifest>();
        let mut results = std::collections::BTreeSet::new();
        for _ in 0..100 {
            let ship = PersistentShipId::next();
            let remains = remains_of(items, 1, ship);
            assert_eq!(remains, remains_of(items, 1, ship));
            assert_ne!(remains, remains_of(items, 2, ship));
            for (item, amount) in &remains {
                // Half of the cargo and half of the materials, but there's no half of a single piece of silica
                let maximums = [(IRON_ORE_ITEM_ID, 1_000), (WAFER_ITEM_ID, 50)];
                let maximum = maximums.iter().find(|x| x.0 == *item).unwrap().1;
                assert!((1..=maximum).contains(amount), "{item:?}: {amount}");
            }
            results.insert(remains);
        }
        assert!(results.len() > 90);
    }
}
