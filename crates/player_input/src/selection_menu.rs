use crate::caught_clicks::{CaughtClicks, ClickSystems};
use crate::context_menu::{Listeners, close_context_menu};
use crate::{ContextMenu, OpenedContextMenu};
use bevy::app::{App, Plugin, Update};
use bevy::input::ButtonInput;
use bevy::platform::collections::HashSet;
use bevy::prelude::{
    Entity, IntoScheduleConfigs, MouseButton, OnExit, Query, Res, ResMut, Resource, Vec2, With,
    Without, in_state,
};
use common::components::{DespawningAsteroid, SelectableEntity};
use common::states::ApplicationState;
use common::types::local_hex_position::LocalHexPosition;
use player_commands::Waypoint;

/// As soon as there's more than one thing below the mouse, nobody knows which of them the player wanted to click on.
const MINIMUM_ENTITIES: usize = 2;

/// Decides when the [SelectionMenu] is closed. Clicks on the map open it, and it's up to the UI to draw it.
pub struct SelectionMenuPlugin;
impl Plugin for SelectionMenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SelectionMenu>();
        app.add_systems(OnExit(ApplicationState::InGame), close);
        app.add_systems(
            Update,
            update_selection_menu
                .in_set(ClickSystems::ContextMenu)
                .after(close_context_menu)
                .run_if(in_state(ApplicationState::InGame)),
        );
    }
}

/// Lists everything that was below the mouse, so players are able to select whatever is hidden behind something else.
/// Left clicks have already selected one of them. Right clicks don't change the selection, and leave out everyone who'd listen to the order.
#[derive(Resource, Default)]
pub struct SelectionMenu {
    opened: Option<OpenedSelectionMenu>,
    /// What the player wants to give an order for, and where they have clicked.
    requested_target: Option<(Entity, Vec2)>,
    id: u32,
}

impl SelectionMenu {
    pub fn opened(&self) -> Option<&OpenedSelectionMenu> {
        self.opened.as_ref()
    }

    /// It's never the same menu twice, even if the player clicks on the same position again.
    pub fn id(&self) -> u32 {
        self.id
    }

    /// Does nothing if there isn't anything to choose from.
    pub fn open(&mut self, menu: OpenedSelectionMenu) {
        if menu.entities.len() < MINIMUM_ENTITIES {
            return;
        }
        self.id += 1;
        self.requested_target = None;
        self.opened = Some(menu);
    }

    /// Opens the [ContextMenu] for one of the entities, as if the player had right-clicked on it on the map.
    /// Nothing happens if nobody would listen.
    pub fn give_orders_for(&mut self, entity: Entity, screen_position: Vec2) {
        self.requested_target = Some((entity, screen_position));
    }

    pub fn close(&mut self) {
        self.opened = None;
        self.requested_target = None;
    }
}

pub struct OpenedSelectionMenu {
    /// Where the player has clicked, in logical pixels. The menu stays there, no matter what happens on the map.
    pub screen_position: Vec2,
    /// Everything that was below the mouse at that time and still exists. Most of it is probably somewhere else by now.
    pub entities: Vec<Entity>,
    /// Same as in [OpenedContextMenu].
    pub position: Option<LocalHexPosition>,
    /// Same as in [OpenedContextMenu].
    pub waypoints: HashSet<Waypoint>,
}

fn close(mut menu: ResMut<SelectionMenu>) {
    menu.close();
}

/// Things which are about to vanish are still visible, but there's no point in selecting them.
type IsSelectable = (With<SelectableEntity>, Without<DespawningAsteroid>);

