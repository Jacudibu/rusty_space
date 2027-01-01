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
use common::components::{DockingBay, InSector, IsDocked, Rotation, Ship, Tugging, Wreck};
use common::constants;
use common::events::task_events::AllTaskCancelledMessageWriters;
use common::events::{CargoWasDroppedEvent, ShipBecameAWreckEvent};
use common::session_data::ShipConfigurationManifest;
use common::types::entity_id_map::{ShipIdMap, WreckIdMap};
use common::types::entity_wrappers::ShipEntity;
use common::types::persistent_entity_id::{ComponentWithPersistentId, PersistentShipId};
use common::types::sector_position::SectorPosition;
use common::types::universe_seed::{RandomNumbersFor, UniverseSeed};
use economy::{Inventory, choose_remains};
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
    /// There's no space for a crate or a wreck inside a docking bay or a gate.
    ships: Query<
        'w,
        's,
        (
            &'static Ship,
            &'static SectorPosition,
            &'static Rotation,
            &'static Inventory,
        ),
        (With<InSector<Ship>>, Without<IsDocked>),
    >,
    seed: Res<'w, UniverseSeed>,
    configurations: Res<'w, ShipConfigurationManifest>,
    drop_writer: MessageWriter<'w, CargoWasDroppedEvent>,
    wreck_writer: MessageWriter<'w, ShipBecameAWreckEvent>,
}

impl Wrecks<'_, '_> {
    fn leave_behind(&mut self, ship: ShipEntity) {
        let Ok((data, position, rotation, inventory)) = self.ships.get(ship.into()) else {
            return;
        };

        let configuration = self.configurations.get_by_id(&data.config_id());
        let materials = configuration.map_or(&[][..], |x| &x.computed_stats.building_materials);
        let (items, parts) = choose_what_is_left(&self.seed, data.id(), inventory, materials);
        if let Some(parts) = parts {
            self.wreck_writer.write(ShipBecameAWreckEvent {
                config_id: data.config_id(),
                position: *position,
                rotation: *rotation,
                parts,
                items,
            });
        } else if !items.is_empty() {
            self.drop_writer.write(CargoWasDroppedEvent {
                position: *position,
                items,
            });
        }
    }
}

/// See [Wreck::parts].
type RecyclableParts = BTreeMap<ItemId, u32>;

/// Returns the remaining cargo, and the parts that can be recovered from the wreck. They are None if there isn't going to be one.
///
/// All players have to end up with the same result, so it only depends on the ship.
fn choose_what_is_left(
    seed: &UniverseSeed,
    ship: PersistentShipId,
    inventory: &Inventory,
    materials: &[RecipeElement],
) -> (Vec<(ItemId, u32)>, Option<RecyclableParts>) {
    let mut rng = seed.for_ship(ship, RandomNumbersFor::Wrecks);
    let leaves_a_wreck = rng.random_range(0..100) < constants::WRECKS_PER_HUNDRED_SHIPS;
    let cargo = choose_remains(inventory, &[], &mut rng);
    let parts = leaves_a_wreck.then(|| {
        let percentage = rng.random_range(constants::RECYCLABLE_PERCENTAGE);
        let parts = (materials.iter()).map(|x| (x.item_id, x.amount * percentage / 100));
        parts.filter(|(_, amount)| *amount > 0).collect()
    });
    (cargo, parts)
}

