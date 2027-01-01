use crate::caught_clicks::{CaughtClicks, ClickSystems};
use bevy::app::{App, Plugin, Update};
use bevy::input::ButtonInput;
use bevy::prelude::{
    Entity, IntoScheduleConfigs, MouseButton, OnExit, Query, Res, ResMut, Resource, Vec2, With,
    Without, in_state,
};
use common::components::{DespawningAsteroid, SelectableEntity};
use common::states::ApplicationState;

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
                .run_if(in_state(ApplicationState::InGame)),
        );
    }
}

/// Lists everything that was below the mouse, so players are able to select whatever is hidden behind something else.
/// The click itself has already selected the one in front.
#[derive(Resource, Default)]
pub struct SelectionMenu {
    opened: Option<OpenedSelectionMenu>,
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
        self.opened = Some(menu);
    }

    pub fn close(&mut self) {
        self.opened = None;
    }
}

pub struct OpenedSelectionMenu {
    /// Where the player has clicked, in logical pixels. The menu stays there, no matter what happens on the map.
    pub screen_position: Vec2,
    /// Everything that was below the mouse at that time and still exists. Most of it is probably somewhere else by now.
    pub entities: Vec<Entity>,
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
) {
    let Some(opened) = &mut menu.opened else {
        return;
    };
    opened.entities.retain(|x| selectables.contains(*x));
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
        assert!(universe.is_selected(ship));
        assert!(!universe.is_selected(station));
        assert_eq!(POSITION, menu(&universe).opened().unwrap().screen_position);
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
        let (mut universe, station) = create_universe();
        universe.press(LEFT);
        universe.point_at(LEFT_SECTOR, POSITION + Vec2::X * 2.0);
        universe.release(LEFT);
        assert!(entities(&universe).is_some());
        assert!(!universe.is_selected(station));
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
