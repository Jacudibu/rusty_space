use crate::automatic_trades::AutomaticTrades;
use crate::production::production_kind::ProductionKind;
use crate::production::production_started_event::ProductionStartedEvent;
use bevy::log::error;
use bevy::platform::collections::HashSet;
use bevy::prelude::{Entity, MessageReader, MessageWriter, Query, Res, ResMut, With};
use common::commands::ChangeShipOrdersCommand;
use common::components::Owner;
use common::components::shipyard::Shipyard;
use common::events::InventoryForProductionChangedEvent;
use common::session_data::{ShipConfigurationManifest, ShipTemplateChangedEvent};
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
    mut events: MessageReader<ShipTemplateChangedEvent>,
    shipyards: Query<(Entity, &Shipyard)>,
    mut inventory_update_writer: MessageWriter<InventoryForProductionChangedEvent>,
) {
    let changed_templates: HashSet<_> = events.read().map(|x| x.template).collect();
    for (station, shipyard) in &shipyards {
        let mut queue = shipyard.queue.iter();
        if queue.any(|x| changed_templates.contains(&x.template)) {
            inventory_update_writer.write(InventoryForProductionChangedEvent::new(station));
        }
    }
}

/// Shipyards only store materials for the templates of their owner, and for whatever is still inside their queue.
/// That has to happen before the tick is over, otherwise anyone who loads the game would be ahead of us.
pub fn update_stock_of_shipyards(
    mut changed_templates: MessageReader<ShipTemplateChangedEvent>,
    mut changed_orders: MessageReader<ChangeShipOrdersCommand>,
    mut started_ships: MessageReader<ProductionStartedEvent>,
    templates: Res<ShipConfigurationManifest>,
    shipyards: Query<(Entity, &Owner), With<Shipyard>>,
    mut trades: AutomaticTrades,
) {
    let changed_templates = changed_templates.read();
    let factions: HashSet<_> = changed_templates
        .filter_map(|x| Some(templates.get_template(&x.template)?.owner))
        .collect();
    let started_ships = started_ships.read();
    let started_ships = started_ships
        .filter(|x| matches!(x.kind, ProductionKind::Shipyard(_)))
        .map(|x| x.entity);
    let changed_queues: HashSet<_> = (changed_orders.read())
        .map(|x| Entity::from(x.station))
        .chain(started_ships)
        .collect();

    for (station, owner) in &shipyards {
        if factions.contains(&owner.faction_id) || changed_queues.contains(&station) {
            trades.update(station);
        }
    }
}
