//! Sectors come in small groups, with nothing but empty space in between. That makes it easier to recognize where you are.

use crate::resources::choose_from_ranges;
use crate::start::SECTORS_TO_START_WITH;
use bevy::platform::collections::HashMap;
use common::types::map_position::MapPosition;
use common::types::map_settings::{ClusterSettings, MapSettings};
use common::types::sector_size::SectorSize;
use common::types::universe_seed::{RandomNumbersFor, UniverseSeed};
use hexx::Hex;
use rand::prelude::IteratorRandom;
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
    (10, 75..=95),
    (30, 100..=100),
    (30, 105..=130),
    (16, 130..=165),
    (14, 165..=200),
];

/// The first sector is somewhere in here.
const FIRST_CLUSTER: ClusterCoordinate = Hex::ZERO;

/// That's where we find out how many gates there are on average. It's far away from the start: All ways lead there, so
/// clusters around it have a few more of them than the others.
const SAMPLE_CLUSTERS: ClusterCoordinate = Hex::new(20, -10);

/// The size of the cells in the grid for clusters, measured from their center to one of the edges. There's one for every
/// average [size of a cluster](ClusterSettings::SIZES), starting with a single sector.
///
/// There's about the same amount of space between two clusters with all of these, and always enough in there for that many
/// sectors. At least as long as they are small.
const CLUSTER_RADII: [i32; *ClusterSettings::SIZES.end() as usize] =
    [250, 300, 325, 375, 425, 450, 475, 525];
/// The centers of two clusters are never closer to each other than twice as much.
const MIN_CLUSTER_RADIUS: i32 = 200;
/// How much empty space there has to be between two clusters. They'd look like a single one otherwise.
const MIN_SPACE: i32 = radius(SectorSize::NORMAL) / 2;

/// The coordinates of a sector don't say much about where it is, but they are the only thing everyone else needs to
/// remember. These hexagons are so small that there's never more than a single sector with its center in one of them.
const COORDINATE_RADIUS: i32 = radius(SectorSize::SMALLEST) - 1;

/// Two sectors only count as neighbors if at least that much of their [borders](PlacedSector::border_between) face each other.
const MIN_BORDER: i32 = radius(SectorSize::NORMAL) * 2 / 5;
/// One step into every direction. Two normal sectors that touch each other are both that far away from the point in between.
const FIRST_SECTOR_SHIFTS: [(i32, i32); 6] = [
    (100, -50),
    (-100, 50),
    (-50, 100),
    (50, -100),
    (-50, -50),
    (50, 50),
];
/// How much worse than the best one a place for a sector might be. Every cluster would have a similar shape without that.
const ACCEPTABLE_RATING: i32 = radius(SectorSize::NORMAL) / 5;

/// The highest possible result of [Clusters::compare_size].
pub(crate) const ALL_ARE_SMALLER: i32 = 100;

/// Knows where all the sectors are, and how to get from one to another.
///
/// Every cluster only depends on the ones around it, so nobody needs to know the rest of the map.
pub(crate) struct Clusters {
    seed: UniverseSeed,
    settings: ClusterSettings,
    chance_for_additional_gates: f64,
    /// One of the [CLUSTER_RADII].
    radius: i32,
    /// Moves the entire map, because the first sector always has the coordinate zero, and is in the center of the map.
    /// All sectors already take that into account, but the centers of the clusters don't.
    offset: (Hex, MapPosition),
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
    /// Just enough of them to get from every sector to all the other ones. These are indices of [Self::sectors], and the
    /// first one is always the lower one.
    connections: Vec<(usize, usize)>,
}

impl Cluster {
    /// There's always a star in this one. If several of them have the same size, it's the one the cluster has grown around.
    fn largest_sector(&self) -> &PlacedSector {
        let (first, others) = self.sectors.split_first().expect("No cluster is empty");
        others.iter().fold(
            first,
            |largest, x| {
                if x.size > largest.size { x } else { largest }
            },
        )
    }

