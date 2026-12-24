//! Everything that's spawned by the simulation should receive the right graphics, without the simulation knowing about it.

use bevy::asset::{AssetApp, AssetPlugin, AssetServer, Assets};
use bevy::color::Alpha;
use bevy::image::Image;
use bevy::prelude::{
    App, Children, Color, Entity, Fixed, FixedUpdate, Handle, Query, Sprite, Time, Transform, Vec2,
    ViewVisibility, Visibility, With,
};
use bevy::time::TimeUpdateStrategy;
use common::components::{
    Asteroid, ConstructionSite, DespawningAsteroid, Faction, Gate, IsDocked, SelectableEntity,
    Ship, Station,
};
use common::constants;
use common::session_data::ship_configs::{
    MOCK_MINING_SHIP_CONFIG_ID, MOCK_TRANSPORT_SHIP_CONFIG_ID,
};
use common::simulation_time::SimulationTimestamp;
use common::simulation_transform::{SimulationScale, SimulationTransform};
use common::types::entity_id_map::FactionIdMap;
use common::types::entity_wrappers::TypedEntity;
use common::types::persistent_entity_id::{PersistentAsteroidId, PersistentFactionId};
use game_data::{
    ConstructableModuleId, IRON_ASTEROID_ID, IRON_ORE_ITEM_ID, MOCK_SHIPYARD_MODULE_ID,
    REFINED_METALS_PRODUCTION_MODULE_ID, SILICA_ITEM_ID,
};
use graphics::{GraphicsPlugin, SpriteHandles, z_layers};
use persistence::data::{CelestialKindSaveData, ShipBehaviorSaveData};
use player_input::EntityIsSelected;
use rstest::rstest;
use std::path::PathBuf;
use std::time::Duration;
use test_utils::helpers::*;
use test_utils::test_app::TestApp;
use universe_builder::celestial_builder::SectorCelestialBuilder;
use universe_builder::station_builder::IndividualStationBuilder;

type Builder = IndividualStationBuilder;

const METAL_PRODUCTION: ConstructableModuleId =
    ConstructableModuleId::ProductionModule(REFINED_METALS_PRODUCTION_MODULE_ID);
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
            app.add_plugins(GraphicsPlugin { asset_directory });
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
            CelestialKindSaveData::Terrestrial,
            Vec2::new(100.0, 0.0),
        ))
        .with_celestial(SectorCelestialBuilder::new(
            CelestialKindSaveData::GasGiant {
                resources: Vec::new(),
            },
            Vec2::new(0.0, 100.0),
        ));
    app.sectors.add(RIGHT_SECTOR);
    app.gate_pairs.add(left(200.0, 0.0), right(-200.0, 0.0));
    app.stations
        .add(right(0.0, 100.0), "Station", faction)
        .with_basic_modules()
        .with_construction_site(
            vec![ConstructableModuleId::ProductionModule(
                REFINED_METALS_PRODUCTION_MODULE_ID,
            )],
            0.0,
        );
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

    let mut found = 0;
    for (entity, selectable) in app
        .world_mut()
        .query::<(Entity, &SelectableEntity)>()
        .iter(app.world())
    {
        let (image, z_layer, color) = match selectable {
            SelectableEntity::Asteroid(_) => (
                "sprites/asteroids/iron_asteroid.png",
                z_layers::ASTEROID,
                Color::linear_rgb(1.0, 1.0, 1.0),
            ),
            SelectableEntity::Gate => ("sprites/gate.png", z_layers::GATE, Color::WHITE),
            SelectableEntity::Celestial => (
                "sprites/planet.png",
                z_layers::PLANET_AND_STARS,
                Color::WHITE,
            ),
            SelectableEntity::Ship(id) if *id == MOCK_MINING_SHIP_CONFIG_ID => {
                ("sprites/ships/ship_fighter.png", z_layers::SHIP, faction)
            }
            SelectableEntity::Ship(_) => {
                ("sprites/ships/ship_civilian.png", z_layers::SHIP, faction)
            }
            SelectableEntity::Star => {
                ("sprites/star.png", z_layers::PLANET_AND_STARS, Color::WHITE)
            }
            SelectableEntity::Station => ("sprites/station.png", z_layers::STATION, faction),
        };
        assert_eq!(image, image_of(&app, entity));
        assert_eq!(color, get::<Sprite>(&app, entity).color);
        assert_transform_matches_simulation(&app, entity, z_layer);
        found += 1;
    }
    // Asteroid, star, planet, gas giant, station, two gates and two ships
    assert_eq!(9, found);

    let site = single::<ConstructionSite>(&mut app);
    assert_eq!("sprites/construction_site.png", image_of(&app, site));
    assert_transform_matches_simulation(&app, site, z_layers::BUILD_SITE);
}

