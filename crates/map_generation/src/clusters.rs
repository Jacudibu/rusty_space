//! Sectors come in small groups, with nothing but empty space in between. That makes it easier to recognize where you are.

use crate::resources::choose_from_ranges;
use bevy::platform::collections::HashMap;
use common::types::map_settings::{ClusterSettings, MapSettings};
use common::types::sector_size::SectorSize;
use common::types::universe_seed::{RandomNumbersFor, UniverseSeed};
use hexx::Hex;
use rand::prelude::{IndexedRandom, IteratorRandom};
use rand::rngs::ChaCha8Rng;
use rand::{Rng, RngExt};
use std::cell::RefCell;
use std::ops::RangeInclusive;
use std::rc::Rc;

/// Clusters have a hexagonal grid of their own, with cells that are a lot larger than a sector. Two neighbors in there
/// aren't right next to each other, there's always some space in between.
type ClusterCoordinate = Hex;

/// How common every range of sizes is, both in percent. That's before the space around a sector is taken into account:
/// If there isn't enough of it, that's going to be a smaller one.
const SECTOR_SIZES: [(u32, RangeInclusive<u32>); 5] = [
    (25, 75..=95),
    (25, 100..=100),
    (25, 105..=130),
    (13, 130..=165),
    (12, 165..=200),
];

/// The first sector is somewhere in here.
const FIRST_CLUSTER: ClusterCoordinate = Hex::ZERO;

/// Knows where all the sectors are, and how to get from one to another.
///
/// Every cluster only depends on the ones around it, so nobody needs to know the rest of the map.
pub(crate) struct Clusters {
    seed: UniverseSeed,
    settings: ClusterSettings,
    chance_for_circular_connections: f64,
    /// How far two neighboring clusters are away from each other on average, from center to center.
    spacing: i32,
    /// Moves the entire map, because the first sector always has the coordinate zero.
    offset: Hex,
    // All of these are needed over and over again
    origins: Cache<ClusterOrigin>,
    clusters: Cache<Rc<Cluster>>,
    connections: Cache<Rc<Vec<(Hex, Hex)>>>,
}

/// Remembers something about every cluster we already know.
struct Cache<T>(RefCell<HashMap<ClusterCoordinate, T>>);

impl<T: Clone> Cache<T> {
    fn get_or_insert_with(&self, key: ClusterCoordinate, create: impl FnOnce() -> T) -> T {
        let known_value = self.0.borrow().get(&key).cloned();
        known_value.unwrap_or_else(|| {
            let value = create();
            self.0.borrow_mut().insert(key, value.clone());
            value
        })
    }
}

impl<T> Default for Cache<T> {
    fn default() -> Self {
        Self(Default::default())
    }
}

/// A couple of sectors that are right next to each other.
struct Cluster {
    coordinate: ClusterCoordinate,
    sectors: Vec<PlacedSector>,
    /// Just enough of them to get from every sector to all the other ones.
    connections: Vec<(Hex, Hex)>,
}

#[derive(Copy, Clone, Debug, PartialEq)]
struct PlacedSector {
    coordinate: Hex,
    size: SectorSize,
}

impl PlacedSector {
    /// How much space there is between their borders. Negative if they overlap, see [distance].
    fn space_between(&self, other: &Self) -> i32 {
        distance(self.coordinate, other.coordinate) - radius(self.size) - radius(other.size)
    }

    /// They don't always touch each other, because different sizes don't fit together that well. But there's never enough
    /// space for something else in between.
    fn is_next_to(&self, other: &Self) -> bool {
        (0..radius(SectorSize::NORMAL)).contains(&self.space_between(other))
    }
}

/// A hexagon in which there might be another sector.
struct FreePosition {
    coordinate: Hex,
    /// The largest size that doesn't get too close to anything else, in percent.
    max_size: i32,
}

/// Everything about a cluster that doesn't depend on any others.
#[derive(Copy, Clone)]
struct ClusterOrigin {
    center: Hex,
    /// The first cluster is at the bottom, and all others are somewhere above it. Every one of them has a neighbor that's
    /// further down, so whoever keeps on going downhill always ends up at the start.
    height: u64,
}