    /// Everything that's connected to this sector, without counting any additional gates.
    fn neighbors_of(&self, coordinate: Hex) -> impl Iterator<Item = &PlacedSector> {
        let connections = self.connections.iter();
        let connections = connections.map(|(i, j)| [&self.sectors[*i], &self.sectors[*j]]);
        connections.filter_map(move |[a, b]| {
            if a.coordinate == coordinate {
                Some(b)
            } else if b.coordinate == coordinate {
                Some(a)
            } else {
                None
            }
        })
    }

    fn sector(&self, coordinate: Hex) -> Option<&PlacedSector> {
        self.sectors.iter().find(|x| x.coordinate == coordinate)
    }
}

/// A gate that leads from one sector to another one. There's always the same one in the other direction.
#[derive(Copy, Clone)]
struct Connection {
    from: Hex,
    to: Hex,
    /// Without these, there wouldn't be a way to everywhere. How many others there are depends on the
    /// [GateFrequency](common::types::map_settings::GateFrequency).
    is_required: bool,
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub(crate) struct PlacedSector {
    pub coordinate: Hex,
    pub position: MapPosition,
    pub size: SectorSize,
}

/// Everything about a cluster that doesn't depend on any others.
#[derive(Copy, Clone)]
struct ClusterOrigin {
    center: MapPosition,
    /// The first cluster is at the bottom, and all others are somewhere above it. Every one of them has a neighbor that's
    /// further down, so whoever keeps on going downhill always ends up at the start.
    height: u64,
}

impl Clusters {
    pub fn new(seed: UniverseSeed, settings: &MapSettings, rng: &mut ChaCha8Rng) -> Self {
        let clusters = settings.clusters.clamped();
        let average_size = (clusters.min_size + clusters.max_size).div_ceil(2);
        let result = Self {
            seed,
            settings: clusters,
            chance_for_additional_gates: settings.gate_frequency.chance(),
            radius: CLUSTER_RADII[average_size as usize - 1],
            offset: Default::default(),
            origins: Default::default(),
            clusters: Default::default(),
            connections: Default::default(),
        };

        // Players start right next to the star, in one of the sectors with enough space for the first stations. Usually,
        // there's at least one of them
        let cluster = result.cluster(FIRST_CLUSTER);
        let star_system = cluster.largest_sector().coordinate;
        let neighbors = cluster.neighbors_of(star_system);
        let candidates = neighbors.filter(|x| x.size >= SectorSize::NORMAL);
        let first_sector = candidates.choose(rng);
        let first_sector = first_sector.or_else(|| cluster.neighbors_of(star_system).next());
        let first_sector = first_sector.map(|x| (x.coordinate, x.position));
        // All sectors we know so far are still in the wrong place
        Self {
            offset: first_sector.unwrap_or_default(),
            clusters: Default::default(),
            ..result
        }
    }

    /// Returns None if there's only empty space.
    pub fn sector(&self, coordinate: Hex) -> Option<PlacedSector> {
        self.cluster_with(coordinate)?.sector(coordinate).copied()
    }

    /// All sectors in the same cluster, including this one. Empty if there isn't any sector with this coordinate.
    pub fn sectors_around(&self, coordinate: Hex) -> Vec<Hex> {
        let cluster = self.cluster_with(coordinate);
        let sectors = cluster.iter().flat_map(|x| &x.sectors);
        let sectors: Vec<_> = sectors.map(|x| x.coordinate).collect();
        if sectors.contains(&coordinate) {
            sectors
        } else {
            Vec::new()
        }
    }

    /// Which cluster it belongs to, and how many sectors in there come before this one.
    pub fn place_in_cluster(&self, sector: Hex) -> Option<(ClusterCoordinate, usize)> {
        let cluster = self.cluster_with(sector)?;
        let index = (cluster.sectors.iter()).position(|x| x.coordinate == sector)?;
        Some((cluster.coordinate, index))
    }

    /// Whether this is the sector that always has a star, because it's the largest one of its cluster.
    pub fn is_largest_in_cluster(&self, coordinate: Hex) -> bool {
        let cluster = self.cluster_with(coordinate);
        cluster.is_some_and(|x| x.largest_sector().coordinate == coordinate)
    }

