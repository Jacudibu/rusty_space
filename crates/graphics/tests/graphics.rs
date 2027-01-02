//! Everything that's spawned by the simulation should receive the right graphics, without the simulation knowing about it.

use bevy::asset::{AssetApp, AssetPlugin, AssetServer, Assets};
use bevy::camera::visibility::RenderLayers;
use bevy::color::palettes::css;
use bevy::color::{Alpha, LinearRgba};
use bevy::gizmos::GizmoAsset;
use bevy::gizmos::config::ErasedGizmoConfigGroup;
use bevy::gizmos::gizmos::GizmoBuffer;
use bevy::image::Image;
use bevy::input::mouse::{MouseButtonInput, MouseScrollUnit, MouseWheel};
use bevy::input::touch::TouchPhase;
use bevy::input::{ButtonState, InputPlugin};
use bevy::mesh::{Mesh, Mesh2d};
use bevy::prelude::{
    App, AppExtStates, ChildOf, Children, Color, Component, Entity, Fixed, FixedUpdate, Gizmo,
    Handle, MouseButton, Name, NextState, Projection, Quat, Query, Sprite, Text2d, Time, Transform,
    Vec2, ViewVisibility, Visibility, Window, With, Without,
};
use bevy::render::storage::ShaderBuffer;
use bevy::shader::Shader;
use bevy::sprite_render::{ColorMaterial, MeshMaterial2d};
use bevy::time::TimeUpdateStrategy;
use bevy::window::WindowResolution;
use common::components::celestials::{GasGiant, Planet, Star};
use common::components::task_kind::TaskKind;
use common::components::{
    Asteroid, ClosedGate, ConstantOrbit, ConstructionSite, DespawningAsteroid, Faction, Gate,
    GateConnection, Generator, GeneratorUpgrades, Health, IconImage, IconPicture, IconSign,
    IsDocked, LocalPlayerFaction, Owner, Retreat, Rotation, Sector, SelectableEntity, Ship,
    ShipIcon, SimulationScale, Station, StationIcon, SubIcon, UpgradeState,
};
use common::constants;
use common::constants::NEUTRAL_COLOR;
use common::events::ShotWasFiredEvent;
use common::session_data::ship_configs::{
    MOCK_MINING_SHIP_CONFIG_ID, MOCK_TRANSPORT_SHIP_CONFIG_ID,
};
use common::session_data::{ShipConfigId, ShipConfigurationManifest};
use common::simulation_time::{SimulationTime, SimulationTimestamp};
use common::states::MouseCursorOverUiState;
use common::types::entity_id_map::{FactionIdMap, GeneratorIdMap};
use common::types::entity_wrappers::{SectorEntity, TypedEntity};
use common::types::map_layout::MapLayout;
use common::types::map_position::MapPosition;
use common::types::persistent_entity_id::{
    ComponentWithPersistentId, PersistentAsteroidId, PersistentFactionId, PersistentGateId,
    PersistentShipId,
};
use common::types::sector_position::SectorPosition;
use common::types::sector_size::SectorSize;
use common::types::ship_tasks::{ExchangeWares, MoveToEntity, Repair};
use economy::ExchangeWareData;
use game_data::{
    AMMUNITION_ITEM_ID, ConstructableModuleId, GeneratorUpgradeId, GunKind, IRON_ASTEROID_ID,
    IRON_ORE_ITEM_ID, ItemManifest, RECYCLING_MODULE_T1_ID, REFINED_METALS_PRODUCTION_MODULE_T0_ID,
    SHIP_HULL_MINER_ID, SHIPYARD_MODULE_T0_ID, SILICA_ITEM_ID, ShipSize,
};
use graphics::{
    GraphicsPlugin, PlanetMaterial, ShipDots, SpriteHandles, StarMaterial, TaskIconSprite,
    UpgradeIconSprite, color_of_gun, z_layers,
};
use hexx::Hex;
use persistence::data::{
    AutoMineStateSaveData, CelestialKindSaveData, ShipBehaviorSaveData, UnexploredGateSaveData,
};
use player_commands::CommandQueuePlugin;
use player_input::{
    ConstructionMode, EntityIsSelected, InSelectedFleet, MainCamera, MouseCursor,
    MouseSectorPosition, PlayerInputPlugin, ShowTaskIcons,
};
use rstest::rstest;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use test_utils::helpers::*;
use test_utils::test_app::{FIGHTER_SHIP_CONFIG_ID, TestApp};
use universe_builder::celestial_builder::SectorCelestialBuilder;
use universe_builder::gate_builder::closed_gate;
use universe_builder::sector_builder::IndividualSectorBuilder;
use universe_builder::station_builder::IndividualStationBuilder;

type Builder = IndividualStationBuilder;

const METAL_PRODUCTION: ConstructableModuleId =
    ConstructableModuleId::ProductionModule(REFINED_METALS_PRODUCTION_MODULE_T0_ID);
const FACTION_COLOR: Color = Color::srgb(0.1, 0.2, 0.3);

/// Everything is owned by the returned faction.
fn create_test_app() -> (TestApp, PersistentFactionId) {
    let faction_id = PersistentFactionId::next();
    let app = TestApp::default()
        .with_one_tick_per_update()
        .with_setup(move |app| {
            let faction = app.world_mut().spawn(Faction {
                faction_id,
                players: Vec::new(),
                faction_color: FACTION_COLOR,
            });
            let faction = faction.id().into();
            app.world_mut()
                .resource_mut::<FactionIdMap>()
                .insert(faction_id, faction);

            let asset_directory =
                PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets"));
            app.add_plugins(AssetPlugin {
                file_path: asset_directory.to_string_lossy().into(),
                ..Default::default()
            });
            app.init_asset::<Image>();
            app.init_asset::<Mesh>();
            app.init_asset::<Shader>();
            app.init_asset::<GizmoAsset>();
            app.init_asset::<ColorMaterial>();
            app.init_asset::<ShaderBuffer>();
            app.init_resource::<bevy::camera::ClearColor>();
            SpriteHandles::load(&asset_directory, app).unwrap();
            app.add_plugins(GraphicsPlugin);

            app.add_plugins((InputPlugin, PlayerInputPlugin));
            app.insert_state(MouseCursorOverUiState::NotOverUI);
            app.add_plugins(CommandQueuePlugin);
            app.insert_resource(LocalPlayerFaction { faction_id });
            // Otherwise, the amount of ticks per update would depend on how long it took to load everything
            app.insert_resource(Time::<Fixed>::from_hz(constants::TICKS_PER_SECOND));
        });
    (app, faction_id)
}

fn create_app_with_everything() -> App {
    let (mut app, faction) = create_test_app();
    app.sectors
        .add(LEFT_SECTOR)
        .with_asteroids(stationary_iron_asteroid(100, Vec2::new(10.0, 20.0)))
        .with_celestial(SectorCelestialBuilder::new(
            CelestialKindSaveData::Star,
            Vec2::ZERO,
        ))
        .with_celestial(SectorCelestialBuilder::new(
            CelestialKindSaveData::Terrestrial { ores: Vec::new() },
            Vec2::new(100.0, 0.0),
        ))
        .with_celestial(SectorCelestialBuilder::new(
            CelestialKindSaveData::GasGiant {
                resources: Vec::new(),
            },
            Vec2::new(0.0, 100.0),
        ))
        .with_owner(faction);
    app.sectors
        .add(RIGHT_SECTOR)
        .with_owner(faction)
        .with_generator_at(Vec2::new(0.0, -300.0));
    app.gate_pairs.add(left(200.0, 0.0), right(-200.0, 0.0));
    app.stations
        .add(right(0.0, 100.0), "Station", faction)
        .with_basic_modules()
        .with_construction_site(vec![ConstructableModuleId::ProductionModule(
            REFINED_METALS_PRODUCTION_MODULE_T0_ID,
        )]);
    app.ships.add(
        MOCK_TRANSPORT_SHIP_CONFIG_ID,
        right(0.0, -100.0),
        1.0,
        "Transport",
        ShipBehaviorSaveData::HoldPosition,
        faction,
    );
    app.ships.add(
        MOCK_MINING_SHIP_CONFIG_ID,
        right(50.0, -100.0),
        0.0,
        "Miner",
        ShipBehaviorSaveData::HoldPosition,
        faction,
    );
    app.add_cargo_crate(right(100.0, -200.0), vec![(IRON_ORE_ITEM_ID, 5)]);
    app.add_wreck(MOCK_MINING_SHIP_CONFIG_ID, right(0.0, -200.0), Vec::new());
    app.build()
}

fn path_of(app: &App, image: &Handle<Image>) -> String {
    app.world()
        .resource::<AssetServer>()
        .get_path(image.id())
        .unwrap()
        .to_string()
}

fn image_of(app: &App, entity: Entity) -> String {
    path_of(app, &get::<Sprite>(app, entity).image)
}

