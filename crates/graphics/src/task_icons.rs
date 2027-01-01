//! Small icons next to every ship which show what it's up to, as long as the player wants to see them.

use crate::{SpriteHandles, z_layers};
use bevy::asset::Handle;
use bevy::color::Color;
use bevy::ecs::query::QueryData;
use bevy::ecs::system::SystemParam;
use bevy::image::Image;
use bevy::math::{Quat, Vec2};
use bevy::prelude::{
    ChildOf, Commands, Component, Entity, Name, Projection, Query, Res, Sprite, Transform, Vec3,
    ViewVisibility, With, Without,
};
use common::components::ship_behavior::ShipBehavior;
use common::components::task_kind::TaskKind;
use common::components::task_queue::TaskQueue;
use common::components::{Asteroid, Guns, IconPicture, Retreat, Ship};
use common::session_data::ShipConfigurationManifest;
use common::simulation_time::{CurrentSimulationTimestamp, SimulationTime};
use common::types::auto_mine_state::AutoMineState;
use common::types::ship_behaviors::{AutoHarvestBehavior, AutoMineBehavior};
use common::types::ship_role::{CurrentShipRole, ShipRole};
use economy::{ExchangeWareData, Inventory};
use game_data::{AMMUNITION_ITEM_ID, AsteroidManifest, ItemId, ItemManifest, TRACTOR_BEAM_ID};
use player_input::{MainCamera, ShowTaskIcons};

/// Inside a sector. That's a quarter of the smallest ships.
const SIZE: f32 = 4.0;
/// In pixels on the screen. Nobody would be able to recognize anything if they were even smaller than that.
const MIN_SIZE_ON_SCREEN: f32 = 10.0;
/// Icons would hide everything else if the camera is even further away. That's the size of a pixel in world space.
const MAX_PIXEL_SIZE: f32 = 3.0;

const STUCK_COLOR: Color = Color::srgb(1.0, 0.25, 0.2);

/// What's next to a ship right now. Only visible ships are kept up to date.
#[derive(Component)]
pub struct DisplayedTask {
    status: TaskStatus,
    icons: Vec<Entity>,
}

/// One of the icons, which are children of their ship.
#[derive(Component)]
pub struct TaskIconSprite {
    /// The distance between the center of the ship and its edges. Doesn't depend on where it's facing.
    ship_radius: f32,
    /// The first one is at the top.
    row: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TaskStatus {
    task: TaskSymbol,
    /// The goods this is about, or why the ship is doing that.
    detail: Option<TaskSymbol>,
    /// The ship would like to do that, but it isn't possible right now.
    is_stuck: bool,
}

impl TaskStatus {
    fn new(task: TaskSymbol, detail: impl Into<Option<TaskSymbol>>) -> Self {
        Self {
            task,
            detail: detail.into(),
            is_stuck: false,
        }
    }

    fn stuck(self) -> Self {
        Self {
            is_stuck: true,
            ..self
        }
    }
}

/// Everything there is an icon for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskSymbol {
    Attack,
    Buy,
    Construct,
    Dock,
    DropCargo,
    Flee,
    Follow,
    HarvestGas,
    Idle,
    Item(ItemId),
    /// Asteroids look different depending on their ore.
    Mine(ItemId),
    Move,
    NoAmmunition,
    Peaceful,
    Repair,
    Sell,
    Trade,
    Tug,
    Undock,
    Wait,
}

/// Looks up what a [TaskSymbol] looks like.
#[derive(SystemParam)]
pub struct TaskSymbolImages<'w> {
    sprites: Res<'w, SpriteHandles>,
    items: Res<'w, ItemManifest>,
    asteroids: Res<'w, AsteroidManifest>,
}

