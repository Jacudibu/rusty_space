//! Ships are destroyed in two steps:
//! At first, all of their tasks are cancelled just like any other task, which already reverts everything they
//! requested or reserved. Once that's done, there's nothing left to do except for removing the ship itself.

use crate::task_cancellation::clear_task_queue;
use bevy::ecs::entity::EntityHashSet;
use bevy::prelude::{Commands, MessageReader, MessageWriter, Query, ResMut, With, info};
use common::components::task_queue::TaskQueue;
use common::components::{DockingBay, InSector, IsDocked, Sector, Ship};
use common::events::DestroyShipMessage;
use common::events::send_signal_event::SendSignalEvent;
use common::events::task_events::AllTaskCancelledMessageWriters;
use common::types::entity_id_map::ShipIdMap;

/// Cancels everything the ship is doing. Also removes its [TaskQueue], so it won't receive any new tasks.
pub(crate) fn cancel_tasks_of_destroyed_ships(
    mut commands: Commands,
    mut messages: MessageReader<DestroyShipMessage>,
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

/// Removes the ships from everything that's still referencing them, and then despawns them.
pub(crate) fn despawn_destroyed_ships(
    mut commands: Commands,
    mut messages: MessageReader<DestroyShipMessage>,
    ships: Query<(Option<&InSector>, Option<&IsDocked>), With<Ship>>,
    mut sectors: Query<&mut Sector>,
    mut docking_bays: Query<&mut DockingBay>,
    mut ship_id_map: ResMut<ShipIdMap>,
    mut signal_writer: MessageWriter<SendSignalEvent>,
) {
    let mut already_destroyed = EntityHashSet::default();

    for message in messages.read() {
        let ship = message.ship;
        let Ok((in_sector, is_docked)) = ships.get(ship.into()) else {
            // Has already been destroyed during a previous tick
            continue;
        };
        if !already_destroyed.insert(ship.into()) {
            continue;
        }

        if let Some(in_sector) = in_sector
            && let Ok(mut sector) = sectors.get_mut(in_sector.get().into())
        {
            sector.remove_ship(&mut commands, ship);
        }
        if let Some(is_docked) = is_docked
            && let Ok(mut docking_bay) = docking_bays.get_mut(is_docked.at.into())
        {
            docking_bay.remove_docked_ship(ship, &mut signal_writer);
        }

        ship_id_map.remove_by_entity(&ship);
        commands.entity(ship.into()).despawn();
        info!("Ship {ship} has been destroyed.");
    }
}

#[cfg(test)]
mod test {
    use crate::test_helpers::*;
    use bevy::prelude::{App, Entity};
    use common::components::{DockingBay, Sector};
    use common::events::DestroyShipMessage;
    use common::events::task_events::TaskInsertionMode;
    use common::types::entity_id_map::ShipIdMap;
    use common::types::entity_wrappers::{ShipEntity, TypedEntity};
    use common::types::ship_tasks::*;
    use economy::ExchangeWareData;
    use game_data::IRON_ORE_ITEM_ID;
    use rstest::rstest;

    fn destroy(app: &mut App, ship: Entity) {
        app.world_mut()
            .write_message(DestroyShipMessage { ship: ship.into() });
        app.update();
    }

    fn assert_is_gone(app: &mut App, ship: Entity) {
        assert!(app.world().get_entity(ship).is_err());

        let ship = ShipEntity::from(ship);
        assert!(app.world().resource::<ShipIdMap>().get_id(&ship).is_none());
        for sector in app.world_mut().query::<&Sector>().iter(app.world()) {
            assert!(!sector.ships.contains(&ship));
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
            .write_message(DestroyShipMessage { ship: ship.into() });
        destroy(&mut app, ship);
        assert_is_gone(&mut app, ship);
        destroy(&mut app, ship);

        let remaining: Vec<_> = get::<Sector>(&app, sector).ships.iter().copied().collect();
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
            .write_message(DestroyShipMessage { ship: ship.into() });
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
}
