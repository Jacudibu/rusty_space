//! Ships throw their cargo overboard in two steps, just like when they are destroyed:
//! Some of it might be reserved for whatever they are about to do, so that has to be cancelled first.

use crate::task_cancellation::cancel_all_tasks;
use crate::utility::cargo_hatch::CargoHatch;
use crate::utility::item_exchange::InventoryParams;
use bevy::prelude::{Commands, MessageReader, MessageWriter, Query, With, Without};
use common::commands::JettisonCargoCommand;
use common::components::task_queue::TaskQueue;
use common::components::{InSector, IsDocked, Ship};
use common::events::CargoWasDroppedEvent;
use common::events::task_events::AllTaskCancelledMessageWriters;

/// There's no space for a crate inside a docking bay or a gate.
pub type IsAbleToJettison = (With<Ship>, With<InSector<Ship>>, Without<IsDocked>);

pub(crate) fn cancel_tasks(
    mut commands: Commands,
    mut messages: MessageReader<JettisonCargoCommand>,
    mut task_queues: Query<&mut TaskQueue, IsAbleToJettison>,
    mut cancelled_writers: AllTaskCancelledMessageWriters,
) {
    for message in messages.read() {
        if let Ok(mut queue) = task_queues.get_mut(message.ship.into()) {
            cancel_all_tasks(
                &mut commands,
                message.ship,
                &mut queue,
                &mut cancelled_writers,
            );
        }
    }
}

/// If a ship wasn't able to stop right away, it's still transferring something. That part stays on board.
pub(crate) fn jettison_cargo(
    mut messages: MessageReader<JettisonCargoCommand>,
    ships: Query<(), IsAbleToJettison>,
    hatch: CargoHatch,
    mut inventories: InventoryParams,
    mut drop_writer: MessageWriter<CargoWasDroppedEvent>,
) {
    for message in messages.read() {
        let ship = message.ship.into();
        if !ships.contains(ship) {
            continue;
        }
        let Some(position) = hatch.position_behind(message.ship) else {
            continue;
        };

        let mut items = Vec::new();
        inventories.modify(ship, |inventory, item_manifest| {
            items = (inventory.inventory().iter())
                .map(|(item, element)| (*item, element.available_right_now()))
                .filter(|(_, amount)| *amount > 0)
                .collect();
            items.sort_unstable();
            for (item, amount) in &items {
                inventory.remove_item(*item, *amount, item_manifest);
            }
        });

        if !items.is_empty() {
            drop_writer.write(CargoWasDroppedEvent { position, items });
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::test_helpers::*;
    use bevy::prelude::{App, Entity, Vec2};
    use common::components::{CargoCrate, Rotation};
    use common::constants;
    use common::types::entity_wrappers::TypedEntity;
    use common::types::sector_position::SectorPosition;
    use common::types::ship_tasks::{ExchangeWares, UseGate};
    use economy::ExchangeWareData;
    use game_data::{IRON_ORE_ITEM_ID as IRON, SILICA_ITEM_ID as SILICA};

    fn jettison(app: &mut App, ship: Entity) {
        app.world_mut()
            .write_message(JettisonCargoCommand { ship: ship.into() });
        app.update();
    }

    #[test]
    fn everything_ends_up_in_a_single_crate() {
        let (mut app, _, [ship]) = create_app_with_station();
        jettison(&mut app, ship);
        assert_eq!(0, count::<With<CargoCrate>>(&mut app));

        give(&mut app, ship, IRON, 3);
        give(&mut app, ship, SILICA, 2);
        jettison(&mut app, ship);
        jettison(&mut app, ship);
        let cargo_crate = single::<CargoCrate>(&mut app);
        for (item, amount) in [(IRON, 3), (SILICA, 2)] {
            assert_eq!(0, stored(&app, ship, item));
            assert_eq!(amount, stored(&app, cargo_crate, item));
        }
        // It's behind the ship, otherwise nobody would see it
        let offset =
            position_of(&app, ship).local_position - position_of(&app, cargo_crate).local_position;
        let forward = get::<Rotation>(&app, ship).forward();
        let expected = forward * constants::DISTANCE_TO_DROPPED_CARGO;
        assert!(offset.distance(expected) < 0.1, "{offset}");
    }

    /// Nobody would be able to pick it up on the other side.
    #[test]
    fn crates_stay_within_the_sector() {
        let (mut app, _, [ship]) = create_app_with_station();
        give(&mut app, ship, IRON, 3);
        let border = Vec2::new(constants::SECTOR_INCIRCLE_RADIUS - 1.0, 0.0);
        let mut ship_position = app.world_mut().get_mut::<SectorPosition>(ship).unwrap();
        ship_position.local_position = border;
        let backwards = Rotation::from_radians(std::f32::consts::FRAC_PI_2);
        let is_facing_the_center = backwards.forward().x < -0.9;
        assert!(is_facing_the_center, "{:?}", backwards.forward());
        app.world_mut().entity_mut(ship).insert(backwards);

        jettison(&mut app, ship);
        let cargo_crate = single::<CargoCrate>(&mut app);
        assert_eq!(border, position_of(&app, cargo_crate).local_position);
    }

    /// Some of it might already be promised to somebody else.
    #[test]
    fn tasks_are_cancelled() {
        let (mut app, station, [ship]) = create_app_with_station();
        set_storage_space(&mut app, station, IRON, 100);
        give(&mut app, ship, IRON, 3);
        let station = TypedEntity::Station(station.into());
        plan(
            &mut app,
            ship,
            ExchangeWares::new(station, ExchangeWareData::Sell(IRON, 3)),
        );
        assert_eq!(6, total_planned(&mut app, IRON));

        jettison(&mut app, ship);
        assert!(is_idle(&app, ship));
        assert_eq!(0, total_planned(&mut app, IRON));
        let cargo_crate = single::<CargoCrate>(&mut app);
        assert_eq!(3, stored(&app, cargo_crate, IRON));
    }

    #[test]
    fn docked_ships_keep_their_cargo() {
        let (mut app, station, [ship]) = create_app_with_station();
        give(&mut app, ship, IRON, 3);
        dock(&mut app, ship, station);
        jettison(&mut app, ship);
        assert_eq!(3, stored(&app, ship, IRON));
        assert_eq!(0, count::<With<CargoCrate>>(&mut app));
    }

    #[test]
    fn ships_inside_gates_keep_their_cargo() {
        let mut sectors = ConnectedSectors::new();
        give(&mut sectors.app, sectors.ship, IRON, 3);
        let (enter_gate, _) = sectors.gates();
        let task = UseGate::new(enter_gate.into(), sectors.right_sector.into());
        execute(&mut sectors.app, sectors.ship, [task.into()]);
        run_ticks(&mut sectors.app, 5);

        jettison(&mut sectors.app, sectors.ship);
        assert!(is_executing::<UseGate>(&sectors.app, sectors.ship));
        assert_eq!(3, stored(&sectors.app, sectors.ship, IRON));
        assert_eq!(0, count::<With<CargoCrate>>(&mut sectors.app));
    }
}
