//! Finds out whom a gun or a ship should attack, without looking at every single enemy.
//!
//! How attractive a target is only depends on its distance, its size, and whether it has a shield. So everyone who has the last
//! two in common ends up in the same grid, and it's enough to look at the closest ones in each of them. The result is always
//! exactly the same as if everybody had been compared.

use crate::combat;
use crate::components::Health;
use crate::session_data::Wars;
use crate::session_data::ship_configs::{FiringArc, GunStats};
use crate::simulation_time::CurrentSimulationTimestamp;
use crate::types::entity_wrappers::{SectorEntity, ShipEntity};
use crate::types::persistent_entity_id::{PersistentFactionId, PersistentShipId};
use crate::types::sector_position::SectorPosition;
use bevy::ecs::entity::EntityHashMap;
use bevy::math::Vec2;
use bevy::prelude::Entity;
use game_data::ShipSize;
use std::collections::BTreeMap;

/// Cells further away than this are never skipped by accident, no matter how their distance has been rounded.
const TOLERANCE: f32 = 0.1;
const SHIPS_PER_CELL: f32 = 2.0;
const MAX_CELLS_PER_AXIS: f32 = 64.0;

/// Everyone who can be attacked right now. Only valid for a single tick, because all of them are moving.
#[derive(Default)]
pub struct EnemySearch {
    sectors: EntityHashMap<BTreeMap<PersistentFactionId, Vec<Grid>>>,
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Target {
    pub entity: ShipEntity,
    id: PersistentShipId,
    position: Vec2,
}

impl EnemySearch {
    /// # Arguments
    /// - `ships`: Nobody who can't be reached, for example because they are docked.
    /// - `others`: Everyone else who might look for enemies, and where they are. Nobody finds those.
    pub fn new<'a>(
        ships: impl Iterator<
            Item = (
                ShipEntity,
                PersistentShipId,
                PersistentFactionId,
                &'a SectorPosition,
                &'a Health,
            ),
        >,
        others: impl Iterator<Item = (PersistentFactionId, SectorEntity)>,
        now: CurrentSimulationTimestamp,
    ) -> Self {
        type Kind = (ShipSize, bool);
        type Fleets = BTreeMap<PersistentFactionId, BTreeMap<Kind, Vec<Target>>>;

        let mut sectors = EntityHashMap::<Fleets>::default();
        for (entity, id, faction, position, health) in ships {
            let sector = sectors.entry(position.sector.into()).or_default();
            let kind = (health.size(), health.shield(now) > 0);
            let ships = sector.entry(faction).or_default().entry(kind).or_default();
            ships.push(Target {
                entity,
                id,
                position: position.local_position,
            });
        }

        for (faction, sector) in others {
            let sector = sectors.entry(sector.into()).or_default();
            sector.entry(faction).or_default();
        }

        // Everyone in all the other ones is on the same side
        let contested = sectors.into_iter().filter(|(_, x)| x.len() > 1);
        let sectors = contested.map(|(sector, fleets)| {
            let fleets = fleets.into_iter().map(|(faction, ships)| {
                let grids = ships
                    .into_iter()
                    .map(|((size, has_shield), ships)| Grid::new(size, has_shield, ships));
                (faction, grids.collect())
            });
            (sector, fleets.collect())
        });
        Self {
            sectors: sectors.collect(),
        }
    }

    fn enemies_of(
        &self,
        faction: PersistentFactionId,
        sector: SectorEntity,
        wars: &Wars,
    ) -> impl Iterator<Item = &Grid> {
        let fleets = self
            .sectors
            .get(&Entity::from(sector))
            .into_iter()
            .flatten();
        let enemies = fleets.filter(move |(other, _)| wars.are_enemies(faction, **other));
        enemies.flat_map(|(_, grids)| grids)
    }

    #[must_use]
    pub fn has_enemies(
        &self,
        faction: PersistentFactionId,
        sector: SectorEntity,
        wars: &Wars,
    ) -> bool {
        self.enemies_of(faction, sector, wars).next().is_some()
    }

    /// The best target for a single gun, but only among those it's able to hit right now.
    ///
    /// # Arguments
    /// - `forward`: Where the ship is facing.
    #[must_use]
    pub fn best_target_in_reach(
        &self,
        faction: PersistentFactionId,
        position: &SectorPosition,
        forward: Vec2,
        gun: &GunStats,
        wars: &Wars,
    ) -> Option<ShipEntity> {
        let mut search = Search {
            position: position.local_position,
            forward,
            gun: Some(gun),
            best: None,
        };
        for grid in self.enemies_of(faction, position.sector, wars) {
            search.look_inside(grid, combat::damage_of([gun], grid.size, grid.has_shield));
        }
        search.best.map(|(_, x)| x.entity)
    }

