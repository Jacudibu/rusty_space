use crate::broken_images::BrokenImages;
use crate::highlighted_corners;
use crate::svg::{PIXELS_PER_UNIT, Svg, SvgLoader, SvgSettings};
use bevy::app::App;
use bevy::asset::{AssetApp, AssetServer, Assets, Handle};
use bevy::color::Color;
use bevy::image::Image;
use bevy::math::Vec2;
use bevy::platform::collections::HashMap;
use bevy::prelude::{Mut, Resource, Sprite, World};
use common::components::{IconImage, IconPicture, IconSign, SelectableEntity};
use common::session_data::ShipConfigurationManifest;
use game_data::{
    AsteroidDataId, AsteroidManifest, GeneratorUpgradeId, GeneratorUpgradeManifest, Id, ItemId,
    ItemManifest, Manifest, ShipHullId, ShipHullManifest, ShipModuleId, ShipModuleManifest,
};
use std::path::Path;

/// The images for everything that's displayed inside the universe.
#[derive(Resource)]
pub struct SpriteHandles {
    pub cargo_crate: SelectableSprite,
    pub gate: SelectableSprite,
    pub generator: SelectableSprite,
    pub station: SelectableSprite,
    pub asteroids: HashMap<AsteroidDataId, SelectableSprite>,
    pub ship_hulls: HashMap<ShipHullId, SelectableSprite>,
    /// Only the outlines of the [hulls](Self::ship_hulls), without any color.
    pub wrecks: HashMap<ShipHullId, SelectableSprite>,
    pub ship_modules: HashMap<ShipModuleId, Handle<Image>>,
    pub generator_upgrades: HashMap<GeneratorUpgradeId, Handle<Image>>,
    /// How fast ships are.
    pub speed: Handle<Image>,
    pub items: HashMap<ItemId, Handle<Image>>,
    /// For the UI, which expects premultiplied colors.
    pub tasks: TaskIcons,
    /// The same images for the map. They have a shadow, because there might be anything behind them.
    pub tasks_on_map: TaskIcons,
    pub construction_site: Handle<Image>,
    /// Only used for icons. There's a shader for the actual [planets and stars](crate::celestials).
    pub pictures: HashMap<IconPicture, Handle<Image>>,
    pub signs: HashMap<IconSign, Handle<Image>>,
}

/// What a ship is doing, or wants to do.
pub struct TaskIcons {
    pub assign: Handle<Image>,
    pub awaiting_signal: Handle<Image>,
    pub buy: Handle<Image>,
    pub cancel: Handle<Image>,
    pub dock_at: Handle<Image>,
    pub exchange: Handle<Image>,
    pub attack: Handle<Image>,
    pub repair: Handle<Image>,
    pub follow: Handle<Image>,
    pub idle: Handle<Image>,
    pub move_to: Handle<Image>,
    pub sell: Handle<Image>,
    pub undock: Handle<Image>,
    pub flee: Handle<Image>,
    /// Why somebody flees. The others need [repairs](Self::repair).
    pub no_ammunition: Handle<Image>,
    pub peaceful: Handle<Image>,
}

