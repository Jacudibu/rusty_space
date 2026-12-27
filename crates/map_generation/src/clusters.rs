//! Sectors come in small groups, with nothing but empty space in between. That makes it easier to recognize where you are.

use crate::resources::choose_from_ranges;
use bevy::platform::collections::{HashMap, HashSet};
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

/// Where a sector would be if the [distance between clusters](ClusterSettings::distance) was zero. Everything we decide
/// about a sector depends on this instead of its real coordinate, so changing the distance doesn't change anything else.
pub(crate) type SectorId = Hex;

/// How common every range of sizes is, both in percent. That's before the space around a sector is taken into account:
/// If there isn't enough of it, that's going to be a smaller one.
const SECTOR_SIZES: [(u32, RangeInclusive<u32>); 5] = [
    (10, 75..=95),
    (30, 100..=100),
    (30, 105..=130),
    (16, 130..=165),
    (14, 165..=200),
];

/// The first sector is somewhere in here.
const FIRST_CLUSTER: ClusterCoordinate = Hex::ZERO;

/// That's where we find out how large everything is on average. It's far away from the start: All ways lead there, so
/// clusters around it have a few more gates than the others.
const SAMPLE_CLUSTERS: ClusterCoordinate = Hex::new(20, -10);

/// How far the centers of two neighboring clusters are away from each other on average, in halves of a sector. There's one
/// for every [size](ClusterSettings::SIZES).
///
/// These are as low as possible, but there's still enough space for that many sectors in every single cluster. At least as
/// long as they are small, no matter where the other clusters are.
const SPACINGS: [u32; *ClusterSettings::SIZES.end() as usize] = [6, 6, 7, 8, 9, 10, 11, 11, 12, 12];
/// None of the centers get any closer to each other than that, this time in entire sectors.
const MIN_SPACING: i32 = 2;
/// How much empty space there has to be between two clusters, see [distance]. They'd look like a single one otherwise.
const MIN_SPACE: i32 = radius(SectorSize::NORMAL) / 2;

/// Knows where all the sectors are, and how to get from one to another.
///
/// Every cluster only depends on the ones around it, so nobody needs to know the rest of the map.
///
/// Everything in here uses [SectorId]s, except for the functions that are visible to everybody else.
pub(crate) struct Clusters {
    seed: UniverseSeed,
    settings: ClusterSettings,
    chance_for_circular_connections: f64,
    /// One of the [SPACINGS].
    spacing: u32,
    /// Moves the entire map, because the first sector always has the coordinate zero.
    offset: Hex,
    // All of these are needed over and over again
    origins: Cache<ClusterOrigin>,
    clusters: Cache<Rc<Cluster>>,
    connections: Cache<Rc<Vec<Connection>>>,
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
    connections: Vec<(SectorId, SectorId)>,
}

/// A gate that leads from one sector to another one. There's always the same one in the other direction.
#[derive(Copy, Clone)]
struct Connection {
    from: PlacedSector,
    to: PlacedSector,
    to_cluster: ClusterCoordinate,
    /// Without these, there wouldn't be a way to everywhere. All others are circular.
    is_required: bool,
}

#[derive(Copy, Clone, Debug, PartialEq)]
struct PlacedSector {
    id: SectorId,
    size: SectorSize,
}

impl PlacedSector {
    /// How much space there is between their borders. Negative if they overlap, see [distance].
    fn space_between(&self, other: &Self) -> i32 {
        distance(self.id, other.id) - radius(self.size) - radius(other.size)
    }

    /// They don't always touch each other, because different sizes don't fit together that well. But there's never enough
    /// space for something else in between.
    fn is_next_to(&self, other: &Self) -> bool {
        (0..radius(SectorSize::NORMAL)).contains(&self.space_between(other))
    }
}

/// A hexagon in which there might be another sector.
struct FreePosition {
    id: SectorId,
    /// The largest size that doesn't get too close to anything else, in percent.
    max_size: i32,
}

/// Everything about a cluster that doesn't depend on any others.
#[derive(Copy, Clone)]
struct ClusterOrigin {
    center: SectorId,
    /// The first cluster is at the bottom, and all others are somewhere above it. Every one of them has a neighbor that's
    /// further down, so whoever keeps on going downhill always ends up at the start.
    height: u64,
}

