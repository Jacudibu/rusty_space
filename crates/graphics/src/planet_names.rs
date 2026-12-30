use crate::z_layers;
use bevy::math::Vec3;
use bevy::prelude::{
    Added, Changed, Children, Commands, Component, DetectChangesMut, Entity, Name, Projection,
    Query, Text2d, TextFont, Transform, Visibility, With, Without,
};
use bevy::sprite::Anchor;
use common::components::SelectableEntity;
use common::components::celestials::{Celestial, Star};
use player_input::MainCamera;

/// Far enough away to leave some space for the circles around colonies.
const DISTANCE_TO_PLANET: f32 = 8.0;
/// In pixels on the screen, no matter how far away the camera is.
const FONT_SIZE: f32 = 14.0;
/// Names would be much larger than the planets themselves if the camera is even further away. That's the size of a pixel
/// in world space.
const MAX_PIXEL_SIZE: f32 = 5.0;

/// The text below a planet.
#[derive(Component)]
pub struct PlanetName;

/// Everyone should be able to talk about a planet without having to click on it first.
#[allow(clippy::type_complexity)]
pub fn add_names_to_planets(
    mut commands: Commands,
    new_planets: Query<(Entity, &Name), (Added<Transform>, With<Celestial>, Without<Star>)>,
) {
    for (planet, name) in &new_planets {
        let distance = SelectableEntity::Celestial.radius() + DISTANCE_TO_PLANET;
        commands.entity(planet).with_child((
            Name::new(format!("{name} (Name)")),
            PlanetName,
            Text2d::new(name.as_str()),
            TextFont::from_font_size(FONT_SIZE),
            Anchor::TOP_CENTER,
            Transform::from_xyz(0.0, -distance, z_layers::PLANET_NAME),
        ));
    }
}

/// Whoever owns a planet may rename it.
#[allow(clippy::type_complexity)]
pub fn update_names_of_planets(
    renamed_planets: Query<(&Name, &Children), (Changed<Name>, With<Celestial>)>,
    mut texts: Query<&mut Text2d, With<PlanetName>>,
) {
    for (name, children) in &renamed_planets {
        for child in children {
            if let Ok(mut text) = texts.get_mut(*child) {
                text.0 = name.to_string();
            }
        }
    }
}

/// They always have the same size on the screen.
pub fn keep_names_readable(
    cameras: Query<&Projection, With<MainCamera>>,
    mut names: Query<(&mut Transform, &mut Visibility), With<PlanetName>>,
) {
    let Ok(Projection::Orthographic(projection)) = cameras.single() else {
        return;
    };
    let pixel_size = projection.scale;
    let scale = Vec3::splat(pixel_size);
    let is_visible = pixel_size <= MAX_PIXEL_SIZE;
    for (mut transform, mut visibility) in &mut names {
        if transform.scale != scale {
            transform.scale = scale;
        }
        visibility.set_if_neq(if is_visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}
