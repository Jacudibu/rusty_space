use crate::search_node::GATE_COST;
use bevy::app::{App, Plugin};
use bevy::ecs::system::SystemParam;
use bevy::platform::collections::HashMap;
use bevy::prelude::{Add, Entity, On, Query, Remove, ResMut, Resource, Vec2};
use common::components::{Gate, InSector, Sector};
use common::simulation_transform::SimulationTransform;
use common::types::entity_wrappers::SectorEntity;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// Keeps track of the distances between sectors, which is required to use [Distances].
pub struct DistancesPlugin;
impl Plugin for DistancesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SectorDistances>();
        app.add_observer(|_: On<Add<Gate>>, mut x: ResMut<SectorDistances>| x.0.clear());
        app.add_observer(|_: On<Remove<Gate>>, mut x: ResMut<SectorDistances>| x.0.clear());
    }
}

/// How far it is from the center of one sector to the center of another one, including the [costs](GATE_COST) of all gates in between.
/// Gates orbit around the center of their sector, so none of this changes unless there are other gates.
///
/// Calculated on demand, and only for the sectors we need.
#[derive(Resource, Default)]
struct SectorDistances(HashMap<SectorEntity, HashMap<SectorEntity, u32>>);

/// Where something is right now. The position is in global space.
#[derive(Copy, Clone, Debug)]
pub struct Location {
    pub sector: SectorEntity,
    pub position: Vec2,
}

impl Location {
    pub fn new(in_sector: &InSector, transform: &SimulationTransform) -> Self {
        Self {
            sector: in_sector.sector,
            position: transform.translation,
        }
    }
}

/// Tells how far things are away from each other. That's only an estimate as soon as there are gates involved, but it's way
/// faster than searching for an actual [path](crate::find_path), so it can be used to compare lots of targets.
#[derive(SystemParam)]
pub struct Distances<'w, 's> {
    sector_distances: ResMut<'w, SectorDistances>,
    sectors: Query<'w, 's, &'static Sector>,
    locations: Query<'w, 's, (&'static InSector, &'static SimulationTransform)>,
    transforms: Query<'w, 's, &'static SimulationTransform>,
}

impl Distances<'_, '_> {
    /// Returns None if the entity isn't inside any sector, which is the case for ships in between two gates.
    pub fn location_of(&self, entity: impl Into<Entity>) -> Option<Location> {
        let (in_sector, transform) = self.locations.get(entity.into()).ok()?;
        Some(Location::new(in_sector, transform))
    }

    /// Returns None if there's no way to get there.
    pub fn between(&mut self, from: Location, to: Location) -> Option<u32> {
        if from.sector == to.sector {
            return Some(from.position.distance(to.position) as u32);
        }

        self.sector_distances
            .0
            .entry(from.sector)
            .or_insert_with(|| calculate_distances(from.sector, &self.sectors, &self.transforms))
            .get(&to.sector)
            .copied()
    }
}

/// Calculates the distances to all sectors that can be reached.
fn calculate_distances(
    from: SectorEntity,
    sectors: &Query<&Sector>,
    transforms: &Query<&SimulationTransform>,
) -> HashMap<SectorEntity, u32> {
    let distance_to_center = |sector: &Sector, gate: Entity| {
        let position = transforms.get(gate).ok()?.translation;
        Some(position.distance(sector.world_pos).round() as u32)
    };

    let mut result = HashMap::new();
    // The order of sectors with the same distance doesn't have any influence on the result
    let mut open = BinaryHeap::from([Reverse((0, from))]);

    while let Some(Reverse((distance, entity))) = open.pop() {
        if result.contains_key(&entity) {
            continue;
        }
        result.insert(entity, distance);

        let Ok(sector) = sectors.get(entity.into()) else {
            continue;
        };
        for (next_entity, gates) in &sector.gates {
            let distance_to_next_sector = || {
                let next_sector = sectors.get((*next_entity).into()).ok()?;
                let to_gate = distance_to_center(sector, gates.from.into())?;
                let from_gate = distance_to_center(next_sector, gates.to.into())?;
                Some(to_gate + GATE_COST + from_gate)
            };
            if let Some(next_distance) = distance_to_next_sector() {
                open.push(Reverse((distance + next_distance, *next_entity)));
            }
        }
    }

    result
}

