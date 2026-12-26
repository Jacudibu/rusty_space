//! Players can tell ships to fly somewhere, and change their mind before the ship has arrived.

use crate::detours::{Detour, PlannedTask};
use crate::task_lifecycle::warn_about_error;
use crate::task_plan::TaskPlanner;
use crate::tasks::apply_next_task;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{BevyError, Commands, Entity, Message, MessageReader, Query, ResMut, debug};
use common::components::task_kind::TaskKind;
use common::components::task_queue::TaskQueue;
use common::events::task_events::{AllTaskCancelledMessageWriters, AllTaskStartedMessageWriters};
use common::types::entity_wrappers::ShipEntity;
use common::types::persistent_entity_id::NextPersistentIds;
use common::types::sector_position::SectorPosition;
use common::types::task_id::TaskId;

/// The ship should fly somewhere else, but still do everything that comes after that.
///
/// Won't do anything if the ship is already done with this task, or if it isn't a [TaskKind::MoveToPosition].
#[derive(Message)]
pub struct ChangeWaypointCommand {
    /// The affected entity.
    pub entity: ShipEntity,
    /// One of the tasks inside its [TaskQueue].
    pub task: TaskId,
    pub change: WaypointChange,
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub enum WaypointChange {
    MoveTo(SectorPosition),
    Remove,
}

/// Knows what happens to the tasks of a ship if one of its waypoints changes.
#[derive(SystemParam)]
pub struct WaypointPlanner<'w, 's> {
    planner: TaskPlanner<'w, 's>,
}

impl WaypointPlanner<'_, '_> {
    /// Changes the tasks in the same way as a [ChangeWaypointCommand], without having an effect on the ship itself.
    /// This allows players to see what they are about to do.
    ///
    /// # Arguments
    /// * `tasks`: All tasks of the ship, starting with the active one.
    ///
    /// # Returns
    /// false if it's not possible for the ship to get there. The tasks stay as they are in that case.
    pub fn preview(
        &self,
        ship: Entity,
        tasks: &mut Vec<PlannedTask>,
        waypoint: TaskId,
        change: WaypointChange,
    ) -> bool {
        match self.plan(ship, tasks, waypoint, change) {
            Ok(Some(detour)) => {
                detour.apply_to(tasks);
                true
            }
            Ok(None) => true,
            Err(_) => false,
        }
    }