impl TaskSymbolImages<'_> {
    fn get(&self, symbol: TaskSymbol) -> (&Handle<Image>, Color) {
        let sprites = &self.sprites;
        let tasks = &sprites.tasks_on_map;
        let image = match symbol {
            TaskSymbol::Attack => &tasks.attack,
            TaskSymbol::Buy => &tasks.buy,
            TaskSymbol::Construct => &sprites.construction_site,
            TaskSymbol::Dock => &tasks.dock_at,
            TaskSymbol::DropCargo => &sprites.cargo_crate.default,
            TaskSymbol::Flee => &tasks.flee,
            TaskSymbol::Follow => &tasks.follow,
            TaskSymbol::HarvestGas => &sprites.pictures[&IconPicture::Planet],
            TaskSymbol::Idle => &tasks.idle,
            TaskSymbol::Item(item) => return (&sprites.items[&item], self.items[item].color),
            TaskSymbol::Mine(ore) => {
                let mut asteroids = self.asteroids.iter();
                let asteroid = asteroids.find(|(_, x)| x.material == ore);
                let image = match asteroid {
                    Some((id, _)) => &sprites.asteroids[id].default,
                    None => &sprites.items[&ore],
                };
                return (image, self.items[ore].color);
            }
            TaskSymbol::Move => &tasks.move_to,
            TaskSymbol::NoAmmunition => &tasks.no_ammunition,
            TaskSymbol::Peaceful => &tasks.peaceful,
            TaskSymbol::Repair => &tasks.repair,
            TaskSymbol::Sell => &tasks.sell,
            TaskSymbol::Trade => &tasks.exchange,
            TaskSymbol::Tug => &sprites.ship_modules[&TRACTOR_BEAM_ID],
            TaskSymbol::Undock => &tasks.undock,
            TaskSymbol::Wait => &tasks.awaiting_signal,
        };
        (image, Color::WHITE)
    }
}

#[derive(QueryData)]
pub struct ShipActivity {
    tasks: &'static TaskQueue,
    inventory: &'static Inventory,
    guns: Option<&'static Guns>,
    retreat: Option<&'static Retreat>,
    role: CurrentShipRole,
    mining: Option<&'static ShipBehavior<AutoMineBehavior>>,
    harvesting: Option<&'static ShipBehavior<AutoHarvestBehavior>>,
}

impl ShipActivityItem<'_, '_> {
    fn status(&self, asteroids: &Query<&Asteroid>, now: CurrentSimulationTimestamp) -> TaskStatus {
        if let Some(retreat) = self.retreat {
            let status = TaskStatus::new(TaskSymbol::Flee, self.reason_to_flee());
            // They come up with their first plan one tick after the retreat has started
            let has_made_plans = retreat.next_update > now.add_milliseconds(1);
            let is_idle = self.tasks.active_task().is_none() && has_made_plans;
            // Civilians just wait until it's safe, everyone else needs something that isn't available
            return match is_idle && self.is_warship() {
                true => status.stuck(),
                false => status,
            };
        }
        // Flying to a station and docking there is only a part of whatever the ship wants to do over there
        let tasks = || self.tasks.kinds();
        let goal = tasks().find(|x| !is_part_of_the_way(x));
        match goal.or_else(|| tasks().last()) {
            Some(task) => describe(task, asteroids),
            None => self.status_without_tasks(),
        }
    }

    fn is_warship(&self) -> bool {
        self.guns.is_some() && !self.role.is_working()
    }

    fn reason_to_flee(&self) -> TaskSymbol {
        let tasks = || self.tasks.kinds();
        let is_out_of_ammunition = || {
            let ammunition = self.inventory.available_right_now(&AMMUNITION_ITEM_ID);
            (self.guns).is_some_and(|x| x.are_out_of_ammunition(ammunition))
        };
        if tasks().any(|x| matches!(x, TaskKind::Repair { .. })) {
            TaskSymbol::Repair
        } else if tasks().any(|x| x.planned_exchange().is_some()) {
            TaskSymbol::NoAmmunition
        } else if !self.is_warship() {
            TaskSymbol::Peaceful
        } else if is_out_of_ammunition() {
            TaskSymbol::NoAmmunition
        } else {
            TaskSymbol::Repair
        }
    }

