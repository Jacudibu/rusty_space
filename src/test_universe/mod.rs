//! Small, but there's a bit of everything, and all of it is already running. It's always the same one.

use crate::settings::Settings;
use bevy::prelude::World;
use common::types::persistent_entity_id::PersistentFactionId;
use persistence::data::{SaveDataCollection, UnexploredGateSaveData};

mod coordinates;
mod gate_test_data;
mod sector_test_data;
mod ship_test_data;
mod station_test_data;

pub fn create(world: &mut World, player_faction: PersistentFactionId, settings: &Settings) {
    world.insert_resource(sector_test_data::create_test_data(
        player_faction,
        world.resource(),
        world.resource(),
        settings.asteroids_per_sector,
    ));
    world.insert_resource(gate_test_data::create_test_data());
    // Nobody ever leaves this one, so there's no need to generate anything
    world.insert_resource(SaveDataCollection::<UnexploredGateSaveData>::default());
    world.insert_resource(station_test_data::create_test_data(
        player_faction,
        settings,
    ));
    world.insert_resource(ship_test_data::create_test_data(player_faction, settings));
}

#[cfg(test)]
mod test {
    use super::*;
    use bevy::math::Vec2;
    use common::components::SelectableEntity;
    use common::constants;
    use common::types::universe_seed::UniverseSeed;
    use game_data::GameData;
    use hexx::Hex;
    use persistence::data::{
        CelestialKindSaveData, GatePairSaveData, SaveDataCollection, SectorSaveData,
        StationSaveData,
    };
    use std::path::Path;

    /// Everything that's big enough to be in the way of new stations, except for the edges of its sector.
    fn find_obstacles(world: &World) -> Vec<(Hex, Vec2, SelectableEntity)> {
        let sectors = world.resource::<SaveDataCollection<SectorSaveData>>();
        let gates = world.resource::<SaveDataCollection<GatePairSaveData>>();
        let stations = world.resource::<SaveDataCollection<StationSaveData>>();

        let mut result = Vec::new();
        for sector in &sectors.data {
            let generator = sector.generator.local_position;
            result.push((sector.coordinate, generator, SelectableEntity::Generator));
            for celestial in sector
                .features
                .celestials
                .iter()
                .flat_map(|x| &x.celestials)
            {
                let kind = match celestial.kind {
                    CelestialKindSaveData::Star => SelectableEntity::Star,
                    _ => SelectableEntity::Celestial,
                };
                result.push((sector.coordinate, celestial.local_position, kind));
            }
        }
        for position in (gates.data.iter()).flat_map(|x| [&x.from.position, &x.to.position]) {
            result.push((
                position.sector,
                position.local_position,
                SelectableEntity::Gate,
            ));
        }
        for position in stations.data.iter().map(|x| &x.position) {
            result.push((
                position.sector,
                position.local_position,
                SelectableEntity::Station,
            ));
        }
        result
    }

    /// Things on different orbits don't have the same speed, so all of them are going to pass each other at some point.
    #[test]
    fn stations_fit_on_every_orbit() {
        let mut world = World::new();
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/data");
        GameData::load(&data, &mut world).unwrap();
        world.insert_resource(UniverseSeed::from_seed(0));
        create(
            &mut world,
            PersistentFactionId::next(),
            &Settings::default(),
        );

        let obstacles = find_obstacles(&world);
        let sectors = world.resource::<SaveDataCollection<SectorSaveData>>();
        let mut found = 0;
        for sector in (sectors.data.iter()).filter(|x| x.features.celestials.is_some()) {
            let orbits: Vec<_> = obstacles
                .iter()
                .filter(|(coordinate, _, _)| *coordinate == sector.coordinate)
                .map(|(_, position, kind)| (position.length(), kind.radius()))
                .collect();

            for (station, _) in orbits.iter().filter(|(orbit, _)| *orbit > 0.0) {
                let min_distance = constants::MINIMUM_DISTANCE_BETWEEN_STATIONS;
                assert!(station + min_distance <= constants::SECTOR_INCIRCLE_RADIUS);
                for (orbit, radius) in &orbits {
                    let distance = (station - orbit).abs();
                    let is_same_orbit = distance < 0.01;
                    assert!(
                        is_same_orbit || distance >= min_distance + radius,
                        "Stations at {station} are too close to {orbit}"
                    );
                }
                found += 1;
            }
        }
        // Three planets, two gates, a generator and a station
        // One planet, one gate and a generator behind the closed gate
        assert_eq!(7 + 3, found);
    }
}