    /// # Returns
    /// None if there's no such waypoint.
    fn plan(
        &self,
        ship: Entity,
        tasks: &[PlannedTask],
        waypoint: TaskId,
        change: WaypointChange,
    ) -> Result<Option<Detour>, BevyError> {
        let Some(position) = tasks.iter().position(|x| x.id == Some(waypoint)) else {
            return Ok(None);
        };
        if !matches!(tasks[position].kind, TaskKind::MoveToPosition { .. }) {
            return Ok(None);
        }

        let new_target = match change {
            WaypointChange::MoveTo(target) => Some(target),
            WaypointChange::Remove => None,
        };
        Detour::plan(&self.planner, ship, tasks, position, new_target).map(Some)
    }
}

/// Executes all [ChangeWaypointCommand]s in the order in which they have been sent.
pub(crate) fn change_waypoints(
    mut messages: MessageReader<ChangeWaypointCommand>,
    planner: WaypointPlanner,
    mut commands: Commands,
    mut all_task_queues: Query<&mut TaskQueue>,
    mut next_ids: ResMut<NextPersistentIds>,
    mut started_writers: AllTaskStartedMessageWriters,
    mut cancelled_writers: AllTaskCancelledMessageWriters,
) {
    for message in messages.read() {
        let ship = message.entity;
        let Ok(mut queue) = all_task_queues.get_mut(ship.into()) else {
            // The ship has been destroyed
            continue;
        };

        let tasks: Vec<_> = queue.iter().map(PlannedTask::from).collect();
        let detour = match planner.plan(ship.into(), &tasks, message.task, message.change) {
            Ok(Some(detour)) => detour,
            Ok(None) => {
                // Players don't see that right away, so it's nothing to worry about.
                debug!("{ship} is already done with {:?}", message.task);
                continue;
            }
            Err(error) => {
                warn_about_error("changing", "a waypoint", ship, error);
                continue;
            }
        };

        detour.take(
            ship,
            &mut queue,
            &mut commands,
            &mut next_ids,
            &mut cancelled_writers,
        );
        if queue.active_task().is_none() {
            apply_next_task(
                &mut queue,
                ship,
                &mut commands.entity(ship.into()),
                &mut started_writers,
            );
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::tasks::move_next_to;
    use crate::test_helpers::*;
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::{App, Vec2};
    use common::commands::TaskInsertionMode;
    use common::components::{InSector, Ship};
    use common::session_data::ship_configs::MOCK_TRANSPORT_SHIP_CONFIG_ID;
    use common::types::entity_wrappers::TypedEntity;
    use common::types::local_hex_position::LocalHexPosition;
    use common::types::persistent_entity_id::PersistentFactionId;
    use common::types::ship_tasks::{
        DockAtEntity, ExchangeWares, Follow, MoveToEntity, MoveToPosition, MoveToSector,
        RequestAccessGoal, UseGate,
    };
    use economy::ExchangeWareData;
    use game_data::IRON_ORE_ITEM_ID;
    use hexx::Hex;
    use rstest::rstest;

    const WAYPOINT: &str = "MoveToPosition";
    const GATE: [&str; 2] = ["MoveToEntity", "UseGate"];
    const DOCK: [&str; 3] = ["MoveToEntity", "RequestAccess", "DockAtEntity"];
    const FAR_SECTOR: Hex = Hex::new(2, 0);
    const ISOLATED_SECTOR: Hex = Hex::new(0, 5);
    /// From the left to the right sector.
    const GATE_POSITION: Vec2 = Vec2::new(100.0, 0.0);
    const OTHER_GATE_POSITION: Vec2 = Vec2::new(0.0, -500.0);

    /// There are ships in the left sector, which is connected to the right one, and that's connected to the far one.
    /// The station is in the right sector.
    /// There's also a second gate between the left and the right sector, but that one is usually a detour.
    struct Universe {
        app: App,
        ship: Entity,
        station: Entity,
    }

    impl Universe {
        fn new() -> Self {
            let mut universe = create_test_app();
            for sector in [LEFT_SECTOR, RIGHT_SECTOR, FAR_SECTOR, ISOLATED_SECTOR] {
                universe.sectors.add(sector);
            }
            for (x, sector) in [(LEFT_SECTOR, RIGHT_SECTOR), (RIGHT_SECTOR, FAR_SECTOR)] {
                universe.gate_pairs.add(at(x, 100.0), at(sector, -100.0));
            }
            universe
                .gate_pairs
                .add(left(0.0, -500.0), right(0.0, -500.0));
            universe
                .stations
                .add(right(0.0, 100.0), "Station", PersistentFactionId::next())
                .with_basic_modules()
                .with_sells(vec![IRON_ORE_ITEM_ID]);
            add_ships(&mut universe, MOCK_TRANSPORT_SHIP_CONFIG_ID, 2);

            let mut app = universe.build();
            let [ship, _] = find_ships(&mut app);
            let station = find_by_name(&mut app, "Station");
            give(&mut app, station, IRON_ORE_ITEM_ID, 10);
            Self { app, ship, station }
        }

        fn position(&mut self, sector: Hex, x: f32) -> SectorPosition {
            let sector = find_sector(&mut self.app, sector);
            SectorPosition::new(sector.into(), Vec2::new(x, -50.0))
        }

        fn next_to_other_gate(&mut self, sector: Hex) -> SectorPosition {
            let sector = find_sector(&mut self.app, sector);
            SectorPosition::new(sector.into(), OTHER_GATE_POSITION + Vec2::new(0.0, 50.0))
        }

        fn teleport(&mut self, ship: Entity, position: SectorPosition) {
            let mut ship = self.app.world_mut().entity_mut(ship);
            ship.insert((position, InSector::<Ship>::new(position.sector)));
        }

        /// The position of the first gate the ship is going to use.
        fn next_gate(&self) -> Vec2 {
            let queue = get::<TaskQueue>(&self.app, self.ship);
            let gate = queue.kinds().find_map(|x| match x {
                TaskKind::UseGate { data } => Some(data.enter_gate),
                _ => None,
            });
            position_of(&self.app, gate.unwrap().into()).local_position
        }

        /// Tells the ship to do this once it's done with everything else.
        ///
        /// # Returns
        /// The id of the task.
        fn append(&mut self, task: impl Into<TaskKind>) -> TaskId {
            command(&mut self.app, self.ship, task, TaskInsertionMode::Append);
            self.app.update();
            let queue = get::<TaskQueue>(&self.app, self.ship);
            queue.iter().last().unwrap().id
        }

        fn add_waypoint(&mut self, sector: Hex, x: f32) -> TaskId {
            let sector_position = self.position(sector, x);
            self.append(MoveToPosition { sector_position })
        }

        fn buy(&mut self) -> TaskId {
            let target = TypedEntity::Station(self.station.into());
            let data = ExchangeWareData::Buy(IRON_ORE_ITEM_ID, 10);
            self.append(ExchangeWares::new(target, data))
        }

        /// Also makes sure that the preview shows exactly what's going to happen.
        ///
        /// # Returns
        /// Everything the ship is going to do afterwards.
        fn change(&mut self, task: TaskId, change: WaypointChange) -> Vec<&'static str> {
            let expected = self.preview(task, change);
            self.send(task, change);
            self.app.update();

            let tasks = get::<TaskQueue>(&self.app, self.ship);
            assert_eq!(expected.len(), tasks.iter().count());
            for (expected, task) in expected.iter().zip(tasks.iter()) {
                assert_eq!(target_of(&expected.kind), target_of(&task.kind));
                assert_eq!(expected.kind.name(), task.kind.name());
                assert!(expected.id.is_none_or(|x| x == task.id));
            }
            planned_tasks(&self.app, self.ship)
        }

        fn send(&mut self, task: TaskId, change: WaypointChange) {
            self.app.world_mut().write_message(ChangeWaypointCommand {
                entity: self.ship.into(),
                task,
                change,
            });
        }

        fn preview(&mut self, task: TaskId, change: WaypointChange) -> Vec<PlannedTask> {
            let ship = self.ship;
            let preview = move |planner: WaypointPlanner, queues: Query<&TaskQueue>| {
                let queue = queues.get(ship).unwrap();
                let mut tasks = queue.iter().map(PlannedTask::from).collect();
                planner.preview(ship, &mut tasks, task, change);
                tasks
            };
            self.app.world_mut().run_system_once(preview).unwrap()
        }

        fn move_waypoint(&mut self, task: TaskId, sector: Hex, x: f32) -> Vec<&'static str> {
            let position = self.position(sector, x);
            self.change(task, WaypointChange::MoveTo(position))
        }

        fn remove(&mut self, task: TaskId) -> Vec<&'static str> {
            self.change(task, WaypointChange::Remove)
        }

        fn ids(&self) -> Vec<TaskId> {
            let queue = get::<TaskQueue>(&self.app, self.ship);
            queue.iter().map(|x| x.id).collect()
        }

        fn run_until_arrived_at(&mut self, sector: Hex, x: f32) {
            let position = self.position(sector, x);
            let ship = self.ship;
            run_until(&mut self.app, 3000, "the ship to arrive", |app| {
                position_of(app, ship).sector == position.sector
                    && distance(app, ship, position) < 10.0
            });
        }

        fn run_until_idle(&mut self) {
            let ship = self.ship;
            run_until(&mut self.app, 5000, "the ship to be done", |app| {
                is_idle(app, ship)
            });
        }
    }

