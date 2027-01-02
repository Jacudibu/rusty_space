use crate::caught_clicks::{CaughtClicks, ClickSystems};
use crate::entity_selection::selectables::Selectables;
use crate::{ConstructionMode, MouseCursor, Selection};
use bevy::app::{App, Plugin, Update};
use bevy::ecs::system::SystemParam;
use bevy::input::ButtonInput;
use bevy::prelude::{
    Entity, IntoScheduleConfigs, MouseButton, NextState, OnEnter, OnExit, Query, Res, ResMut,
    Resource, State, in_state,
};
use common::components::{
    Generator, HasColony, InSector, LocalPlayerFaction, Owner, Sector, Station, StationExtensions,
};
use common::states::{ApplicationState, MouseCursorOverUiState};
use common::types::trade_assignment::{SuppliedBuilding, TradeJob};

/// Lets the player click on the building a ship should work for.
pub struct BuildingPickerPlugin;
impl Plugin for BuildingPickerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BuildingPicker>();
        app.add_systems(OnExit(ApplicationState::InGame), cancel);
        app.add_systems(OnEnter(ConstructionMode::On), cancel);
        app.add_systems(OnEnter(ConstructionMode::EvilGate), cancel);
        app.add_systems(
            Update,
            pick_building
                .in_set(ClickSystems::BuildingPicker)
                .run_if(in_state(ApplicationState::InGame)),
        );
    }
}

/// While this is active, the next click on the map picks a building instead of changing the selection.
/// It's up to the UI to start this, to tell the player about it, and to use whatever has been picked.
#[derive(Resource, Default)]
pub struct BuildingPicker {
    active: Option<ActivePicker>,
    picked: Option<(Entity, SuppliedBuilding)>,
}

/// What a ship is going to do for the building.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum BuildingJob {
    /// Takes wrecks there. Only possible for stations which are able to take them apart.
    Recycle,
    Trade(TradeJob),
}

impl From<TradeJob> for BuildingJob {
    fn from(job: TradeJob) -> Self {
        Self::Trade(job)
    }
}

struct ActivePicker {
    ship: Entity,
    job: BuildingJob,
    hovered: Option<SuppliedBuilding>,
}

impl BuildingPicker {
    /// Only buildings that have a use for this job can be picked.
    pub fn start(&mut self, ship: Entity, job: impl Into<BuildingJob>) {
        self.picked = None;
        self.active = Some(ActivePicker {
            ship,
            job: job.into(),
            hovered: None,
        });
    }

    pub fn cancel(&mut self) {
        *self = Self::default();
    }

    pub fn is_active(&self) -> bool {
        self.active.is_some()
    }

    pub fn is_active_for(&self, ship: Entity) -> bool {
        self.active.as_ref().is_some_and(|x| x.ship == ship)
    }

    /// What the ship is going to do for the building. None if this isn't active.
    pub fn job(&self) -> Option<BuildingJob> {
        self.active.as_ref().map(|x| x.job)
    }

    /// The building a click would pick right now.
    pub fn hovered(&self) -> Option<SuppliedBuilding> {
        self.active.as_ref()?.hovered
    }

    /// Returns what the player has picked for this ship, but only once.
    pub fn take_picked(&mut self, ship: Entity) -> Option<SuppliedBuilding> {
        let (_, building) = self.picked.take_if(|(x, _)| *x == ship)?;
        Some(building)
    }
}

/// Knows which building is meant if the player clicks on something.
#[derive(SystemParam)]
pub struct AssignableBuildings<'w, 's> {
    faction: Res<'w, LocalPlayerFaction>,
    stations: Query<'w, 's, (&'static Station, &'static Owner)>,
    extensions: Query<'w, 's, &'static StationExtensions>,
    colonies: Query<'w, 's, &'static HasColony>,
    generators: Query<'w, 's, (&'static InSector<Generator>, Option<&'static Owner>)>,
    sectors: Query<'w, 's, &'static Sector>,
}

impl AssignableBuildings<'_, '_> {
    /// Returns None if our ships can't be assigned to this. Dormant generators are fine, but nothing that belongs to someone else.
    pub fn get(&self, entity: Entity) -> Option<SuppliedBuilding> {
        if let Ok((sector, owner)) = self.generators.get(entity) {
            let sector = self.sectors.get(sector.sector().into()).ok()?;
            let is_allowed = owner.is_none_or(|x| self.faction.owns(x));
            return is_allowed.then_some(SuppliedBuilding::Generator(sector.coordinate));
        }
        // Colonies are on top of their planet, so that's what players click on
        let colony = self.colonies.get(entity).map(|x| x.colony().into());
        let (station, owner) = self.stations.get(colony.unwrap_or(entity)).ok()?;
        let is_ours = self.faction.owns(owner);
        is_ours.then_some(SuppliedBuilding::Station(station.id))
    }

