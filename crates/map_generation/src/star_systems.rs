use crate::gates::{MIN_ANGLE_BETWEEN_GATES, PlannedGate};
use crate::resources::{choose_from_ranges, choose_resources};
use bevy::prelude::Vec2;
use common::components::SelectableEntity;
use common::types::belt_area::BeltArea;
use common::types::celestial_mass::{CelestialMass, EarthMass, SolarMass};
use common::types::persistent_entity_id::NextPersistentIds;
use common::types::polar_coordinates::PolarCoordinates;
use common::types::sector_size::SectorSize;
use common::types::spectral_class::SpectralClass;
use game_data::{AsteroidDataId, ItemId};
use persistence::data::CelestialKindSaveData;
use rand::RngExt;
use rand::prelude::SliceRandom;
use rand::rngs::ChaCha8Rng;
use std::ops::RangeInclusive;
use universe_builder::celestial_builder::SectorCelestialBuilder;
use universe_builder::sector_builder::IndividualSectorBuilder;

/// Everything in a star system is moving along one of these, starting with the one that's closest to the star. Only the
/// first ones [fit into most sectors](orbits_in).
///
/// There's enough space in between for stations on all of them, no matter where everything else is right now.
pub const ORBITS: [f32; 7] = [130.0, 260.0, 390.0, 520.0, 650.0, 780.0, 910.0];

/// All [ORBITS] in a sector with this size. There are three of them in a normal one, and at least two in any other one.
pub fn orbits_in(size: SectorSize) -> &'static [f32] {
    let amount = ORBITS.partition_point(|x| *x <= size.max_orbit_radius());
    &ORBITS[..amount]
}

const GAS_GIANT_CHANCE: f64 = 0.4;

/// The sun has 100 of these. The lighter a star is, the more of them there are.
const STELLAR_MASSES: [(u32, RangeInclusive<u32>); 3] =
    [(60, 20..=80), (30, 80..=150), (10, 150..=300)];
/// Compared to earth, and with 100,000th of it on top. Some are too light for an atmosphere, others are super-earths.
const PLANET_MASSES: (RangeInclusive<u16>, RangeInclusive<u16>) = (0..=3, 5_000..=60_000);
/// Compared to earth, which goes from Uranus to something a bit heavier than Jupiter.
const GAS_GIANT_MASSES: RangeInclusive<u16> = 15..=400;

/// A star, everything that orbits around it, and the place that's left for the generator.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StarSystem {
    mass: SolarMass,
    planets: Vec<Planet>,
    generator: Vec2,
    /// There's nothing next to it on the same orbit, so that's a good place for a station.
    pub free_position: Vec2,
    pub asteroid_belt: Option<PlannedAsteroidBelt>,
}

/// Has one of the [ORBITS] for itself, so there's nothing else on it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PlannedAsteroidBelt {
    pub area: BeltArea,
    /// How many asteroids there are of every kind.
    pub amounts: Vec<(AsteroidDataId, u32)>,
}

#[derive(Clone, Debug, PartialEq)]
struct Planet {
    position: Vec2,
    mass: EarthMass,
    /// Empty if it isn't a gas giant.
    gases: Vec<ItemId>,
}

impl StarSystem {
    /// The more orbits there are, the more planets are on them.
    pub fn random(
        rng: &mut ChaCha8Rng,
        gases: &[ItemId],
        gates: &[PlannedGate],
        size: SectorSize,
        asteroid_belt: Option<PlannedAsteroidBelt>,
    ) -> Self {
        let max_amount = orbits_in(size).len() - asteroid_belt.iter().len();
        let min_amount = max_amount.saturating_sub(2).max(1);
        let amount = rng.random_range(min_amount as u32..=max_amount as u32);
        Self::with_planets(rng, gases, gates, size, amount as usize, asteroid_belt)
    }

    /// There's always a gas giant with all of these gases, and another planet, but never an asteroid belt.
    pub fn for_start(
        rng: &mut ChaCha8Rng,
        gases: &[ItemId],
        gates: &[PlannedGate],
        size: SectorSize,
    ) -> Self {
        let mut result = Self::with_planets(rng, gases, gates, size, 2, None);
        if let Some(planet) = result.planets.first_mut() {
            *planet = Planet::random_gas_giant(rng, planet.position, gases.to_vec());
        }
        result
    }

    fn with_planets(
        rng: &mut ChaCha8Rng,
        gases: &[ItemId],
        gates: &[PlannedGate],
        size: SectorSize,
        amount: usize,
        asteroid_belt: Option<PlannedAsteroidBelt>,
    ) -> Self {
        let mass = random_star_mass(rng);
        let (free_position, positions) = {
            let belt = asteroid_belt.as_ref().map(|x| x.area.orbit_radius);
            let orbits = orbits_in(size).iter().copied();
            let orbits: Vec<_> = orbits.filter(|x| Some(*x) != belt).collect();
            choose_positions(rng, gates, &orbits)
        };
        let mut positions = positions.into_iter();
        let generator = positions.next().expect("Every star has an orbit");
        let planets = positions
            .take(amount)
            .map(|position| {
                let is_gas_giant = rng.random_bool(GAS_GIANT_CHANCE);
                if is_gas_giant && !gases.is_empty() {
                    let gases = choose_resources(rng, gases.to_vec(), |_| 1);
                    Planet::random_gas_giant(rng, position, gases)
                } else {
                    Planet::random_terrestrial(rng, position)
                }
            })
            .collect();

        Self {
            mass,
            planets,
            generator,
            free_position,
            asteroid_belt,
        }
    }