    fn at(sector: Hex, x: f32) -> LocalHexPosition {
        LocalHexPosition::new(sector, Vec2::new(x, 0.0))
    }

    fn target_of(task: &TaskKind) -> Option<(Entity, Vec2)> {
        match task {
            TaskKind::MoveToPosition { data } => {
                let position = data.sector_position;
                Some((position.sector.into(), position.local_position))
            }
            TaskKind::MoveToEntity { data } => Some((data.target.into(), Vec2::ZERO)),
            TaskKind::UseGate { data } => Some((data.enter_gate.into(), Vec2::ZERO)),
            _ => None,
        }
    }

    #[rstest]
    #[case::active(0)]
    #[case::queued(1)]
    #[case::last(2)]
    fn only_the_chosen_waypoint_is_moved(#[case] index: usize) {
        let mut universe = Universe::new();
        let mut positions = [-100.0, -200.0, -300.0];
        let ids = positions.map(|x| universe.add_waypoint(LEFT_SECTOR, x));

        positions[index] = 50.0;
        assert_eq!(
            [WAYPOINT; 3].to_vec(),
            universe.move_waypoint(ids[index], LEFT_SECTOR, positions[index])
        );
        assert_eq!(ids.to_vec(), universe.ids());

        for x in positions {
            universe.run_until_arrived_at(LEFT_SECTOR, x);
        }
        universe.run_until_idle();
    }

