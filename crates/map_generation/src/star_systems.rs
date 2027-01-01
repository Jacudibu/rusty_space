use crate::names::name_of_planet;
use crate::resources::{add_resources, choose_from_ranges, choose_resources};
use bevy::math::ops;
use bevy::prelude::Vec2;
use common::components::{Climate, EARTH_DISTANCE, NearbyStar, SelectableEntity};
use common::constants::{ASTEROID_BELT_WIDTHS, MINIMUM_DISTANCE_BETWEEN_STATIONS};
use common::types::belt_area::BeltArea;
use common::types::celestial_mass::{CelestialMass, EarthMass, SolarMass};
use common::types::persistent_entity_id::NextPersistentIds;
use common::types::polar_coordinates::PolarCoordinates;
use common::types::sector_size::SectorSize;
use common::types::spectral_class::SpectralClass;
use game_data::{AsteroidDataId, ItemId, PlanetClimateManifest};
use persistence::data::CelestialKindSaveData;
use rand::RngExt;
use rand::prelude::{IteratorRandom, SliceRandom};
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

/// How far everything else has to be away from the edges of an asteroid belt. That's enough space for stations, and a tiny
/// bit more, so that it doesn't depend on rounding.
const DISTANCE_TO_BELT: f32 = MINIMUM_DISTANCE_BETWEEN_STATIONS + 2.0;

/// How much space there has to be between everything on the same orbit. Stations are as large as
/// planets, gates and the generator. It's a tiny bit more than required, so that it doesn't depend on rounding.
const SPACE_ON_ORBIT: f32 =
    MINIMUM_DISTANCE_BETWEEN_STATIONS + SelectableEntity::Station.radius() + 2.0;

/// All orbits in a sector with this size and an asteroid belt. That's everywhere the belt leaves enough space, which always
/// includes the innermost and the outermost one.
fn orbits_around(belt: BeltArea, size: SectorSize) -> Vec<f32> {
    let [inner_border, outer_border] = belt.borders();
    let is_inside = |x: &f32| *x <= inner_border - DISTANCE_TO_BELT;
    let is_outside = |x: &f32| *x >= outer_border + DISTANCE_TO_BELT;
    let orbits = orbits_in(size).iter().copied();
    orbits.filter(|x| is_inside(x) || is_outside(x)).collect()
}

/// Somewhere in between the innermost and the outermost orbit, with enough space on both sides. The width is a share of the
/// distance to the star, but there might not be enough space for that. Returns None if there isn't any space at all.
pub(crate) fn choose_belt_area(
    rng: &mut ChaCha8Rng,
    relative_width: RangeInclusive<f32>,
    size: SectorSize,
) -> Option<BeltArea> {
    let orbits = orbits_in(size);
    let (innermost, outermost) = (*orbits.first()?, *orbits.last()?);
    let max_width = outermost - innermost - 2.0 * DISTANCE_TO_BELT;
    let max_width = max_width.min(*ASTEROID_BELT_WIDTHS.end());
    let min_width = *ASTEROID_BELT_WIDTHS.start();
    if max_width < min_width {
        return None;
    }

    let desired_radius = rng.random_range(innermost..=outermost);
    let width = desired_radius * rng.random_range(relative_width);
    let width = width.max(min_width).min(max_width);

    // It replaces as few orbits as possible, so it has to be right in between two of the remaining ones
    let gaps = orbits.iter().flat_map(|inner| {
        let outer = orbits.iter().find(|outer| {
            let space = *outer - inner - 2.0 * DISTANCE_TO_BELT;
            space >= width
        });
        outer.map(|outer| (*inner, *outer))
    });
    let distance_to = |(inner, outer): &(f32, f32)| ((inner + outer) / 2.0 - desired_radius).abs();
    let (inner, outer) = gaps.min_by(|a, b| distance_to(a).total_cmp(&distance_to(b)))?;
    let remaining_space = outer - inner - 2.0 * DISTANCE_TO_BELT - width;
    let offset = rng.random_range(-0.5..=0.5) * remaining_space;
    Some(BeltArea {
        orbit_radius: (inner + outer) / 2.0 + offset,
        width,
    })
}

