use bevy::color::Alpha;
use bevy::prelude::{
    Added, Commands, Component, Entity, Query, Res, Sprite, State, Time, With, Without,
};
use common::components::{Asteroid, DespawningAsteroid};
use common::states::ApplicationState;

/// Asteroids which have just appeared and aren't completely visible yet.
#[derive(Component)]
pub struct FadingIn;

/// Asteroids which are part of a save file have been there all along, only those that appear whilst playing fade in.
#[allow(clippy::type_complexity)]
pub fn fade_in_new_asteroids(
    mut commands: Commands,
    state: Res<State<ApplicationState>>,
    mut new_asteroids: Query<(Entity, &mut Sprite), (With<Asteroid>, Added<Sprite>)>,
) {
    if state.get() != &ApplicationState::InGame {
        return;
    }

    for (entity, mut sprite) in &mut new_asteroids {
        sprite.color.set_alpha(0.0);
        commands.entity(entity).insert(FadingIn);
    }
}

pub fn fade_asteroids_in(
    mut commands: Commands,
    time: Res<Time>,
    mut asteroids: Query<(Entity, &mut Sprite, &FadingIn), Without<DespawningAsteroid>>,
) {
    for (entity, mut sprite, _) in &mut asteroids {
        let new_alpha = (sprite.color.alpha() + time.delta_secs()).min(1.0);
        sprite.color.set_alpha(new_alpha);
        if new_alpha >= 1.0 {
            commands.entity(entity).remove::<FadingIn>();
        }
    }
}

pub fn fade_asteroids_out(
    time: Res<Time>,
    mut asteroids: Query<(&mut Sprite, &DespawningAsteroid)>,
) {
    for (mut sprite, _) in &mut asteroids {
        let new_alpha = (sprite.color.alpha() - time.delta_secs()).max(0.0);
        sprite.color.set_alpha(new_alpha);
    }
}
