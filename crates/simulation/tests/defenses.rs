//! Stations and colonies which are able to defend themselves.

use bevy::math::Vec2;
use bevy::prelude::{App, Entity};
use common::commands::{
    ChangeModulesCommand, DestroyShipCommand, DestroyStationCommand, TearDownModuleCommand,
};
use common::components::task_kind::TaskKind;
use common::components::{Guns, Health, InSector, Owner, Ship, Station, StationExtensions};
use common::session_data::{ShipConfigId, Wars};
use common::simulation_time::SimulationTimestamp;
use common::types::module_plan::ModuleChanges;
use common::types::persistent_entity_id::{PersistentCelestialId, PersistentFactionId};
use common::types::sector_position::SectorPosition;
use economy::{BuyOrders, TradeOrder};
use game_data::{
    AMMUNITION_ITEM_ID, ConstructableModuleId, DefenseModuleId, IRON_ORE_ITEM_ID, PlanetBuildingId,
};
use persistence::data::ShipBehaviorSaveData::{Guard, HoldPosition};
use persistence::data::{CelestialKindSaveData, InventorySaveData};
use rstest::rstest;
use ship_ai::ShipAiPlugin;
use simulation::plugin::SimulationPlugin;
use test_utils::helpers::*;
use test_utils::test_app::{TestApp, add_ship_template};
use universe_builder::celestial_builder::SectorCelestialBuilder;

const BEAMS: DefenseModuleId = DefenseModuleId::from_name("beam_defense_module_t1");
const KINETIC: DefenseModuleId = DefenseModuleId::from_name("kinetic_defense_module_t1");
const BEAMS_ON_PLANETS: PlanetBuildingId = PlanetBuildingId::from_name("beam_defense");
const STORAGE_ON_PLANETS: PlanetBuildingId = PlanetBuildingId::from_name("storage");

/// Sectors aren't that large, so everything else is on the other side.
const STATION: Vec2 = Vec2::new(-300.0, 0.0);
const PLANET: Vec2 = Vec2::new(0.0, -400.0);

const UNARMED: &[&str] = &["large_transport"];
const TURRET: &[&str] = &["large_transport", "kinetic_gun"];

struct Setup {
    universe: TestApp,
    us: PersistentFactionId,
    them: PersistentFactionId,
    planet: PersistentCelestialId,
}

/// The sector belongs to us, and there's enough energy.
fn setup() -> Setup {
    let mut universe = TestApp::default().with_one_tick_per_update();
    universe.add_plugins((SimulationPlugin, ShipAiPlugin));
    let [us, them] = [(); 2].map(|_| PersistentFactionId::next());
    let ores = vec![IRON_ORE_ITEM_ID];
    let kind = CelestialKindSaveData::Terrestrial { ores };
    let planet = SectorCelestialBuilder::new(kind, PLANET);
    let id = planet.id;
    let sector = universe.sectors.add(LEFT_SECTOR);
    sector
        .with_owner(us)
        .with_energy_cells(1_000_000)
        .with_celestial(planet);
    universe.sectors.add(RIGHT_SECTOR);
    universe.gate_pairs.add(left(0.0, 450.0), right(0.0, 450.0));
    Setup {
        universe,
        us,
        them,
        planet: id,
    }
}

impl Setup {
    fn add_ship(
        &mut self,
        name: &str,
        owner: PersistentFactionId,
        ship: &'static [&str],
        position: Vec2,
        is_guard: bool,
    ) {
        let id = ShipConfigId::from_name(&ship.join(" "));
        let behavior = if is_guard { Guard } else { HoldPosition };
        let ships = &mut self.universe.ships;
        let position = left(position.x, position.y);
        let new_ship = ships.add(id, position, 0.0, name, behavior, owner);
        new_ship.inventory.items = vec![(AMMUNITION_ITEM_ID, 100)];
        self.universe = std::mem::take(&mut self.universe)
            .with_setup(move |app| add_ship_template(app, id, owner, ship, 100));
    }

    fn add_station(&mut self, modules: &[DefenseModuleId], ammunition: u32) {
        let stations = &mut self.universe.stations;
        let station = stations.add(left(STATION.x, STATION.y), "Station", self.us);
        station.with_basic_modules();
        for module in modules {
            station.with_defense(1, *module);
        }
        station.inventory = Some(InventorySaveData {
            items: vec![(AMMUNITION_ITEM_ID, ammunition)],
        });
    }

