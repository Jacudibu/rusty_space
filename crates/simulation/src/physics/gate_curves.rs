use bevy::prelude::{Query, With, warn_once};
use common::components::{GateConnection, GateExit, MovingGateConnection, Sector};
use common::types::sector_position::SectorPosition;

/// Ships travel along these curves, so they need to be updated whenever the gates move.
pub fn update_transit_curves(
    connections: Query<&GateConnection, With<MovingGateConnection>>,
    mut gates: Query<(&mut GateExit, &SectorPosition)>,
    sectors: Query<&Sector>,
) {
    for connection in connections.iter() {
        let Ok([(mut from_exit, from), (mut to_exit, to)]) =
            gates.get_many_mut([connection.from.into(), connection.to.into()])
        else {
            warn_once!("There's a gate connection without gates!");
            continue;
        };

        for (gate_exit, enter, exit) in [(&mut from_exit, from, to), (&mut to_exit, to, from)] {
            if let Some(enter_position) = enter.relative_to(exit.sector, &sectors) {
                gate_exit.transit_curve =
                    GateConnection::calculate_curve(enter_position, exit.local_position);
            }
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::plugin::SimulationPlugin;
    use bevy::prelude::Vec2;
    use common::types::celestial_mass::{CelestialMass, SolarMass};
    use persistence::data::CelestialKindSaveData;
    use test_utils::helpers::*;
    use test_utils::test_app::TestApp;
    use universe_builder::celestial_builder::SectorCelestialBuilder;

    #[test]
    fn curves_follow_moving_gates() {
        let mut universe = TestApp::default()
            .with_one_tick_per_update()
            .with_setup(|app| {
                app.add_plugins(SimulationPlugin);
            });
        universe.sectors.add(LEFT_SECTOR).with_celestial(
            SectorCelestialBuilder::new(CelestialKindSaveData::Star, Vec2::ZERO)
                .with_mass(CelestialMass::SolarMass(SolarMass::from_solar_mass(1, 0))),
        );
        universe.sectors.add(RIGHT_SECTOR);
        universe
            .gate_pairs
            .add(left(250.0, 0.0), right(-250.0, 0.0));
        let mut app = universe.build();

        let left_sector = find_sector(&mut app, LEFT_SECTOR);
        let right_sector = find_sector(&mut app, RIGHT_SECTOR);
        let offset =
            get::<Sector>(&app, right_sector).offset_from(get::<Sector>(&app, left_sector));
        run_ticks(&mut app, 100);

        let mut gates = app.world_mut().query::<(&GateExit, &SectorPosition)>();
        let (moving, stationary): (Vec<_>, Vec<_>) = gates
            .iter(app.world())
            .partition(|(_, position)| left_sector == position.sector);
        let ([(moving_gate, moving)], [(stationary_gate, stationary)]) =
            (&moving[..], &stationary[..])
        else {
            panic!("There should be one gate in each sector");
        };
        let moving_position = moving.local_position;
        let stationary_position = stationary.local_position;
        assert_eq!(Vec2::new(-250.0, 0.0), stationary_position);
        assert!(moving_position.distance(Vec2::new(250.0, 0.0)) > 1.0);

        // Curves are always relative to the sector they are leading to
        for (gate, start, end) in [
            (moving_gate, moving_position - offset, stationary_position),
            (
                stationary_gate,
                stationary_position + offset,
                moving_position,
            ),
        ] {
            assert!(gate.transit_curve.position(0.0).distance(start) < 0.001);
            assert!(gate.transit_curve.position(1.0).distance(end) < 0.001);
        }
    }
}
