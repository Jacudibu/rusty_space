use crate::celestial_builder::SectorCelestialBuilder;
use bevy::prelude::{Circle, Deref, DerefMut, ShapeSample, Vec2};
use common::components::{GeneratorUpgrades, SelectableEntity};
use common::constants;
use common::shared_logic::calculate_milliseconds_until_asteroid_leaves_hexagon;
use common::simulation_time::SimulationTimestamp;
use common::types::belt_area::BeltArea;
use common::types::map_layout::MapLayout;
use common::types::map_position::MapPosition;
use common::types::map_settings::MapSettings;
use common::types::persistent_entity_id::{PersistentAsteroidId, PersistentFactionId};
use common::types::polar_coordinates::PolarCoordinates;
use common::types::sector_size::SectorSize;
use common::types::universe_seed::{RandomNumbersFor, UniverseSeed};
use game_data::{AsteroidDataId, AsteroidManifest};
use hexx::Hex;
use persistence::data::{
    AsteroidBeltSaveData, AsteroidSaveData, BeltAsteroidSaveData, GeneratorSaveData,
    SaveDataCollection, SectorAsteroidSaveData, SectorCelestialsSaveData, SectorFeatureSaveData,
    SectorSaveData,
};
use rand::RngExt;
use rand::seq::SliceRandom;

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
/// That's further away than everything we usually put in there. Counts for sectors with a normal size.
const DEFAULT_GENERATOR_ORBIT: Vec2 = Vec2::new(0.0, -450.0);

impl SectorBuilder {
    /// Adds a neutral sector. Its generator is dormant, and usually right in the center.
    pub fn add(&mut self, hex: Hex) -> &mut IndividualSectorBuilder {
        self.data.push(IndividualSectorBuilder::new(hex));
        self.data.last_mut().unwrap()
    }

    pub fn build(self) -> SaveDataCollection<SectorSaveData> {
        SaveDataCollection {
            data: self.data.into_iter().map(|x| x.build()).collect(),
        }
    }
}

impl IndividualSectorBuilder {
    /// Same as [SectorBuilder::add], in case there's only one of them. Has a normal size, and is right next to all other
    /// sectors with neighboring coordinates.
    pub fn new(hex: Hex) -> Self {
        Self {
            data: SectorSaveData {
                coordinate: hex,
                name: format!("[{},{}]", hex.x, hex.y),
                position: hex.into(),
                size: SectorSize::NORMAL,
                features: SectorFeatureSaveData::default(),
                owner: None,
                generator: GeneratorSaveData {
                    local_position: Vec2::ZERO,
                    orbit: None,
                    energy_cells: Some(0),
                    cell_lasts_until: SimulationTimestamp::MIN,
                    suppliers: Vec::new(),
                    upgrades: GeneratorUpgrades::default(),
                    goods: Vec::new(),
                },
            },
        }
    }

    /// It's called after its coordinate otherwise.
    pub fn with_name(&mut self, name: impl Into<String>) -> &mut Self {
        self.name = name.into();
        self
    }

    /// Large sectors would overlap with their neighbors otherwise.
    pub fn with_position(&mut self, position: MapPosition) -> &mut Self {
        self.position = position;
        self
    }

    /// Nothing that's already inside of the sector is moved by this.
    pub fn with_size(&mut self, size: SectorSize) -> &mut Self {
        self.size = size;
        self
    }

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
                asteroid_belt: None,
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

    /// There has to be a [star](Self::with_celestial) already, because that's what it orbits around.
    pub fn with_asteroid_belt(&mut self, belt: AsteroidBeltSaveData) -> &mut Self {
        let celestials = self.features.celestials.as_mut();
        celestials
            .expect("Asteroid belts need something to orbit around")
            .asteroid_belt = Some(belt);
        self
    }