    fn add_colony(&mut self, owner: PersistentFactionId, buildings: &[PlanetBuildingId]) {
        let stations = &mut self.universe.stations;
        let colony = stations.add(left(PLANET.x, PLANET.y), "Colony", owner);
        colony.with_colony(self.planet);
        for building in buildings {
            colony.with_buildings(1, *building);
        }
        colony.inventory = Some(InventorySaveData::default());
    }

    fn build(self) -> App {
        let Setup {
            universe, us, them, ..
        } = self;
        let mut app = universe.build();
        app.world_mut().resource_mut::<Wars>().start(us, them);
        app
    }
}

fn has_been_hit(app: &App, entity: Entity) -> bool {
    get::<Health>(app, entity).last_hit() != SimulationTimestamp::MIN
}

fn create_app(modules: &[DefenseModuleId], ammunition: u32, distance: f32) -> (App, [Entity; 2]) {
    let mut setup = setup();
    setup.add_station(modules, ammunition);
    let them = setup.them;
    setup.add_ship("Target", them, UNARMED, STATION + Vec2::X * distance, false);
    let mut app = setup.build();
    let entities = ["Station", "Target"].map(|x| find_by_name(&mut app, x));
    (app, entities)
}

#[rstest]
#[case::beams(&[BEAMS], 0, 600.0, true)]
#[case::beams_out_of_range(&[BEAMS], 0, 700.0, false)]
#[case::kinetic(&[KINETIC], 100, 200.0, true)]
#[case::kinetic_out_of_range(&[KINETIC], 100, 600.0, false)]
#[case::no_ammunition(&[KINETIC], 0, 200.0, false)]
#[case::both(&[BEAMS, KINETIC], 0, 200.0, true)]
#[case::unarmed(&[], 100, 200.0, false)]
fn turrets_fire_at_enemies_in_range(
    #[case] modules: &[DefenseModuleId],
    #[case] ammunition: u32,
    #[case] distance: f32,
    #[case] expected: bool,
) {
    let (mut app, [_, target]) = create_app(modules, ammunition, distance);
    run_ticks(&mut app, 5);
    assert_eq!(expected, has_been_hit(&app, target));
}

#[test]
fn turrets_do_not_fire_in_peace() {
    let (mut app, [_, target]) = create_app(&[BEAMS], 0, 100.0);
    app.insert_resource(Wars::default());
    run_ticks(&mut app, 20);
    assert!(!has_been_hit(&app, target));
}

/// So starving the generator is another way to win.
#[test]
fn turrets_need_power() {
    let (mut app, [_, target]) = create_app(&[BEAMS], 0, 100.0);
    let sector = find_sector(&mut app, LEFT_SECTOR);
    app.world_mut().entity_mut(sector).remove::<Owner>();
    run_ticks(&mut app, 20);
    assert!(!has_been_hit(&app, target));
}

#[test]
fn turrets_destroy_ships() {
    let (mut app, [_, target]) = create_app(&[BEAMS], 0, 100.0);
    run_until(&mut app, 2_000, "the ship to be destroyed", |app| {
        app.world().get_entity(target).is_err()
    });
}

#[test]
fn stations_buy_ammunition_for_their_turrets() {
    let ammunition_order = |app: &App, station| {
        let orders = get::<BuyOrders>(app, station).orders();
        orders.get(&AMMUNITION_ITEM_ID).map(|x| x.amount)
    };
    let (app, [station, _]) = create_app(&[BEAMS], 0, 100.0);
    assert_eq!(None, ammunition_order(&app, station));

    // Far more than they could ever need, so there's still something to buy
    let (mut app, [station, target]) = create_app(&[KINETIC], 1_000, 100.0);
    let before = ammunition_order(&app, station).unwrap();
    run_until(&mut app, 10, "a hit", |app| has_been_hit(app, target));
    run_ticks(&mut app, 2);
    let used = 1_000 - stored(&app, station, AMMUNITION_ITEM_ID);
    // Six small and three medium ones
    assert_eq!(6 + 3 * 3, used);
    assert_eq!(before + used, ammunition_order(&app, station).unwrap());
}

