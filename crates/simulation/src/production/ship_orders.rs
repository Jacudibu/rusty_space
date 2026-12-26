use bevy::log::error;
use bevy::prelude::{Entity, MessageReader, MessageWriter, Query, ResMut};
use common::commands::ChangeShipOrdersCommand;
use common::components::shipyard::Shipyard;
use common::events::InventoryForProductionChangedEvent;
use common::types::persistent_entity_id::NextPersistentIds;

/// Applies all requested changes to the queues of shipyards.
pub fn change_ship_orders(
    mut messages: MessageReader<ChangeShipOrdersCommand>,
    mut shipyards: Query<&mut Shipyard>,
    mut next_ids: ResMut<NextPersistentIds>,
    mut inventory_update_writer: MessageWriter<InventoryForProductionChangedEvent>,
) {
    for message in messages.read() {
        let station = Entity::from(message.station);
        let Ok(mut shipyard) = shipyards.get_mut(station) else {
            error!("Unable to change the ship orders of {station}, there's no shipyard!");
            continue;
        };

        if message.change.apply(&mut shipyard.queue, &mut next_ids) {
            // The materials might already be there. If they were kept for something else, that could be different now.
            inventory_update_writer.write(InventoryForProductionChangedEvent::new(station));
        }
    }
}
