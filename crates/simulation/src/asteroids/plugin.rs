use crate::asteroids::{collisions, despawning, respawning};
use bevy::app::{App, Plugin};
use bevy::prelude::{FixedUpdate, IntoScheduleConfigs, on_message};
use common::commands::DestroyStationCommand;
use common::events::AsteroidWasFullyMinedEvent;
use common::system_sets::SimulationSystems;

/// ### General Idea
/// Every Sector may have asteroids inside it, defined by its [SectorAsteroidData].
/// All "alive" Asteroids are [inside of a sector](common::components::InSector).
/// There is a fixed amount of asteroids within each sector.
/// Once an asteroid is mined or floats outside the sector borders, it gets removed from the sector
/// and is going to despawn shortly afterwards.
/// Another system keeps track of an ordered Queue with all "dead" asteroids, and spawns a new one
/// once a set [SimulationTimestamp] has been reached.
///
/// Some [upgrades](common::sector_upgrades::SectorUpgrades) of generators change what comes out of that queue, or make sure that
/// nothing does.
///
/// Those in an [AsteroidBelt](common::components::AsteroidBelt) are different: they never leave, and never come back.
pub struct AsteroidPlugin;

impl Plugin for AsteroidPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<AsteroidWasFullyMinedEvent>();
        app.add_message::<DestroyStationCommand>();
        app.add_systems(
            FixedUpdate,
            (
                despawning::on_asteroid_was_fully_mined
                    .run_if(on_message::<AsteroidWasFullyMinedEvent>),
                despawning::update_asteroid_belts.run_if(on_message::<AsteroidWasFullyMinedEvent>),
                despawning::make_asteroids_disappear_when_they_leave_sector,
                despawning::deflect_asteroids,
                despawning::despawn_asteroids,
                respawning::respawn_asteroids,
                collisions::destroy_stations_in_the_way,
            )
                .chain()
                .in_set(SimulationSystems::Asteroids),
        );
    }
}
