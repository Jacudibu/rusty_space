use crate::celestial_builder::SectorCelestialBuilder;
use bevy::prelude::{Circle, Deref, DerefMut, ShapeSample, Vec2};
use common::constants;
use common::shared_logic::calculate_milliseconds_until_asteroid_leaves_hexagon;
use common::simulation_time::SimulationTimestamp;
use common::types::map_layout::MapLayout;
use common::types::persistent_entity_id::{PersistentAsteroidId, PersistentFactionId};
use common::types::universe_seed::{RandomNumbersFor, UniverseSeed};
use game_data::{AsteroidDataId, AsteroidManifest};
use hexx::Hex;
use persistence::data::{
    AsteroidSaveData, DockingBaySaveData, GeneratorSaveData, SaveDataCollection,
    SectorAsteroidSaveData, SectorCelestialsSaveData, SectorFeatureSaveData, SectorSaveData,
};
use rand::RngExt;
use rand::prelude::Distribution;

#[derive(Deref, DerefMut, Default)]
pub struct SectorBuilder {
    data: Vec<IndividualSectorBuilder>,
}

#[derive(Deref, DerefMut)]
pub struct IndividualSectorBuilder {
    data: SectorSaveData,
}
#[derive(Deref, DerefMut)]
pub struct SectorAsteroidBuilder {
    data: SectorAsteroidSaveData,
}

/// Where generators are if there's something else in the center of their sector.
/// That's further away than everything we usually put in there.
const DEFAULT_GENERATOR_ORBIT: Vec2 = Vec2::new(0.0, -450.0);

impl SectorBuilder {
    /// Adds a neutral sector. Its generator is dormant, and usually right in the center.
    pub fn add(&mut self, hex: Hex) -> &mut IndividualSectorBuilder {
        self.data.push(IndividualSectorBuilder {
            data: SectorSaveData {
                coordinate: hex,
                features: SectorFeatureSaveData::default(),
                owner: None,
                generator: GeneratorSaveData {
                    local_position: Vec2::ZERO,
                    orbit: None,
                    energy_cells: Some(0),
                    cell_lasts_until: SimulationTimestamp::MIN,
                    suppliers: Vec::new(),
                    docking_bay: DockingBaySaveData::default(),
                },
            },
        });
        self.data.last_mut().unwrap()
    }

    pub fn build(self) -> SaveDataCollection<SectorSaveData> {
        SaveDataCollection {
            data: self.data.into_iter().map(|x| x.build()).collect(),
        }
    }
}

impl IndividualSectorBuilder {
    /// Adds a celestial to this sector. Everything inside the sector orbits around the heaviest one.
    pub fn with_celestial(&mut self, builder: SectorCelestialBuilder) -> &mut Self {
        let celestial = builder.data;
        if let Some(data) = &mut self.features.celestials {
            if celestial.mass.as_stellar_mass() > data.center_mass.as_stellar_mass() {
                data.center_mass = celestial.mass;
            }
            data.celestials.push(celestial);
        } else {
            self.features.celestials = Some(SectorCelestialsSaveData {
                center_mass: celestial.mass,
                celestials: vec![celestial],
            });
        }
        self
    }

    /// The sector starts with a full generator, and the traders of its owner are going to supply it.
    pub fn with_owner(&mut self, owner: PersistentFactionId) -> &mut Self {
        self.owner = Some(owner);
        self.generator.energy_cells = None;
        self.generator.suppliers = vec![owner];
        self
    }

    /// Changes how many energy cells are inside the generator. There may be more of them than it usually stores.
    pub fn with_energy_cells(&mut self, amount: u32) -> &mut Self {
        self.generator.energy_cells = Some(amount);
        self
    }

    pub fn with_generator_at(&mut self, local_position: Vec2) -> &mut Self {
        self.generator.local_position = local_position;
        self
    }

    pub fn with_asteroids(&mut self, asteroid_builder: SectorAsteroidBuilder) -> &mut Self {
        self.features.asteroids = Some(asteroid_builder.data);
        self
    }

    fn build(mut self) -> SectorSaveData {
        if self.features.celestials.is_some() && self.generator.local_position == Vec2::ZERO {
            self.generator.local_position = DEFAULT_GENERATOR_ORBIT;
        }
        self.data
    }
}

impl Default for SectorAsteroidBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl SectorAsteroidBuilder {
    pub fn new() -> Self {
        Self {
            data: SectorAsteroidSaveData {
                average_velocity: Vec2::ONE,
                asteroid_materials: Vec::new(),
                live_asteroids: Vec::new(),
                respawning_asteroids: Vec::new(),
            },
        }
    }

    pub fn with_average_velocity(mut self, velocity: Vec2) -> Self {
        self.average_velocity = velocity;
        self
    }

