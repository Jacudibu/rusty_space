use crate::highlighted_corners;
use bevy::asset::{AssetServer, Assets, Handle};
use bevy::image::Image;
use bevy::platform::collections::HashMap;
use bevy::prelude::{Resource, World};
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

/// The images for something that can be selected by the player.
#[derive(Debug, Clone)]
pub struct SelectableSprite {
    pub default: Handle<Image>,
    /// The same image as [Self::default], but with highlighted corners.
    pub selected: Handle<Image>,
}

impl SpriteHandles {
    /// Loads the images for everything that's part of the already loaded [GameData](game_data::GameData).
    pub(crate) fn load(asset_directory: &Path, world: &mut World) -> Self {
        let asset_server = world.resource::<AssetServer>().clone();
        world.resource_scope::<Assets<Image>, _>(|world, mut images| {
            let mut load_selectable = |path: &Path| SelectableSprite {
                default: asset_server.load(path.to_path_buf()),
                selected: highlighted_corners::generate(&asset_directory.join(path), &mut images),
            };

            Self {
                gate: load_selectable(Path::new("sprites/gate.png")),
                planet: load_selectable(Path::new("sprites/planet.png")),
                star: load_selectable(Path::new("sprites/star.png")),
                station: load_selectable(Path::new("sprites/station.png")),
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
                construction_site: asset_server.load("sprites/construction_site.png"),
                icon_unknown: asset_server.load("sprites/items/unknown.png"),
                icon_ship: asset_server.load("sprites/ships/ship_fighter.png"),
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