#[test]
fn everything_has_a_sprite() {
    let mut app = create_app_with_everything();
    let faction = FACTION_COLOR;

    // Every ship has its own layer, so they don't flicker when they overlap
    let layers: HashMap<Entity, f32> = app
        .world_mut()
        .query::<(Entity, &Ship)>()
        .iter(app.world())
        .map(|(entity, ship)| (entity, z_layers::of_ship(ship.id())))
        .collect();
    let layer_of_ship = |entity| layers[&entity];

    let mut found = 0;
    for (entity, selectable) in app
        .world_mut()
        .query_filtered::<(Entity, &SelectableEntity), With<Sprite>>()
        .iter(app.world())
    {
        if let SelectableEntity::Wreck(_) = selectable {
            // Its image is generated, so there's no file for it
            let handles = app.world().resource::<SpriteHandles>();
            let sprite = &handles.wrecks[&SHIP_HULL_MINER_ID];
            assert_eq!(sprite.default, get::<Sprite>(&app, entity).image);
            assert_eq!(Color::WHITE, get::<Sprite>(&app, entity).color);
            assert_transform_matches_simulation(&app, entity, z_layers::WRECK);
            found += 1;
            continue;
        }
        let (image, z_layer, color) = match selectable {
            SelectableEntity::Asteroid(_) => (
                "sprites/asteroids/iron_asteroid.svg",
                z_layers::ASTEROID,
                app.world().resource::<ItemManifest>()[IRON_ORE_ITEM_ID].color,
            ),
            SelectableEntity::CargoCrate => (
                "sprites/cargo_crate.svg",
                z_layers::CARGO_CRATE,
                Color::WHITE,
            ),
            SelectableEntity::EvilGate => (
                "sprites/gate.svg",
                z_layers::GATE,
                constants::colors::EVIL_COLOR,
            ),
            SelectableEntity::Gate => ("sprites/gate.svg", z_layers::GATE, Color::WHITE),
            SelectableEntity::Generator => {
                let has_owner = app.world().get::<Owner>(entity).is_some();
                let color = if has_owner { faction } else { NEUTRAL_COLOR };
                ("sprites/generator.svg", z_layers::GENERATOR, color)
            }
            SelectableEntity::Celestial | SelectableEntity::Star => {
                panic!("Shaders take care of planets and stars")
            }
            SelectableEntity::Ship(id) if *id == MOCK_MINING_SHIP_CONFIG_ID => (
                "sprites/ships/ship_miner.svg",
                layer_of_ship(entity),
                faction,
            ),
            SelectableEntity::Ship(_) => (
                "sprites/ships/ship_civilian.svg",
                layer_of_ship(entity),
                faction,
            ),
            SelectableEntity::Wreck(_) => unreachable!(),
            SelectableEntity::Station => ("sprites/station.svg", z_layers::STATION, faction),
        };
        assert_eq!(image, image_of(&app, entity));
        assert_eq!(color, get::<Sprite>(&app, entity).color);
        assert_transform_matches_simulation(&app, entity, z_layer);
        found += 1;
    }
    // Asteroid, station, cargo crate, wreck, two gates, two generators and two ships
    assert_eq!(10, found);

    let site = single::<ConstructionSite>(&mut app);
    assert_eq!("sprites/construction_site.svg", image_of(&app, site));
    assert_transform_matches_simulation(&app, site, z_layers::BUILD_SITE);
}

/// Players look at the planet instead, but ships still need to know where their lines should lead to.
#[test]
fn colonies_do_not_have_any_sprites() {
    let (mut app, faction) = create_test_app();
    let kind = CelestialKindSaveData::Terrestrial { ores: Vec::new() };
    let planet = SectorCelestialBuilder::new(kind, Vec2::new(100.0, 0.0));
    let id = planet.id;
    app.sectors.add(LEFT_SECTOR).with_celestial(planet);
    let colony = app.stations.add(left(100.0, 0.0), "Colony", faction);
    colony.with_new_colony(id);
    let mut app = app.build();

    let site = single::<ConstructionSite>(&mut app);
    let station = find_by_name(&mut app, "Colony");
    for entity in [site, station] {
        assert_transform_matches_simulation(&app, entity, z_layers::STATION);
        assert!(app.world().get::<Sprite>(entity).is_none());
        assert!(app.world().get::<Children>(entity).is_none());
    }

    // Planets orbit their star, and everything on them has to move along.
    let next_position = Vec2::new(0.0, 100.0);
    for entity in [site, station] {
        let mut position = app.world_mut().get_mut::<SectorPosition>(entity).unwrap();
        position.local_position = next_position;
    }
    run_ticks(&mut app, 3);
    for entity in [site, station] {
        assert_transform_matches_simulation(&app, entity, z_layers::STATION);
    }
}

/// Icons are glued onto the planet, because nobody looks at the colony itself.
#[test]
fn planets_show_what_their_colony_is_good_for() {
    let (mut app, faction) = create_test_app();
    let kind = CelestialKindSaveData::Terrestrial { ores: Vec::new() };
    let mut planet = SectorCelestialBuilder::new(kind, Vec2::new(100.0, 0.0));
    planet.name = "Homestead".to_string();
    let id = planet.id;
    app.sectors.add(LEFT_SECTOR).with_celestial(planet);
    let colony = app.stations.add(left(100.0, 0.0), "Colony", faction);
    colony.with_colony(id);
    let mut app = app.build();
    let planet = find_by_name(&mut app, "Homestead");
    let colony = find_by_name(&mut app, "Colony");

    let icons = |app: &App| -> Vec<Handle<Image>> {
        let children = get::<Children>(app, planet).iter();
        let sprites = children.filter_map(|x| app.world().get::<Sprite>(*x));
        sprites.map(|x| x.image.clone()).collect()
    };
    let image_of = |app: &App, image| {
        let sprites = app.world().resource::<SpriteHandles>();
        sprites.get_icon_image(&image).clone()
    };
    let flag = image_of(&app, IconImage::Sign(IconSign::Flag));
    assert_eq!(vec![flag], icons(&app));
    let names = get::<Children>(&app, planet).iter();
    let names: Vec<_> = names
        .filter_map(|x| app.world().get::<Text2d>(*x))
        .collect();
    assert_eq!(1, names.len());
    assert_eq!("Homestead", names[0].as_str());

    let star = IconImage::Sign(IconSign::Star);
    let mut icon = app.world_mut().get_mut::<StationIcon>(colony).unwrap();
    icon.main_image = Some(star);
    run_ticks(&mut app, 2);
    assert_eq!(vec![image_of(&app, star)], icons(&app));
    assert!(app.world().get::<Children>(colony).is_none());

    app.world_mut().despawn(colony);
    app.update();
    assert!(icons(&app).is_empty());
}

fn material_of(app: &App, planet: Entity) -> &PlanetMaterial {
    let material = get::<MeshMaterial2d<PlanetMaterial>>(app, planet);
    let materials = app.world().resource::<Assets<PlanetMaterial>>();
    materials.get(material).unwrap()
}

#[test]
fn planets_and_stars_are_drawn_by_shaders() {
    let mut app = create_app_with_everything();

    for (planet, is_gas_giant) in [
        (single::<Planet>(&mut app), 0),
        (single::<GasGiant>(&mut app), 1),
    ] {
        assert!(app.world().get::<Mesh2d>(planet).is_some());
        assert_eq!(is_gas_giant, material_of(&app, planet).planet.is_gas_giant);
        assert_transform_matches_simulation(&app, planet, z_layers::PLANET_AND_STARS);
    }

    let star = single::<Star>(&mut app);
    assert!(app.world().get::<Mesh2d>(star).is_some());
    let material = get::<MeshMaterial2d<StarMaterial>>(&app, star);
    let materials = app.world().resource::<Assets<StarMaterial>>();
    assert!(materials.get(material).is_some());
    assert_transform_matches_simulation(&app, star, z_layers::PLANET_AND_STARS);
}

#[test]
fn planets_are_lit_by_the_star_of_their_sector() {
    let (mut app, _) = create_test_app();
    let add = |sector: &mut IndividualSectorBuilder, kind, x| {
        sector.with_celestial(SectorCelestialBuilder::new(kind, Vec2::new(x, 0.0)));
    };
    let sector = app.sectors.add(LEFT_SECTOR);
    add(sector, CelestialKindSaveData::Star, 0.0);
    add(
        sector,
        CelestialKindSaveData::Terrestrial { ores: Vec::new() },
        100.0,
    );
    // Its neighbor is too far away
    let sector = app.sectors.add(RIGHT_SECTOR);
    add(
        sector,
        CelestialKindSaveData::Terrestrial { ores: Vec::new() },
        0.0,
    );
    let mut app = app.build();

    let star = single::<Star>(&mut app);
    let star_sector = position_of(&app, star).sector;
    let star_position = get::<Transform>(&app, star).translation.truncate();
    let planets: Vec<Entity> = app
        .world_mut()
        .query_filtered::<Entity, With<Planet>>()
        .iter(app.world())
        .collect();
    assert_eq!(2, planets.len());
    for planet in planets {
        let looks = &material_of(&app, planet).planet;
        if position_of(&app, planet).sector == star_sector {
            assert_eq!((1, star_position), (looks.has_star, looks.star_position));
        } else {
            assert_eq!(0, looks.has_star);
        }
    }
}

fn assert_transform_matches_simulation(app: &App, entity: Entity, z_layer: f32) {
    let position = position_of(app, entity);
    let sector = get::<Sector>(app, position.sector.into());
    let rotation = app.world().get::<Rotation>(entity);
    let transform = get::<Transform>(app, entity);

    let expected_position = sector.world_pos + position.local_position;
    assert_eq!(expected_position.extend(z_layer), transform.translation);
    let expected_rotation = rotation.map_or(0.0, Rotation::as_radians);
    let rotation = transform.rotation.to_euler(bevy::math::EulerRot::XYZ).2;
    assert!((rotation - expected_rotation).abs() < 0.001);
    let scale = get::<SimulationScale>(app, entity).scale;
    assert!((scale - transform.scale.x).abs() < 0.001);
}

