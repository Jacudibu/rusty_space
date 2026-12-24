use crate::PathElement;
use crate::gate_network::{GateNetwork, GatePair};
use crate::search_node::{GATE_COST, SearchNode};
use bevy::platform::collections::HashMap;
use bevy::prelude::Vec2;
use common::types::entity_wrappers::SectorEntity;
use std::collections::BinaryHeap;

/// All positions are in global space, costs are in units of distance.
///
/// # Returns
/// - None if there is no way to reach `to`.
/// - An empty Vec if `from` and `to` are the same sector, and simply flying to the target is the fastest route.
/// - The gates which need to be traversed otherwise. This may also be the case if `from` and `to` are
///   the same sector, in case taking a detour through its neighbors is faster than crossing it.
pub fn a_star(
    network: &GateNetwork,
    from: SectorEntity,
    from_position: Vec2,
    to: SectorEntity,
    to_position: Option<Vec2>,
) -> Option<Vec<PathElement>> {
    let cost_without_gates = if from == to {
        let Some(to_position) = to_position else {
            // We are already where we want to be.
            return Some(Vec::new());
        };

        Some(distance(from_position, to_position))
    } else {
        None
    };

    let mut open = BinaryHeap::new();
    let mut costs: HashMap<PathElement, u32> = HashMap::new();
    // <Next, Previous> - used to reconstruct the optimal path later
    let mut came_from: HashMap<PathElement, PathElement> = HashMap::new();

    let mut visit_neighbors = |open: &mut BinaryHeap<SearchNode>,
                               came_from: &mut HashMap<PathElement, PathElement>,
                               sector: SectorEntity,
                               position: Vec2,
                               previous: Option<(PathElement, u32)>| {
        let Some(coordinate) = network.sector(sector).map(|x| x.coordinate) else {
            return;
        };

        for connection in network.connections(sector) {
            let next_sector = connection.exit_sector;
            let Some(cost) = cost(
                network,
                position,
                &connection.gate_pair,
                (next_sector == to).then_some(to_position).flatten(),
            ) else {
                continue;
            };

            let neighbor = PathElement::new(next_sector, connection.gate_pair);
            let total_cost = previous.map_or(0, |(_, previous_cost)| previous_cost) + cost;

            if costs.get(&neighbor).is_none_or(|x| *x > total_cost)
                && let Some(next_sector) = network.sector(next_sector)
            {
                costs.insert(neighbor, total_cost);
                if let Some((previous, _)) = previous {
                    came_from.insert(neighbor, previous);
                }
                open.push(SearchNode {
                    sector: neighbor.exit_sector,
                    gate_pair: neighbor.gate_pair,
                    cost: total_cost,
                    coordinates: (coordinate, next_sector.coordinate),
                    gate_id: connection.id,
                });
            }
        }
    };

    visit_neighbors(&mut open, &mut came_from, from, from_position, None);

    while let Some(node) = open.pop() {
        if cost_without_gates.is_some_and(|x| x <= node.cost) {
            break;
        }

        if node.sector == to {
            return Some(reconstruct_path(&came_from, node));
        }

        let Some(exit_position) = network.position(node.gate_pair.to) else {
            continue;
        };

        visit_neighbors(
            &mut open,
            &mut came_from,
            node.sector,
            exit_position,
            Some((PathElement::new(node.sector, node.gate_pair), node.cost)),
        );
    }

    cost_without_gates.map(|_| Vec::new())
}

fn distance(a: Vec2, b: Vec2) -> u32 {
    a.distance(b).round() as u32
}

/// The costs to fly from `position` to the gate and to pass through it.
/// If the gate leads into the target sector, `target_position` should be set in order to add the remaining distance on the other side.
fn cost(
    network: &GateNetwork,
    position: Vec2,
    gate_pair: &GatePair,
    target_position: Option<Vec2>,
) -> Option<u32> {
    let mut result = distance(position, network.position(gate_pair.from)?) + GATE_COST;

    if let Some(target_position) = target_position {
        // This will make sure that we truly take the shortest route to the target position
        result += distance(network.position(gate_pair.to)?, target_position);
    }

    Some(result)
}

