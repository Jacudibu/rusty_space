//! Ships that come out of evil gates, and what they do after that.

mod helpers;

use bevy::prelude::{App, Color, Entity, Name, Vec2, With};
use common::components::ship_behavior::ShipBehavior;
use common::components::{
    EvilGate, EvilGateBehavior, EvilGateSettings, Faction, Health, InSector, Owner, Sector, Ship,
    Station,
};
use common::session_data::ship_configs::MOCK_TRANSPORT_SHIP_CONFIG_ID;
use common::session_data::{FleetOrder, Fleets, ShipConfigurationManifest};
use common::simulation_time::SimulationTimestamp;
use common::types::entity_id_map::FactionIdMap;
use common::types::local_hex_position::LocalHexPosition;
use common::types::persistent_entity_id::{ComponentWithPersistentId, PersistentFactionId};
use common::types::ship_behaviors::FleetBehavior;
use common::types::ship_role::ShipRole;
use game_data::AMMUNITION_ITEM_ID;
use helpers::*;
use hexx::Hex;
use persistence::data::ShipBehaviorSaveData::HoldPosition;
use player_commands::{IssuedPlayerCommand, PlayerCommand};
use test_utils::test_app::TestApp;

/// Only connected to the right sector.
const FAR_SECTOR: Hex = Hex::new(2, 0);
const TICKS_PER_SECOND: usize = common::constants::TICKS_PER_SECOND as usize;
/// Nobody comes out of a gate that has just been placed.
const NEVER: u32 = 3600;

struct Setup {
    app: App,
    player: PersistentFactionId,
}

impl Setup {
    /// The left sector is neutral and belongs to the evil gates, the other ones belong to the player.
    fn new(add_more: impl FnOnce(&mut TestApp, PersistentFactionId)) -> Self {
        let player = PersistentFactionId::next();
        let mut universe = create_test_app();
        universe
            .sectors
            .add(LEFT_SECTOR)
            .with_generator_at(Vec2::new(0.0, -300.0));
        for sector in [RIGHT_SECTOR, FAR_SECTOR] {
            universe
                .sectors
                .add(sector)
                .with_owner(player)
                .with_energy_cells(100)
                .with_generator_at(Vec2::new(0.0, 300.0));
        }
        let gates = &mut universe.gate_pairs;
        gates.add(left(400.0, 0.0), right(-400.0, 0.0));
        gates.add(right(400.0, 0.0), far(-400.0, 0.0));
        add_more(&mut universe, player);

        let mut app = universe.build();
        let faction = app.world_mut().spawn(Faction {
            faction_id: player,
            players: Vec::new(),
            faction_color: Color::WHITE,
        });
        let faction = faction.id().into();
        let mut ids = app.world_mut().resource_mut::<FactionIdMap>();
        ids.insert(player, faction);
        Self { app, player }
    }

    fn send(&mut self, command: PlayerCommand) {
        let faction = self.player;
        let message = IssuedPlayerCommand { faction, command };
        self.app.world_mut().write_message(message);
        run_ticks(&mut self.app, 2);
    }

    fn place_gate(&mut self, position: LocalHexPosition) -> Entity {
        let existing = self.gates();
        self.send(PlayerCommand::PlaceEvilGate { position });
        let gates = self.gates();
        *gates.iter().find(|x| !existing.contains(x)).unwrap()
    }

    fn gates(&mut self) -> Vec<Entity> {
        let world = self.app.world_mut();
        let mut gates = world.query_filtered::<Entity, With<EvilGate>>();
        gates.iter(world).collect()
    }

    fn change(&mut self, gate: Entity, spawn_interval: u32, behavior: EvilGateBehavior) {
        let gate = get::<EvilGate>(&self.app, gate).id();
        let settings = EvilGateSettings {
            spawn_interval,
            behavior,
        };
        self.send(PlayerCommand::ChangeEvilGate { gate, settings });
    }

    fn launch_invasion(&mut self, gate: Entity) {
        let gate = get::<EvilGate>(&self.app, gate).id();
        self.send(PlayerCommand::LaunchInvasion { gate });
        run_ticks(&mut self.app, 2);
    }

    /// Lets some ships out of the gate.
    fn spawn(&mut self, gate: Entity, ships: usize, behavior: EvilGateBehavior) {
        let expected = self.evil_ships().len() + ships;
        self.change(gate, 1, behavior);
        while self.evil_ships().len() < expected {
            run_ticks(&mut self.app, 1);
        }
        self.change(gate, NEVER, behavior);
    }