    pub fn build(mut self) -> SectorSaveData {
        if self.features.celestials.is_some() && self.generator.local_position == Vec2::ZERO {
            self.generator.local_position = DEFAULT_GENERATOR_ORBIT * self.size.scale();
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

    /// Every asteroid receives the next id.
    pub fn add_random_live_asteroids(
        mut self,
        asteroids: &RandomAsteroids,
        mut next_id: impl FnMut() -> PersistentAsteroidId,
    ) -> Self {
        let RandomAsteroids { seed, sector, .. } = asteroids;
        let shape = Circle::new(asteroids.size.asteroid_area_radius());
        let edges = asteroids.map_layout.edges_of(asteroids.size);
        let mut position_rng = seed.for_sector(*sector, RandomNumbersFor::AsteroidPositions);
        let mut inner_rng = seed.for_sector(*sector, RandomNumbersFor::AsteroidProperties);
        let average_velocity = self.average_velocity;

        for (kind, amount) in asteroids.amounts {
            let material = asteroids.manifest[kind].material;
            if !self.asteroid_materials.contains(&material) {
                self.asteroid_materials.push(material);
            }
            let richness = asteroids.settings.ore(material).richness;

            for _ in 0..*amount {
                let position = shape.sample_interior(&mut position_rng);
                let velocity = Vec2::new(
                    average_velocity.x
                        * inner_rng.random_range(constants::ASTEROID_VELOCITY_RANDOM_RANGE),
                    average_velocity.y
                        * inner_rng.random_range(constants::ASTEROID_VELOCITY_RANDOM_RANGE),
                );

                let despawn_after =
                    calculate_milliseconds_until_asteroid_leaves_hexagon(edges, position, velocity);

                let rotation = inner_rng.random_range(constants::ASTEROID_ROTATION_RANDOM_RANGE);
                let ore = inner_rng.random_range(constants::ASTEROID_ORE_RANGE);
                let ore = richness.of(ore).max(1);
                self.live_asteroids.push(AsteroidSaveData {
                    id: next_id(),
                    manifest_id: *kind,
                    position,
                    velocity,
                    rotation: rotation * std::f32::consts::PI * 1000.0,
                    angular_velocity: rotation,
                    ore_item_id: material,
                    ore_current: ore,
                    ore_max: ore,
                    lifetime: asteroids.now + despawn_after,
                    origin: None,
                });
            }
        }

        self
    }
}

/// Creates a full ring around the star. Every asteroid receives the next id.
pub fn create_random_asteroid_belt(
    area: BeltArea,
    asteroids: &RandomAsteroids,
    mut next_id: impl FnMut() -> PersistentAsteroidId,
) -> AsteroidBeltSaveData {
    let RandomAsteroids { seed, sector, .. } = asteroids;
    let mut position_rng = seed.for_sector(*sector, RandomNumbersFor::AsteroidPositions);
    let mut inner_rng = seed.for_sector(*sector, RandomNumbersFor::AsteroidProperties);

    let kinds = asteroids.amounts.iter();
    let mut kinds: Vec<_> = kinds
        .flat_map(|(kind, amount)| std::iter::repeat_n(*kind, *amount as usize))
        .collect();
    kinds.shuffle(&mut position_rng);

    // The entire asteroid has to be inside of the belt, not just its center
    let max_offset = area.width / 2.0 - SelectableEntity::ASTEROID_RADIUS;
    let angle_between_asteroids = 360.0 / kinds.len() as f32;
    let asteroids = kinds.into_iter().enumerate().map(|(i, kind)| {
        let angle = angle_between_asteroids * (i as f32 + position_rng.random_range(0.0..1.0));
        let radius = area.orbit_radius + position_rng.random_range(-max_offset..=max_offset);
        let material = asteroids.manifest[kind].material;
        let richness = asteroids.settings.ore(material).richness;
        let rotation = inner_rng.random_range(constants::ASTEROID_ROTATION_RANDOM_RANGE);
        let ore = inner_rng.random_range(constants::ASTEROID_ORE_RANGE);
        let ore = richness.of(ore).max(1);
        BeltAsteroidSaveData {
            id: next_id(),
            manifest_id: kind,
            ore_current: ore,
            ore_max: ore,
            local_position: PolarCoordinates::new(radius, angle).to_cartesian(),
            orbit: None,
            rotation: rotation * std::f32::consts::PI * 1000.0,
            angular_velocity: rotation,
        }
    });

    AsteroidBeltSaveData {
        area,
        asteroids: asteroids.collect(),
    }
}

/// Everything that determines what the asteroids in a sector look like, and where they are.
pub struct RandomAsteroids<'a> {
    /// Leads to different random numbers. It doesn't matter if the sector is somewhere else.
    pub sector: Hex,
    pub size: SectorSize,
    pub amounts: &'a [(AsteroidDataId, u32)],
    pub now: SimulationTimestamp,
    pub seed: &'a UniverseSeed,
    pub settings: &'a MapSettings,
    pub map_layout: &'a MapLayout,
    pub manifest: &'a AsteroidManifest,
}

#[cfg(test)]
mod test {
    use super::*;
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
            frequency: 100,
            sprite: PathBuf::new(),
        };
        let manifest = AsteroidManifest::from_iter([(IRON_ASTEROID_ID, asteroid)]);
        let asteroids = SectorAsteroidBuilder::new().add_random_live_asteroids(
            &RandomAsteroids {
                sector: Hex::new(1, -2),
                size: SectorSize::NORMAL,
                amounts: &[(IRON_ASTEROID_ID, 1000)],
                now: SimulationTimestamp::from(0),
                seed: &UniverseSeed::from_seed(42),
                settings: &MapSettings::default(),
                map_layout: &MapLayout::default(),
                manifest: &manifest,
            },
            PersistentAsteroidId::next,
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
            SectorCelestialBuilder::new(
                CelestialKindSaveData::Terrestrial { ores: Vec::new() },
                Vec2::new(100.0, 0.0),
            )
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