const GAS_GIANT_CHANCE: f64 = 0.4;

/// The sun has 100 of these. The lighter a star is, the more of them there are.
const STELLAR_MASSES: [(u32, RangeInclusive<u32>); 3] =
    [(60, 20..=80), (30, 80..=150), (10, 150..=300)];
/// How much brighter the first star may be than it has to be, in percent. The first solar panels should work as well as
/// anyone would expect.
const STARTING_BRIGHTNESS: RangeInclusive<u32> = 100..=130;
/// The planet players start on is about as heavy as earth, so there's always an atmosphere. Same units as [PLANET_MASSES].
const HOME_PLANET_MASSES: (RangeInclusive<u16>, RangeInclusive<u16>) = (1..=1, 0..=60_000);
/// Compared to earth, and with 100,000th of it on top. Some are too light for an atmosphere, others are super-earths.
const PLANET_MASSES: (RangeInclusive<u16>, RangeInclusive<u16>) = (0..=3, 5_000..=60_000);
/// Compared to earth, which goes from Uranus to something a bit heavier than Jupiter.
const GAS_GIANT_MASSES: RangeInclusive<u16> = 15..=400;

/// A star, everything that orbits around it, and the place that's left for the generator. Doesn't know anything about the
/// gates, those use the [space that's left](Self::places_for_gates).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StarSystem {
    mass: SolarMass,
    planets: Vec<Planet>,
    generator: Vec2,
    /// Gets about as much sunlight as earth, and there's nothing next to it on the same orbit. So that's a good place for a
    /// station.
    pub free_position: Vec2,
    pub asteroid_belt: Option<PlannedAsteroidBelt>,
    /// Everything except for the belt is on one of these, starting with the one that's closest to the star.
    pub orbits: Vec<f32>,
}

/// A ring with [enough space](choose_belt_area) on both sides.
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
    /// Empty if it is one.
    ores: Vec<ItemId>,
}

/// All of them if there isn't any belt.
fn orbits_next_to(asteroid_belt: Option<&PlannedAsteroidBelt>, size: SectorSize) -> Vec<f32> {
    match asteroid_belt {
        Some(belt) => orbits_around(belt.area, size),
        None => orbits_in(size).to_vec(),
    }
}

impl StarSystem {
    /// The more orbits there are, the more planets are on them.
    /// Gases with a higher number show up more often than the others.
    pub fn random(
        rng: &mut ChaCha8Rng,
        gases: &[(ItemId, u32)],
        size: SectorSize,
        asteroid_belt: Option<PlannedAsteroidBelt>,
    ) -> Self {
        let orbits = orbits_next_to(asteroid_belt.as_ref(), size);
        let max_amount = orbits.len();
        let min_amount = max_amount.saturating_sub(2).max(1);
        let amount = rng.random_range(min_amount as u32..=max_amount as u32);
        Self::with_planets(rng, gases, orbits, amount as usize, asteroid_belt)
    }

