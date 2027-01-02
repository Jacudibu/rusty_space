//! Upgrades make the most out of a sector, for as long as somebody delivers their goods to the generator.

mod helpers;

use bevy::prelude::{App, Entity, Vec2, With};
use common::commands::{GeneratorUpgradeChange, TaskInsertionMode};
use common::components::celestials::{GasGiant, Planet};
use common::components::interaction_queue::InteractionQueue;
use common::components::{
    Asteroid, DockingBay, Generator, GeneratorUpgrades, Health, OnPlanet, Owner, Station,
    UpgradeState,
};
use common::session_data::ship_configs::{
    MOCK_CONSTRUCTION_SHIP_CONFIG_ID, MOCK_TRANSPORT_SHIP_CONFIG_ID,
};
use common::session_data::{ShipConfigId, Wars};
use common::simulation_time::SimulationTimestamp;
use common::types::celestial_mass::{CelestialMass, SolarMass};
use common::types::module_plan::ModuleChanges;
use common::types::persistent_entity_id::{PersistentAsteroidId, PersistentFactionId};
use common::types::ship_tasks::Attack;
use economy::{BuyOrders, TradeOrder};
use game_data::{
    COPPER_ASTEROID_ID, COPPER_ORE_ITEM_ID as COPPER, ConstructableModuleId,
    ENERGY_CELL_ITEM_ID as ENERGY_CELLS, GeneratorUpgradeId, HYDROGEN_ITEM_ID as HYDROGEN,
    IRON_ASTEROID_ID, IRON_ORE_ITEM_ID as IRON, ItemId, PlanetBuildingId,
    REFINED_METALS_PRODUCTION_MODULE_T0_ID, REFINED_METALS_RECIPE_T0_ID,
};
use helpers::*;
use persistence::data::{
    AsteroidSaveData, CelestialKindSaveData, InventorySaveData, ShipBehaviorSaveData,
};
use player_commands::{IssuedPlayerCommand, PlayerCommand};
use rstest::rstest;
use std::collections::BTreeMap;
use test_utils::test_app::{TestApp, add_ship_template};
use universe_builder::celestial_builder::SectorCelestialBuilder;
use universe_builder::sector_builder::{IndividualSectorBuilder, SectorAsteroidBuilder};

const fn upgrade(name: &str) -> GeneratorUpgradeId {
    GeneratorUpgradeId::from_name(name)
}
const DEFLECTOR: GeneratorUpgradeId = upgrade("asteroid_deflector");
const RICH_VEINS: GeneratorUpgradeId = upgrade("rich_veins");
const TRANSMUTATION: GeneratorUpgradeId = upgrade("transmutation");
const ORBITAL_LOCK: GeneratorUpgradeId = upgrade("orbital_lock");
const PLANETARY_ENGINEERING: GeneratorUpgradeId = upgrade("planetary_engineering");
const OVERDRIVE: GeneratorUpgradeId = upgrade("overdrive");
const DEEP_STORAGE: GeneratorUpgradeId = upgrade("deep_storage");
const SHIELD_HARMONICS: GeneratorUpgradeId = upgrade("shield_harmonics");
const WEAPON_AMPLIFIER: GeneratorUpgradeId = upgrade("weapon_amplifier");
const SLIPSTREAM: GeneratorUpgradeId = upgrade("slipstream");
const DOCKING_CONTROL: GeneratorUpgradeId = upgrade("docking_control");

const SHIELD_EMITTERS: ItemId = ItemId::from_name("shield_emitter_item");
const ENGINE_PARTS: ItemId = ItemId::from_name("engine_part_item");
const SUPERCONDUCTORS: ItemId = ItemId::from_name("superconductor_item");

const MINUTE: usize = 60 * 10;
const BUILDING: PlanetBuildingId = PlanetBuildingId::from_name("storage");

/// A sector with enough energy cells for a long time. Goods for upgrades only show up if a test delivers them.
struct TestUniverse {
    app: App,
    us: PersistentFactionId,
    them: PersistentFactionId,
}