    #[rstest]
    #[case::active(0)]
    #[case::queued(1)]
    #[case::last(2)]
    fn only_the_chosen_waypoint_is_removed(#[case] index: usize) {
        let mut universe = Universe::new();
        let positions = [-100.0, -200.0, -300.0];
        let mut ids = positions
            .map(|x| universe.add_waypoint(LEFT_SECTOR, x))
            .to_vec();

        universe.remove(ids.remove(index));
        assert_eq!(ids, universe.ids());
        assert_eq!(
            [WAYPOINT; 2].to_vec(),
            planned_tasks(&universe.app, universe.ship)
        );
        universe.run_until_idle();
    }

    #[test]
    fn ships_without_any_other_tasks_stop() {
        let mut universe = Universe::new();
        let waypoint = universe.add_waypoint(RIGHT_SECTOR, 50.0);
        assert!(universe.remove(waypoint).is_empty());
        assert!(!is_executing::<MoveToEntity>(&universe.app, universe.ship));
    }

    #[test]
    fn ships_find_the_way_to_other_sectors_and_back() {
        let mut universe = Universe::new();
        let first = universe.add_waypoint(LEFT_SECTOR, -200.0);
        let second = universe.add_waypoint(LEFT_SECTOR, 50.0);

        let there_and_back = [&GATE[..], &[WAYPOINT], &GATE, &[WAYPOINT]].concat();
        let tasks = universe.move_waypoint(first, RIGHT_SECTOR, 50.0);
        assert_eq!(there_and_back, tasks);
        let tasks = universe.move_waypoint(first, FAR_SECTOR, 50.0);
        let far_and_back = [&GATE[..], &GATE, &[WAYPOINT], &GATE, &GATE, &[WAYPOINT]].concat();
        assert_eq!(far_and_back, tasks);
        let tasks = universe.move_waypoint(first, LEFT_SECTOR, 0.0);
        assert_eq!([WAYPOINT; 2].to_vec(), tasks);
        assert_eq!(vec![first, second], universe.ids());

        universe.move_waypoint(first, FAR_SECTOR, 50.0);
        universe.run_until_arrived_at(FAR_SECTOR, 50.0);
        universe.run_until_arrived_at(LEFT_SECTOR, 50.0);
        universe.run_until_idle();
    }

    #[test]
    fn detours_are_gone_once_their_waypoint_is_removed() {
        let mut universe = Universe::new();
        universe.add_waypoint(LEFT_SECTOR, -200.0);
        let detour = universe.add_waypoint(FAR_SECTOR, 50.0);
        universe.add_waypoint(LEFT_SECTOR, 50.0);

        assert_eq!([WAYPOINT; 2].to_vec(), universe.remove(detour));
    }

    #[test]
    fn ships_choose_another_gate_if_that_is_faster() {
        let mut universe = Universe::new();
        let waypoint = universe.add_waypoint(LEFT_SECTOR, -50.0);
        universe.add_waypoint(RIGHT_SECTOR, 0.0);
        assert_eq!(GATE_POSITION, universe.next_gate());

        let position = universe.next_to_other_gate(LEFT_SECTOR);
        universe.change(waypoint, WaypointChange::MoveTo(position));
        assert_eq!(OTHER_GATE_POSITION, universe.next_gate());
    }