#[rstest]
#[case::nothing(|_: &mut Builder| {}, "sprites/items/unknown.svg")]
#[case::sold_item(
    |x: &mut Builder| { x.with_sells(vec![SILICA_ITEM_ID]); },
    "sprites/items/silica.svg"
)]
#[case::only_buying(
    |x: &mut Builder| { x.with_buys(vec![SILICA_ITEM_ID]); },
    "sprites/items/unknown.svg"
)]
#[case::shipyard(
    |x: &mut Builder| { x.with_shipyard(1, SHIPYARD_MODULE_T0_ID); },
    "sprites/shipyard.svg"
)]
#[case::planned_recycling(
    |x: &mut Builder| {
        x.with_construction_site(vec![ConstructableModuleId::RecyclingModule(
            RECYCLING_MODULE_T1_ID,
        )]);
    },
    "sprites/recycling.svg"
)]
#[case::planned_modules(
    |x: &mut Builder| { x.with_construction_site(vec![METAL_PRODUCTION]); },
    "sprites/items/refined_metals.svg"
)]
#[case::current_sales_are_more_important_than_planned_ones(
    |x: &mut Builder| {
        x.with_sells(vec![IRON_ORE_ITEM_ID])
            .with_construction_site(vec![METAL_PRODUCTION]);
    },
    "sprites/items/iron_ore.svg"
)]
fn stations_show_what_they_are_good_for(
    #[case] configure: fn(&mut Builder),
    #[case] expected: &str,
) {
    let (mut app, faction) = create_test_app();
    app.sectors.add(LEFT_SECTOR);
    let station = app.stations.add(left(0.0, 0.0), "Station", faction);
    station.with_basic_modules();
    configure(station);
    let mut app = app.build();

    let station = single::<Station>(&mut app);
    let icons = get::<Children>(&app, station);
    assert_eq!(1, icons.len());
    assert_eq!(expected, image_of(&app, icons[0]));
    assert!(get::<Transform>(&app, icons[0]).translation.z > 0.0);
}

/// Everything players have chosen on their own is more important than what the station sells.
#[test]
fn stations_show_the_icon_of_their_owner() {
    let mut app = create_app_with_everything();
    let station = single::<Station>(&mut app);
    let mut icon = StationIcon {
        main_image: Some(IconImage::Picture(IconPicture::Gate)),
        main_position: Vec2::new(-1.0, 2.0),
        sub_icons: vec![SubIcon {
            image: IconImage::Sign(IconSign::Star),
            position: Vec2::new(4.8, 8.5),
            size: 5.0,
        }],
    };
    let show = |app: &mut App, icon: &StationIcon| {
        app.world_mut().entity_mut(station).insert(icon.clone());
        run_ticks(app, 2);
        let mut result: Vec<_> = get::<Children>(app, station)
            .iter()
            .copied()
            .map(|x| {
                let position = get::<Transform>(app, x).translation;
                let size = get::<Sprite>(app, x).custom_size.unwrap().x;
                (position.z, image_of(app, x), position.truncate(), size)
            })
            .collect();
        result.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert!(result.windows(2).all(|x| x[0].0 < x[1].0));
        let result = result.into_iter().map(|(_, a, b, c)| (a.to_string(), b, c));
        result.collect::<Vec<_>>()
    };

    let main = ("sprites/gate.svg".to_string(), icon.main_position, 14.0);
    let star = "sprites/signs/star.svg".to_string();
    let star = (star, icon.sub_icons[0].position, 5.0);
    assert_eq!(vec![main.clone(), star], show(&mut app, &icon));

    icon.sub_icons.clear();
    assert_eq!(vec![main], show(&mut app, &icon));
}

/// All hulls have the same size inside the editor, so the icon has to be scaled to the one it's on.
#[test]
fn ships_show_the_icon_of_their_template() {
    let mut app = create_app_with_everything();
    let mut ships = app.world_mut().query_filtered::<Entity, With<Ship>>();
    let ship = ships.iter(app.world()).next().unwrap();
    assert!(app.world().get::<Children>(ship).is_none());

    let id = get::<Ship>(&app, ship).config_id();
    let mut templates = app.world().resource::<ShipConfigurationManifest>().clone();
    let mut template = templates.get_template(&id.id).unwrap().clone();
    let mut version = template.latest().clone();
    version.id.version = template.next_version();
    version.design.icon = ShipIcon {
        sub_icons: vec![SubIcon {
            image: IconImage::Sign(IconSign::Star),
            position: Vec2::new(4.0, -8.0),
            size: 6.0,
        }],
    };
    let new_ship = Ship::new(PersistentShipId::next(), version.id);
    template.add_as_latest(version);
    templates.insert(id.id, template);
    app.insert_resource(templates);
    // Ships never change their configuration, so this has to look like a new one
    let mut ship_entity = app.world_mut().entity_mut(ship);
    ship_entity.remove::<Ship>().insert(new_ship);
    run_ticks(&mut app, 2);

    let icon = get::<Children>(&app, ship)[0];
    assert_eq!("sprites/signs/star.svg", image_of(&app, icon));
    // This hull has a size of 16, that's half as large as in the editor
    let position = get::<Transform>(&app, icon).translation.truncate();
    assert_eq!(Vec2::new(2.0, -4.0), position);
    let size = get::<Sprite>(&app, icon).custom_size;
    assert_eq!(Some(Vec2::splat(3.0)), size);

    // Ships shrink while they are docking, but that must not move the icon into their hull
    let mut ship_entity = app.world_mut().entity_mut(ship);
    ship_entity.insert(SimulationScale::from(0.1));
    run_ticks(&mut app, 3);
    let hull = *get::<Transform>(&app, ship);
    assert!(hull.scale.x < 0.25);
    let icon = hull * *get::<Transform>(&app, icon);
    assert_eq!(hull.translation.z + z_layers::SHIP_ICON, icon.translation.z);
}

/// Creates a ship that's waiting for orders, and a player who wants to see what it's up to.
/// There's no window in here, so nobody else decides whether anything is visible.
fn create_app_with_task_icons(ship: ShipConfigId, role: ShipBehaviorSaveData) -> (App, Entity) {
    let (mut universe, faction) = create_test_app();
    universe.sectors.add(LEFT_SECTOR);
    let ships = &mut universe.ships;
    ships.add(ship, left(0.0, 0.0), 1.0, "Ship", role, faction);
    let stations = &mut universe.stations;
    stations.add(left(200.0, 0.0), "Station", faction);
    let mut app = universe.build();
    run_ticks(&mut app, 2);

    let ship = find_by_name(&mut app, "Ship");
    let mut entity = app.world_mut().entity_mut(ship);
    entity.insert(ViewVisibility::VISIBLE);
    app.insert_resource(ShowTaskIcons(true));
    (app, ship)
}

/// From top to bottom.
fn task_icons_of(app: &mut App, ship: Entity) -> Vec<Entity> {
    app.update();
    let children = app.world().get::<Children>(ship);
    let children = children.into_iter().flatten().copied();
    children
        .filter(|x| app.world().get::<TaskIconSprite>(*x).is_some())
        .collect()
}

fn assert_task_icons(
    app: &mut App,
    ship: Entity,
    get_expected: impl Fn(&SpriteHandles) -> Vec<Handle<Image>>,
    is_stuck: bool,
) {
    let icons = task_icons_of(app, ship);
    let icons: Vec<_> = icons.iter().map(|x| get::<Sprite>(app, *x)).collect();
    let images: Vec<_> = icons.iter().map(|x| x.image.clone()).collect();
    assert_eq!(get_expected(app.world().resource()), images);
    let color = icons[0].color.to_srgba();
    assert_eq!(is_stuck, color.red > 2.0 * color.green, "{color:?}");
}

#[test]
fn players_decide_whether_they_want_to_see_what_ships_are_doing() {
    let role = ShipBehaviorSaveData::HoldPosition;
    let (mut app, ship) = create_app_with_task_icons(MOCK_TRANSPORT_SHIP_CONFIG_ID, role);
    assert_eq!(1, task_icons_of(&mut app, ship).len());
    // Nobody needs to replace them if it's still the same task
    let icons = task_icons_of(&mut app, ship);
    assert_eq!(icons, task_icons_of(&mut app, ship));

    app.insert_resource(ShowTaskIcons(false));
    assert!(task_icons_of(&mut app, ship).is_empty());
    app.insert_resource(ShowTaskIcons(true));
    assert_eq!(1, task_icons_of(&mut app, ship).len());

    let mut cameras = app.world_mut().query::<&mut Projection>();
    let mut camera = cameras.single_mut(app.world_mut()).unwrap();
    if let Projection::Orthographic(projection) = &mut *camera {
        projection.scale = 10.0;
    }
    assert!(task_icons_of(&mut app, ship).is_empty());
}

#[test]
fn ships_show_what_they_are_going_to_do_once_they_arrive() {
    let role = ShipBehaviorSaveData::HoldPosition;
    let (mut app, ship) = create_app_with_task_icons(MOCK_TRANSPORT_SHIP_CONFIG_ID, role);
    assert_task_icons(&mut app, ship, |x| vec![x.tasks_on_map.idle.clone()], false);

    let sector = sector_of(&app, ship);
    enqueue(&mut app, ship, [move_to(sector, Vec2::X).into()]);
    assert_task_icons(
        &mut app,
        ship,
        |x| vec![x.tasks_on_map.move_to.clone()],
        false,
    );

    let station = TypedEntity::Station(single::<Station>(&mut app).into());
    let data = ExchangeWareData::Sell(IRON_ORE_ITEM_ID, 1);
    let sale = ExchangeWares::new(station, data);
    enqueue(&mut app, ship, [sale.into()]);
    let expected = |x: &SpriteHandles| {
        let item = &x.items[&IRON_ORE_ITEM_ID];
        vec![x.tasks_on_map.sell.clone(), item.clone()]
    };
    assert_task_icons(&mut app, ship, expected, false);
}

