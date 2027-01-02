use crate::{
    asteroids, cargo_crates, combat, construction_sites, evil_gates, gates, generators, physics,
    production, station_destruction, wrecks,
};
use bevy::prelude::{App, Plugin, Time};
use bevy::time::Fixed;
use common::constants;
use common::system_sets::SimulationSystemsPlugin;
use common::types::precomputed_orbit_directions::PrecomputedOrbitDirections;

pub struct SimulationPlugin;
impl Plugin for SimulationPlugin {
    fn build(&self, app: &mut App) {
        SimulationSystemsPlugin::ensure_is_added(app);
        app.init_resource::<PrecomputedOrbitDirections>();
        app.insert_resource(Time::<Fixed>::from_hz(constants::TICKS_PER_SECOND));
        app.add_plugins((
            asteroids::plugin::AsteroidPlugin,
            cargo_crates::CargoCratePlugin,
            combat::CombatPlugin,
            construction_sites::ConstructionSiteUpdaterPlugin,
            evil_gates::EvilGatePlugin,
            gates::GatePlugin,
            generators::GeneratorPlugin,
            physics::plugin::PhysicsPlugin,
            production::plugin::ProductionPlugin,
            station_destruction::StationDestructionPlugin,
            wrecks::WreckPlugin,
        ));
    }
}