    /// The best target for all of these guns together. It doesn't have to be in range yet.
    #[must_use]
    pub fn best_target(
        &self,
        faction: PersistentFactionId,
        position: &SectorPosition,
        guns: &[&GunStats],
        wars: &Wars,
    ) -> Option<ShipEntity> {
        let mut search = Search {
            position: position.local_position,
            forward: Vec2::ZERO,
            gun: None,
            best: None,
        };
        for grid in self.enemies_of(faction, position.sector, wars) {
            let guns = guns.iter().copied();
            search.look_inside(grid, combat::damage_of(guns, grid.size, grid.has_shield));
        }
        search.best.map(|(_, x)| x.entity)
    }
}

/// Ships that take the same damage. The cells are squares, and just large enough for a couple of ships.
struct Grid {
    size: ShipSize,
    has_shield: bool,
    min: Vec2,
    cell_size: f32,
    columns: i32,
    rows: i32,
    /// Sorted by the cell they are in.
    targets: Vec<Target>,
    /// The index of the first target in every cell, and the total amount at the end.
    first_targets: Vec<u32>,
}

impl Grid {
    fn new(size: ShipSize, has_shield: bool, ships: Vec<Target>) -> Self {
        let positions = || ships.iter().map(|x| x.position);
        let min = positions().reduce(Vec2::min).unwrap_or_default();
        let max = positions().reduce(Vec2::max).unwrap_or_default();
        let extent = max - min;
        let cells = (ships.len() as f32 / SHIPS_PER_CELL).max(1.0);
        let cell_size = (extent.x * extent.y / cells)
            .sqrt()
            .max(extent.max_element() / MAX_CELLS_PER_AXIS)
            .max(1.0);
        let [columns, rows] = [extent.x, extent.y].map(|x| (x / cell_size) as i32 + 1);

        let mut result = Self {
            size,
            has_shield,
            min,
            cell_size,
            columns,
            rows,
            targets: Vec::new(),
            first_targets: Vec::new(),
        };
        let mut targets = ships;
        let cell_of = |target: &Target| {
            let (column, row) = result.cell_at(target.position);
            let (column, row) = (column.clamp(0, columns - 1), row.clamp(0, rows - 1));
            (row * columns + column) as usize
        };
        targets.sort_unstable_by_key(|x| (cell_of(x), x.id));
        let mut first_targets = vec![0; (columns * rows) as usize + 1];
        for target in &targets {
            first_targets[cell_of(target) + 1] += 1;
        }
        for i in 1..first_targets.len() {
            first_targets[i] += first_targets[i - 1];
        }
        result.targets = targets;
        result.first_targets = first_targets;
        result
    }

    /// Might also be outside of the grid.
    fn cell_at(&self, position: Vec2) -> (i32, i32) {
        let cell = ((position - self.min) / self.cell_size).floor();
        (cell.x as i32, cell.y as i32)
    }

    fn targets_in(&self, column: i32, row: i32) -> &[Target] {
        let cell = (row * self.columns + column) as usize;
        let range = self.first_targets[cell] as usize..self.first_targets[cell + 1] as usize;
        &self.targets[range]
    }
}

struct Search<'a> {
    position: Vec2,
    forward: Vec2,
    /// Only those within its range and arc count. None if it doesn't matter.
    gun: Option<&'a GunStats>,
    best: Option<(f32, Target)>,
}