    /// There's always a gas giant with all of these gases, and a planet with oceans and these ores. The generator is on the
    /// same orbit as that planet, but on the other side of the star. In between, there's space for a station.
    ///
    /// There isn't always an orbit that's as far away from the star as earth. So the star is as bright as it has to be to get
    /// the same amount of sunlight on that orbit.
    pub fn for_start(
        rng: &mut ChaCha8Rng,
        gases: &[ItemId],
        ores: &[ItemId],
        size: SectorSize,
        asteroid_belt: Option<PlannedAsteroidBelt>,
    ) -> Self {
        let orbits = orbits_next_to(asteroid_belt.as_ref(), size);
        let home_orbit = most_similar_to_earth(&orbits);
        let angle: f32 = rng.random_range(0.0..360.0);
        let on_home_orbit =
            |offset: f32| PolarCoordinates::new(home_orbit, angle + offset).to_cartesian();
        let home_planet = Planet {
            position: on_home_orbit(0.0),
            mass: EarthMass::from_earth_mass(
                rng.random_range(HOME_PLANET_MASSES.0),
                rng.random_range(HOME_PLANET_MASSES.1),
            ),
            gases: Vec::new(),
            ores: ores.to_vec(),
        };
        let other_orbits = orbits.iter().filter(|x| **x != home_orbit);
        let gas_giant_orbit = *other_orbits
            .choose(rng)
            .expect("There's always enough space for a second orbit");
        let gas_giant_angle = rng.random_range(0.0..360.0);
        let gas_giant_position = PolarCoordinates::new(gas_giant_orbit, gas_giant_angle);
        let gas_giant =
            Planet::random_gas_giant(rng, gas_giant_position.to_cartesian(), gases.to_vec());

        Self {
            mass: star_for_orbit(home_orbit, rng.random_range(STARTING_BRIGHTNESS)),
            planets: vec![home_planet, gas_giant],
            generator: on_home_orbit(180.0),
            free_position: on_home_orbit(90.0),
            asteroid_belt,
            orbits,
        }
    }