#[rstest]
#[case::nothing_to_mine(AutoMineStateSaveData::Mining)]
#[case::no_buyer(AutoMineStateSaveData::Trading)]
fn stuck_ships_show_what_they_would_like_to_do(#[case] state: AutoMineStateSaveData) {
    let role = ShipBehaviorSaveData::AutoMine {
        mined_ore: IRON_ORE_ITEM_ID,
        state,
    };
    let (mut app, ship) = create_app_with_task_icons(MOCK_MINING_SHIP_CONFIG_ID, role);
    let is_mining = matches!(state, AutoMineStateSaveData::Mining);
    if !is_mining {
        give(&mut app, ship, IRON_ORE_ITEM_ID, 1);
    }
    let expected = |x: &SpriteHandles| {
        let task = match is_mining {
            true => &x.asteroids[&IRON_ASTEROID_ID].default,
            false => &x.tasks_on_map.sell,
        };
        vec![task.clone(), x.items[&IRON_ORE_ITEM_ID].clone()]
    };
    assert_task_icons(&mut app, ship, expected, true);
}

#[test]
fn fleeing_ships_show_the_reason() {
    let role = ShipBehaviorSaveData::HoldPosition;
    let reason_for = |ship: ShipConfigId, tasks: Vec<TaskKind>| {
        let (mut app, ship) = create_app_with_task_icons(ship, role);
        let position = position_of(&app, ship);
        let retreat = Retreat::start(position, app.world().resource::<SimulationTime>());
        app.world_mut().entity_mut(ship).insert(retreat);
        enqueue(&mut app, ship, tasks);
        let icons = task_icons_of(&mut app, ship);
        let icons: Vec<_> = icons.iter().map(|x| get::<Sprite>(&app, *x)).collect();
        let sprites = app.world().resource::<SpriteHandles>();
        let tasks = &sprites.tasks_on_map;
        assert_eq!(tasks.flee, icons[0].image);
        let reasons = [&tasks.repair, &tasks.no_ammunition, &tasks.peaceful];
        reasons.iter().position(|x| **x == icons[1].image).unwrap()
    };
    let (repair, no_ammunition, peaceful) = (0, 1, 2);

    // Nobody looks at these targets
    let station = TypedEntity::Station(Entity::PLACEHOLDER.into());
    let repairs = || Repair::new(Entity::PLACEHOLDER.into()).into();
    let reload = || {
        let data = ExchangeWareData::Buy(AMMUNITION_ITEM_ID, 1);
        ExchangeWares::new(station, data).into()
    };
    let (fighter, transport) = (FIGHTER_SHIP_CONFIG_ID, MOCK_TRANSPORT_SHIP_CONFIG_ID);
    assert_eq!(repair, reason_for(fighter, vec![reload(), repairs()]));
    assert_eq!(no_ammunition, reason_for(fighter, vec![reload()]));
    assert_eq!(repair, reason_for(transport, vec![repairs()]));
    assert_eq!(peaceful, reason_for(transport, vec![]));
}

#[test]
fn warships_without_help_are_stuck() {
    let role = ShipBehaviorSaveData::HoldPosition;
    let (mut app, ship) = create_app_with_task_icons(FIGHTER_SHIP_CONFIG_ID, role);
    let position = position_of(&app, ship);
    let expected = |x: &SpriteHandles| {
        let tasks = &x.tasks_on_map;
        vec![tasks.flee.clone(), tasks.repair.clone()]
    };
    for (seconds_until_update, is_stuck) in [(0, false), (2, true)] {
        // One tick passes until somebody looks at it
        let now = app.world().resource::<SimulationTime>().now();
        let next_update = now.add_milliseconds(101 + seconds_until_update * 1000);
        app.world_mut().entity_mut(ship).insert(Retreat {
            from: position,
            next_update,
            is_complete_resupply: false,
        });
        // That's what decides about the reason, and guns without ammunition would be another one
        give(&mut app, ship, AMMUNITION_ITEM_ID, 1);
        assert_task_icons(&mut app, ship, expected, is_stuck);
    }
}

#[test]
fn task_icons_stay_in_the_top_right_corner() {
    let role = ShipBehaviorSaveData::AutoMine {
        mined_ore: IRON_ORE_ITEM_ID,
        state: AutoMineStateSaveData::Mining,
    };
    let (mut app, ship) = create_app_with_task_icons(MOCK_MINING_SHIP_CONFIG_ID, role);
    for rotation in [0.0, 2.0, 4.0] {
        let rotation = Quat::from_rotation_z(rotation);
        app.world_mut().get_mut::<Transform>(ship).unwrap().rotation = rotation;
        let icons = task_icons_of(&mut app, ship);
        let [first, second] = [0, 1].map(|x| {
            let transform = *get::<Transform>(&app, icons[x]);
            let ship = get::<Transform>(&app, ship);
            assert!((ship.rotation * transform.rotation).angle_between(Quat::IDENTITY) < 0.01);
            (ship.rotation * transform.translation).truncate()
        });
        assert!(first.x > 8.0 && first.y > 8.0, "{first}");
        assert!(second.y < first.y);
        assert_close(Vec2::new(first.x, second.y), second);
    }
}

#[test]
fn fights_are_visible() {
    let (mut universe, faction) = create_test_app();
    universe.sectors.add(LEFT_SECTOR);
    for (name, x) in [("Shooter", 0.0), ("Target", 100.0), ("Unharmed", 200.0)] {
        universe.ships.add(
            FIGHTER_SHIP_CONFIG_ID,
            left(x, 0.0),
            0.0,
            name,
            ShipBehaviorSaveData::HoldPosition,
            faction,
        );
    }
    let mut app = universe.build();
    run_ticks(&mut app, 2);
    assert_eq!(Vec::<Vec2>::new(), points_of_combat(&mut app));

    let [shooter, target] = ["Shooter", "Target"].map(|x| find_by_name(&mut app, x));
    let hit_at = position_of(&app, target);
    app.world_mut().write_message(ShotWasFiredEvent {
        shooter: TypedEntity::Ship(shooter.into()),
        slot: 0,
        kind: GunKind::Beam,
        size: ShipSize::S,
        damage: 20,
        hit_at,
    });
    let health = get::<Health>(&app, target).clone();
    let health = health.with_damage(100, 0, SimulationTimestamp::from(0));
    app.world_mut().entity_mut(target).insert(health);
    run_ticks(&mut app, 1);

    let [from, to] = [shooter, target].map(|x| position_on_screen(&app, x));
    let points = points_of_combat(&mut app);
    let closest_to = |position: Vec2| {
        let distances = points.iter().map(|x| x.distance(position));
        distances.min_by(f32::total_cmp).unwrap()
    };
    // The gun isn't in the center of the ship
    assert!((1.0..15.0).contains(&closest_to(from)));
    assert!(closest_to(to) < 0.1);
    // Neither of them has a health bar, because it's right above the ship
    let has_bar = |ship: Vec2| {
        let is_above = |x: &&Vec2| (4.0..20.0).contains(&(x.y - ship.y)) && x.y > ship.y;
        points
            .iter()
            .filter(is_above)
            .any(|x| (x.x - ship.x).abs() < 12.0)
    };
    assert!(has_bar(to));
    let unharmed = find_by_name(&mut app, "Unharmed");
    assert!(!has_bar(position_on_screen(&app, unharmed)));

    // Shots disappear, damage doesn't
    let shots = points.len();
    run_ticks(&mut app, 10);
    let points = points_of_combat(&mut app);
    assert!(!points.is_empty() && points.len() < shots);

    // Shots are still visible in front of a summary, health bars would be way too small
    let missiles_after_shot = |app: &mut App| {
        app.world_mut().write_message(ShotWasFiredEvent {
            shooter: TypedEntity::Ship(shooter.into()),
            slot: 0,
            kind: GunKind::Explosive,
            size: ShipSize::S,
            damage: 20,
            hit_at,
        });
        run_ticks(app, 1);
        let [r, g, b] = color_of_gun(GunKind::Explosive);
        let missiles = drawn_points(app, Color::srgb_u8(r, g, b)).len();
        assert_eq!(missiles, points_of_combat(app).len());
        missiles
    };
    zoom_out(&mut app, 10.0);
    assert!(missiles_after_shot(&mut app) > 0);
    zoom_out(&mut app, 10.0);
    assert_eq!(0, missiles_after_shot(&mut app));

    // Nobody sees them later on either
    run_ticks(&mut app, 10);
    zoom_out(&mut app, -10.0);
    assert!(points_of_combat(&mut app).is_empty());
}

#[test]
fn shots_of_turrets_start_at_their_station() {
    let (mut universe, faction) = create_test_app();
    universe.sectors.add(LEFT_SECTOR);
    let stations = &mut universe.stations;
    stations.add(left(0.0, 0.0), "Station", faction);
    let mut app = universe.build();
    run_ticks(&mut app, 2);
    let station = find_by_name(&mut app, "Station");
    let center = position_on_screen(&app, station);
    let mut hit_at = position_of(&app, station);
    hit_at.local_position.x += 100.0;
    for slot in 0..3 {
        app.world_mut().write_message(ShotWasFiredEvent {
            shooter: TypedEntity::Station(station.into()),
            slot,
            kind: GunKind::Beam,
            size: ShipSize::S,
            damage: 20,
            hit_at,
        });
    }
    run_ticks(&mut app, 1);

    let points = points_of_combat(&mut app);
    let (near, far): (Vec<Vec2>, Vec<Vec2>) =
        (points.iter()).partition(|x| x.distance(center) < SelectableEntity::Station.radius());
    // All of them are on the right side, but not at the same position
    let mut starts: Vec<_> = near.iter().map(|x| (x.y * 10.0) as i32).collect();
    starts.sort();
    starts.dedup();
    assert_eq!(3, starts.len(), "{near:?}");
    assert!(near.iter().all(|x| x.x > center.x));
    assert!((far.iter()).all(|x| (x.x - center.x - 100.0).abs() < 0.1));
}

