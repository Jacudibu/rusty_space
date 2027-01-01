use crate::MapGenerator;
use crate::clusters::ALL_ARE_SMALLER;
use crate::resources::{choose_index, choose_kinds_of_asteroids, share_between, sorted_ids};
use crate::star_systems::{PlannedAsteroidBelt, StarSystem, choose_belt_area};
use bevy::prelude::Vec2;
use common::simulation_time::SimulationTimestamp;
use common::types::persistent_entity_id::NextPersistentIds;
use common::types::polar_coordinates::PolarCoordinates;
use common::types::sector_size::SectorSize;
use common::types::spectral_class::SpectralClass;
use common::types::universe_seed::RandomNumbersFor;
use game_data::{AsteroidDataId, COBALT_ASTEROID_ID, ItemId};
use hexx::Hex;
use persistence::data::SectorSaveData;
use rand::RngExt;
use rand::rngs::ChaCha8Rng;
use std::ops::RangeInclusive;
use universe_builder::sector_builder::{
    IndividualSectorBuilder, RandomAsteroids, SectorAsteroidBuilder, create_random_asteroid_belt,
};

/// Before the [density](common::types::map_settings::OreSettings::density) and the size of the sector are taken into account.
const ASTEROIDS_PER_FIELD: RangeInclusive<u32> = 100..=400;
const ASTEROID_SPEED: RangeInclusive<f32> = 1.0..=2.0;
/// How wide a belt is, compared to its distance to the star. The main belt between Mars and Jupiter has about 0.4, and the
/// Kuiper belt a bit less.
const RELATIVE_BELT_WIDTH: RangeInclusive<f32> = 0.2..=0.55;
/// How large the area is that belongs to a single asteroid of a belt, before the
/// [density](common::types::map_settings::OreSettings::density) is taken into account. So wide belts have a lot more of them.
const SPACE_PER_ASTEROID_IN_BELT: RangeInclusive<f32> = 600.0..=1200.0;
/// How much the size of a sector matters for what's inside, in percent. It doesn't make a difference with 0. If asteroid fields
/// and star systems are equally common, 100 would mean that there's never a field in the largest sectors, and never a star in
/// the smallest ones.
const INFLUENCE_OF_SIZE: i64 = 75;

/// What players find once they get there.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum SectorKind {
    /// There's nothing but space for stations.
    Empty,
    AsteroidField,
    /// The only place for solar panels. Planets orbit around the star in its center.
    StarSystem,
}

/// The interesting parts of a sector, for those who don't need all of it.
#[derive(Clone, Debug, PartialEq)]
pub struct SectorSummary {
    pub kind: SectorKind,
    pub size: SectorSize,
    /// How many there are of every kind, starting with the most common one. If this is a star system, all of them are part of its asteroid belt.
    pub asteroids: Vec<(AsteroidDataId, u32)>,
    /// What the gas giants are made of. Might contain the same one more than once.
    pub gases: Vec<ItemId>,
    /// None if there isn't any star.
    pub star: Option<SpectralClass>,
}

/// Everything that makes a sector different from all the other ones, except for its gates.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum SectorPlan {
    Empty,
    AsteroidField(AsteroidField),
    StarSystem(StarSystem),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AsteroidField {
    pub amounts: Vec<(AsteroidDataId, u32)>,
    pub average_velocity: Vec2,
}

