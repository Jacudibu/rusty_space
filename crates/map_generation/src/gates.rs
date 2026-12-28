use crate::MapGenerator;
use crate::sectors::SectorKind;
use crate::star_systems::ORBITS;
use bevy::prelude::Vec2;
use common::constants::GOODS_TO_OPEN_A_GATE;
use common::types::local_hex_position::LocalHexPosition;
use common::types::map_settings::{CircularConnections, MapSettings};
use common::types::persistent_entity_id::NextPersistentIds;
use common::types::polar_coordinates::PolarCoordinates;
use common::types::universe_seed::{RandomNumbersFor, UniverseSeed};
use game_data::ItemId;
use hexx::Hex;
use persistence::data::GateSaveData;
use rand::prelude::IndexedRandom;
use rand::{Rng, RngExt};
use std::ops::Range;
use universe_builder::gate_builder::{closed_gate, open_gate};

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

    pub fn closed(&self, ids: &mut NextPersistentIds, settings: &MapSettings) -> GateSaveData {
        let goods = goods_to_open_a_gate(settings);
        closed_gate(ids.gate(), self.position.clone(), goods)
    }
}

/// There's always at least one of each, no matter how cheap they are.
pub fn goods_to_open_a_gate(settings: &MapSettings) -> [(ItemId, u32); GOODS_TO_OPEN_A_GATE.len()] {
    GOODS_TO_OPEN_A_GATE.map(|(item, amount)| (item, settings.gate_cost.of(amount).max(1)))
}

/// Everyone has three neighbors on average for which nobody else has to decide whether there's a gate. One of them is
/// always connected, as that's the way back to the start. Every gate has a counterpart, so all of that counts twice.
pub fn average_gates_per_sector(connections: CircularConnections) -> f64 {
    2.0 + 4.0 * connections.chance()
}

impl MapGenerator<'_> {
    /// All gates inside this sector, always in the same order.
    pub fn gates_of(&self, sector: Hex) -> Vec<PlannedGate> {
        self.connected_neighbors(sector)
            .map(|neighbor| self.gate(sector, neighbor))
            .collect()
    }

    /// All neighbors for which there is a gate. There's always at least one.
    pub fn connected_neighbors(&self, sector: Hex) -> impl Iterator<Item = Hex> {
        let circular_connections = self.settings.circular_connections;
        let connections = Connections::of(&self.seed, circular_connections, sector);
        sector.all_neighbors().into_iter().filter(move |neighbor| {
            connections.contain(*neighbor)
                || Connections::of(&self.seed, circular_connections, *neighbor).contain(sector)
                || self.starting_area.is_connected(sector, *neighbor)
        })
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

/// Every sector decides about some of the gates to its neighbors, so both sides always agree on it.
struct Connections {
    /// The way back to the start. If every sector has one of these, there's a path between all of them.
    /// There's also always another gate to open, as the map would be endless otherwise.
    to_start: Option<Hex>,
    /// All of these turn branches into loops.
    circular: [Option<Hex>; 3],
}

impl Connections {
    fn of(seed: &UniverseSeed, circular_connections: CircularConnections, sector: Hex) -> Self {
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
        let chance = circular_connections.chance();
        let circular = std::array::from_fn(|i| rng.random_bool(chance).then_some(neighbors[i]));

        Self { to_start, circular }
    }

    fn contain(&self, sector: Hex) -> bool {
        self.to_start == Some(sector) || self.circular.contains(&Some(sector))
    }
}