/// Removes the ships from everything that's still referencing them, and then despawns them. Some of it is left behind.
#[allow(clippy::too_many_arguments)]
pub(crate) fn despawn_destroyed_ships(
    mut commands: Commands,
    mut messages: MessageReader<DestroyShipCommand>,
    ships: Query<(Option<&IsDocked>, Option<&Tugging>), With<Ship>>,
    mut wrecks: Wrecks,
    wrecks_inside_gates: Query<(), (With<Wreck>, Without<InSector<Wreck>>)>,
    mut docking_bays: Query<&mut DockingBay>,
    mut ship_id_map: ResMut<ShipIdMap>,
    mut wreck_id_map: ResMut<WreckIdMap>,
    mut signal_writer: MessageWriter<SendSignalCommand>,
) {
    let mut already_destroyed = EntityHashSet::default();

    for message in messages.read() {
        let ship = message.ship;
        let Ok((is_docked, tugging)) = ships.get(ship.into()) else {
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

        // Everything that's inside a gate is lost together with the ship
        if let Some(wreck) = tugging.map(|x| x.wreck())
            && wrecks_inside_gates.contains(wreck.into())
        {
            wreck_id_map.remove_by_entity(&wreck);
            commands.entity(wreck.into()).despawn();
        }

        ship_id_map.remove_by_entity(&ship);
        commands.entity(ship.into()).despawn();
        info!("Ship {ship} has been destroyed.");
    }
}

#[cfg(test)]
mod test {
    use super::choose_what_is_left;
    use crate::test_helpers::*;
    use bevy::prelude::{App, Entity, With};
    use common::commands::DestroyShipCommand;
    use common::commands::TaskInsertionMode;
    use common::components::{CargoCrate, DockingBay, SectorContents, Ship, Wreck};
    use common::constants;
    use common::types::entity_id_map::ShipIdMap;
    use common::types::entity_wrappers::{ShipEntity, TypedEntity};
    use common::types::persistent_entity_id::PersistentShipId;
    use common::types::ship_tasks::*;
    use common::types::universe_seed::UniverseSeed;
    use economy::{ExchangeWareData, Inventory};
    use game_data::{IRON_ORE_ITEM_ID, ItemManifest, RecipeElement, SILICA_ITEM_ID, WAFER_ITEM_ID};
    use rstest::rstest;
    use std::collections::BTreeSet;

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

        change_id(&mut sectors.app, sectors.ship, true);
        destroy(&mut sectors.app, sectors.ship);
        assert_is_gone(&mut sectors.app, sectors.ship);
        assert_eq!(0, count::<With<Wreck>>(&mut sectors.app));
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

    #[rstest]
    fn some_of_the_cargo_survives(#[values(true, false)] leaves_a_wreck: bool) {
        let (mut app, _, [ship]) = create_app_with_station();
        set_storage_space(&mut app, ship, IRON_ORE_ITEM_ID, 10_000);
        give(&mut app, ship, IRON_ORE_ITEM_ID, 10_000);
        change_id(&mut app, ship, leaves_a_wreck);
        let position = position_of(&app, ship);
        let config_id = get::<Ship>(&app, ship).config_id();

        destroy(&mut app, ship);
        let (remains, other) = if leaves_a_wreck {
            let wreck = single::<Wreck>(&mut app);
            assert_eq!(config_id, get::<Wreck>(&app, wreck).config_id());
            let parts = get::<Wreck>(&app, wreck).parts();
            assert!(!parts.is_empty());
            (wreck, count::<With<CargoCrate>>(&mut app))
        } else {
            let cargo_crate = single::<CargoCrate>(&mut app);
            (cargo_crate, count::<With<Wreck>>(&mut app))
        };
        assert_eq!(0, other, "There's only one of them");
        assert_eq!(position, position_of(&app, remains));
        // None of the materials of the ship are part of it
        let items: Vec<_> = get::<Inventory>(&app, remains).inventory().keys().collect();
        assert_eq!(vec![&IRON_ORE_ITEM_ID], items);
        assert!((1..=5_000).contains(&stored(&app, remains, IRON_ORE_ITEM_ID)));
    }

    /// The ship itself is still worth something, but nobody needs an empty crate.
    #[rstest]
    fn ships_without_cargo_might_leave_a_wreck(#[values(true, false)] leaves_a_wreck: bool) {
        let (mut app, _, [ship]) = create_app_with_station();
        change_id(&mut app, ship, leaves_a_wreck);
        destroy(&mut app, ship);
        assert_eq!(usize::from(leaves_a_wreck), count::<With<Wreck>>(&mut app));
        assert_eq!(0, count::<With<CargoCrate>>(&mut app));
    }

    #[test]
    fn docked_ships_leave_nothing_behind() {
        let (mut app, station, [ship]) = create_app_with_station();
        change_id(&mut app, ship, true);
        set_storage_space(&mut app, ship, IRON_ORE_ITEM_ID, 10_000);
        give(&mut app, ship, IRON_ORE_ITEM_ID, 10_000);
        dock(&mut app, ship, station);

        destroy(&mut app, ship);
        assert_is_gone(&mut app, ship);
        assert_eq!(0, count::<With<CargoCrate>>(&mut app));
        assert_eq!(0, count::<With<Wreck>>(&mut app));
    }

    /// Nobody sends the result to the other players, so all of them need to come up with the same one.
    #[test]
    fn remains_only_depend_on_the_ship() {
        let app = create_test_app().build();
        let items = app.world().resource::<ItemManifest>();
        let mut inventory = Inventory::new(u32::MAX);
        inventory.add_item(IRON_ORE_ITEM_ID, 1_001, items);
        inventory.add_item(SILICA_ITEM_ID, 1, items);
        let seeds = [1, 2].map(UniverseSeed::from_seed);

        let mut results = BTreeSet::new();
        let mut wrecks = 0;
        let mut percentages = BTreeSet::new();
        let materials = [
            (IRON_ORE_ITEM_ID, 100),
            (SILICA_ITEM_ID, 200),
            (WAFER_ITEM_ID, 1),
        ]
        .map(|(item_id, amount)| RecipeElement { item_id, amount });
        for _ in 0..1_000 {
            let ship = PersistentShipId::next();
            let choose = |seed| choose_what_is_left(seed, ship, &inventory, &materials);
            let (remains, parts) = choose(&seeds[0]);
            assert_eq!((remains.clone(), parts.clone()), choose(&seeds[0]));
            for (item, amount) in &remains {
                // Half of the cargo, but there's no half of a single piece of silica
                assert_eq!(IRON_ORE_ITEM_ID, *item);
                assert!((1..=500).contains(amount));
            }
            if let Some(parts) = parts {
                wrecks += 1;
                // Every material has the same percentage, and there's not enough of the last one
                let percentage = parts[&IRON_ORE_ITEM_ID];
                assert_eq!(2, parts.len());
                assert_eq!(percentage * 2, parts[&SILICA_ITEM_ID]);
                percentages.insert(percentage);
            }
            let other_universe = choose(&seeds[1]).0;
            results.insert((remains, other_universe));
        }
        assert!((250..350).contains(&wrecks), "{wrecks}");
        assert!(percentages.into_iter().eq(constants::RECYCLABLE_PERCENTAGE));
        assert!(results.len() > 900);
    }

    /// Finds an id of a ship which does or doesn't leave a wreck.
    fn change_id(app: &mut App, ship: Entity, leaves_a_wreck: bool) {
        let empty = Inventory::new(1);
        let id = loop {
            let id = PersistentShipId::next();
            let seed = app.world().resource::<UniverseSeed>();
            if choose_what_is_left(seed, id, &empty, &[]).1.is_some() == leaves_a_wreck {
                break id;
            }
        };
        let config_id = get::<Ship>(app, ship).config_id();
        app.world_mut()
            .entity_mut(ship)
            .insert(Ship::new(id, config_id));
    }
}
