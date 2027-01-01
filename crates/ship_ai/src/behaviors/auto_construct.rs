use crate::utility::assignments::Assignments;
use crate::utility::danger::DangerSearch;
use crate::utility::idle_ships::IdleShips;
use crate::utility::trade_plan::STOP_COST;
use bevy::prelude::{Entity, MessageWriter, Query};
use common::commands::{InsertTaskIntoQueueCommand, TaskInsertionMode};
use common::components::task_kind::TaskKind;
use common::components::task_queue::TaskQueue;
use common::components::{ConstructionSite, Owner};
use common::sector_ownership::SectorOwnership;
use common::types::entity_wrappers::{ConstructionSiteEntity, SectorEntity};
use common::types::sector_position::SectorPosition;
use common::types::ship_behaviors::AutoConstructBehavior;
use common::types::ship_tasks::Construct;
use navigation::Distances;

#[allow(clippy::too_many_arguments)]
pub fn handle_idle_ships(
    mut ships: IdleShips<AutoConstructBehavior>,
    task_queues: Query<(Entity, &TaskQueue)>,
    all_construction_sites: Query<(Entity, &ConstructionSite)>,
    owners: Query<&Owner>,
    ownership: SectorOwnership,
    danger: DangerSearch,
    mut distances: Distances,
    mut task_writer: MessageWriter<InsertTaskIntoQueueCommand>,
) {
    let ships = ships.take_due();
    if ships.is_empty() || all_construction_sites.is_empty() {
        return;
    }

    let mut builders = Assignments::from_tasks(task_queues, |_, task| match task {
        TaskKind::Construct { data } => Some((data.target.into(), 1)),
        _ => None,
    });

    let danger = danger.find();
    for ship in ships {
        let owner = owners.get(ship.entity).ok();
        let is_safe =
            |sector| owner.is_none_or(|owner| !danger.threatens(owner.faction_id, sector));
        let Some(build_site) = distances.position_of(ship.entity).and_then(|position| {
            find_build_site(
                position,
                &all_construction_sites,
                &ownership,
                &builders,
                is_safe,
                &mut distances,
            )
        }) else {
            continue;
        };

        builders.add(build_site, 1);
        task_writer.write(InsertTaskIntoQueueCommand {
            entity: ship.entity,
            task: Construct { target: build_site }.into(),
            insertion_mode: TaskInsertionMode::Append,
        });
    }
}

/// Close construction sites are preferred, but the more builders there are, the less attractive they become.
/// There's nothing to do at those without any power, and colonies don't need any help.
#[must_use]
fn find_build_site(
    position: SectorPosition,
    all_construction_sites: &Query<(Entity, &ConstructionSite)>,
    ownership: &SectorOwnership,
    builders: &Assignments,
    is_safe: impl Fn(SectorEntity) -> bool,
    distances: &mut Distances,
) -> Option<ConstructionSiteEntity> {
    all_construction_sites
        .iter()
        .filter(|(_, site)| site.needs_ships() && ownership.has_power(site.station))
        .filter_map(|(entity, site)| {
            let site_position = distances.position_of(entity)?;
            if !is_safe(site_position.sector) {
                return None;
            }
            let distance = distances.between(position, site_position)?;
            let cost = (distance + STOP_COST) as u64 * (builders.get(entity) + 1) as u64;
            Some(((cost, site.id), entity))
        })
        .min_by_key(|(key, _)| *key)
        .map(|(_, entity)| entity.into())
}

#[cfg(test)]
mod test {
    use crate::test_helpers::*;
    use bevy::prelude::{App, Entity, Vec2};
    use common::components::ship_behavior::ShipBehavior;
    use common::components::task_kind::TaskKind;
    use common::components::task_queue::TaskQueue;
    use common::components::{ConstructionSite, Owner};
    use common::session_data::ship_configs::MOCK_CONSTRUCTION_SHIP_CONFIG_ID;
    use common::simulation_time::SimulationTimestamp;
    use common::types::local_hex_position::LocalHexPosition;
    use common::types::persistent_entity_id::PersistentFactionId;
    use common::types::ship_behaviors::AutoConstructBehavior;
    use game_data::{ConstructableModuleId, REFINED_METALS_PRODUCTION_MODULE_T0_ID};
    use hexx::Hex;

    const UNREACHABLE_SECTOR: Hex = Hex::new(5, 5);

