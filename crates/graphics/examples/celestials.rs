//! All kinds of planets and stars next to each other, to see what they look like without having to search for them:
//! `cargo run -p graphics --example celestials`
//!
//! The camera has the same controls as in the game. Space replaces everything with others of the same kind.

use bevy::DefaultPlugins;
use bevy::app::{App, AppExit, PluginGroup, Startup, Update};
use bevy::input::common_conditions::input_just_pressed;
use bevy::math::Vec2;
use bevy::prelude::{
    AppExtStates, Bundle, Color, Commands, Component, Entity, IntoScheduleConfigs, Justify,
    KeyCode, Query, Text2d, TextColor, TextFont, TextLayout, Transform, Visibility, Window,
    WindowPlugin, With,
};
use bevy::sprite::Anchor;
use common::components::celestials::{Celestial, Star};
use common::components::{
    InSector, NearbyStar, PlanetSurface, Sector, SelectableEntity, SimulationScale,
};
use common::states::{ApplicationState, MouseCursorOverUiState};
use common::types::celestial_mass::{CelestialMass, EarthMass, SolarMass};
use common::types::map_position::MapPosition;
use common::types::persistent_entity_id::PersistentCelestialId;
use common::types::sector_position::SectorPosition;
use common::types::sector_size::SectorSize;
use common::types::spectral_class::SpectralClass;
use graphics::CelestialPlugin;
use hexx::Hex;
use player_input::CameraPlugin;

const COLUMNS: usize = 7;
const COLUMN_WIDTH: f32 = 180.0;

/// Where something is, and where its description starts.
#[derive(Copy, Clone)]
struct Row {
    y: f32,
    description: f32,
}

const ROW_OF_STARS: Row = Row {
    y: 225.0,
    description: 175.0,
};
/// There are two of them, because solid planets are the most diverse ones.
const ROWS_OF_PLANETS: [Row; 2] = [
    Row {
        y: 75.0,
        description: 45.0,
    },
    Row {
        y: -60.0,
        description: -90.0,
    },
];
const ROW_OF_GAS_GIANTS: Row = Row {
    y: -200.0,
    description: -240.0,
};

/// Their mass, in solar masses.
const STARS: [f32; COLUMNS] = [0.2, 0.6, 1.0, 1.2, 1.7, 5.0, 20.0];

/// Their mass in earth masses, and the distance to a star that's just like our sun.
const PLANETS: [(f32, Option<f32>); COLUMNS] = [
    (1.0, Some(80.0)),
    (1.0, Some(130.0)),
    (1.0, Some(240.0)),
    (1.0, Some(400.0)),
    (0.01, Some(130.0)),
    (0.01, Some(240.0)),
    (0.01, Some(400.0)),
];
const GAS_GIANTS: [(f32, Option<f32>); COLUMNS] = [
    (300.0, Some(100.0)),
    (300.0, Some(100.0)),
    (300.0, Some(240.0)),
    (300.0, Some(240.0)),
    (300.0, Some(400.0)),
    (300.0, Some(400.0)),
    (300.0, None),
];

/// Everything that's replaced when pressing space.
#[derive(Component)]
struct Exhibit;

fn main() -> AppExit {
    let window = Window {
        title: "Planets and stars (press space for different ones)".into(),
        resolution: (1280, 720).into(),
        ..Default::default()
    };

    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(window),
            ..Default::default()
        }))
        .insert_state(ApplicationState::InGame)
        .insert_state(MouseCursorOverUiState::NotOverUI)
        .add_plugins((CameraPlugin, CelestialPlugin))
        .add_systems(Startup, spawn_exhibits)
        .add_systems(
            Update,
            (despawn_exhibits, spawn_exhibits)
                .chain()
                .run_if(input_just_pressed(KeyCode::Space)),
        )
        .run()
}

fn despawn_exhibits(mut commands: Commands, exhibits: Query<Entity, With<Exhibit>>) {
    for entity in &exhibits {
        commands.entity(entity).despawn();
    }
}