fn reconstruct_path(
    came_from: &HashMap<PathElement, PathElement>,
    end: SearchNode,
) -> Vec<PathElement> {
    let mut path: Vec<PathElement> = std::iter::successors(
        Some(PathElement {
            exit_sector: end.sector,
            gate_pair: end.gate_pair,
        }),
        move |current| came_from.get(current).copied(),
    )
    .collect();
    path.reverse();
    path
}

#[cfg(test)]
mod test {
    use crate::PathElement;
    use crate::a_star::a_star;
    use crate::gate_network::GateNetwork;
    use crate::search_node::GATE_COST;
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::{Query, Res, Vec2, World};
    use common::components::Sector;
    use common::types::entity_id_map::SectorIdMap;
    use common::types::local_hex_position::LocalHexPosition;
    use hexx::Hex;
    use test_utils::test_app::TestApp;

    const LEFT2: Hex = Hex::new(-2, 0);
    const LEFT: Hex = Hex::new(-1, 0);
    const CENTER_LEFT_TOP: Hex = Hex::new(-1, 1);
    const CENTER: Hex = Hex::new(0, 0);
    const CENTER_RIGHT_TOP: Hex = Hex::new(1, 1);
    const RIGHT: Hex = Hex::new(1, 0);
    const RIGHT2: Hex = Hex::new(2, 0);

    fn test_a_star<F>(
        world: &mut World,
        from_sector: Hex,
        from_local_position: Vec2,
        to_sector: Hex,
        to_local_position: Option<Vec2>,
        assertions: F,
    ) where
        F: Fn(Vec<PathElement>, &SectorIdMap) + Send + Sync + 'static,
    {
        world
            .run_system_once(
                move |sectors: Query<&Sector>,
                      network: GateNetwork,
                      sector_id_map: Res<SectorIdMap>| {
                    let from_entity = sector_id_map.id_to_entity()[&from_sector];
                    let from = sectors.get(from_entity.into()).unwrap();

                    let to_entity = sector_id_map.id_to_entity()[&to_sector];
                    let to = sectors.get(to_entity.into()).unwrap();

                    let result = a_star(
                        &network,
                        from_entity,
                        from_local_position + from.world_pos,
                        to_entity,
                        to_local_position.map(|x| x + to.world_pos),
                    )
                    .unwrap();

                    assertions(result, &sector_id_map);
                },
            )
            .unwrap();
    }

    #[test]
    fn find_path_to_neighbor() {
        let mut test_app = TestApp::default();
        test_app.sectors.add(CENTER);
        test_app.sectors.add(RIGHT);
        test_app.gate_pairs.add(
            LocalHexPosition::new(CENTER, Vec2::ZERO),
            LocalHexPosition::new(RIGHT, Vec2::ZERO),
        );

        let mut app = test_app.build();
        let world = app.world_mut();

        test_a_star(
            world,
            CENTER,
            Vec2::ZERO,
            RIGHT,
            None,
            |result, sector_id_map| {
                assert_eq!(result.len(), 1);
                assert_eq!(result[0].exit_sector, sector_id_map.id_to_entity()[&RIGHT]);
            },
        );
    }

    #[test]
    fn find_path_through_single_sector() {
        let mut test_app = TestApp::default();
        test_app.sectors.add(LEFT);
        test_app.sectors.add(CENTER);
        test_app.sectors.add(RIGHT);
        test_app.gate_pairs.add(
            LocalHexPosition::new(LEFT, Vec2::NEG_X),
            LocalHexPosition::new(CENTER, Vec2::NEG_X),
        );
        test_app.gate_pairs.add(
            LocalHexPosition::new(CENTER, Vec2::X),
            LocalHexPosition::new(RIGHT, Vec2::X),
        );

        let mut app = test_app.build();
        let world = app.world_mut();

        test_a_star(
            world,
            LEFT,
            Vec2::ZERO,
            RIGHT,
            None,
            |result, sector_id_map| {
                assert_eq!(result.len(), 2);
                assert_eq!(result[0].exit_sector, sector_id_map.id_to_entity()[&CENTER]);
                assert_eq!(result[1].exit_sector, sector_id_map.id_to_entity()[&RIGHT]);
            },
        );
    }

