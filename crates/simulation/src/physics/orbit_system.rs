use bevy::ecs::entity::EntityHashSet;
use bevy::prelude::{Entity, Query, Res, With};
use common::components::{ConstantOrbit, SectorWithCelestials};
use common::sector_upgrades::SectorUpgrades;
use common::simulation_time::SimulationTime;
use common::types::precomputed_orbit_directions::PrecomputedOrbitDirections;
use common::types::sector_position::SectorPosition;
use game_data::UpgradeEffect;

/// Everything moves around the center of its sector, unless an [upgrade](UpgradeEffect::StopOrbits) keeps it in place.
pub fn orbit_system(
    time: Res<SimulationTime>,
    orbit_directions: Res<PrecomputedOrbitDirections>,
    sectors: Query<Entity, With<SectorWithCelestials>>,
    upgrades: SectorUpgrades,
    mut orbits: Query<(&mut ConstantOrbit, &mut SectorPosition)>,
) {
    let locked_sectors: EntityHashSet = sectors
        .iter()
        .filter(|x| upgrades.is_active((*x).into(), UpgradeEffect::StopOrbits))
        .collect();

    orbits.par_iter_mut().for_each(|(mut orbit, mut position)| {
        let is_locked = locked_sectors.contains(&Entity::from(position.sector));
        if orbit.is_locked() != is_locked {
            orbit.set_locked(is_locked, &time);
        }
        position.local_position =
            orbit_directions.local_position(orbit.radius(), orbit.angle_at(&time));
    })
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