    /// How large this sector is, compared to the ones around it. That's its own cluster, and all the ones next to it, but
    /// without the [largest one](Self::is_largest_in_cluster) of each. There's nothing to decide about those.
    ///
    /// It's [ALL_ARE_SMALLER] if it's larger than all of them, the same but negative if all of them are larger, and 0 if it's
    /// right in the middle. That's also what it is on average, no matter how common every size is: Whenever a sector is
    /// larger than another one, the other one is smaller in return.
    pub fn compare_size(&self, coordinate: Hex) -> i32 {
        let Some(cluster) = self.cluster_with(coordinate) else {
            return 0;
        };
        let Some(sector) = cluster.sector(coordinate) else {
            return 0;
        };
        let (mut result, mut amount) = (0, 0);
        for cluster in cluster.coordinate.range(1).map(|x| self.cluster(x)) {
            let largest = cluster.largest_sector();
            let others = cluster.sectors.iter().filter(|x| *x != largest);
            for other in others.filter(|x| *x != sector) {
                // 1 if the other one is smaller, and -1 if it's larger
                result += sector.size.cmp(&other.size) as i32;
                amount += 1;
            }
        }
        result * ALL_ARE_SMALLER / amount.max(1)
    }

    /// Everything that's at most that far away from the first sector.
    pub fn sectors_within(&self, max_distance: i32) -> impl Iterator<Item = PlacedSector> {
        // Two steps in the grid of the clusters are at least three times as long as their radius. The first sector isn't in the
        // center of its cluster, and neither are the ones we are looking for
        let steps = 2 * max_distance / (3 * self.radius) + 3;
        let clusters = FIRST_CLUSTER.range(steps as u32).map(|x| self.cluster(x));
        let sectors = clusters.flat_map(|x| x.sectors.clone());
        sectors.filter(move |x| x.position.distance_to(MapPosition::default()) <= max_distance)
    }

    /// Everything the gates of this sector lead to, always in the same order. There's always at least one.
    ///
    /// These are either right next to it, or somewhere in the next cluster.
    pub fn connected_sectors(&self, coordinate: Hex) -> Vec<Hex> {
        self.find_connected_sectors(coordinate, |_| true)
    }

    /// Leaves out all additional gates, but these are still enough to get to every other sector.
    pub fn required_connections(&self, coordinate: Hex) -> Vec<Hex> {
        self.find_connected_sectors(coordinate, |x| x.is_required)
    }

