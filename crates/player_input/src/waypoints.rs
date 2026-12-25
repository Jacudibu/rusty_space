use crate::camera::MainCamera;
use crate::entity_selection::mouse_cursor::{MouseSectorPosition, calculate_sector_pos};
use crate::{ConstructionMode, EntityIsSelected, MouseCursor};
use bevy::app::{App, Plugin, Update};
use bevy::ecs::entity::EntityHashMap;
use bevy::ecs::system::SystemParam;
use bevy::input::ButtonInput;
use bevy::platform::collections::{HashMap, HashSet};
use bevy::prelude::{
    Entity, IntoScheduleConfigs, MouseButton, OnExit, Projection, Query, Res, ResMut, Resource,
    Single, State, SystemSet, Vec2, With, in_state,
};
use common::components::task_kind::TaskKind;
use common::components::task_queue::TaskQueue;
use common::components::{LocalPlayerFaction, Owner, Sector, Ship};
use common::simulation_time::SimulationTime;
use common::states::{ApplicationState, MouseCursorOverUiState};
use common::types::entity_id_map::SectorIdMap;
use common::types::local_hex_position::LocalHexPosition;
use common::types::map_layout::MapLayout;
use common::types::persistent_entity_id::ComponentWithPersistentId;
use common::types::sector_position::SectorPosition;
use common::types::task_id::TaskId;
use player_commands::{PlayerCommand, PlayerCommandWriter, Waypoint};
use ship_ai::{PlannedTask, WaypointChange, WaypointPlanner};

/// How many pixels the mouse may be away from the center of a handle, no matter how far we have zoomed out.
/// That's a lot more than what's visible, nobody wants to aim for something that small.
const GRAB_RADIUS: f32 = 14.0;
/// How many pixels the mouse has to move until the player is really dragging something, and not just clicking on it.
const MINIMUM_DRAG_DISTANCE: f32 = 2.0;

/// Adds a handle to all positions our selected ships were told to fly to. The player can drag them around, or remove
/// them with a right click.
pub struct WaypointPlugin;
impl Plugin for WaypointPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WaypointHandles>();
        app.add_systems(OnExit(ApplicationState::InGame), reset);
        app.add_systems(
            Update,
            update_waypoint_handles
                .in_set(WaypointHandleSystems)
                .run_if(in_state(ApplicationState::InGame)),
        );
    }
}

/// Updates the [WaypointHandles] during [Update]. Whoever displays them or reacts to mouse clicks should run afterwards.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct WaypointHandleSystems;

/// The waypoints of our selected ships, and whatever the player is doing to them.
#[derive(Resource, Default)]
pub struct WaypointHandles {
    handles: Vec<WaypointHandle>,
    pixel_size: f32,
    /// What ships are going to do as soon as they know about the changes.
    changed_routes: EntityHashMap<Vec<PlannedTask>>,

    dragged: Option<DraggedHandle>,
    /// The right mouse button has been pressed on these, but not released yet.
    about_to_be_removed: Option<HashSet<Waypoint>>,
    sent_changes: Vec<SentChange>,
    /// Whether the last click with this button was meant for a handle, and not for whatever is below it.
    has_caught_left_click: bool,
    has_caught_right_click: bool,
}

/// Something that can be grabbed with the mouse.
///
/// If multiple ships were told to fly to the same position, all of them share the same handle.
pub struct WaypointHandle {
    /// The center of the handle in world space.
    pub position: Vec2,
    /// Whether the player is pointing at this one, or is dragging it around.
    pub is_active: bool,
    waypoints: HashSet<Waypoint>,
}

struct DraggedHandle {
    waypoints: HashSet<Waypoint>,
    /// Where the player started to drag it, in world space.
    origin: Vec2,
    /// From the cursor to the center of the handle. Nobody hits that exactly, and the handle shouldn't jump.
    offset: Vec2,
    /// The last position that made sense, or None if the handle wasn't moved yet.
    target: Option<MouseSectorPosition>,
}

/// The simulation executes commands at the start of the next tick, which won't be anytime soon if the game is paused.
/// Until then, everything should look as if this has already happened.
struct SentChange {
    tick: u32,
    waypoints: HashSet<Waypoint>,
    change: WaypointChange,
}

