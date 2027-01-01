//! Some destroyed ships leave a wreck behind, which stays in space until somebody tugs it close to a station, which pulls it in. See docs/design/warfare.md.

use bevy::app::{App, Plugin};
use bevy::ecs::system::SystemParam;
use bevy::prelude::{
    Commands, Entity, FixedUpdate, IntoScheduleConfigs, MessageReader, Query, Res, ResMut, With,
    Without, in_state, on_message,
};
use common::components::{PulledBy, Station, StationExtensions, TuggedBy, Wreck, WreckRecycling};
use common::constants;
use common::events::ShipBecameAWreckEvent;
use common::sector_ownership::SectorOwnership;
use common::states::SimulationState;
use common::system_sets::SimulationSystems;
use common::types::entity_id_map::WreckIdMap;
use common::types::entity_wrappers::StationEntity;
use common::types::persistent_entity_id::{
    ComponentWithPersistentId, NextPersistentIds, PersistentStationId,
};
use common::types::sector_position::SectorPosition;
use economy::Inventory;
use entity_spawners::spawn_wreck::spawn_wreck;
use game_data::{ItemId, ItemManifest};
use std::collections::BTreeMap;

pub struct WreckPlugin;
impl Plugin for WreckPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<ShipBecameAWreckEvent>().add_systems(
            FixedUpdate,
            (
                spawn_wrecks.run_if(on_message::<ShipBecameAWreckEvent>),
                attach_to_stations,
                hand_over_wrecks,
            )
                .chain()
                .run_if(in_state(SimulationState::Running))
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
            message.parts.clone(),
            message.items.iter().copied(),
        );
    }
}

/// Stations which are able to recycle something, and have the power for their tractor beam.
#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
struct PoweredStations<'w, 's> {
    stations: Query<
        'w,
        's,
        (
            Entity,
            &'static Station,
            &'static StationExtensions,
            &'static SectorPosition,
        ),
        With<WreckRecycling>,
    >,
    ownership: SectorOwnership<'w, 's>,
}

type PoweredStation = (PersistentStationId, StationEntity, SectorPosition);

impl PoweredStations<'_, '_> {
    fn find_all(&self) -> Vec<PoweredStation> {
        let stations = self.stations.iter();
        let stations = stations.filter(|(entity, _, extensions, _)| {
            !extensions.recycling_modules.is_empty() && self.ownership.has_power((*entity).into())
        });
        stations
            .map(|(entity, station, _, position)| (station.id, entity.into(), *position))
            .collect()
    }
}

/// Stations pull in every wreck within their range that isn't attached to a ship. They don't care how it got there.
///
/// If the station is destroyed, or loses its module or its power, wrecks stop wherever they are.
#[allow(clippy::type_complexity)]
fn attach_to_stations(
    mut commands: Commands,
    wrecks: Query<(Entity, &SectorPosition, Option<&PulledBy>), (With<Wreck>, Without<TuggedBy>)>,
    stations: PoweredStations,
) {
    if wrecks.is_empty() {
        return;
    }

    let stations = stations.find_all();
    for (wreck, position, pulled_by) in &wrecks {
        let current = pulled_by.map(|x| x.station);
        if current.is_some_and(|x| stations.iter().any(|(_, station, _)| *station == x)) {
            continue;
        }
        let mut wreck = commands.entity(wreck);
        match find_closest_station(&stations, position) {
            Some(station) => wreck.insert(PulledBy { station }),
            None if current.is_some() => wreck.remove::<PulledBy>(),
            None => continue,
        };
    }
}

fn find_closest_station(
    stations: &[PoweredStation],
    wreck: &SectorPosition,
) -> Option<StationEntity> {
    let range = constants::TRACTOR_BEAM_RANGE_OF_STATIONS;
    let stations = stations.iter().filter(|(.., x)| wreck.is_within(x, range));
    let distance = |x: &SectorPosition| x.local_position.distance_squared(wreck.local_position);
    let closest = stations.min_by(|(a_id, _, a), (b_id, _, b)| {
        let order = distance(a).total_cmp(&distance(b));
        order.then_with(|| a_id.cmp(b_id))
    });
    closest.map(|(_, station, _)| *station)
}

/// The station receives everything that's left of the wreck, but it takes some time and energy until the items are available.
fn hand_over_wrecks(
    mut commands: Commands,
    wrecks: Query<(Entity, &Wreck, &Inventory, &PulledBy, &SectorPosition)>,
    mut stations: Query<(&mut WreckRecycling, &SectorPosition), With<Station>>,
    mut wreck_id_map: ResMut<WreckIdMap>,
) {
    let arrived = wrecks.iter().filter(|(.., pulled_by, position)| {
        let station = stations.get(pulled_by.station.into());
        let range = constants::DISTANCE_TO_HAND_OVER_WRECKS;
        station.is_ok_and(|(_, station)| position.is_within(station, range))
    });
    // They have to wait in line, so the order matters
    let mut arrived: Vec<_> = arrived.collect();
    arrived.sort_by_key(|(_, wreck, ..)| wreck.id());

    for (entity, wreck, inventory, pulled_by, _) in arrived {
        let Ok((mut recycling, _)) = stations.get_mut(pulled_by.station.into()) else {
            continue;
        };

        let cargo = (inventory.inventory().iter()).map(|(item, x)| (*item, x.current));
        let mut content: BTreeMap<ItemId, u32> = wreck.parts().clone();
        for (item, amount) in cargo.filter(|(_, amount)| *amount > 0) {
            *content.entry(item).or_default() += amount;
        }
        recycling.add_wreck(content);

        wreck_id_map.remove_by_entity(&entity.into());
        commands.entity(entity).despawn();
    }
}
