use bevy::log::error;
use bevy::platform::collections::HashSet;
use bevy::prelude::{Entity, MessageReader, MessageWriter, Query, ResMut};
use common::commands::ChangeShipOrdersCommand;
use common::components::shipyard::Shipyard;
use common::events::InventoryForProductionChangedEvent;
use common::session_data::ShipConfigurationAddedEvent;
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

/// Orders always use the latest version of a template, which might need other materials than the previous one.
pub fn check_orders_of_changed_templates(
    mut events: MessageReader<ShipConfigurationAddedEvent>,
    shipyards: Query<(Entity, &Shipyard)>,
    mut inventory_update_writer: MessageWriter<InventoryForProductionChangedEvent>,
) {
    let changed_templates: HashSet<_> = events.read().map(|x| x.id.id).collect();
    for (station, shipyard) in &shipyards {
        let mut queue = shipyard.queue.iter();
        if queue.any(|x| changed_templates.contains(&x.template)) {
            inventory_update_writer.write(InventoryForProductionChangedEvent::new(station));
        }
    }
}