    pub fn add_random_live_asteroids(
        mut self,
        sector_hex: Hex,
        amount: usize,
        universe_seed: &UniverseSeed,
        map_layout: &MapLayout,
        asteroid_manifest: &AsteroidManifest,
        asteroid_data_id: AsteroidDataId,
    ) -> Self {
        let shape = Circle::new(constants::ASTEROID_AREA_RADIUS);
        let position_rng =
            universe_seed.for_sector(sector_hex, RandomNumbersFor::AsteroidPositions);
        let mut inner_rng =
            universe_seed.for_sector(sector_hex, RandomNumbersFor::AsteroidProperties);

        let manifest = asteroid_manifest.get(&asteroid_data_id).unwrap();
        if !self.asteroid_materials.contains(&manifest.material) {
            self.asteroid_materials.push(manifest.material);
        }

        let velocity = self.average_velocity;

        self.live_asteroids.extend(
            shape
                .interior_dist()
                .sample_iter(position_rng)
                .take(amount)
                .map(|local_position| {
                    let velocity = Vec2::new(
                        velocity.x
                            * inner_rng.random_range(constants::ASTEROID_VELOCITY_RANDOM_RANGE),
                        velocity.y
                            * inner_rng.random_range(constants::ASTEROID_VELOCITY_RANDOM_RANGE),
                    );

                    let despawn_after = calculate_milliseconds_until_asteroid_leaves_hexagon(
                        map_layout.hex_edge_vertices,
                        local_position,
                        velocity,
                    );

                    let rotation =
                        inner_rng.random_range(constants::ASTEROID_ROTATION_RANDOM_RANGE);
                    let ore = inner_rng.random_range(constants::ASTEROID_ORE_RANGE);
                    AsteroidSaveData {
                        id: PersistentAsteroidId::next(),
                        manifest_id: asteroid_data_id,
                        position: local_position,
                        velocity,
                        rotation: rotation * std::f32::consts::PI * 1000.0,
                        angular_velocity: rotation,
                        ore_item_id: manifest.material,
                        ore_current: ore,
                        ore_max: ore,
                        lifetime: SimulationTimestamp::from(despawn_after),
                    }
                }),
        );

        self
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use bevy::prelude::Color;
    use common::types::celestial_mass::{CelestialMass, SolarMass};
    use game_data::{AsteroidData, IRON_ASTEROID_ID, IRON_ORE_ITEM_ID};
    use persistence::data::CelestialKindSaveData;
    use std::path::PathBuf;

    /// The same seed should create the same universe for everyone.
    ///
    /// If this fails after updating a dependency, all universes with random numbers are going to look different from now on.
    #[test]
    fn seeds_always_lead_to_the_same_asteroids() {
        let asteroid = AsteroidData {
            name: "Iron Asteroid".to_string(),
            material: IRON_ORE_ITEM_ID,
            amount: 0..1,
            sprite: PathBuf::new(),
            sprite_color: Color::WHITE,
        };
        let manifest = AsteroidManifest::from_iter([(IRON_ASTEROID_ID, asteroid)]);
        let asteroids = SectorAsteroidBuilder::new().add_random_live_asteroids(
            Hex::new(1, -2),
            1000,
            &UniverseSeed::from_seed(42),
            &MapLayout::default(),
            &manifest,
            IRON_ASTEROID_ID,
        );

        let asteroid = asteroids.live_asteroids.last().unwrap();
        assert_eq!(Vec2::new(308.88467, 48.092987), asteroid.position);
        assert_eq!(Vec2::new(0.8994568, 0.90302986), asteroid.velocity);
        assert_eq!(0.00052979763, asteroid.angular_velocity);
        assert_eq!(437, asteroid.ore_current);
        assert_eq!(SimulationTimestamp::from(228508), asteroid.lifetime);
    }

    #[test]
    fn everything_orbits_around_the_heaviest_celestial() {
        let star_mass = CelestialMass::SolarMass(SolarMass::from_solar_mass(1, 0));
        let star = || {
            SectorCelestialBuilder::new(CelestialKindSaveData::Star, Vec2::ZERO)
                .with_mass(star_mass)
        };
        let planet = || {
            SectorCelestialBuilder::new(CelestialKindSaveData::Terrestrial, Vec2::new(100.0, 0.0))
        };

        let mut sectors = SectorBuilder::default();
        sectors
            .add(Hex::ZERO)
            .with_celestial(star())
            .with_celestial(planet());
        sectors
            .add(Hex::X)
            .with_celestial(planet())
            .with_celestial(star());

        for sector in sectors.build().data {
            let celestials = sector.features.celestials.unwrap();
            assert_eq!(2, celestials.celestials.len());
            assert_eq!(star_mass, celestials.center_mass);
        }
    }
}
