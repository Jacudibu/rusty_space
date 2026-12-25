use bevy::prelude::{Fixed, Query, Res, Time};
use common::components::{AnyInSector, ConstantOrbit, Sector};
use common::simulation_transform::SimulationTransform;
use common::types::precomputed_orbit_directions::PrecomputedOrbitDirections;

pub fn orbit_system(
    time: Res<Time<Fixed>>,
    orbit_directions: Res<PrecomputedOrbitDirections>,
    mut orbits: Query<(&mut ConstantOrbit, &mut SimulationTransform, AnyInSector)>,
    sectors: Query<&Sector>,
) {
    let delta = time.delta_secs();

    orbits
        .par_iter_mut()
        .for_each(|(mut orbit, mut transform, in_sector)| {
            orbit.advance(delta);
            let sector_pos = sectors.get(in_sector.sector().into()).unwrap().world_pos;

            transform.translation = sector_pos
                + orbit_directions.convert_polar_to_local_cartesian(&orbit.polar_coordinates);
        })
}

#[cfg(test)]
mod test {
    use super::*;
    use bevy::prelude::{FixedUpdate, Vec2, With};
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
                CelestialKindSaveData::Terrestrial,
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
            .query_filtered::<&SimulationTransform, With<Station>>()
            .single(app.world())
            .unwrap()
            .translation;
        assert!(position.y > 0.0);
        assert!(position.distance(start) < 1.0);
    }
}
