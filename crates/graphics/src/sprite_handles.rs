use crate::highlighted_corners;
use crate::svg::Svg;
use bevy::asset::{AssetServer, Assets, Handle};
use bevy::color::Color;
use bevy::image::Image;
use bevy::math::Vec2;
use bevy::platform::collections::HashMap;
use bevy::prelude::{Resource, Sprite, World, error};
use common::components::SelectableEntity;
use common::session_data::ShipConfigurationManifest;
use game_data::{
    AsteroidDataId, AsteroidManifest, ItemId, ItemManifest, ShipHullId, ShipHullManifest,
};
use std::path::Path;

/// The images for everything that's displayed inside the universe.
#[derive(Resource)]
pub struct SpriteHandles {
    pub gate: SelectableSprite,
    pub planet: SelectableSprite,
    pub star: SelectableSprite,
    pub station: SelectableSprite,
    pub asteroids: HashMap<AsteroidDataId, SelectableSprite>,
    pub ship_hulls: HashMap<ShipHullId, SelectableSprite>,
    pub items: HashMap<ItemId, Handle<Image>>,
    pub construction_site: Handle<Image>,
    pub icon_unknown: Handle<Image>,
    pub icon_ship: Handle<Image>,
}

/// The size of everything in [SpriteHandles] that's only an icon for something else.
pub(crate) const ICON_SIZE: Vec2 = Vec2::splat(16.0);

/// The images for something that can be selected by the player.
#[derive(Debug, Clone)]
pub struct SelectableSprite {
    pub default: Handle<Image>,
    /// The same image as [Self::default], but with highlighted corners.
    pub selected: Handle<Image>,
    /// The size of [Self::default] inside a sector. That's not the same as the amount of its pixels.
    pub size: Vec2,
}

impl SelectableSprite {
    fn load(
        path: &Path,
        asset_directory: &Path,
        asset_server: &AssetServer,
        images: &mut Assets<Image>,
    ) -> Self {
        let default = asset_server.load(path.to_path_buf());
        match Svg::read(&asset_directory.join(path)) {
            Ok(svg) => Self {
                default,
                selected: images.add(highlighted_corners::generate(&svg)),
                size: svg.size(),
            },
            Err(e) => {
                error!("Unable to load {}: {e}", path.display());
                Self {
                    selected: default.clone(),
                    default,
                    size: ICON_SIZE,
                }
            }
        }
    }

    pub fn create_sprite(&self, color: Color) -> Sprite {
        Sprite {
            image: self.default.clone(),
            custom_size: Some(self.size),
            color,
            ..Default::default()
        }
    }

    /// Swaps the image of an already existing sprite.
    pub(crate) fn set_selected(&self, sprite: &mut Sprite, is_selected: bool) {
        if is_selected {
            sprite.image = self.selected.clone();
            sprite.custom_size = Some(self.size + 2.0 * highlighted_corners::BORDER);
        } else {
            sprite.image = self.default.clone();
            sprite.custom_size = Some(self.size);
        }
    }
}

impl SpriteHandles {
    /// Loads the images for everything that's part of the already loaded [GameData](game_data::GameData).
    pub(crate) fn load(asset_directory: &Path, world: &mut World) -> Self {
        let asset_server = world.resource::<AssetServer>().clone();
        world.resource_scope::<Assets<Image>, _>(|world, mut images| {
            let mut load_selectable = |path: &Path| {
                SelectableSprite::load(path, asset_directory, &asset_server, &mut images)
            };

            Self {
                gate: load_selectable(Path::new("sprites/gate.svg")),
                planet: load_selectable(Path::new("sprites/planet.svg")),
                star: load_selectable(Path::new("sprites/star.svg")),
                station: load_selectable(Path::new("sprites/station.svg")),
                asteroids: world
                    .resource::<AsteroidManifest>()
                    .iter()
                    .map(|(id, asteroid)| (*id, load_selectable(&asteroid.sprite)))
                    .collect(),
                ship_hulls: world
                    .resource::<ShipHullManifest>()
                    .iter()
                    .map(|(id, hull)| (*id, load_selectable(&hull.sprite)))
                    .collect(),
                items: world
                    .resource::<ItemManifest>()
                    .iter()
                    .map(|(id, item)| (*id, asset_server.load(item.icon.clone())))
                    .collect(),
                construction_site: asset_server.load("sprites/construction_site.svg"),
                icon_unknown: asset_server.load("sprites/items/unknown.svg"),
                icon_ship: asset_server.load("sprites/ships/ship_fighter.svg"),
            }
        })
    }

    pub fn get(
        &self,
        entity: &SelectableEntity,
        ship_configurations: &ShipConfigurationManifest,
    ) -> &SelectableSprite {
        match entity {
            SelectableEntity::Asteroid(id) => &self.asteroids[id],
            SelectableEntity::Gate => &self.gate,
            SelectableEntity::Celestial => &self.planet,
            SelectableEntity::Ship(id) => {
                // TODO: These sprites should be customizable per config by the user to some degree
                let configuration = ship_configurations.get_by_id(id).unwrap();
                &self.ship_hulls[&configuration.parts.hull]
            }
            SelectableEntity::Star => &self.star,
            SelectableEntity::Station => &self.station,
        }
    }
}