impl MapGenerator<'_> {
    /// Also works for sectors that don't exist yet.
    pub fn kind_of(&self, sector: Hex) -> SectorKind {
        self.choose_kind(sector, &mut self.random_features(sector))
    }

    /// Also works for sectors that don't exist yet.
    pub fn summary_of(&self, sector: Hex) -> SectorSummary {
        let mut result = SectorSummary {
            kind: SectorKind::Empty,
            size: self.size_of(sector),
            asteroids: Vec::new(),
            gases: Vec::new(),
            star: None,
        };
        match self.plan(sector) {
            SectorPlan::Empty => {}
            SectorPlan::AsteroidField(field) => {
                result.kind = SectorKind::AsteroidField;
                result.asteroids = field.amounts;
            }
            SectorPlan::StarSystem(system) => {
                result.kind = SectorKind::StarSystem;
                if let Some(belt) = &system.asteroid_belt {
                    result.asteroids = belt.amounts.clone();
                }
                result.gases = system.gases().collect();
                result.star = Some(system.class_of_star());
            }
        }
        result
    }

    /// Creates everything inside of a sector, except for its [gates](Self::gates_of).
    ///
    /// The sector is neutral, and its generator is dormant.
    pub fn create_sector(
        &self,
        sector: Hex,
        now: SimulationTimestamp,
        ids: &mut NextPersistentIds,
    ) -> SectorSaveData {
        self.create_builder(sector, now, ids).build()
    }

    pub(crate) fn create_builder(
        &self,
        sector: Hex,
        now: SimulationTimestamp,
        ids: &mut NextPersistentIds,
    ) -> IndividualSectorBuilder {
        let size = self.size_of(sector);
        let asteroids_with = |amounts| RandomAsteroids {
            sector,
            size,
            amounts,
            now,
            seed: &self.seed,
            settings: self.settings,
            map_layout: self.layout,
            manifest: self.asteroids,
        };
        let mut builder = IndividualSectorBuilder::new(sector);
        builder.with_name(self.name_of(sector));
        builder.with_position(self.position_of(sector));
        builder.with_size(size);
        match self.plan(sector) {
            SectorPlan::Empty => {}
            SectorPlan::AsteroidField(field) => {
                let asteroids = SectorAsteroidBuilder::new()
                    .with_average_velocity(field.average_velocity)
                    .add_random_live_asteroids(&asteroids_with(&field.amounts), || ids.asteroid());
                builder.with_asteroids(asteroids);
            }
            SectorPlan::StarSystem(mut system) => {
                let belt = system.asteroid_belt.take();
                system.add_to(&mut builder, ids);
                if let Some(belt) = belt {
                    let asteroids = asteroids_with(&belt.amounts);
                    builder.with_asteroid_belt(create_random_asteroid_belt(
                        belt.area,
                        &asteroids,
                        || ids.asteroid(),
                    ));
                }
            }
        }
        builder
    }

    pub(crate) fn plan(&self, sector: Hex) -> SectorPlan {
        let mut result = self.plan_without_ores(sector);
        if let SectorPlan::StarSystem(system) = &mut result {
            let mut rng = (self.seed).for_sector(sector, RandomNumbersFor::PlanetOres);
            system.add_ores(&mut rng, self.planet_climates);
        }
        result
    }

    pub(crate) fn plan_without_ores(&self, sector: Hex) -> SectorPlan {
        let mut rng = self.random_features(sector);
        if sector == self.starting_area().home {
            return SectorPlan::StarSystem(self.plan_home(&mut rng));
        }

        if self.clusters.sector_behind_first_gates() == Some(sector) {
            let field =
                self.create_random_field(&mut rng, vec![COBALT_ASTEROID_ID], self.size_of(sector));
            return SectorPlan::AsteroidField(field);
        }

        match self.choose_kind(sector, &mut rng) {
            SectorKind::Empty => SectorPlan::Empty,
            SectorKind::AsteroidField => SectorPlan::AsteroidField(self.create_random_field(
                &mut rng,
                Vec::new(),
                self.size_of(sector),
            )),
            SectorKind::StarSystem => {
                let gases = sorted_ids(self.items, |x| x.is_gas).into_iter();
                let gases: Vec<_> = gases.map(|x| (x, self.items[x].gas_frequency)).collect();
                SectorPlan::StarSystem(StarSystem::random(
                    &mut rng,
                    &gases,
                    self.size_of(sector),
                    self.plan_asteroid_belt(sector),
                ))
            }
        }
    }

    fn random_features(&self, sector: Hex) -> ChaCha8Rng {
        (self.seed).for_sector(sector, RandomNumbersFor::SectorFeatures)
    }

    /// Large sectors have enough space for lots of planets, so the largest one of every cluster always has a star. If players
    /// have asked for more of them, that's also where most of the others are. Small ones are more likely to be an asteroid
    /// field instead.
    ///
    /// That only decides who gets what. Except for the first star of every cluster, there are always as many of each kind on
    /// the entire map as players have asked for.
    fn choose_kind(&self, sector: Hex, rng: &mut ChaCha8Rng) -> SectorKind {
        const SCALE: i64 = 100 * ALL_ARE_SMALLER as i64;

        if self.clusters.is_largest_in_cluster(sector) {
            return SectorKind::StarSystem;
        }
        if self.clusters.sector_behind_first_gates() == Some(sector) {
            return SectorKind::AsteroidField;
        }
        let shares = &self.settings.sectors;
        let [empty, asteroid_fields, star_systems] =
            [shares.empty, shares.asteroid_fields, shares.star_systems].map(i64::from);
        // Whatever one of them gets is taken away from the other one, so it can't be more than what's there of both
        let compared_size = i64::from(self.clusters.compare_size(sector));
        let shift = asteroid_fields.min(star_systems) * INFLUENCE_OF_SIZE * compared_size;
        let weights = [
            empty * SCALE,
            asteroid_fields * SCALE - shift,
            star_systems * SCALE + shift,
        ];

        // If nobody wants any of them, all sectors are empty
        match choose_index(rng, &weights.map(i64::unsigned_abs)) {
            Some(1) => SectorKind::AsteroidField,
            Some(2) => SectorKind::StarSystem,
            _ => SectorKind::Empty,
        }
    }

    /// There has to be another orbit for planets and stations on both sides, so there's no space for a belt in the smallest
    /// sectors, and only for a narrow one in those with a normal size.
    ///
    /// Has its own random numbers, so everything else stays the same in systems without a belt.
    fn plan_asteroid_belt(&self, sector: Hex) -> Option<PlannedAsteroidBelt> {
        let mut rng = (self.seed).for_sector(sector, RandomNumbersFor::AsteroidBelts);
        // Always takes the same amount of random numbers, so the frequency never changes what a belt looks like
        if rng.random::<f64>() < self.settings.belt_frequency.chance() {
            self.create_asteroid_belt(sector, Vec::new(), &mut rng)
        } else {
            None
        }
    }

    /// Returns None if there isn't enough space, but there is in all sectors with a normal size.
    pub(crate) fn create_asteroid_belt(
        &self,
        sector: Hex,
        guaranteed: Vec<AsteroidDataId>,
        rng: &mut ChaCha8Rng,
    ) -> Option<PlannedAsteroidBelt> {
        let area = choose_belt_area(rng, RELATIVE_BELT_WIDTH, self.size_of(sector))?;
        let surface = std::f32::consts::TAU * area.orbit_radius * area.width;
        let total = (surface / rng.random_range(SPACE_PER_ASTEROID_IN_BELT)) as u32;
        let mut amounts = self.choose_asteroids(rng, guaranteed, total);
        for (id, amount) in &mut amounts {
            *amount = self.settings.ore(self.ore_of(*id)).density.of(*amount);
        }
        amounts.retain(|(_, amount)| *amount > 0);
        (!amounts.is_empty()).then_some(PlannedAsteroidBelt { area, amounts })
    }

    fn create_random_field(
        &self,
        rng: &mut ChaCha8Rng,
        guaranteed: Vec<AsteroidDataId>,
        size: SectorSize,
    ) -> AsteroidField {
        let total = rng.random_range(ASTEROIDS_PER_FIELD);
        let amounts = self.choose_asteroids(rng, guaranteed, total);
        self.create_field(rng, amounts, size)
    }

    /// Starts with the one there's most of, which is always the first guaranteed one if there is any.
    pub(crate) fn choose_asteroids(
        &self,
        rng: &mut ChaCha8Rng,
        guaranteed: Vec<AsteroidDataId>,
        total: u32,
    ) -> Vec<(AsteroidDataId, u32)> {
        let others = sorted_ids(self.asteroids, |_| true).into_iter();
        let others = others.filter(|x| !guaranteed.contains(x)).collect();
        let kinds = choose_kinds_of_asteroids(rng, guaranteed, others, |id| {
            let asteroid = &self.asteroids[id];
            let frequency = self.settings.ore(asteroid.material).frequency.0;
            u64::from(frequency) * u64::from(asteroid.frequency)
        });
        share_between(rng, &kinds, total)
    }

    /// The amounts are what there would be in a sector with a normal size and density.
    pub(crate) fn create_field(
        &self,
        rng: &mut ChaCha8Rng,
        mut amounts: Vec<(AsteroidDataId, u32)>,
        size: SectorSize,
    ) -> AsteroidField {
        for (id, amount) in &mut amounts {
            let density = self.settings.ore(self.ore_of(*id)).density;
            *amount = density.of(size.of_area(*amount));
        }
        let speed = rng.random_range(ASTEROID_SPEED);
        let direction = rng.random_range(0.0..360.0);
        AsteroidField {
            amounts,
            average_velocity: PolarCoordinates::new(speed, direction).to_cartesian(),
        }
    }

    fn ore_of(&self, asteroid: AsteroidDataId) -> ItemId {
        self.asteroids[asteroid].material
    }
}
