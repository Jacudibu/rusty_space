//! Whatever has been dropped drifts through space inside a cargo crate, until somebody has taken all of it.

use bevy::app::{App, Plugin};
use bevy::prelude::{
    Changed, Commands, Entity, FixedUpdate, IntoScheduleConfigs, MessageReader, Query, Res, ResMut,
    With, on_message,
};
use common::components::{CargoCrate, SectorContents};
use common::constants;
use common::events::CargoWasDroppedEvent;
use common::system_sets::SimulationSystems;
use common::types::entity_id_map::CargoCrateIdMap;
use common::types::persistent_entity_id::{
    ComponentWithPersistentId, NextPersistentIds, PersistentCargoCrateId,
};
use common::types::sector_position::SectorPosition;
use economy::{Inventory, SellOrders};
use entity_spawners::spawn_cargo_crate::spawn_cargo_crate;
use game_data::{ItemId, ItemManifest};
use std::collections::BTreeMap;

pub struct CargoCratePlugin;
impl Plugin for CargoCratePlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<CargoWasDroppedEvent>().add_systems(
            FixedUpdate,
            (
                collect_dropped_cargo.run_if(on_message::<CargoWasDroppedEvent>),
                despawn_empty_crates,
            )
                .chain()
                .in_set(SimulationSystems::CargoCrates),
        );
    }
}

/// Puts everything into the closest crate, or into a new one if there's none nearby.
#[allow(clippy::too_many_arguments)]
fn collect_dropped_cargo(
    mut commands: Commands,
    mut messages: MessageReader<CargoWasDroppedEvent>,
    sectors: Query<&SectorContents<CargoCrate>>,
    crates: Query<(&CargoCrate, &SectorPosition)>,
    mut contents: Query<(&mut Inventory, &mut SellOrders), With<CargoCrate>>,
    items: Res<ItemManifest>,
    mut next_ids: ResMut<NextPersistentIds>,
    mut cargo_crate_id_map: ResMut<CargoCrateIdMap>,
) {
    // These don't exist yet, but there might be more than one ship that drops something at the same time.
    let mut new_crates = Vec::<NewCrate>::new();

    for message in messages.read() {
        let position = message.position;
        let existing_crates = (sectors.get(position.sector.into()).into_iter())
            .flat_map(|x| x.iter())
            .filter_map(|x| crates.get(x.into()).ok())
            .map(|(x, position)| (x.id(), *position));
        let nearby_crates = existing_crates
            .chain(new_crates.iter().map(|x| (x.id, x.position)))
            .filter(|(_, x)| x.sector == position.sector)
            .map(|(id, x)| {
                let distance = x.local_position.distance(position.local_position);
                (id, distance)
            })
            .filter(|(_, distance)| *distance <= constants::CARGO_CRATE_MERGE_DISTANCE);
        // There's no particular order in which crates are found, so it has to be clear which one is chosen.
        let closest = nearby_crates.min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));

        let Some((id, _)) = closest else {
            new_crates.push(NewCrate {
                id: next_ids.cargo_crate(),
                position,
                items: message.items.iter().copied().collect(),
            });
            continue;
        };

        if let Some(new_crate) = new_crates.iter_mut().find(|x| x.id == id) {
            for (item, amount) in &message.items {
                *new_crate.items.entry(*item).or_default() += amount;
            }
        } else if let Some(entity) = cargo_crate_id_map.get_entity(&id)
            && let Ok((mut inventory, mut sell_orders)) = contents.get_mut(entity.into())
        {
            for (item, amount) in &message.items {
                inventory.add_item(*item, *amount, &items);
            }
            sell_orders.give_away(&inventory, &items);
        }
    }

    for new_crate in new_crates {
        spawn_cargo_crate(
            &mut commands,
            &mut cargo_crate_id_map,
            &items,
            new_crate.id,
            new_crate.position,
            new_crate.items,
        );
    }
}

struct NewCrate {
    id: PersistentCargoCrateId,
    position: SectorPosition,
    items: BTreeMap<ItemId, u32>,
}

/// Crates stay as long as a ship is on its way to put something inside.
#[allow(clippy::type_complexity)]
pub(crate) fn despawn_empty_crates(
    mut commands: Commands,
    crates: Query<(Entity, &Inventory), (With<CargoCrate>, Changed<Inventory>)>,
    mut cargo_crate_id_map: ResMut<CargoCrateIdMap>,
) {
    for (entity, inventory) in &crates {
        let is_empty =
            (inventory.inventory().values()).all(|x| x.current == 0 && x.planned_incoming == 0);
        if is_empty {
            cargo_crate_id_map.remove_by_entity(&entity.into());
            commands.entity(entity).despawn();
        }
    }
}