impl TestUniverse {
    fn new(add_more: impl FnOnce(&mut TestApp, PersistentFactionId, PersistentFactionId)) -> Self {
        let [us, them] = [(); 2].map(|_| PersistentFactionId::next());
        let mut universe = create_test_app();
        add_more(&mut universe, us, them);
        let app = universe.build();
        Self { app, us, them }
    }

    /// There's a star, a gas giant, a colony with a spaceport, and a station with a forge.
    fn star_system() -> Self {
        Self::new(|universe, us, _| {
            let sun = CelestialMass::SolarMass(SolarMass::from_solar_mass(1, 0));
            let create = |kind, x| SectorCelestialBuilder::new(kind, Vec2::new(x, 0.0));
            let planet = create(
                CelestialKindSaveData::Terrestrial { ores: vec![IRON] },
                240.0,
            );
            let planet_id = planet.id;
            let resources = vec![HYDROGEN];
            add_sector(universe, us)
                .with_celestial(create(CelestialKindSaveData::Star, 0.0).with_mass(sun))
                .with_celestial(planet)
                .with_celestial(create(CelestialKindSaveData::GasGiant { resources }, 350.0));
            universe
                .stations
                .add(left(240.0, 0.0), "Colony", us)
                .with_colony(planet_id)
                .inventory = Some(Default::default());
            add_forge(universe, us);
            universe.add_ship(
                MOCK_CONSTRUCTION_SHIP_CONFIG_ID,
                left(0.0, 100.0),
                "Builder",
                ShipBehaviorSaveData::HoldPosition,
            );
        })
    }

    /// All of these asteroids leave the sector after a moment, and come back a bit later. Half of them are made of copper.
    fn asteroid_field() -> Self {
        Self::new(|universe, us, _| {
            let mut asteroids = SectorAsteroidBuilder::new();
            asteroids.asteroid_materials = vec![IRON, COPPER];
            for i in 0..40 {
                let (manifest_id, ore_item_id) = match i % 2 {
                    0 => (IRON_ASTEROID_ID, IRON),
                    _ => (COPPER_ASTEROID_ID, COPPER),
                };
                asteroids.live_asteroids.push(AsteroidSaveData {
                    id: PersistentAsteroidId::next(),
                    manifest_id,
                    ore_item_id,
                    ore_current: 100,
                    ore_max: 100,
                    position: Vec2::new(i as f32 * 20.0 - 400.0, 420.0),
                    rotation: 0.0,
                    velocity: Vec2::new(0.0, 20.0),
                    angular_velocity: 0.0,
                    lifetime: SimulationTimestamp::from(5_000),
                    origin: None,
                });
            }
            add_sector(universe, us).with_asteroids(asteroids);
        })
    }

    fn run(&mut self, ticks: usize) {
        run_ticks(&mut self.app, ticks);
    }

    fn generator(&mut self) -> Entity {
        single::<Generator>(&mut self.app)
    }

    fn upgrades(&mut self) -> GeneratorUpgrades {
        let generator = self.generator();
        get::<Generator>(&self.app, generator).upgrades.clone()
    }

    fn state_of(&mut self, id: GeneratorUpgradeId) -> UpgradeState {
        self.upgrades().get(&id).unwrap().state
    }

    fn change(&mut self, change: GeneratorUpgradeChange) {
        self.app.world_mut().write_message(IssuedPlayerCommand {
            faction: self.us,
            command: PlayerCommand::ChangeGeneratorUpgrades {
                sector: LEFT_SECTOR,
                change,
            },
        });
        self.run(2);
    }

    fn add(&mut self, upgrade: GeneratorUpgradeId, ore: Option<ItemId>) {
        let before = self.upgrades().amount();
        self.change(GeneratorUpgradeChange::Add { upgrade, ore });
        assert_eq!(before + 1, self.upgrades().amount());
    }

