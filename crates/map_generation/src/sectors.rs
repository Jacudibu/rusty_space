use crate::MapGenerator;
use crate::resources::{choose_resources, sorted_ids};
use crate::star_systems::StarSystem;
use bevy::prelude::Vec2;
use common::simulation_time::SimulationTimestamp;
use common::types::local_hex_position::LocalHexPosition;
use common::types::persistent_entity_id::NextPersistentIds;
use common::types::polar_coordinates::PolarCoordinates;
use common::types::universe_seed::RandomNumbersFor;
use game_data::AsteroidDataId;
use hexx::Hex;
use persistence::data::SectorSaveData;
use rand::RngExt;
use rand::rngs::ChaCha8Rng;
use std::ops::RangeInclusive;
use universe_builder::sector_builder::{
    IndividualSectorBuilder, RandomAsteroids, SectorAsteroidBuilder,
};

/// Out of 100 sectors. All others are empty.
const ASTEROID_FIELDS: u32 = 45;
const STAR_SYSTEMS: u32 = 40;

pub(crate) const ASTEROIDS_PER_FIELD: RangeInclusive<usize> = 100..=400;
const ASTEROID_SPEED: RangeInclusive<f32> = 1.0..=2.0;

/// What players find once they get there.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum SectorKind {
    /// There's nothing but space for stations.
    Empty,
    AsteroidField,
    /// The only place for solar panels. Planets orbit around the star in its center.
    StarSystem,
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
    pub amounts: Vec<(AsteroidDataId, usize)>,
    pub average_velocity: Vec2,
}

impl MapGenerator<'_> {
    /// Also works for sectors that don't exist yet.
    pub fn kind_of(&self, sector: Hex) -> SectorKind {
        match self.plan(sector) {
            SectorPlan::Empty => SectorKind::Empty,
            SectorPlan::AsteroidField(_) => SectorKind::AsteroidField,
            SectorPlan::StarSystem(_) => SectorKind::StarSystem,
        }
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

    /// Where a station would fit into this star system without getting in the way of anything else.
    /// Returns None if there isn't any star.
    pub fn free_position_in_star_system(&self, sector: Hex) -> Option<LocalHexPosition> {
        match self.plan(sector) {
            SectorPlan::StarSystem(x) => Some(LocalHexPosition::new(sector, x.free_position)),
            _ => None,
        }
    }

    pub(crate) fn create_builder(
        &self,
        sector: Hex,
        now: SimulationTimestamp,
        ids: &mut NextPersistentIds,
    ) -> IndividualSectorBuilder {
        let mut builder = IndividualSectorBuilder::new(sector);
        match self.plan(sector) {
            SectorPlan::Empty => {}
            SectorPlan::AsteroidField(field) => {
                let asteroids = SectorAsteroidBuilder::new()
                    .with_average_velocity(field.average_velocity)
                    .add_random_live_asteroids(
                        &RandomAsteroids {
                            sector,
                            amounts: &field.amounts,
                            now,
                            seed: &self.seed,
                            map_layout: &self.layout,
                            manifest: &self.asteroids,
                        },
                        || ids.asteroid(),
                    );
                builder.with_asteroids(asteroids);
            }
            SectorPlan::StarSystem(system) => system.add_to(&mut builder, ids),
        }
        builder
    }

    fn plan(&self, sector: Hex) -> SectorPlan {
        let mut rng = (self.seed).for_sector(sector, RandomNumbersFor::SectorFeatures);
        if let Some(plan) = self.plan_starting_area(sector, &mut rng) {
            return plan;
        }

        const FIRST_STAR_SYSTEM: u32 = ASTEROID_FIELDS;
        const FIRST_EMPTY_SECTOR: u32 = ASTEROID_FIELDS + STAR_SYSTEMS;
        match rng.random_range(0..100) {
            0..FIRST_STAR_SYSTEM => {
                let kinds = choose_resources(&mut rng, &sorted_ids(&self.asteroids, |_| true));
                SectorPlan::AsteroidField(AsteroidField::random(&mut rng, &kinds))
            }
            FIRST_STAR_SYSTEM..FIRST_EMPTY_SECTOR => {
                let gases = sorted_ids(&self.items, |x| x.is_gas);
                SectorPlan::StarSystem(StarSystem::random(&mut rng, &gases))
            }
            _ => SectorPlan::Empty,
        }
    }
}

impl AsteroidField {
    /// Most of the asteroids belong to the first kind.
    pub fn random(rng: &mut ChaCha8Rng, kinds: &[AsteroidDataId]) -> Self {
        let total = rng.random_range(ASTEROIDS_PER_FIELD);
        let others = kinds.iter().skip(1).map(|x| (*x, total / 4));
        let mut amounts: Vec<_> = others.collect();
        let remaining = total - amounts.iter().map(|(_, amount)| amount).sum::<usize>();
        amounts.extend(kinds.first().map(|x| (*x, remaining)));
        Self::with_amounts(rng, amounts)
    }

    pub fn with_amounts(rng: &mut ChaCha8Rng, amounts: Vec<(AsteroidDataId, usize)>) -> Self {
        let speed = rng.random_range(ASTEROID_SPEED);
        let direction = rng.random_range(0.0..360.0);
        Self {
            amounts,
            average_velocity: PolarCoordinates::new(speed, direction).to_cartesian(),
        }
    }
}
