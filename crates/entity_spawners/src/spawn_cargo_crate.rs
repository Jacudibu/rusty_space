use bevy::prelude::{Commands, Name};
use common::components::{CargoCrate, InSector, SelectableEntity, SimulationScale};
use common::types::entity_id_map::CargoCrateIdMap;
use common::types::entity_wrappers::CargoCrateEntity;
use common::types::persistent_entity_id::PersistentCargoCrateId;
use common::types::sector_position::SectorPosition;
use economy::{Inventory, SellOrders};
use game_data::{ItemId, ItemManifest};

/// Everyone may take as much as they want, so everything inside is on sale for nothing.
pub fn spawn_cargo_crate(
    commands: &mut Commands,
    cargo_crate_id_map: &mut CargoCrateIdMap,
    items: &ItemManifest,
    id: PersistentCargoCrateId,
    position: SectorPosition,
    content: impl IntoIterator<Item = (ItemId, u32)>,
) -> CargoCrateEntity {
    let mut inventory = Inventory::new(u32::MAX);
    for (item, amount) in content {
        inventory.add_item(item, amount, items);
    }
    let mut sell_orders = SellOrders::default();
    sell_orders.give_away(&inventory, items);

    let entity = commands.spawn((
        Name::new("Cargo Crate"),
        CargoCrate::new(id),
        SelectableEntity::CargoCrate,
        InSector::<CargoCrate>::new(position.sector),
        position,
        SimulationScale::default(),
        inventory,
        sell_orders,
    ));

    let entity = CargoCrateEntity::from(entity.id());
    cargo_crate_id_map.insert(id, entity);
    entity
}
