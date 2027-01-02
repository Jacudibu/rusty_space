use bevy::ecs::entity::{EntityHashMap, EntityHashSet};
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Entity, Query, Res, With, Without};
use common::components::ship_task::ShipTask;
use common::components::{ConstantOrbit, IsDocked, Sector, SectorWithCelestials};
use common::sector_upgrades::SectorUpgrades;
use common::simulation_time::SimulationTime;
use common::types::map_layout::MapLayout;
use common::types::precomputed_orbit_directions::PrecomputedOrbitDirections;
use common::types::sector_position::SectorPosition;
use common::types::ship_tasks::Construct;
use game_data::UpgradeEffect;

/// Ships that are building something right now. They aren't in orbit themselves, but stay next to their construction site.
#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
pub struct Builders<'w, 's> {
    map_layout: Res<'w, MapLayout>,
    sectors: Query<'w, 's, &'static Sector>,
    ships: Query<
        'w,
        's,
        (&'static ShipTask<Construct>, &'static mut SectorPosition),
        (Without<ConstantOrbit>, Without<IsDocked>),
    >,
}

/// Everything moves around the center of its sector, unless an [upgrade](UpgradeEffect::StopOrbits) keeps it in place.
/// Ships move by the same distance as whatever they are building.
pub fn orbit_system(
    time: Res<SimulationTime>,
    orbit_directions: Res<PrecomputedOrbitDirections>,
    sectors: Query<Entity, With<SectorWithCelestials>>,
    upgrades: SectorUpgrades,
    mut orbits: Query<(&mut ConstantOrbit, &mut SectorPosition)>,
    mut builders: Builders,
) {
    let locked_sectors: EntityHashSet = sectors
        .iter()
        .filter(|x| upgrades.is_active((*x).into(), UpgradeEffect::StopOrbits))
        .collect();

    let sites = builders.ships.iter().map(|(task, _)| task.target.into());
    let previous_positions: EntityHashMap<SectorPosition> = sites
        .filter_map(|site| Some((site, *orbits.get(site).ok()?.1)))
        .collect();

    orbits.par_iter_mut().for_each(|(mut orbit, mut position)| {
        let is_locked = locked_sectors.contains(&Entity::from(position.sector));
        if orbit.is_locked() != is_locked {
            orbit.set_locked(is_locked, &time);
        }
        position.local_position =
            orbit_directions.local_position(orbit.radius(), orbit.angle_at(&time));
    });

    for (task, mut position) in &mut builders.ships {
        let site = Entity::from(task.target);
        let Some(previous) = previous_positions.get(&site) else {
            continue;
        };
        let (Ok((_, current)), Ok(sector)) = (
            orbits.get(site),
            builders.sectors.get(position.sector.into()),
        ) else {
            continue;
        };
        if position.sector != current.sector {
            continue;
        }

        let moved = position.local_position + current.local_position - previous.local_position;
        let layout = &builders.map_layout;
        position.local_position = match layout.is_within_sector(sector.size, moved) {
            true => moved,
            false => layout.closest_position_within_sector(sector.size, moved),
        };
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use bevy::prelude::{FixedUpdate, Vec2};
    use common::components::Station;
    use common::types::local_hex_position::LocalHexPosition;
    use common::types::persistent_entity_id::PersistentFactionId;
    use hexx::Hex;
    use persistence::data::CelestialKindSaveData;
    use test_utils::test_app::TestApp;
    use universe_builder::celestial_builder::SectorCelestialBuilder;

    #[test]
    fn stations_may_orbit_a_planet() {
        let mut universe = TestApp::default().with_one_tick_per_update();
        universe
            .sectors
            .add(Hex::ZERO)
            .with_celestial(SectorCelestialBuilder::new(
                CelestialKindSaveData::Terrestrial { ores: Vec::new() },
                Vec2::ZERO,
            ));
        let start = Vec2::new(200.0, 0.0);
        universe.stations.add(
            LocalHexPosition::new(Hex::ZERO, start),
            "Station",
            PersistentFactionId::next(),
        );

        let mut app = universe.build();
        app.add_systems(FixedUpdate, orbit_system);
        for _ in 0..100 {
            app.update();
        }

        let position = app
            .world_mut()
            .query_filtered::<&SectorPosition, With<Station>>()
            .single(app.world())
            .unwrap()
            .local_position;
        assert!(position.y > 0.0);
        assert!(position.distance(start) < 1.0);
    }
}