    fn find_connected_sectors(
        &self,
        coordinate: Hex,
        filter: impl Fn(&Connection) -> bool,
    ) -> Vec<Hex> {
        let Some(cluster) = self.cluster_with(coordinate) else {
            return Vec::new();
        };
        let connections = self.connections_of(&cluster);
        let connections = (connections.iter()).filter(|x| x.from == coordinate && filter(x));
        connections.map(|x| x.to).collect()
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

    /// Returns the only cluster that might have a sector with this coordinate.
    fn cluster_with(&self, coordinate: Hex) -> Option<Rc<Cluster>> {
        let position = MapPosition::center_of(coordinate + self.offset.0, COORDINATE_RADIUS);
        // The centers aren't exactly in the middle of their cell, so it might also be somewhere around it
        let candidates = position.hexagon(self.radius).range(2);
        let cluster = candidates.min_by_key(|x| self.origin(*x).center.distance_to(position))?;
        Some(self.cluster(cluster))
    }

    fn cluster(&self, coordinate: ClusterCoordinate) -> Rc<Cluster> {
        let create = || Rc::new(self.create_cluster(coordinate));
        self.clusters.get_or_insert_with(coordinate, create)
    }

    fn create_cluster(&self, coordinate: ClusterCoordinate) -> Cluster {
        let (ClusterOrigin { center, .. }, mut rng) = self.create_origin(coordinate);
        let others = coordinate.range(2).filter(|x| *x != coordinate);
        let other_centers: Vec<_> = others.map(|x| self.origin(x).center).collect();
        // All clusters follow this rule, that's what keeps them away from each other: Everything inside of a sector is
        // closer to its own center than to any other one, and there has to be enough space on top of that
        let max_radius = |position: MapPosition| {
            let others = other_centers.iter().map(|x| position.distance_to(*x));
            let to_closest_other = others.min().unwrap_or(i32::MAX);
            (to_closest_other - position.distance_to(center) - MIN_SPACE) / 2
        };

        let max_size = self.settings.max_size as usize;
        let mut min_size = self.settings.min_size as usize;
        if coordinate == FIRST_CLUSTER {
            // There should be everything players need, without having to go anywhere else
            min_size = min_size.max(SECTORS_TO_START_WITH).min(max_size);
        }
        let amount = rng.random_range(min_size..=max_size);
        let is_first = coordinate == FIRST_CLUSTER;
        let mut grow = |mut largest: SectorSize, first_position: MapPosition| {
            let mut size = random_size(&mut rng).min(largest);
            if is_first {
                size = size.max(SectorSize::NORMAL);
            }
            // Clusters are always far enough away from each other for a normal one
            let max_percentage = max_radius(first_position).max(0) as u32;
            let size = size.min(SectorSize::from_percentage(max_percentage));
            let mut growing = GrowingCluster::new(PlacedSector::new(first_position, size));
            if is_first {
                // Everything grows around the star, so there's always a gate from there to the second sector
                largest = largest.min(size);
            }

            while growing.sectors.len() < amount {
                let mut size = random_size(&mut rng).min(largest);
                if is_first && growing.sectors.len() == 1 {
                    // The first stations need enough space
                    size = size.max(SectorSize::NORMAL);
                }
                if !growing.grow(size, max_radius, &mut rng) {
                    break;
                }
            }
            growing
        };

        // Players start in the second one, right next to the first star
        let is_good_enough = |x: &GrowingCluster| {
            let mut important_sectors = x.sectors.iter().take(2);
            let has_enough_space = important_sectors.all(|x| x.size >= SectorSize::NORMAL);
            x.sectors.len() == amount && (has_enough_space || !is_first)
        };
        // Large sectors might take away the space for all the others. If they do it more than once, try it without them
        let mut cluster = grow(SectorSize::LARGEST, center);
        for largest in [
            SectorSize::LARGEST,
            SectorSize::NORMAL,
            SectorSize::SMALLEST,
        ] {
            if !is_good_enough(&cluster) {
                cluster = grow(largest, center);
            }
        }
        // Small cells might not have enough space for two of them unless the center is somewhere in between
        if is_first && !is_good_enough(&cluster) {
            let mut clusters = FIRST_SECTOR_SHIFTS
                .into_iter()
                .map(|(x, y)| grow(SectorSize::SMALLEST, center + MapPosition::new(x, y)));
            cluster = clusters.find(is_good_enough).unwrap_or(cluster);
        }
        let sectors = cluster.sectors.into_iter().map(|x| PlacedSector {
            coordinate: x.coordinate - self.offset.0,
            position: x.position - self.offset.1,
            ..x
        });
        Cluster {
            coordinate,
            sectors: sectors.collect(),
            connections: cluster.connections,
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
        let size = self.radius - MIN_CLUSTER_RADIUS;
        let mut shift = Hex::new(rng.random_range(0..=size), rng.random_range(0..=size));
        if shift.x + shift.y > size {
            // That's in the other half of the square
            shift = Hex::splat(size) - shift;
        }

        let center =
            MapPosition::center_of(coordinate, self.radius) + MapPosition::center_of(shift, 1);
        (ClusterOrigin { center, height }, rng)
    }

    /// All gates in this cluster, both to each other and to other clusters.
    fn connections_of(&self, cluster: &Cluster) -> Rc<Vec<Connection>> {
        let create = || Rc::new(self.create_connections(cluster));
        (self.connections).get_or_insert_with(cluster.coordinate, create)
    }

    fn create_connections(&self, cluster: &Cluster) -> Vec<Connection> {
        let mut result = Vec::new();
        let mut rng = (self.seed).for_sector(cluster.coordinate, RandomNumbersFor::Gates);
        for (j, to) in cluster.sectors.iter().enumerate() {
            for (i, from) in cluster.sectors[..j].iter().enumerate() {
                // Decide it for all of them, no matter how many turn out to be neighbors
                let has_additional_gate = rng.random_bool(self.chance_for_additional_gates);
                let is_required = cluster.connections.contains(&(i, j));
                if is_required || (has_additional_gate && from.is_next_to(to)) {
                    for (from, to) in [(from, to), (to, from)] {
                        result.push(Connection {
                            from: from.coordinate,
                            to: to.coordinate,
                            is_required,
                        });
                    }
                }
            }
        }
        for neighbor in cluster.coordinate.all_neighbors() {
            let is_required = self.is_connection_required(cluster.coordinate, neighbor);
            if is_required || self.has_additional_gate(cluster.coordinate, neighbor) {
                let way = closest_sectors(cluster, &self.cluster(neighbor));
                result.extend(way.map(|(from, to)| Connection {
                    from,
                    to,
                    is_required,
                }));
            }
        }
        // More of the additional gates shouldn't change anything about the others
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
            let distance = own.center.squared_distance_to(neighbor.center);
            // It would be a hub that's connected to everything around it if they didn't try to avoid that
            (*coordinate == FIRST_CLUSTER, distance, neighbor.height)
        });
        way.map(|(coordinate, _)| *coordinate)
    }