    /// All ships start in the center of the left sector.
    fn create_app<const SHIPS: usize>(sites: &[LocalHexPosition]) -> (App, [Entity; SHIPS]) {
        let mut universe = create_test_app();
        let faction = PersistentFactionId::next();
        for sector in [LEFT_SECTOR, RIGHT_SECTOR, UNREACHABLE_SECTOR] {
            universe.sectors.add(sector).with_owner(faction);
        }
        universe
            .gate_pairs
            .add(left(250.0, 0.0), right(-250.0, 0.0));

        for (i, position) in sites.iter().enumerate() {
            let name = format!("Station {i}");
            universe
                .stations
                .add(position.clone(), name, faction)
                .with_construction_site(vec![ConstructableModuleId::ProductionModule(
                    REFINED_METALS_PRODUCTION_MODULE_T0_ID,
                )]);
        }
        add_ships(&mut universe, MOCK_CONSTRUCTION_SHIP_CONFIG_ID, SHIPS);
        for ship in &mut universe.ships.data {
            ship.position.local_position = Vec2::ZERO;
        }

        let mut app = universe.build();
        let ships = find_ships(&mut app);
        (app, ships)
    }

    fn start_building(app: &mut App, ships: &[Entity]) {
        for ship in ships {
            app.world_mut().entity_mut(*ship).insert(ShipBehavior::new(
                AutoConstructBehavior {},
                SimulationTimestamp::MIN,
            ));
        }
        app.update();
    }

    /// The amount of builders for each of the construction sites.
    fn builders<const SITES: usize>(app: &mut App) -> [usize; SITES] {
        let world = app.world_mut();
        let mut sites: Vec<_> = world
            .query::<(Entity, &ConstructionSite)>()
            .iter(world)
            .map(|(entity, x)| (x.id, entity))
            .collect();
        sites.sort();

        let targets: Vec<Entity> = world
            .query::<&TaskQueue>()
            .iter(world)
            .flat_map(|x| x.kinds())
            .filter_map(|x| match x {
                TaskKind::Construct { data } => Some(data.target.into()),
                _ => None,
            })
            .collect();
        std::array::from_fn(|i| targets.iter().filter(|x| **x == sites[i].1).count())
    }

    #[test]
    fn builders_spread_out_over_all_construction_sites() {
        let sites = [
            left(200.0, 0.0),
            left(-200.0, 0.0),
            left(0.0, 200.0),
            left(0.0, -200.0),
        ];
        let (mut app, ships) = create_app::<12>(&sites);
        start_building(&mut app, &ships);
        assert_eq!([3; 4], builders(&mut app));
    }

    #[test]
    fn builders_that_are_already_on_their_way_are_taken_into_account() {
        let sites = [left(150.0, 0.0), left(-200.0, 0.0)];
        let (mut app, [first, second]) = create_app(&sites);
        start_building(&mut app, &[first]);
        assert_eq!([1, 0], builders(&mut app));
        start_building(&mut app, &[second]);
        assert_eq!([1, 1], builders(&mut app));
    }

    #[test]
    fn other_sectors_have_to_wait_until_there_are_enough_builders() {
        let sites = [right(0.0, 0.0), left(0.0, 100.0)];

        let (mut app, ships) = create_app::<1>(&sites);
        start_building(&mut app, &ships);
        assert_eq!([0, 1], builders(&mut app));

        let (mut app, ships) = create_app::<3>(&sites);
        start_building(&mut app, &ships);
        assert_eq!([1, 2], builders(&mut app));
    }

    #[test]
    fn construction_sites_without_power_are_ignored() {
        let (mut app, ships) = create_app::<5>(&[left(100.0, 0.0), right(0.0, 100.0)]);
        let sector = find_sector(&mut app, LEFT_SECTOR);
        app.world_mut().entity_mut(sector).remove::<Owner>();
        start_building(&mut app, &ships);
        assert_eq!([0, 5], builders(&mut app));
    }

    #[test]
    fn construction_sites_which_can_not_be_reached_are_ignored() {
        let unreachable = LocalHexPosition::new(UNREACHABLE_SECTOR, Vec2::ZERO);
        let (mut app, ships) = create_app::<5>(&[unreachable, left(0.0, 100.0)]);
        start_building(&mut app, &ships);
        assert_eq!([0, 5], builders(&mut app));
    }
}
