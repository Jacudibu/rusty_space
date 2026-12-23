#![allow(dead_code)] // Each test file is its own crate and doesn't necessarily need everything in here

use bevy::ecs::query::QueryFilter;
use bevy::input::ButtonInput;
use bevy::prelude::{App, Component, Entity, KeyCode, Name, With};
use bevy::time::TimeUpdateStrategy;
use common::components::inventory::InventoryElement;
use common::components::task_queue::TaskQueue;
use common::components::{BuyOrders, ConstructionSite, Inventory, SellOrders, Ship};
use common::events::task_events::{InsertTaskIntoQueueCommand, TaskInsertionMode};
use common::game_data::{ItemId, ItemManifest};
use common::session_data::ShipConfigId;
use common::types::local_hex_position::LocalHexPosition;
use common::types::persistent_entity_id::PersistentFactionId;
use common::types::ship_tasks::ShipTaskData;
use hexx::Hex;
use persistence::data::ShipBehaviorSaveData;
use ship_ai::ShipAiPlugin;
use simulation::plugin::SimulationPlugin;
use std::time::Duration;
use test_utils::test_app::TestApp;
use universe_builder::gate_builder::GatePairBuilder;
use universe_builder::sector_builder::SectorBuilder;
use universe_builder::ship_builder::ShipBuilder;
use universe_builder::station_builder::StationBuilder;

pub const LEFT_SECTOR: Hex = Hex::ZERO;
pub const RIGHT_SECTOR: Hex = Hex::new(1, 0);

#[derive(Default)]
pub struct TestUniverse {
    pub sectors: SectorBuilder,
    pub gates: GatePairBuilder,
    pub stations: StationBuilder,
    pub ships: ShipBuilder,
}

impl TestUniverse {
    pub fn add_ship(
        &mut self,
        config: ShipConfigId,
        position: LocalHexPosition,
        name: &str,
        behavior: ShipBehaviorSaveData,
    ) {
        self.ships.add(
            config,
            position,
            0.0,
            name,
            behavior,
            PersistentFactionId::next(),
        );
    }

    /// Every [App::update] will execute exactly one simulation tick.
    pub fn build(self) -> App {
        let mut app = TestApp::default()
            .with_sectors(self.sectors)
            .gate_pairs(self.gates)
            .with_stations(self.stations)
            .with_ships(self.ships)
            .with_setup(|app| {
                app.init_resource::<ButtonInput<KeyCode>>();
                app.add_plugins((SimulationPlugin, ShipAiPlugin));
            })
            .build();
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            100,
        )));
        app
    }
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

pub fn command<T: ShipTaskData>(
    app: &mut App,
    entity: Entity,
    task_data: T,
    insertion_mode: TaskInsertionMode,
) {
    app.world_mut().write_message(InsertTaskIntoQueueCommand {
        entity,
        task_data,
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

pub type IsShip = With<Ship>;
pub type IsConstructionSite = With<ConstructionSite>;
pub type IsTrading = (With<BuyOrders>, With<SellOrders>);