    /// What the generator would like to have in stock.
    fn storage(&mut self) -> BTreeMap<ItemId, u32> {
        let generator = self.generator();
        let orders = get::<BuyOrders>(&self.app, generator).orders().iter();
        orders.map(|(item, x)| (*item, x.buy_up_to)).collect()
    }

    fn give(&mut self, item: ItemId, amount: u32) {
        let generator = self.generator();
        give(&mut self.app, generator, item, amount);
    }

    fn stored(&mut self, item: ItemId) -> u32 {
        let generator = self.generator();
        stored(&self.app, generator, item)
    }

    /// Delivers everything that's needed, so all upgrades are running afterwards.
    fn fill(&mut self) {
        for (item, amount) in self.storage() {
            let missing = amount.saturating_sub(self.stored(item));
            self.give(item, missing);
        }
        self.run(2);
        let installed = self.upgrades().installed;
        assert!(installed.iter().all(|x| x.is_running()), "{installed:?}");
    }

    fn add_and_fill(&mut self, upgrade: GeneratorUpgradeId, amount: usize) {
        for _ in 0..amount {
            self.add(upgrade, None);
        }
        self.fill();
    }

    /// Takes away everything but the energy cells.
    fn run_out(&mut self, items: &[ItemId]) {
        let generator = self.generator();
        for item in items {
            let amount = self.stored(*item);
            let world = self.app.world_mut();
            world.resource_scope(
                |world, manifest: bevy::prelude::Mut<game_data::ItemManifest>| {
                    let mut inventory = world.get_mut::<economy::Inventory>(generator).unwrap();
                    inventory.remove_item(*item, amount, &manifest);
                },
            );
        }
    }

    fn find(&mut self, name: &str) -> Entity {
        find_by_name(&mut self.app, name)
    }

    fn asteroids(&mut self) -> Vec<(ItemId, u32)> {
        let mut asteroids = self.app.world_mut().query::<&Asteroid>();
        let asteroids = asteroids.iter(self.app.world());
        asteroids.map(|x| (x.ore_item_id, x.ore_max)).collect()
    }

    /// Until they've left the sector and come back.
    fn wait_for_new_asteroids(&mut self) {
        run_until(&mut self.app, 200, "them to leave", |app| {
            count::<With<Asteroid>>(app) == 0
        });
        run_until(&mut self.app, 1000, "them to come back", |app| {
            count::<With<Asteroid>>(app) == 40
        });
    }
}

fn add_sector(universe: &mut TestApp, owner: PersistentFactionId) -> &mut IndividualSectorBuilder {
    (universe.sectors.add(LEFT_SECTOR))
        .with_owner(owner)
        .with_energy_cells(10_000)
        .with_generator_at(Vec2::new(-400.0, 0.0))
}

fn add_forge(universe: &mut TestApp, faction: PersistentFactionId) {
    universe
        .stations
        .add(left(-100.0, 0.0), "Forge", faction)
        .with_basic_modules()
        .with_production(
            1,
            REFINED_METALS_PRODUCTION_MODULE_T0_ID,
            REFINED_METALS_RECIPE_T0_ID,
        )
        .inventory = Some(InventorySaveData {
        items: vec![(IRON, 200)],
    });
}

/// The forge has five modules, which is one more unit for the second upgrade.
#[test]
fn every_upgrade_needs_its_own_goods() {
    let mut universe = TestUniverse::star_system();
    let energy = universe.storage();
    assert_eq!(vec![&ENERGY_CELLS], energy.keys().collect::<Vec<_>>());

    universe.add(SHIELD_HARMONICS, None);
    assert_eq!(20, universe.storage()[&SHIELD_EMITTERS]);
    universe.add(SHIELD_HARMONICS, None);
    assert_eq!(40, universe.storage()[&SHIELD_EMITTERS]);
    assert_eq!(energy[&ENERGY_CELLS], universe.storage()[&ENERGY_CELLS]);

    universe.give(SHIELD_EMITTERS, 40);
    universe.run(5 * MINUTE);
    assert_eq!(40 - 5 * 4, universe.stored(SHIELD_EMITTERS));
    universe.run(4 * MINUTE);
    assert_eq!(UpgradeState::Running, universe.state_of(SHIELD_HARMONICS));
    universe.run(MINUTE + 5);
    assert_eq!(UpgradeState::Stopped, universe.state_of(SHIELD_HARMONICS));
}