    /// Whether there's a gate between two neighbors, even if they don't need it to get anywhere. It doesn't matter which one
    /// of them comes first.
    fn has_additional_gate(&self, from: ClusterCoordinate, to: ClusterCoordinate) -> bool {
        let [first, second] = if (from.x, from.y) < (to.x, to.y) {
            [from, to]
        } else {
            [to, from]
        };
        // The first one decides about everything around it, and always in the same order
        let Some(index) = first.all_neighbors().iter().position(|x| *x == second) else {
            return false;
        };
        let mut rng = (self.seed).for_sector(first, RandomNumbersFor::GatesBetweenClusters);
        let mut decide = || rng.random_bool(self.chance_for_additional_gates);
        for _ in 0..index {
            decide();
        }
        decide()
    }
}

impl PlacedSector {
    fn new(position: MapPosition, size: SectorSize) -> Self {
        Self {
            coordinate: position.hexagon(COORDINATE_RADIUS),
            position,
            size,
        }
    }

    /// How much space there is between their borders. Negative if they overlap, and zero if they touch each other.
    fn space_between(&self, other: &Self) -> i32 {
        self.position.distance_to(other.position) - radius(self.size) - radius(other.size)
    }

    /// How long the part of their borders is where they face each other, no matter how much space there is in between.
    /// Compared to the edge of a normal sector, in percent.
    fn border_between(&self, other: &Self) -> i32 {
        let distances = (other.position - self.position).in_all_directions();
        let mut along_the_border = [0, 0];
        let mut furthest = 0;
        for i in 0..3 {
            if distances[i].abs() > furthest {
                furthest = distances[i].abs();
                along_the_border = [distances[(i + 1) % 3], distances[(i + 2) % 3]];
            }
        }
        let shift = (along_the_border[0] - along_the_border[1]).abs();
        let [own, other] = [self, other].map(|x| radius(x.size));
        // The edges of a hexagon are as long as its radius, and the middle of both of them is where their center is
        ((own + other - shift) / 2).clamp(0, own.min(other))
    }

    fn is_next_to(&self, other: &Self) -> bool {
        self.space_between(other) == 0 && self.border_between(other) >= MIN_BORDER
    }
}

/// A cluster that doesn't have all of its sectors yet. Everyone is as close to the others as possible.
struct GrowingCluster {
    sectors: Vec<PlacedSector>,
    connections: Vec<(usize, usize)>,
}

impl GrowingCluster {
    fn new(center: PlacedSector) -> Self {
        Self {
            sectors: vec![center],
            connections: Vec::new(),
        }
    }