    fn with_planets(
        rng: &mut ChaCha8Rng,
        gases: &[(ItemId, u32)],
        orbits: Vec<f32>,
        amount: usize,
        asteroid_belt: Option<PlannedAsteroidBelt>,
    ) -> Self {
        let mass = random_star_mass(rng);
        let (free_position, positions) = choose_positions(rng, &orbits);
        let mut positions = positions.into_iter();
        let generator = positions.next().expect("Every star has an orbit");
        let planets = positions
            .take(amount)
            .map(|position| {
                let is_gas_giant = rng.random_bool(GAS_GIANT_CHANCE);
                if is_gas_giant && !gases.is_empty() {
                    let gases = choose_resources(rng, gases.to_vec(), |x| u64::from(x.1));
                    let gases = gases.into_iter().map(|x| x.0).collect();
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
            orbits,
        }
    }

    /// Which ones there are depends on how warm it is. Planets that already have some of them stay as they are.
    pub fn add_ores(&mut self, rng: &mut ChaCha8Rng, climates: &PlanetClimateManifest) {
        let mass = CelestialMass::SolarMass(self.mass);
        let planets = self.planets.iter_mut();
        for planet in planets.filter(|x| x.gases.is_empty() && x.ores.is_empty()) {
            let distance = planet.position.length();
            let climate = Climate::new(Some(NearbyStar { mass, distance }));
            let climate = &climates[climate.id()];
            let guaranteed = climate.guaranteed_ores.clone();
            planet.ores = add_resources(rng, guaranteed, climate.possible_ores.clone(), |_| 1);
        }
    }

    pub fn class_of_star(&self) -> SpectralClass {
        SpectralClass::new(CelestialMass::SolarMass(self.mass))
    }

    pub fn gases(&self) -> impl Iterator<Item = ItemId> {
        self.planets.iter().flat_map(|x| x.gases.iter().copied())
    }

    /// Every gate gets a random orbit, no matter which one, and is as close as possible to the angle it's supposed to have.
    ///
    /// They keep the usual distance to each other and to everything else.
    pub fn places_for_gates(
        &self,
        angles: impl Iterator<Item = f32>,
        rng: &mut ChaCha8Rng,
    ) -> Vec<PolarCoordinates> {
        let obstacles = self.obstacles().map(|(position, _)| position);
        let obstacles = obstacles.chain([self.free_position]);
        let obstacles = obstacles.map(|x| PolarCoordinates::from_cartesian(&x));
        let obstacles: Vec<_> = obstacles.collect();
        let orbits = self.orbits.iter().map(|radius| Orbit {
            radius: *radius,
            taken: (obstacles.iter())
                .filter(|x| (x.radial_distance - radius).abs() < 1.0)
                .map(|x| x.angle)
                .collect(),
        });
        let mut orbits: Vec<_> = orbits.collect();

        let places = angles.map(|angle| {
            let candidates = orbits.iter().enumerate();
            let candidates =
                candidates.filter_map(|(i, x)| Some((i, x.closest_free_angle(angle)?)));
            let (index, angle) = candidates.choose(rng).unwrap_or_else(|| {
                // That's more than anyone would expect, but the gate has to be somewhere
                let outermost = orbits.len() - 1;
                (outermost, orbits[outermost].angle_with_most_space())
            });
            let orbit = &mut orbits[index];
            orbit.taken.push(angle);
            PolarCoordinates::new(orbit.radius, angle)
        });
        places.collect()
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

    /// Named after the sector, which needs to have its name already.
    pub fn add_to(mut self, builder: &mut IndividualSectorBuilder, ids: &mut NextPersistentIds) {
        let sector_name = builder.name.clone();
        let star = SectorCelestialBuilder::with_id(
            ids.celestial(),
            CelestialKindSaveData::Star,
            Vec2::ZERO,
        );
        builder
            .with_celestial(
                star.with_name(&sector_name)
                    .with_mass(CelestialMass::SolarMass(self.mass)),
            )
            .with_generator_at(self.generator);

        let distance = |x: &Planet| x.position.length();
        (self.planets).sort_by(|a, b| distance(a).total_cmp(&distance(b)));
        for (index, planet) in self.planets.into_iter().enumerate() {
            let kind = if planet.gases.is_empty() {
                CelestialKindSaveData::Terrestrial { ores: planet.ores }
            } else {
                CelestialKindSaveData::GasGiant {
                    resources: planet.gases,
                }
            };
            let celestial = SectorCelestialBuilder::with_id(ids.celestial(), kind, planet.position);
            builder.with_celestial(
                celestial
                    .with_name(name_of_planet(&sector_name, index + 1))
                    .with_mass(CelestialMass::EarthMass(planet.mass)),
            );
        }
    }
}

impl Planet {
    fn random_gas_giant(rng: &mut ChaCha8Rng, position: Vec2, gases: Vec<ItemId>) -> Self {
        Self {
            position,
            mass: EarthMass::from_earth_mass(rng.random_range(GAS_GIANT_MASSES), 0),
            gases,
            ores: Vec::new(),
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
            ores: Vec::new(),
        }
    }
}

fn random_star_mass(rng: &mut ChaCha8Rng) -> SolarMass {
    star_mass(choose_from_ranges(rng, &STELLAR_MASSES))
}

/// The one where the star has to be the least different from our sun to make it as warm as earth.
fn most_similar_to_earth(orbits: &[f32]) -> f32 {
    let difference = |x: &f32| (x / EARTH_DISTANCE).max(EARTH_DISTANCE / x);
    let orbits = orbits.iter().copied();
    let orbit = orbits.min_by(|a, b| difference(a).total_cmp(&difference(b)));
    orbit.expect("Every star has an orbit")
}

/// Everything on this orbit gets that much sunlight, compared to earth.
fn star_for_orbit(radius: f32, percentage: u32) -> SolarMass {
    let relative_distance = radius / EARTH_DISTANCE;
    let brightness = relative_distance * relative_distance * percentage as f32 * 0.01;
    star_mass((100.0 * NearbyStar::mass_for_brightness(brightness)).round() as u32)
}

/// The sun has 100 of these.
fn star_mass(mass: u32) -> SolarMass {
    SolarMass::from_solar_mass(mass / 100, (mass % 100) as u8)
}

/// Returns one that has to stay free, and the ones for everything else in random order.
///
/// All of these either stay as far away from each other as they are now, or they are on different orbits. There are two of
/// them on every orbit, so there's always enough space left for some gates.
fn choose_positions(rng: &mut ChaCha8Rng, orbits: &[f32]) -> (Vec2, Vec<Vec2>) {
    let distance_to_earth = |i: &usize| (orbits[*i] - EARTH_DISTANCE).abs();
    let free_orbit =
        (0..orbits.len()).min_by(|a, b| distance_to_earth(a).total_cmp(&distance_to_earth(b)));
    let mut free_position = Vec2::ZERO;
    let mut positions = Vec::new();
    for (i, orbit) in orbits.iter().enumerate() {
        let position_at = |angle| PolarCoordinates::new(*orbit, angle).to_cartesian();
        let angle = rng.random_range(0.0..360.0);
        positions.extend([angle, angle + 180.0].map(position_at));
        if Some(i) == free_orbit {
            free_position = position_at(angle + 90.0);
        }
    }
    positions.shuffle(rng);
    (free_position, positions)
}

/// A single orbit, and the angles of everything that's already on it.
struct Orbit {
    radius: f32,
    taken: Vec<f32>,
}

impl Orbit {
    /// Two things on the same orbit need at least this angle between them, no matter what they are.
    fn min_angle(&self) -> f32 {
        // That's the straight line between both of them
        let sine = (SPACE_ON_ORBIT / 2.0 / self.radius).min(1.0);
        2.0 * ops::asin(sine).to_degrees()
    }

    fn is_free(&self, angle: f32) -> bool {
        // Whatever is right next to something else shouldn't depend on rounding
        let min_angle = self.min_angle() - 0.01;
        let mut taken = self.taken.iter();
        taken.all(|x| angle_between(*x, angle) >= min_angle)
    }

    /// The angle that's as close as possible to the desired one. None if there's no space left.
    fn closest_free_angle(&self, desired: f32) -> Option<f32> {
        // If there's already something, the best place is right next to that, or to anything else
        let min_angle = self.min_angle();
        let next_to_others = (self.taken.iter()).flat_map(|x| [x - min_angle, x + min_angle]);
        let candidates = std::iter::once(desired).chain(next_to_others);
        candidates
            .filter(|x| self.is_free(*x))
            .min_by(|a, b| angle_between(*a, desired).total_cmp(&angle_between(*b, desired)))
    }

    /// As far away from everything else as possible, but that might not be enough.
    fn angle_with_most_space(&self) -> f32 {
        let mut taken: Vec<_> = self.taken.iter().map(|x| x.rem_euclid(360.0)).collect();
        taken.sort_by(f32::total_cmp);
        taken.extend(taken.first().map(|x| x + 360.0));
        let gaps = taken.array_windows().map(|[from, to]| (*from, to - from));
        let largest_gap = gaps.max_by(|(_, a), (_, b)| a.total_cmp(b));
        largest_gap.map_or(0.0, |(from, size)| from + size / 2.0)
    }
}

/// The shorter one of both ways around, from 0 to 180.
fn angle_between(a: f32, b: f32) -> f32 {
    let difference = (a - b).rem_euclid(360.0);
    difference.min(360.0 - difference)
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn things_on_the_same_orbit_keep_their_distance() {
        let mut orbit = Orbit {
            radius: ORBITS[0],
            taken: vec![350.0],
        };
        assert_eq!(Some(200.0), orbit.closest_free_angle(200.0));
        while let Some(angle) = orbit.closest_free_angle(10.0) {
            orbit.taken.push(angle);
        }
        let position = |angle: &f32| PolarCoordinates::new(orbit.radius, *angle).to_cartesian();
        for (i, angle) in orbit.taken.iter().enumerate() {
            for other in &orbit.taken[..i] {
                let distance = position(angle).distance(position(other));
                assert!(distance >= SPACE_ON_ORBIT - 0.1, "{distance}");
            }
        }
        assert_eq!(6, orbit.taken.len());
    }

    #[test]
    fn a_full_orbit_uses_the_largest_gap() {
        let orbit = Orbit {
            radius: ORBITS[0],
            taken: vec![-20.0, 45.0, 90.0, 180.0, 260.0],
        };
        assert_eq!(None, orbit.closest_free_angle(100.0));
        assert_eq!(135.0, orbit.angle_with_most_space());
    }
}