impl Clusters {
    pub fn new(seed: UniverseSeed, settings: &MapSettings, rng: &mut ChaCha8Rng) -> Self {
        let (sizes, distances) = (ClusterSettings::SIZES, ClusterSettings::DISTANCES);
        let ClusterSettings { size, distance } = settings.clusters;
        let size = size.clamp(*sizes.start(), *sizes.end());
        let distance = distance.clamp(*distances.start(), *distances.end());

        // That's what it would be if all of them were hexagons. Different sizes don't fit together that well, so there has
        // to be enough space for twice as many sectors
        let average_diameter = ((8 * size - 1) as f32 / 3.0).sqrt().round() as i32;
        let result = Self {
            seed,
            settings: ClusterSettings { size, distance },
            chance_for_circular_connections: settings.circular_connections.chance(),
            spacing: average_diameter + distance as i32 + 1,
            offset: Hex::ZERO,
            origins: Default::default(),
            clusters: Default::default(),
            connections: Default::default(),
        };

        // Any of them could be the first one, as long as there's enough space in there. The center always has enough, and it
        // usually has more neighbors than the others
        let candidates = &result.cluster(FIRST_CLUSTER).sectors;
        let candidates = candidates.iter().filter(|x| x.size >= SectorSize::NORMAL);
        let first_sector = candidates.choose(rng).map(|x| x.coordinate);
        // Nothing we know so far is still in the right place after that
        Self {
            offset: -first_sector.unwrap_or_default(),
            origins: Default::default(),
            clusters: Default::default(),
            connections: Default::default(),
            ..result
        }
    }

    /// Returns None if there's only empty space.
    pub fn size_of(&self, coordinate: Hex) -> Option<SectorSize> {
        let cluster = self.cluster_around(coordinate)?;
        let mut sectors = cluster.sectors.iter();
        let sector = sectors.find(|x| x.coordinate == coordinate)?;
        Some(sector.size)
    }

    /// Everything the gates of this sector lead to, always in the same order. There's always at least one.
    ///
    /// These are either right next to it, or somewhere in the next cluster.
    pub fn connected_sectors(&self, sector: Hex) -> Vec<Hex> {
        let Some(cluster) = self.cluster_around(sector) else {
            return Vec::new();
        };
        let connections = self.connections_of(&cluster);
        let gates = connections.iter().filter(|(from, _)| *from == sector);
        gates.map(|(_, to)| *to).collect()
    }

    /// Only looks at a small part of the map. It's far away from the start: All ways lead there, so clusters around it have
    /// a few more gates than the others.
    pub fn average_gates_per_sector(&self) -> f32 {
        let (mut gates, mut sectors) = (0, 0);
        for cluster in ClusterCoordinate::new(20, -10).range(2) {
            let cluster = self.cluster(cluster);
            gates += self.connections_of(&cluster).len();
            sectors += cluster.sectors.len();
        }
        gates as f32 / sectors as f32
    }

    /// The only cluster that might have a sector at this position.
    fn cluster_around(&self, sector: Hex) -> Option<Rc<Cluster>> {
        let position = sector - self.offset;
        let [x, y] = [position.x, position.y].map(|x| x.div_euclid(self.spacing));
        // The centers aren't exactly in the middle of their cell, so it might also be somewhere around it
        let candidates = ClusterCoordinate::new(x, y).range(2);
        let closest = candidates.min_by_key(|x| distance(self.origin(*x).center, sector))?;
        Some(self.cluster(closest))
    }

    fn cluster(&self, coordinate: ClusterCoordinate) -> Rc<Cluster> {
        let create = || Rc::new(self.create_cluster(coordinate));
        self.clusters.get_or_insert_with(coordinate, create)
    }

    fn create_cluster(&self, coordinate: ClusterCoordinate) -> Cluster {
        let (ClusterOrigin { center, .. }, mut rng) = self.create_origin(coordinate);
        let other_centers: Vec<_> = (coordinate.range(2))
            .filter(|x| *x != coordinate)
            .map(|x| self.origin(x).center)
            .collect();
        // All clusters follow this rule, that's what keeps them away from each other: Everything inside of a sector is
        // closer to its own center than to any other one, and there has to be enough space on top of that
        let min_space = 2 * radius(SectorSize::NORMAL) * self.settings.distance as i32;
        let max_size = |sector: Hex| {
            let others = other_centers.iter().map(|x| distance(sector, *x));
            let to_closest_other = others.min().unwrap_or(i32::MAX);
            (to_closest_other - distance(sector, center) - min_space) / 2
        };

        let amount = rng.random_range(1..=2 * self.settings.size as usize - 1);
        let mut growing = GrowingCluster::default();
        let mut size = random_size(&mut rng);
        if coordinate == FIRST_CLUSTER {
            // The first stations need enough space
            size = size.max(SectorSize::NORMAL);
        }
        // Clusters are always far enough away from each other for a normal one
        let max_percentage = max_size(center) as u32;
        let center = PlacedSector {
            coordinate: center,
            size: size.min(SectorSize::from_percentage(max_percentage)),
        };
        growing.add(center, max_size);
        let mut connections = Vec::new();
        while growing.sectors.len() < amount {
            let size = random_size(&mut rng);
            let sizes = [size, size.min(SectorSize::NORMAL), SectorSize::SMALLEST];
            let mut ways = sizes
                .iter()
                .filter_map(|x| growing.choose_way(*x, &mut rng));
            let Some((from, to)) = ways.next() else {
                break;
            };
            connections.push((from, to.coordinate));
            growing.add(to, max_size);
        }
        Cluster {
            coordinate,
            sectors: growing.sectors,
            connections,
        }
    }

