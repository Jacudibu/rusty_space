use bevy::app::{App, Plugin, Startup};
use bevy::platform::collections::HashMap;
use bevy::prelude::{
    Commands, Handle, Image, IntoScheduleConfigs, MessageReader, Res, ResMut, Resource, on_message,
};
use bevy_egui::egui::load::SizedTexture;
use bevy_egui::{EguiContexts, EguiPrimaryContextPass, EguiTextureHandle};
use common::components::SelectableEntity;
use common::components::task_kind::TaskKind;
use common::session_data::ship_configs::ShipConfigurationAddedEvent;
use common::session_data::{ShipConfigId, ShipConfigurationManifest};
use economy::ExchangeWareData;
use game_data::{AsteroidDataId, IRON_ASTEROID_ID, ItemId};
use graphics::SpriteHandles;

const ICON_SIZE: [f32; 2] = [16.0, 16.0];

/// Provides all [UiIcons].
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

    pub items: HashMap<ItemId, SizedTexture>,

    pub awaiting_signal: SizedTexture,
    pub cancel: SizedTexture,
    pub construct: SizedTexture,
    pub exchange: SizedTexture,
    pub follow: SizedTexture,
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
            TaskKind::Follow { .. } => self.follow,
        }
    }
}

fn load_icons(mut contexts: EguiContexts, mut commands: Commands, sprites: Res<SpriteHandles>) {
    let mut icon = |image: &Handle<Image>| create_icon(&mut contexts, image);

    commands.insert_resource(UiIcons {
        asteroids: sprites
            .asteroids
            .iter()
            .map(|(id, sprite)| (*id, icon(&sprite.default)))
            .collect(),
        ships: HashMap::default(),
        gate: icon(&sprites.gate.default),
        planet: icon(&sprites.planet.default),
        star: icon(&sprites.star.default),
        station: icon(&sprites.station.default),
        items: sprites
            .items
            .iter()
            .map(|(id, image)| (*id, icon(image)))
            .collect(),
        awaiting_signal: icon(&sprites.tasks.awaiting_signal),
        cancel: icon(&sprites.tasks.cancel),
        exchange: icon(&sprites.tasks.exchange),
        idle: icon(&sprites.tasks.idle),
        move_to: icon(&sprites.tasks.move_to),
        follow: icon(&sprites.tasks.follow),
        dock_at: icon(&sprites.tasks.dock_at),
        undock: icon(&sprites.tasks.undock),
        buy: icon(&sprites.tasks.buy),
        sell: icon(&sprites.tasks.sell),
        construct: icon(&sprites.construction_site),
    });
}

/// [SpriteHandles] takes care of keeping the images around.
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
