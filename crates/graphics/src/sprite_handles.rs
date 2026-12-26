use crate::broken_images::BrokenImages;
use crate::highlighted_corners;
use crate::svg::{Svg, SvgLoader, SvgSettings};
use bevy::app::App;
use bevy::asset::{AssetApp, AssetServer, Assets, Handle};
use bevy::color::Color;
use bevy::image::Image;
use bevy::math::Vec2;
use bevy::platform::collections::HashMap;
use bevy::prelude::{Mut, Resource, Sprite, World};
use common::components::SelectableEntity;
use common::session_data::ShipConfigurationManifest;
use game_data::{
    AsteroidDataId, AsteroidManifest, Id, ItemId, ItemManifest, Manifest, ShipHullId,
    ShipHullManifest,
};
use std::path::{Path, PathBuf};

/// The images for everything that's displayed inside the universe.
#[derive(Resource)]
pub struct SpriteHandles {
    pub gate: SelectableSprite,
    /// A shader draws the actual [planets](crate::planets). So `default` is only an icon for the UI, and `selected`
    /// doesn't contain anything but the corners.
    pub planet: SelectableSprite,
    pub star: SelectableSprite,
    pub station: SelectableSprite,
    pub asteroids: HashMap<AsteroidDataId, SelectableSprite>,
    pub ship_hulls: HashMap<ShipHullId, SelectableSprite>,
    pub items: HashMap<ItemId, Handle<Image>>,
    pub tasks: TaskIcons,
    pub construction_site: Handle<Image>,
    pub icon_unknown: Handle<Image>,
    pub icon_ship: Handle<Image>,
}

/// What a ship is doing, or wants to do. These are only used by the UI, which expects premultiplied colors.
pub struct TaskIcons {
    pub awaiting_signal: Handle<Image>,
    pub buy: Handle<Image>,
    pub cancel: Handle<Image>,
    pub dock_at: Handle<Image>,
    pub exchange: Handle<Image>,
    pub follow: Handle<Image>,
    pub idle: Handle<Image>,
    pub move_to: Handle<Image>,
    pub sell: Handle<Image>,
    pub undock: Handle<Image>,
}

/// Shows up in error messages about images that aren't mentioned in any data file.
fn this_file() -> &'static Path {
    Path::new(file!())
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

/// Loads images and remembers which ones didn't work, so all of them can be fixed at once.
struct ImageLoader<'a> {
    asset_directory: &'a Path,
    asset_server: AssetServer,
    images: Mut<'a, Assets<Image>>,
    broken_images: BrokenImages,
}

impl ImageLoader<'_> {
    /// The asset server only notices broken files later on, and doesn't know who needs them. So we need to have a look
    /// ourselves. Anything that's returned for a broken image won't ever be used, as there's going to be an error.
    fn read(&mut self, path: &Path, used_by: &Path) -> Option<Svg> {
        Svg::read(&self.asset_directory.join(path))
            .map_err(|error| self.broken_images.add(path, used_by, error))
            .ok()
    }

    fn load(&mut self, path: &Path, used_by: &Path) -> Handle<Image> {
        match self.read(path, used_by) {
            Some(_) => self.asset_server.load(path.to_path_buf()),
            None => Handle::default(),
        }
    }

    fn load_selectable(&mut self, path: &Path, used_by: &Path) -> SelectableSprite {
        match self.read(path, used_by) {
            Some(svg) => SelectableSprite {
                default: self.asset_server.load(path.to_path_buf()),
                selected: self.images.add(highlighted_corners::generate(&svg)),
                size: svg.size(),
            },
            None => SelectableSprite {
                default: Handle::default(),
                selected: Handle::default(),
                size: ICON_SIZE,
            },
        }
    }

    fn load_planet(&mut self, path: &Path, used_by: &Path) -> SelectableSprite {
        let mut planet = self.load_selectable(path, used_by);
        let corners = highlighted_corners::generate(&Svg::empty(planet.size));
        planet.selected = self.images.add(corners);
        planet
    }

    fn load_task_icon(&mut self, name: &str) -> Handle<Image> {
        let path = PathBuf::from(format!("sprites/task_icons/{name}.svg"));
        match self.read(&path, this_file()) {
            Some(_) => self
                .asset_server
                .load_builder()
                .with_settings(|x: &mut SvgSettings| x.is_premultiplied = true)
                .load(path),
            None => Handle::default(),
        }
    }

    /// Loads an image for every entry of a manifest.
    fn load_all<T, IMAGE>(
        &mut self,
        manifest: &Manifest<T>,
        get_path: impl Fn(&T) -> &Path,
        load: impl Fn(&mut Self, &Path, &Path) -> IMAGE,
    ) -> HashMap<Id<T>, IMAGE> {
        manifest
            .iter()
            .map(|(id, entry)| {
                let used_by = manifest.file(id).unwrap_or(this_file());
                (*id, load(self, get_path(entry), used_by))
            })
            .collect()
    }
}