    /// Everyone with a job would be doing something if they could. That's not the case for those who wait for orders.
    fn status_without_tasks(&self) -> TaskStatus {
        let sell = |item| TaskStatus::new(TaskSymbol::Sell, TaskSymbol::Item(item));
        let is_trading = |state: Option<AutoMineState>| state == Some(AutoMineState::Trading);
        let status = match self.role.get() {
            ShipRole::Trade | ShipRole::AssignedTrade(_) => match self.largest_cargo() {
                Some(item) => sell(item),
                None => TaskStatus::new(TaskSymbol::Trade, None),
            },
            ShipRole::MineAsteroids { ore } if is_trading(self.mining.map(|x| x.state)) => {
                sell(ore)
            }
            ShipRole::MineAsteroids { ore } => mine(ore),
            ShipRole::HarvestGas { gas } if is_trading(self.harvesting.map(|x| x.state)) => {
                sell(gas)
            }
            ShipRole::HarvestGas { gas } => harvest(gas),
            ShipRole::Construct => TaskStatus::new(TaskSymbol::Construct, None),
            ShipRole::Recycle { .. } => TaskStatus::new(TaskSymbol::Tug, None),
            ShipRole::Fleet(_)
            | ShipRole::FleetReserve
            | ShipRole::Guard
            | ShipRole::HoldPosition => return TaskStatus::new(TaskSymbol::Idle, None),
        };
        status.stuck()
    }

    fn largest_cargo(&self) -> Option<ItemId> {
        let items = self.inventory.inventory().iter();
        let items = items.filter(|(_, x)| x.current > 0);
        // Hash maps don't have any order, so the icon might change all the time without the id
        items.max_by_key(|(id, x)| (x.current, **id)).map(|x| *x.0)
    }
}

fn mine(ore: ItemId) -> TaskStatus {
    TaskStatus::new(TaskSymbol::Mine(ore), TaskSymbol::Item(ore))
}

fn harvest(gas: ItemId) -> TaskStatus {
    TaskStatus::new(TaskSymbol::HarvestGas, TaskSymbol::Item(gas))
}

/// Nobody does any of these just for fun, unless there's nothing else afterwards.
fn is_part_of_the_way(task: &TaskKind) -> bool {
    match task {
        TaskKind::AwaitingSignal { .. }
        | TaskKind::RequestAccess { .. }
        | TaskKind::DockAtEntity { .. }
        | TaskKind::Undock { .. }
        | TaskKind::MoveToEntity { .. }
        | TaskKind::MoveToPosition { .. }
        | TaskKind::MoveToSector { .. }
        | TaskKind::UseGate { .. } => true,
        TaskKind::Attack { .. }
        | TaskKind::Construct { .. }
        | TaskKind::DropCargo { .. }
        | TaskKind::ExchangeWares { .. }
        | TaskKind::Follow { .. }
        | TaskKind::HarvestGas { .. }
        | TaskKind::MineAsteroid { .. }
        | TaskKind::RecycleWreck { .. }
        | TaskKind::Repair { .. }
        | TaskKind::TransferItems { .. }
        | TaskKind::TugWreck { .. } => false,
    }
}

fn describe(task: &TaskKind, asteroids: &Query<&Asteroid>) -> TaskStatus {
    let exchange = |data: &ExchangeWareData| {
        let symbol = match data {
            ExchangeWareData::Buy(..) => TaskSymbol::Buy,
            ExchangeWareData::Sell(..) => TaskSymbol::Sell,
        };
        TaskStatus::new(symbol, TaskSymbol::Item(data.item_id()))
    };
    let symbol = match task {
        TaskKind::ExchangeWares { data } => return exchange(&data.exchange_data),
        TaskKind::TransferItems { data } => return exchange(&data.exchange_data),
        TaskKind::DropCargo { data } => {
            return TaskStatus::new(TaskSymbol::DropCargo, TaskSymbol::Item(data.item_id));
        }
        TaskKind::HarvestGas { data } => return harvest(data.gas),
        TaskKind::MineAsteroid { data } => match asteroids.get(data.target.into()) {
            Ok(asteroid) => return mine(asteroid.ore_item_id),
            // It's already gone, so the ship is about to do something else
            Err(_) => TaskSymbol::Idle,
        },
        TaskKind::Attack { .. } => TaskSymbol::Attack,
        TaskKind::AwaitingSignal { .. } | TaskKind::RequestAccess { .. } => TaskSymbol::Wait,
        TaskKind::Construct { .. } => TaskSymbol::Construct,
        TaskKind::DockAtEntity { .. } => TaskSymbol::Dock,
        TaskKind::Undock { .. } => TaskSymbol::Undock,
        TaskKind::Follow { .. } => TaskSymbol::Follow,
        TaskKind::MoveToEntity { .. }
        | TaskKind::MoveToPosition { .. }
        | TaskKind::MoveToSector { .. }
        | TaskKind::UseGate { .. } => TaskSymbol::Move,
        TaskKind::RecycleWreck { .. } | TaskKind::TugWreck { .. } => TaskSymbol::Tug,
        TaskKind::Repair { .. } => TaskSymbol::Repair,
    };
    TaskStatus::new(symbol, None)
}