fn update_selection_menu(
    buttons: Res<ButtonInput<MouseButton>>,
    caught_clicks: Res<CaughtClicks>,
    mut menu: ResMut<SelectionMenu>,
    selectables: Query<(), IsSelectable>,
    listeners: Listeners,
    mut context_menu: ResMut<ContextMenu>,
) {
    let requested_target = menu.requested_target.take();
    let Some(opened) = &mut menu.opened else {
        return;
    };
    opened.entities.retain(|x| selectables.contains(*x));
    if let Some((target, screen_position)) = requested_target
        && listeners.may_target(target)
    {
        context_menu.open(OpenedContextMenu {
            screen_position,
            position: opened.position.take(),
            target: Some(target),
            waypoints: std::mem::take(&mut opened.waypoints),
        });
        menu.close();
        return;
    }
    let is_empty = opened.entities.is_empty();

    // Nobody has asked for this menu, so these clicks still do whatever they'd do without it. That's also what makes double clicks possible.
    let is_click_outside = [MouseButton::Left, MouseButton::Right]
        .into_iter()
        .any(|x| buttons.just_pressed(x) && !caught_clicks.contains(x));
    if is_empty || is_click_outside {
        menu.close();
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::ConstructionMode;
    use crate::test_helpers::*;
    use bevy::prelude::EntityWorldMut;
    use common::simulation_time::SimulationTimestamp;
    use common::states::MouseCursorOverUiState;
    use rstest::rstest;

    const POSITION: Vec2 = Vec2::new(-300.0, 0.0);
    const OTHER_POSITION: Vec2 = Vec2::new(-300.0, -200.0);

    /// The first ship is in front of the station, the other one is somewhere else.
    fn create_universe() -> (Universe, Entity) {
        let mut universe = Universe::new();
        let station = find_by_name(&mut universe.app, "Station");
        let [ship, other_ship] = universe.ships;
        universe.show(station, POSITION, 5.0);
        universe.show(ship, POSITION, 10.0);
        universe.show(other_ship, OTHER_POSITION, 10.0);
        universe.point_at(LEFT_SECTOR, POSITION);
        (universe, station)
    }

    fn menu(universe: &Universe) -> &SelectionMenu {
        universe.app.world().resource()
    }

    fn context_menu(universe: &Universe) -> &ContextMenu {
        universe.app.world().resource()
    }

    fn give_orders_for(universe: &mut Universe, entity: Entity, position: Vec2) {
        let mut menu = universe.app.world_mut().resource_mut::<SelectionMenu>();
        menu.give_orders_for(entity, position);
        universe.app.update();
    }

    fn entities(universe: &Universe) -> Option<Vec<Entity>> {
        menu(universe).opened().map(|x| x.entities.clone())
    }

    #[test]
    fn a_click_on_several_things_opens_the_menu() {
        let (mut universe, station) = create_universe();
        let ship = universe.ships[0];
        universe.press(LEFT);
        assert_eq!(None, entities(&universe));
        // Ships don't wait until the player is done
        universe.show(ship, OTHER_POSITION, 10.0);
        universe.release(LEFT);
        assert_eq!(Some(vec![ship, station]), entities(&universe));
        assert!(!universe.is_selected(ship));
        assert!(universe.is_selected(station));
        assert_eq!(POSITION, menu(&universe).opened().unwrap().screen_position);
    }

    /// The player might want to send their ships to any of them.
    #[test]
    fn right_clicks_open_the_menu_as_well() {
        let (mut universe, station) = create_universe();
        let [ship, other_ship] = universe.ships;
        let their_ship = universe.other_ship;
        universe.show(their_ship, POSITION, 20.0);
        universe.click(RIGHT);
        // Selected ships are only in the way
        assert_eq!(Some(vec![their_ship, station]), entities(&universe));
        assert!(context_menu(&universe).opened().is_none());
        assert!([ship, other_ship].iter().all(|x| universe.is_selected(*x)));

        let position = Vec2::new(10.0, 20.0);
        give_orders_for(&mut universe, station, position);
        assert_eq!(None, entities(&universe));
        let opened = context_menu(&universe).opened().unwrap();
        assert_eq!(Some(station), opened.target);
        assert_eq!(position, opened.screen_position);
        let expected = LocalHexPosition::new(LEFT_SECTOR, POSITION);
        assert_eq!(Some(expected), opened.position);
    }

    #[test]
    fn right_clicks_only_need_a_menu_for_more_than_one_thing() {
        let (mut universe, station) = create_universe();
        universe.click(RIGHT);
        assert_eq!(None, entities(&universe));
        let opened = context_menu(&universe).opened().unwrap();
        assert_eq!(Some(station), opened.target);
    }

    #[test]
    fn nobody_gives_orders_without_listeners() {
        let (mut universe, station) = create_universe();
        let [ship, other_ship] = universe.ships;
        universe.deselect(ship);
        universe.deselect(other_ship);
        universe.click(RIGHT);
        assert_eq!(Some(vec![ship, station]), entities(&universe));
        give_orders_for(&mut universe, station, POSITION);
        assert!(entities(&universe).is_some());
        assert!(context_menu(&universe).opened().is_none());

        // Ships can't follow themselves
        universe.select(ship);
        give_orders_for(&mut universe, ship, POSITION);
        assert!(context_menu(&universe).opened().is_none());
        give_orders_for(&mut universe, station, POSITION);
        assert!(context_menu(&universe).opened().is_some());
    }

    #[test]
    fn waypoints_can_still_be_removed() {
        let mut universe = Universe::with_waypoints([POSITION]);
        let station = find_by_name(&mut universe.app, "Station");
        let their_ship = universe.other_ship;
        universe.show(station, POSITION, 5.0);
        universe.show(their_ship, POSITION, 10.0);
        universe.point_at(LEFT_SECTOR, POSITION);
        universe.click(RIGHT);
        give_orders_for(&mut universe, station, POSITION);
        let opened = context_menu(&universe).opened().unwrap();
        assert_eq!(1, opened.waypoints.len());
    }

    #[test]
    fn there_has_to_be_a_choice() {
        let (mut universe, _) = create_universe();
        let other_ship = universe.ships[1];
        for (position, is_selected) in [(OTHER_POSITION, true), (Vec2::new(300.0, 0.0), false)] {
            universe.point_at(LEFT_SECTOR, position);
            universe.click(LEFT);
            assert_eq!(None, entities(&universe));
            assert_eq!(is_selected, universe.is_selected(other_ship));
        }
    }

    #[test]
    fn selecting_an_area_does_not_open_the_menu() {
        let (mut universe, station) = create_universe();
        let [ship, other_ship] = universe.ships;
        universe.press(LEFT);
        universe.point_at(LEFT_SECTOR, OTHER_POSITION);
        universe.release(LEFT);
        assert_eq!(None, entities(&universe));
        assert!([ship, other_ship, station].map(|x| universe.is_selected(x)) == [true; 3]);
    }

    /// Hardly anyone is able to keep their hands completely still.
    #[test]
    fn a_tiny_movement_is_still_a_click() {
        let (mut universe, _) = create_universe();
        let ship = universe.ships[0];
        universe.press(LEFT);
        universe.point_at(LEFT_SECTOR, POSITION + Vec2::X * 2.0);
        universe.release(LEFT);
        assert!(entities(&universe).is_some());
        assert!(!universe.is_selected(ship));
    }

    #[rstest]
    #[case::left(LEFT)]
    #[case::right(RIGHT)]
    fn clicks_somewhere_else_close_the_menu(#[case] button: MouseButton) {
        let (mut universe, _) = create_universe();
        universe.click(LEFT);
        let id = menu(&universe).id();

        universe.set_state(MouseCursorOverUiState::OverUI);
        universe.click(button);
        assert!(entities(&universe).is_some());

        universe.set_state(MouseCursorOverUiState::NotOverUI);
        universe.point_at(LEFT_SECTOR, OTHER_POSITION);
        universe.click(button);
        assert_eq!(None, entities(&universe));
        // The click isn't lost
        assert_eq!(button == LEFT, universe.is_selected(universe.ships[1]));
        assert_eq!(id, menu(&universe).id());
    }

    #[test]
    fn placing_a_station_does_not_open_the_menu() {
        let (mut universe, _) = create_universe();
        universe.set_state(ConstructionMode::On);
        universe.click(LEFT);
        assert_eq!(None, entities(&universe));
    }

    #[rstest]
    #[case::gone(|x: EntityWorldMut| x.despawn())]
    #[case::about_to_be_gone(|mut x: EntityWorldMut| {
        x.insert(DespawningAsteroid { despawn_at: SimulationTimestamp::MAX });
    })]
    fn whatever_is_gone_cannot_be_selected(#[case] remove: fn(EntityWorldMut)) {
        let (mut universe, station) = create_universe();
        let ship = universe.ships[0];
        universe.click(LEFT);
        remove(universe.app.world_mut().entity_mut(ship));
        universe.app.update();
        assert_eq!(Some(vec![station]), entities(&universe));
        remove(universe.app.world_mut().entity_mut(station));
        universe.app.update();
        assert_eq!(None, entities(&universe));
    }

    #[test]
    fn the_menu_closes_together_with_the_game() {
        let (mut universe, _) = create_universe();
        universe.click(LEFT);
        assert!(entities(&universe).is_some());
        let world = universe.app.world_mut();
        world.run_schedule(OnExit(ApplicationState::InGame));
        assert_eq!(None, entities(&universe));
    }
}
