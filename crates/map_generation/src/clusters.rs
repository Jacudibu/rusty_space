//! Sectors come in small groups, with nothing but empty space in between. That makes it easier to recognize where you are.

use bevy::platform::collections::HashMap;
use common::types::map_settings::{ClusterSettings, MapSettings};
use common::types::universe_seed::{RandomNumbersFor, UniverseSeed};
use hexx::Hex;
use rand::prelude::IndexedRandom;
use rand::rngs::ChaCha8Rng;
use rand::{Rng, RngExt};
use std::cell::RefCell;
use std::rc::Rc;

/// Clusters have a hexagonal grid of their own, with cells that are a lot larger than a sector. Two neighbors in there
/// aren't right next to each other, there's always some space in between.
type ClusterCoordinate = Hex;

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
    sectors: Vec<Hex>,
    /// Just enough of them to get from every sector to all the other ones.
    connections: Vec<(Hex, Hex)>,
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

        // That's what it would be if all of them were hexagons
        let average_diameter = ((4 * size - 1) as f32 / 3.0).sqrt().round() as i32;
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

        // Any of them could be the first one. The center usually has more neighbors than the others
        let first_sector = result.cluster(FIRST_CLUSTER).sectors.choose(rng).copied();
        // Nothing we know so far is still in the right place after that
        Self {
            offset: -first_sector.unwrap_or_default(),
            origins: Default::default(),
            clusters: Default::default(),
            connections: Default::default(),
            ..result
        }
    }

    /// Returns false if there's only empty space.
    pub fn has_sector(&self, coordinate: Hex) -> bool {
        self.cluster_around(coordinate).is_some()
    }

    /// Everything the gates of this sector lead to, always in the same order. There's always at least one.
    ///
    /// That's either right next to it, or somewhere in the next cluster.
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

    /// The cluster that has a sector at this position.
    fn cluster_around(&self, sector: Hex) -> Option<Rc<Cluster>> {
        let position = sector - self.offset;
        let [x, y] = [position.x, position.y].map(|x| x.div_euclid(self.spacing));
        // The centers aren't exactly in the middle of their cell, so it might also be somewhere around it
        let candidates = ClusterCoordinate::new(x, y).range(2);
        let closest = candidates.min_by_key(|x| self.origin(*x).center.distance_to(sector))?;
        let cluster = self.cluster(closest);
        cluster.sectors.contains(&sector).then_some(cluster)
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
        // All clusters follow this rule, that's what keeps them away from each other. If there's enough space for a
        // sector, that's also the case for everything on the way there, so nothing is unreachable.
        let has_space = |sector: Hex| {
            let min_distance = sector.distance_to(center) + self.settings.distance as i32 + 1;
            let mut others = other_centers.iter();
            others.all(|x| sector.distance_to(*x) >= min_distance)
        };

        let size = rng.random_range(1..=2 * self.settings.size as usize - 1);
        let mut sectors = vec![center];
        let mut connections = Vec::new();
        while sectors.len() < size {
            let neighbors = |x: Hex| x.all_neighbors().into_iter().filter(|x| has_space(*x));
            let Some(way) = choose_new_way(&sectors, neighbors, &mut rng) else {
                break;
            };
            connections.push(way);
            sectors.push(way.1);
        }
        Cluster {
            coordinate,
            sectors,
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
            let neighbors = from.all_neighbors().into_iter();
            let neighbors = neighbors.filter(|to| {
                cluster.sectors.contains(to)
                    && (cluster.connections.contains(&(*from, *to))
                        || cluster.connections.contains(&(*to, *from))
                        || self.is_circular(*from, *to, RandomNumbersFor::Gates))
            });
            result.extend(neighbors.map(|to| (*from, to)));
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
        // Everyone decides about three of their neighbors, and the others decide about them
        let decision = |from: Hex, to: Hex| {
            let mut neighbors = from.all_neighbors().into_iter().take(3);
            let index = neighbors.position(|x| x == to)?;
            let mut rng = self.seed.for_sector(from, numbers);
            let decisions: [_; 3] =
                std::array::from_fn(|_| rng.random_bool(self.chance_for_circular_connections));
            Some(decisions[index])
        };
        decision(from, to).or_else(|| decision(to, from)) == Some(true)
    }
}

/// Chooses a way from one of these sectors to another one that isn't a part of them yet.
pub(crate) fn choose_new_way<T: IntoIterator<Item = Hex>>(
    sectors: &[Hex],
    neighbors: impl Fn(Hex) -> T,
    rng: &mut ChaCha8Rng,
) -> Option<(Hex, Hex)> {
    let mut ways = Vec::new();
    for from in sectors {
        let new_neighbors = neighbors(*from).into_iter();
        let new_neighbors = new_neighbors.filter(|x| !sectors.contains(x));
        ways.extend(new_neighbors.map(|to| (*from, to)));
    }
    ways.choose(rng).copied()
}

/// The shortest way between two clusters. It's the same one in both directions.
fn closest_sectors(from: &Cluster, to: &Cluster) -> Option<(Hex, Hex)> {
    let ways = (from.sectors.iter()).flat_map(|from| to.sectors.iter().map(|to| (*from, *to)));
    ways.min_by_key(|(from, to)| {
        let mut both = [from, to].map(|x| (x.x, x.y));
        both.sort_unstable();
        (squared_distance(*from, *to), both)
    })
}

/// How far they'd be away from each other on a screen. That's not the same as the amount of sectors in between.
fn squared_distance(from: Hex, to: Hex) -> i32 {
    let Hex { x, y } = to - from;
    x * x + x * y + y * y
}
