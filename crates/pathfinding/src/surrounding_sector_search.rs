use crate::gate_network::GateNetwork;
use bevy::ecs::query::{QueryData, ReadOnlyQueryData};
use bevy::platform::collections::HashSet;
use bevy::platform::hash::FixedHasher;
use bevy::prelude::Query;
use common::types::entity_wrappers::SectorEntity;
use hexx::Hex;
use std::cmp::Ordering;
use std::ops::Not;

#[derive(PartialEq, Eq)]
pub struct SearchResult {
    pub distance: u8,
    pub sector: SectorEntity,
    pub coordinate: Hex,
}

impl Ord for SearchResult {
    fn cmp(&self, other: &Self) -> Ordering {
        // Entities are different every time a universe is loaded, coordinates aren't.
        let key = |x: &Self| (x.distance, x.coordinate.x, x.coordinate.y);
        key(self).cmp(&key(other))
    }
}

impl PartialOrd for SearchResult {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Performs a breadth-first search on the sectors surrounding `from`, reaching up to (and including) `max_range` sectors away.
///
/// # Returns
/// A Vec containing the [`SearchResult`]s matching the provided `search_fn`, ordered by their sector distance to `from`.
/// Those with the same distance are ordered by their coordinate.
pub fn surrounding_sector_search<'a, TSearchQueryData, TSearchFunction>(
    network: &GateNetwork,
    from: SectorEntity,
    min_range: u8,
    max_range: u8,
    sector_search_query: &'a Query<'a, '_, TSearchQueryData>,
    search_fn: TSearchFunction,
) -> Vec<SearchResult>
where
    TSearchQueryData: QueryData + ReadOnlyQueryData,
    TSearchFunction: Fn(TSearchQueryData::Item<'a, '_>) -> bool,
{
    // Sectors are marked as visited once they are queued up, as they might be reachable through multiple neighbors.
    let mut visited = HashSet::<SectorEntity, FixedHasher>::from_iter([from]);
    let mut next = vec![from];
    let mut result = Vec::new();

    let mut current_depth = 0;
    while current_depth <= max_range && next.is_empty().not() {
        let mut next_next = Vec::new();
        for sector_entity in next {
            let Some(sector) = network.sector(sector_entity) else {
                continue;
            };

            // TODO: TSearchFunction could return an Option<T>, which could be persisted in SearchResult<T>
            if current_depth >= min_range
                && let Ok(search_components) = sector_search_query.get(sector_entity.into())
                && search_fn(search_components)
            {
                result.push(SearchResult {
                    distance: current_depth,
                    sector: sector_entity,
                    coordinate: sector.coordinate,
                });
            }

            for connection in network.connections(sector_entity) {
                if visited.insert(connection.exit_sector) {
                    next_next.push(connection.exit_sector);
                }
            }
        }

        next = next_next;
        let Some(next_depth) = current_depth.checked_add(1) else {
            break;
        };
        current_depth = next_depth;
    }

    result.sort_unstable();
    result
}

#[cfg(test)]
mod test {
    use crate::gate_network::GateNetwork;
    use crate::surrounding_sector_search::surrounding_sector_search;
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::{Query, Res, Vec2, World};
    use common::components::SectorWithAsteroids;
    use common::types::entity_id_map::SectorIdMap;
    use common::types::local_hex_position::LocalHexPosition;
    use hexx::Hex;
    use test_utils::test_app::TestApp;
    use universe_builder::sector_builder::SectorAsteroidBuilder;

    const LEFT: Hex = Hex::new(-1, 0);
    const CENTER: Hex = Hex::new(0, 0);
    const RIGHT: Hex = Hex::new(1, 0);

    fn has_asteroids(_: &SectorWithAsteroids) -> bool {
        true
    }

    fn test_breadth_search(
        world: &mut World,
        from_sector: Hex,
        min_range: u8,
        max_range: u8,
        expected_result: Vec<(u8, Hex)>,
    ) {
        world
            .run_system_once(
                move |network: GateNetwork,
                      sector_id_map: Res<SectorIdMap>,
                      search_query: Query<&SectorWithAsteroids>| {
                    let from_entity = sector_id_map.id_to_entity()[&from_sector];

                    let result = surrounding_sector_search(
                        &network,
                        from_entity,
                        min_range,
                        max_range,
                        &search_query,
                        has_asteroids,
                    );

                    let transformed_result: Vec<(u8, Hex)> = result
                        .iter()
                        .map(|x| (x.distance, sector_id_map.entity_to_id()[&x.sector]))
                        .collect();

                    assert_eq!(expected_result, transformed_result);
                },
            )
            .unwrap();
    }