#[test]
fn only_missing_goods_stop_an_upgrade() {
    let mut universe = TestUniverse::star_system();
    universe.add(ORBITAL_LOCK, None);
    universe.add(SLIPSTREAM, None);
    universe.run(10);
    for id in [ORBITAL_LOCK, SLIPSTREAM] {
        assert_eq!(UpgradeState::WaitingForGoods, universe.state_of(id));
    }

    universe.fill();
    // 2.5 and 1.5
    assert_eq!(50, universe.storage()[&ENGINE_PARTS]);
    universe.run_out(&[SUPERCONDUCTORS]);
    universe.run(MINUTE);
    assert_eq!(UpgradeState::Stopped, universe.state_of(ORBITAL_LOCK));
    assert_eq!(UpgradeState::Running, universe.state_of(SLIPSTREAM));

    // Nobody uses up the other goods of an upgrade that has stopped
    let before = universe.stored(ENGINE_PARTS);
    universe.run(5 * MINUTE);
    assert_eq!(5 * 2, before - universe.stored(ENGINE_PARTS));

    universe.fill();
    assert_eq!(UpgradeState::Running, universe.state_of(ORBITAL_LOCK));
    assert!(universe.stored(ENERGY_CELLS) > 9_000);
}

#[test]
fn deep_storage_lasts_ten_times_as_long() {
    let mut universe = TestUniverse::star_system();
    universe.add(SLIPSTREAM, None);
    let before = universe.storage();
    universe.add_and_fill(DEEP_STORAGE, 1);
    let after = universe.storage();
    for (item, amount) in before {
        assert_eq!(10 * amount, after[&item]);
    }

    let batteries = ItemId::from_name("battery_item");
    universe.run_out(&[batteries]);
    universe.run(MINUTE);
    assert_eq!(20, universe.storage()[&batteries]);
}

/// Energy cells are the only thing that claims a sector, so nobody should bring anything else.
#[test]
fn dormant_generators_do_not_need_any_goods() {
    let mut universe = TestUniverse::star_system();
    universe.add_and_fill(SHIELD_HARMONICS, 1);
    universe.run_out(&[ENERGY_CELLS]);
    let generator = universe.generator();
    run_until(&mut universe.app, 100, "the energy to run out", |app| {
        app.world().get::<Owner>(generator).is_none()
    });
    universe.run(2);
    assert_eq!(UpgradeState::Stopped, universe.state_of(SHIELD_HARMONICS));
    assert_eq!(1, universe.storage().len());
    let before = universe.stored(SHIELD_EMITTERS);
    universe.run(MINUTE);
    assert_eq!(before, universe.stored(SHIELD_EMITTERS));
}

#[test]
fn removed_upgrades_leave_their_goods_behind() {
    let mut universe = TestUniverse::star_system();
    universe.add_and_fill(SHIELD_HARMONICS, 2);
    let before = universe.stored(SHIELD_EMITTERS);
    let remove = GeneratorUpgradeChange::Remove {
        upgrade: SHIELD_HARMONICS,
    };
    universe.change(remove);
    assert_eq!(1, universe.upgrades().amount());
    universe.change(remove);
    universe.change(remove);
    assert_eq!(
        GeneratorUpgrades::default().installed,
        universe.upgrades().installed
    );
    assert!(before - universe.stored(SHIELD_EMITTERS) <= 1);
    assert_eq!(1, universe.storage().len());
}