    fn origin(&self, coordinate: ClusterCoordinate) -> ClusterOrigin {
        let create = || self.create_origin(coordinate).0;
        self.origins.get_or_insert_with(coordinate, create)
    }

    /// Also returns the random numbers for everything else about this cluster.
    fn create_origin(&self, coordinate: ClusterCoordinate) -> (ClusterOrigin, ChaCha8Rng) {
        let mut rng = (self.seed).for_sector(coordinate, RandomNumbersFor::Clusters);
        let random_height = u64::from(rng.next_u32());
        let height = if coordinate == FIRST_CLUSTER {
            0
        } else {
            (u64::from(coordinate.ulength()) << 32) + random_height
        };

        // Somewhere in a triangle that's as large as possible: Even if two neighbors end up in opposite corners, there's
        // still enough space in between. Without that, it'd be easy to see that there's a grid.
        let size = self.spacing - self.settings.distance as i32 - 1;
        let mut position = Hex::new(rng.random_range(0..=size), rng.random_range(0..=size));
        if position.x + position.y > size {
            // That's in the other half of the square
            position = Hex::splat(size) - position;
        }

        let center = coordinate * self.spacing + position + self.offset;
        (ClusterOrigin { center, height }, rng)
    }

    /// All ways out of the sectors in this cluster, both to each other and to other clusters.
    fn connections_of(&self, cluster: &Cluster) -> Rc<Vec<(Hex, Hex)>> {
        let create = || Rc::new(self.create_connections(cluster));
        (self.connections).get_or_insert_with(cluster.coordinate, create)
    }

    fn create_connections(&self, cluster: &Cluster) -> Vec<(Hex, Hex)> {
        let mut result = Vec::new();
        for from in &cluster.sectors {
            for to in cluster.sectors.iter().filter(|to| from.is_next_to(to)) {
                let way = (from.coordinate, to.coordinate);
                if cluster.connections.contains(&way)
                    || cluster.connections.contains(&(way.1, way.0))
                    || self.is_circular(way.0, way.1, RandomNumbersFor::Gates)
                {
                    result.push(way);
                }
            }
        }
        for neighbor in cluster.coordinate.all_neighbors() {
            if self.is_connected(cluster.coordinate, neighbor) {
                result.extend(closest_sectors(cluster, &self.cluster(neighbor)));
            }
        }
        result
    }

    /// Whether there's a gate that leads from one of them to the other one.
    fn is_connected(&self, cluster: ClusterCoordinate, neighbor: ClusterCoordinate) -> bool {
        self.way_to_start(cluster) == Some(neighbor)
            || self.way_to_start(neighbor) == Some(cluster)
            || self.is_circular(cluster, neighbor, RandomNumbersFor::GatesBetweenClusters)
    }

    /// If every cluster has one of these, there's a path between all of them.
    /// There's also always another gate to open, as the map would be endless otherwise.
    fn way_to_start(&self, cluster: ClusterCoordinate) -> Option<ClusterCoordinate> {
        let own = self.origin(cluster);
        let neighbors = cluster.all_neighbors().map(|x| (x, self.origin(x)));
        let downhill = neighbors.iter().filter(|(_, x)| x.height < own.height);
        let way = downhill.min_by_key(|(coordinate, neighbor)| {
            let distance = squared_distance(own.center, neighbor.center);
            // It would be a hub that's connected to everything around it if they didn't try to avoid that
            (*coordinate == FIRST_CLUSTER, distance, neighbor.height)
        });
        way.map(|(coordinate, _)| *coordinate)
    }

