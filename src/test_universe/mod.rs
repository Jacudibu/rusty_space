use crate::settings::Settings;
use bevy::app::{App, Plugin};
use bevy::prelude::{Name, Startup, World};
use common::components::{Faction, LocalPlayerFaction, Player};
use common::session_data::ShipConfigurationManifest;
use common::types::entity_id_map::{FactionIdMap, PlayerIdMap};
use common::types::persistent_entity_id::{PersistentFactionId, PersistentPlayerId};
use game_data::AsteroidManifest;

mod coordinates;
mod gate_test_data;
mod sector_test_data;
mod ship_test_data;
mod station_test_data;

pub struct TestUniverseDataPlugin;
impl Plugin for TestUniverseDataPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, load_test_universe);
    }
}

pub fn load_test_universe(world: &mut World) {
    let player_faction = spawn_test_player_faction(world);
    let mut templates = ShipConfigurationManifest::default();
    templates.add_starting_templates(player_faction, world.resource(), world.resource());
    world.insert_resource(templates);

    let settings = world.resource::<Settings>().clone();

    world.insert_resource(sector_test_data::create_test_data(
        player_faction,
        world
            .get_resource::<AsteroidManifest>()
            .expect("Manifests should be parsed before TestUniversePlugin is added!"),
        settings.asteroids_per_sector,
    ));
    world.insert_resource(gate_test_data::create_test_data());
    world.insert_resource(station_test_data::create_test_data(
        player_faction,
        &settings,
    ));
    world.insert_resource(ship_test_data::create_test_data(player_faction, &settings));
}

fn spawn_test_player_faction(world: &mut World) -> PersistentFactionId {
    let player_id = PersistentPlayerId::next();
    let faction_id = PersistentFactionId::next();
    world.insert_resource(LocalPlayerFaction { faction_id });

    let faction_entity = world
        .spawn((
            Name::new("Player Faction"),
            Faction {
                faction_id,
                faction_color: bevy::color::palettes::css::LIME.into(),
                players: vec![player_id],
            },
        ))
        .id();

    let mut faction_id_map = FactionIdMap::default();
    faction_id_map.insert(faction_id, faction_entity.into());
    world.insert_resource(faction_id_map);

    let player_entity = world
        .spawn((Name::new("Player"), Player { player_id }))
        .id();

    let mut player_id_map = PlayerIdMap::default();
    player_id_map.insert(player_id, player_entity.into());
    world.insert_resource(player_id_map);

    faction_id
}

#[cfg(test)]
mod test {
    use super::*;
    use bevy::math::Vec2;
    use common::components::SelectableEntity;
    use common::constants;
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
        for position in (gates.data.iter()).flat_map(|x| [&x.from_position, &x.to_position]) {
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
        world.insert_resource(Settings::default());
        load_test_universe(&mut world);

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