impl SpriteHandles {
    /// Loads all images. Fails if any of them is missing or broken.
    ///
    /// The [GameData](game_data::GameData) needs to be loaded before this, as it decides about some of them.
    /// The asset server has to use the same directory.
    pub fn load(asset_directory: &Path, app: &mut App) -> Result<(), BrokenImages> {
        app.register_asset_loader(SvgLoader);

        let world = app.world_mut();
        let asset_server = world.resource::<AssetServer>().clone();
        let (sprites, broken_images) = world.resource_scope::<Assets<Image>, _>(|world, images| {
            let mut loader = ImageLoader {
                asset_directory,
                asset_server,
                images,
                broken_images: BrokenImages::new(asset_directory),
            };
            (
                Self::load_everything(world, &mut loader),
                loader.broken_images,
            )
        });

        broken_images.into_result()?;
        world.insert_resource(sprites);
        Ok(())
    }

    fn load_everything(world: &World, loader: &mut ImageLoader) -> Self {
        let selectable = |loader: &mut ImageLoader, path: &str| {
            loader.load_selectable(Path::new(path), this_file())
        };
        let icon = |loader: &mut ImageLoader, path: &str| loader.load(Path::new(path), this_file());

        Self {
            gate: selectable(loader, "sprites/gate.svg"),
            planet: loader.load_planet(Path::new("sprites/planet.svg"), this_file()),
            star: selectable(loader, "sprites/star.svg"),
            station: selectable(loader, "sprites/station.svg"),
            asteroids: loader.load_all(
                world.resource::<AsteroidManifest>(),
                |x| &x.sprite,
                ImageLoader::load_selectable,
            ),
            ship_hulls: loader.load_all(
                world.resource::<ShipHullManifest>(),
                |x| &x.sprite,
                ImageLoader::load_selectable,
            ),
            items: loader.load_all(
                world.resource::<ItemManifest>(),
                |x| &x.icon,
                ImageLoader::load,
            ),
            tasks: TaskIcons {
                awaiting_signal: loader.load_task_icon("awaiting_signal"),
                buy: loader.load_task_icon("buy"),
                cancel: loader.load_task_icon("cancel"),
                dock_at: loader.load_task_icon("dock_at"),
                exchange: loader.load_task_icon("exchange"),
                follow: loader.load_task_icon("follow"),
                idle: loader.load_task_icon("idle"),
                move_to: loader.load_task_icon("move_to"),
                sell: loader.load_task_icon("sell"),
                undock: loader.load_task_icon("undock"),
            },
            construction_site: icon(loader, "sprites/construction_site.svg"),
            icon_unknown: icon(loader, "sprites/items/unknown.svg"),
            icon_ship: icon(loader, "sprites/ships/ship_fighter.svg"),
        }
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
                &self.ship_hulls[&configuration.design.hull]
            }
            SelectableEntity::Star => &self.star,
            SelectableEntity::Station => &self.station,
        }
    }
}