    /// Adds a sector with this size next to one of the others, or a smaller one if there isn't enough space for that.
    /// Returns false if there's no space at all.
    fn grow(
        &mut self,
        size: SectorSize,
        max_radius: impl Fn(MapPosition) -> i32,
        rng: &mut ChaCha8Rng,
    ) -> bool {
        let sizes = [size, size.min(SectorSize::NORMAL), SectorSize::SMALLEST];
        let sector = (sizes.into_iter()).find_map(|x| self.choose_place(x, &max_radius, rng));
        let Some(sector) = sector else {
            return false;
        };
        let neighbors = self.sectors.iter().enumerate();
        let neighbors = neighbors.filter(|(_, x)| x.is_next_to(&sector));
        let neighbor = neighbors.map(|(i, _)| i).choose(rng);
        (self.connections).extend(neighbor.map(|x| (x, self.sectors.len())));
        self.sectors.push(sector);
        true
    }

    /// Chooses one of the best places for a sector with this size. None if there's no space for it.
    fn choose_place(
        &self,
        size: SectorSize,
        max_radius: impl Fn(MapPosition) -> i32,
        rng: &mut ChaCha8Rng,
    ) -> Option<PlacedSector> {
        let places = self.possible_places(size).into_iter();
        let places = places.filter_map(|x| Some((self.rate(&x)?, x)));
        let places = places.filter(|(_, x)| max_radius(x.position) >= radius(size));
        let places: Vec<_> = places.collect();
        let best_rating = places.iter().map(|(rating, _)| *rating).max()?;
        let places = places.iter();
        let places = places.filter(|(rating, _)| rating + ACCEPTABLE_RATING >= best_rating);
        places.choose(rng).map(|(_, x)| *x)
    }

    /// Everywhere a sector with this size would touch one of the others, and either fits exactly into the corner between two
    /// of them, or is right in the middle of an edge. Some of these places are already taken.
    fn possible_places(&self, size: SectorSize) -> Vec<PlacedSector> {
        let mut result = Vec::new();
        let mut add = |position| result.push(PlacedSector::new(position, size));
        for (i, sector) in self.sectors.iter().enumerate() {
            let distance = radius(sector.size) + radius(size);
            let half = distance / 2;
            for direction in 0..3 {
                for sign in [1, -1] {
                    let mut shift = [-half; 3];
                    shift[direction] = distance;
                    shift[(direction + 1) % 3] = half - distance;
                    add(sector.position + MapPosition::new(sign * shift[0], sign * shift[1]));
                }
            }

            for other in &self.sectors[..i] {
                // There'd still be enough space for something in between
                if sector.space_between(other) <= 2 * radius(size) {
                    corners_between(sector, other, size).for_each(&mut add);
                }
            }
        }
        result
    }