#[cfg(test)]
mod test {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::Res;
    use common::types::entity_id_map::SectorIdMap;
    use common::types::local_hex_position::LocalHexPosition;
    use hexx::Hex;
    use test_utils::test_app::TestApp;

    const LEFT: Hex = Hex::new(-1, 0);
    const CENTER: Hex = Hex::new(0, 0);
    const RIGHT: Hex = Hex::new(1, 0);
    const UNREACHABLE: Hex = Hex::new(2, 0);

    /// All gates are 200 units away from the center of their sector.
    fn create_app(gates: &[(Hex, Hex)]) -> App {
        let mut universe = TestApp::default().with_setup(|app| {
            app.add_plugins(DistancesPlugin);
        });
        for sector in [LEFT, CENTER, RIGHT, UNREACHABLE] {
            universe.sectors.add(sector);
        }
        for (from, to) in gates {
            universe.gate_pairs.add(
                LocalHexPosition::new(*from, Vec2::new(200.0, 0.0)),
                LocalHexPosition::new(*to, Vec2::new(0.0, -200.0)),
            );
        }
        universe.build()
    }

    fn distance(app: &mut App, from: (Hex, Vec2), to: (Hex, Vec2)) -> Option<u32> {
        app.world_mut()
            .run_system_once(
                move |mut distances: Distances, sectors: Query<&Sector>, ids: Res<SectorIdMap>| {
                    let location = |(sector, position): (Hex, Vec2)| {
                        let sector = ids.id_to_entity()[&sector];
                        Location {
                            sector,
                            position: position + sectors.get(sector.into()).unwrap().world_pos,
                        }
                    };
                    distances.between(location(from), location(to))
                },
            )
            .unwrap()
    }

    #[test]
    fn distances_inside_of_a_sector_are_exact() {
        let mut app = create_app(&[(LEFT, CENTER)]);
        let position = Vec2::new(-30.0, 40.0);
        assert_eq!(
            Some(50),
            distance(&mut app, (LEFT, Vec2::ZERO), (LEFT, position))
        );
    }

    #[test]
    fn distances_between_sectors_include_all_gates() {
        let mut app = create_app(&[(LEFT, CENTER), (CENTER, RIGHT)]);
        let mut between = |from, to| distance(&mut app, (from, Vec2::ZERO), (to, Vec2::ZERO));

        let to_neighbor = 200 + GATE_COST + 200;
        for (from, to, expected) in [
            (LEFT, CENTER, Some(to_neighbor)),
            (LEFT, RIGHT, Some(2 * to_neighbor)),
            (LEFT, UNREACHABLE, None),
        ] {
            assert_eq!(expected, between(from, to));
            assert_eq!(expected, between(to, from));
        }
    }

    #[test]
    fn shortcuts_are_used() {
        let mut app = create_app(&[(LEFT, CENTER), (CENTER, RIGHT), (LEFT, RIGHT)]);
        assert_eq!(
            Some(200 + GATE_COST + 200),
            distance(&mut app, (LEFT, Vec2::ZERO), (RIGHT, Vec2::ZERO))
        );
    }

    #[test]
    fn changing_gates_updates_the_distances() {
        let mut app = create_app(&[(LEFT, CENTER)]);
        assert!(distance(&mut app, (LEFT, Vec2::ZERO), (CENTER, Vec2::ZERO)).is_some());

        let gates: Vec<_> = app
            .world_mut()
            .query_filtered::<Entity, bevy::prelude::With<Gate>>()
            .iter(app.world())
            .collect();
        for gate in gates {
            app.world_mut().despawn(gate);
        }

        assert_eq!(
            None,
            distance(&mut app, (LEFT, Vec2::ZERO), (CENTER, Vec2::ZERO))
        );
    }
}