#[test]
fn turrets_belong_to_their_modules() {
    let (mut app, [station, _]) = create_app(&[BEAMS, KINETIC], 0, 700.0);
    let amount = |app: &App| {
        let guns = app.world().get::<Guns>(station);
        guns.map_or(0, |x| x.iter().count())
    };
    assert_eq!(18, amount(&app));
    for (module, expected) in [(KINETIC, 9), (BEAMS, 0)] {
        app.world_mut().write_message(TearDownModuleCommand {
            station: station.into(),
            module: ConstructableModuleId::DefenseModule(module),
        });
        run_ticks(&mut app, 1);
        assert_eq!(expected, amount(&app));
    }
    let extensions = get::<StationExtensions>(&app, station);
    assert!(extensions.defense_modules.is_empty());
}

#[rstest]
#[case::armed(&[BEAMS_ON_PLANETS], true)]
#[case::unarmed(&[STORAGE_ON_PLANETS], false)]
fn planets_defend_themselves(#[case] buildings: &[PlanetBuildingId], #[case] expected: bool) {
    let mut setup = setup();
    setup.add_colony(setup.us, buildings);
    let them = setup.them;
    setup.add_ship("Target", them, UNARMED, PLANET + Vec2::X * 300.0, false);
    let mut app = setup.build();
    let target = find_by_name(&mut app, "Target");
    run_ticks(&mut app, 20);
    assert_eq!(expected, has_been_hit(&app, target));
}

#[test]
fn colonies_build_turrets() {
    let mut setup = setup();
    setup.add_colony(setup.us, &[]);
    let mut app = setup.build();
    let colony = find_by_name(&mut app, "Colony");
    let building = ConstructableModuleId::PlanetBuilding(BEAMS_ON_PLANETS);
    app.world_mut().write_message(ChangeModulesCommand {
        station: colony.into(),
        changes: ModuleChanges {
            amounts: [(building, 1)].into(),
            build_order: Vec::new(),
            cancelled: Default::default(),
        },
    });
    run_ticks(&mut app, 2);
    assert!(app.world().get::<Guns>(colony).is_none());
    let site = get::<Station>(&app, colony).construction_site.unwrap();
    let materials = get::<BuyOrders>(&app, site.into()).orders();
    let materials: Vec<_> = materials.iter().map(|(x, y)| (*x, y.amount)).collect();
    for (item, amount) in materials {
        give(&mut app, site.into(), item, amount);
    }
    run_until(&mut app, 10_000, "the building to be finished", |app| {
        app.world().get::<Guns>(colony).is_some()
    });
    let guns = get::<Guns>(&app, colony);
    assert_eq!(11, guns.iter().count());
}

#[test]
fn guards_attack_ships_before_stations() {
    let mut setup = setup();
    setup.add_station(&[], 0);
    setup.add_colony(setup.us, &[]);
    let (us, them) = (setup.us, setup.them);
    setup.add_ship("Guard", them, TURRET, Vec2::new(-100.0, 0.0), true);
    setup.add_ship("Visitor", us, UNARMED, Vec2::ZERO, false);
    let visitor = setup.universe.ships.last_mut().unwrap();
    visitor.position = right(0.0, 0.0);
    let mut app = setup.build();
    let [guard, station, colony, visitor] =
        ["Guard", "Station", "Colony", "Visitor"].map(|x| find_by_name(&mut app, x));
    let target_of = |app: &App| match active_task(app, guard) {
        Some(TaskKind::Attack { data }) => Some(Entity::from(data.target)),
        _ => None,
    };
    // There's nobody else, and it's the closest one
    run_until(&mut app, 100, "an attack", |app| target_of(app).is_some());
    assert_eq!(Some(station), target_of(&app));

    // Somebody comes to help
    let sector = find_sector(&mut app, LEFT_SECTOR).into();
    let local_position = Vec2::new(200.0, 0.0);
    app.world_mut().entity_mut(visitor).insert((
        SectorPosition {
            sector,
            local_position,
        },
        InSector::<Ship>::new(sector),
    ));
    run_until(&mut app, 100, "another target", |app| {
        target_of(app) == Some(visitor)
    });

    app.world_mut().write_message(DestroyShipCommand {
        ship: visitor.into(),
    });
    run_until(&mut app, 100, "the old target", |app| {
        target_of(app) == Some(station)
    });
    app.world_mut().write_message(DestroyStationCommand {
        station: station.into(),
    });
    run_until(&mut app, 100, "the last target", |app| {
        target_of(app) == Some(colony)
    });
}