    fn evil_ships(&mut self) -> Vec<Entity> {
        let player = self.player;
        let world = self.app.world_mut();
        let mut ships = world.query::<(Entity, &Ship, &Owner)>();
        let ships = ships.iter(world);
        ships
            .filter(|(.., owner)| owner.faction_id != player)
            .map(|(entity, ..)| entity)
            .collect()
    }

    /// There's none while the ship is inside a gate.
    fn sector_of_ship(&self, ship: Entity) -> Option<Hex> {
        let sector = self.app.world().get::<InSector<Ship>>(ship)?.sector();
        Some(get::<Sector>(&self.app, sector.into()).coordinate)
    }

    fn fleet_names(&self) -> Vec<String> {
        let fleets = self.app.world().resource::<Fleets>();
        fleets.iter().map(|(_, x)| x.name.clone()).collect()
    }

    fn orders(&self) -> Vec<FleetOrder> {
        let fleets = self.app.world().resource::<Fleets>();
        let orders = fleets.iter().filter_map(|(_, x)| x.order().cloned());
        orders.collect()
    }
}

fn far(x: f32, y: f32) -> LocalHexPosition {
    LocalHexPosition::new(FAR_SECTOR, Vec2::new(x, y))
}

fn add_station(universe: &mut TestApp, owner: PersistentFactionId, position: LocalHexPosition) {
    let stations = &mut universe.stations;
    stations
        .add(position, "Station", owner)
        .with_basic_modules();
}

#[test]
fn ships_appear_whenever_the_interval_is_over() {
    let mut setup = Setup::new(|_, _| {});
    let gate = setup.place_gate(left(0.0, 0.0));
    let default_interval = EvilGateSettings::default().spawn_interval as usize;
    run_ticks(
        &mut setup.app,
        (default_interval - 1) * TICKS_PER_SECOND - 5,
    );
    assert_eq!(0, setup.evil_ships().len());
    run_ticks(&mut setup.app, 2 * TICKS_PER_SECOND);
    assert_eq!(1, setup.evil_ships().len());

    // That also counts for the ship which is already on its way
    setup.change(gate, 5, EvilGateBehavior::Defend);
    run_ticks(&mut setup.app, 50 * TICKS_PER_SECOND);
    let ships = setup.evil_ships().len();
    assert!((10..=12).contains(&ships), "{ships}");
}

#[test]
fn defenders_stay_in_their_sector_and_are_ready_to_fight() {
    let mut setup = Setup::new(|_, _| {});
    let gate = setup.place_gate(left(0.0, 0.0));
    setup.spawn(gate, 10, EvilGateBehavior::Defend);
    run_ticks(&mut setup.app, 60 * TICKS_PER_SECOND);

    let ships = setup.evil_ships();
    assert_eq!(10, ships.len());
    for ship in &ships {
        assert_eq!(ShipRole::Guard, role_of(&setup.app, *ship));
        assert_eq!(Some(LEFT_SECTOR), setup.sector_of_ship(*ship));
        let config = get::<Ship>(&setup.app, *ship).config_id();
        let templates = setup.app.world().resource::<ShipConfigurationManifest>();
        let ammunition = templates.get_by_id(&config).unwrap().design.ammunition;
        assert_eq!(ammunition, stored(&setup.app, *ship, AMMUNITION_ITEM_ID));
    }
    // It wouldn't be very random otherwise, and nobody could click on them if they were all at the same place
    let mut names: Vec<_> = ships
        .iter()
        .map(|x| get::<Name>(&setup.app, *x).to_string())
        .collect();
    names.sort();
    names.dedup();
    assert!(names.len() > 1, "{names:?}");
    let positions: Vec<_> = ships
        .iter()
        .map(|x| position_of(&setup.app, *x).local_position)
        .collect();
    for (i, a) in positions.iter().enumerate() {
        assert!(positions[..i].iter().all(|b| a.distance(*b) > 0.1));
    }
}

#[test]
fn defenders_attack_whoever_enters_their_sector() {
    let mut setup = Setup::new(|universe, player| {
        let ships = &mut universe.ships;
        let transporter = MOCK_TRANSPORT_SHIP_CONFIG_ID;
        let position = left(-300.0, 0.0);
        ships.add(transporter, position, 0.0, "Victim", HoldPosition, player);
    });
    let gate = setup.place_gate(left(0.0, 0.0));
    setup.spawn(gate, 3, EvilGateBehavior::Defend);
    let evil_ships = setup.evil_ships().len();
    run_until(&mut setup.app, 5_000, "the victim to be gone", |app| {
        count::<IsShip>(app) == evil_ships
    });
}