    pub fn class_of_star(&self) -> SpectralClass {
        SpectralClass::new(CelestialMass::SolarMass(self.mass))
    }

    pub fn gases(&self) -> impl Iterator<Item = ItemId> {
        self.planets.iter().flat_map(|x| x.gases.iter().copied())
    }

    /// Everything that's big enough to be in the way of a station.
    pub fn obstacles(&self) -> impl Iterator<Item = (Vec2, SelectableEntity)> {
        let planets = self.planets.iter();
        [
            (Vec2::ZERO, SelectableEntity::Star),
            (self.generator, SelectableEntity::Generator),
        ]
        .into_iter()
        .chain(planets.map(|x| (x.position, SelectableEntity::Celestial)))
    }

    pub fn add_to(self, builder: &mut IndividualSectorBuilder, ids: &mut NextPersistentIds) {
        let star = SectorCelestialBuilder::with_id(
            ids.celestial(),
            CelestialKindSaveData::Star,
            Vec2::ZERO,
        );
        builder
            .with_celestial(star.with_mass(CelestialMass::SolarMass(self.mass)))
            .with_generator_at(self.generator);

        for planet in self.planets {
            let kind = if planet.gases.is_empty() {
                CelestialKindSaveData::Terrestrial
            } else {
                CelestialKindSaveData::GasGiant {
                    resources: planet.gases,
                }
            };
            let celestial = SectorCelestialBuilder::with_id(ids.celestial(), kind, planet.position);
            builder.with_celestial(celestial.with_mass(CelestialMass::EarthMass(planet.mass)));
        }
    }
}

impl Planet {
    fn random_gas_giant(rng: &mut ChaCha8Rng, position: Vec2, gases: Vec<ItemId>) -> Self {
        Self {
            position,
            mass: EarthMass::from_earth_mass(rng.random_range(GAS_GIANT_MASSES), 0),
            gases,
        }
    }

    fn random_terrestrial(rng: &mut ChaCha8Rng, position: Vec2) -> Self {
        Self {
            position,
            mass: EarthMass::from_earth_mass(
                rng.random_range(PLANET_MASSES.0),
                rng.random_range(PLANET_MASSES.1),
            ),
            gases: Vec::new(),
        }
    }
}

fn random_star_mass(rng: &mut ChaCha8Rng) -> SolarMass {
    let mass = choose_from_ranges(rng, &STELLAR_MASSES);
    SolarMass::from_solar_mass(mass / 100, (mass % 100) as u8)
}

/// Returns one that has to stay free, and the ones for everything else in random order.
///
/// All of these either stay as far away from each other as they are now, or they are on different orbits.
fn choose_positions(
    rng: &mut ChaCha8Rng,
    gates: &[PlannedGate],
    orbits: &[f32],
) -> (Vec2, Vec<Vec2>) {
    let mut free_position = Vec2::ZERO;
    let mut positions = Vec::new();
    for (i, orbit) in orbits.iter().enumerate() {
        let position_at = |angle| PolarCoordinates::new(*orbit, angle).to_cartesian();
        if i + 1 == orbits.len() {
            positions.push(position_at(choose_angle_between(gates, rng)));
        } else {
            let angle = rng.random_range(0.0..360.0);
            positions.extend([angle, angle + 180.0].map(position_at));
            free_position = position_at(angle + 90.0);
        }
    }
    positions.shuffle(rng);
    (free_position, positions)
}

/// Gates are using the last orbit as well. This is somewhere in between two of them, with enough space on both sides.
fn choose_angle_between(gates: &[PlannedGate], rng: &mut ChaCha8Rng) -> f32 {
    let mut angles: Vec<_> = (gates.iter())
        .map(|x| PolarCoordinates::from_cartesian(&x.position.local_position).angle)
        .collect();
    angles.sort_by(f32::total_cmp);
    let Some(first) = angles.first() else {
        return rng.random_range(0.0..360.0);
    };
    angles.push(first + 360.0);

    let gaps = angles.array_windows().map(|[from, to]| (*from, to - from));
    let mut gaps: Vec<_> = gaps.collect();
    gaps.sort_by(|(_, a), (_, b)| b.total_cmp(a));
    let is_large_enough = |(_, size): &&(f32, f32)| *size >= 2.0 * MIN_ANGLE_BETWEEN_GATES;
    let large_gaps = gaps.iter().take_while(is_large_enough).count();
    // There might be so many gates that none of them are, but the largest one still has more space than required
    let (start, size) = gaps[rng.random_range(0..large_gaps.max(1))];
    let remaining_space = (size - 2.0 * MIN_ANGLE_BETWEEN_GATES).max(0.0);
    let from_center = (rng.random_range(0.0..=1.0) - 0.5) * remaining_space;
    start + size / 2.0 + from_center
}