impl Clusters {
    pub fn new(seed: UniverseSeed, settings: &MapSettings, rng: &mut ChaCha8Rng) -> Self {
        let clusters = settings.clusters.clamped();
        let result = Self {
            seed,
            settings: clusters,
            chance_for_circular_connections: settings.circular_connections.chance(),
            spacing: SPACINGS[clusters.size as usize - 1],
            offset: Hex::ZERO,
            origins: Default::default(),
            clusters: Default::default(),
            connections: Default::default(),
        };

        // Any of them could be the first one, as long as there's enough space in there. The center always has enough, and it
        // usually has more neighbors than the others
        let candidates = &result.cluster(FIRST_CLUSTER).sectors;
        let candidates = candidates.iter().filter(|x| x.size >= SectorSize::NORMAL);
        let first_sector = candidates.choose(rng).map(|x| x.id);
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
        let (cluster, id) = self.find(coordinate)?;
        let sector = cluster.sectors.iter().find(|x| x.id == id)?;
        Some(sector.size)
    }

    /// Everything that's random about a sector should be based on this.
    pub fn id_of(&self, coordinate: Hex) -> SectorId {
        self.find(coordinate).map_or(coordinate, |(_, id)| id)
    }

    /// Everything the gates of this sector lead to, always in the same order. There's always at least one.
    ///
    /// These are either right next to it, or somewhere in the next cluster.
    pub fn connected_sectors(&self, coordinate: Hex) -> Vec<Hex> {
        self.find_connected_sectors(coordinate, |_| true)
    }

    /// Leaves out all circular connections, but these are still enough to get to every other sector.
    pub fn required_connections(&self, coordinate: Hex) -> Vec<Hex> {
        self.find_connected_sectors(coordinate, |x| x.is_required)
    }

    fn find_connected_sectors(
        &self,
        coordinate: Hex,
        filter: impl Fn(&Connection) -> bool,
    ) -> Vec<Hex> {
        let Some((cluster, id)) = self.find(coordinate) else {
            return Vec::new();
        };
        let connections = self.connections_of(&cluster);
        let connections = connections.iter().filter(|x| x.from.id == id && filter(x));
        connections
            .map(|x| x.to.id + self.shift_of(x.to_cluster))
            .collect()
    }

    /// Only looks at a small part of the map.
    pub fn average_gates_per_sector(&self) -> f32 {
        let (mut gates, mut sectors) = (0, 0);
        for cluster in SAMPLE_CLUSTERS.range(2) {
            let cluster = self.cluster(cluster);
            gates += self.connections_of(&cluster).len();
            sectors += cluster.sectors.len();
        }
        gates as f32 / sectors as f32
    }

    /// How much empty space there is between two clusters, compared to the width of a normal sector. Only looks at a small
    /// part of the map, and only at connections that would also be there without any circular ones.
    pub fn average_distance(&self) -> f32 {
        let mut distances = Vec::new();
        for coordinate in SAMPLE_CLUSTERS.range(2) {
            let connections = self.connections_of(&self.cluster(coordinate));
            let connections = connections.iter().filter(|x| x.is_required);
            for connection in connections.filter(|x| x.to_cluster != coordinate) {
                let mut to = connection.to;
                to.id += self.shift_of(connection.to_cluster) - self.shift_of(coordinate);
                distances.push(connection.from.space_between(&to));
            }
        }
        let average = distances.iter().sum::<i32>() as f32 / distances.len() as f32;
        average / (2 * radius(SectorSize::NORMAL)) as f32
    }

    /// Returns the only cluster that might have a sector at this coordinate, and which one it would be.
    fn find(&self, coordinate: Hex) -> Option<(Rc<Cluster>, SectorId)> {
        let position = coordinate - self.offset;
        let spacing = (self.spacing + self.settings.distance) as i32;
        let [x, y] = [position.x, position.y].map(|x| (2 * x).div_euclid(spacing));
        // The centers aren't exactly in the middle of their cell, so it might also be somewhere around it
        let candidates = ClusterCoordinate::new(x, y).range(2);
        let candidates = candidates.map(|x| (x, coordinate - self.shift_of(x)));
        let (cluster, id) =
            candidates.min_by_key(|(x, id)| distance(self.origin(*x).center, *id))?;
        Some((self.cluster(cluster), id))
    }