impl TaskIcons {
    fn load(mut load: impl FnMut(&Path) -> Handle<Image>) -> Self {
        let mut load = |name: &str| load(Path::new(&format!("sprites/task_icons/{name}.svg")));
        Self {
            assign: load("assign"),
            awaiting_signal: load("awaiting_signal"),
            buy: load("buy"),
            cancel: load("cancel"),
            dock_at: load("dock_at"),
            exchange: load("exchange"),
            attack: load("attack"),
            repair: load("repair"),
            follow: load("follow"),
            idle: load("idle"),
            move_to: load("move_to"),
            sell: load("sell"),
            undock: load("undock"),
            flee: load("flee"),
            no_ammunition: load("no_ammunition"),
            peaceful: load("peaceful"),
        }
    }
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
    pixels_per_unit: f32,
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
                selected: self
                    .images
                    .add(highlighted_corners::generate(&svg, self.pixels_per_unit)),
                size: svg.size(),
            },
            None => SelectableSprite {
                default: Handle::default(),
                selected: Handle::default(),
                size: ICON_SIZE,
            },
        }
    }

    fn load_outline(&mut self, path: &Path, used_by: &Path) -> SelectableSprite {
        // There's already an error about the original image if this fails
        let svg = self.read(path, used_by).unwrap_or(Svg::empty(ICON_SIZE));
        let svg = svg.into_outline();
        SelectableSprite {
            default: self.images.add(svg.rasterize(self.pixels_per_unit)),
            selected: (self.images).add(highlighted_corners::generate(&svg, self.pixels_per_unit)),
            size: svg.size(),
        }
    }

    /// Slots are drawn on top of the hull, so all of them need to be inside the image.
    fn load_ship_hulls(
        &mut self,
        hulls: &ShipHullManifest,
    ) -> HashMap<ShipHullId, SelectableSprite> {
        let sprites = self.load_all(hulls, |x| &x.sprite, Self::load_selectable);
        for (id, hull) in hulls.iter() {
            let size = sprites[id].size;
            if !hull.slots.iter().all(|x| x.is_inside(size)) {
                let used_by = hulls.file(id).unwrap_or(this_file());
                let error = "One of the slots is outside of this image".into();
                self.broken_images.add(&hull.sprite, used_by, error);
            }
        }
        sprites
    }

    fn load_premultiplied(&mut self, path: &Path) -> Handle<Image> {
        match self.read(path, this_file()) {
            Some(_) => self
                .asset_server
                .load_builder()
                .with_settings(|x: &mut SvgSettings| x.is_premultiplied = true)
                .load(path.to_path_buf()),
            None => Handle::default(),
        }
    }

    fn load_with_shadow(&mut self, path: &Path) -> Handle<Image> {
        match self.read(path, this_file()) {
            Some(svg) => {
                let image = svg.with_shadow().rasterize(self.pixels_per_unit);
                self.images.add(image)
            }
            None => Handle::default(),
        }
    }

    fn load_picture(&mut self, picture: &IconPicture) -> Handle<Image> {
        let path = Path::new(path_of_picture(picture));
        match picture {
            // The asset server already has these with premultiplied colors, and only keeps one version of every file.
            // They wouldn't look right on top of a station.
            IconPicture::Attack | IconPicture::Repair | IconPicture::Assign => {
                match self.read(path, this_file()) {
                    Some(svg) => self.images.add(svg.rasterize(self.pixels_per_unit)),
                    None => Handle::default(),
                }
            }
            _ => self.load(path, this_file()),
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

const fn path_of_picture(picture: &IconPicture) -> &'static str {
    match picture {
        IconPicture::Fighter => "sprites/ships/ship_fighter.svg",
        IconPicture::Freighter => "sprites/ships/ship_civilian.svg",
        IconPicture::Miner => "sprites/ships/ship_miner.svg",
        IconPicture::Frigate => "sprites/ships/ship_frigate.svg",
        IconPicture::Destroyer => "sprites/ships/ship_destroyer.svg",
        IconPicture::LargeTransporter => "sprites/ships/ship_large_transport.svg",
        IconPicture::Shipyard => "sprites/shipyard.svg",
        IconPicture::Recycling => "sprites/recycling.svg",
        IconPicture::Storage => "sprites/storage.svg",
        IconPicture::DockingBay => "sprites/docking_bay.svg",
        IconPicture::CargoCrate => "sprites/cargo_crate.svg",
        IconPicture::Attack => "sprites/task_icons/attack.svg",
        IconPicture::Repair => "sprites/task_icons/repair.svg",
        IconPicture::Assign => "sprites/task_icons/assign.svg",
        IconPicture::Speed => "sprites/speed.svg",
        IconPicture::Gate => "sprites/gate.svg",
        IconPicture::Generator => "sprites/generator.svg",
        IconPicture::Planet => "sprites/planet.svg",
        IconPicture::Star => "sprites/star.svg",
        IconPicture::Miserable => "sprites/moods/miserable.svg",
        IconPicture::Unhappy => "sprites/moods/unhappy.svg",
        IconPicture::Content => "sprites/moods/content.svg",
        IconPicture::Happy => "sprites/moods/happy.svg",
        IconPicture::Unknown => "sprites/items/unknown.svg",
    }
}

const fn path_of_sign(sign: &IconSign) -> &'static str {
    match sign {
        IconSign::One => "sprites/signs/one.svg",
        IconSign::Two => "sprites/signs/two.svg",
        IconSign::Three => "sprites/signs/three.svg",
        IconSign::Star => "sprites/signs/star.svg",
        IconSign::Plus => "sprites/signs/plus.svg",
        IconSign::ExclamationMark => "sprites/signs/exclamation_mark.svg",
        IconSign::ArrowDown => "sprites/signs/arrow_down.svg",
        IconSign::ArrowUp => "sprites/signs/arrow_up.svg",
        IconSign::ArrowLeft => "sprites/signs/arrow_left.svg",
        IconSign::ArrowRight => "sprites/signs/arrow_right.svg",
        IconSign::Lightning => "sprites/signs/lightning.svg",
        IconSign::Shield => "sprites/signs/shield.svg",
        IconSign::Ship => "sprites/signs/ship.svg",
        IconSign::Flag => "sprites/signs/flag.svg",
        IconSign::Heart => "sprites/signs/heart.svg",
        IconSign::Diamond => "sprites/signs/diamond.svg",
        IconSign::Dot => "sprites/signs/dot.svg",
        IconSign::Nut => "sprites/signs/nut.svg",
    }
}

