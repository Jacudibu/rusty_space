use bevy::prelude::{MessageWriter, Query, With};
use common::commands::DestroyStationCommand;
use common::components::{
    Asteroid, SectorContents, SectorWithAsteroids, SelectableEntity, SimulationScale, Station,
};
use common::types::sector_position::SectorPosition;

/// Nobody is able to build a station next to asteroids. But if an [upgrade](game_data::UpgradeEffect::RemoveAsteroids) got rid of
/// them and stops working, they come back.
pub fn destroy_stations_in_the_way(
    sectors: Query<
        (&SectorContents<Asteroid>, &SectorContents<Station>),
        With<SectorWithAsteroids>,
    >,
    asteroids: Query<(&SectorPosition, &SimulationScale), With<Asteroid>>,
    stations: Query<(&Station, &SectorPosition, &SelectableEntity)>,
    mut destroy_writer: MessageWriter<DestroyStationCommand>,
) {
    let mut destroyed = Vec::new();
    for (asteroids_in_sector, stations_in_sector) in &sectors {
        for station in stations_in_sector.iter() {
            let Ok((component, station_position, kind)) = stations.get(station.into()) else {
                continue;
            };
            let is_hit = |position: &SectorPosition, scale: &SimulationScale| {
                let distance = kind.radius() + SelectableEntity::ASTEROID_RADIUS * scale.scale;
                position.is_within(station_position, distance)
            };
            let mut asteroids =
                (asteroids_in_sector.iter()).filter_map(|x| asteroids.get(x.into()).ok());
            if asteroids.any(|(position, scale)| is_hit(position, scale)) {
                destroyed.push((component.id, station));
            }
        }
    }

    // Everything they drop receives a new id, which should be the same one on every machine
    destroyed.sort_unstable_by_key(|(id, _)| *id);
    for (_, station) in destroyed {
        destroy_writer.write(DestroyStationCommand { station });
    }
}