    /// How far all sectors of a cluster are away from their [SectorId].
    fn shift_of(&self, cluster: ClusterCoordinate) -> Hex {
        self.shift_with(self.settings.distance, cluster)
    }

    fn shift_with(&self, distance: u32, cluster: ClusterCoordinate) -> Hex {
        position_of(cluster, self.spacing + distance) - position_of(cluster, self.spacing)
    }

    fn cluster(&self, coordinate: ClusterCoordinate) -> Rc<Cluster> {
        let create = || Rc::new(self.create_cluster(coordinate));
        self.clusters.get_or_insert_with(coordinate, create)
    }

    fn create_cluster(&self, coordinate: ClusterCoordinate) -> Cluster {
        let (ClusterOrigin { center, .. }, mut rng) = self.create_origin(coordinate);
        let other_centers = self.centers_around(coordinate);
        // All clusters follow this rule, that's what keeps them away from each other: Everything inside of a sector is
        // closer to its own center than to any other one, and there has to be enough space on top of that
        let max_size = |sector: SectorId| {
            let others = other_centers.iter().map(|x| distance(sector, *x));
            let to_closest_other = others.min().unwrap_or(i32::MAX);
            (to_closest_other - distance(sector, center) - MIN_SPACE) / 2
        };

        let min_size = self.settings.min_size;
        let amount = rng.random_range(min_size..=self.settings.max_size()) as usize;
        let mut grow = |largest: SectorSize| {
            let mut growing = GrowingCluster::default();
            let mut size = random_size(&mut rng).min(largest);
            if coordinate == FIRST_CLUSTER {
                // The first stations need enough space
                size = size.max(SectorSize::NORMAL);
            }
            // Clusters are always far enough away from each other for a normal one
            let max_percentage = max_size(center) as u32;
            let size = size.min(SectorSize::from_percentage(max_percentage));
            growing.add(PlacedSector { id: center, size }, max_size);

            while growing.sectors.len() < amount {
                let size = random_size(&mut rng).min(largest);
                if !growing.grow(size, max_size, &mut rng) {
                    break;
                }
            }
            growing
        };

        // Large sectors might take away the space for all the others. If they do, try it again without them
        let mut cluster = grow(SectorSize::LARGEST);
        for largest in [SectorSize::NORMAL, SectorSize::SMALLEST] {
            if cluster.sectors.len() < min_size as usize {
                cluster = grow(largest);
            }
        }
        Cluster {
            coordinate,
            sectors: cluster.sectors,
            connections: cluster.connections,
        }
    }

    /// Where the centers of the clusters around this one would be with every single distance players are able to choose. All
    /// of them have to lead to the same sectors, so there has to be enough space with any of them.
    fn centers_around(&self, coordinate: ClusterCoordinate) -> HashSet<SectorId> {
        let others = coordinate.range(2).filter(|x| *x != coordinate);
        let centers = others.flat_map(|other| {
            let center = self.origin(other).center;
            ClusterSettings::DISTANCES.map(move |distance| {
                center + self.shift_with(distance, other) - self.shift_with(distance, coordinate)
            })
        });
        centers.collect()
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
        let size = self.spacing as i32 / 2 - MIN_SPACING;
        let mut position = Hex::new(rng.random_range(0..=size), rng.random_range(0..=size));
        if position.x + position.y > size {
            // That's in the other half of the square
            position = Hex::splat(size) - position;
        }

        let center = position_of(coordinate, self.spacing) + position + self.offset;
        (ClusterOrigin { center, height }, rng)
    }

    /// All gates in this cluster, both to each other and to other clusters.
    fn connections_of(&self, cluster: &Cluster) -> Rc<Vec<Connection>> {
        let create = || Rc::new(self.create_connections(cluster));
        (self.connections).get_or_insert_with(cluster.coordinate, create)
    }

