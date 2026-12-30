//! Ships throw their cargo overboard in two steps, just like when they are destroyed:
//! Some of it might be reserved for whatever they are about to do, so that has to be cancelled first.

use crate::task_cancellation::cancel_all_tasks;
use crate::utility::item_exchange::InventoryParams;
use bevy::prelude::{Commands, MessageReader, MessageWriter, Query, With, Without};
use common::commands::JettisonCargoCommand;
use common::components::task_queue::TaskQueue;
use common::components::{InSector, IsDocked, Ship};
use common::events::CargoWasDroppedEvent;
use common::events::task_events::AllTaskCancelledMessageWriters;
use common::types::sector_position::SectorPosition;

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
    ships: Query<&SectorPosition, IsAbleToJettison>,
    mut inventories: InventoryParams,
    mut drop_writer: MessageWriter<CargoWasDroppedEvent>,
) {
    for message in messages.read() {
        let ship = message.ship.into();
        let Ok(position) = ships.get(ship) else {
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
            drop_writer.write(CargoWasDroppedEvent {
                position: *position,
                items,
            });
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::test_helpers::*;
    use bevy::prelude::{App, Entity};
    use common::components::CargoCrate;
    use common::types::entity_wrappers::TypedEntity;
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
        assert_eq!(position_of(&app, ship), position_of(&app, cargo_crate));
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
