use crate::test_universe::coordinates;
use bevy::math::Vec2;
use common::simulation_time::SimulationTimestamp;
use common::types::celestial_mass::{CelestialMass, EarthMass, SolarMass};
use common::types::map_layout::MapLayout;
use common::types::map_settings::MapSettings;
use common::types::persistent_entity_id::{PersistentAsteroidId, PersistentFactionId};
use common::types::polar_coordinates::PolarCoordinates;
use common::types::sector_size::SectorSize;
use common::types::universe_seed::UniverseSeed;
use game_data::{
    AsteroidManifest, COPPER_ORE_ITEM_ID, CRYSTAL_ASTEROID_ID, HYDROGEN_ITEM_ID, IRON_ASTEROID_ID,
    IRON_ORE_ITEM_ID, ItemId,
};
use map_generation::ORBITS;
use persistence::data::{CelestialKindSaveData, SectorSaveData};
use universe_builder::celestial_builder::SectorCelestialBuilder;
use universe_builder::sector_builder::{RandomAsteroids, SectorAsteroidBuilder, SectorBuilder};

pub fn create_test_data(
    player_faction: PersistentFactionId,
    seed: &UniverseSeed,
    asteroid_manifest: &AsteroidManifest,
    asteroid_count: u32,
) -> Vec<SectorSaveData> {
    let map_layout = MapLayout::default();
    let mut sectors = SectorBuilder::default();
    sectors.add(coordinates::CENTER).with_owner(player_faction);

    sectors
        .add(coordinates::RIGHT)
        .with_celestial(
            SectorCelestialBuilder::new(
                CelestialKindSaveData::Star,
                PolarCoordinates {
                    radial_distance: 0.0,
                    angle: 0.0,
                }
                .to_cartesian(),
            )
            .with_mass(CelestialMass::SolarMass(SolarMass::from_solar_mass(1, 0))),
        )
        .with_celestial(SectorCelestialBuilder::new(
            CelestialKindSaveData::Terrestrial {
                ores: vec![ItemId::from_name("lithium_item")],
            },
            PolarCoordinates {
                radial_distance: ORBITS[0],
                angle: 100.0,
            }
            .to_cartesian(),
        ))
        .with_celestial(SectorCelestialBuilder::new(
            CelestialKindSaveData::Terrestrial {
                ores: vec![IRON_ORE_ITEM_ID, COPPER_ORE_ITEM_ID],
            },
            PolarCoordinates {
                radial_distance: ORBITS[1],
                angle: 210.0,
            }
            .to_cartesian(),
        ))
        .with_celestial(
            SectorCelestialBuilder::new(
                CelestialKindSaveData::GasGiant {
                    resources: vec![HYDROGEN_ITEM_ID],
                },
                PolarCoordinates {
                    radial_distance: ORBITS[2],
                    angle: 0.0,
                }
                .to_cartesian(),
            )
            // Just like Jupiter
            .with_mass(CelestialMass::EarthMass(EarthMass::from_earth_mass(318, 0))),
        )
        .with_generator_at(PolarCoordinates::new(ORBITS[1], 280.0).to_cartesian())
        .with_owner(player_faction);

    for (sector, kind, average_velocity) in [
        (
            coordinates::TOP_RIGHT,
            IRON_ASTEROID_ID,
            Vec2::new(1.5, 1.5),
        ),
        (
            coordinates::TOP_RIGHT_TOP_RIGHT,
            CRYSTAL_ASTEROID_ID,
            Vec2::new(-0.5, -1.3),
        ),
    ] {
        sectors.add(sector).with_asteroids(
            SectorAsteroidBuilder::new()
                .with_average_velocity(average_velocity)
                .add_random_live_asteroids(
                    &RandomAsteroids {
                        sector,
                        size: SectorSize::NORMAL,
                        amounts: &[(kind, asteroid_count)],
                        now: SimulationTimestamp::MIN,
                        seed,
                        settings: &MapSettings::default(),
                        map_layout: &map_layout,
                        manifest: asteroid_manifest,
                    },
                    PersistentAsteroidId::next,
                ),
        );
    }
    sectors
        .add(coordinates::BOTTOM_LEFT)
        .with_owner(player_faction);

    // Another source of energy cells and hydrogen, in case somebody opens the gate
    let orbit = |index: usize, angle| PolarCoordinates::new(ORBITS[index], angle).to_cartesian();
    let gas_giant = CelestialKindSaveData::GasGiant {
        resources: vec![HYDROGEN_ITEM_ID],
    };
    sectors
        .add(coordinates::LEFT)
        .with_celestial(
            SectorCelestialBuilder::new(CelestialKindSaveData::Star, Vec2::ZERO)
                .with_mass(CelestialMass::SolarMass(SolarMass::from_solar_mass(0, 50))),
        )
        .with_celestial(
            SectorCelestialBuilder::new(gas_giant, orbit(0, 200.0))
                .with_mass(CelestialMass::EarthMass(EarthMass::from_earth_mass(95, 0))),
        )
        .with_generator_at(orbit(1, 60.0));
    sectors.build().data
}