#[test]
fn attackers_destroy_one_station_after_another() {
    let mut setup = Setup::new(|universe, player| {
        for position in [right(0.0, 0.0), far(0.0, 0.0)] {
            add_station(universe, player, position);
        }
    });
    // Destroying them takes a while, and that's not what this is about
    run_ticks(&mut setup.app, 2);
    let world = setup.app.world_mut();
    let mut stations = world.query_filtered::<&mut Health, With<Station>>();
    for mut health in stations.iter_mut(world) {
        *health = health
            .clone()
            .with_damage(1_000, 0, SimulationTimestamp::MIN);
    }
    let gate = setup.place_gate(left(0.0, 0.0));
    setup.spawn(gate, 5, EvilGateBehavior::Attack);
    assert_eq!(vec!["Evil Raiders"], setup.fleet_names());
    for remaining in [1, 0] {
        run_until(&mut setup.app, 40_000, "a station to be gone", |app| {
            count::<With<Station>>(app) == remaining
        });
    }
}

/// There's nothing to destroy, but that doesn't make them any less evil.
#[test]
fn sectors_without_stations_are_attacked_too() {
    let mut setup = Setup::new(|_, _| {});
    let gate = setup.place_gate(left(0.0, 0.0));
    setup.spawn(gate, 2, EvilGateBehavior::Attack);
    let ships = setup.evil_ships();
    for _ in 0..10_000 {
        run_ticks(&mut setup.app, 1);
        if ships
            .iter()
            .all(|x| setup.sector_of_ship(*x) == Some(RIGHT_SECTOR))
        {
            return;
        }
    }
    panic!("They never got there: {:?}", setup.orders());
}

#[test]
fn invasions_consist_of_everyone_in_the_same_sector() {
    let mut setup = Setup::new(|universe, player| {
        universe
            .sectors
            .add(Hex::new(0, 1))
            .with_generator_at(Vec2::new(0.0, 300.0));
        universe.gate_pairs.add(
            left(0.0, 400.0),
            LocalHexPosition::new(Hex::new(0, 1), Vec2::new(0.0, -400.0)),
        );
        add_station(universe, player, right(0.0, 0.0));
    });
    let gate = setup.place_gate(left(0.0, 0.0));
    let second_gate = setup.place_gate(left(0.0, 200.0));
    let elsewhere = LocalHexPosition::new(Hex::new(0, 1), Vec2::ZERO);
    let other_gate = setup.place_gate(elsewhere);
    for gate in [gate, second_gate, other_gate] {
        setup.spawn(gate, 2, EvilGateBehavior::Defend);
    }

    setup.launch_invasion(gate);
    assert_eq!(vec!["Evil Invasion"], setup.fleet_names());
    for ship in setup.evil_ships() {
        let is_invader = matches!(role_of(&setup.app, ship), ShipRole::Fleet(_));
        assert_eq!(setup.sector_of_ship(ship) == Some(LEFT_SECTOR), is_invader);
    }
    run_ticks(&mut setup.app, 2 * TICKS_PER_SECOND);
    let orders = setup.orders();
    assert!(
        matches!(&orders[..], [FleetOrder::Clear(x)] if x.sector == RIGHT_SECTOR),
        "{orders:?}"
    );

    // New ones stay, just like before
    setup.spawn(gate, 1, EvilGateBehavior::Defend);
    let guards = setup.evil_ships().into_iter();
    let guards = guards.filter(|x| role_of(&setup.app, *x) == ShipRole::Guard);
    assert_eq!(3, guards.count());
}

#[test]
fn invasions_without_any_ships_do_nothing() {
    let mut setup = Setup::new(|_, _| {});
    let gate = setup.place_gate(left(0.0, 0.0));
    setup.launch_invasion(gate);
    assert!(setup.fleet_names().is_empty());
}

#[test]
fn fleets_without_ships_are_disbanded() {
    let mut setup = Setup::new(|_, _| {});
    let gate = setup.place_gate(left(0.0, 0.0));
    setup.spawn(gate, 2, EvilGateBehavior::Attack);
    // All of them leave together, no matter what they've been doing
    setup.launch_invasion(gate);
    run_ticks(&mut setup.app, 2 * TICKS_PER_SECOND);
    assert_eq!(vec!["Evil Invasion"], setup.fleet_names());

    // The gate comes up with a new fleet, because the old one is gone
    setup.spawn(gate, 1, EvilGateBehavior::Attack);
    assert_eq!(2, setup.fleet_names().len());
    let fleets = setup.app.world().resource::<Fleets>();
    let fleets: Vec<_> = fleets.iter().map(|(id, _)| id).collect();
    for ship in setup.evil_ships() {
        let fleet = get::<ShipBehavior<FleetBehavior>>(&setup.app, ship).fleet;
        assert!(fleets.contains(&fleet));
    }
}
