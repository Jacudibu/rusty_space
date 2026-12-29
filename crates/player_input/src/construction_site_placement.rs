use crate::MouseCursor;
use crate::caught_clicks::{CaughtClicks, ClickSystems};
use crate::planned_station::PlannedStation;
use bevy::app::{App, Plugin};
use bevy::input::ButtonInput;
use bevy::prelude::{
    AppExtStates, Commands, IntoScheduleConfigs, KeyCode, MouseButton, NextState, OnEnter, OnExit,
    Query, Res, ResMut, Resource, State, States, SystemSet, Update, Vec2, in_state,
};
use common::components::{
    ConstantOrbit, LocalPlayerFaction, Sector, SectorWithCelestials, SelectableEntity,
};
use common::constants;
use common::states::ApplicationState;
use common::types::local_hex_position::LocalHexPosition;
use common::types::polar_coordinates::PolarCoordinates;
use common::types::sector_position::SectorPosition;
use game_data::ConstructableModules;
use player_commands::{
    ConstructionSitePositionError, ConstructionSitePositions, Obstacle, PlayerCommand,
    PlayerCommandWriter,
};

/// Lets the player place new construction sites.
pub struct ConstructionSitePlacementPlugin;
impl Plugin for ConstructionSitePlacementPlugin {
    fn build(&self, app: &mut App) {
        app.insert_state(ConstructionMode::Off);
        app.init_resource::<PlannedStation>();
        app.add_systems(OnEnter(ConstructionMode::On), insert_target);
        app.add_systems(OnExit(ConstructionMode::On), remove_target);
        app.add_systems(OnEnter(ApplicationState::Menu), stop_building);
        app.add_systems(
            Update,
            (
                toggle_construction_mode,
                (
                    update_target.in_set(ConstructionSiteTargetSystems),
                    place_construction_site_on_mouse_click
                        .after(update_target)
                        .in_set(ClickSystems::Map)
                        .run_if(is_anything_planned),
                )
                    .run_if(in_state(ConstructionMode::On)),
            )
                .run_if(in_state(ApplicationState::InGame)),
        );
    }
}

/// Updates the [ConstructionSiteTarget] during [Update]. Whoever displays it should run afterwards.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct ConstructionSiteTargetSystems;

/// States indicating whether we are currently in Construction Mode.
#[derive(States, Debug, Clone, PartialEq, Eq, Hash)]
pub enum ConstructionMode {
    Off,
    On,
}

/// Toggles the [ConstructionMode] between [ConstructionMode::On] and [ConstructionMode::Off] when pressing a button.
fn toggle_construction_mode(
    state: Res<State<ConstructionMode>>,
    mut next_state: ResMut<NextState<ConstructionMode>>,
    keys: Res<ButtonInput<KeyCode>>,
) {
    if !keys.just_pressed(KeyCode::KeyV) {
        return;
    }

    match state.get() {
        ConstructionMode::Off => {
            next_state.set(ConstructionMode::On);
        }
        ConstructionMode::On => {
            next_state.set(ConstructionMode::Off);
        }
    }
}

/// Whatever the player was up to, it doesn't make any sense in their next game.
fn stop_building(
    mut planned_station: ResMut<PlannedStation>,
    mut next_state: ResMut<NextState<ConstructionMode>>,
) {
    *planned_station = PlannedStation::default();
    next_state.set(ConstructionMode::Off);
}

/// Where the next construction site would be placed right now. Only exists while the [ConstructionMode] is on.
#[derive(Resource)]
pub struct ConstructionSiteTarget {
    /// The global position. None if the mouse isn't pointing at anything.
    pub world_pos: Option<Vec2>,
    /// None if this isn't within any sector.
    pub sector_pos: Option<LocalHexPosition>,
    /// The distance to the center of the sector. None if there's nothing to orbit around.
    pub orbit_radius: Option<f32>,
    validity: Result<(), ConstructionSitePositionError>,
}

