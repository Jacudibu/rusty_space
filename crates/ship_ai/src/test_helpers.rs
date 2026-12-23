//! Everything that's needed to test individual tasks, without having to rely on any of the others to get there.

use crate::ShipAiPlugin;
use crate::task_cancellation::{
    AbortTasksRequest, TaskCancellationWhileActiveRequest, TaskCancellationWhileInQueueRequest,
};
use crate::tasks::apply_next_task;
use bevy::input::ButtonInput;
use bevy::prelude::{
    App, Commands, Entity, FixedUpdate, IntoScheduleConfigs, KeyCode, Message, MessageReader, Query,
};
use common::components::interaction_queue::{InteractionQueue, InteractionQueueResult};
use common::components::ship_task::ShipTask;
use common::components::task_kind::TaskKind;
use common::components::task_queue::TaskQueue;
use common::components::{DockingBay, IsDocked, Sector};
use common::events::task_events::{AllTaskStartedMessageWriters, TaskInsertionMode};
use common::impl_all_task_kinds;
use common::session_data::ShipConfigId;
use common::session_data::ship_configs::MOCK_TRANSPORT_SHIP_CONFIG_ID;
use common::system_sets::SimulationSystems;
use common::types::entity_wrappers::{SectorEntity, TypedEntity};
use common::types::persistent_entity_id::PersistentFactionId;
use common::types::ship_tasks::*;
use game_data::IRON_ORE_ITEM_ID;
use persistence::data::ShipBehaviorSaveData;
use simulation::plugin::SimulationPlugin;
use std::ops::Deref;
use test_utils::test_app::TestApp;

pub use test_utils::helpers::*;

/// An empty universe with everything that's required to execute tasks.
/// Every [App::update] will execute exactly one tick.
pub fn create_test_app() -> TestApp {
    TestApp::default()
        .with_one_tick_per_update()
        .with_setup(|app| {
            app.init_resource::<ButtonInput<KeyCode>>();
            app.add_plugins((SimulationPlugin, ShipAiPlugin));
            app.add_message::<ExecuteTasks>();
            app.add_systems(
                FixedUpdate,
                execute_tasks.in_set(SimulationSystems::TaskCreation),
            );
        })
}

/// Adds ships which won't do anything on their own to the left sector. They are called "Ship 0", "Ship 1"...
pub fn add_ships(universe: &mut TestApp, config: ShipConfigId, amount: usize) {
    for i in 0..amount {
        universe.add_ship(
            config,
            left(i as f32 * 10.0, 0.0),
            &format!("Ship {i}"),
            ShipBehaviorSaveData::HoldPosition,
        );
    }
}

pub fn find_ships<const N: usize>(app: &mut App) -> [Entity; N] {
    std::array::from_fn(|i| find_by_name(app, &format!("Ship {i}")))
}

/// A sector containing a station, and some transport ships.
pub fn create_app_with_station<const SHIPS: usize>() -> (App, Entity, [Entity; SHIPS]) {
    let mut universe = create_test_app();
    universe.sectors.add(LEFT_SECTOR);
    universe
        .stations
        .add(left(0.0, 100.0), "Station", PersistentFactionId::next())
        .with_basic_modules()
        .with_sells(vec![IRON_ORE_ITEM_ID]);
    add_ships(&mut universe, MOCK_TRANSPORT_SHIP_CONFIG_ID, SHIPS);

    let mut app = universe.build();
    let station = find_by_name(&mut app, "Station");
    let ships = find_ships(&mut app);
    (app, station, ships)
}

/// Two sectors connected by a gate, and a transport ship inside the left one.
pub struct ConnectedSectors {
    pub app: App,
    pub ship: Entity,
    pub left_sector: Entity,
    pub right_sector: Entity,
}

impl ConnectedSectors {
    pub fn new() -> Self {
        let mut universe = create_test_app();
        universe.sectors.add(LEFT_SECTOR);
        universe.sectors.add(RIGHT_SECTOR);
        universe
            .gate_pairs
            .add(left(100.0, 0.0), right(-100.0, 0.0));
        add_ships(&mut universe, MOCK_TRANSPORT_SHIP_CONFIG_ID, 1);

        let mut app = universe.build();
        Self {
            ship: find_by_name(&mut app, "Ship 0"),
            left_sector: find_sector(&mut app, LEFT_SECTOR),
            right_sector: find_sector(&mut app, RIGHT_SECTOR),
            app,
        }
    }

    /// Returns the gates which need to be used to go from left to right.
    pub fn gates(&self) -> (Entity, Entity) {
        let pair = &get::<Sector>(&self.app, self.left_sector).gates
            [&SectorEntity::from(self.right_sector)];
        (pair.from.into(), pair.to.into())
    }
}

#[derive(Message)]
struct ExecuteTasks {
    ship: Entity,
    tasks: Vec<TaskKind>,
}

fn execute_tasks(
    mut messages: MessageReader<ExecuteTasks>,
    mut commands: Commands,
    mut task_queues: Query<&mut TaskQueue>,
    mut started_writers: AllTaskStartedMessageWriters,
) {
    for message in messages.read() {
        let mut queue = task_queues.get_mut(message.ship).unwrap();
        assert!(
            queue.active_task().is_none(),
            "Ships need to be idle before they are able to execute something else"
        );

        queue.queue = message.tasks.clone().into();
        apply_next_task(
            &mut queue,
            message.ship.into(),
            &mut commands.entity(message.ship),
            &mut started_writers,
        );
    }
}