    /// Nobody knows where it's going to be by then, so that's only a guess.
    #[test]
    fn the_fastest_gate_depends_on_the_ship_that_is_followed() {
        let mut universe = Universe::new();
        let [_, leader] = find_ships(&mut universe.app);
        let waypoint = universe.add_waypoint(LEFT_SECTOR, -50.0);
        let position = universe.next_to_other_gate(RIGHT_SECTOR);
        universe.teleport(leader, position);
        universe.append(Follow {
            target: leader.into(),
        });
        universe.move_waypoint(waypoint, LEFT_SECTOR, 0.0);
        assert_eq!(OTHER_GATE_POSITION, universe.next_gate());

        let mut universe = Universe::new();
        let [ship, leader] = find_ships(&mut universe.app);
        let waypoint = universe.add_waypoint(LEFT_SECTOR, -50.0);
        universe.add_waypoint(RIGHT_SECTOR, 0.0);
        let position = universe.next_to_other_gate(LEFT_SECTOR);
        universe.teleport(leader, position);
        let follow = Follow {
            target: leader.into(),
        };
        command(&mut universe.app, ship, follow, TaskInsertionMode::Prepend);
        universe.app.update();
        assert_eq!(GATE_POSITION, universe.next_gate());
        universe.remove(waypoint);
        assert_eq!(OTHER_GATE_POSITION, universe.next_gate());
    }

    #[test]
    fn ships_go_to_where_the_next_target_is_right_now() {
        let mut universe = Universe::new();
        let [_, other_ship] = find_ships(&mut universe.app);
        let waypoint = universe.add_waypoint(LEFT_SECTOR, -50.0);
        universe.append(move_next_to(TypedEntity::Ship(other_ship.into())));
        let position = universe.position(FAR_SECTOR, 0.0);
        universe.teleport(other_ship, position);

        let expected = [&[WAYPOINT], &GATE[..], &GATE, &["MoveToEntity"]].concat();
        let tasks = universe.move_waypoint(waypoint, LEFT_SECTOR, -100.0);
        assert_eq!(expected, tasks);
    }

    /// Ships can't turn around inside a gate, but they are able to come back.
    #[test]
    fn plans_can_change_inside_a_gate() {
        for is_removed in [false, true] {
            let mut universe = Universe::new();
            let waypoint = universe.add_waypoint(FAR_SECTOR, 50.0);
            let ship = universe.ship;
            run_until(&mut universe.app, 1000, "the ship to enter", |app| {
                is_executing::<UseGate>(app, ship)
            });

            if is_removed {
                assert_eq!(vec!["UseGate"], universe.remove(waypoint));
                universe.run_until_idle();
                let sector = find_sector(&mut universe.app, RIGHT_SECTOR);
                assert_eq!(sector, sector_of(&universe.app, ship));
            } else {
                let expected = [&["UseGate"], &GATE[..], &[WAYPOINT]].concat();
                let tasks = universe.move_waypoint(waypoint, LEFT_SECTOR, -50.0);
                assert_eq!(expected, tasks);
                universe.run_until_arrived_at(LEFT_SECTOR, -50.0);
            }
        }
    }

    /// The goods are already reserved, and the station still expects the ship.
    #[rstest]
    #[case::removed(None)]
    #[case::same_sector_as_the_station(Some(RIGHT_SECTOR))]
    #[case::further_away(Some(FAR_SECTOR))]
    fn trades_after_a_waypoint_still_happen(#[case] sector: Option<Hex>) {
        let mut universe = Universe::new();
        let waypoint = universe.add_waypoint(LEFT_SECTOR, -200.0);
        let trade = universe.buy();
        let planned = total_planned(&mut universe.app, IRON_ORE_ITEM_ID);
        assert!(planned > 0);

        let buy = [&DOCK[..], &["ExchangeWares"]].concat();
        let (tasks, expected) = match sector {
            None => (universe.remove(waypoint), [&GATE[..], &buy].concat()),
            Some(RIGHT_SECTOR) => (
                universe.move_waypoint(waypoint, RIGHT_SECTOR, 50.0),
                [&GATE[..], &[WAYPOINT], &buy].concat(),
            ),
            Some(sector) => (
                universe.move_waypoint(waypoint, sector, 50.0),
                [&GATE[..], &GATE, &[WAYPOINT], &GATE, &buy].concat(),
            ),
        };
        assert_eq!(expected, tasks);
        assert_eq!(Some(&trade), universe.ids().last());
        assert_eq!(planned, total_planned(&mut universe.app, IRON_ORE_ITEM_ID));

        universe.run_until_idle();
        assert_eq!(10, stored(&universe.app, universe.ship, IRON_ORE_ITEM_ID));
        assert_eq!(0, total_planned(&mut universe.app, IRON_ORE_ITEM_ID));
    }