    #[test]
    fn find_path_through_multiple_sectors() {
        let mut test_app = TestApp::default();
        test_app.sectors.add(LEFT);
        test_app.sectors.add(LEFT2);
        test_app.sectors.add(CENTER);
        test_app.sectors.add(RIGHT);
        test_app.sectors.add(RIGHT2);
        test_app.gate_pairs.add(
            LocalHexPosition::new(LEFT2, Vec2::X),
            LocalHexPosition::new(LEFT, Vec2::NEG_X),
        );
        test_app.gate_pairs.add(
            LocalHexPosition::new(LEFT, Vec2::X),
            LocalHexPosition::new(CENTER, Vec2::NEG_X),
        );
        test_app.gate_pairs.add(
            LocalHexPosition::new(CENTER, Vec2::X),
            LocalHexPosition::new(RIGHT, Vec2::NEG_X),
        );
        test_app.gate_pairs.add(
            LocalHexPosition::new(RIGHT, Vec2::X),
            LocalHexPosition::new(RIGHT2, Vec2::NEG_X),
        );

        let mut app = test_app.build();
        let world = app.world_mut();

        test_a_star(
            world,
            LEFT2,
            Vec2::ZERO,
            RIGHT2,
            None,
            |result, sector_id_map| {
                assert_eq!(result.len(), 4);
                assert_eq!(result[0].exit_sector, sector_id_map.id_to_entity()[&LEFT]);
                assert_eq!(result[1].exit_sector, sector_id_map.id_to_entity()[&CENTER]);
                assert_eq!(result[2].exit_sector, sector_id_map.id_to_entity()[&RIGHT]);
                assert_eq!(result[3].exit_sector, sector_id_map.id_to_entity()[&RIGHT2]);
            },
        );
    }

    #[test]
    fn find_path_through_multiple_sectors_with_multiple_routes_returns_shortest_path() {
        let mut test_app = TestApp::default();
        test_app.sectors.add(LEFT);
        test_app.sectors.add(LEFT2);
        test_app.sectors.add(CENTER_LEFT_TOP);
        test_app.sectors.add(CENTER);
        test_app.sectors.add(CENTER_RIGHT_TOP);
        test_app.sectors.add(RIGHT);
        test_app.sectors.add(RIGHT2);
        test_app.gate_pairs.add(
            LocalHexPosition::new(LEFT2, Vec2::X),
            LocalHexPosition::new(LEFT, Vec2::NEG_X),
        );
        test_app.gate_pairs.add(
            LocalHexPosition::new(LEFT, Vec2::X),
            LocalHexPosition::new(CENTER, Vec2::NEG_X),
        );
        test_app.gate_pairs.add(
            LocalHexPosition::new(CENTER, Vec2::X),
            LocalHexPosition::new(RIGHT, Vec2::NEG_X),
        );
        test_app.gate_pairs.add(
            LocalHexPosition::new(RIGHT, Vec2::X),
            LocalHexPosition::new(RIGHT2, Vec2::NEG_X),
        );

        test_app.gate_pairs.add(
            LocalHexPosition::new(LEFT, Vec2::X),
            LocalHexPosition::new(CENTER_LEFT_TOP, Vec2::NEG_X),
        );
        test_app.gate_pairs.add(
            LocalHexPosition::new(CENTER_LEFT_TOP, Vec2::X),
            LocalHexPosition::new(CENTER_RIGHT_TOP, Vec2::NEG_X),
        );
        test_app.gate_pairs.add(
            LocalHexPosition::new(CENTER_RIGHT_TOP, Vec2::X),
            LocalHexPosition::new(RIGHT, Vec2::NEG_X),
        );

        let mut app = test_app.build();
        let world = app.world_mut();

        test_a_star(
            world,
            LEFT2,
            Vec2::ZERO,
            RIGHT2,
            None,
            |result, sector_id_map| {
                assert_eq!(result.len(), 4);
                assert_eq!(result[0].exit_sector, sector_id_map.id_to_entity()[&LEFT]);
                assert_eq!(result[1].exit_sector, sector_id_map.id_to_entity()[&CENTER]);
                assert_eq!(result[2].exit_sector, sector_id_map.id_to_entity()[&RIGHT]);
                assert_eq!(result[3].exit_sector, sector_id_map.id_to_entity()[&RIGHT2]);
            },
        );
    }