    fn create_connections(&self, cluster: &Cluster) -> Vec<Connection> {
        let mut result = Vec::new();
        for from in &cluster.sectors {
            for to in cluster.sectors.iter().filter(|to| from.is_next_to(to)) {
                let (from, to) = (*from, *to);
                let is_required = cluster.connections.contains(&(from.id, to.id))
                    || cluster.connections.contains(&(to.id, from.id));
                if is_required || self.is_circular(from.id, to.id, RandomNumbersFor::Gates) {
                    result.push(Connection {
                        from,
                        to,
                        to_cluster: cluster.coordinate,
                        is_required,
                    });
                }
            }
        }
        for neighbor in cluster.coordinate.all_neighbors() {
            let is_required = self.is_connection_required(cluster.coordinate, neighbor);
            let numbers = RandomNumbersFor::GatesBetweenClusters;
            if is_required || self.is_circular(cluster.coordinate, neighbor, numbers) {
                let way = closest_sectors(cluster, &self.cluster(neighbor));
                result.extend(way.map(|(from, to)| Connection {
                    from,
                    to,
                    to_cluster: neighbor,
                    is_required,
                }));
            }
        }
        // More circular connections shouldn't change anything about the others
        result.sort_by_key(|x| !x.is_required);
        result
    }

    /// Whether one of them needs the other one to get to the start.
    fn is_connection_required(
        &self,
        cluster: ClusterCoordinate,
        neighbor: ClusterCoordinate,
    ) -> bool {
        self.way_to_start(cluster) == Some(neighbor) || self.way_to_start(neighbor) == Some(cluster)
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
    connections: Vec<(SectorId, SectorId)>,
    free_positions: Vec<FreePosition>,
}

impl GrowingCluster {
    /// Adds a sector with this size next to one of the others, or a smaller one if there isn't enough space for that.
    /// Returns false if there's no space at all.
    fn grow(
        &mut self,
        size: SectorSize,
        max_size: impl Fn(SectorId) -> i32,
        rng: &mut ChaCha8Rng,
    ) -> bool {
        let sizes = [size, size.min(SectorSize::NORMAL), SectorSize::SMALLEST];
        let way = sizes.iter().find_map(|x| self.choose_way(*x, rng));
        let Some((from, to)) = way else {
            return false;
        };
        self.connections.push((from, to.id));
        self.add(to, max_size);
        true
    }

    /// The size that's possible at a position doesn't have to take the other sectors into account.
    fn add(&mut self, sector: PlacedSector, max_size: impl Fn(SectorId) -> i32) {
        let space_next_to =
            |id: SectorId, sector: &PlacedSector| distance(id, sector.id) - radius(sector.size);
        for x in &mut self.free_positions {
            x.max_size = x.max_size.min(space_next_to(x.id, &sector));
        }
        self.sectors.push(sector);

        // Neighbors are never further away from each other than that, not even the largest ones
        for id in sector.id.range(2) {
            if self.free_positions.iter().any(|x| x.id == id) {
                continue;
            }
            let others = self.sectors.iter().map(|x| space_next_to(id, x));
            let max_size = others.fold(max_size(id), i32::min);
            self.free_positions.push(FreePosition { id, max_size });
        }
        self.free_positions
            .retain(|x| x.max_size >= radius(SectorSize::SMALLEST));
    }

