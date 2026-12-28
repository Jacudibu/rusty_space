use crate::MapGenerator;
use crate::sectors::SectorKind;
use crate::star_systems::ORBITS;
use crate::start::StartingArea;
use bevy::prelude::Vec2;
use common::constants::GOODS_TO_OPEN_A_GATE;
use common::types::local_hex_position::LocalHexPosition;
use common::types::persistent_entity_id::NextPersistentIds;
use common::types::polar_coordinates::PolarCoordinates;
use common::types::universe_seed::{RandomNumbersFor, UniverseSeed};
use hexx::Hex;
use persistence::data::GateSaveData;
use rand::prelude::IndexedRandom;
use rand::{Rng, RngExt};
use std::ops::Range;
use universe_builder::gate_builder::{closed_gate, open_gate};

/// The chance for a gate between two neighbors that would also be connected without it.
/// These are what turns dead ends into loops.
const SHORTCUT_CHANCE: f64 = 0.1;

/// How far gates are away from the center if they don't orbit around it.
const DISTANCE_TO_CENTER: Range<f32> = 340.0..400.0;
/// They are usually where the next sector is, give or take some degrees.
const ANGLE_VARIATION: Range<f32> = -15.0..15.0;

/// A gate that belongs into a sector, no matter whether it's already there.
#[derive(Clone, Debug, PartialEq)]
pub struct PlannedGate {
    pub position: LocalHexPosition,
    pub leads_to: Hex,
}

impl PlannedGate {
    pub fn open(&self, ids: &mut NextPersistentIds) -> GateSaveData {
        open_gate(ids.gate(), self.position.clone())
    }

    pub fn closed(&self, ids: &mut NextPersistentIds) -> GateSaveData {
        closed_gate(ids.gate(), self.position.clone(), GOODS_TO_OPEN_A_GATE)
    }
}

impl MapGenerator<'_> {
    /// All gates inside this sector, always in the same order.
    pub fn gates_of(&self, sector: Hex) -> Vec<PlannedGate> {
        connected_neighbors(&self.seed, sector)
            .map(|neighbor| self.gate(sector, neighbor))
            .collect()
    }

    /// The gate that leads from one sector to one of its neighbors.
    pub fn gate(&self, sector: Hex, neighbor: Hex) -> PlannedGate {
        let position = self.gate_position(sector, neighbor);
        PlannedGate {
            position: LocalHexPosition::new(sector, position),
            leads_to: neighbor,
        }
    }

    fn gate_position(&self, sector: Hex, neighbor: Hex) -> Vec2 {
        let layout = &self.layout.hex_layout;
        let direction = layout.hex_to_world_pos(neighbor) - layout.hex_to_world_pos(sector);
        let angle = PolarCoordinates::from_cartesian(&direction).angle;

        if self.kind_of(sector) == SectorKind::StarSystem {
            // All of them move at the same speed, so nothing else fits on this orbit unless it's right in between
            return PolarCoordinates::new(ORBITS[2], angle).to_cartesian();
        }

        // Every neighbor has its own numbers, so it doesn't matter which other gates there are
        let mut rng = self
            .seed
            .for_sector(sector, RandomNumbersFor::GatePositions);
        let mut position = PolarCoordinates::new(0.0, 0.0);
        for hex in sector.all_neighbors() {
            let distance = rng.random_range(DISTANCE_TO_CENTER);
            let variation = rng.random_range(ANGLE_VARIATION);
            if hex == neighbor {
                position = PolarCoordinates::new(distance, angle + variation);
            }
        }
        position.to_cartesian()
    }
}

/// All neighbors for which there is a gate. There's always at least one.
fn connected_neighbors(seed: &UniverseSeed, sector: Hex) -> impl Iterator<Item = Hex> {
    let starting_area = StartingArea::of(seed);
    let connections = Connections::of(seed, sector);
    sector.all_neighbors().into_iter().filter(move |neighbor| {
        connections.contain(*neighbor)
            || Connections::of(seed, *neighbor).contain(sector)
            || starting_area.is_connected(sector, *neighbor)
    })
}

/// Every sector decides about some of the gates to its neighbors, so both sides always agree on it.
struct Connections {
    /// The way back to the start. If every sector has one of these, there's a path between all of them.
    /// There's also always another gate to open, as the map would be endless otherwise.
    to_start: Option<Hex>,
    shortcuts: [Option<Hex>; 3],
}

impl Connections {
    fn of(seed: &UniverseSeed, sector: Hex) -> Self {
        let mut rng = seed.for_sector(sector, RandomNumbersFor::Gates);

        let neighbors = sector.all_neighbors();
        let distance = sector.length();
        let closer_to_start: Vec<_> = (neighbors.into_iter())
            .filter(|x| x.length() < distance)
            .collect();
        let to_start = closer_to_start.choose(&mut rng).copied();
        if to_start.is_none() {
            // Nothing else should change just because this is where everything starts
            rng.next_u32();
        }

        // The other three are up to our neighbors
        let shortcuts = std::array::from_fn(|i| {
            let has_shortcut = rng.random_bool(SHORTCUT_CHANCE);
            has_shortcut.then_some(neighbors[i])
        });

        Self {
            to_start,
            shortcuts,
        }
    }

    fn contain(&self, sector: Hex) -> bool {
        self.to_start == Some(sector) || self.shortcuts.contains(&Some(sector))
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use std::collections::{HashSet, VecDeque};

    const SEEDS: Range<u64> = 0..50;

    #[test]
    fn both_sides_agree_on_gates() {
        for seed in SEEDS.map(UniverseSeed::from_seed) {
            for sector in Hex::ZERO.range(6) {
                for neighbor in connected_neighbors(&seed, sector) {
                    let mut other_side = connected_neighbors(&seed, neighbor);
                    assert!(other_side.any(|x| x == sector), "{seed} {sector:?}");
                }
            }
        }
    }

    /// The way there never leads further away from the start than the sector itself, so looking at a part of the map is enough.
    #[test]
    fn there_is_a_way_to_every_sector() {
        const RADIUS: u32 = 10;
        for seed in SEEDS.map(UniverseSeed::from_seed) {
            let mut found = HashSet::from([Hex::ZERO]);
            let mut open = VecDeque::from([Hex::ZERO]);
            while let Some(sector) = open.pop_front() {
                for neighbor in connected_neighbors(&seed, sector) {
                    if neighbor.ulength() <= RADIUS && found.insert(neighbor) {
                        open.push_back(neighbor);
                    }
                }
            }
            assert_eq!(Hex::ZERO.range(RADIUS).count(), found.len(), "{seed}");
        }
    }

    /// There need to be choke points, dead ends, and sectors with lots of ways to choose from.
    #[test]
    fn amount_of_gates_varies() {
        let mut sectors_with_gates = [0; 7];
        for seed in SEEDS.map(UniverseSeed::from_seed) {
            for sector in Hex::ZERO.range(6) {
                sectors_with_gates[connected_neighbors(&seed, sector).count()] += 1;
            }
        }

        let total: usize = sectors_with_gates.iter().sum();
        let share = |amount: usize| sectors_with_gates[amount] as f32 / total as f32;
        assert_eq!(0.0, share(0));
        assert!((0.1..0.3).contains(&share(1)), "{sectors_with_gates:?}");
        assert!((0.2..0.4).contains(&share(2)), "{sectors_with_gates:?}");
        assert!((0.2..0.4).contains(&share(3)), "{sectors_with_gates:?}");
        assert!(share(5) + share(6) > 0.01, "{sectors_with_gates:?}");
    }
}
