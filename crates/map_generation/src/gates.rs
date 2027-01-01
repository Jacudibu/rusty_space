use crate::MapGenerator;
use crate::sectors::SectorPlan;
use common::constants::SECTOR_INCIRCLE_RADIUS;
use common::types::local_hex_position::LocalHexPosition;
use common::types::map_position::MapPosition;
use common::types::persistent_entity_id::NextPersistentIds;
use common::types::polar_coordinates::PolarCoordinates;
use common::types::sector_size::SectorSize;
use common::types::universe_seed::RandomNumbersFor;
use game_data::ItemId;
use hexx::Hex;
use persistence::data::GateSaveData;
use rand::RngExt;
use std::ops::Range;
use universe_builder::gate_builder::{closed_gate, open_gate};

/// How far gates are away from the center of a sector with a normal size if they don't orbit around it.
const DISTANCE_TO_CENTER: Range<f32> = 340.0..380.0;
/// They are usually where the next sector is, give or take some degrees.
const ANGLE_VARIATION: Range<f32> = -15.0..15.0;
/// Together with their [distance to the center](DISTANCE_TO_CENTER), this leaves enough space to build something in between.
/// Only counts if they don't orbit around it.
const MIN_ANGLE_BETWEEN_GATES: f32 = 30.0;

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

    pub fn closed(&self, ids: &mut NextPersistentIds, goods: Vec<(ItemId, u32)>) -> GateSaveData {
        closed_gate(ids.gate(), self.position.clone(), goods)
    }

    /// Closed if there are any [goods](MapGenerator::goods_to_open) to open it.
    pub fn build(
        &self,
        ids: &mut NextPersistentIds,
        goods: Option<Vec<(ItemId, u32)>>,
    ) -> GateSaveData {
        match goods {
            Some(goods) => self.closed(ids, goods),
            None => self.open(ids),
        }
    }
}

