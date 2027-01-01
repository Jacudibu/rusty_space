use crate::caught_clicks::{CaughtClicks, ClickSystems};
use crate::entity_selection::selectables::Selectables;
use crate::{
    InSelectedFleet, MouseCursor, OpenedSelectionMenu, SelectedFleet, SelectedShips, SelectionMenu,
    WaypointHandles,
};
use bevy::app::{App, Plugin, Update};
use bevy::ecs::system::SystemParam;
use bevy::input::ButtonInput;
use bevy::platform::collections::HashSet;
use bevy::prelude::{
    Entity, IntoScheduleConfigs, MouseButton, OnExit, Query, Res, ResMut, Resource, State, Vec2,
    With, Without, in_state,
};
use common::components::{DespawningAsteroid, SelectableEntity};
use common::states::{ApplicationState, MouseCursorOverUiState};
use common::types::local_hex_position::LocalHexPosition;
use player_commands::Waypoint;

/// Decides when the [ContextMenu] is open. It's up to the UI to draw it.
pub struct ContextMenuPlugin;
impl Plugin for ContextMenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ContextMenu>();
        app.add_systems(OnExit(ApplicationState::InGame), close);
        app.add_systems(
            Update,
            (
                close_context_menu.in_set(ClickSystems::ContextMenu),
                open_context_menu.in_set(ClickSystems::Map),
            )
                .run_if(in_state(ApplicationState::InGame)),
        );
    }
}

/// A right click on the map or on something in the [SelectionMenu] opens this menu, so the player can choose what the selected ships or their fleet should do there.
#[derive(Resource, Default)]
pub struct ContextMenu {
    opened: Option<OpenedContextMenu>,
    id: u32,
}

impl ContextMenu {
    pub fn opened(&self) -> Option<&OpenedContextMenu> {
        self.opened.as_ref()
    }

    /// It's never the same menu twice, even if the player clicks on the same position again.
    pub fn id(&self) -> u32 {
        self.id
    }

    pub fn open(&mut self, menu: OpenedContextMenu) {
        self.id += 1;
        self.opened = Some(menu);
    }

    pub fn close(&mut self) {
        self.opened = None;
    }
}

/// Everything there is to know about the position the player has clicked on.
pub struct OpenedContextMenu {
    /// Where the player has clicked, in logical pixels. The menu stays there, no matter what happens on the map.
    pub screen_position: Vec2,
    /// None if that's outside of all sectors.
    pub position: Option<LocalHexPosition>,
    /// The thing below the mouse, or None if that's just empty space. Always exists as long as the menu is open.
    pub target: Option<Entity>,
    /// All waypoints that share the same handle. Empty if there is none.
    pub waypoints: HashSet<Waypoint>,
}

fn close(mut menu: ResMut<ContextMenu>) {
    menu.close();
}

/// Things which are about to vanish are still visible, but there's nothing left to do with them.
type IsTarget = (With<SelectableEntity>, Without<DespawningAsteroid>);

/// Everyone who's going to do whatever the player picks.
#[derive(SystemParam)]
pub(crate) struct Listeners<'w, 's> {
    ships: SelectedShips<'w, 's>,
    fleet: Res<'w, SelectedFleet>,
    ships_in_fleet: Query<'w, 's, (), With<InSelectedFleet>>,
    targets: Query<'w, 's, (), IsTarget>,
}

impl Listeners<'_, '_> {
    pub fn is_empty(&self) -> bool {
        self.ships.is_empty() && self.fleet.is_none()
    }

    /// Ships can follow each other, but not themselves. Whoever is a part of the fleet is most likely just in the way.
    pub fn may_target(&self, entity: Entity) -> bool {
        let mut others = self.ships.iter().filter(|(ship, ..)| *ship != entity);
        self.targets.contains(entity)
            && !self.ships_in_fleet.contains(entity)
            && (!self.fleet.is_none() || others.next().is_some())
    }

    fn contains(&self, entity: Entity) -> bool {
        self.ships_in_fleet.contains(entity) || self.ships.iter().any(|(ship, ..)| ship == entity)
    }
}