#[test]
fn selected_entities_are_highlighted() {
    let mut app = create_app_with_everything();
    let gates: Vec<_> = app
        .world_mut()
        .query_filtered::<Entity, With<Gate>>()
        .iter(app.world())
        .collect();
    let sprites = app.world().resource::<SpriteHandles>().gate.clone();
    let size_of = |app: &App, gate| get::<Sprite>(app, gate).custom_size.unwrap();

    app.world_mut()
        .entity_mut(gates[0])
        .insert(EntityIsSelected {});
    app.update();
    assert_eq!(sprites.selected, get::<Sprite>(&app, gates[0]).image);
    assert_eq!(sprites.default, get::<Sprite>(&app, gates[1]).image);
    // There are three units for the corners on each side, the gate itself keeps its size.
    assert_eq!(Vec2::splat(38.0), size_of(&app, gates[0]));
    assert_eq!(Vec2::splat(32.0), size_of(&app, gates[1]));

    app.world_mut()
        .entity_mut(gates[0])
        .remove::<EntityIsSelected>();
    app.update();
    assert_eq!(sprites.default, get::<Sprite>(&app, gates[0]).image);
    assert_eq!(Vec2::splat(32.0), size_of(&app, gates[0]));
}

/// Nobody should have to care about whether something is selected on its own or because of its fleet.
#[test]
fn everything_in_the_selected_fleet_is_highlighted() {
    let mut app = create_app_with_everything();
    let mut gates = app.world_mut().query_filtered::<Entity, With<Gate>>();
    let gate = gates.iter(app.world()).next().unwrap();
    let default = get::<Sprite>(&app, gate).image.clone();
    let is_highlighted = |app: &mut App| {
        app.update();
        get::<Sprite>(app, gate).image != default
    };
    app.world_mut().entity_mut(gate).insert(InSelectedFleet);
    assert!(is_highlighted(&mut app));
    app.world_mut().entity_mut(gate).insert(EntityIsSelected {});
    assert!(is_highlighted(&mut app));
    app.world_mut().entity_mut(gate).remove::<InSelectedFleet>();
    assert!(is_highlighted(&mut app));
    app.world_mut()
        .entity_mut(gate)
        .remove::<EntityIsSelected>();
    assert!(!is_highlighted(&mut app));
}

/// They don't have a sprite, so it needs to be added on top of them.
#[test]
fn selected_planets_and_stars_are_highlighted() {
    let mut app = create_app_with_everything();
    let highlights_of = |app: &App, celestial: Entity| -> Vec<Sprite> {
        let children = app.world().get::<Children>(celestial);
        let children = children.iter().flat_map(|x| x.iter());
        // Their name doesn't have any
        let sprites = children.filter_map(|x| app.world().get::<Sprite>(*x));
        sprites.cloned().collect()
    };

    for (celestial, size) in [
        (single::<Planet>(&mut app), 32.0),
        (single::<GasGiant>(&mut app), 32.0),
        (single::<Star>(&mut app), 48.0),
    ] {
        assert!(highlights_of(&app, celestial).is_empty());

        app.world_mut()
            .entity_mut(celestial)
            .insert(EntityIsSelected {});
        // Selecting it again right away shouldn't lead to twice as many
        for _ in 0..2 {
            app.update();
            let highlights = highlights_of(&app, celestial);
            assert_eq!(1, highlights.len());
            // There are three units for the corners on each side
            let size = Vec2::splat(size + 6.0);
            assert_eq!(Some(size), highlights[0].custom_size);
            let images = app.world().resource::<Assets<Image>>();
            let corners = images.get(&highlights[0].image).unwrap();
            assert_eq!(size * 8.0, corners.size_f32());

            app.world_mut()
                .entity_mut(celestial)
                .remove::<EntityIsSelected>()
                .insert(EntityIsSelected {});
        }

        app.world_mut()
            .entity_mut(celestial)
            .remove::<EntityIsSelected>();
        app.update();
        assert!(highlights_of(&app, celestial).is_empty());
    }
}

/// Nobody would notice a missing file until there's something which uses it.
#[test]
fn all_images_are_loaded() {
    let mut app = create_app_with_everything();
    let sprites = app.world().resource::<SpriteHandles>();
    let selectables: Vec<_> = [&sprites.gate, &sprites.station]
        .into_iter()
        .chain(sprites.asteroids.values())
        .chain(sprites.ship_hulls.values())
        .cloned()
        .collect();
    let icons: Vec<_> = [
        &sprites.construction_site,
        &sprites.pictures[&IconPicture::Unknown],
        &sprites.pictures[&IconPicture::Fighter],
        &sprites.pictures[&IconPicture::Freighter],
        &sprites.pictures[&IconPicture::Shipyard],
        &sprites.pictures[&IconPicture::Recycling],
        &sprites.pictures[&IconPicture::Storage],
        &sprites.pictures[&IconPicture::DockingBay],
        &sprites.pictures[&IconPicture::Attack],
        &sprites.pictures[&IconPicture::Repair],
        &sprites.pictures[&IconPicture::Assign],
        &sprites.pictures[&IconPicture::Miserable],
        &sprites.pictures[&IconPicture::Unhappy],
        &sprites.pictures[&IconPicture::Content],
        &sprites.pictures[&IconPicture::Happy],
    ]
    .into_iter()
    .chain(sprites.items.values())
    .chain(sprites.ship_modules.values())
    .cloned()
    .collect();

    let large_icons = [
        IconPicture::Gate,
        IconPicture::Generator,
        IconPicture::Planet,
        IconPicture::Star,
    ]
    .map(|x| sprites.pictures[&x].clone());
    let signs: Vec<_> = sprites.signs.values().cloned().collect();

    // There are eight pixels for every unit.
    for sprite in selectables {
        assert_eq!(sprite.size * 8.0, load(&mut app, &sprite.default));
        // This one is generated by us, so there's no need to wait for it.
        let images = app.world().resource::<Assets<Image>>();
        let selected = images.get(&sprite.selected).unwrap();
        assert_eq!((sprite.size + 6.0) * 8.0, selected.size_f32());
    }
    for icon in icons {
        assert_eq!(Vec2::splat(16.0 * 8.0), load(&mut app, &icon));
    }
    for sign in signs {
        assert_eq!(Vec2::splat(10.0 * 8.0), load(&mut app, &sign));
    }
    for icon in large_icons {
        assert_eq!(Vec2::splat(32.0 * 8.0), load(&mut app, &icon));
    }
}