    #[test]
    fn find_path_to_position_in_direct_neighbor_but_a_more_efficient_path_through_other_sector() {
        let mut test_app = TestApp::default();
        test_app.sectors.add(LEFT);
        test_app.sectors.add(CENTER);
        test_app.sectors.add(RIGHT);
        test_app.gate_pairs.add(
            LocalHexPosition::new(LEFT, Vec2::X),
            LocalHexPosition::new(CENTER, Vec2::NEG_X),
        );
        test_app.gate_pairs.add(
            LocalHexPosition::new(CENTER, Vec2::X),
            LocalHexPosition::new(RIGHT, Vec2::NEG_X),
        );
        test_app.gate_pairs.add(
            LocalHexPosition::new(LEFT, Vec2::ZERO), // Right next to our starting position
            LocalHexPosition::new(RIGHT, Vec2::X * -20000.0), // But SO far away afterwards~
        );

        let mut app = test_app.build();
        let world = app.world_mut();

        test_a_star(
            world,
            LEFT,
            Vec2::ZERO,
            RIGHT,
            Some(Vec2::ZERO),
            |result, sector_id_map| {
                assert_eq!(result.len(), 2);
                assert_eq!(result[0].exit_sector, sector_id_map.id_to_entity()[&CENTER]);
                assert_eq!(result[1].exit_sector, sector_id_map.id_to_entity()[&RIGHT]);
            },
        );
    }

    #[test]
    fn find_path_to_position_with_multiple_gates_to_target_sector() {
        let mut test_app = TestApp::default();
        test_app.sectors.add(LEFT2);
        test_app.sectors.add(LEFT);
        test_app.sectors.add(CENTER);
        test_app.sectors.add(RIGHT);
        test_app.gate_pairs.add(
            LocalHexPosition::new(LEFT2, Vec2::X),
            LocalHexPosition::new(LEFT, Vec2::NEG_X),
        );
        test_app.gate_pairs.add(
            LocalHexPosition::new(LEFT, Vec2::X),
            LocalHexPosition::new(CENTER, Vec2::NEG_X),
        );
        test_app.gate_pairs.add(
            LocalHexPosition::new(CENTER, Vec2::X),
            LocalHexPosition::new(RIGHT, Vec2::NEG_X),
        );
        test_app.gate_pairs.add(
            LocalHexPosition::new(LEFT, Vec2::ZERO), // Easier to reach
            LocalHexPosition::new(RIGHT, Vec2::X * GATE_COST as f32 * 2.0), // But SO far away~
        );

        let mut app = test_app.build();
        let world = app.world_mut();

        test_a_star(
            world,
            LEFT2,
            Vec2::ZERO,
            RIGHT,
            Some(Vec2::ZERO),
            |result, sector_id_map| {
                assert_eq!(result.len(), 3);
                assert_eq!(result[0].exit_sector, sector_id_map.id_to_entity()[&LEFT]);
                assert_eq!(result[1].exit_sector, sector_id_map.id_to_entity()[&CENTER]);
                assert_eq!(result[2].exit_sector, sector_id_map.id_to_entity()[&RIGHT]);
            },
        );
    }