impl WaypointHandles {
    pub fn iter(&self) -> impl Iterator<Item = &WaypointHandle> {
        self.handles.iter()
    }

    /// The size of a logical pixel in world space. Handles should have the same size on every zoom level.
    pub fn pixel_size(&self) -> f32 {
        self.pixel_size
    }

    /// What the ship is going to do with all the changes that aren't part of its [TaskQueue] yet.
    /// None if there aren't any.
    pub fn changed_route(&self, ship: Entity) -> Option<impl Iterator<Item = &TaskKind>> {
        let route = self.changed_routes.get(&ship)?;
        Some(route.iter().map(|x| &x.kind))
    }

    /// Whether the last click was meant for a handle. In that case, nobody else should react to it.
    pub(crate) fn has_caught_click(&self, button: MouseButton) -> bool {
        match button {
            MouseButton::Left => self.has_caught_left_click,
            MouseButton::Right => self.has_caught_right_click,
            _ => false,
        }
    }
}

/// Returns the position of the closest handle within the list.
fn find_handle(handles: &[WaypointHandle], cursor: Vec2, max_distance: f32) -> Option<usize> {
    handles
        .iter()
        .map(|x| x.position.distance(cursor))
        .enumerate()
        .filter(|(_, distance)| *distance <= max_distance)
        .min_by(|(_, a), (_, b)| a.total_cmp(b))
        .map(|(index, _)| index)
}

/// The handles belong to ships that don't exist anymore.
fn reset(mut handles: ResMut<WaypointHandles>) {
    *handles = WaypointHandles::default();
}

#[derive(SystemParam)]
struct Input<'w, 's> {
    buttons: Res<'w, ButtonInput<MouseButton>>,
    cursor: Res<'w, MouseCursor>,
    is_over_ui: Res<'w, State<MouseCursorOverUiState>>,
    construction_mode: Res<'w, State<ConstructionMode>>,
    camera: Single<'w, 's, &'static Projection, With<MainCamera>>,
    map_layout: Res<'w, MapLayout>,
    sectors: Res<'w, SectorIdMap>,
}

impl Input<'_, '_> {
    /// Where the player is pointing at in world space. None if that's a window, or something outside of the game.
    fn cursor(&self) -> Option<Vec2> {
        match self.is_over_ui.get() {
            MouseCursorOverUiState::OverUI => None,
            MouseCursorOverUiState::NotOverUI => self.cursor.world_space,
        }
    }

    /// The size of a logical pixel in world space.
    fn pixel_size(&self) -> f32 {
        match *self.camera {
            Projection::Orthographic(x) => x.scale,
            _ => 1.0,
        }
    }

    /// Returns None if ships can't fly there.
    fn sector_position(&self, world_position: Vec2) -> Option<MouseSectorPosition> {
        calculate_sector_pos(world_position, &self.map_layout, &self.sectors).filter(|x| {
            self.map_layout
                .is_within_sector(x.sector_position.local_position)
        })
    }
}

/// All ships that are selected and listen to the player.
#[derive(SystemParam)]
struct SelectedShips<'w, 's> {
    faction: Res<'w, LocalPlayerFaction>,
    ships: Query<
        'w,
        's,
        (Entity, &'static Ship, &'static Owner, &'static TaskQueue),
        With<EntityIsSelected>,
    >,
    sectors: Query<'w, 's, &'static Sector>,
    planner: WaypointPlanner<'w, 's>,
}

type Routes = EntityHashMap<Vec<PlannedTask>>;

impl SelectedShips<'_, '_> {
    fn iter(&self) -> impl Iterator<Item = (Entity, &Ship, &TaskQueue)> {
        self.ships
            .iter()
            .filter(|(_, _, owner, _)| self.faction.owns(owner))
            .map(|(entity, ship, _, queue)| (entity, ship, queue))
    }

    /// Changes the routes of all ships with one of these waypoints.
    ///
    /// # Returns
    /// false if at least one of the ships isn't able to do that.
    fn change_routes(
        &self,
        routes: &mut Routes,
        waypoints: &HashSet<Waypoint>,
        change: WaypointChange,
    ) -> bool {
        let mut is_possible = true;
        for (entity, ship, queue) in self.iter() {
            for task in queue.iter().filter(|x| {
                waypoints.contains(&Waypoint {
                    ship: ship.id(),
                    task: x.id,
                })
            }) {
                let route = routes
                    .entry(entity)
                    .or_insert_with(|| queue.iter().map(PlannedTask::from).collect());
                is_possible &= self.planner.preview(entity, route, task.id, change);
            }
        }
        is_possible
    }

