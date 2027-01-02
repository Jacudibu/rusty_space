use crate::icon_editor::draw_ship_icon;
use bevy::app::{App, Plugin, Startup};
use bevy::color::{Color, ColorToPacked};
use bevy::platform::collections::HashMap;
use bevy::prelude::{Commands, Handle, Image, Res, Resource};
use bevy_egui::egui::load::SizedTexture;
use bevy_egui::egui::{self, Color32, Painter, Pos2, Rect, Response, Ui, Widget, pos2, vec2};
use bevy_egui::{EguiContexts, EguiTextureHandle};
use common::components::task_kind::TaskKind;
use common::components::{IconImage, IconPicture, IconSign, SelectableEntity};
use common::constants;
use common::session_data::ShipConfigurationManifest;
use economy::ExchangeWareData;
use game_data::{
    AsteroidDataId, AsteroidManifest, GeneratorUpgradeId, IRON_ASTEROID_ID, ItemId, ItemManifest,
    ShipHullId, ShipModuleId, TRACTOR_BEAM_ID,
};
use graphics::SpriteHandles;

const ICON_SIZE: [f32; 2] = [16.0, 16.0];

/// Most images are white, so they need a color if they are supposed to look like whatever they stand for.
#[derive(Copy, Clone)]
pub struct Icon {
    pub texture: SizedTexture,
    pub color: Color32,
}

impl Icon {
    pub fn with_color(self, color: Color) -> Self {
        let [red, green, blue, _] = color.to_srgba().to_u8_array();
        Self {
            color: Color32::from_rgb(red, green, blue),
            ..self
        }
    }
}

impl Icon {
    /// Unlike a widget, it can be anywhere and doesn't need any space.
    pub fn draw(self, painter: &Painter, center: Pos2, size: f32) {
        let entire_image = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        let rect = Rect::from_center_size(center, vec2(size, size));
        painter.image(self.texture.id, rect, entire_image, self.color);
    }
}

impl From<Icon> for egui::Image<'_> {
    fn from(icon: Icon) -> Self {
        egui::Image::new(icon.texture).tint(icon.color)
    }
}

impl Widget for Icon {
    fn ui(self, ui: &mut Ui) -> Response {
        ui.add(egui::Image::from(self))
    }
}

/// Provides all [UiIcons].
pub struct IconPlugin;
impl Plugin for IconPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, load_icons);
    }
}

#[derive(Resource)]
pub struct UiIcons {
    pub asteroids: HashMap<AsteroidDataId, Icon>,
    pub cargo_crate: Icon,
    pub evil_gate: Icon,
    pub gate: Icon,
    pub generator: Icon,
    pub planet: Icon,
    pub ship_hulls: HashMap<ShipHullId, Icon>,
    /// How large they are inside a sector. The positions of their slots use the same units.
    pub hull_sizes: HashMap<ShipHullId, egui::Vec2>,
    pub wrecks: HashMap<ShipHullId, Icon>,
    pub ship_modules: HashMap<ShipModuleId, Icon>,
    pub generator_upgrades: HashMap<GeneratorUpgradeId, Icon>,
    pub speed: Icon,
    pub star: Icon,
    pub station: Icon,

    pub items: HashMap<ItemId, Icon>,
    pub pictures: HashMap<IconPicture, Icon>,
    pub signs: HashMap<IconSign, Icon>,

    pub assign: Icon,
    pub awaiting_signal: Icon,
    pub cancel: Icon,
    pub construct: Icon,
    pub exchange: Icon,
    pub attack: Icon,
    pub repair: Icon,
    pub follow: Icon,
    pub idle: Icon,
    pub move_to: Icon,
    pub buy: Icon,
    pub sell: Icon,
    pub dock_at: Icon,
    pub undock: Icon,
    pub tug: Icon,
    /// For asteroids that are already gone. All the others have an icon of their own.
    pub mine: Icon,
}

impl UiIcons {
    pub fn get_image(&self, image: &IconImage) -> Icon {
        match image {
            IconImage::Item(id) => self.items[id],
            IconImage::Picture(picture) => self.pictures[picture],
            IconImage::Sign(sign) => self.signs[sign],
            IconImage::ShipModule(id) => self.ship_modules[id],
        }
    }

    pub fn get_selectable(
        &self,
        selectable: &SelectableEntity,
        ship_configurations: &ShipConfigurationManifest,
    ) -> Icon {
        match selectable {
            SelectableEntity::Asteroid(id) => self.asteroids[id],
            SelectableEntity::CargoCrate => self.cargo_crate,
            SelectableEntity::Gate => self.gate,
            SelectableEntity::EvilGate => self.evil_gate,
            SelectableEntity::Generator => self.generator,
            SelectableEntity::Celestial => self.planet,
            SelectableEntity::Ship(id) => {
                let configuration = ship_configurations.get_by_id(id).unwrap();
                self.ship_hulls[&configuration.design.hull]
            }
            SelectableEntity::Star => self.star,
            SelectableEntity::Station => self.station,
            SelectableEntity::Wreck(id) => {
                let configuration = ship_configurations.get_by_id(id).unwrap();
                self.wrecks[&configuration.design.hull]
            }
        }
    }

