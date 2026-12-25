//! Functions to interact with an [App] during tests, usually one that has been created through a [TestApp](crate::test_app::TestApp).

use bevy::ecs::query::QueryFilter;
use bevy::prelude::{App, Component, Entity, Name, Vec2, With};
use common::components::task_kind::TaskKind;
use common::components::task_queue::TaskQueue;
use common::components::{AnyInSector, Sector};
use common::events::task_events::{InsertTaskIntoQueueCommand, TaskInsertionMode};
use common::simulation_time::SimulationTimestamp;
use common::simulation_transform::SimulationTransform;
use common::types::local_hex_position::LocalHexPosition;
use common::types::persistent_entity_id::PersistentAsteroidId;
use common::types::sector_position::SectorPosition;
use common::types::ship_tasks::MoveToPosition;
use economy::{Inventory, InventoryElement};
use game_data::{IRON_ASTEROID_ID, IRON_ORE_ITEM_ID, ItemId, ItemManifest};
use hexx::Hex;
use persistence::data::AsteroidSaveData;
use universe_builder::sector_builder::SectorAsteroidBuilder;

pub const LEFT_SECTOR: Hex = Hex::ZERO;
pub const RIGHT_SECTOR: Hex = Hex::new(1, 0);

/// A position inside the [LEFT_SECTOR].
pub fn left(x: f32, y: f32) -> LocalHexPosition {
    LocalHexPosition::new(LEFT_SECTOR, Vec2::new(x, y))
}

/// A position inside the [RIGHT_SECTOR].
pub fn right(x: f32, y: f32) -> LocalHexPosition {
    LocalHexPosition::new(RIGHT_SECTOR, Vec2::new(x, y))
}

/// A single asteroid full of iron, which isn't going anywhere.
pub fn stationary_iron_asteroid(ore: u32, position: Vec2) -> SectorAsteroidBuilder {
    let mut asteroids = SectorAsteroidBuilder::new().with_average_velocity(Vec2::ZERO);
    asteroids.asteroid_materials.push(IRON_ORE_ITEM_ID);
    asteroids.live_asteroids.push(AsteroidSaveData {
        id: PersistentAsteroidId::next(),
        manifest_id: IRON_ASTEROID_ID,
        ore_item_id: IRON_ORE_ITEM_ID,
        ore_current: ore,
        ore_max: ore,
        position,
        rotation: 0.0,
        velocity: Vec2::ZERO,
        angular_velocity: 0.0,
        lifetime: SimulationTimestamp::from(1_000_000),
    });
    asteroids
}

pub fn run_ticks(app: &mut App, ticks: usize) {
    for _ in 0..ticks {
        app.update();
    }
}

/// Runs the simulation until the condition is met.
///
/// # Returns
/// The amount of ticks it took.
///
/// # Panics
/// If it takes longer than expected.
pub fn run_until(
    app: &mut App,
    max_ticks: usize,
    what: &str,
    condition: impl Fn(&mut App) -> bool,
) -> usize {
    for tick in 0..max_ticks {
        if condition(app) {
            return tick;
        }
        app.update();
    }
    panic!("Gave up waiting for: {what}");
}

pub fn find_by_name(app: &mut App, name: &str) -> Entity {
    app.world_mut()
        .query::<(Entity, &Name)>()
        .iter(app.world())
        .find(|(_, x)| x.as_str() == name)
        .unwrap_or_else(|| panic!("There's no entity called {name}"))
        .0
}

pub fn find_sector(app: &mut App, coordinate: Hex) -> Entity {
    app.world_mut()
        .query::<(Entity, &Sector)>()
        .iter(app.world())
        .find(|(_, x)| x.coordinate == coordinate)
        .unwrap_or_else(|| panic!("There's no sector at {coordinate:?}"))
        .0
}

pub fn single<T: Component>(app: &mut App) -> Entity {
    app.world_mut()
        .query_filtered::<Entity, With<T>>()
        .single(app.world())
        .unwrap()
}

pub fn count<F: QueryFilter>(app: &mut App) -> usize {
    app.world_mut()
        .query_filtered::<Entity, F>()
        .iter(app.world())
        .count()
}

pub fn get<T: Component>(app: &App, entity: Entity) -> &T {
    app.world().get::<T>(entity).unwrap()
}

pub fn command(
    app: &mut App,
    entity: Entity,
    task: impl Into<TaskKind>,
    insertion_mode: TaskInsertionMode,
) {
    app.world_mut().write_message(InsertTaskIntoQueueCommand {
        entity,
        task: task.into(),
        insertion_mode,
    });
}

pub fn is_idle(app: &App, ship: Entity) -> bool {
    get::<TaskQueue>(app, ship).active_task().is_none()
}

pub fn stored(app: &App, entity: Entity, item: ItemId) -> u32 {
    get::<Inventory>(app, entity)
        .get(&item)
        .map_or(0, |x| x.current)
}

/// How many items are stored across all inventories in the entire universe.
pub fn total_stored(app: &mut App, item: ItemId) -> u32 {
    sum_across_all_inventories(app, item, |x| x.current)
}

/// The amount of items which are part of any kind of planned transaction.
pub fn total_planned(app: &mut App, item: ItemId) -> u32 {
    sum_across_all_inventories(app, item, |x| x.planned_incoming + x.planned_selling)
}

fn sum_across_all_inventories(
    app: &mut App,
    item: ItemId,
    value: impl Fn(&InventoryElement) -> u32,
) -> u32 {
    app.world_mut()
        .query::<&Inventory>()
        .iter(app.world())
        .filter_map(|x| x.get(&item))
        .map(value)
        .sum()
}

/// Adds items to an inventory, and makes sure that its orders know about them.
pub fn give(app: &mut App, entity: Entity, item: ItemId, amount: u32) {
    app.world_mut()
        .resource_scope::<ItemManifest, _>(|world, items| {
            world
                .get_mut::<Inventory>(entity)
                .unwrap()
                .add_item(item, amount, &items);
        });
}

/// Replaces the inventory with an empty one that has just enough space for the provided amount of items.
pub fn set_storage_space(app: &mut App, entity: Entity, item: ItemId, amount: u32) {
    let size = app.world().resource::<ItemManifest>()[item].size;
    app.world_mut()
        .entity_mut(entity)
        .insert(Inventory::new(amount * size));
}

pub fn move_to(app: &App, sector: Entity, local_position: Vec2) -> MoveToPosition {
    MoveToPosition {
        sector_position: SectorPosition {
            sector: sector.into(),
            local_position,
        },
        global_position: get::<Sector>(app, sector).world_pos + local_position,
    }
}

pub fn sector_of(app: &App, entity: Entity) -> Entity {
    let in_sector = app.world().entity(entity).get_components::<AnyInSector>();
    in_sector.unwrap().sector().into()
}

pub fn distance(app: &App, ship: Entity, global_position: Vec2) -> f32 {
    get::<SimulationTransform>(app, ship)
        .translation
        .distance(global_position)
}

pub fn active_task(app: &App, ship: Entity) -> Option<&TaskKind> {
    get::<TaskQueue>(app, ship).active_task()
}