impl Search<'_> {
    /// Starts with the closest cells, and stops as soon as none of the others could possibly be better.
    fn look_inside(&mut self, grid: &Grid, damage: f32) {
        let (column, row) = grid.cell_at(self.position);
        let (last_column, last_row) = (grid.columns - 1, grid.rows - 1);
        // How many cells the grid is away, and how many rings around the ship it takes to cover all of it
        let distance_to = |x: i32, last: i32| (-x).max(x - last).max(0);
        let first_ring = distance_to(column, last_column).max(distance_to(row, last_row));
        let last_ring = (column.max(last_column - column)).max(row.max(last_row - row));

        for ring in first_ring..=last_ring {
            if !self.is_worth_a_look((ring - 1) as f32 * grid.cell_size, damage) {
                return;
            }
            let (left, right) = (column - ring, column + ring);
            let (bottom, top) = (row - ring, row + ring);
            for y in bottom.max(0)..=top.min(last_row) {
                let is_edge = y == bottom || y == top;
                if is_edge {
                    for x in left.max(0)..=right.min(last_column) {
                        self.look_inside_cell(grid, x, y, damage);
                    }
                    continue;
                }
                for x in [left, right] {
                    if (0..=last_column).contains(&x) {
                        self.look_inside_cell(grid, x, y, damage);
                    }
                }
            }
        }
    }

    fn look_inside_cell(&mut self, grid: &Grid, column: i32, row: i32, damage: f32) {
        let targets = grid.targets_in(column, row);
        if targets.is_empty() {
            return;
        }
        let half = Vec2::splat(grid.cell_size / 2.0);
        let center = grid.min + Vec2::new(column as f32, row as f32) * grid.cell_size + half;
        let to_center = center - self.position;
        let distance = (to_center.abs() - half).max(Vec2::ZERO).length();
        if !self.is_worth_a_look(distance, damage) {
            return;
        }
        let radius = half.length() + TOLERANCE;
        let arc = self.gun.and_then(|x| x.arc.as_ref());
        if arc.is_some_and(|x| !x.might_contain(self.forward, to_center, radius)) {
            return;
        }

        for target in targets {
            let delta = target.position - self.position;
            if (self.gun).is_some_and(|x| !x.reaches(self.forward, delta)) {
                continue;
            }
            let rating = combat::attractiveness(damage, delta.length());
            // Everyone has to come to the same conclusion, so the order in which they've been found must not matter
            let is_better = self.best.as_ref().is_none_or(|(best, other)| {
                let order = rating.total_cmp(best);
                order.then_with(|| other.id.cmp(&target.id)).is_gt()
            });
            if is_better {
                self.best = Some((rating, *target));
            }
        }
    }

    /// Whether there could be a better target that's at least this far away.
    fn is_worth_a_look(&self, distance: f32, damage: f32) -> bool {
        let distance = (distance - TOLERANCE).max(0.0);
        let is_in_range = self.gun.is_none_or(|x| distance <= x.range as f32);
        let best = self.best.as_ref();
        is_in_range
            && best.is_none_or(|(best, _)| combat::attractiveness(damage, distance) >= *best)
    }
}