/// Waits for the image and returns its size in pixels.
fn load(app: &mut App, image: &Handle<Image>) -> Vec2 {
    let start = Instant::now();
    loop {
        app.update();
        if let Some(image) = app.world().resource::<Assets<Image>>().get(image) {
            return image.size_f32();
        }
        assert!(start.elapsed().as_secs() < 60);
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn docked_ships_are_invisible() {
    let mut app = create_app_with_everything();
    let ship = find_by_name(&mut app, "Transport");
    let station = single::<Station>(&mut app);
    let is_docked = || IsDocked::new(TypedEntity::Station(station.into()));
    assert_eq!(Visibility::Inherited, *get::<Visibility>(&app, ship));

    app.world_mut().entity_mut(ship).insert(is_docked());
    app.update();
    assert_eq!(Visibility::Hidden, *get::<Visibility>(&app, ship));

    app.world_mut()
        .entity_mut(ship)
        .remove::<IsDocked>()
        .insert(is_docked());
    app.update();
    assert_eq!(Visibility::Hidden, *get::<Visibility>(&app, ship));

    app.world_mut().entity_mut(ship).remove::<IsDocked>();
    app.update();
    assert_eq!(Visibility::Inherited, *get::<Visibility>(&app, ship));
}

#[test]
fn asteroids_fade_in_and_out() {
    let mut app = create_app_with_everything();
    let alpha = |app: &App, entity| get::<Sprite>(app, entity).color.alpha();
    let asteroid = single::<Asteroid>(&mut app);
    assert_eq!(
        1.0,
        alpha(&app, asteroid),
        "It has been there all along, so there's no need to fade in"
    );

    app.world_mut()
        .entity_mut(asteroid)
        .insert(DespawningAsteroid {
            despawn_at: SimulationTimestamp::MAX,
        });
    run_ticks(&mut app, 5);
    assert!((0.4..0.6).contains(&alpha(&app, asteroid)));
    run_ticks(&mut app, 10);
    assert_eq!(0.0, alpha(&app, asteroid));

    // New ones start out invisible
    let position = position_of(&app, asteroid);
    let respawned = app
        .world_mut()
        .spawn((
            Asteroid::new(
                PersistentAsteroidId::next(),
                IRON_ASTEROID_ID,
                IRON_ORE_ITEM_ID,
                100,
                100,
                SimulationTimestamp::MAX,
            ),
            SelectableEntity::Asteroid(IRON_ASTEROID_ID),
            position,
            SimulationScale::default(),
        ))
        .id();
    app.update();
    assert!(alpha(&app, respawned) < 0.2);
    run_ticks(&mut app, 5);
    let current = alpha(&app, respawned);
    assert!((0.4..0.7).contains(&current), "{current}");
    run_ticks(&mut app, 10);
    assert_eq!(1.0, alpha(&app, respawned));
}

#[test]
fn sectors_and_their_generators_have_the_color_of_their_owner() {
    let mut app = create_app_with_everything();
    let owner = single::<Station>(&mut app);
    let owner = get::<Owner>(&app, owner).faction_id;
    assert_sector_colors(&mut app, [FACTION_COLOR, FACTION_COLOR]);

    change_owner(&mut app, RIGHT_SECTOR, None);
    assert_sector_colors(&mut app, [FACTION_COLOR, NEUTRAL_COLOR]);
    change_owner(&mut app, LEFT_SECTOR, None);
    change_owner(&mut app, RIGHT_SECTOR, Some(owner));
    assert_sector_colors(&mut app, [NEUTRAL_COLOR, FACTION_COLOR]);
}

/// They are created as soon as somebody opens a gate that leads to them.
#[rstest]
#[case::small(SectorSize::SMALLEST)]
#[case::normal(SectorSize::NORMAL)]
#[case::large(SectorSize::LARGEST)]
fn new_sectors_have_a_border_as_well(#[case] size: SectorSize) {
    let mut app = create_app_with_everything();
    let coordinate = Hex::new(0, 1);
    let layout = app.world().resource::<MapLayout>();
    let sector = Sector::new(coordinate, MapPosition::new(-130, 210), size, layout);
    let center = sector.world_pos;
    app.world_mut().spawn(sector);
    app.update();

    let outline = outline_of(&mut app, coordinate);
    assert_eq!(vec![NEUTRAL_COLOR.to_linear(); 12], outline.list_colors);
    let sector = find_sector(&mut app, coordinate);
    assert_eq!(center, position_on_screen(&app, sector));

    // It moves along with the sector, so all of this is relative to its center
    let (outline, transform) = outline_and_transform_of(&mut app, coordinate);
    let corners = outline.list_positions.iter();
    let corners: Vec<_> = corners.map(|x| transform.transform_point(*x)).collect();
    let layout = app.world().resource::<MapLayout>();
    let expected = layout.edges_of(size).into_iter().flatten();
    assert_eq!(12, corners.len());
    for (actual, expected) in corners.into_iter().zip(expected) {
        assert!(actual.truncate().distance(expected) < 0.01);
    }
}

fn change_owner(app: &mut App, sector: Hex, owner: Option<PersistentFactionId>) {
    let generator = generator_of(app, sector);
    let sector = find_sector(app, sector);
    for entity in [sector, generator] {
        let mut entity = app.world_mut().entity_mut(entity);
        match owner {
            Some(faction_id) => entity.insert(Owner { faction_id }),
            None => entity.remove::<Owner>(),
        };
    }
    app.update();
}

/// There's one badge for each of them, and the ones that don't get any goods look different.
#[test]
fn generators_show_their_upgrades() {
    const SLIPSTREAM: GeneratorUpgradeId = GeneratorUpgradeId::from_name("slipstream");
    const OVERDRIVE: GeneratorUpgradeId = GeneratorUpgradeId::from_name("overdrive");
    let (mut universe, faction) = create_test_app();
    universe.sectors.add(LEFT_SECTOR).with_owner(faction);
    let mut app = universe.build();
    let generator = generator_of(&app, LEFT_SECTOR);

    fn change(app: &mut App, generator: Entity, change: impl FnOnce(&mut GeneratorUpgrades)) {
        let mut generator = app.world_mut().get_mut::<Generator>(generator).unwrap();
        change(&mut generator.upgrades);
        app.update();
    }
    /// From left to right.
    fn badges_of(app: &mut App, generator: Entity) -> Vec<(GeneratorUpgradeId, bool)> {
        let world = app.world_mut();
        let mut badges = world.query::<(&UpgradeIconSprite, &Transform, &ChildOf)>();
        let badges = badges.iter(world).filter(|x| x.2.parent() == generator);
        let mut badges: Vec<_> = badges.collect();
        badges.sort_by(|a, b| a.1.translation.x.total_cmp(&b.1.translation.x));
        let badges = badges.into_iter().map(|x| x.0);
        badges.map(|x| (x.upgrade, x.is_running)).collect()
    }

    app.update();
    assert!(badges_of(&mut app, generator).is_empty());

    change(&mut app, generator, |upgrades| {
        upgrades.add(SLIPSTREAM, None);
        upgrades.add(SLIPSTREAM, None);
        upgrades.add(OVERDRIVE, None);
        upgrades.installed[0].state = UpgradeState::Running;
        upgrades.installed[1].state = UpgradeState::Stopped;
    });
    let expected = vec![(SLIPSTREAM, true), (SLIPSTREAM, true), (OVERDRIVE, false)];
    assert_eq!(expected, badges_of(&mut app, generator));

    change(&mut app, generator, |upgrades| upgrades.remove(&SLIPSTREAM));
    let expected = vec![(SLIPSTREAM, true), (OVERDRIVE, false)];
    assert_eq!(expected, badges_of(&mut app, generator));
}

fn generator_of(app: &App, sector: Hex) -> Entity {
    let generators = app.world().resource::<GeneratorIdMap>();
    (*generators.get_entity(&sector).unwrap()).into()
}

/// Both for the left and the right one.
fn assert_sector_colors(app: &mut App, [left, right]: [Color; 2]) {
    for (coordinate, color) in [(LEFT_SECTOR, left), (RIGHT_SECTOR, right)] {
        let generator = generator_of(app, coordinate);
        assert_eq!(color, get::<Sprite>(app, generator).color);

        let outline = outline_of(app, coordinate);
        assert_eq!(vec![color.to_linear(); 12], outline.list_colors);
        assert_eq!(12, outline.list_positions.len());
    }
}

type Outline = GizmoBuffer<ErasedGizmoConfigGroup, ()>;

fn outline_of(app: &mut App, sector: Hex) -> &Outline {
    outline_and_transform_of(app, sector).0
}

fn outline_and_transform_of(app: &mut App, sector: Hex) -> (&Outline, Transform) {
    let sector = find_sector(app, sector);
    let outlines: Vec<_> = get::<Children>(app, sector)
        .iter()
        .filter(|x| app.world().get::<Gizmo>(**x).is_some())
        .collect();
    assert_eq!(1, outlines.len());

    let assets = app.world().resource::<Assets<GizmoAsset>>();
    let gizmo = get::<Gizmo>(app, *outlines[0]);
    let transform = *get::<Transform>(app, *outlines[0]);
    (assets.get(&gizmo.handle).unwrap().buffer(), transform)
}

/// Returns the corners of all lines of the given color, in global space. Doesn't contain the outlines of sectors.
fn drawn_points(app: &App, color: impl Into<Color>) -> Vec<Vec2> {
    let color = color.into().to_linear();
    let points = all_drawn_points(app).into_iter();
    points.filter(|x| x.1 == color).map(|x| x.0).collect()
}

fn all_drawn_points(app: &App) -> Vec<(Vec2, LinearRgba)> {
    let mut result = Vec::new();
    for (_, gizmo) in app.world().resource::<Assets<GizmoAsset>>().iter() {
        let buffer = gizmo.buffer();
        let lines = buffer.list_positions.iter().zip(&buffer.list_colors);
        let strips = buffer.strip_positions.iter().zip(&buffer.strip_colors);
        result.extend(
            lines
                .chain(strips)
                .filter(|(position, _)| position.is_finite())
                .map(|(position, color)| (position.truncate(), *color)),
        );
    }
    result
}

/// Everything close to the center of the left sector, so that's neither its border nor anything on the other side.
fn points_of_combat(app: &mut App) -> Vec<Vec2> {
    let sector = find_sector(app, LEFT_SECTOR);
    let center = get::<Sector>(app, sector).world_pos;
    let points = all_drawn_points(app).into_iter().map(|x| x.0);
    points.filter(|x| x.distance(center) < 250.0).collect()
}

fn position_on_screen(app: &App, entity: Entity) -> Vec2 {
    get::<Transform>(app, entity).translation.truncate()
}

fn assert_close(expected: Vec2, actual: Vec2) {
    let distance = expected.distance(actual);
    assert!(distance < 0.1, "{expected} != {actual}");
}

#[test]
fn gates_are_connected_by_a_line() {
    let mut app = create_app_with_everything();
    let connection = single::<GateConnection>(&mut app);
    let connection = get::<GateConnection>(&app, connection);
    let (from, to) = (connection.from.into(), connection.to.into());

    let assert_line_connects_gates = |app: &App| {
        let line = drawn_points(app, css::GREY);
        assert_close(position_on_screen(app, from), *line.first().unwrap());
        assert_close(position_on_screen(app, to), *line.last().unwrap());
    };
    assert_line_connects_gates(&app);

    // This one orbits a star, so the line has to move along.
    let previous_position = position_on_screen(&app, from);
    app.world_mut()
        .get_mut::<SectorPosition>(from)
        .unwrap()
        .local_position = Vec2::new(0.0, 200.0);
    run_ticks(&mut app, 3);
    assert!(position_on_screen(&app, from).distance(previous_position) > 100.0);
    assert_line_connects_gates(&app);
}

#[test]
fn closed_gates_look_different_until_they_are_opened() {
    let (mut app, _) = create_test_app();
    app.sectors.add(LEFT_SECTOR);
    app.sectors.add(RIGHT_SECTOR);
    let gate_pairs = &mut app.gate_pairs;
    gate_pairs.add_closed(left(200.0, 0.0), right(-200.0, 0.0), [(SILICA_ITEM_ID, 1)]);
    let mut app = app.build();
    run_ticks(&mut app, 3);

    let connection = single::<GateConnection>(&mut app);
    let connection = get::<GateConnection>(&app, connection);
    let gates: [Entity; 2] = [connection.from.into(), connection.to.into()];
    let colors = |app: &App| gates.map(|x| get::<Sprite>(app, x).color);
    // There are gaps in between
    let length = |app: &App| -> f32 {
        let points = drawn_points(app, css::GREY);
        let dashes = points.as_chunks().0.iter();
        dashes.map(|[start, end]| start.distance(*end)).sum()
    };
    let distance = position_on_screen(&app, gates[0]).distance(position_on_screen(&app, gates[1]));
    assert!(!colors(&app).contains(&Color::WHITE));
    assert!(length(&app) < 0.7 * distance);
    assert!(length(&app) > 0.3 * distance);

    for gate in gates {
        app.world_mut().entity_mut(gate).remove::<ClosedGate>();
    }
    run_ticks(&mut app, 3);
    assert_eq!([Color::WHITE; 2], colors(&app));
    let points = drawn_points(&app, css::GREY);
    let gaps = points.windows(2).map(|x| x[0].distance(x[1]));
    assert!(gaps.sum::<f32>() > 0.99 * distance);
}

#[test]
fn unexplored_ways_fade_out() {
    let (mut app, _) = create_test_app();
    app.sectors.add(LEFT_SECTOR);
    // Not exactly where it'd be if both sectors had the same size
    let leads_to_position = MapPosition::new(280, -80);
    app.unexplored_gates.push(UnexploredGateSaveData {
        gate: closed_gate(
            PersistentGateId::next(),
            left(200.0, 0.0),
            [(SILICA_ITEM_ID, 1)],
        ),
        leads_to: RIGHT_SECTOR,
        leads_to_name: "Right".into(),
        leads_to_position,
    });
    let mut app = app.build();
    run_ticks(&mut app, 3);

    let gate = single::<Gate>(&mut app);
    let start = position_on_screen(&app, gate);
    let layout = app.world().resource::<MapLayout>();
    let end = layout.to_global_position(leads_to_position);

    let grey = LinearRgba::from(css::GREY);
    let line: Vec<_> = all_drawn_points(&app)
        .into_iter()
        .filter(|(_, color)| color.with_alpha(1.0) == grey)
        .collect();
    let (first, color) = line[0];
    assert_close(start, first);
    assert_eq!(grey, color);
    for [previous, next] in line.windows(2).map(|x| [x[0], x[1]]) {
        assert!(previous.0.distance(end) > next.0.distance(end));
        assert!(previous.1.alpha >= next.1.alpha);
    }
    let (last, color) = line[line.len() - 1];
    assert!(color.alpha < 0.3);
    // Nobody knows where the other gate is going to be
    assert!(last.distance(end) > 200.0, "{last}, {end}");
}

#[test]
fn selected_ships_show_where_they_are_going() {
    let mut app = create_app_with_everything();
    let ship = find_by_name(&mut app, "Transport");
    let station = find_by_name(&mut app, "Station");
    let sector = sector_of(&app, ship);
    let position = Vec2::new(-100.0, -100.0);
    let tasks = [
        move_to(sector, position).into(),
        TaskKind::from(MoveToEntity {
            target: TypedEntity::Station(station.into()),
            stop_at_target: true,
            desired_distance_to_target: 0.0,
        }),
    ];
    enqueue(&mut app, ship, tasks);
    app.update();
    assert!(drawn_points(&app, css::CORNFLOWER_BLUE).is_empty());

    app.world_mut().entity_mut(ship).insert(EntityIsSelected {});
    app.update();
    let lines = drawn_points(&app, css::CORNFLOWER_BLUE);
    let sector_center = get::<Sector>(&app, sector).world_pos;
    let expected = [
        position_on_screen(&app, ship),
        sector_center + position,
        sector_center + position,
        position_on_screen(&app, station),
    ];
    // Everything after that is the handle of the waypoint
    assert!(expected.len() <= lines.len());
    for (expected, actual) in expected.into_iter().zip(lines) {
        assert_close(expected, actual);
    }
}

#[rstest]
#[case::normal_monitor(1.0)]
#[case::high_resolution_monitor(2.0)]
#[case::scaled_desktop(1.5)]
fn waypoints_have_a_handle(#[case] scale_factor: f32) {
    let mut app = create_app_with_everything();
    app.world_mut().spawn(Window {
        resolution: WindowResolution::default().with_scale_factor_override(scale_factor),
        ..Default::default()
    });
    let ship = find_by_name(&mut app, "Transport");
    let sector = sector_of(&app, ship);
    let sector_center = get::<Sector>(&app, sector).world_pos;
    let position = sector_center + Vec2::new(-100.0, -100.0);
    let task = move_to(sector, position - sector_center);
    enqueue(&mut app, ship, [task.into()]);
    app.world_mut().entity_mut(ship).insert(EntityIsSelected {});
    app.update();

    let points = drawn_points(&app, css::CORNFLOWER_BLUE);
    let (line, handle) = points.split_at(2);
    assert_close(position_on_screen(&app, ship), line[0]);
    assert_close(position, line[1]);
    // Bevy draws lines with a width of physical pixels
    assert!(is_filled_hexagon(handle, position, 6.0, 4.0 / scale_factor));
}

#[test]
fn waypoints_can_be_dragged() {
    let mut app = create_app_with_everything();
    let ship = find_by_name(&mut app, "Transport");
    let sector = sector_of(&app, ship);
    let sector_center = get::<Sector>(&app, sector).world_pos;
    let position = Vec2::new(-100.0, -100.0);
    enqueue(&mut app, ship, [move_to(sector, position).into()]);
    app.world_mut().entity_mut(ship).insert(EntityIsSelected {});
    app.update();
    assert!(drawn_points(&app, css::WHITE).is_empty());

    let is_highlighted = |app: &App, position: Vec2| {
        is_filled_hexagon(&drawn_points(app, css::WHITE), position, 6.0, 4.0)
    };
    point_at(&mut app, RIGHT_SECTOR, position);
    assert!(is_highlighted(&app, sector_center + position));

    // The line follows the handle, even though the ship doesn't know about it yet.
    app.world_mut().write_message(MouseButtonInput {
        button: MouseButton::Left,
        state: ButtonState::Pressed,
        window: Entity::PLACEHOLDER,
    });
    app.update();
    let position = Vec2::new(0.0, 200.0);
    point_at(&mut app, RIGHT_SECTOR, position);
    assert!(is_highlighted(&app, sector_center + position));
    let line = drawn_points(&app, css::CORNFLOWER_BLUE);
    assert_eq!(2, line.len());
    assert_close(position_on_screen(&app, ship), line[0]);
    assert_close(sector_center + position, line[1]);
}

#[test]
fn selected_entities_show_their_orbit() {
    let mut app = create_app_with_everything();
    let planet = single::<Planet>(&mut app);
    let radius = get::<ConstantOrbit>(&app, planet).radius();
    let sector_center = get::<Sector>(&app, sector_of(&app, planet)).world_pos;
    assert!(drawn_points(&app, constants::colors::ORBIT_PREVIEW_COLOR).is_empty());

    app.world_mut()
        .entity_mut(planet)
        .insert(EntityIsSelected {});
    app.update();

    let circle = drawn_points(&app, constants::colors::ORBIT_PREVIEW_COLOR);
    assert!(circle.len() > 32);
    for point in circle {
        assert!((point.distance(sector_center) - radius).abs() < 0.1);
    }
}

#[test]
fn movement_is_interpolated_between_ticks() {
    #[derive(Component)]
    struct IsStopped;

    fn move_ships(mut ships: Query<&mut SectorPosition, (With<Ship>, Without<IsStopped>)>) {
        for mut position in &mut ships {
            position.local_position.x += 10.0;
        }
    }

    let mut app = create_app_with_everything();
    app.add_systems(FixedUpdate, move_ships);
    app.insert_resource(Time::<Fixed>::from_hz(constants::TICKS_PER_SECOND));
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        0.25 / constants::TICKS_PER_SECOND,
    )));
    run_ticks(&mut app, 8);

    // There's no camera, but only visible entities receive smooth movement
    let ship = find_by_name(&mut app, "Transport");
    app.world_mut()
        .entity_mut(ship)
        .insert(ViewVisibility::VISIBLE);
    app.update();

    let mut previous = get::<Transform>(&app, ship).translation.x;
    let mut check_movement = |app: &App, expected: f32| {
        let current = get::<Transform>(app, ship).translation.x;
        let distance = current - previous;
        assert!((distance - expected).abs() < 0.01, "{distance}");
        previous = current;
    };
    for _ in 0..8 {
        app.update();
        check_movement(&app, 2.5);
    }

    // Nobody should notice that the position is relative to something else from now on
    let left_sector = SectorEntity::from(find_sector(&mut app, LEFT_SECTOR));
    let position = position_of(&app, ship);
    assert_ne!(left_sector, position.sector);
    let offset = get::<Sector>(&app, position.sector.into())
        .offset_from(get::<Sector>(&app, left_sector.into()));
    *app.world_mut().get_mut(ship).unwrap() =
        SectorPosition::new(left_sector, position.local_position + offset);
    for _ in 0..8 {
        app.update();
        check_movement(&app, 2.5);
    }

    // It takes one more tick until there's nothing left to interpolate
    app.world_mut().entity_mut(ship).insert(IsStopped);
    for _ in 0..8 {
        app.update();
    }
    let transform = get::<Transform>(&app, ship).translation.x;
    let position = position_of(&app, ship).local_position.x;
    assert_eq!(position, transform);
    for _ in 0..8 {
        app.update();
        assert_eq!(position, get::<Transform>(&app, ship).translation.x);
    }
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
    app.update();
}