pub(crate) fn close_context_menu(
    buttons: Res<ButtonInput<MouseButton>>,
    mut caught_clicks: ResMut<CaughtClicks>,
    mut menu: ResMut<ContextMenu>,
    listeners: Listeners,
    waypoint_handles: Res<WaypointHandles>,
) {
    let Some(opened) = &mut menu.opened else {
        return;
    };
    opened.waypoints.retain(|x| waypoint_handles.contains(x));

    let is_click_outside = |button| buttons.just_pressed(button) && !caught_clicks.contains(button);
    let left_click = is_click_outside(MouseButton::Left);
    if left_click
        || is_click_outside(MouseButton::Right)
        || opened
            .target
            .is_some_and(|x| !listeners.targets.contains(x))
        || listeners.is_empty()
    {
        menu.close();
    }
    if left_click {
        // The player only wanted to get rid of the menu. The ships are still selected, in case they want to click somewhere else.
        caught_clicks.catch(MouseButton::Left);
    }
}

#[allow(clippy::too_many_arguments)]
fn open_context_menu(
    buttons: Res<ButtonInput<MouseButton>>,
    caught_clicks: Res<CaughtClicks>,
    mouse_cursor_over_ui: Res<State<MouseCursorOverUiState>>,
    cursor: Res<MouseCursor>,
    listeners: Listeners,
    selectables: Selectables,
    waypoint_handles: Res<WaypointHandles>,
    mut menu: ResMut<ContextMenu>,
    mut selection_menu: ResMut<SelectionMenu>,
) {
    if !buttons.just_released(MouseButton::Right)
        || caught_clicks.contains(MouseButton::Right)
        || mouse_cursor_over_ui.get() == &MouseCursorOverUiState::OverUI
    {
        return;
    }
    let (Some(screen_position), Some(world_position)) = (cursor.screen_space, cursor.world_space)
    else {
        return;
    };

    // Whoever listens is often in front of whatever the player wants to click on.
    // They might still want to follow each other, though.
    let (listening, others): (Vec<_>, Vec<_>) = selectables
        .below(world_position)
        .into_iter()
        .map(|(entity, _)| entity)
        .filter(|x| listeners.targets.contains(*x))
        .partition(|x| listeners.contains(*x));

    let position = cursor.local_hex_position();
    let waypoints = waypoint_handles
        .below(world_position)
        .cloned()
        .unwrap_or_default();
    if others.len() > 1 {
        // Only the player knows which one of them they want to click on
        selection_menu.open(OpenedSelectionMenu {
            screen_position,
            position,
            entities: others,
            waypoints,
        });
        return;
    }
    if listeners.is_empty() {
        return;
    }
    let target = others
        .into_iter()
        .chain(listening)
        .find(|x| listeners.may_target(*x));
    if target.is_none() && position.is_none() && waypoints.is_empty() {
        // That's outside of the map
        return;
    }

    menu.open(OpenedContextMenu {
        screen_position,
        position,
        target,
        waypoints,
    });
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::test_helpers::*;
    use bevy::prelude::EntityWorldMut;
    use common::components::task_queue::TaskQueue;
    use common::session_data::Fleets;
    use common::simulation_time::SimulationTimestamp;
    use rstest::rstest;

    const POSITION: Vec2 = Vec2::new(-300.0, 0.0);
    const OTHER_POSITION: Vec2 = Vec2::new(-300.0, -200.0);
    /// Nobody hits the exact center.
    const NEARBY: Vec2 = Vec2::new(5.0, -5.0);

    fn opened(universe: &Universe) -> Option<&OpenedContextMenu> {
        universe.app.world().resource::<ContextMenu>().opened()
    }

    fn id(universe: &Universe) -> u32 {
        universe.app.world().resource::<ContextMenu>().id()
    }

    fn right_click(universe: &mut Universe, position: Vec2) -> Option<&OpenedContextMenu> {
        universe.point_at(LEFT_SECTOR, position);
        universe.click(RIGHT);
        opened(universe)
    }

    #[test]
    fn right_clicks_open_the_menu() {
        let mut universe = Universe::new();
        universe.point_at(LEFT_SECTOR, POSITION);
        universe.press(RIGHT);
        assert!(opened(&universe).is_none());
        universe.release(RIGHT);

        let menu = opened(&universe).unwrap();
        let expected = LocalHexPosition::new(LEFT_SECTOR, POSITION);
        assert_eq!(Some(&expected), menu.position.as_ref());
        assert_eq!(None, menu.target);
        assert!(menu.waypoints.is_empty());

        // The menu doesn't follow the mouse
        universe.point_at(LEFT_SECTOR, OTHER_POSITION);
        let menu = opened(&universe).unwrap();
        assert_eq!(POSITION, menu.screen_position);
        assert_eq!(Some(expected), menu.position);
        // It's up to the player what happens next
        assert!(universe.commands().is_empty());
    }

    #[test]
    fn the_next_right_click_opens_another_menu() {
        let mut universe = Universe::new();
        right_click(&mut universe, POSITION);
        let id = id(&universe);
        universe.point_at(LEFT_SECTOR, OTHER_POSITION);
        universe.press(RIGHT);
        assert!(opened(&universe).is_none());
        universe.release(RIGHT);
        assert_ne!(id, self::id(&universe));
        let menu = opened(&universe).unwrap();
        assert_eq!(OTHER_POSITION, menu.screen_position);
    }

    #[test]
    fn a_left_click_only_closes_the_menu() {
        let mut universe = Universe::with_waypoints([POSITION]);
        let ship = universe.ships[0];
        assert!(right_click(&mut universe, OTHER_POSITION).is_some());

        // Neither moves the waypoint nor deselects the ship
        universe.point_at(LEFT_SECTOR, POSITION);
        universe.press(LEFT);
        assert!(opened(&universe).is_none());
        universe.point_at(LEFT_SECTOR, OTHER_POSITION);
        assert_eq!(vec![POSITION], universe.handles());
        universe.release(LEFT);
        assert!(universe.commands().is_empty());
        assert!(universe.is_selected(ship));

        universe.click(LEFT);
        assert!(!universe.is_selected(ship));
    }

    #[test]
    fn clicks_on_the_menu_do_not_close_it() {
        let mut universe = Universe::new();
        right_click(&mut universe, POSITION);
        let id = id(&universe);
        universe.set_state(MouseCursorOverUiState::OverUI);
        for button in [LEFT, RIGHT] {
            universe.click(button);
            assert!(opened(&universe).is_some());
            assert_eq!(id, self::id(&universe));
        }
    }

    #[rstest]
    #[case(MouseCursorOverUiState::OverUI, MouseCursorOverUiState::NotOverUI)]
    #[case(MouseCursorOverUiState::NotOverUI, MouseCursorOverUiState::OverUI)]
    fn the_menu_does_not_open_through_windows(
        #[case] whilst_pressing: MouseCursorOverUiState,
        #[case] whilst_releasing: MouseCursorOverUiState,
    ) {
        let mut universe = Universe::new();
        universe.point_at(LEFT_SECTOR, POSITION);
        universe.set_state(whilst_pressing);
        universe.press(RIGHT);
        universe.set_state(whilst_releasing);
        universe.release(RIGHT);
        assert!(opened(&universe).is_none());
    }

    #[test]
    fn the_menu_does_not_open_outside_of_the_map() {
        let mut universe = Universe::new();
        universe.point_at(NOWHERE, Vec2::ZERO);
        universe.click(RIGHT);
        assert!(opened(&universe).is_none());

        universe.app.insert_resource(MouseCursor::default());
        universe.click(RIGHT);
        assert!(opened(&universe).is_none());
    }

    /// Only one of the three selected ships belongs to somebody else.
    #[test]
    fn somebody_needs_to_listen() {
        let mut universe = Universe::new();
        let [first, second] = universe.ships;
        right_click(&mut universe, POSITION);
        universe.deselect(first);
        universe.app.update();
        assert!(opened(&universe).is_some());
        universe.deselect(second);
        universe.app.update();
        assert!(opened(&universe).is_none());

        assert!(universe.is_selected(universe.other_ship));
        universe.press(RIGHT);
        universe.release(RIGHT);
        assert!(opened(&universe).is_none());
    }

    /// Whoever is a part of the fleet is most likely just in the way.
    #[test]
    fn fleets_listen_as_well() {
        let mut universe = Universe::new();
        let [ship, other_ship] = universe.ships;
        let fleet = universe.create_fleet([ship]);
        universe.show(ship, POSITION, 10.0);
        universe.show(other_ship, OTHER_POSITION, 10.0);
        universe.select_fleet(fleet);
        assert!(![ship, other_ship].iter().any(|x| universe.is_selected(*x)));

        let menu = right_click(&mut universe, POSITION).unwrap();
        assert_eq!(None, menu.target);
        let menu = right_click(&mut universe, OTHER_POSITION).unwrap();
        assert_eq!(Some(other_ship), menu.target);

        let mut fleets = universe.app.world_mut().resource_mut::<Fleets>();
        fleets.disband(fleet);
        run_ticks(&mut universe.app, 2);
        assert!(opened(&universe).is_none());
    }

    #[test]
    fn the_target_is_below_the_mouse() {
        let mut universe = Universe::new();
        let station = find_by_name(&mut universe.app, "Station");
        let other_ship = universe.other_ship;
        universe.show(station, POSITION, 5.0);
        let menu = right_click(&mut universe, POSITION + NEARBY).unwrap();
        assert_eq!(Some(station), menu.target);

        // It's up to the player which one of them they want
        universe.show(other_ship, POSITION, 10.0);
        assert!(right_click(&mut universe, POSITION + NEARBY).is_none());
        let menu = right_click(&mut universe, OTHER_POSITION).unwrap();
        assert_eq!(None, menu.target);
    }

    #[test]
    fn selected_ships_are_only_a_target_for_each_other() {
        let mut universe = Universe::new();
        let [ship, other_ship] = universe.ships;
        universe.show(ship, POSITION, 10.0);
        let menu = right_click(&mut universe, POSITION).unwrap();
        assert_eq!(Some(ship), menu.target);

        universe.deselect(other_ship);
        let menu = right_click(&mut universe, POSITION).unwrap();
        assert_eq!(None, menu.target);
        assert!(menu.position.is_some());

        // Ships are easily in front of the station they're supposed to go to
        universe.select(other_ship);
        let station = find_by_name(&mut universe.app, "Station");
        universe.show(station, POSITION, 5.0);
        let menu = right_click(&mut universe, POSITION).unwrap();
        assert_eq!(Some(station), menu.target);
    }

    #[rstest]
    #[case::gone(|x: EntityWorldMut| x.despawn())]
    #[case::about_to_be_gone(|mut x: EntityWorldMut| {
        x.insert(DespawningAsteroid { despawn_at: SimulationTimestamp::MAX });
    })]
    fn the_menu_closes_together_with_its_target(#[case] remove: fn(EntityWorldMut)) {
        let mut universe = Universe::new();
        let target = universe.other_ship;
        universe.show(target, POSITION, 0.0);
        let menu = right_click(&mut universe, POSITION).unwrap();
        assert_eq!(Some(target), menu.target);

        remove(universe.app.world_mut().entity_mut(target));
        universe.app.update();
        assert!(opened(&universe).is_none());
        let menu = right_click(&mut universe, POSITION).unwrap();
        assert_eq!(None, menu.target);
    }

    #[test]
    fn waypoints_are_part_of_the_menu() {
        let mut universe = Universe::with_waypoints([POSITION, OTHER_POSITION]);
        let [ship, other_ship] = universe.ships;
        universe.add_waypoint(other_ship, POSITION);
        universe.app.update();
        let menu = right_click(&mut universe, OTHER_POSITION + NEARBY).unwrap();
        assert_eq!(1, menu.waypoints.len());
        assert!(menu.position.is_some());
        let menu = right_click(&mut universe, POSITION + NEARBY).unwrap();
        assert_eq!(2, menu.waypoints.len());

        // One of the ships has reached it already.
        let mut queue = universe.app.world_mut().get_mut::<TaskQueue>(ship).unwrap();
        queue.queue.pop_front();
        run_ticks(&mut universe.app, 2);
        let menu = opened(&universe).unwrap();
        let ships = menu.waypoints.iter().map(|x| x.ship).collect::<Vec<_>>();
        assert_eq!(vec![universe.id_of(other_ship)], ships);
    }

    #[test]
    fn the_menu_closes_together_with_the_game() {
        let mut universe = Universe::new();
        assert!(right_click(&mut universe, POSITION).is_some());
        universe
            .app
            .world_mut()
            .run_schedule(OnExit(ApplicationState::InGame));
        assert!(opened(&universe).is_none());
    }
}