/// Makes the ship execute exactly these tasks, without adding any of their preconditions.
/// The first one has already been started afterwards, but wasn't updated yet.
pub fn execute(app: &mut App, ship: Entity, tasks: impl Into<Vec<TaskKind>>) {
    app.world_mut().write_message(ExecuteTasks {
        ship,
        tasks: tasks.into(),
    });
    app.update();
}

/// Requests a task just like players and behaviors do, including all the tasks that are necessary to get there.
///
/// # Returns
/// The names of everything the ship is going to do.
pub fn plan<T: ShipTaskData>(app: &mut App, ship: Entity, task: T) -> Vec<&'static str> {
    command(app, ship, task, TaskInsertionMode::Append);
    app.update();
    planned_tasks(app, ship)
}

/// The names of all tasks in the order in which they are going to be executed, starting with the active one.
pub fn planned_tasks(app: &App, ship: Entity) -> Vec<&'static str> {
    names(get::<TaskQueue>(app, ship).iter())
}

pub fn names<'a>(tasks: impl IntoIterator<Item = &'a TaskKind>) -> Vec<&'static str> {
    macro_rules! task_name {
        ($(($variant:ident, $snake_case_variant:ident)),*) => {
            |task: &TaskKind| match task {
                $(TaskKind::$variant { .. } => stringify!($variant)),*
            }
        };
    }

    tasks
        .into_iter()
        .map(impl_all_task_kinds!(task_name))
        .collect()
}

/// The current state of the active task, or None if the ship is doing something else.
pub fn active<T: ShipTaskData>(app: &App, ship: Entity) -> Option<&T> {
    app.world().get::<ShipTask<T>>(ship).map(|x| x.deref())
}

pub fn is_executing<T: ShipTaskData>(app: &App, ship: Entity) -> bool {
    active::<T>(app, ship).is_some()
}

/// Runs the simulation until the ship is done with its active task, and calls the provided function after every tick
/// during which it's still being executed.
///
/// # Panics
/// If the ship never finishes.
pub fn run_while_executing<T: ShipTaskData>(
    app: &mut App,
    ship: Entity,
    mut after_tick: impl FnMut(&App),
) {
    for _ in 0..1000 {
        app.update();
        if !is_executing::<T>(app, ship) {
            return;
        }
        after_tick(app);
    }
    panic!("The ship never finished its task");
}

/// Something that's never going to finish on its own. Useful to see what happens after the previous task was completed.
pub fn wait(ship: Entity) -> TaskKind {
    AwaitingSignal {
        from: TypedEntity::Ship(ship.into()),
        goal: RequestAccessGoal::Docking,
    }
    .into()
}

/// Something went wrong, so the ship needs to stop no matter what it is doing.
pub fn abort(app: &mut App, ship: Entity) {
    app.world_mut().write_message(AbortTasksRequest {
        entity: ship.into(),
    });
    app.update();
}

/// The player wants the ship to stop.
pub fn cancel(app: &mut App, ship: Entity) {
    app.world_mut()
        .write_message(TaskCancellationWhileActiveRequest {
            entity: ship.into(),
        });
    app.update();
}

/// The player wants to remove everything but the active task.
pub fn cancel_queue(app: &mut App, ship: Entity) {
    app.world_mut()
        .write_message(TaskCancellationWhileInQueueRequest {
            entity: ship.into(),
            task_position_in_queue: 0,
        });
    app.update();
}

/// Moves the ship straight into the docking bay.
pub fn dock(app: &mut App, ship: Entity, station: Entity) {
    let target = TypedEntity::Station(station.into());
    execute(app, ship, [DockAtEntity { target }.into()]);
    run_until(app, 1000, "the ship to dock", |app| is_idle(app, ship));
    assert!(app.world().get::<IsDocked>(ship).is_some());
}

/// Makes sure that only a single ship at once is able to dock, undock or enter the orbit.
pub fn limit_access_to_one_ship(app: &mut App, target: Entity) {
    app.world_mut()
        .entity_mut(target)
        .insert((DockingBay::new(10, 1), InteractionQueue::new(1)));
}

/// Requests access without having to execute a [RequestAccess] task.
///
/// # Returns
/// true if access was granted, or false if the ship has been added to the queue.
pub fn request_access(
    app: &mut App,
    ship: Entity,
    target: Entity,
    goal: RequestAccessGoal,
) -> bool {
    let mut target = app.world_mut().entity_mut(target);
    let ship = ship.into();
    let result = match goal {
        RequestAccessGoal::Docking => target.get_mut::<DockingBay>().unwrap().try_dock(ship),
        RequestAccessGoal::Undocking => target.get_mut::<DockingBay>().unwrap().try_undock(ship),
        RequestAccessGoal::PlanetOrbit => target
            .get_mut::<InteractionQueue>()
            .unwrap()
            .try_start_interaction(ship),
    };
    result == InteractionQueueResult::ProceedImmediately
}

/// Adds the ship to the queue of something that's already in use, and makes it wait for its turn.
pub fn wait_for_access(app: &mut App, ship: Entity, target: Entity, goal: RequestAccessGoal) {
    assert!(!request_access(app, ship, target, goal));
    let from = TypedEntity::Station(target.into());
    execute(app, ship, [AwaitingSignal { from, goal }.into()]);
}
