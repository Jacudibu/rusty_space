use crate::gate_network::GateNetwork;
use crate::search_node::GATE_COST;
use bevy::app::{App, Plugin};
use bevy::ecs::system::SystemParam;
use bevy::platform::collections::HashMap;
use bevy::prelude::{Add, Entity, On, Query, Remove, ResMut, Resource};
use common::components::{ClosedGate, GateExit};
use common::types::entity_wrappers::{GateEntity, SectorEntity};
use common::types::sector_position::SectorPosition;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// Keeps track of the distances between sectors, which is required to use [Distances].
pub struct DistancesPlugin;
impl Plugin for DistancesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SectorDistances>();
        app.add_observer(|_: On<Add<GateExit>>, mut x: ResMut<SectorDistances>| x.0.clear());
        app.add_observer(|_: On<Remove<GateExit>>, mut x: ResMut<SectorDistances>| x.0.clear());
        app.add_observer(|_: On<Remove<ClosedGate>>, mut x: ResMut<SectorDistances>| x.0.clear());
    }
}

/// How far it is from the center of one sector to the center of another one, including the [costs](GATE_COST) of all gates in between.
/// Gates orbit around the center of their sector, so none of this changes unless there are other gates, or one of them opens.
///
/// Calculated on demand, and only for the sectors we need.
#[derive(Resource, Default)]
struct SectorDistances(HashMap<SectorEntity, HashMap<SectorEntity, u32>>);

/// Tells how far things are away from each other. That's only an estimate as soon as there are gates involved, but it's way
/// faster than searching for an actual [path](crate::find_path), so it can be used to compare lots of targets.
#[derive(SystemParam)]
pub struct Distances<'w, 's> {
    sector_distances: ResMut<'w, SectorDistances>,
    network: GateNetwork<'w, 's>,
    positions: Query<'w, 's, &'static SectorPosition>,
}

impl Distances<'_, '_> {
    pub fn position_of(&self, entity: impl Into<Entity>) -> Option<SectorPosition> {
        self.positions.get(entity.into()).ok().copied()
    }

    /// Returns None if there's no way to get there.
    pub fn between(&mut self, from: SectorPosition, to: SectorPosition) -> Option<u32> {
        if from.sector == to.sector {
            return Some(from.local_position.distance(to.local_position) as u32);
        }

        self.sector_distances
            .0
            .entry(from.sector)
            .or_insert_with(|| calculate_distances(from.sector, &self.network))
            .get(&to.sector)
            .copied()
    }
}

/// Calculates the distances to all sectors that can be reached.
fn calculate_distances(from: SectorEntity, network: &GateNetwork) -> HashMap<SectorEntity, u32> {
    let distance_to_center =
        |gate: GateEntity| Some(network.position(gate)?.length().round() as u32);

    let mut result = HashMap::new();
    // The order of sectors with the same distance doesn't have any influence on the result
    let mut open = BinaryHeap::from([Reverse((0, from))]);

    while let Some(Reverse((distance, sector))) = open.pop() {
        if result.contains_key(&sector) {
            continue;
        }
        result.insert(sector, distance);

        for connection in network.connections(sector) {
            let next_sector = connection.exit_sector;
            let distance_to_next_sector = || {
                let to_gate = distance_to_center(connection.gate_pair.from)?;
                let from_gate = distance_to_center(connection.gate_pair.to)?;
                Some(to_gate + GATE_COST + from_gate)
            };
            if let Some(next_distance) = distance_to_next_sector() {
                open.push(Reverse((distance + next_distance, next_sector)));
            }
        }
    }

    result
}

#[cfg(test)]
mod test {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::{Res, Vec2, With};
    use common::components::Gate;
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
            .run_system_once(move |mut distances: Distances, ids: Res<SectorIdMap>| {
                let position = |(sector, local_position)| {
                    SectorPosition::new(ids.id_to_entity()[&sector], local_position)
                };
                distances.between(position(from), position(to))
            })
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
    fn nobody_gets_through_a_closed_gate_until_somebody_opens_it() {
        let mut app = create_app(&[(LEFT, CENTER), (CENTER, RIGHT)]);
        let world = app.world_mut();
        let mut gates = world.query_filtered::<Entity, With<Gate>>();
        let gates: Vec<_> = gates.iter(world).collect();
        for gate in &gates {
            world.entity_mut(*gate).insert(ClosedGate::default());
        }

        let between = |app: &mut App| distance(app, (LEFT, Vec2::ZERO), (RIGHT, Vec2::ZERO));
        assert_eq!(None, between(&mut app));
        for gate in gates {
            app.world_mut().entity_mut(gate).remove::<ClosedGate>();
        }
        let to_neighbor = 200 + GATE_COST + 200;
        assert_eq!(Some(2 * to_neighbor), between(&mut app));
    }

    #[test]
    fn changing_gates_updates_the_distances() {
        let mut app = create_app(&[(LEFT, CENTER)]);
        assert!(distance(&mut app, (LEFT, Vec2::ZERO), (CENTER, Vec2::ZERO)).is_some());

        let gates: Vec<_> = app
            .world_mut()
            .query_filtered::<Entity, With<Gate>>()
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
