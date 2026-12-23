use bevy::color::Alpha;
use bevy::platform::collections::{HashMap, HashSet};
use bevy::prelude::{Commands, Query, Res, ResMut, Resource, Sprite, Time, With};
use common::components::Asteroid;
use common::constants;
use common::simulation_time::{
    CurrentSimulationTimestamp, Milliseconds, SimulationTime, SimulationTimestamp,
};
use common::types::entity_id_map::AsteroidIdMap;
use common::types::entity_wrappers::AsteroidEntity;

const FADE_OUT_DURATION: Milliseconds = constants::ONE_SECOND_IN_MILLISECONDS;

#[derive(Resource, Default)]
pub struct FadingAsteroidsIn {
    pub asteroids: HashSet<AsteroidEntity>,
}

/// Asteroids which are about to disappear, and when that's going to happen.
#[derive(Resource, Default)]
pub struct FadingAsteroidsOut {
    asteroids: HashMap<AsteroidEntity, SimulationTimestamp>,
}

impl FadingAsteroidsOut {
    pub fn insert(&mut self, asteroid: AsteroidEntity, now: CurrentSimulationTimestamp) {
        self.asteroids
            .insert(asteroid, now.add_milliseconds(FADE_OUT_DURATION));
    }
}

/// None of these asteroids will exist in the next universe.
pub fn reset_fading_asteroids(
    mut fading_in: ResMut<FadingAsteroidsIn>,
    mut fading_out: ResMut<FadingAsteroidsOut>,
) {
    *fading_in = Default::default();
    *fading_out = Default::default();
}

/// Despawns asteroids once they've been completely faded out.
/// This is part of the simulation, so it mustn't depend on anything visual.
pub fn despawn_faded_out_asteroids(
    mut commands: Commands,
    simulation_time: Res<SimulationTime>,
    mut fading_asteroids: ResMut<FadingAsteroidsOut>,
    mut asteroid_id_map: ResMut<AsteroidIdMap>,
) {
    let now = simulation_time.now();

    fading_asteroids.asteroids.retain(|entity, despawn_at| {
        if now.has_not_passed(*despawn_at) {
            return true;
        }

        asteroid_id_map.remove_by_entity(entity);
        commands.entity(entity.into()).despawn();
        false
    });
}

/// Fades asteroid alpha values to 0.
pub fn fade_asteroids_out(
    time: Res<Time>,
    fading_asteroids: Res<FadingAsteroidsOut>,
    mut asteroid_query: Query<&mut Sprite, With<Asteroid>>,
) {
    for entity in fading_asteroids.asteroids.keys() {
        if let Ok(mut sprite) = asteroid_query.get_mut(entity.into()) {
            let new_alpha = (sprite.color.alpha() - time.delta_secs()).max(0.0);
            sprite.color.set_alpha(new_alpha);
        }
    }
}

/// Fades asteroids alpha values to 1
pub fn fade_asteroids_in(
    time: Res<Time>,
    mut fading_asteroids: ResMut<FadingAsteroidsIn>,
    mut asteroid_query: Query<&mut Sprite, With<Asteroid>>,
) {
    fading_asteroids.asteroids.retain(|entity| {
        let Ok(mut sprite) = asteroid_query.get_mut(entity.into()) else {
            return false;
        };

        let new_alpha = (sprite.color.alpha() + time.delta_secs()).min(1.0);
        sprite.color.set_alpha(new_alpha);
        new_alpha < 1.0
    });
}
