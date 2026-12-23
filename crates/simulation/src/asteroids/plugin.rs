use crate::asteroids::fading::{FadingAsteroidsIn, FadingAsteroidsOut};
use crate::asteroids::{despawning, fading, respawning};
use bevy::app::{App, Plugin};
use bevy::prelude::{FixedUpdate, IntoScheduleConfigs, OnExit, Update, in_state, on_message};
use common::events::asteroid_was_fully_mined_event::AsteroidWasFullyMinedEvent;
use common::states::{ApplicationState, SimulationState};
use common::system_sets::SimulationSystems;

/// ### General Idea
/// Every Sector may have asteroids inside it, defined by its [SectorAsteroidData].
/// Every Sector keeps track of its "alive" Asteroids inside their `asteroids` variable.
/// There is a fixed amount of asteroids within each sector.
/// Once an asteroid is mined or floats outside the sector borders, it gets removed from the sectors
/// `asteroid` variable and its visibility is turned off.
/// Another system keeps track of an ordered Queue with all "dead" asteroids, resetting their position
/// and visibility once a set [SimulationTimestamp] has been reached.
pub struct AsteroidPlugin;

impl Plugin for AsteroidPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FadingAsteroidsOut>()
            .init_resource::<FadingAsteroidsIn>()
            .add_message::<AsteroidWasFullyMinedEvent>()
            .add_systems(
                FixedUpdate,
                (
                    despawning::on_asteroid_was_fully_mined
                        .run_if(on_message::<AsteroidWasFullyMinedEvent>),
                    despawning::make_asteroids_disappear_when_they_leave_sector,
                    fading::despawn_faded_out_asteroids,
                    respawning::respawn_asteroids,
                )
                    .chain()
                    .in_set(SimulationSystems::Asteroids),
            )
            .add_systems(
                OnExit(ApplicationState::InGame),
                fading::reset_fading_asteroids,
            )
            .add_systems(
                Update,
                (fading::fade_asteroids_out, fading::fade_asteroids_in)
                    .run_if(in_state(SimulationState::Running)),
            );
    }
}