impl Default for ConstructionSiteTarget {
    fn default() -> Self {
        Self {
            world_pos: None,
            sector_pos: None,
            orbit_radius: None,
            validity: Err(ConstructionSitePositionError::NotWithinSector),
        }
    }
}

impl ConstructionSiteTarget {
    /// Whether it's possible to build something here.
    pub fn is_valid(&self) -> bool {
        self.validity.is_ok()
    }

    /// Tells the player why it isn't possible to build something here.
    pub fn problem(&self) -> Option<&ConstructionSitePositionError> {
        self.validity.as_ref().err()
    }

    /// Everything that's too close to this.
    pub fn conflicts(&self) -> &[Obstacle] {
        match &self.validity {
            Err(ConstructionSitePositionError::TooCloseTo(conflicts)) => conflicts,
            _ => &[],
        }
    }
}

fn insert_target(mut commands: Commands) {
    commands.init_resource::<ConstructionSiteTarget>();
}

fn remove_target(mut commands: Commands) {
    commands.remove_resource::<ConstructionSiteTarget>();
}

fn is_anything_planned(planned_station: Res<PlannedStation>) -> bool {
    !planned_station.is_empty()
}

/// Creates a new Construction Site when the player clicks the left mouse button.
fn place_construction_site_on_mouse_click(
    mouse: Res<ButtonInput<MouseButton>>,
    caught_clicks: Res<CaughtClicks>,
    target: Res<ConstructionSiteTarget>,
    planned_station: Res<PlannedStation>,
    modules: ConstructableModules,
    mut player_commands: PlayerCommandWriter,
) {
    if mouse.just_pressed(MouseButton::Left)
        && !caught_clicks.contains(MouseButton::Left)
        && target.is_valid()
        && let Some(position) = &target.sector_pos
    {
        player_commands.send(PlayerCommand::PlaceConstructionSite {
            position: position.clone(),
            name: planned_station.name().to_string(),
            icon: planned_station.icon.clone(),
            build_order: planned_station.build_order(&modules),
        });
    }
}

/// Updates the [ConstructionSiteTarget] resource before any of the systems depending on it are run.
#[allow(clippy::too_many_arguments)]
fn update_target(
    mut target: ResMut<ConstructionSiteTarget>,
    mouse_cursor: Res<MouseCursor>,
    all_sectors: Query<(&Sector, Option<&SectorWithCelestials>)>,
    orbiting_objects: Query<(&SectorPosition, &ConstantOrbit, &SelectableEntity)>,
    construction_site_positions: ConstructionSitePositions,
    planned_station: Res<PlannedStation>,
    modules: ConstructableModules,
    faction: Res<LocalPlayerFaction>,
) {
    *target = ConstructionSiteTarget {
        world_pos: mouse_cursor.world_space,
        ..Default::default()
    };

    let Some(sector_pos) = &mouse_cursor.sector_space else {
        return;
    };

    let sector_entity = sector_pos.sector_position.sector;
    let (sector, sector_with_celestials) = all_sectors
        .get(sector_entity.into())
        .expect("Sector Position within mouse sector pos should always be valid!");

    let local_target_pos = if sector_with_celestials.is_some() {
        let polar = calculate_snapped_polar_coordinates(
            orbiting_objects
                .iter()
                .filter(|(position, _, _)| position.sector == sector_entity)
                .map(|(_, orbit, kind)| (orbit.radius(), kind.radius())),
            sector_pos.sector_position.local_position,
        );
        target.orbit_radius = Some(polar.radial_distance);
        polar.to_cartesian()
    } else {
        sector_pos.sector_position.local_position
    };

    let position = LocalHexPosition::new(sector.coordinate, local_target_pos);
    target.world_pos = Some(sector.world_pos + local_target_pos);
    target.validity = construction_site_positions.validate(
        faction.faction_id,
        &position,
        planned_station.build_order(&modules),
    );
    target.sector_pos = Some(position);
}