    #[test]
    fn find_path_to_position_in_self_but_path_through_other_sector_is_shorter() {
        let mut test_app = TestApp::default();
        test_app.sectors.add(CENTER);
        test_app.sectors.add(CENTER_LEFT_TOP);
        test_app.sectors.add(CENTER_RIGHT_TOP);

        let from_pos = Vec2::X * 1000.0;
        test_app.gate_pairs.add(
            LocalHexPosition::new(CENTER, from_pos),
            LocalHexPosition::new(CENTER_LEFT_TOP, Vec2::NEG_X),
        );
        test_app.gate_pairs.add(
            LocalHexPosition::new(CENTER_LEFT_TOP, Vec2::X),
            LocalHexPosition::new(CENTER_RIGHT_TOP, Vec2::NEG_X),
        );
        test_app.gate_pairs.add(
            LocalHexPosition::new(CENTER_RIGHT_TOP, Vec2::X),
            LocalHexPosition::new(CENTER, -from_pos),
        );

        let mut app = test_app.build();
        let world = app.world_mut();

        test_a_star(
            world,
            CENTER,
            from_pos,
            CENTER,
            Some(-from_pos),
            |result, sector_id_map| {
                assert_eq!(result.len(), 3);
                assert_eq!(
                    result[0].exit_sector,
                    sector_id_map.id_to_entity()[&CENTER_LEFT_TOP]
                );
                assert_eq!(
                    result[1].exit_sector,
                    sector_id_map.id_to_entity()[&CENTER_RIGHT_TOP]
                );
                assert_eq!(result[2].exit_sector, sector_id_map.id_to_entity()[&CENTER]);
            },
        );
    }

    #[test]
    fn find_path_to_position_in_self_best_route_is_to_just_ignore_gates() {
        let mut test_app = TestApp::default();
        test_app.sectors.add(CENTER);
        test_app.sectors.add(CENTER_LEFT_TOP);
        test_app.sectors.add(CENTER_RIGHT_TOP);

        test_app.gate_pairs.add(
            LocalHexPosition::new(CENTER, Vec2::X * 1000.0),
            LocalHexPosition::new(CENTER_LEFT_TOP, Vec2::NEG_X),
        );
        test_app.gate_pairs.add(
            LocalHexPosition::new(CENTER_LEFT_TOP, Vec2::X),
            LocalHexPosition::new(CENTER_RIGHT_TOP, Vec2::NEG_X * 1000.0),
        );
        test_app.gate_pairs.add(
            LocalHexPosition::new(CENTER_RIGHT_TOP, Vec2::X),
            LocalHexPosition::new(CENTER, Vec2::NEG_X * 1000.0),
        );

        let mut app = test_app.build();
        let world = app.world_mut();

        test_a_star(
            world,
            CENTER,
            Vec2::X,
            CENTER,
            Some(Vec2::NEG_X),
            |result, _sector_id_map| {
                // TODO: Probably should return some kinda enum for None|Local|GatePath
                assert_eq!(result.len(), 0);
            },
        );
    }

    #[test]
    fn find_local_path_in_sector_without_gates() {
        // A gateless sector?! - actually not impossible once ships take sector ownerships and black/whitelists into account.
        let mut test_app = TestApp::default();
        test_app.sectors.add(CENTER);

        let mut app = test_app.build();
        let world = app.world_mut();

        test_a_star(
            world,
            CENTER,
            Vec2::X,
            CENTER,
            Some(Vec2::NEG_X),
            |result, _sector_id_map| {
                // TODO: Probably should return some kinda enum for None|Local|GatePath
                assert_eq!(result.len(), 0);
            },
        );
    }

    #[test]
    fn find_local_path_in_dead_end_sector() {
        let mut test_app = TestApp::default();
        test_app.sectors.add(CENTER);
        test_app.sectors.add(RIGHT);
        test_app.gate_pairs.add(
            LocalHexPosition::new(CENTER, Vec2::ZERO),
            LocalHexPosition::new(RIGHT, Vec2::ZERO),
        );

        let mut app = test_app.build();
        let world = app.world_mut();

        test_a_star(
            world,
            CENTER,
            Vec2::X,
            CENTER,
            Some(Vec2::NEG_X),
            |result, _sector_id_map| {
                // TODO: Probably should return some kinda enum for None|Local|GatePath
                assert_eq!(result.len(), 0);
            },
        );
    }