    #[test]
    fn ships_still_have_to_undock() {
        let mut universe = Universe::new();
        let [_, other_ship] = find_ships(&mut universe.app);
        let target = TypedEntity::Station(universe.station.into());
        universe.append(DockAtEntity { target });
        universe.run_until_idle();
        limit_access_to_one_ship(&mut universe.app, universe.station);
        let docking = RequestAccessGoal::Docking;
        request_access(&mut universe.app, other_ship, universe.station, docking);
        let waypoint = universe.add_waypoint(RIGHT_SECTOR, 50.0);
        universe.app.update();

        let undock = ["AwaitingSignal", "Undock"];
        let expected = [&undock[..], &GATE, &[WAYPOINT]].concat();
        let tasks = universe.move_waypoint(waypoint, FAR_SECTOR, 50.0);
        assert_eq!(expected, tasks);
        assert_eq!(undock.to_vec(), universe.remove(waypoint));
    }

    /// Only the way there is part of the queue in this case, but nothing at the end of it.
    #[test]
    fn ships_still_go_to_the_sector_after_the_waypoint() {
        let mut universe = Universe::new();
        let waypoint = universe.add_waypoint(LEFT_SECTOR, -50.0);
        let sector = find_sector(&mut universe.app, RIGHT_SECTOR).into();
        universe.append(MoveToSector { sector });

        let expected = [&GATE[..], &GATE, &[WAYPOINT], &GATE].concat();
        let tasks = universe.move_waypoint(waypoint, FAR_SECTOR, 0.0);
        assert_eq!(expected, tasks);
        assert_eq!(GATE.to_vec(), universe.remove(waypoint));
    }

    #[test]
    fn nothing_happens_if_there_is_no_way_to_get_there() {
        let mut universe = Universe::new();
        let waypoint = universe.add_waypoint(LEFT_SECTOR, -50.0);
        universe.add_waypoint(RIGHT_SECTOR, -50.0);
        let ids = universe.ids();

        universe.move_waypoint(waypoint, ISOLATED_SECTOR, 0.0);
        assert_eq!(ids, universe.ids());
    }

    #[test]
    fn other_tasks_are_not_affected() {
        let mut universe = Universe::new();
        universe.add_waypoint(RIGHT_SECTOR, -50.0);
        universe.buy();
        let waypoint = universe.add_waypoint(LEFT_SECTOR, -50.0);

        let ids = universe.ids();
        let mut waypoints = 0;
        for id in &ids {
            let queue = get::<TaskQueue>(&universe.app, universe.ship);
            let task = queue.iter().find(|x| x.id == *id).unwrap();
            if matches!(task.kind, TaskKind::MoveToPosition { .. }) {
                waypoints += 1;
                continue;
            }
            universe.move_waypoint(*id, LEFT_SECTOR, 0.0);
            universe.remove(*id);
            assert_eq!(ids, universe.ids());
        }
        assert_eq!(2, waypoints);

        // Ships never wait for players. By the time a command arrives, they might have already completed something.
        let missing = waypoint;
        universe.remove(waypoint);
        let ids = universe.ids();
        universe.remove(missing);
        universe.move_waypoint(missing, LEFT_SECTOR, 0.0);
        assert_eq!(ids, universe.ids());
    }

    #[test]
    fn commands_of_the_same_tick_are_executed_in_the_order_in_which_they_were_sent() {
        let mut universe = Universe::new();
        let waypoint = universe.add_waypoint(LEFT_SECTOR, -50.0);
        for (sector, x) in [(FAR_SECTOR, 0.0), (RIGHT_SECTOR, 0.0), (LEFT_SECTOR, 70.0)] {
            let position = universe.position(sector, x);
            universe.send(waypoint, WaypointChange::MoveTo(position));
        }
        // This one relies on the new position
        let task = move_to(find_sector(&mut universe.app, LEFT_SECTOR), Vec2::ZERO);
        command(
            &mut universe.app,
            universe.ship,
            task,
            TaskInsertionMode::Append,
        );
        universe.app.update();

        assert_eq!(
            [WAYPOINT; 2].to_vec(),
            planned_tasks(&universe.app, universe.ship)
        );
        universe.run_until_arrived_at(LEFT_SECTOR, 70.0);
    }
}