    /// Same as [Self::get_selectable], but ships also have the icon of their template.
    pub fn draw_selectable(
        &self,
        ui: &mut Ui,
        selectable: &SelectableEntity,
        ship_configurations: &ShipConfigurationManifest,
    ) {
        let icon = self.get_selectable(selectable, ship_configurations);
        match selectable {
            SelectableEntity::Ship(id)
                if let Some(configuration) = ship_configurations.get_by_id(id) =>
            {
                let ship_icon = &configuration.design.icon;
                draw_ship_icon(ui, self, icon, ship_icon, ICON_SIZE[0]);
            }
            _ => {
                ui.add(icon);
            }
        }
    }

    pub fn get_task_icon(&self, task: &TaskKind) -> Icon {
        match task {
            TaskKind::UseGate { .. } => self.move_to,
            TaskKind::MoveToEntity { .. } => self.move_to,
            TaskKind::MoveToPosition { .. } => self.move_to,
            TaskKind::MoveToSector { .. } => self.move_to,
            TaskKind::ExchangeWares { data } => match data.exchange_data {
                ExchangeWareData::Buy(_, _) => self.buy,
                ExchangeWareData::Sell(_, _) => self.sell,
            },
            TaskKind::TransferItems { data } => match data.exchange_data {
                ExchangeWareData::Buy(_, _) => self.buy,
                ExchangeWareData::Sell(_, _) => self.sell,
            },
            TaskKind::DropCargo { .. } => self.cargo_crate,
            TaskKind::MineAsteroid { .. } => self.mine,
            TaskKind::HarvestGas { .. } => self.planet,
            TaskKind::AwaitingSignal { .. } => self.awaiting_signal,
            TaskKind::Repair { .. } => self.repair,
            TaskKind::RequestAccess { .. } => self.awaiting_signal,
            TaskKind::DockAtEntity { .. } => self.dock_at,
            TaskKind::Undock { .. } => self.undock,
            TaskKind::Construct { .. } => self.construct,
            TaskKind::Attack { .. } => self.attack,
            TaskKind::Follow { .. } => self.follow,
            TaskKind::RecycleWreck { .. } | TaskKind::TugWreck { .. } => self.tug,
        }
    }
}

fn load_icons(
    mut contexts: EguiContexts,
    mut commands: Commands,
    sprites: Res<SpriteHandles>,
    asteroids: Res<AsteroidManifest>,
    items: Res<ItemManifest>,
) {
    let mut icon = |image: &Handle<Image>| create_icon(&mut contexts, image);

    commands.insert_resource(UiIcons {
        asteroids: sprites
            .asteroids
            .iter()
            .map(|(id, sprite)| {
                let color = items[asteroids[id].material].color;
                (*id, icon(&sprite.default).with_color(color))
            })
            .collect(),
        ship_hulls: sprites
            .ship_hulls
            .iter()
            .map(|(id, sprite)| (*id, icon(&sprite.default)))
            .collect(),
        wrecks: sprites
            .wrecks
            .iter()
            .map(|(id, sprite)| (*id, icon(&sprite.default)))
            .collect(),
        hull_sizes: sprites
            .ship_hulls
            .iter()
            .map(|(id, sprite)| (*id, egui::vec2(sprite.size.x, sprite.size.y)))
            .collect(),
        ship_modules: sprites
            .ship_modules
            .iter()
            .map(|(id, image)| (*id, icon(image)))
            .collect(),
        generator_upgrades: sprites
            .generator_upgrades
            .iter()
            .map(|(id, image)| (*id, icon(image)))
            .collect(),
        speed: icon(&sprites.speed),
        cargo_crate: icon(&sprites.cargo_crate.default),
        evil_gate: icon(&sprites.gate.default).with_color(constants::colors::EVIL_COLOR),
        gate: icon(&sprites.gate.default),
        generator: icon(&sprites.generator.default),
        planet: icon(&sprites.pictures[&IconPicture::Planet]),
        star: icon(&sprites.pictures[&IconPicture::Star]),
        station: icon(&sprites.station.default),
        items: sprites
            .items
            .iter()
            .map(|(id, image)| (*id, icon(image).with_color(items[id].color)))
            .collect(),
        pictures: IconPicture::ALL
            .map(|x| (x, icon(&sprites.pictures[&x])))
            .into(),
        signs: IconSign::ALL.map(|x| (x, icon(&sprites.signs[&x]))).into(),
        assign: icon(&sprites.tasks.assign),
        awaiting_signal: icon(&sprites.tasks.awaiting_signal),
        cancel: icon(&sprites.tasks.cancel),
        exchange: icon(&sprites.tasks.exchange),
        idle: icon(&sprites.tasks.idle),
        move_to: icon(&sprites.tasks.move_to),
        attack: icon(&sprites.tasks.attack),
        tug: icon(&sprites.ship_modules[&TRACTOR_BEAM_ID]),
        repair: icon(&sprites.tasks.repair),
        follow: icon(&sprites.tasks.follow),
        dock_at: icon(&sprites.tasks.dock_at),
        undock: icon(&sprites.tasks.undock),
        buy: icon(&sprites.tasks.buy),
        sell: icon(&sprites.tasks.sell),
        construct: icon(&sprites.construction_site),
        mine: icon(&sprites.asteroids[&IRON_ASTEROID_ID].default),
    });
}

/// [SpriteHandles] takes care of keeping the images around.
fn create_icon(contexts: &mut EguiContexts, image: &Handle<Image>) -> Icon {
    let texture = contexts.add_image(EguiTextureHandle::Weak(image.id()));
    Icon {
        texture: SizedTexture::new(texture, ICON_SIZE),
        color: Color32::WHITE,
    }
}