impl MapGenerator<'_> {
    /// Returns false if there's nothing but empty space in between the [clusters](common::types::map_settings::ClusterSettings).
    pub fn has_sector(&self, coordinate: Hex) -> bool {
        self.clusters.sector(coordinate).is_some()
    }

    /// All sectors in the same cluster, including this one. That's not always the same as
    /// [Self::sectors_behind].
    ///
    /// Always returns something, just like [Self::size_of].
    pub fn cluster_of(&self, sector: Hex) -> Vec<Hex> {
        let sectors = self.clusters.sectors_around(sector);
        if sectors.is_empty() {
            vec![sector]
        } else {
            sectors
        }
    }

    /// Everything players get to by opening a gate that leads to this sector, without having to open another one. So these
    /// sectors are always created together.
    ///
    /// That's an entire [cluster](Self::cluster_of), except for the first one: The [first sector](Self::home) is already there,
    /// and might have been the only connection between all the others.
    pub fn sectors_behind(&self, sector: Hex) -> Vec<Hex> {
        let mut reachable = vec![sector];
        let mut next = 0;
        while let Some(from) = reachable.get(next).copied() {
            next += 1;
            for to in self.connected_sectors(from) {
                if !reachable.contains(&to) && self.distance_of_gate(from, to).is_none() {
                    reachable.push(to);
                }
            }
        }
        reachable
    }

    /// Everything that's at most that far away from the center of the map in global space. Doesn't miss anything, but there
    /// might be some more sectors around it.
    pub fn sectors_within(&self, radius: f32) -> impl Iterator<Item = Hex> {
        const STEP: f32 = SECTOR_INCIRCLE_RADIUS / SectorSize::NORMAL.percentage() as f32;
        let sectors = self.clusters.sectors_within((radius / STEP).ceil() as i32);
        sectors.map(|x| x.coordinate)
    }

    /// Also works if there isn't any sector, as there might be a gate that leads there in the universe of an older version.
    pub fn size_of(&self, sector: Hex) -> SectorSize {
        let sector = self.clusters.sector(sector);
        sector.map(|x| x.size).unwrap_or_default()
    }

    /// Its coordinates aren't enough to know where it is. Always returns something, just like [Self::size_of].
    pub fn position_of(&self, sector: Hex) -> MapPosition {
        let position = self.clusters.sector(sector).map(|x| x.position);
        position.unwrap_or_else(|| sector.into())
    }

    /// Everything the gates of this sector lead to, no matter whether they are open. There's always at least one.
    ///
    /// These sectors are either right next to it, or somewhere in the next cluster.
    pub fn connected_sectors(&self, sector: Hex) -> Vec<Hex> {
        self.clusters.connected_sectors(sector)
    }

    /// Everything counts twice because there's a gate on both sides. It'd be 2.0 if there weren't any additional gates, see
    /// [GateFrequency](common::types::map_settings::GateFrequency).
    pub fn average_gates_per_sector(&self) -> f32 {
        self.clusters.average_gates_per_sector()
    }

    /// All gates inside this sector, always in the same order.
    pub fn gates_of(&self, sector: Hex) -> Vec<PlannedGate> {
        self.plan_gates(sector, &self.connected_sectors(sector))
    }

    /// The gate that leads from one sector to another one, even if there usually isn't any.
    pub fn gate(&self, sector: Hex, leads_to: Hex) -> PlannedGate {
        let mut connected_sectors = self.connected_sectors(sector);
        if !connected_sectors.contains(&leads_to) {
            connected_sectors.push(leads_to);
        }
        let mut gates = self.plan_gates(sector, &connected_sectors).into_iter();
        let gate = gates.find(|x| x.leads_to == leads_to);
        gate.expect("There should be one for every connected sector")
    }

    fn plan_gates(&self, sector: Hex, connected_sectors: &[Hex]) -> Vec<PlannedGate> {
        let mut rng = (self.seed).for_sector(sector, RandomNumbersFor::GatePositions);
        let size = self.size_of(sector);
        let center_of = |x| self.layout.to_global_position(self.position_of(x));
        let center = center_of(sector);
        let mut gates: Vec<_> = (connected_sectors.iter())
            .map(|leads_to| {
                let direction = center_of(*leads_to) - center;
                let mut position = PolarCoordinates::from_cartesian(&direction);
                position.angle += rng.random_range(ANGLE_VARIATION);
                position.radial_distance = rng.random_range(DISTANCE_TO_CENTER) * size.scale();
                (*leads_to, position)
            })
            .collect();
        gates.sort_by(|(_, a), (_, b)| a.angle.total_cmp(&b.angle));
        push_apart(gates.iter_mut().map(|(_, x)| &mut x.angle).collect());

        if let SectorPlan::StarSystem(system) = self.plan_without_ores(sector) {
            // They'd start to move right away, so it's fine if they don't exactly face the next sector
            let angles = gates.iter().map(|(_, x)| x.angle);
            let positions = system.places_for_gates(angles, &mut rng);
            for ((_, position), new_position) in gates.iter_mut().zip(positions) {
                *position = new_position;
            }
        }
        let gates = gates.into_iter().map(|(leads_to, position)| PlannedGate {
            position: LocalHexPosition::from_polar(sector, position),
            leads_to,
        });
        gates.collect()
    }
}

/// Some gates lead into almost the same direction. The angles need to be sorted.
fn push_apart(mut angles: Vec<&mut f32>) {
    // There's more than enough space for all of them, so that's a lot more often than required
    for _ in 0..100 {
        for i in 0..angles.len() {
            let next = (i + 1) % angles.len();
            let full_circle = if next == 0 { 360.0 } else { 0.0 };
            let angle_between = *angles[next] + full_circle - *angles[i];
            let missing = (MIN_ANGLE_BETWEEN_GATES - angle_between).max(0.0);
            *angles[i] -= missing / 2.0;
            *angles[next] += missing / 2.0;
        }
    }
}