impl SpriteHandles {
    /// Loads all images. Fails if any of them is missing or broken.
    ///
    /// The [GameData](game_data::GameData) needs to be loaded before this, as it decides about some of them.
    /// The asset server has to use the same directory.
    pub fn load(asset_directory: &Path, app: &mut App) -> Result<(), BrokenImages> {
        Self::load_with_resolution(asset_directory, app, PIXELS_PER_UNIT)
    }

    /// Same as [Self::load], but with another amount of pixels for every unit inside a sector.
    ///
    /// Drawing all of them takes a while, so this is for tests that need images, but don't care about what they look like.
    pub fn load_with_resolution(
        asset_directory: &Path,
        app: &mut App,
        pixels_per_unit: f32,
    ) -> Result<(), BrokenImages> {
        app.register_asset_loader(SvgLoader { pixels_per_unit });

        let world = app.world_mut();
        let asset_server = world.resource::<AssetServer>().clone();
        let (sprites, broken_images) = world.resource_scope::<Assets<Image>, _>(|world, images| {
            let mut loader = ImageLoader {
                asset_directory,
                asset_server,
                images,
                broken_images: BrokenImages::new(asset_directory),
                pixels_per_unit,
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
            cargo_crate: selectable(loader, "sprites/cargo_crate.svg"),
            gate: selectable(loader, "sprites/gate.svg"),
            generator: selectable(loader, "sprites/generator.svg"),
            station: selectable(loader, "sprites/station.svg"),
            asteroids: loader.load_all(
                world.resource::<AsteroidManifest>(),
                |x| &x.sprite,
                ImageLoader::load_selectable,
            ),
            ship_hulls: loader.load_ship_hulls(world.resource::<ShipHullManifest>()),
            wrecks: loader.load_all(
                world.resource::<ShipHullManifest>(),
                |x| &x.sprite,
                ImageLoader::load_outline,
            ),
            ship_modules: loader.load_all(
                world.resource::<ShipModuleManifest>(),
                |x| &x.icon,
                ImageLoader::load,
            ),
            generator_upgrades: loader.load_all(
                world.resource::<GeneratorUpgradeManifest>(),
                |x| &x.icon,
                ImageLoader::load,
            ),
            items: loader.load_all(
                world.resource::<ItemManifest>(),
                |x| &x.icon,
                ImageLoader::load,
            ),
            speed: icon(loader, "sprites/speed.svg"),
            tasks: TaskIcons::load(|path| loader.load_premultiplied(path)),
            tasks_on_map: TaskIcons::load(|path| loader.load_with_shadow(path)),
            construction_site: icon(loader, "sprites/construction_site.svg"),
            pictures: IconPicture::ALL
                .map(|x| (x, loader.load_picture(&x)))
                .into(),
            signs: IconSign::ALL
                .map(|x| (x, icon(loader, path_of_sign(&x))))
                .into(),
        }
    }

    pub fn get_icon_image(&self, image: &IconImage) -> &Handle<Image> {
        match image {
            IconImage::Item(id) => &self.items[id],
            IconImage::Picture(picture) => &self.pictures[picture],
            IconImage::Sign(sign) => &self.signs[sign],
            IconImage::ShipModule(id) => &self.ship_modules[id],
        }
    }

    /// None if it's drawn by a shader.
    pub fn get(
        &self,
        entity: &SelectableEntity,
        ship_configurations: &ShipConfigurationManifest,
    ) -> Option<&SelectableSprite> {
        Some(match entity {
            SelectableEntity::Asteroid(id) => &self.asteroids[id],
            SelectableEntity::CargoCrate => &self.cargo_crate,
            SelectableEntity::Gate => &self.gate,
            SelectableEntity::EvilGate => &self.gate,
            SelectableEntity::Generator => &self.generator,
            SelectableEntity::Celestial | SelectableEntity::Star => return None,
            SelectableEntity::Ship(id) => {
                let configuration = ship_configurations.get_by_id(id).unwrap();
                &self.ship_hulls[&configuration.design.hull]
            }
            SelectableEntity::Station => &self.station,
            SelectableEntity::Wreck(id) => {
                let configuration = ship_configurations.get_by_id(id).unwrap();
                &self.wrecks[&configuration.design.hull]
            }
        })
    }
}
