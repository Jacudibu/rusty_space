use bevy::app::{App, Plugin, Startup};
use bevy::platform::collections::HashMap;
use bevy::prelude::{
    AssetServer, Commands, Handle, Image, IntoScheduleConfigs, MessageReader, Res, ResMut,
    Resource, on_message,
};
use bevy_egui::egui::load::SizedTexture;
use bevy_egui::{EguiContexts, EguiPrimaryContextPass, EguiTextureHandle};
use common::components::SelectableEntity;
use common::components::task_kind::TaskKind;
use common::constants::BevyResult;
use common::session_data::ship_configs::ShipConfigurationAddedEvent;
use common::session_data::{ShipConfigId, ShipConfigurationManifest};
use economy::ExchangeWareData;
use game_data::{AsteroidDataId, IRON_ASTEROID_ID};
use graphics::{SpriteHandles, SvgSettings};

const ICON_SIZE: [f32; 2] = [16.0, 16.0];

/// Loads all [UiIcons].
pub struct IconPlugin;
impl Plugin for IconPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, load_icons).add_systems(
            EguiPrimaryContextPass,
            on_ship_configuration_added.run_if(on_message::<ShipConfigurationAddedEvent>),
        );
    }
}

#[derive(Resource)]
pub struct UiIcons {
    pub asteroids: HashMap<AsteroidDataId, SizedTexture>,
    pub gate: SizedTexture,
    pub planet: SizedTexture,
    pub ships: HashMap<ShipConfigId, SizedTexture>,
    pub star: SizedTexture,
    pub station: SizedTexture,

    pub awaiting_signal: SizedTexture,
    pub construct: SizedTexture,
    pub idle: SizedTexture,
    pub move_to: SizedTexture,
    pub buy: SizedTexture,
    pub sell: SizedTexture,
    pub dock_at: SizedTexture,
    pub undock: SizedTexture,
}

impl UiIcons {
    pub fn get_selectable(&self, selectable: &SelectableEntity) -> SizedTexture {
        match selectable {
            SelectableEntity::Asteroid(id) => self.asteroids[id],
            SelectableEntity::Gate => self.gate,
            SelectableEntity::Celestial => self.planet,
            SelectableEntity::Ship(id) => self.ships[id],
            SelectableEntity::Star => self.star,
            SelectableEntity::Station => self.station,
        }
    }

    pub fn get_task_icon(&self, task: &TaskKind) -> SizedTexture {
        match task {
            TaskKind::UseGate { .. } => self.move_to,
            TaskKind::MoveToEntity { .. } => self.move_to,
            TaskKind::MoveToPosition { .. } => self.move_to,
            TaskKind::MoveToSector { .. } => self.move_to,
            TaskKind::ExchangeWares { data } => match data.exchange_data {
                ExchangeWareData::Buy(_, _) => self.buy,
                ExchangeWareData::Sell(_, _) => self.sell,
            },
            TaskKind::MineAsteroid { .. } => *self.asteroids.get(&IRON_ASTEROID_ID).unwrap(),
            TaskKind::HarvestGas { .. } => self.planet,
            TaskKind::AwaitingSignal { .. } => self.awaiting_signal,
            TaskKind::RequestAccess { .. } => self.awaiting_signal,
            TaskKind::DockAtEntity { .. } => self.dock_at,
            TaskKind::Undock { .. } => self.undock,
            TaskKind::Construct { .. } => self.construct,
        }
    }
}

fn load_icons(
    mut contexts: EguiContexts,
    mut commands: Commands,
    sprites: Res<SpriteHandles>,
    asset_server: Res<AssetServer>,
) -> BevyResult {
    // Nobody else is using these images, so they'd be unloaded again without strong handles.
    let load_icon = |contexts: &mut EguiContexts, path: &'static str| {
        let image = asset_server
            .load_builder()
            .with_settings(|x: &mut SvgSettings| x.is_premultiplied = true)
            .load(path);
        SizedTexture::new(
            contexts.add_image(EguiTextureHandle::Strong(image)),
            ICON_SIZE,
        )
    };

    let icons = UiIcons {
        asteroids: sprites
            .asteroids
            .iter()
            .map(|(id, sprite)| (*id, create_icon(&mut contexts, &sprite.default)))
            .collect(),
        ships: HashMap::default(),
        gate: create_icon(&mut contexts, &sprites.gate.default),
        planet: create_icon(&mut contexts, &sprites.planet.default),
        star: create_icon(&mut contexts, &sprites.star.default),
        station: create_icon(&mut contexts, &sprites.station.default),
        awaiting_signal: load_icon(&mut contexts, "sprites/task_icons/awaiting_signal.svg"),
        idle: load_icon(&mut contexts, "sprites/task_icons/idle.svg"),
        move_to: load_icon(&mut contexts, "sprites/task_icons/move_to.svg"),
        dock_at: load_icon(&mut contexts, "sprites/task_icons/move_to.svg"), // TODO
        undock: load_icon(&mut contexts, "sprites/task_icons/move_to.svg"),  // TODO
        buy: load_icon(&mut contexts, "sprites/task_icons/buy.svg"),
        sell: load_icon(&mut contexts, "sprites/task_icons/sell.svg"),
        construct: create_icon(&mut contexts, &sprites.construction_site),
    };

    commands.insert_resource(icons);
    Ok(())
}

fn create_icon(contexts: &mut EguiContexts, image: &Handle<Image>) -> SizedTexture {
    SizedTexture::new(
        contexts.add_image(EguiTextureHandle::Weak(image.id())),
        ICON_SIZE,
    )
}

fn on_ship_configuration_added(
    mut events: MessageReader<ShipConfigurationAddedEvent>,
    ship_configs: Res<ShipConfigurationManifest>,
    sprites: Res<SpriteHandles>,
    mut context: EguiContexts,
    mut images: ResMut<UiIcons>,
) {
    for event in events.read() {
        let sprite = sprites.get(&SelectableEntity::Ship(event.id), &ship_configs);
        let image = create_icon(&mut context, &sprite.default);
        images.ships.insert(event.id, image);
    }
}
