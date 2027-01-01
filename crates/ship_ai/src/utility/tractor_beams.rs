//! Ships which are tugging a wreck have to move its weight as well, and let go of it as soon as they aren't on their way to
//! recycle it anymore. The wreck itself is moved by the physics inside the `simulation` crate.

use bevy::ecs::system::SystemParam;
use bevy::prelude::{Commands, Entity, Query, Res, With};
use common::components::task_kind::TaskKind;
use common::components::task_queue::TaskQueue;
use common::components::{Engine, InSector, Ship, TractorBeam, TuggedBy, Tugging, Wreck};
use common::constants;
use common::session_data::ShipConfigurationManifest;
use common::types::entity_wrappers::{ShipEntity, WreckEntity};
use common::types::sector_position::SectorPosition;

/// Whether the ship is close enough to attach a wreck.
pub(crate) fn is_wreck_in_range(ship: &SectorPosition, wreck: &SectorPosition) -> bool {
    is_within(ship, wreck, constants::TRACTOR_BEAM_RANGE)
}

/// Whether the ship is close enough to hand a wreck over to a station.
pub(crate) fn is_station_in_range(ship: &SectorPosition, station: &SectorPosition) -> bool {
    is_within(ship, station, constants::ITEM_TRANSFER_RANGE)
}

fn is_within(ship: &SectorPosition, target: &SectorPosition, range: f32) -> bool {
    let distance_squared = (ship.local_position).distance_squared(target.local_position);
    ship.sector == target.sector && distance_squared <= range * range
}

/// Tells how much a wreck slows a ship down. It's as heavy as the ship it used to be.
#[derive(SystemParam)]
pub(crate) struct TowingEngines<'w, 's> {
    configurations: Res<'w, ShipConfigurationManifest>,
    ships: Query<'w, 's, &'static Ship>,
    wrecks: Query<'w, 's, &'static Wreck>,
}

impl TowingEngines<'_, '_> {
    pub fn get(&self, ship: ShipEntity, wreck: Option<WreckEntity>) -> Option<Engine> {
        let ship = self.ships.get(ship.into()).ok()?.config_id();
        let ship = &self.configurations.get_by_id(&ship)?.computed_stats;
        let wreck = wreck.and_then(|x| self.wrecks.get(x.into()).ok());
        let wreck = wreck.and_then(|x| self.configurations.get_by_id(&x.config_id()));
        let weight = wreck.map_or(0, |x| x.computed_stats.weight);
        Some(Engine::from(&ship.engine_with_load(weight)))
    }
}

/// Compares all of them in every tick, so it doesn't matter how a ship got its wreck or why it's gone. There aren't many ships
/// with a tractor beam.
pub(crate) fn adjust_engines(
    mut commands: Commands,
    ships: Query<(Entity, &Engine, Option<&Tugging>), With<TractorBeam>>,
    engines: TowingEngines,
) {
    for (entity, current, tugging) in &ships {
        let engine = engines.get(entity.into(), tugging.map(|x| x.wreck()));
        if let Some(engine) = engine.filter(|x| x != current) {
            commands.entity(entity).insert(engine);
        }
    }
}

/// It doesn't matter why the ship has changed its mind, the wreck always stays where it is.
/// That has to wait if they are inside a gate, because they'll only be in a sector once they've left it.
#[allow(clippy::type_complexity)]
pub(crate) fn release_wrecks(
    mut commands: Commands,
    ships: Query<(&Tugging, Option<&TaskQueue>), (With<Ship>, With<InSector<Ship>>)>,
) {
    for (tugging, queue) in &ships {
        let wreck = tugging.wreck();
        let mut tasks = queue.into_iter().flat_map(|x| x.kinds());
        let is_still_needed =
            tasks.any(|x| matches!(x, TaskKind::RecycleWreck { data } if data.wreck == wreck));
        if !is_still_needed {
            commands.entity(wreck.into()).remove::<TuggedBy>();
        }
    }
}