fn assert_transform_matches_simulation(app: &App, entity: Entity, z_layer: f32) {
    let expected = get::<SimulationTransform>(app, entity);
    let transform = get::<Transform>(app, entity);

    assert_eq!(expected.translation.extend(z_layer), transform.translation);
    let rotation = transform.rotation.to_euler(bevy::math::EulerRot::XYZ).2;
    assert!((rotation - expected.rotation.as_radians()).abs() < 0.001);
    let scale = get::<SimulationScale>(app, entity).scale;
    assert!((scale - transform.scale.x).abs() < 0.001);
}

#[rstest]
#[case::nothing(|_: &mut Builder| {}, "sprites/items/unknown.png")]
#[case::sold_item(
    |x: &mut Builder| { x.with_sells(vec![SILICA_ITEM_ID]); },
    "sprites/items/silica.png"
)]
#[case::only_buying(
    |x: &mut Builder| { x.with_buys(vec![SILICA_ITEM_ID]); },
    "sprites/items/unknown.png"
)]
#[case::shipyard(
    |x: &mut Builder| { x.with_shipyard(1, MOCK_SHIPYARD_MODULE_ID); },
    "sprites/ships/ship_fighter.png"
)]
#[case::planned_modules(
    |x: &mut Builder| { x.with_construction_site(vec![METAL_PRODUCTION], 0.0); },
    "sprites/items/refined_metals.png"
)]
#[case::current_sales_are_more_important_than_planned_ones(
    |x: &mut Builder| {
        x.with_sells(vec![IRON_ORE_ITEM_ID])
            .with_construction_site(vec![METAL_PRODUCTION], 0.0);
    },
    "sprites/items/iron_ore.png"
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

#[test]
fn selected_entities_are_highlighted() {
    let mut app = create_app_with_everything();
    let gates: Vec<_> = app
        .world_mut()
        .query_filtered::<Entity, With<Gate>>()
        .iter(app.world())
        .collect();
    let sprites = app.world().resource::<SpriteHandles>().gate.clone();

    app.world_mut()
        .entity_mut(gates[0])
        .insert(EntityIsSelected {});
    app.update();
    assert_eq!(sprites.selected, get::<Sprite>(&app, gates[0]).image);
    assert_eq!(sprites.default, get::<Sprite>(&app, gates[1]).image);

    app.world_mut()
        .entity_mut(gates[0])
        .remove::<EntityIsSelected>();
    app.update();
    assert_eq!(sprites.default, get::<Sprite>(&app, gates[0]).image);
}

/// The highlighted versions are generated by us, and nobody would notice missing files until they select something.
#[test]
fn highlighted_images_are_generated_for_everything() {
    let app = create_app_with_everything();
    let sprites = app.world().resource::<SpriteHandles>();
    let images = app.world().resource::<Assets<Image>>();

    let selectables = [
        &sprites.gate,
        &sprites.planet,
        &sprites.star,
        &sprites.station,
    ];
    for sprite in selectables
        .into_iter()
        .chain(sprites.asteroids.values())
        .chain(sprites.ship_hulls.values())
    {
        assert!(images.get(&sprite.selected).is_some());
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
            SimulationTransform::from_translation(Vec2::ZERO),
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
fn movement_is_interpolated_between_ticks() {
    fn move_ships(mut ships: Query<&mut SimulationTransform, With<Ship>>) {
        for mut transform in &mut ships {
            transform.translation.x += 10.0;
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
    for _ in 0..8 {
        app.update();
        let current = get::<Transform>(&app, ship).translation.x;
        assert!((current - previous - 2.5).abs() < 0.01);
        previous = current;
    }
}
