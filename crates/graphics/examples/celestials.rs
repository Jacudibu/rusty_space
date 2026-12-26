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
use common::components::celestials::{Celestial, GasGiant, Planet, Star};
use common::components::{InSector, Sector, SelectableEntity, SimulationScale};
use common::states::{ApplicationState, MouseCursorOverUiState};
use common::types::celestial_mass::{CelestialMass, EarthMass, SolarMass};
use common::types::persistent_entity_id::PersistentCelestialId;
use common::types::sector_position::SectorPosition;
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
    y: 270.0,
    description: 196.0,
};
/// There are two of them, because solid planets are the most diverse ones.
const ROWS_OF_PLANETS: [Row; 2] = [
    Row {
        y: 105.0,
        description: 69.0,
    },
    Row {
        y: -40.0,
        description: -76.0,
    },
];
const ROW_OF_GAS_GIANTS: Row = Row {
    y: -205.0,
    description: -265.0,
};

/// Their mass, in solar masses.
const STARS: [(&str, f32); COLUMNS] = [
    ("Red star", 0.2),
    ("Orange star", 0.6),
    ("Yellow star", 1.0),
    ("Pale yellow star", 1.2),
    ("White star", 1.7),
    ("Light blue star", 5.0),
    ("Blue star", 20.0),
];

/// Their mass in earth masses, and the distance to a star that's just like our sun.
const PLANETS: [(&str, f32, Option<f32>); COLUMNS] = [
    ("Lava", 1.0, Some(80.0)),
    ("Desert", 1.0, Some(130.0)),
    ("Oceans", 1.0, Some(240.0)),
    ("Ice", 1.0, Some(400.0)),
    ("Burnt rock", 0.01, Some(130.0)),
    ("Rock", 0.01, Some(240.0)),
    ("Icy rock", 0.01, Some(400.0)),
];
const GAS_GIANTS: [(&str, f32, Option<f32>); COLUMNS] = [
    ("Hot gas giant", 300.0, Some(100.0)),
    ("Hot gas giant", 300.0, Some(100.0)),
    ("Mild gas giant", 300.0, Some(240.0)),
    ("Mild gas giant", 300.0, Some(240.0)),
    ("Cold gas giant", 300.0, Some(400.0)),
    ("Cold gas giant", 300.0, Some(400.0)),
    ("Lonely gas giant", 300.0, None),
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
    for (column, (title, mass)) in STARS.into_iter().enumerate() {
        let x = find_column(column);
        spawn_star(&mut commands, Vec2::new(x, ROW_OF_STARS.y), mass);

        let position = Vec2::new(x, ROW_OF_STARS.description);
        spawn_description(&mut commands, position, title, &masses(mass, "solar"));
    }

    let rows_of_planets = ROWS_OF_PLANETS.map(|row| (row, PLANETS, false));
    let row_of_gas_giants = (ROW_OF_GAS_GIANTS, GAS_GIANTS, true);
    for (row, planets, is_gas_giant) in rows_of_planets.into_iter().chain([row_of_gas_giants]) {
        for (column, (title, mass, distance)) in planets.into_iter().enumerate() {
            let x = find_column(column);
            let position = Vec2::new(x, row.y);
            spawn_planet(&mut commands, position, is_gas_giant, mass, distance);

            let star = match distance {
                Some(distance) => format!("{distance} away from a sun"),
                None => "without any star".into(),
            };
            let properties = format!("{}\n{star}", masses(mass, "earth"));
            let position = Vec2::new(x, row.description);
            spawn_description(&mut commands, position, title, &properties);
        }
    }
}

/// The camera looks at the one in the middle.
fn find_column(column: usize) -> f32 {
    (column as f32 - (COLUMNS - 1) as f32 / 2.0) * COLUMN_WIDTH
}

fn masses(amount: f32, unit: &str) -> String {
    let plural = if amount == 1.0 { "" } else { "es" };
    format!("{amount} {unit} mass{plural}")
}

fn spawn_star(commands: &mut Commands, position: Vec2, solar_masses: f32) {
    let percent = (solar_masses * 100.0).round() as u32;
    let mass = SolarMass::from_solar_mass(percent / 100, (percent % 100) as u8);
    let sector = spawn_sector(commands, position);
    commands.spawn((
        Star {},
        SelectableEntity::Star,
        create_celestial(sector, Vec2::ZERO, CelestialMass::SolarMass(mass)),
    ));
}

fn spawn_planet(
    commands: &mut Commands,
    position: Vec2,
    is_gas_giant: bool,
    earth_masses: f32,
    distance_to_star: Option<f32>,
) {
    // All of them are lit from the same direction
    let local_position = Vec2::new(1.0, -1.0).normalize() * distance_to_star.unwrap_or(0.0);
    let sector = spawn_sector(commands, position - local_position);
    if distance_to_star.is_some() {
        let mass = CelestialMass::SolarMass(SolarMass::from_solar_mass(1, 0));
        commands.spawn((
            Star {},
            create_celestial(sector, Vec2::ZERO, mass),
            // It would be in front of other planets
            Visibility::Hidden,
        ));
    }

    let fraction = (earth_masses.fract() * 100_000.0).round() as u16;
    let mass = EarthMass::from_earth_mass(earth_masses as u16, fraction);
    let celestial = create_celestial(sector, local_position, CelestialMass::EarthMass(mass));
    if is_gas_giant {
        let resources = Vec::new();
        commands.spawn((
            GasGiant { resources },
            SelectableEntity::GasGiant,
            celestial,
        ));
    } else {
        commands.spawn((Planet {}, SelectableEntity::Planet, celestial));
    }
}

/// Everything has its own one, so planets don't share their star.
fn spawn_sector(commands: &mut Commands, world_pos: Vec2) -> Entity {
    let coordinate = Hex::ZERO;
    commands
        .spawn((
            Exhibit,
            Sector {
                coordinate,
                world_pos,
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