/// Calculates the polar coordinates for our new station within a sector with orbit mechanics.
/// It needs to know the distance to the center and the radius of everything that's already orbiting in there.
fn calculate_snapped_polar_coordinates(
    orbits: impl Iterator<Item = (f32, f32)>,
    local_pos: Vec2,
) -> PolarCoordinates {
    let desired_polar_pos = PolarCoordinates::from_cartesian(&local_pos);

    let mut closest_position = None;
    let mut closest_distance = f32::MAX;
    for (orbit_distance, object_radius) in orbits {
        let min = orbit_distance - constants::MINIMUM_DISTANCE_BETWEEN_STATIONS;
        let max = orbit_distance + constants::MINIMUM_DISTANCE_BETWEEN_STATIONS;

        let snap = desired_polar_pos.radial_distance > min - object_radius
            && desired_polar_pos.radial_distance < max + object_radius;
        if snap {
            let distance_to_orbit = (orbit_distance - desired_polar_pos.radial_distance).abs();
            if distance_to_orbit < closest_distance {
                closest_distance = distance_to_orbit;
                closest_position = Some(PolarCoordinates {
                    angle: desired_polar_pos.angle,
                    radial_distance: orbit_distance,
                });
            }
        } else {
            continue;
        }
    }

    closest_position.unwrap_or(desired_polar_pos)
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::MouseSectorPosition;
    use crate::caught_clicks::CaughtClicksPlugin;
    use bevy::prelude::Messages;
    use common::components::LocalPlayerFaction;
    use common::states::MouseCursorOverUiState;
    use common::types::persistent_entity_id::PersistentFactionId;
    use game_data::{
        ConstructableModuleId, DOCKING_MODULE_T0_ID, SILICA_PRODUCTION_MODULE_T0_ID,
        SOLAR_PANELS_MODULE_T0_ID, STORAGE_MODULE_T0_ID,
    };
    use hexx::Hex;
    use persistence::data::CelestialKindSaveData;
    use player_commands::{CommandQueuePlugin, IssuedPlayerCommand};
    use rstest::rstest;
    use test_utils::helpers::*;
    use test_utils::test_app::TestApp;
    use universe_builder::celestial_builder::SectorCelestialBuilder;
    use universe_builder::sector_builder::SectorAsteroidBuilder;

    /// There's a star in its center, and a planet on both of the [ORBITS].
    const STAR_SECTOR: Hex = RIGHT_SECTOR;
    const ORBITS: [f32; 2] = [150.0, 300.0];
    /// Whatever is going on in here shouldn't have an effect on anything else.
    const OTHER_STAR_SECTOR: Hex = Hex::new(0, 1);
    const NEUTRAL_SECTOR: Hex = Hex::new(-1, 0);
    const ASTEROID_SECTOR: Hex = Hex::new(-1, 1);
    const NEUTRAL_ASTEROID_SECTOR: Hex = Hex::new(-2, 1);

    /// There's a station in the center of [LEFT_SECTOR], and the player is about to place another one.
    fn create_app() -> App {
        let faction_id = PersistentFactionId::next();
        let mut app = TestApp::default().with_setup(move |app| {
            app.add_plugins((CaughtClicksPlugin, ConstructionSitePlacementPlugin));
            app.add_plugins(CommandQueuePlugin);
            app.insert_resource(LocalPlayerFaction { faction_id });
            app.init_resource::<ButtonInput<MouseButton>>();
            app.init_resource::<ButtonInput<KeyCode>>();
            app.init_resource::<MouseCursor>();
            app.insert_state(MouseCursorOverUiState::NotOverUI);
        });
        app.sectors
            .add(LEFT_SECTOR)
            .with_owner(faction_id)
            .with_generator_at(Vec2::new(0.0, -300.0));
        app.sectors.add(NEUTRAL_SECTOR);
        app.sectors
            .add(ASTEROID_SECTOR)
            .with_owner(faction_id)
            .with_asteroids(SectorAsteroidBuilder::new());
        app.sectors
            .add(NEUTRAL_ASTEROID_SECTOR)
            .with_asteroids(SectorAsteroidBuilder::new());
        app.stations.add(left(0.0, 0.0), "Station", faction_id);

        for (coordinates, orbits) in [(STAR_SECTOR, &ORBITS[..]), (OTHER_STAR_SECTOR, &[60.0])] {
            let sector = app.sectors.add(coordinates);
            sector.with_owner(faction_id);
            sector.with_celestial(SectorCelestialBuilder::new(
                CelestialKindSaveData::Star,
                Vec2::ZERO,
            ));
            for radius in orbits {
                sector.with_celestial(SectorCelestialBuilder::new(
                    CelestialKindSaveData::Terrestrial,
                    Vec2::new(-radius, 0.0),
                ));
            }
        }

        let mut app = app.build();
        press_v(&mut app);
        app
    }

    fn press_v(app: &mut App) {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.press(KeyCode::KeyV);
        app.update();
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.reset_all();
        app.update();
    }

    fn point_at(app: &mut App, coordinates: Hex, local_position: Vec2) {
        let sector = find_sector(app, coordinates);
        let world_pos = get::<Sector>(app, sector).world_pos + local_position;
        app.insert_resource(MouseCursor {
            world_space: Some(world_pos),
            sector_space: Some(MouseSectorPosition {
                coordinates,
                sector_position: SectorPosition::new(sector.into(), local_position),
            }),
            ..Default::default()
        });
    }

    /// Returns everything the player wants to do because of that.
    fn click(app: &mut App) -> Vec<PlayerCommand> {
        let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
        mouse.press(MouseButton::Left);
        app.update();
        let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
        mouse.reset_all();

        app.world_mut()
            .resource_mut::<Messages<IssuedPlayerCommand>>()
            .drain()
            .map(|x| x.command)
            .collect()
    }

    fn target(app: &App) -> &ConstructionSiteTarget {
        app.world().resource()
    }

    #[test]
    fn clicking_places_the_planned_station() {
        let mut app = create_app();
        point_at(&mut app, LEFT_SECTOR, Vec2::new(200.0, 50.0));

        app.update();
        assert!(target(&app).is_valid());
        assert_eq!(None, target(&app).orbit_radius);

        let expected = PlayerCommand::PlaceConstructionSite {
            position: left(200.0, 50.0),
            name: "Fancy Station".into(),
            icon: Default::default(),
            build_order: vec![
                ConstructableModuleId::StorageModule(STORAGE_MODULE_T0_ID),
                ConstructableModuleId::DockingModule(DOCKING_MODULE_T0_ID),
                ConstructableModuleId::ProductionModule(SILICA_PRODUCTION_MODULE_T0_ID),
            ],
        };
        assert_eq!(vec![expected], click(&mut app));
    }

    #[test]
    fn nothing_is_placed_while_the_construction_mode_is_off() {
        let mut app = create_app();
        point_at(&mut app, LEFT_SECTOR, Vec2::new(200.0, 50.0));

        press_v(&mut app);
        assert!(
            app.world()
                .get_resource::<ConstructionSiteTarget>()
                .is_none()
        );
        assert!(click(&mut app).is_empty());

        press_v(&mut app);
        assert_eq!(1, click(&mut app).len());
    }

    #[test]
    fn nothing_is_placed_through_the_ui() {
        let mut app = create_app();
        point_at(&mut app, LEFT_SECTOR, Vec2::new(200.0, 50.0));
        app.insert_state(MouseCursorOverUiState::OverUI);
        assert!(click(&mut app).is_empty());
    }

    #[test]
    fn nothing_is_placed_without_any_modules() {
        let mut app = create_app();
        point_at(&mut app, LEFT_SECTOR, Vec2::new(200.0, 50.0));
        let mut planned_station = app.world_mut().resource_mut::<PlannedStation>();
        for amount in planned_station.modules.amounts.values_mut() {
            *amount = 0;
        }
        assert!(click(&mut app).is_empty());
    }

    #[test]
    fn nothing_is_placed_next_to_something_else() {
        let mut app = create_app();
        point_at(&mut app, LEFT_SECTOR, Vec2::new(50.0, 0.0));
        assert!(click(&mut app).is_empty());
        assert!(!target(&app).is_valid());
        let station = Obstacle {
            local_position: Vec2::ZERO,
            radius: 16.0,
        };
        assert_eq!([station], target(&app).conflicts());
        assert!(target(&app).problem().is_some());
    }

    #[test]
    fn nothing_is_placed_in_neutral_sectors() {
        let mut app = create_app();
        point_at(&mut app, NEUTRAL_SECTOR, Vec2::new(200.0, 50.0));
        assert!(click(&mut app).is_empty());
        assert_eq!(
            Some(&ConstructionSitePositionError::SectorIsNotOurs),
            target(&app).problem()
        );
        assert!(target(&app).conflicts().is_empty());
    }

    /// Players need to know that before they claim the sector.
    #[rstest]
    #[case::ours(ASTEROID_SECTOR)]
    #[case::neutral(NEUTRAL_ASTEROID_SECTOR)]
    fn nothing_is_placed_next_to_asteroids(#[case] sector: Hex) {
        let mut app = create_app();
        point_at(&mut app, sector, Vec2::new(200.0, 50.0));
        assert!(click(&mut app).is_empty());
        assert_eq!(
            Some(&ConstructionSitePositionError::Asteroids),
            target(&app).problem()
        );
    }

    #[test]
    fn some_modules_need_a_star() {
        let mut app = create_app();
        let solar_panels = ConstructableModuleId::ProductionModule(SOLAR_PANELS_MODULE_T0_ID);
        let mut planned_station = app.world_mut().resource_mut::<PlannedStation>();
        planned_station.modules.amounts.insert(solar_panels, 1);

        point_at(&mut app, LEFT_SECTOR, Vec2::new(200.0, 50.0));
        assert!(click(&mut app).is_empty());
        assert_eq!(
            Some(&ConstructionSitePositionError::NoStar),
            target(&app).problem()
        );

        point_at(&mut app, STAR_SECTOR, Vec2::new(0.0, 300.0));
        assert_eq!(1, click(&mut app).len());
        assert_eq!(None, target(&app).problem());
    }

    #[test]
    fn nothing_is_placed_outside_of_sectors() {
        let mut app = create_app();
        // The target shouldn't stay where it has been before
        point_at(&mut app, LEFT_SECTOR, Vec2::new(200.0, 50.0));
        app.update();

        let position = Vec2::new(10_000.0, 0.0);
        app.insert_resource(MouseCursor {
            world_space: Some(position),
            ..Default::default()
        });
        assert!(click(&mut app).is_empty());
        assert_eq!(Some(position), target(&app).world_pos);
        assert_eq!(None, target(&app).sector_pos);
        assert!(!target(&app).is_valid());
    }

    #[rstest]
    #[case::on_the_orbit(300.0, 300.0)]
    #[case::inside(190.0, 150.0)]
    #[case::outside(250.0, 300.0)]
    #[case::too_far_away(30.0, 30.0)]
    fn stations_share_the_orbit_of_whatever_is_close(#[case] distance: f32, #[case] expected: f32) {
        let mut app = create_app();
        let direction = Vec2::new(0.6, 0.8);
        point_at(&mut app, STAR_SECTOR, direction * distance);
        app.update();

        let target = target(&app);
        assert!((target.orbit_radius.unwrap() - expected).abs() < 0.01);

        let position = target.sector_pos.as_ref().unwrap();
        assert_eq!(STAR_SECTOR, position.sector);
        assert!(position.local_position.distance(direction * expected) < 0.1);

        let sector = find_sector(&mut app, STAR_SECTOR);
        let center = get::<Sector>(&app, sector).world_pos;
        let world_pos = self::target(&app).world_pos.unwrap();
        assert!(world_pos.distance(center + direction * expected) < 0.1);
    }
}