/// Whether all of these points are on a circle, and there are enough of them to draw one.
fn is_circle(points: &[Vec2], center: Vec2, radius: f32) -> bool {
    points.len() > 30
        && points
            .iter()
            .all(|x| (x.distance(center) - radius).abs() < 0.1)
}

/// Whether these lines fill a hexagon with a corner at the top, without any gaps and without leaving it.
fn is_filled_hexagon(points: &[Vec2], center: Vec2, radius: f32, line_width: f32) -> bool {
    let (lines, []) = points.as_chunks::<2>() else {
        return false;
    };
    let is_covered = |x: Vec2| {
        lines.iter().any(|[from, to]| {
            let direction = (to - from).normalize();
            let (along, across) = ((x - from).dot(direction), (x - from).perp_dot(direction));
            (0.0..=from.distance(*to)).contains(&along) && across.abs() <= line_width / 2.0
        })
    };

    let samples = (-20..=20).flat_map(|x| (-20..=20).map(move |y| Vec2::new(x as f32, y as f32)));
    let mut samples = samples.map(|x| x / 20.0 * 1.5 * radius);
    samples.all(|x| {
        // How far it is to the closest edge, relative to the distance between the edges and the center
        let distance = [0.0, 60.0, 120.0]
            .map(|angle: f32| x.dot(Vec2::from_angle(angle.to_radians())).abs())
            .into_iter()
            .fold(0.0, f32::max)
            / (radius * 0.866);
        // It doesn't matter what happens right at the edge
        (0.98..1.02).contains(&distance) || is_covered(center + x) == (distance < 1.0)
    })
}