    /// Whether there's a gate between two neighbors, even if they don't need it to get anywhere. These turn branches into
    /// loops. It doesn't matter which one of them comes first.
    fn is_circular(&self, from: Hex, to: Hex, numbers: RandomNumbersFor) -> bool {
        let [first, second] = if (from.x, from.y) < (to.x, to.y) {
            [from, to]
        } else {
            [to, from]
        };
        // The first one decides about everything around it, and always in the same order
        let Some(index) = first.range(2).position(|x| x == second) else {
            return false;
        };
        let mut rng = self.seed.for_sector(first, numbers);
        let mut decide = || rng.random_bool(self.chance_for_circular_connections);
        for _ in 0..index {
            decide();
        }
        decide()
    }
}

/// Remembers how much space is left around its sectors.
#[derive(Default)]
struct GrowingCluster {
    sectors: Vec<PlacedSector>,
    free_positions: Vec<FreePosition>,
}

impl GrowingCluster {
    /// The size that's possible at a position doesn't have to take the other sectors into account.
    fn add(&mut self, sector: PlacedSector, max_size: impl Fn(Hex) -> i32) {
        let space_next_to = |coordinate: Hex, sector: &PlacedSector| {
            distance(coordinate, sector.coordinate) - radius(sector.size)
        };
        for x in &mut self.free_positions {
            x.max_size = x.max_size.min(space_next_to(x.coordinate, &sector));
        }
        self.sectors.push(sector);

        // Neighbors are never further away from each other than that, not even the largest ones
        for coordinate in sector.coordinate.range(2) {
            if self
                .free_positions
                .iter()
                .any(|x| x.coordinate == coordinate)
            {
                continue;
            }
            let others = self.sectors.iter().map(|x| space_next_to(coordinate, x));
            let max_size = others.fold(max_size(coordinate), i32::min);
            self.free_positions.push(FreePosition {
                coordinate,
                max_size,
            });
        }
        self.free_positions
            .retain(|x| x.max_size >= radius(SectorSize::SMALLEST));
    }

    /// Chooses a way from one of the sectors to a new one with this size. None if there's no space for it.
    fn choose_way(&self, size: SectorSize, rng: &mut ChaCha8Rng) -> Option<(Hex, PlacedSector)> {
        let large_enough = self.free_positions.iter();
        let large_enough = large_enough.filter(|x| x.max_size >= radius(size));
        let ways = large_enough.flat_map(|x| {
            let coordinate = x.coordinate;
            let to = PlacedSector { coordinate, size };
            let from = self.sectors.iter().filter(move |from| from.is_next_to(&to));
            from.map(move |from| (from.coordinate, to))
        });
        ways.collect::<Vec<_>>().choose(rng).copied()
    }
}

fn random_size(rng: &mut ChaCha8Rng) -> SectorSize {
    SectorSize::from_percentage(choose_from_ranges(rng, &SECTOR_SIZES))
}

/// How far the edges of a sector are away from its center, see [distance].
fn radius(size: SectorSize) -> i32 {
    size.percentage() as i32
}

/// Two sectors touch each other if this is the same as both of their [radii](radius) combined.
///
/// All sectors are hexagons that face into the same direction. So there are only three directions in which their edges
/// could touch each other, and it's enough to know the distance in the one where they are the furthest away.
fn distance(from: Hex, to: Hex) -> i32 {
    let Hex { x, y } = to - from;
    let z = -x - y;
    let in_all_directions = [x - y, y - z, z - x].map(i32::abs);
    radius(SectorSize::NORMAL) * in_all_directions.into_iter().fold(0, i32::max)
}

/// The shortest way between two clusters. It's the same one in both directions.
fn closest_sectors(from: &Cluster, to: &Cluster) -> Option<(Hex, Hex)> {
    let ways = (from.sectors.iter()).flat_map(|from| to.sectors.iter().map(move |to| (from, to)));
    let shortest = ways.min_by_key(|(from, to)| {
        let mut both = [from, to].map(|x| (x.coordinate.x, x.coordinate.y));
        both.sort_unstable();
        let distance = squared_distance(from.coordinate, to.coordinate);
        (from.space_between(to), distance, both)
    });
    shortest.map(|(from, to)| (from.coordinate, to.coordinate))
}

/// How far they'd be away from each other on a screen. That's not the same as the amount of sectors in between.
fn squared_distance(from: Hex, to: Hex) -> i32 {
    let Hex { x, y } = to - from;
    x * x + x * y + y * y
}