    /// Chooses a way from one of the sectors to a new one with this size. None if there's no space for it.
    fn choose_way(
        &self,
        size: SectorSize,
        rng: &mut ChaCha8Rng,
    ) -> Option<(SectorId, PlacedSector)> {
        let large_enough = self.free_positions.iter();
        let large_enough = large_enough.filter(|x| x.max_size >= radius(size));
        let ways = large_enough.flat_map(|x| {
            let to = PlacedSector { id: x.id, size };
            let from = self.sectors.iter().filter(move |from| from.is_next_to(&to));
            from.map(move |from| (from.id, to))
        });
        ways.collect::<Vec<_>>().choose(rng).copied()
    }
}

/// Where a cluster begins if neighbors are this far away from each other, in halves of a sector. Every other one is a bit
/// further away than the rest if that isn't an even number.
fn position_of(cluster: ClusterCoordinate, spacing: u32) -> Hex {
    let [x, y] = [cluster.x, cluster.y].map(|x| (x * spacing as i32).div_euclid(2));
    Hex::new(x, y)
}

fn random_size(rng: &mut ChaCha8Rng) -> SectorSize {
    SectorSize::from_percentage(choose_from_ranges(rng, &SECTOR_SIZES))
}

/// How far the edges of a sector are away from its center, see [distance].
const fn radius(size: SectorSize) -> i32 {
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
fn closest_sectors(from: &Cluster, to: &Cluster) -> Option<(PlacedSector, PlacedSector)> {
    let ways = (from.sectors.iter()).flat_map(|from| to.sectors.iter().map(move |to| (*from, *to)));
    ways.min_by_key(|(from, to)| {
        let mut both = [from, to].map(|x| (x.id.x, x.id.y));
        both.sort_unstable();
        (
            from.space_between(to),
            squared_distance(from.id, to.id),
            both,
        )
    })
}

/// How far they'd be away from each other on a screen. That's not the same as the amount of sectors in between.
fn squared_distance(from: Hex, to: Hex) -> i32 {
    let Hex { x, y } = to - from;
    x * x + x * y + y * y
}

#[cfg(test)]
mod test {
    use super::*;
    use rstest::rstest;
    use std::collections::BTreeSet;

    const SEEDS: u64 = 15;

    /// Calls the given function for lots of different maps.
    fn for_every_map(clusters: ClusterSettings, mut check: impl FnMut(&Clusters)) {
        let settings = MapSettings {
            clusters,
            ..Default::default()
        };
        for seed in 0..SEEDS {
            let seed = UniverseSeed::from_seed(seed);
            let mut rng = seed.for_sector(Hex::ZERO, RandomNumbersFor::Start);
            check(&Clusters::new(seed, &settings, &mut rng));
        }
    }

    #[rstest]
    fn clusters_have_the_right_size(#[values(1, 2, 3, 4, 5, 6, 7, 8, 9, 10)] size: u32) {
        for min_size in BTreeSet::from([1, size.div_ceil(2), size]) {
            let settings = ClusterSettings {
                size,
                min_size,
                distance: 0,
            };
            let mut amounts = Vec::new();
            for_every_map(settings, |clusters| {
                let clusters = FIRST_CLUSTER.range(3).map(|x| clusters.cluster(x));
                amounts.extend(clusters.map(|x| x.sectors.len() as u32));
            });

            assert_eq!(Some(&min_size), amounts.iter().min());
            assert!(amounts.iter().all(|x| *x <= settings.max_size()));
            // There isn't always enough space for the largest ones
            let average = amounts.iter().sum::<u32>() as f32 / amounts.len() as f32;
            let share = average / size as f32;
            assert!((0.8..1.1).contains(&share), "{min_size} {average}");
        }
    }

    #[rstest]
    fn there_is_space_between_clusters(
        #[values(1, 2, 4, 7, 10)] size: u32,
        #[values(0, 1, 2, 5)] distance: u32,
    ) {
        let settings = ClusterSettings {
            size,
            distance,
            ..Default::default()
        };
        let mut average = 0.0;
        for_every_map(settings, |clusters| {
            average += clusters.average_distance() / SEEDS as f32;
            for coordinate in FIRST_CLUSTER.range(2) {
                let cluster = clusters.cluster(coordinate);
                for (i, sector) in cluster.sectors.iter().enumerate() {
                    let mut others = cluster.sectors[..i].iter();
                    assert!(others.all(|x| sector.space_between(x) >= 0));
                }

                for other in coordinate.range(2).filter(|x| *x != coordinate) {
                    let shift = clusters.shift_of(other) - clusters.shift_of(coordinate);
                    for mut other_sector in clusters.cluster(other).sectors.iter().copied() {
                        other_sector.id += shift;
                        let mut sectors = cluster.sectors.iter();
                        assert!(sectors.all(|x| x.space_between(&other_sector) >= MIN_SPACE));
                    }
                }
            }
        });
        let expected = 1.4 + 0.5 * distance as f32;
        assert!((average - expected).abs() < 0.3, "{average}");
    }

    /// The largest sectors reach far into the hexagons around them, so it's not that obvious which one of them it is.
    #[rstest]
    fn finds_every_sector(#[values(1, 4, 10)] size: u32, #[values(0, 1, 5)] distance: u32) {
        let settings = ClusterSettings {
            size,
            distance,
            ..Default::default()
        };
        for_every_map(settings, |clusters| {
            assert_eq!(Hex::ZERO, clusters.id_of(Hex::ZERO));
            for cluster in SAMPLE_CLUSTERS.range(2) {
                for sector in &clusters.cluster(cluster).sectors {
                    let coordinate = sector.id + clusters.shift_of(cluster);
                    assert_eq!(sector.id, clusters.id_of(coordinate));
                    assert_eq!(Some(sector.size), clusters.size_of(coordinate));
                }
            }
        });
    }
}