#[rstest]
#[case::one(1, 125)]
#[case::two(2, 140)]
#[case::three(3, 150)]
fn rich_veins_add_ore_to_new_asteroids(#[case] amount: usize, #[case] expected: u32) {
    let mut universe = TestUniverse::asteroid_field();
    universe.add_and_fill(RICH_VEINS, amount);
    assert!(universe.asteroids().iter().all(|(_, ore)| *ore == 100));
    universe.wait_for_new_asteroids();
    assert!(universe.asteroids().iter().all(|(_, ore)| *ore == expected));
}

fn copper(app: &mut App) -> usize {
    let mut asteroids = app.world_mut().query::<&Asteroid>();
    let asteroids = asteroids.iter(app.world());
    asteroids.filter(|x| x.ore_item_id == COPPER).count()
}

/// Nobody has used any of them in the meantime.
#[test]
fn goods_are_still_there_if_an_upgrade_is_added_again() {
    let mut universe = TestUniverse::star_system();
    universe.add_and_fill(SLIPSTREAM, 1);
    universe.change(GeneratorUpgradeChange::Remove {
        upgrade: SLIPSTREAM,
    });
    let before = [ENGINE_PARTS, HYDROGEN].map(|x| universe.stored(x));
    universe.run(5 * MINUTE);
    assert!(universe.upgrades().goods_last_until.is_empty());

    universe.add(SLIPSTREAM, None);
    universe.run(5);
    assert_eq!(UpgradeState::Running, universe.state_of(SLIPSTREAM));
    // Just the first one of both
    let after = [ENGINE_PARTS, HYDROGEN].map(|x| universe.stored(x));
    assert_eq!(before.map(|x| x - 1), after);
}

#[test]
fn transmutation_changes_other_asteroids() {
    let mut universe = TestUniverse::asteroid_field();
    for _ in 0..3 {
        universe.add(TRANSMUTATION, Some(COPPER));
    }
    universe.fill();
    universe.wait_for_new_asteroids();
    // 75 % of the 20 others
    let amount = copper(&mut universe.app);
    assert!((30..40).contains(&amount), "{amount}");

    // They don't stay that way
    for _ in 0..3 {
        universe.change(GeneratorUpgradeChange::Remove {
            upgrade: TRANSMUTATION,
        });
    }
    run_until(&mut universe.app, 3000, "them to change back", |app| {
        count::<With<Asteroid>>(app) == 40 && copper(app) == 20
    });
}

#[test]
fn deflected_asteroids_come_back_and_destroy_stations() {
    let mut universe = TestUniverse::asteroid_field();
    universe.add_and_fill(DEFLECTOR, 1);
    run_until(&mut universe.app, 20, "the asteroids to disappear", |app| {
        count::<With<Asteroid>>(app) == 0
    });
    universe.run(3 * MINUTE);
    assert!(universe.asteroids().is_empty());

    // It's right in the way of all asteroids
    let faction = universe.us;
    let position = left(0.0, 0.0);
    universe.app.world_mut().write_message(IssuedPlayerCommand {
        faction,
        command: PlayerCommand::PlaceStation {
            position,
            name: "Outpost".to_string(),
        },
    });
    universe.run(3);
    assert_eq!(1, count::<With<Station>>(&mut universe.app));

    universe.change(GeneratorUpgradeChange::Remove { upgrade: DEFLECTOR });
    run_until(&mut universe.app, 3000, "the asteroids to hit it", |app| {
        count::<With<Station>>(app) == 0
    });
    assert!(!universe.asteroids().is_empty());
}

