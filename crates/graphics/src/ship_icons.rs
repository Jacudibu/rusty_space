use crate::{SpriteHandles, z_layers};
use bevy::color::Color;
use bevy::math::Vec2;
use bevy::prelude::{Added, Commands, Entity, Name, Query, Res, Sprite, Transform};
use common::components::{IconImage, Ship, ShipIcon};
use common::session_data::ShipConfigurationManifest;
use game_data::ItemManifest;

/// Draws whatever the owner has placed on top of the hull. It's part of the ship, so it also turns around with it.
///
/// Ships never change their configuration, so there's nothing to update afterwards.
pub fn add_icons_to_ships(
    mut commands: Commands,
    sprites: Res<SpriteHandles>,
    items: Res<ItemManifest>,
    configurations: Res<ShipConfigurationManifest>,
    new_ships: Query<(Entity, &Name, &Ship), Added<Ship>>,
) {
    for (entity, name, ship) in &new_ships {
        let Some(configuration) = configurations.get_by_id(&ship.config_id()) else {
            continue;
        };
        let design = &configuration.design;
        let hull_size = sprites.ship_hulls[&design.hull].size;
        let scale = hull_size.min_element() / ShipIcon::HULL_SIZE;
        for (index, sub_icon) in design.icon.sub_icons.iter().enumerate() {
            let color = match sub_icon.image {
                IconImage::Item(id) => items[id].color,
                IconImage::Picture(_) | IconImage::Sign(_) | IconImage::ShipModule(_) => {
                    Color::WHITE
                }
            };
            let layer = z_layers::SHIP_ICON + index as f32 * z_layers::DISTANCE_BETWEEN_SHIP_ICONS;
            commands.entity(entity).with_child((
                Name::new(format!("{name} (Icon)")),
                Sprite {
                    image: sprites.get_icon_image(&sub_icon.image).clone(),
                    color,
                    custom_size: Some(Vec2::splat(sub_icon.size * scale)),
                    ..Default::default()
                },
                Transform::from_translation((sub_icon.position * scale).extend(layer)),
            ));
        }
    }
}