    /// The longer the border it shares with the others, the better. Returns None if it's not possible to put it there, or if
    /// there'd be a gap that's so small that nothing else is ever going to fit in there.
    fn rate(&self, sector: &PlacedSector) -> Option<i32> {
        let mut rating = 0;
        let mut has_neighbor = false;
        for other in &self.sectors {
            let space = sector.space_between(other);
            if space < 0 {
                return None;
            }
            let border = sector.border_between(other);
            if space == 0 {
                rating += border;
                has_neighbor |= border >= MIN_BORDER;
            } else if space < 2 * radius(SectorSize::SMALLEST) {
                if border >= MIN_BORDER {
                    return None;
                }
                // It's fine if there's only a small hole between their corners, but it's nicer without any
                rating -= border;
            }
        }
        has_neighbor.then_some(rating)
    }
}

/// All positions at which something with this size touches both sectors at once.
fn corners_between(
    first: &PlacedSector,
    second: &PlacedSector,
    size: SectorSize,
) -> impl Iterator<Item = MapPosition> {
    let [(first, first_distance), (second, second_distance)] =
        [first, second].map(|x| (x.position, radius(x.size) + radius(size)));
    // Something can only touch the edge of a sector if one of its three coordinates has a certain distance to it. If we know
    // that for both sectors, there's only one option for the last one, because they always add up to zero
    let directions = [(0, 1), (0, 2), (1, 0), (1, 2), (2, 0), (2, 1)];
    let edges = [(-1, -1), (-1, 1), (1, -1), (1, 1)];
    let corners = directions.into_iter().flat_map(move |(i, j)| {
        edges.map(|(first_edge, second_edge)| {
            let mut position = [None; 3];
            let x = first.in_all_directions()[i] + first_edge * first_distance;
            let y = second.in_all_directions()[j] + second_edge * second_distance;
            position[i] = Some(x);
            position[j] = Some(y);
            let [x, y, _] = position.map(|coordinate| coordinate.unwrap_or(-x - y));
            MapPosition::new(x, y)
        })
    });
    // The others are beyond the end of these edges
    corners.filter(move |x| {
        x.distance_to(first) == first_distance && x.distance_to(second) == second_distance
    })
}

fn random_size(rng: &mut ChaCha8Rng) -> SectorSize {
    SectorSize::from_percentage(choose_from_ranges(rng, &SECTOR_SIZES))
}

/// How far the edges of a sector are away from its center, see [MapPosition::distance_to].
const fn radius(size: SectorSize) -> i32 {
    size.percentage() as i32
}

/// The shortest way between two clusters. It's the same one in both directions.
fn closest_sectors(from: &Cluster, to: &Cluster) -> Option<(Hex, Hex)> {
    let ways = (from.sectors.iter()).flat_map(|from| to.sectors.iter().map(move |to| (from, to)));
    let way = ways.min_by_key(|(from, to)| {
        let mut both = [from, to].map(|x| (x.coordinate.x, x.coordinate.y));
        both.sort_unstable();
        (
            from.space_between(to),
            from.position.squared_distance_to(to.position),
            both,
        )
    });
    way.map(|(from, to)| (from.coordinate, to.coordinate))
}

#[cfg(test)]
mod test {
    use super::*;
    use rstest::rstest;
    use std::collections::{BTreeMap, HashSet};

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

    fn between(min_size: u32, max_size: u32) -> ClusterSettings {
        ClusterSettings { min_size, max_size }
    }

    #[rstest]
    fn clusters_have_the_right_size(#[values(2, 3, 4, 5, 6, 7, 8)] max_size: u32) {
        for min_size in 2..=max_size {
            let mut amounts = BTreeMap::<u32, u32>::new();
            for_every_map(between(min_size, max_size), |clusters| {
                // The first one has to be large enough for everything players need
                let coordinates = FIRST_CLUSTER.range(4).filter(|x| *x != FIRST_CLUSTER);
                for cluster in coordinates.map(|x| clusters.cluster(x)) {
                    *amounts.entry(cluster.sectors.len() as u32).or_default() += 1;
                }
            });

            assert_eq!(min_size, *amounts.first_key_value().unwrap().0);
            assert_eq!(max_size, *amounts.last_key_value().unwrap().0);
            let total: u32 = amounts.values().sum();
            let expected = total as f32 / (max_size - min_size + 1) as f32;
            for amount in amounts.values() {
                let share = *amount as f32 / expected;
                assert!((0.75..1.25).contains(&share), "{min_size} {amounts:?}");
            }
        }
    }

    /// The first stations need a lot of space, and energy from a star right next to them.
    #[rstest]
    fn players_start_in_a_large_sector_next_to_the_largest_one(
        #[values(between(2, 2), between(3, 6), between(8, 8), between(2, 8))]
        settings: ClusterSettings,
    ) {
        for seed in 0..5000 {
            let seed = UniverseSeed::from_seed(seed);
            let settings = MapSettings {
                clusters: settings,
                ..Default::default()
            };
            let mut rng = seed.for_sector(Hex::ZERO, RandomNumbersFor::Start);
            let clusters = Clusters::new(seed, &settings, &mut rng);
            let size = clusters.sector(Hex::ZERO).unwrap().size;
            assert!(size >= SectorSize::NORMAL);
            assert!(!clusters.is_largest_in_cluster(Hex::ZERO));
            let neighbors = clusters.required_connections(Hex::ZERO);
            let cluster = clusters.sectors_around(Hex::ZERO);
            let mut neighbors = neighbors.iter().filter(|x| cluster.contains(x));
            assert!(neighbors.any(|x| clusters.is_largest_in_cluster(*x)));
        }
    }