#[test]
fn orbital_lock_keeps_everything_in_place() {
    let mut universe = TestUniverse::star_system();
    let planet = universe
        .app
        .world_mut()
        .query_filtered::<Entity, With<Planet>>();
    let objects = {
        let mut query = planet;
        let mut objects: Vec<_> = query.iter(universe.app.world()).collect();
        objects.push(universe.find("Forge"));
        objects.push(universe.generator());
        objects
    };
    let positions = |universe: &TestUniverse| {
        let positions = objects.iter().map(|x| position_of(&universe.app, *x));
        positions.map(|x| x.local_position).collect::<Vec<_>>()
    };
    let start = positions(&universe);
    universe.add_and_fill(ORBITAL_LOCK, 1);
    let locked = positions(&universe);
    universe.run(2 * MINUTE);
    assert_eq!(locked, positions(&universe));

    // Nothing jumps to where it would have been without the upgrade
    for (start, locked) in start.iter().zip(&locked) {
        assert!(start.distance(*locked) < 1.0);
    }
    universe.run_out(&[ENGINE_PARTS]);
    let mut previous = locked.clone();
    for _ in 0..MINUTE {
        universe.run(1);
        let current = positions(&universe);
        assert!(
            previous
                .iter()
                .zip(&current)
                .all(|(a, b)| a.distance(*b) < 0.2)
        );
        previous = current;
    }
    assert!(locked.iter().zip(&previous).all(|(a, b)| a != b));
}

/// How long it takes to build the same thing with that many upgrades.
fn construction_time(upgrades: usize) -> usize {
    let mut universe = TestUniverse::star_system();
    universe.add_and_fill(PLANETARY_ENGINEERING, upgrades);
    let colony = single::<OnPlanet>(&mut universe.app);
    let station = get::<Station>(&universe.app, colony).id;
    let building = ConstructableModuleId::PlanetBuilding(BUILDING);
    let command = PlayerCommand::ChangeModules {
        station,
        changes: ModuleChanges {
            amounts: [(building, 1)].into(),
            ..Default::default()
        },
    };
    let faction = universe.us;
    let message = IssuedPlayerCommand { faction, command };
    universe.app.world_mut().write_message(message);
    universe.run(2);
    let site = get::<Station>(&universe.app, colony).construction_site;
    let site = site.unwrap().into();
    let orders = get::<BuyOrders>(&universe.app, site).orders().iter();
    for (item, amount) in orders.map(|(x, y)| (*x, y.amount)).collect::<Vec<_>>() {
        give(&mut universe.app, site, item, amount);
    }

    (0..5000)
        .find(|_| {
            universe.run(1);
            get::<Station>(&universe.app, colony)
                .construction_site
                .is_none()
        })
        .unwrap()
}

#[test]
fn planetary_engineering_speeds_up_construction() {
    let [without, one, three] = [0, 1, 3].map(construction_time);
    let factor = |x: usize| without as f32 / x as f32;
    assert!((1.9..2.1).contains(&factor(one)), "{without} {one}");
    assert!((3.7..4.2).contains(&factor(three)), "{without} {three}");
}

#[test]
fn overdrive_speeds_up_production() {
    let duration = |amount| {
        let mut universe = TestUniverse::star_system();
        universe.add_and_fill(OVERDRIVE, amount);
        // Whatever was started before that isn't any faster
        universe.run(3 * MINUTE);
        let forge = universe.find("Forge");
        give(&mut universe.app, forge, IRON, 200);
        universe.run(MINUTE);
        let metals = game_data::REFINED_METALS_ITEM_ID;
        let before = stored(&universe.app, forge, metals);
        universe.run(3 * MINUTE);
        stored(&universe.app, forge, metals) - before
    };
    let [without, three] = [0, 3].map(duration);
    let factor = three as f32 / without as f32;
    assert!((1.35..1.65).contains(&factor), "{without} {three}");
}

/// Two ships that are going to fire at each other without moving, as soon as there's a war.
fn create_duel() -> TestUniverse {
    let parts: &[&str] = &["fighter", "beam"];
    let id = ShipConfigId::from_name("duelist");
    TestUniverse::new(move |universe, us, them| {
        add_sector(universe, us);
        for (name, faction, x) in [("Us", us, -40.0), ("Them", them, 40.0)] {
            let rotation = std::f32::consts::FRAC_PI_2.copysign(x);
            let hold = ShipBehaviorSaveData::HoldPosition;
            (universe.ships).add(id, left(x, 0.0), rotation, name, hold, faction);
        }
        *universe = std::mem::take(universe)
            .with_setup(move |app| add_ship_template(app, id, us, parts, 0));
    })
}