    #[test]
    fn single_result_direct_neighbor() {
        let mut test_app = TestApp::default();
        test_app.sectors.add(LEFT);
        test_app.sectors.add(CENTER);
        test_app
            .sectors
            .add(RIGHT)
            .with_asteroids(SectorAsteroidBuilder::new());
        test_app.gate_pairs.add(
            LocalHexPosition::new(LEFT, Vec2::X),
            LocalHexPosition::new(CENTER, Vec2::NEG_X),
        );
        test_app.gate_pairs.add(
            LocalHexPosition::new(CENTER, Vec2::X),
            LocalHexPosition::new(RIGHT, Vec2::NEG_X),
        );

        let mut app = test_app.build();
        let world = app.world_mut();

        test_breadth_search(world, CENTER, 0, 5, vec![(1, RIGHT)]);
    }

    #[test]
    fn multiple_results() {
        let mut test_app = TestApp::default();
        test_app.sectors.add(LEFT);
        test_app
            .sectors
            .add(CENTER)
            .with_asteroids(SectorAsteroidBuilder::new());
        test_app
            .sectors
            .add(RIGHT)
            .with_asteroids(SectorAsteroidBuilder::new());
        test_app.gate_pairs.add(
            LocalHexPosition::new(LEFT, Vec2::X),
            LocalHexPosition::new(CENTER, Vec2::NEG_X),
        );
        test_app.gate_pairs.add(
            LocalHexPosition::new(CENTER, Vec2::X),
            LocalHexPosition::new(RIGHT, Vec2::NEG_X),
        );

        let mut app = test_app.build();
        let world = app.world_mut();

        test_breadth_search(world, LEFT, 0, 2, vec![(1, CENTER), (2, RIGHT)]);
    }

    #[test]
    fn min_range() {
        let mut test_app = TestApp::default();
        test_app
            .sectors
            .add(LEFT)
            .with_asteroids(SectorAsteroidBuilder::new());
        test_app
            .sectors
            .add(CENTER)
            .with_asteroids(SectorAsteroidBuilder::new());
        test_app
            .sectors
            .add(RIGHT)
            .with_asteroids(SectorAsteroidBuilder::new());
        test_app.gate_pairs.add(
            LocalHexPosition::new(LEFT, Vec2::X),
            LocalHexPosition::new(CENTER, Vec2::NEG_X),
        );
        test_app.gate_pairs.add(
            LocalHexPosition::new(CENTER, Vec2::X),
            LocalHexPosition::new(RIGHT, Vec2::NEG_X),
        );

        let mut app = test_app.build();
        let world = app.world_mut();

        test_breadth_search(world, LEFT, 2, 2, vec![(2, RIGHT)]);
    }

    #[test]
    fn max_range() {
        let mut test_app = TestApp::default();
        test_app.sectors.add(LEFT);
        test_app.sectors.add(CENTER);
        test_app
            .sectors
            .add(RIGHT)
            .with_asteroids(SectorAsteroidBuilder::new());
        test_app.gate_pairs.add(
            LocalHexPosition::new(LEFT, Vec2::X),
            LocalHexPosition::new(CENTER, Vec2::NEG_X),
        );
        test_app.gate_pairs.add(
            LocalHexPosition::new(CENTER, Vec2::X),
            LocalHexPosition::new(RIGHT, Vec2::NEG_X),
        );

        let mut app = test_app.build();
        let world = app.world_mut();

        test_breadth_search(world, LEFT, 0, 1, vec![]);
    }

    #[test]
    fn sectors_reachable_through_multiple_neighbors_are_only_returned_once() {
        const TOP: Hex = Hex::new(0, 1);
        const BOTTOM: Hex = Hex::new(0, -1);

        let mut test_app = TestApp::default();
        test_app.sectors.add(LEFT);
        test_app.sectors.add(TOP);
        test_app.sectors.add(BOTTOM);
        test_app
            .sectors
            .add(RIGHT)
            .with_asteroids(SectorAsteroidBuilder::new());
        for (from, to) in [(LEFT, TOP), (LEFT, BOTTOM), (TOP, RIGHT), (BOTTOM, RIGHT)] {
            test_app.gate_pairs.add(
                LocalHexPosition::new(from, Vec2::X),
                LocalHexPosition::new(to, Vec2::NEG_X),
            );
        }

        let mut app = test_app.build();
        test_breadth_search(app.world_mut(), LEFT, 0, 5, vec![(2, RIGHT)]);
    }

    /// Everyone needs to choose the same sector in multiplayer, but entities are different on every machine.
    #[test]
    fn sectors_with_the_same_distance_are_always_returned_in_the_same_order() {
        for sectors in [[LEFT, RIGHT], [RIGHT, LEFT]] {
            let mut test_app = TestApp::default();
            test_app.sectors.add(CENTER);
            for sector in sectors {
                test_app
                    .sectors
                    .add(sector)
                    .with_asteroids(SectorAsteroidBuilder::new());
                test_app.gate_pairs.add(
                    LocalHexPosition::new(CENTER, Vec2::X),
                    LocalHexPosition::new(sector, Vec2::NEG_X),
                );
            }

            let mut app = test_app.build();
            test_breadth_search(app.world_mut(), CENTER, 0, 5, vec![(1, LEFT), (1, RIGHT)]);
        }
    }
}
