use bevy::prelude::Vec2;
use common::components::ConstantOrbit;
use common::simulation_time::SimulationTime;
use common::types::celestial_mass::CelestialMass;
use persistence::data::OrbitSaveData;

/// Continues with the orbit from a save file, or starts a new one if something has just been created.
pub(crate) fn create_orbit(
    data: Option<OrbitSaveData>,
    local_position: Vec2,
    center_mass: &CelestialMass,
    simulation_time: &SimulationTime,
) -> ConstantOrbit {
    match data {
        Some(data) => {
            let orbit = ConstantOrbit::new(data.radius, data.start_angle, center_mass);
            orbit.with_lock(data.is_locked)
        }
        None => ConstantOrbit::starting_from(local_position, center_mass, simulation_time),
    }
}