/// How much damage both sides have done to us and them.
fn damage_with(upgrade: Option<GeneratorUpgradeId>) -> [u32; 2] {
    let mut universe = create_duel();
    if let Some(upgrade) = upgrade {
        universe.add_and_fill(upgrade, 1);
    }
    let [us, them] = [universe.us, universe.them];
    let world = universe.app.world_mut();
    world.resource_mut::<Wars>().start(us, them);
    let ships = ["Us", "Them"].map(|x| universe.find(x));
    for [ship, target] in [ships, [ships[1], ships[0]]] {
        let task = Attack {
            target: common::types::entity_wrappers::TypedEntity::Ship(target.into()),
            pursue: false,
        };
        command(&mut universe.app, ship, task, TaskInsertionMode::Append);
    }
    universe.run(60);
    ships.map(|x| {
        let health = get::<Health>(&universe.app, x);
        health.max_hull() - health.hull()
    })
}

#[test]
fn combat_upgrades_only_help_the_owner() {
    let [us, them] = damage_with(None);
    assert!(us > 50 && us == them, "{us} {them}");
    let harmonics = damage_with(Some(SHIELD_HARMONICS));
    assert_eq!([us * 80 / 100, them], harmonics);
    let amplifier = damage_with(Some(WEAPON_AMPLIFIER));
    assert_eq!([us, them * 120 / 100], amplifier);
}

#[test]
fn slipstream_only_helps_the_owner() {
    let distances = |is_running: bool| {
        let mut universe = TestUniverse::new(|universe, us, them| {
            add_sector(universe, us);
            for (name, faction, y) in [("Us", us, 50.0), ("Them", them, -50.0)] {
                universe.ships.add(
                    MOCK_TRANSPORT_SHIP_CONFIG_ID,
                    left(-300.0, y),
                    -std::f32::consts::FRAC_PI_2,
                    name,
                    ShipBehaviorSaveData::HoldPosition,
                    faction,
                );
            }
        });
        if is_running {
            universe.add_and_fill(SLIPSTREAM, 3);
        }
        let sector = find_sector(&mut universe.app, LEFT_SECTOR);
        let ships = ["Us", "Them"].map(|x| universe.find(x));
        for ship in ships {
            let y = position_of(&universe.app, ship).local_position.y;
            let task = move_to(sector, Vec2::new(400.0, y));
            command(&mut universe.app, ship, task, TaskInsertionMode::Append);
        }
        let before = ships.map(|x| position_of(&universe.app, x));
        universe.run(60);
        [0, 1].map(|i| distance(&universe.app, ships[i], before[i]))
    };
    let [[us, them], [faster, same]] = [false, true].map(distances);
    assert_eq!(them, same);
    let factor = faster / us;
    assert!((1.3..1.6).contains(&factor), "{us} {faster}");
}

#[test]
fn docking_control_adds_more_slots_everywhere() {
    let mut universe = TestUniverse::star_system();
    let forge = universe.find("Forge");
    let colony = single::<OnPlanet>(&mut universe.app);
    let gas_giant = single::<GasGiant>(&mut universe.app);
    let slots = |app: &App| {
        let [a, b] = [forge, colony].map(|x| get::<DockingBay>(app, x).slots());
        [
            a,
            b,
            get::<InteractionQueue>(app, gas_giant).maximum_interactions(),
        ]
    };
    let before = slots(&universe.app);
    universe.add_and_fill(DOCKING_CONTROL, 1);
    assert_eq!(before.map(|x| 2 * x), slots(&universe.app));
    universe.add_and_fill(DOCKING_CONTROL, 2);
    assert_eq!(before.map(|x| 4 * x), slots(&universe.app));

    universe.run_out(&[ItemId::from_name("circuit_item")]);
    universe.run(MINUTE);
    assert_eq!(before, slots(&universe.app));
}