    /// Returns None if this isn't the right building for the job.
    fn for_job(&self, entity: Entity, job: BuildingJob) -> Option<SuppliedBuilding> {
        let building = self.get(entity)?;
        let is_useful = match job {
            BuildingJob::Trade(job) => job.assign_to(building).is_some(),
            BuildingJob::Recycle => {
                let extensions = self.extensions.get(entity);
                extensions.is_ok_and(|x| !x.recycling_modules.is_empty())
            }
        };
        is_useful.then_some(building)
    }
}

fn cancel(mut picker: ResMut<BuildingPicker>) {
    picker.cancel();
}

#[allow(clippy::too_many_arguments)]
fn pick_building(
    mut picker: ResMut<BuildingPicker>,
    buttons: Res<ButtonInput<MouseButton>>,
    mut caught_clicks: ResMut<CaughtClicks>,
    mouse_cursor_over_ui: Res<State<MouseCursorOverUiState>>,
    cursor: Res<MouseCursor>,
    selection: Selection,
    selectables: Selectables,
    buildings: AssignableBuildings,
    construction_mode: Res<State<ConstructionMode>>,
    mut next_construction_mode: ResMut<NextState<ConstructionMode>>,
) {
    let picker = &mut *picker;
    let Some(active) = &mut picker.active else {
        return;
    };
    // The ship might be gone, or the player has selected something else in one of the lists
    if !selection.iter().eq([active.ship]) {
        picker.cancel();
        return;
    }
    // Whatever the player has started last is what they want to do
    if construction_mode.is_active() {
        next_construction_mode.set(ConstructionMode::Off);
    }

    let is_over_ui = mouse_cursor_over_ui.get() == &MouseCursorOverUiState::OverUI;
    let below = match cursor.world_space.filter(|_| !is_over_ui) {
        Some(position) => selectables.below(position),
        None => Vec::new(),
    };
    // Ships are often in front of the building, and nobody is able to pick those
    active.hovered = below
        .iter()
        .find_map(|(entity, _)| buildings.for_job(*entity, active.job));

    let is_click = |button| buttons.just_pressed(button) && !caught_clicks.contains(button);
    let left_click = is_click(MouseButton::Left);
    let right_click = is_click(MouseButton::Right);
    if left_click {
        // The ship stays selected, no matter what's below the mouse
        caught_clicks.catch(MouseButton::Left);
        if let Some(building) = active.hovered {
            picker.picked = Some((active.ship, building));
            picker.active = None;
        } else if below.is_empty() {
            picker.cancel();
        }
    }
    if right_click {
        caught_clicks.catch(MouseButton::Right);
        picker.cancel();
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::ContextMenu;
    use crate::test_helpers::*;
    use bevy::prelude::Vec2;
    use common::types::entity_id_map::GeneratorIdMap;
    use game_data::RECYCLING_MODULE_T1_ID;
    use hexx::Hex;
    use rstest::rstest;

    const STATION: Vec2 = Vec2::new(-300.0, 0.0);
    const OTHER_STATION: Vec2 = Vec2::new(-300.0, -200.0);
    const GENERATOR: Vec2 = Vec2::new(-300.0, 200.0);
    const VOID: Vec2 = Vec2::new(300.0, 0.0);

    /// Only our first ship is selected, and it's in front of our station.
    fn create_universe(job: impl Into<BuildingJob>) -> (Universe, Entity, SuppliedBuilding) {
        let mut universe = Universe::new();
        let [ship, other_ship] = universe.ships;
        universe.deselect(other_ship);
        universe.deselect(universe.other_ship);
        let station = find_by_name(&mut universe.app, "Station");
        let id = get::<Station>(&universe.app, station).id;
        let foreign_station = find_by_name(&mut universe.app, "Other Station");
        let generator = generator_of(&universe.app, LEFT_SECTOR);
        universe.show(station, STATION, 5.0);
        universe.show(ship, STATION, 10.0);
        universe.show(foreign_station, OTHER_STATION, 5.0);
        universe.show(generator, GENERATOR, 5.0);
        picker(&mut universe).start(ship, job);
        universe.app.update();
        (universe, ship, SuppliedBuilding::Station(id))
    }

    fn generator_of(app: &App, sector: Hex) -> Entity {
        let generators = app.world().resource::<GeneratorIdMap>();
        (*generators.get_entity(&sector).unwrap()).into()
    }

    fn picker(universe: &mut Universe) -> bevy::prelude::Mut<'_, BuildingPicker> {
        universe.app.world_mut().resource_mut::<BuildingPicker>()
    }

    fn click_at(universe: &mut Universe, position: Vec2) {
        universe.point_at(LEFT_SECTOR, position);
        universe.click(LEFT);
    }

    #[test]
    fn the_next_click_picks_a_station() {
        let (mut universe, ship, station) = create_universe(TradeJob::Seller);
        universe.point_at(LEFT_SECTOR, STATION);
        assert_eq!(Some(station), picker(&mut universe).hovered());
        universe.click(LEFT);
        assert!(universe.is_selected(ship));
        assert!(!picker(&mut universe).is_active());
        assert_eq!(Some(station), picker(&mut universe).take_picked(ship));
        assert_eq!(None, picker(&mut universe).take_picked(ship));

        // Everything is back to normal
        click_at(&mut universe, VOID);
        assert!(!universe.is_selected(ship));
    }

    #[test]
    fn clicks_on_something_else_do_not_pick_anything() {
        let (mut universe, ship, station) = create_universe(TradeJob::Seller);
        // Neither of these is able to sell anything for us
        for position in [OTHER_STATION, GENERATOR] {
            click_at(&mut universe, position);
            assert!(picker(&mut universe).is_active_for(ship));
            assert!(universe.is_selected(ship));
        }
        click_at(&mut universe, STATION);
        assert_eq!(Some(station), picker(&mut universe).take_picked(ship));
    }

    #[test]
    fn suppliers_may_pick_generators() {
        let (mut universe, ship, _) = create_universe(TradeJob::Supplier);
        click_at(&mut universe, GENERATOR);
        let expected = SuppliedBuilding::Generator(LEFT_SECTOR);
        assert_eq!(Some(expected), picker(&mut universe).take_picked(ship));
    }

    #[test]
    fn recyclers_need_a_station_with_a_recycling_module() {
        let (mut universe, ship, station) = create_universe(BuildingJob::Recycle);
        for position in [GENERATOR, OTHER_STATION, STATION] {
            click_at(&mut universe, position);
            assert!(picker(&mut universe).is_active_for(ship));
        }

        let entity = find_by_name(&mut universe.app, "Station");
        let mut entity = universe.app.world_mut().entity_mut(entity);
        let mut extensions = entity.get_mut::<StationExtensions>().unwrap();
        extensions.add_recycling_module(RECYCLING_MODULE_T1_ID);
        click_at(&mut universe, STATION);
        assert_eq!(Some(station), picker(&mut universe).take_picked(ship));
    }

    #[rstest]
    #[case::left(LEFT, VOID)]
    #[case::right(RIGHT, VOID)]
    #[case::right_on_a_station(RIGHT, STATION)]
    fn clicks_cancel_it_without_changing_the_selection(
        #[case] button: MouseButton,
        #[case] position: Vec2,
    ) {
        let (mut universe, ship, _) = create_universe(TradeJob::Seller);
        universe.point_at(LEFT_SECTOR, position);
        universe.click(button);
        assert!(!picker(&mut universe).is_active());
        assert_eq!(None, picker(&mut universe).take_picked(ship));
        assert!(universe.is_selected(ship));
        let menu = universe.app.world().resource::<ContextMenu>();
        assert!(menu.opened().is_none());
    }

    #[test]
    fn clicks_on_windows_are_not_meant_for_it() {
        let (mut universe, ship, _) = create_universe(TradeJob::Seller);
        universe.set_state(MouseCursorOverUiState::OverUI);
        for position in [VOID, STATION] {
            click_at(&mut universe, position);
            assert_eq!(None, picker(&mut universe).hovered());
            assert!(picker(&mut universe).is_active_for(ship));
        }
    }

    #[test]
    fn it_is_cancelled_if_something_else_gets_selected() {
        for is_replaced in [true, false] {
            let (mut universe, ship, _) = create_universe(TradeJob::Seller);
            if is_replaced {
                universe.deselect(ship);
            }
            universe.select(universe.ships[1]);
            universe.app.update();
            assert!(!picker(&mut universe).is_active());
        }
    }

    #[test]
    fn players_either_pick_or_build_something() {
        let (mut universe, ship, _) = create_universe(TradeJob::Seller);
        universe.set_state(ConstructionMode::On);
        assert!(!picker(&mut universe).is_active());

        picker(&mut universe).start(ship, TradeJob::Seller);
        universe.app.update();
        universe.app.update();
        assert!(picker(&mut universe).is_active());
        let mode = universe.app.world().resource::<State<ConstructionMode>>();
        assert_eq!(&ConstructionMode::Off, mode.get());
    }
}