    fn collect_handles(&self, changed_routes: &Routes) -> Vec<WaypointHandle> {
        let mut handles = Vec::<WaypointHandle>::new();
        let mut indices = HashMap::new();
        let mut add = |ship: &Ship, task: Option<TaskId>, kind: &TaskKind| {
            let (Some(task), TaskKind::MoveToPosition { data }) = (task, kind) else {
                return;
            };
            let SectorPosition {
                sector,
                local_position,
            } = data.sector_position;
            let Ok(center) = self.sectors.get(sector.into()).map(|x| x.world_pos) else {
                return;
            };
            let key = (sector, local_position.to_array().map(f32::to_bits));
            let index = *indices.entry(key).or_insert_with(|| {
                handles.push(WaypointHandle {
                    position: center + local_position,
                    is_active: false,
                    waypoints: HashSet::default(),
                });
                handles.len() - 1
            });
            handles[index].waypoints.insert(Waypoint {
                ship: ship.id(),
                task,
            });
        };

        for (entity, ship, queue) in self.iter() {
            match changed_routes.get(&entity) {
                Some(route) => route.iter().for_each(|x| add(ship, x.id, &x.kind)),
                None => queue.iter().for_each(|x| add(ship, Some(x.id), &x.kind)),
            }
        }
        handles
    }
}

fn update_waypoint_handles(
    input: Input,
    ships: SelectedShips,
    simulation_time: Res<SimulationTime>,
    mut state: ResMut<WaypointHandles>,
    mut commands: PlayerCommandWriter,
) {
    let state = state.as_mut();
    let tick = simulation_time.tick();
    state.sent_changes.retain(|x| x.tick == tick);

    let mut routes = Routes::default();
    for x in &state.sent_changes {
        ships.change_routes(&mut routes, &x.waypoints, x.change);
    }
    // Whoever is about to place a station needs the mouse for something else.
    let is_placing_station = input.construction_mode.get() == &ConstructionMode::On;
    let collect_handles = |routes: &Routes| match is_placing_station {
        true => Vec::new(),
        false => ships.collect_handles(routes),
    };
    let mut handles = collect_handles(&routes);

    let cursor = input.cursor();
    let pixel_size = input.pixel_size();
    let max_distance = GRAB_RADIUS * pixel_size;
    let hovered = cursor
        .and_then(|x| find_handle(&handles, x, max_distance))
        .map(|x| &handles[x]);

    if input.buttons.just_pressed(MouseButton::Left) {
        state.has_caught_left_click = hovered.is_some();
        state.dragged = hovered.zip(cursor).map(|(handle, cursor)| DraggedHandle {
            waypoints: handle.waypoints.clone(),
            origin: cursor,
            offset: handle.position - cursor,
            target: None,
        });
    }
    if input.buttons.just_pressed(MouseButton::Right) {
        // Whatever is being dragged right now goes back to where it was.
        let was_dragging = state.dragged.take().is_some();
        state.has_caught_right_click = was_dragging || hovered.is_some();
        state.about_to_be_removed = hovered
            .filter(|_| !was_dragging)
            .map(|x| x.waypoints.clone());
    }

    let mut has_changed = false;
    if let Some(mut dragged) = state.dragged.take() {
        // Some of the ships might have arrived in the meantime.
        dragged
            .waypoints
            .retain(|x| handles.iter().any(|handle| handle.waypoints.contains(x)));

        let min_distance = MINIMUM_DRAG_DISTANCE * pixel_size;
        let new_target = cursor
            .filter(|x| dragged.target.is_some() || x.distance(dragged.origin) > min_distance)
            .and_then(|x| input.sector_position(x + dragged.offset));
        // It stays at the last position that made sense if the new one doesn't.
        for target in new_target.into_iter().chain(dragged.target) {
            let mut new_routes = routes.clone();
            let change = WaypointChange::MoveTo(target.sector_position);
            if ships.change_routes(&mut new_routes, &dragged.waypoints, change) {
                routes = new_routes;
                dragged.target = Some(target);
                has_changed = true;
                break;
            }
        }

        if dragged.waypoints.is_empty() {
            // Nothing left to drag
        } else if !input.buttons.just_released(MouseButton::Left) {
            state.dragged = Some(dragged);
        } else if let Some(target) = dragged.target {
            commands.send(PlayerCommand::MoveWaypoints {
                waypoints: dragged.waypoints.iter().copied().collect(),
                position: LocalHexPosition::new(
                    target.coordinates,
                    target.sector_position.local_position,
                ),
            });
            state.sent_changes.push(SentChange {
                tick,
                waypoints: dragged.waypoints,
                change: WaypointChange::MoveTo(target.sector_position),
            });
        }
    }

    if input.buttons.just_released(MouseButton::Right)
        && let Some(waypoints) = state.about_to_be_removed.take()
        && hovered.is_some_and(|x| !x.waypoints.is_disjoint(&waypoints))
    {
        commands.send(PlayerCommand::RemoveWaypoints {
            waypoints: waypoints.iter().copied().collect(),
        });
        ships.change_routes(&mut routes, &waypoints, WaypointChange::Remove);
        has_changed = true;
        state.sent_changes.push(SentChange {
            tick,
            waypoints,
            change: WaypointChange::Remove,
        });
    }

    if has_changed {
        handles = collect_handles(&routes);
    }
    let active_handle = match (&state.dragged, cursor) {
        (Some(dragged), _) => handles
            .iter()
            .position(|x| !x.waypoints.is_disjoint(&dragged.waypoints)),
        (None, Some(cursor)) => find_handle(&handles, cursor, max_distance),
        (None, None) => None,
    };
    if let Some(index) = active_handle {
        handles[index].is_active = true;
    }

    state.handles = handles;
    state.pixel_size = pixel_size;
    state.changed_routes = routes;
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::PlayerInputPlugin;
    use bevy::asset::{AssetApp, AssetPlugin};
    use bevy::ecs::system::RunSystemOnce;
    use bevy::gizmos::GizmoAsset;
    use bevy::input::mouse::MouseButtonInput;
    use bevy::input::{ButtonState, InputPlugin};
    use bevy::prelude::{AppExtStates, Messages, NextState};
    use bevy::state::state::FreelyMutableState;
    use common::components::LocalPlayerFaction;
    use common::session_data::ship_configs::MOCK_TRANSPORT_SHIP_CONFIG_ID;
    use common::types::entity_wrappers::TypedEntity;
    use common::types::persistent_entity_id::PersistentFactionId;
    use common::types::ship_tasks::DockAtEntity;
    use hexx::Hex;
    use persistence::data::ShipBehaviorSaveData;
    use player_commands::{IssuedPlayerCommand, PlayerCommandsPlugin};
    use rstest::rstest;
    use ship_ai::ShipAiPlugin;
    use simulation::plugin::SimulationPlugin;
    use test_utils::helpers::*;
    use test_utils::test_app::TestApp;

    const LEFT: MouseButton = MouseButton::Left;
    const RIGHT: MouseButton = MouseButton::Right;
    /// There's no way to get there.
    const ISOLATED_SECTOR: Hex = Hex::new(0, 5);
    const NOWHERE: Hex = Hex::new(20, 20);

    /// Two of our ships and one of somebody else are inside the left sector, which is connected to the right one.
    /// Everything is selected.
    struct Universe {
        app: App,
        ships: [Entity; 2],
        other_ship: Entity,
    }

    impl Universe {
        fn new() -> Self {
            let faction_id = PersistentFactionId::next();
            let mut universe =
                TestApp::default()
                    .with_one_tick_per_update()
                    .with_setup(move |app| {
                        app.add_plugins((AssetPlugin::default(), InputPlugin));
                        app.init_asset::<GizmoAsset>();
                        app.add_plugins((SimulationPlugin, ShipAiPlugin, PlayerCommandsPlugin));
                        app.add_plugins(PlayerInputPlugin);
                        app.insert_state(MouseCursorOverUiState::NotOverUI);
                        app.insert_resource(LocalPlayerFaction { faction_id });
                    });
            for sector in [LEFT_SECTOR, RIGHT_SECTOR, ISOLATED_SECTOR] {
                universe.sectors.add(sector);
            }
            universe
                .gate_pairs
                .add(left(400.0, 0.0), right(-400.0, 0.0));
            universe
                .stations
                .add(left(0.0, 300.0), "Station", faction_id)
                .with_basic_modules();
            for (name, owner) in [
                ("Ship 0", faction_id),
                ("Ship 1", faction_id),
                ("Other Ship", PersistentFactionId::next()),
            ] {
                universe.ships.add(
                    MOCK_TRANSPORT_SHIP_CONFIG_ID,
                    left(0.0, 0.0),
                    0.0,
                    name,
                    ShipBehaviorSaveData::HoldPosition,
                    owner,
                );
            }

            let mut app = universe.build();
            let ships = ["Ship 0", "Ship 1"].map(|x| find_by_name(&mut app, x));
            let other_ship = find_by_name(&mut app, "Other Ship");
            let mut universe = Self {
                app,
                ships,
                other_ship,
            };
            for ship in [ships[0], ships[1], other_ship] {
                universe.select(ship);
            }
            universe
        }

        /// The first ship is on its way to these positions within its sector.
        fn with_waypoints<const N: usize>(waypoints: [Vec2; N]) -> Self {
            let mut universe = Self::new();
            for x in waypoints {
                universe.add_waypoint(universe.ships[0], x);
            }
            universe.app.update();
            universe
        }

        fn add_waypoint(&mut self, ship: Entity, position: Vec2) {
            let task = move_to(sector_of(&self.app, ship), position);
            enqueue(&mut self.app, ship, [task.into()]);
        }

        fn select(&mut self, ship: Entity) {
            let mut ship = self.app.world_mut().entity_mut(ship);
            ship.insert(EntityIsSelected {});
        }

        fn is_selected(&self, ship: Entity) -> bool {
            self.app.world().get::<EntityIsSelected>(ship).is_some()
        }

        fn point_at(&mut self, sector: Hex, position: Vec2) {
            let world = self.app.world();
            let layout = world.resource::<MapLayout>();
            let world_space = layout.hex_layout.hex_to_world_pos(sector) + position;
            let sectors = world.resource::<SectorIdMap>();
            let sector_space = calculate_sector_pos(world_space, layout, sectors);
            self.app.insert_resource(MouseCursor {
                screen_space: None,
                world_space: Some(world_space),
                sector_space,
            });
            self.app.update();
        }

        fn set_button(&mut self, button: MouseButton, state: ButtonState) {
            self.app.world_mut().write_message(MouseButtonInput {
                button,
                state,
                window: Entity::PLACEHOLDER,
            });
            self.app.update();
        }

        fn press(&mut self, button: MouseButton) {
            self.set_button(button, ButtonState::Pressed);
        }

        /// It takes one more tick until the simulation knows about it.
        fn release(&mut self, button: MouseButton) {
            self.set_button(button, ButtonState::Released);
        }

        fn click(&mut self, button: MouseButton) {
            self.press(button);
            self.release(button);
            self.app.update();
        }

        /// The waypoints inside the queue of the ship, relative to the center of the left sector.
        fn waypoints(&self, ship: Entity) -> Vec<Vec2> {
            let tasks = get::<TaskQueue>(&self.app, ship).kinds();
            let positions = tasks.filter_map(|x| match x {
                TaskKind::MoveToPosition { data } => Some(data.sector_position),
                _ => None,
            });
            positions
                .map(|x| self.center_of(x.sector.into()) + x.local_position)
                .collect()
        }

        fn center_of(&self, sector: Entity) -> Vec2 {
            get::<Sector>(&self.app, sector).world_pos
        }

        fn handles(&self) -> Vec<Vec2> {
            let handles = self.app.world().resource::<WaypointHandles>();
            handles.iter().map(|x| x.position).collect()
        }

        fn set_state(&mut self, state: impl FreelyMutableState) {
            let mut next_state = self.app.world_mut().resource_mut::<NextState<_>>();
            next_state.set(state);
            self.app.update();
        }

        /// Everything the player has told the simulation since the last time somebody asked.
        fn commands(&mut self) -> Vec<PlayerCommand> {
            let world = self.app.world_mut();
            let mut messages = world.resource_mut::<Messages<IssuedPlayerCommand>>();
            messages.drain().map(|x| x.command).collect()
        }
    }

    const FIRST: Vec2 = Vec2::new(-300.0, 0.0);
    const SECOND: Vec2 = Vec2::new(-300.0, -200.0);
    /// The player doesn't need to hit the exact center.
    const NEARBY: Vec2 = Vec2::new(5.0, -5.0);

    #[test]
    fn waypoints_can_be_dragged_into_other_sectors() {
        let mut universe = Universe::with_waypoints([FIRST, SECOND]);
        let ship = universe.ships[0];
        assert_eq!(vec![FIRST, SECOND], universe.handles());

        universe.point_at(LEFT_SECTOR, FIRST + NEARBY);
        universe.press(LEFT);
        assert_eq!(vec![FIRST, SECOND], universe.handles());
        universe.point_at(LEFT_SECTOR, Vec2::new(200.0, 0.0));
        assert_eq!(
            vec![Vec2::new(200.0, 0.0) - NEARBY, SECOND],
            universe.handles()
        );
        let target = Vec2::new(-100.0, 50.0);
        universe.point_at(RIGHT_SECTOR, target);

        // Everyone can see where the ship is about to go, but it doesn't know about it yet.
        let right_sector = find_sector(&mut universe.app, RIGHT_SECTOR);
        let target = universe.center_of(right_sector) + target - NEARBY;
        let handles = universe.app.world().resource::<WaypointHandles>();
        let route = handles.changed_route(ship).unwrap();
        assert_eq!(
            vec![
                "MoveToEntity",
                "UseGate",
                "MoveToPosition",
                "MoveToEntity",
                "UseGate",
                "MoveToPosition"
            ],
            route.map(|x| x.name()).collect::<Vec<_>>()
        );
        assert_eq!(vec![target, SECOND], universe.handles());
        assert_eq!(vec![FIRST, SECOND], universe.waypoints(ship));

        universe.release(LEFT);
        assert_eq!(vec![target, SECOND], universe.handles());
        universe.app.update();
        assert_eq!(vec![target, SECOND], universe.waypoints(ship));
        assert_eq!(vec![target, SECOND], universe.handles());
        let handles = universe.app.world().resource::<WaypointHandles>();
        assert!(handles.changed_route(ship).is_none());
    }

    #[rstest]
    #[case::no_way_to_get_there(|x: &mut Universe| x.point_at(ISOLATED_SECTOR, Vec2::ZERO))]
    #[case::outside_of_all_sectors(|x: &mut Universe| x.point_at(NOWHERE, Vec2::ZERO))]
    #[case::outside_of_the_game(|x: &mut Universe| {
        x.app.insert_resource(MouseCursor::default());
    })]
    #[case::window(|x: &mut Universe| {
        x.set_state(MouseCursorOverUiState::OverUI);
        x.point_at(LEFT_SECTOR, Vec2::ZERO);
    })]
    fn waypoints_stay_at_the_last_valid_position(#[case] go_somewhere_else: fn(&mut Universe)) {
        // Either nothing happens at all, or it was somewhere else in the meantime
        for last_position in [None, Some(Vec2::new(-200.0, 100.0))] {
            let mut universe = Universe::with_waypoints([FIRST]);
            let ship = universe.ships[0];
            universe.point_at(LEFT_SECTOR, FIRST);
            universe.press(LEFT);
            if let Some(position) = last_position {
                universe.point_at(LEFT_SECTOR, position);
            }

            go_somewhere_else(&mut universe);
            let expected = vec![last_position.unwrap_or(FIRST)];
            assert_eq!(expected, universe.handles());
            universe.release(LEFT);
            universe.app.update();
            assert_eq!(expected, universe.waypoints(ship));
            assert_eq!(expected, universe.handles());
        }
    }

    /// Hands are never perfectly still. This shouldn't interrupt whatever the ship is doing.
    #[test]
    fn clicking_on_a_waypoint_does_not_change_anything() {
        let mut universe = Universe::with_waypoints([FIRST]);
        universe.point_at(LEFT_SECTOR, FIRST + NEARBY);
        universe.press(LEFT);
        universe.point_at(LEFT_SECTOR, FIRST + NEARBY + Vec2::ONE);
        universe.release(LEFT);
        assert!(universe.commands().is_empty());
        assert_eq!(vec![FIRST], universe.handles());
        assert!(universe.is_selected(universe.ships[0]));

        // It's a completely normal click everywhere else.
        universe.point_at(LEFT_SECTOR, FIRST + 4.0 * NEARBY);
        universe.click(LEFT);
        assert!(!universe.is_selected(universe.ships[0]));
        assert!(universe.handles().is_empty());
    }

    #[test]
    fn waypoints_are_removed_with_a_right_click() {
        let mut universe = Universe::with_waypoints([FIRST, SECOND]);
        let ship = universe.ships[0];
        universe.point_at(LEFT_SECTOR, FIRST + NEARBY);
        universe.press(RIGHT);
        assert_eq!(vec![FIRST, SECOND], universe.handles());
        universe.release(RIGHT);
        assert_eq!(vec![SECOND], universe.handles());
        universe.app.update();
        // It also doesn't tell the ships to fly there, like it would everywhere else on the map.
        assert_eq!(vec![SECOND], universe.waypoints(ship));
        assert!(universe.waypoints(universe.ships[1]).is_empty());

        // There's nothing left at this position, so now it does
        universe.click(RIGHT);
        assert_eq!(vec![SECOND, FIRST + NEARBY], universe.waypoints(ship));
    }

    #[test]
    fn waypoints_are_not_removed_if_the_mouse_is_somewhere_else_by_then() {
        let mut universe = Universe::with_waypoints([FIRST, SECOND]);
        for (from, to) in [(FIRST, SECOND), (FIRST, Vec2::ZERO)] {
            universe.point_at(LEFT_SECTOR, from);
            universe.press(RIGHT);
            universe.point_at(LEFT_SECTOR, to);
            universe.release(RIGHT);
            assert!(universe.commands().is_empty());
            assert_eq!(vec![FIRST, SECOND], universe.handles());
        }
    }

    #[test]
    fn a_right_click_whilst_dragging_puts_the_waypoint_back() {
        let mut universe = Universe::with_waypoints([FIRST]);
        universe.point_at(LEFT_SECTOR, FIRST);
        universe.press(LEFT);
        universe.point_at(LEFT_SECTOR, SECOND);
        assert_eq!(vec![SECOND], universe.handles());

        universe.press(RIGHT);
        assert_eq!(vec![FIRST], universe.handles());
        universe.release(RIGHT);
        universe.release(LEFT);
        assert!(universe.commands().is_empty());
        assert_eq!(vec![FIRST], universe.handles());
    }

    #[test]
    fn only_move_orders_of_our_selected_ships_have_a_handle() {
        let mut universe = Universe::new();
        let station = find_by_name(&mut universe.app, "Station");
        let target = TypedEntity::Station(station.into());
        let ship = universe.ships[0];
        enqueue(&mut universe.app, ship, [DockAtEntity { target }.into()]);
        universe.add_waypoint(universe.other_ship, FIRST);
        universe.app.update();
        assert!(universe.handles().is_empty());

        universe.add_waypoint(ship, SECOND);
        universe.app.update();
        assert_eq!(vec![SECOND], universe.handles());

        let mut ship = universe.app.world_mut().entity_mut(ship);
        ship.remove::<EntityIsSelected>();
        universe.app.update();
        assert!(universe.handles().is_empty());
    }

    #[test]
    fn ships_with_the_same_target_share_a_handle() {
        let mut universe = Universe::with_waypoints([FIRST, SECOND]);
        let [ship, other_ship] = universe.ships;
        universe.add_waypoint(other_ship, SECOND);
        universe.point_at(LEFT_SECTOR, SECOND);
        assert_eq!(2, universe.handles().len());

        universe.press(LEFT);
        universe.point_at(LEFT_SECTOR, Vec2::ZERO);
        universe.release(LEFT);
        universe.app.update();
        assert_eq!(vec![FIRST, Vec2::ZERO], universe.waypoints(ship));
        assert_eq!(vec![Vec2::ZERO], universe.waypoints(other_ship));

        universe.click(RIGHT);
        assert_eq!(vec![FIRST], universe.waypoints(ship));
        assert!(universe.waypoints(other_ship).is_empty());
    }

    /// There are no ticks until the game continues, but it should still look as if something has happened.
    #[test]
    fn waypoints_can_be_changed_multiple_times_whilst_the_game_is_paused() {
        let mut universe = Universe::with_waypoints([FIRST, SECOND]);
        let ship = universe.ships[0];
        let set_paused = |universe: &mut Universe, is_paused| {
            let world = universe.app.world_mut();
            world.write_message(IssuedPlayerCommand {
                faction: world.resource::<LocalPlayerFaction>().faction_id,
                command: PlayerCommand::SetPaused(is_paused),
            });
            run_ticks(&mut universe.app, 3);
        };
        set_paused(&mut universe, true);

        let mut position = FIRST;
        for next_position in [Vec2::new(100.0, 0.0), Vec2::new(100.0, 100.0)] {
            universe.point_at(LEFT_SECTOR, position);
            universe.press(LEFT);
            universe.point_at(LEFT_SECTOR, next_position);
            universe.release(LEFT);
            run_ticks(&mut universe.app, 5);
            position = next_position;
            assert_eq!(vec![position, SECOND], universe.handles());
        }
        universe.point_at(LEFT_SECTOR, SECOND);
        universe.click(RIGHT);
        run_ticks(&mut universe.app, 5);
        assert_eq!(vec![position], universe.handles());
        assert_eq!(vec![FIRST, SECOND], universe.waypoints(ship));

        set_paused(&mut universe, false);
        assert_eq!(vec![position], universe.waypoints(ship));
        assert_eq!(vec![position], universe.handles());
    }

    #[test]
    fn waypoints_can_be_reached_whilst_dragging_them() {
        let mut universe = Universe::with_waypoints([FIRST, SECOND]);
        let ship = universe.ships[0];
        universe.point_at(LEFT_SECTOR, FIRST);
        universe.press(LEFT);
        universe.point_at(LEFT_SECTOR, Vec2::ZERO);
        let mut queue = universe.app.world_mut().get_mut::<TaskQueue>(ship).unwrap();
        queue.queue.pop_front();
        universe.app.update();

        assert_eq!(vec![SECOND], universe.handles());
        universe.release(LEFT);
        assert!(universe.commands().is_empty());
    }

    #[test]
    fn handles_are_not_in_the_way_whilst_placing_stations() {
        let mut universe = Universe::with_waypoints([FIRST]);
        universe.set_state(ConstructionMode::On);
        assert!(universe.handles().is_empty());
        universe.set_state(ConstructionMode::Off);
        assert_eq!(vec![FIRST], universe.handles());
    }

    #[test]
    fn handles_can_not_be_grabbed_through_windows() {
        let mut universe = Universe::with_waypoints([FIRST]);
        universe.point_at(LEFT_SECTOR, FIRST);
        universe.set_state(MouseCursorOverUiState::OverUI);
        universe.press(LEFT);
        universe.set_state(MouseCursorOverUiState::NotOverUI);
        universe.point_at(LEFT_SECTOR, SECOND);
        assert_eq!(vec![FIRST], universe.handles());
    }

    /// They'd be way too small otherwise.
    #[test]
    fn handles_have_the_same_size_on_every_zoom_level() {
        let mut universe = Universe::with_waypoints([FIRST]);
        universe.point_at(LEFT_SECTOR, FIRST + 10.0 * NEARBY);
        let handles = universe.app.world().resource::<WaypointHandles>();
        assert_eq!(1.0, handles.pixel_size());
        assert!(!handles.handles[0].is_active);

        let camera = single::<MainCamera>(&mut universe.app);
        let mut camera = universe.app.world_mut().entity_mut(camera);
        let mut projection = camera.get_mut::<Projection>().unwrap();
        let Projection::Orthographic(projection) = projection.as_mut() else {
            panic!("Unexpected projection");
        };
        projection.scale = 10.0;
        // The camera would go back to where it was
        universe
            .app
            .world_mut()
            .run_system_once(update_waypoint_handles)
            .unwrap();
        let handles = universe.app.world().resource::<WaypointHandles>();
        assert_eq!(10.0, handles.pixel_size());
        assert!(handles.handles[0].is_active);
    }
}