    /// Together, they should look like a single large piece of space.
    #[rstest]
    fn there_are_no_gaps_in_clusters(
        #[values(between(2, 2), between(3, 6), between(2, 8), between(8, 8))]
        settings: ClusterSettings,
    ) {
        for_every_map(settings, |clusters| {
            for cluster in FIRST_CLUSTER.range(3).map(|x| clusters.cluster(x)) {
                for (from, to) in &cluster.connections {
                    assert!(cluster.sectors[*from].is_next_to(&cluster.sectors[*to]));
                }
                for (i, sector) in cluster.sectors.iter().enumerate() {
                    for other in &cluster.sectors[..i] {
                        let space = sector.space_between(other);
                        assert!(space >= 0);
                        let is_too_small_for_others = space < 2 * radius(SectorSize::SMALLEST);
                        if is_too_small_for_others && sector.border_between(other) >= MIN_BORDER {
                            assert_eq!(0, space);
                        }
                    }
                }
            }
        });
    }

    #[rstest]
    fn there_is_space_between_clusters(
        #[values(between(2, 2), between(3, 6), between(2, 8), between(8, 8))]
        settings: ClusterSettings,
    ) {
        let mut spaces = Vec::new();
        for_every_map(settings, |clusters| {
            for cluster in FIRST_CLUSTER.range(2).map(|x| clusters.cluster(x)) {
                let others = cluster.coordinate.range(2);
                let others = others.filter(|x| *x != cluster.coordinate);
                for other in others.map(|x| clusters.cluster(x)) {
                    let other_sectors = other.sectors.iter();
                    let space = other_sectors
                        .flat_map(|x| cluster.sectors.iter().map(move |y| x.space_between(y)));
                    let space = space.min().unwrap();
                    assert!(space >= MIN_SPACE);
                    if clusters.is_connection_required(cluster.coordinate, other.coordinate) {
                        spaces.push(space);
                    }
                }
            }
        });
        // A normal sector would fit in there most of the time, no matter how large the clusters are
        let average = spaces.iter().sum::<i32>() / spaces.len() as i32;
        assert!((225..=285).contains(&average), "{average}");
    }

    /// The coordinates of a sector don't say exactly where it is, so it's not that obvious which cluster it belongs to.
    #[rstest]
    fn finds_every_sector(
        #[values(between(2, 2), between(3, 6), between(2, 8), between(8, 8))]
        settings: ClusterSettings,
    ) {
        for_every_map(settings, |clusters| {
            let first_sector = clusters.sector(Hex::ZERO).unwrap();
            assert_eq!(MapPosition::default(), first_sector.position);

            let sectors = SAMPLE_CLUSTERS.range(2).map(|x| clusters.cluster(x));
            for sector in sectors.flat_map(|x| x.sectors.clone()) {
                assert_eq!(Some(sector), clusters.sector(sector.coordinate));
            }
        });
    }

    #[rstest]
    fn finds_everything_around_the_start(
        #[values(between(2, 2), between(3, 6), between(2, 8), between(8, 8))]
        settings: ClusterSettings,
    ) {
        for_every_map(settings, |clusters| {
            let sectors = FIRST_CLUSTER.range(8).map(|x| clusters.cluster(x));
            let sectors: Vec<_> = sectors.flat_map(|x| x.sectors.clone()).collect();
            for distance in [0, 500, 2000] {
                let is_close =
                    |x: &&PlacedSector| x.position.distance_to(MapPosition::default()) <= distance;
                let expected: HashSet<_> = (sectors.iter().filter(is_close))
                    .map(|x| x.coordinate)
                    .collect();
                let actual: Vec<_> = clusters.sectors_within(distance).collect();
                assert_eq!(expected.len(), actual.len());
                assert!(actual.iter().all(|x| expected.contains(&x.coordinate)));
            }
        });
    }
}