/// The size of a pixel in world space, or None if there shouldn't be any icons.
fn visible_pixel_size(
    show_task_icons: &ShowTaskIcons,
    cameras: &Query<&Projection, With<MainCamera>>,
) -> Option<f32> {
    let Ok(Projection::Orthographic(projection)) = cameras.single() else {
        return None;
    };
    (show_task_icons.0 && projection.scale <= MAX_PIXEL_SIZE).then_some(projection.scale)
}

/// Only replaces icons if there's something else to show, as most ships are busy with the same thing for a while.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_task_icons(
    mut commands: Commands,
    show_task_icons: Res<ShowTaskIcons>,
    cameras: Query<&Projection, With<MainCamera>>,
    ships: Query<(
        Entity,
        &Name,
        &Ship,
        ShipActivity,
        &ViewVisibility,
        Option<&DisplayedTask>,
    )>,
    displayed: Query<(Entity, &DisplayedTask)>,
    asteroids: Query<&Asteroid>,
    configurations: Res<ShipConfigurationManifest>,
    images: TaskSymbolImages,
    simulation_time: Res<SimulationTime>,
) {
    if visible_pixel_size(&show_task_icons, &cameras).is_none() {
        for (ship, displayed) in &displayed {
            displayed
                .icons
                .iter()
                .for_each(|x| commands.entity(*x).despawn());
            commands.entity(ship).remove::<DisplayedTask>();
        }
        return;
    }

    for (entity, name, ship, activity, visibility, displayed) in &ships {
        if !visibility.get() {
            continue;
        }
        let status = activity.status(&asteroids, simulation_time.now());
        if displayed.is_some_and(|x| x.status == status) {
            continue;
        }
        let Some(configuration) = configurations.get_by_id(&ship.config_id()) else {
            continue;
        };
        let hull = &images.sprites.ship_hulls[&configuration.design.hull];
        for icon in displayed.iter().flat_map(|x| &x.icons) {
            commands.entity(*icon).despawn();
        }
        let symbols = [Some(status.task), status.detail].into_iter().flatten();
        let icons = symbols.enumerate().map(|(row, symbol)| {
            let (image, color) = images.get(symbol);
            let color = match status.is_stuck && row == 0 {
                true => STUCK_COLOR,
                false => color,
            };
            let icon = commands.spawn((
                Name::new(format!("{name} (Task)")),
                TaskIconSprite {
                    ship_radius: hull.size.max_element() / 2.0,
                    row,
                },
                Sprite {
                    image: image.clone(),
                    color,
                    // The actual size depends on the camera
                    custom_size: Some(Vec2::ONE),
                    ..Default::default()
                },
                // Invisible until it gets its actual place
                Transform::from_scale(Vec3::ZERO),
                ChildOf(entity),
            ));
            icon.id()
        });
        let icons = icons.collect();
        commands
            .entity(entity)
            .insert(DisplayedTask { status, icons });
    }
}

/// Icons are always upright and in the same corner, no matter where their ship is facing.
pub fn place_task_icons(
    show_task_icons: Res<ShowTaskIcons>,
    cameras: Query<&Projection, With<MainCamera>>,
    ships: Query<&Transform, Without<TaskIconSprite>>,
    mut icons: Query<(&TaskIconSprite, &ChildOf, &mut Transform)>,
) {
    let Some(pixel_size) = visible_pixel_size(&show_task_icons, &cameras) else {
        return;
    };
    let size = SIZE.max(MIN_SIZE_ON_SCREEN * pixel_size);
    icons
        .par_iter_mut()
        .for_each(|(icon, parent, mut transform)| {
            let Ok(ship) = ships.get(parent.parent()) else {
                return;
            };
            let back: Quat = ship.rotation.inverse();
            let position = Vec3::new(
                icon.ship_radius + size / 2.0,
                // The first one is right above the corner, so it's next to the health of the ship, and the second one below that
                icon.ship_radius + size * (0.5 - icon.row as f32),
                z_layers::TASK_ICON,
            );
            *transform = Transform {
                translation: back * position,
                rotation: back,
                scale: Vec3::splat(size),
            };
        });
}
