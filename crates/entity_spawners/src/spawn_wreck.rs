use bevy::prelude::{Commands, Name};
use common::components::{InSector, Rotation, SelectableEntity, SimulationScale, Wreck};
use common::session_data::ShipConfigId;
use common::types::entity_id_map::WreckIdMap;
use common::types::entity_wrappers::WreckEntity;
use common::types::persistent_entity_id::PersistentWreckId;
use common::types::sector_position::SectorPosition;
use economy::{BuyOrders, Inventory, SellOrders};
use game_data::{ItemId, ItemManifest};
use std::collections::BTreeMap;

/// Everyone may take as much of the cargo as they want. Nobody is able to put anything inside, because it's the same as for
/// construction sites: There's a list of everything they want to have, and this one stays empty.
#[allow(clippy::too_many_arguments)]
pub fn spawn_wreck(
    commands: &mut Commands,
    wreck_id_map: &mut WreckIdMap,
    items: &ItemManifest,
    id: PersistentWreckId,
    config_id: ShipConfigId,
    position: SectorPosition,
    rotation: Rotation,
    parts: BTreeMap<ItemId, u32>,
    content: impl IntoIterator<Item = (ItemId, u32)>,
) -> WreckEntity {
    let mut inventory = Inventory::new(u32::MAX);
    for (item, amount) in content {
        inventory.add_item(item, amount, items);
    }
    let mut sell_orders = SellOrders::default();
    sell_orders.give_away(&inventory, items);

    let entity = commands.spawn((
        Name::new("Wreck"),
        Wreck::new(id, config_id, parts),
        SelectableEntity::Wreck(config_id),
        InSector::<Wreck>::new(position.sector),
        position,
        rotation,
        SimulationScale::default(),
        inventory,
        BuyOrders::default(),
        sell_orders,
    ));

    let entity = WreckEntity::from(entity.id());
    wreck_id_map.insert(id, entity);
    entity
}
