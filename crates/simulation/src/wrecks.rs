//! Some destroyed ships leave a wreck behind, which stays in space until somebody tugs it to a station. See docs/design/warfare.md.

use bevy::app::{App, Plugin};
use bevy::ecs::entity::EntityHashSet;
use bevy::prelude::{
    Commands, FixedUpdate, IntoScheduleConfigs, MessageReader, Query, Res, ResMut, With, on_message,
};
use common::components::{Station, Wreck, WreckRecycling};
use common::events::{ShipBecameAWreckEvent, WreckWasDeliveredEvent};
use common::session_data::ShipConfigurationManifest;
use common::system_sets::SimulationSystems;
use common::types::entity_id_map::WreckIdMap;
use common::types::persistent_entity_id::NextPersistentIds;
use economy::Inventory;
use entity_spawners::spawn_wreck::spawn_wreck;
use game_data::{ItemId, ItemManifest};
use std::collections::BTreeMap;

pub struct WreckPlugin;
impl Plugin for WreckPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<ShipBecameAWreckEvent>()
            .add_message::<WreckWasDeliveredEvent>()
            .add_systems(
                FixedUpdate,
                (
                    spawn_wrecks.run_if(on_message::<ShipBecameAWreckEvent>),
                    hand_over_wrecks.run_if(on_message::<WreckWasDeliveredEvent>),
                )
                    .chain()
                    .in_set(SimulationSystems::CargoCrates),
            );
    }
}

fn spawn_wrecks(
    mut commands: Commands,
    mut messages: MessageReader<ShipBecameAWreckEvent>,
    items: Res<ItemManifest>,
    mut next_ids: ResMut<NextPersistentIds>,
    mut wreck_id_map: ResMut<WreckIdMap>,
) {
    for message in messages.read() {
        spawn_wreck(
            &mut commands,
            &mut wreck_id_map,
            &items,
            next_ids.wreck(),
            message.config_id,
            message.position,
            message.rotation,
            message.items.iter().copied(),
        );
    }
}

/// The station receives everything that's left of the wreck, but it takes some time and energy until the items are available.
fn hand_over_wrecks(
    mut commands: Commands,
    mut messages: MessageReader<WreckWasDeliveredEvent>,
    wrecks: Query<(&Wreck, &Inventory)>,
    mut stations: Query<&mut WreckRecycling, With<Station>>,
    ship_configs: Res<ShipConfigurationManifest>,
    mut wreck_id_map: ResMut<WreckIdMap>,
) {
    let mut already_delivered = EntityHashSet::default();

    for message in messages.read() {
        let Ok((wreck, inventory)) = wrecks.get(message.wreck.into()) else {
            continue;
        };
        // The station might have been destroyed during this tick, so the wreck stays where it is
        let Ok(mut recycling) = stations.get_mut(message.station.into()) else {
            continue;
        };
        if !already_delivered.insert(message.wreck.into()) {
            continue;
        }

        let cargo = (inventory.inventory().iter()).map(|(item, x)| (*item, x.current));
        let parts = ship_configs.get_by_id(&wreck.config_id());
        let parts = (parts.into_iter()).flat_map(|x| x.computed_stats.recyclable_materials());
        let mut content = BTreeMap::<ItemId, u32>::new();
        for (item, amount) in cargo.chain(parts).filter(|(_, amount)| *amount > 0) {
            *content.entry(item).or_default() += amount;
        }
        recycling.add_wreck(content);

        wreck_id_map.remove_by_entity(&message.wreck);
        commands.entity(message.wreck.into()).despawn();
    }
}