fn spawn_exhibits(mut commands: Commands) {
    for (column, solar_masses) in STARS.into_iter().enumerate() {
        let x = find_column(column);
        let mass = solar_mass(solar_masses);
        spawn_star(&mut commands, Vec2::new(x, ROW_OF_STARS.y), mass);

        let class = SpectralClass::new(mass).to_string();
        let position = Vec2::new(x, ROW_OF_STARS.description);
        spawn_description(&mut commands, position, &class, &mass.to_string());
    }

    let rows_of_planets = ROWS_OF_PLANETS.map(|row| (row, PLANETS, false));
    let row_of_gas_giants = (ROW_OF_GAS_GIANTS, GAS_GIANTS, true);
    for (row, planets, is_gas_giant) in rows_of_planets.into_iter().chain([row_of_gas_giants]) {
        for (column, (earth_masses, distance)) in planets.into_iter().enumerate() {
            let x = find_column(column);
            let mass = earth_mass(earth_masses);
            let star = distance.map(|distance| NearbyStar {
                mass: solar_mass(1.0),
                distance,
            });
            let surface = if is_gas_giant {
                PlanetSurface::of_gas_giant(star)
            } else {
                PlanetSurface::of_planet(mass, star)
            };
            spawn_planet(&mut commands, Vec2::new(x, row.y), mass, surface, star);

            let star = match distance {
                Some(distance) => format!("{distance} away from a sun"),
                None => "without any star".into(),
            };
            let position = Vec2::new(x, row.description);
            let properties = format!("{mass}\n{star}");
            spawn_description(&mut commands, position, &surface.to_string(), &properties);
        }
    }
}

/// The camera looks at the one in the middle.
fn find_column(column: usize) -> f32 {
    (column as f32 - (COLUMNS - 1) as f32 / 2.0) * COLUMN_WIDTH
}

fn solar_mass(amount: f32) -> CelestialMass {
    let percent = (amount * 100.0).round() as u32;
    let mass = SolarMass::from_solar_mass(percent / 100, (percent % 100) as u8);
    CelestialMass::SolarMass(mass)
}

fn earth_mass(amount: f32) -> CelestialMass {
    let fraction = (amount.fract() * 100_000.0).round() as u16;
    CelestialMass::EarthMass(EarthMass::from_earth_mass(amount as u16, fraction))
}

fn spawn_star(commands: &mut Commands, position: Vec2, mass: CelestialMass) {
    let sector = spawn_sector(commands, position);
    commands.spawn((
        Star {},
        SelectableEntity::Star,
        create_celestial(sector, Vec2::ZERO, mass),
    ));
}

fn spawn_planet(
    commands: &mut Commands,
    position: Vec2,
    mass: CelestialMass,
    surface: PlanetSurface,
    star: Option<NearbyStar>,
) {
    // All of them are lit from the same direction
    let distance_to_star = star.map_or(0.0, |x| x.distance);
    let local_position = Vec2::new(1.0, -1.0).normalize() * distance_to_star;
    let sector = spawn_sector(commands, position - local_position);
    if let Some(star) = star {
        commands.spawn((
            Star {},
            create_celestial(sector, Vec2::ZERO, star.mass),
            // It would be in front of other planets
            Visibility::Hidden,
        ));
    }

    commands.spawn((
        surface,
        SelectableEntity::Celestial,
        create_celestial(sector, local_position, mass),
    ));
}

/// Everything has its own one, so planets don't share their star.
fn spawn_sector(commands: &mut Commands, world_pos: Vec2) -> Entity {
    let coordinate = Hex::ZERO;
    commands
        .spawn((
            Exhibit,
            Sector {
                coordinate,
                // There's no map in here
                position: MapPosition::default(),
                world_pos,
                size: SectorSize::NORMAL,
            },
        ))
        .id()
}

/// What planets and stars have in common. The random parts of their looks depend on their id, which is always a new one.
fn create_celestial(sector: Entity, local_position: Vec2, mass: CelestialMass) -> impl Bundle {
    (
        Exhibit,
        Celestial {
            mass,
            id: PersistentCelestialId::next(),
        },
        SectorPosition::new(sector.into(), local_position),
        InSector::<Celestial>::new(sector.into()),
        SimulationScale::default(),
    )
}

fn spawn_description(commands: &mut Commands, position: Vec2, title: &str, properties: &str) {
    for (text, font_size, color, offset) in [
        (title, 16.0, Color::WHITE, 0.0),
        (properties, 12.0, Color::srgb(0.65, 0.65, 0.7), 20.0),
    ] {
        commands.spawn((
            Exhibit,
            Text2d::new(text),
            TextFont::from_font_size(font_size),
            TextColor(color),
            TextLayout::justify(Justify::Center),
            Anchor::TOP_CENTER,
            // In front of any flames that reach this far
            Transform::from_translation((position - Vec2::new(0.0, offset)).extend(50.0)),
        ));
    }
}