impl FiringArc {
    /// Whether any part of a circle might be inside. Sometimes, that's also true for those that are just barely outside.
    fn might_contain(&self, forward: Vec2, delta: Vec2, radius: f32) -> bool {
        let (center, min_cos) = (self.center(forward), self.min_cos());
        if min_cos <= 0.0 {
            // That would be more than half of a circle
            return true;
        }
        let sin = (1.0 - min_cos * min_cos).max(0.0).sqrt();
        let distance_to_edge = center.perp_dot(delta).abs() * min_cos - center.dot(delta) * sin;
        distance_to_edge <= radius
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::simulation_time::SimulationTime;
    use bevy::math::Rot2;
    use game_data::GunKind;
    use rand::rngs::ChaCha8Rng;
    use rand::{RngExt, SeedableRng};
    use rstest::rstest;
    use std::time::Duration;

    const SIZES: [ShipSize; 3] = [ShipSize::S, ShipSize::M, ShipSize::L];

    struct Fleet {
        sector: SectorEntity,
        ships: Vec<(Target, SectorPosition, Health)>,
        faction: PersistentFactionId,
        wars: Wars,
        search: EnemySearch,
    }

    impl Fleet {
        /// There's also somebody with whom we are at peace.
        fn new(positions: impl IntoIterator<Item = Vec2>, rng: &mut ChaCha8Rng) -> Self {
            let [us, them, neutral] = [(); 3].map(|_| PersistentFactionId::next());
            let mut wars = Wars::default();
            wars.start(us, them);

            let sector: SectorEntity = Entity::from_raw_u32(1).unwrap().into();
            let mut index = 1;
            let mut create = |position: Vec2, health| {
                index += 1;
                let target = Target {
                    entity: Entity::from_raw_u32(index).unwrap().into(),
                    id: PersistentShipId::next(),
                    position,
                };
                (target, SectorPosition::new(sector, position), health)
            };
            let ships = positions.into_iter().map(|position| {
                let size = SIZES[rng.random_range(0..SIZES.len())];
                let shield = 100 * rng.random_range(0..=1);
                create(position, Health::mock(1000, shield, size))
            });
            let ships: Vec<_> = ships.collect();
            let others = [us, neutral].map(|faction| {
                let ship = create(Vec2::ZERO, Health::mock(1000, 0, ShipSize::S));
                (faction, ship)
            });

            let everyone = ships.iter().map(|x| (them, x));
            let everyone = everyone.chain(others.iter().map(|(faction, x)| (*faction, x)));
            let everyone = everyone
                .map(|(faction, (target, position, health))| {
                    (target.entity, target.id, faction, position, health)
                })
                // The order of a query is different on every machine
                .rev();
            let search = EnemySearch::new(everyone, std::iter::empty(), now());
            Self {
                sector,
                faction: us,
                wars,
                search,
                ships,
            }
        }

        /// Looks at every single enemy.
        fn compare_everyone(
            &self,
            guns: &[&GunStats],
            position: Vec2,
            is_in_reach: impl Fn(Vec2) -> bool,
        ) -> Option<ShipEntity> {
            let ships = self.ships.iter().filter_map(|(target, _, health)| {
                let delta = target.position - position;
                let has_shield = health.shield(now()) > 0;
                let damage = combat::damage_of(guns.iter().copied(), health.size(), has_shield);
                let rating = combat::attractiveness(damage, delta.length());
                is_in_reach(delta).then_some((rating, target))
            });
            ships
                .max_by(|(a, x), (b, y)| a.total_cmp(b).then_with(|| y.id.cmp(&x.id)))
                .map(|(_, x)| x.entity)
        }
    }

    fn now() -> CurrentSimulationTimestamp {
        SimulationTime::restore(Duration::ZERO, 0).now()
    }

    fn guns() -> Vec<GunStats> {
        let kinds = [GunKind::Beam, GunKind::Kinetic, GunKind::Explosive];
        let guns = kinds.into_iter().zip(SIZES).flat_map(|(kind, size)| {
            [None, Some(40.0), Some(100.0), Some(270.0)].map(|arc| GunStats {
                range: 300 * (1 + size as u32),
                arc: arc.map(|x| FiringArc::new(x, x / 2.0)),
                ..GunStats::mock(kind, size, 20)
            })
        });
        guns.collect()
    }

    /// Both close to each other and spread out, and sometimes far away from whoever is looking for them.
    #[rstest]
    #[case::nobody(0, 100.0)]
    #[case::single_ship(1, 100.0)]
    #[case::same_position(20, 0.0)]
    #[case::small(10, 500.0)]
    #[case::crowded(500, 100.0)]
    #[case::large(500, 1500.0)]
    fn the_result_is_the_same_as_comparing_everyone(#[case] ships: usize, #[case] spread: f32) {
        let mut rng = ChaCha8Rng::seed_from_u64(42);
        let guns = guns();
        let mut hits = 0;
        for center in [Vec2::ZERO, Vec2::new(-700.0, 300.0)] {
            // Whole numbers, so there's more than one ship with the same distance
            let mut offset = || (rng.random_range(-1.0..=1.0_f32) * spread).round();
            let positions = (0..ships).map(|_| center + Vec2::new(offset(), offset()));
            let positions: Vec<_> = positions.collect();
            let fleet = Fleet::new(positions, &mut rng);

            for _ in 0..50 {
                let mut coordinate = || rng.random_range(-10..=10) as f32 * 100.0;
                let local_position = Vec2::new(coordinate(), coordinate());
                let position = SectorPosition::new(fleet.sector, local_position);
                let forward = Rot2::degrees(rng.random_range(0.0..360.0)) * Vec2::Y;
                for gun in &guns {
                    let expected = fleet.compare_everyone(&[gun], local_position, |delta| {
                        gun.reaches(forward, delta)
                    });
                    hits += u32::from(expected.is_some());
                    let actual = fleet.search.best_target_in_reach(
                        fleet.faction,
                        &position,
                        forward,
                        gun,
                        &fleet.wars,
                    );
                    assert_eq!(expected, actual, "{position:?} {forward} {gun:?}");
                }

                let all: Vec<_> = guns.iter().collect();
                let expected = fleet.compare_everyone(&all, local_position, |_| true);
                let actual =
                    (fleet.search).best_target(fleet.faction, &position, &all, &fleet.wars);
                assert_eq!(expected, actual, "{position:?}");
            }
        }
        assert_eq!(ships > 0, hits > 0);
    }

    #[test]
    fn only_sectors_with_enemies_matter() {
        let mut rng = ChaCha8Rng::seed_from_u64(42);
        let fleet = Fleet::new([Vec2::ZERO], &mut rng);
        let Fleet { search, wars, .. } = &fleet;
        assert!(search.has_enemies(fleet.faction, fleet.sector, wars));
        let peace = Wars::default();
        assert!(!search.has_enemies(fleet.faction, fleet.sector, &peace));
        let other_sector = Entity::from_raw_u32(1_000).unwrap().into();
        assert!(!search.has_enemies(fleet.faction, other_sector, wars));
    }
}