    #[test]
    fn a_direct_gate_is_preferred_over_a_longer_detour_with_shorter_legs() {
        let mut test_app = TestApp::default();
        test_app.sectors.add(LEFT);
        test_app.sectors.add(CENTER);
        test_app.sectors.add(RIGHT);
        // 400 units to the direct gate
        test_app.gate_pairs.add(
            LocalHexPosition::new(LEFT, Vec2::X * 400.0),
            LocalHexPosition::new(RIGHT, Vec2::ZERO),
        );
        // 250 units + 250 units and an additional gate. This looks shorter when comparing squared distances.
        test_app.gate_pairs.add(
            LocalHexPosition::new(LEFT, Vec2::X * -250.0),
            LocalHexPosition::new(CENTER, Vec2::ZERO),
        );
        test_app.gate_pairs.add(
            LocalHexPosition::new(CENTER, Vec2::X * 250.0),
            LocalHexPosition::new(RIGHT, Vec2::ZERO),
        );

        let mut app = test_app.build();

        test_a_star(
            app.world_mut(),
            LEFT,
            Vec2::ZERO,
            RIGHT,
            Some(Vec2::ZERO),
            |result, sector_id_map| {
                assert_eq!(result.len(), 1);
                assert_eq!(result[0].exit_sector, sector_id_map.id_to_entity()[&RIGHT]);
            },
        );
    }

    #[test]
    fn sectors_may_be_connected_by_more_than_one_gate() {
        const CLOSEST_GATE: Vec2 = Vec2::new(100.0, 0.0);

        let gates = [CLOSEST_GATE, Vec2::new(0.0, 200.0)];
        for gates in [gates, [gates[1], gates[0]]] {
            let mut test_app = TestApp::default();
            test_app.sectors.add(LEFT);
            test_app.sectors.add(RIGHT);
            for position in gates {
                test_app.gate_pairs.add(
                    LocalHexPosition::new(LEFT, position),
                    LocalHexPosition::new(RIGHT, Vec2::ZERO),
                );
            }

            let mut app = test_app.build();
            app.world_mut()
                .run_system_once(
                    move |network: GateNetwork,
                          sectors: Query<&Sector>,
                          sector_ids: Res<SectorIdMap>| {
                        let [from, to] = [LEFT, RIGHT].map(|x| sector_ids.id_to_entity()[&x]);
                        let center = sectors.get(from.into()).unwrap().world_pos;

                        let path = a_star(&network, from, center, to, None).unwrap();
                        assert_eq!(1, path.len());
                        assert_eq!(
                            Some(center + CLOSEST_GATE),
                            network.position(path[0].gate_pair.from)
                        );
                    },
                )
                .unwrap();
        }
    }

    /// Everyone needs to choose the same path in multiplayer, but entities and iteration orders are different on every machine.
    #[test]
    fn equally_good_paths_always_result_in_the_same_choice() {
        let neighbors = [CENTER_LEFT_TOP, CENTER];
        for neighbors in [neighbors, [neighbors[1], neighbors[0]]] {
            let mut test_app = TestApp::default();
            for sector in neighbors.into_iter().chain([LEFT, RIGHT]) {
                test_app.sectors.add(sector);
            }
            for neighbor in neighbors {
                for (from, to) in [(LEFT, neighbor), (neighbor, RIGHT)] {
                    test_app.gate_pairs.add(
                        LocalHexPosition::new(from, Vec2::ZERO),
                        LocalHexPosition::new(to, Vec2::ZERO),
                    );
                }
            }

            test_a_star(
                test_app.build().world_mut(),
                LEFT,
                Vec2::ZERO,
                RIGHT,
                None,
                |result, sector_id_map| {
                    let path: Vec<_> = result
                        .iter()
                        .map(|x| sector_id_map.entity_to_id()[&x.exit_sector])
                        .collect();
                    assert_eq!(vec![CENTER_LEFT_TOP, RIGHT], path);
                },
            );
        }
    }
}
