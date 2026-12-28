use crate::MapGenerator;
use crate::clusters::ALL_ARE_SMALLER;
use crate::resources::{choose_index, choose_resources, sorted_ids};
use crate::star_systems::StarSystem;
use bevy::prelude::Vec2;
use common::simulation_time::SimulationTimestamp;
use common::types::persistent_entity_id::NextPersistentIds;
use common::types::polar_coordinates::PolarCoordinates;
use common::types::sector_size::SectorSize;
use common::types::spectral_class::SpectralClass;
use common::types::universe_seed::RandomNumbersFor;
use game_data::{AsteroidDataId, ItemId};
use hexx::Hex;
use persistence::data::SectorSaveData;
use rand::RngExt;
use rand::rngs::ChaCha8Rng;
use std::ops::RangeInclusive;
use universe_builder::sector_builder::{
    IndividualSectorBuilder, RandomAsteroids, SectorAsteroidBuilder,
};

/// Before the [density](common::types::map_settings::OreSettings::density) and the size of the sector are taken into account.
pub(crate) const ASTEROIDS_PER_FIELD: RangeInclusive<u32> = 100..=400;
const ASTEROID_SPEED: RangeInclusive<f32> = 1.0..=2.0;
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
    /// How many there are of every kind.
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
        let kind_at_start = self.starting_area.kind_of(sector);
        kind_at_start.unwrap_or_else(|| self.choose_kind(sector, &mut self.random_features(sector)))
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
        let mut builder = IndividualSectorBuilder::new(sector);
        builder.with_position(self.position_of(sector));
        builder.with_size(size);
        match self.plan(sector) {
            SectorPlan::Empty => {}
            SectorPlan::AsteroidField(field) => {
                let asteroids = SectorAsteroidBuilder::new()
                    .with_average_velocity(field.average_velocity)
                    .add_random_live_asteroids(
                        &RandomAsteroids {
                            sector,
                            size,
                            amounts: &field.amounts,
                            now,
                            seed: &self.seed,
                            settings: self.settings,
                            map_layout: self.layout,
                            manifest: self.asteroids,
                        },
                        || ids.asteroid(),
                    );
                builder.with_asteroids(asteroids);
            }
            SectorPlan::StarSystem(system) => system.add_to(&mut builder, ids),
        }
        builder
    }

    pub(crate) fn plan(&self, sector: Hex) -> SectorPlan {
        let mut rng = self.random_features(sector);
        if let Some(plan) = self.plan_starting_area(sector, &mut rng) {
            return plan;
        }

        match self.choose_kind(sector, &mut rng) {
            SectorKind::Empty => SectorPlan::Empty,
            SectorKind::AsteroidField => {
                SectorPlan::AsteroidField(self.create_random_field(&mut rng, self.size_of(sector)))
            }
            SectorKind::StarSystem => {
                let gases = sorted_ids(self.items, |x| x.is_gas);
                let gates = self.gates_of(sector);
                SectorPlan::StarSystem(StarSystem::random(
                    &mut rng,
                    &gases,
                    &gates,
                    self.size_of(sector),
                ))
            }
        }
    }

    fn random_features(&self, sector: Hex) -> ChaCha8Rng {
        (self.seed).for_sector(sector, RandomNumbersFor::SectorFeatures)
    }

    /// Large sectors have enough space for lots of planets, so that's where most of the stars are. Small ones are more likely
    /// to be an asteroid field instead.
    ///
    /// That only decides who gets what. There are always as many of each kind on the entire map as players have asked for.
    fn choose_kind(&self, sector: Hex, rng: &mut ChaCha8Rng) -> SectorKind {
        const SCALE: i64 = 100 * ALL_ARE_SMALLER as i64;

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

    /// Most of the asteroids belong to the first kind.
    fn create_random_field(&self, rng: &mut ChaCha8Rng, size: SectorSize) -> AsteroidField {
        let all = sorted_ids(self.asteroids, |_| true);
        let kinds = choose_resources(rng, all, |id| {
            let asteroid = &self.asteroids[id];
            let frequency = self.settings.ore(asteroid.material).frequency.0;
            u64::from(frequency) * u64::from(asteroid.frequency)
        });

        let total = rng.random_range(ASTEROIDS_PER_FIELD);
        let others = kinds.iter().skip(1).map(|x| (*x, total / 4));
        let mut amounts: Vec<_> = others.collect();
        let remaining = total - amounts.iter().map(|(_, amount)| amount).sum::<u32>();
        amounts.extend(kinds.first().map(|x| (*x, remaining)));
        self.create_field(rng, amounts, size)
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