#[test]
fn new_stations_have_a_preview() {
    const VALID: Color = constants::colors::VALID_PREVIEW_COLOR;
    const INVALID: Color = constants::colors::INVALID_PREVIEW_COLOR;
    const NAME: &str = "Construction Site Preview";

    let mut app = create_app_with_everything();
    let set_mode = |app: &mut App, mode| {
        app.world_mut()
            .resource_mut::<NextState<ConstructionMode>>()
            .set(mode);
        app.update();
    };
    let center_of = |app: &mut App, coordinates| {
        let sector = find_sector(app, coordinates);
        get::<Sector>(app, sector).world_pos
    };

    // It's invisible for as long as the mouse is outside the window
    set_mode(&mut app, ConstructionMode::On);
    let preview = find_by_name(&mut app, NAME);
    assert_eq!(&Visibility::Hidden, get::<Visibility>(&app, preview));

    let center = center_of(&mut app, RIGHT_SECTOR);
    let position = Vec2::new(150.0, -100.0);
    point_at(&mut app, RIGHT_SECTOR, position);
    assert_eq!(&Visibility::Visible, get::<Visibility>(&app, preview));
    assert_eq!(VALID, get::<Sprite>(&app, preview).color);
    assert_eq!(center + position, position_on_screen(&app, preview));
    assert!(is_circle(
        &drawn_points(&app, VALID),
        center + position,
        constants::MINIMUM_DISTANCE_BETWEEN_STATIONS
    ));

    // Too close to the station, so there's another circle around that one.
    let station = Vec2::new(0.0, 100.0);
    let position = Vec2::new(0.0, 50.0);
    point_at(&mut app, RIGHT_SECTOR, position);
    assert_eq!(INVALID, get::<Sprite>(&app, preview).color);
    assert!(drawn_points(&app, VALID).is_empty());
    let (around_station, around_preview): (Vec<_>, Vec<_>) = drawn_points(&app, INVALID)
        .into_iter()
        .partition(|x| x.distance(center + station) < SelectableEntity::Station.radius() + 1.0);
    assert!(is_circle(
        &around_station,
        center + station,
        SelectableEntity::Station.radius()
    ));
    assert!(is_circle(
        &around_preview,
        center + position,
        constants::MINIMUM_DISTANCE_BETWEEN_STATIONS
    ));
    assert!(drawn_points(&app, constants::colors::ORBIT_PREVIEW_COLOR).is_empty());

    // It would orbit the star, together with the planet that's already there.
    let center = center_of(&mut app, LEFT_SECTOR);
    point_at(&mut app, LEFT_SECTOR, Vec2::new(-120.0, 0.0));
    let orbits = drawn_points(&app, constants::colors::ORBIT_PREVIEW_COLOR);
    for radius in [100.0, 100.0 + constants::MINIMUM_DISTANCE_BETWEEN_STATIONS] {
        let orbit: Vec<_> = orbits
            .iter()
            .copied()
            .filter(|x| (x.distance(center) - radius).abs() < 1.0)
            .collect();
        assert!(is_circle(&orbit, center, radius));
    }

    set_mode(&mut app, ConstructionMode::Off);
    let mut names = app.world_mut().query::<&Name>();
    assert!(names.iter(app.world()).all(|x| x.as_str() != NAME));
}

fn zoom_out(app: &mut App, steps: f32) {
    let mut windows = app.world_mut().query::<&Window>();
    if windows.iter(app.world()).next().is_none() {
        app.world_mut().spawn(Window::default());
    }
    app.world_mut().write_message(MouseWheel {
        unit: MouseScrollUnit::Line,
        x: 0.0,
        y: -steps,
        window: Entity::PLACEHOLDER,
        phase: TouchPhase::Moved,
    });
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut before = 0.0;
    loop {
        app.update();
        let camera = single::<MainCamera>(app);
        let Projection::Orthographic(projection) = get::<Projection>(app, camera) else {
            panic!("It's a 2D game");
        };
        if (projection.scale - before).abs() < 0.0001 && projection.scale != 1.0 {
            return;
        }
        before = projection.scale;
        assert!(Instant::now() < deadline);
    }
}

/// The hexagon in front of a sector.
fn cover_of(app: &mut App, sector: Hex) -> Entity {
    let sector = find_sector(app, sector);
    let mut children = get::<Children>(app, sector).iter();
    *children
        .find(|x| app.world().get::<Mesh2d>(**x).is_some())
        .expect("It's covered")
}

#[test]
fn only_the_overview_is_visible_from_far_away() {
    let mut app = create_app_with_everything();
    app.update();
    let camera = single::<MainCamera>(&mut app);
    let is_visible = |app: &App, entity: Entity| {
        let layers = app.world().get::<RenderLayers>(entity);
        let layers = layers.cloned().unwrap_or_default();
        layers.intersects(get::<RenderLayers>(app, camera))
    };
    let station = single::<Station>(&mut app);
    assert!(is_visible(&app, station));

    zoom_out(&mut app, 10.0);
    let cover = cover_of(&mut app, RIGHT_SECTOR);
    assert!(!is_visible(&app, station));
    assert!(is_visible(&app, cover));

    zoom_out(&mut app, -9.0);
    assert!(is_visible(&app, station));
    assert!(!is_visible(&app, cover));
}

#[test]
fn sectors_have_the_color_of_their_owner_in_the_overview() {
    let mut app = create_app_with_everything();
    zoom_out(&mut app, 20.0);
    let color_of = |app: &mut App, sector| {
        let cover = cover_of(app, sector);
        let material = get::<MeshMaterial2d<ColorMaterial>>(app, cover).0.clone();
        let materials = app.world().resource::<Assets<ColorMaterial>>();
        materials.get(&material).unwrap().color
    };
    let owned = color_of(&mut app, LEFT_SECTOR);
    assert_eq!(owned, color_of(&mut app, RIGHT_SECTOR));
    assert_eq!(1.0, owned.alpha());

    change_owner(&mut app, RIGHT_SECTOR, None);
    app.update();
    assert_eq!(owned, color_of(&mut app, LEFT_SECTOR));
    assert_ne!(owned, color_of(&mut app, RIGHT_SECTOR));
}

#[test]
fn every_ship_is_a_dot_in_the_overview() {
    let mut app = create_app_with_everything();
    let [transport, miner] = ["Transport", "Miner"].map(|x| find_by_name(&mut app, x));
    let dots = |app: &App| {
        let dots = app.world().resource::<ShipDots>().positions();
        dots.collect::<Vec<_>>()
    };
    app.update();
    assert!(dots(&app).is_empty());

    zoom_out(&mut app, 10.0);
    let mut expected = [transport, miner].map(|x| position_on_screen(&app, x));
    let mut actual: Vec<_> = dots(&app).into_iter().map(|x| x.0).collect();
    expected.sort_by(|a, b| a.x.total_cmp(&b.x));
    actual.sort_by(|a, b| a.x.total_cmp(&b.x));
    assert_eq!(expected.len(), actual.len());
    for (expected, actual) in expected.into_iter().zip(actual) {
        assert_close(expected, actual);
    }

    // Selected ships are in front of all the others
    for (ship, other) in [(transport, miner), (miner, transport)] {
        app.world_mut().entity_mut(ship).insert(EntityIsSelected {});
        (app.world_mut().entity_mut(other)).remove::<EntityIsSelected>();
        app.update();
        let dots = dots(&app);
        assert_eq!(
            vec![false, true],
            dots.iter().map(|x| x.1).collect::<Vec<_>>()
        );
        assert_close(position_on_screen(&app, ship), dots[1].0);
    }
}

#[test]
fn fights_shake_their_sector() {
    let mut app = create_app_with_everything();
    let shooter = single::<Station>(&mut app);
    let hit_at = *get::<SectorPosition>(&app, shooter);
    // Returns how far both sectors move while there's a fight in the right one
    let shake = |app: &mut App, damage: u32| {
        let mut distances = [0.0_f32; 2];
        for _ in 0..30 {
            app.world_mut().write_message(ShotWasFiredEvent {
                shooter: TypedEntity::Station(shooter.into()),
                slot: 0,
                kind: GunKind::Beam,
                size: ShipSize::S,
                damage,
                hit_at,
            });
            app.update();
            for (sector, distance) in [LEFT_SECTOR, RIGHT_SECTOR].iter().zip(&mut distances) {
                let cover = cover_of(app, *sector);
                let offset = position_on_screen(app, cover).length();
                *distance = distance.max(offset);
                // The outline has to stay where the hexagon is
                let outline = outline_and_transform_of(app, *sector).1;
                assert_eq!(offset, outline.translation.truncate().length());
            }
        }
        distances
    };

    // Sectors aren't covered before that
    app.update();
    let [left, close] = shake(&mut app, 20);
    assert_eq!(0.0, left);
    assert!(close > 0.0);

    zoom_out(&mut app, 10.0);
    let [left, small] = shake(&mut app, 20);
    assert_eq!(0.0, left);
    // It's the same on the screen, and not in world space
    assert!(small > close);
    let [left, large] = shake(&mut app, 100_000);
    assert_eq!(0.0, left);
    assert!(large > 1.5 * small, "{small}, {large}");
}
