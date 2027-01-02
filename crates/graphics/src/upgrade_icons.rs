//! Small icons below every generator which show what's been added to it.

use crate::{SpriteHandles, z_layers};
use bevy::color::Color;
use bevy::math::{Vec2, Vec3};
use bevy::prelude::{
    Added, Changed, ChildOf, Commands, Component, Entity, Name, Or, Query, Res, Sprite, Transform,
};
use common::components::Generator;
use game_data::GeneratorUpgradeId;

/// The same units as everything else inside a sector.
const ICON_SIZE: f32 = 8.0;
const EDGE: f32 = 1.0;
const PADDING: f32 = 1.5;
const BADGE_SIZE: f32 = ICON_SIZE + 2.0 * PADDING;
const DISTANCE: f32 = 2.5;

const BACKGROUND_COLOR: Color = Color::srgb(0.1, 0.1, 0.1);
const RUNNING_COLOR: Color = Color::srgb(0.3, 0.3, 0.3);
/// The same one as in the GUI.
const STOPPED_COLOR: Color = Color::srgb(1.0, 0.65, 0.0);

/// What's below a generator right now.
#[derive(Component, Default)]
pub struct DisplayedUpgrades {
    upgrades: Vec<DisplayedUpgrade>,
    badges: Vec<Entity>,
}

#[derive(Copy, Clone, PartialEq)]
struct DisplayedUpgrade {
    id: GeneratorUpgradeId,
    is_running: bool,
}

/// One of the badges, which are children of their generator.
#[derive(Component)]
pub struct UpgradeIconSprite {
    pub upgrade: GeneratorUpgradeId,
    /// Otherwise, it has an orange edge.
    pub is_running: bool,
}

/// There's one icon for each of them, even if all of them do the same thing.
#[allow(clippy::type_complexity)]
pub fn update_upgrade_icons(
    mut commands: Commands,
    generators: Query<
        (
            Entity,
            &Name,
            &Generator,
            &Sprite,
            Option<&DisplayedUpgrades>,
        ),
        Or<(Changed<Generator>, Added<Sprite>)>,
    >,
    sprites: Res<SpriteHandles>,
) {
    for (entity, name, generator, sprite, displayed) in &generators {
        let installed = generator.upgrades.installed.iter();
        let upgrades: Vec<_> = installed
            .flat_map(|x| {
                let upgrade = DisplayedUpgrade {
                    id: x.id,
                    is_running: x.is_running(),
                };
                std::iter::repeat_n(upgrade, x.amount as usize)
            })
            .collect();
        let previous = displayed.as_ref().map_or(&[][..], |x| &x.upgrades);
        if previous == upgrades {
            continue;
        }
        for badge in displayed.iter().flat_map(|x| &x.badges) {
            commands.entity(*badge).despawn();
        }

        let radius = sprite.custom_size.map_or(0.0, |x| x.y / 2.0);
        let width = BADGE_SIZE + DISTANCE;
        let left = -width * (upgrades.len() as f32 - 1.0) / 2.0;
        let badges = upgrades.iter().enumerate().map(|(index, upgrade)| {
            let position = Vec3::new(
                left + width * index as f32,
                -radius - DISTANCE - BADGE_SIZE / 2.0,
                z_layers::UPGRADE_ICON,
            );
            let edge = match upgrade.is_running {
                true => RUNNING_COLOR,
                false => STOPPED_COLOR,
            };
            let square = |color, size| Sprite::from_color(color, Vec2::splat(size));
            let badge = commands.spawn((
                Name::new(format!("{name} (Upgrade)")),
                UpgradeIconSprite {
                    upgrade: upgrade.id,
                    is_running: upgrade.is_running,
                },
                square(edge, BADGE_SIZE + 2.0 * EDGE),
                Transform::from_translation(position),
                ChildOf(entity),
            ));
            let badge = badge.id();
            commands.spawn((
                Name::new(format!("{name} (Upgrade Background)")),
                square(BACKGROUND_COLOR, BADGE_SIZE),
                Transform::from_xyz(0.0, 0.0, 0.1),
                ChildOf(badge),
            ));
            commands.spawn((
                Name::new(format!("{name} (Upgrade Icon)")),
                Sprite {
                    image: sprites.generator_upgrades[&upgrade.id].clone(),
                    custom_size: Some(Vec2::splat(ICON_SIZE)),
                    ..Default::default()
                },
                Transform::from_xyz(0.0, 0.0, 0.2),
                ChildOf(badge),
            ));
            badge
        });
        let badges = badges.collect();
        commands
            .entity(entity)
            .insert(DisplayedUpgrades { upgrades, badges });
    }
}
