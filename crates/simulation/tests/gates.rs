//! Gates are closed until somebody delivers enough goods and opens them.

mod helpers;

use bevy::prelude::{App, Entity, FixedPostUpdate, MessageReader, ResMut, Resource, Vec2};
use common::commands::TaskInsertionMode;
use common::components::ship_behavior::ShipBehavior;
use common::components::task_kind::TaskKind;
use common::components::task_queue::TaskQueue;
use common::components::{
    ClosedGate, DockingBay, Gate, IsDocked, Owner, SectorContents, SimulationScale,
};
use common::events::GateWasOpenedEvent;
use common::session_data::ship_configs::MOCK_TRANSPORT_SHIP_CONFIG_ID;
use common::simulation_time::SimulationTimestamp;
use common::types::entity_wrappers::{GateEntity, TypedEntity};
use common::types::local_hex_position::LocalHexPosition;
use common::types::persistent_entity_id::{
    ComponentWithPersistentId, PersistentFactionId, PersistentGateId,
};
use common::types::ship_behaviors::AutoTradeBehavior;
use common::types::ship_tasks::{DockAtEntity, ExchangeWares, MoveToSector};
use economy::{ExchangeWareData, Inventory};
use game_data::{
    DOCKING_MODULE_T0_ID, IRON_ORE_ITEM_ID as IRON, REFINED_METALS_ITEM_ID as METALS,
    STORAGE_MODULE_T0_ID,
};
use helpers::*;
use hexx::Hex;
use persistence::data::{InventorySaveData, ShipBehaviorSaveData};
use player_commands::{IssuedPlayerCommand, PlayerCommand};
use rstest::rstest;
use test_utils::test_app::TestApp;

const REQUIRED: u32 = 120;

/// Two sectors with a closed gate in between, and a detour through a third one that's already open.
/// We have a station on the left that sells metals, and transporters on both sides which don't do anything on their own.
struct TestUniverse {
    app: App,
    us: PersistentFactionId,
    them: PersistentFactionId,
}

const TOP_SECTOR: Hex = Hex::new(0, 1);

impl TestUniverse {
    fn new() -> Self {
        Self::new_with(true)
    }

    fn new_with(has_detour: bool) -> Self {
        let [us, them] = [PersistentFactionId::next(), PersistentFactionId::next()];
        Self::add_to(create_test_app(), us, them, has_detour)
    }

    fn add_to(
        mut universe: TestApp,
        us: PersistentFactionId,
        them: PersistentFactionId,
        has_detour: bool,
    ) -> Self {
        universe.sectors.add(LEFT_SECTOR);
        universe.sectors.add(RIGHT_SECTOR);
        universe
            .gate_pairs
            .add_closed(left(250.0, 0.0), right(-250.0, 0.0), [(METALS, REQUIRED)]);
        if has_detour {
            universe.sectors.add(TOP_SECTOR);
            let top = |x| LocalHexPosition::new(TOP_SECTOR, Vec2::new(x, 0.0));
            universe.gate_pairs.add(left(0.0, 300.0), top(-100.0));
            universe.gate_pairs.add(right(0.0, 300.0), top(100.0));
        }

        universe
            .stations
            .add(left(0.0, 150.0), "Station", us)
            .with_basic_modules()
            .with_sells(vec![METALS])
            .inventory = Some(InventorySaveData {
            items: vec![(METALS, 1000)],
        });
        for (name, position, faction) in [
            ("Left Ship", left(150.0, 0.0), us),
            ("Other Left Ship", left(150.0, 20.0), us),
            ("Right Ship", right(-150.0, 0.0), us),
            ("Their Ship", left(150.0, -50.0), them),
        ] {
            let config = MOCK_TRANSPORT_SHIP_CONFIG_ID;
            let behavior = ShipBehaviorSaveData::HoldPosition;
            universe
                .ships
                .add(config, position, 0.0, name, behavior, faction);
        }

        let mut app = universe.build();
        app.insert_resource(OpenedGates::default());
        app.add_systems(FixedPostUpdate, remember_opened_gates);
        Self { app, us, them }
    }

    fn run(&mut self, ticks: usize) {
        run_ticks(&mut self.app, ticks);
    }

    fn find(&mut self, name: &str) -> Entity {
        find_by_name(&mut self.app, name)
    }

    /// The closed one, or what used to be the closed one.
    fn gate(&mut self, sector: Hex) -> Entity {
        let sector = find_sector(&mut self.app, sector);
        let gates = get::<SectorContents<Gate>>(&self.app, sector).iter();
        gates
            .map(Entity::from)
            .find(|x| position_of(&self.app, *x).local_position.y == 0.0)
            .unwrap()
    }

    fn id(&self, gate: Entity) -> PersistentGateId {
        get::<Gate>(&self.app, gate).id()
    }

    fn is_closed(&self, gate: Entity) -> bool {
        self.app.world().get::<ClosedGate>(gate).is_some()
    }

    fn send(&mut self, faction: PersistentFactionId, command: PlayerCommand) {
        let command = IssuedPlayerCommand { faction, command };
        self.app.world_mut().write_message(command);
    }

    fn supply(&mut self, faction: PersistentFactionId, gate: Entity, is_enabled: bool) {
        let gate = self.id(gate);
        self.send(faction, PlayerCommand::SupplyGate { gate, is_enabled });
        self.run(1);
    }

    fn open(&mut self, faction: PersistentFactionId, gate: Entity) {
        let gate = self.id(gate);
        self.send(faction, PlayerCommand::OpenGate { gate });
        self.run(1);
    }

    fn fill(&mut self, gate: Entity) {
        give(&mut self.app, gate, METALS, REQUIRED);
    }

    fn claim(&mut self, sector: Hex, faction_id: PersistentFactionId) {
        let sector = find_sector(&mut self.app, sector);
        let mut sector = self.app.world_mut().entity_mut(sector);
        sector.insert(Owner { faction_id });
    }

    fn trade(&mut self, ship: &str) {
        let ship = self.find(ship);
        let behavior = ShipBehavior::new(AutoTradeBehavior {}, SimulationTimestamp::MIN);
        self.app.world_mut().entity_mut(ship).insert(behavior);
    }

    /// Tells a ship to unload some metals at the gate, and returns the ship.
    fn deliver(&mut self, ship: &str, gate: Entity, amount: u32) -> Entity {
        let ship = self.find(ship);
        give(&mut self.app, ship, METALS, amount);
        let data = ExchangeWareData::Sell(METALS, amount);
        let task = ExchangeWares::new(GateEntity::from(gate).into(), data);
        command(&mut self.app, ship, task, TaskInsertionMode::Append);
        self.run(1);
        ship
    }

    fn is_docked(&self, ship: Entity) -> bool {
        self.app.world().get::<IsDocked>(ship).is_some()
    }

    /// Tells the ship to fly to the other sector, and returns whether there's a way to get there.
    fn is_able_to_leave(&mut self, ship: Entity) -> bool {
        let sector = find_sector(&mut self.app, RIGHT_SECTOR).into();
        let task = MoveToSector { sector };
        command(&mut self.app, ship, task, TaskInsertionMode::Append);
        self.run(1);
        !is_idle(&self.app, ship)
    }

    fn arrives_in(&mut self, ship: Entity, sector: Hex) {
        let sector = find_sector(&mut self.app, sector);
        run_until(&mut self.app, 1000, "the ship to arrive", |app| {
            is_idle(app, ship) && sector_of(app, ship) == sector
        });
    }
}

#[derive(Resource, Default)]
struct OpenedGates(Vec<(GateEntity, PersistentFactionId)>);

fn remember_opened_gates(
    mut events: MessageReader<GateWasOpenedEvent>,
    mut result: ResMut<OpenedGates>,
) {
    let events = events.read().map(|x| (x.gate, x.faction));
    result.0.extend(events);
}

#[test]
fn nobody_gets_through_a_closed_gate() {
    let mut universe = TestUniverse::new_with(false);
    let ship = universe.find("Left Ship");
    assert!(!universe.is_able_to_leave(ship));

    let gate = universe.gate(LEFT_SECTOR);
    universe.fill(gate);
    universe.open(universe.us, gate);
    assert!(universe.is_able_to_leave(ship));
    universe.arrives_in(ship, RIGHT_SECTOR);
}

#[test]
fn opened_gates_are_faster_than_a_detour() {
    let mut universe = TestUniverse::new();
    let ship = universe.find("Left Ship");
    let gates_on_the_way = |universe: &mut TestUniverse| {
        assert!(universe.is_able_to_leave(ship));
        let queue = get::<TaskQueue>(&universe.app, ship);
        let is_gate = |x: &&TaskKind| matches!(x, TaskKind::UseGate { .. });
        queue.kinds().filter(is_gate).count()
    };
    assert_eq!(2, gates_on_the_way(&mut universe));

    let mut universe = TestUniverse::new();
    let gate = universe.gate(LEFT_SECTOR);
    universe.fill(gate);
    universe.open(universe.us, gate);
    assert_eq!(1, gates_on_the_way(&mut universe));
}

#[test]
fn both_sides_are_opened_at_once_and_only_once() {
    for sector in [LEFT_SECTOR, RIGHT_SECTOR] {
        let mut universe = TestUniverse::new();
        let us = universe.us;
        let gates = [LEFT_SECTOR, RIGHT_SECTOR].map(|x| universe.gate(x));
        for gate in gates {
            universe.fill(gate);
        }

        // Somebody else had the same idea, on both sides at once
        let gate = universe.gate(sector);
        for (faction, gate) in [(us, gate), (universe.them, gates[0]), (us, gates[1])] {
            let gate = universe.id(gate);
            universe.send(faction, PlayerCommand::OpenGate { gate });
        }
        universe.run(3);
        for gate in gates {
            assert!(!universe.is_closed(gate));
            assert!(universe.app.world().get::<Inventory>(gate).is_none());
            assert!(universe.app.world().get::<DockingBay>(gate).is_none());
        }
        let opened = &universe.app.world().resource::<OpenedGates>().0;
        assert_eq!(vec![(gate.into(), us)], *opened);
    }
}

#[test]
fn gates_need_all_of_their_goods() {
    let mut universe = TestUniverse::new();
    let us = universe.us;
    let [gate, other_gate] = [LEFT_SECTOR, RIGHT_SECTOR].map(|x| universe.gate(x));
    universe.open(us, gate);
    assert!(universe.is_closed(gate));

    // Something that's still on its way doesn't count
    give(&mut universe.app, gate, METALS, REQUIRED - 10);
    let ship = universe.deliver("Left Ship", gate, 10);
    universe.open(us, gate);
    assert!(universe.is_closed(gate));

    run_until(&mut universe.app, 1000, "the delivery", |app| {
        stored(app, ship, METALS) == 0
    });
    // Each of them has its own goods
    universe.open(us, other_gate);
    assert!(universe.is_closed(gate));
    // That's up to the players
    universe.run(50);
    assert!(universe.is_closed(gate));

    universe.open(us, gate);
    assert!(!universe.is_closed(gate) && !universe.is_closed(other_gate));
}

#[test]
fn traders_only_supply_gates_if_somebody_wants_them_to() {
    let mut universe = TestUniverse::new();
    let us = universe.us;
    let gate = universe.gate(LEFT_SECTOR);
    let delivered = |x: &TestUniverse| stored(&x.app, gate, METALS);
    for ship in ["Left Ship", "Other Left Ship", "Their Ship"] {
        universe.trade(ship);
    }
    universe.run(300);
    assert_eq!(0, delivered(&universe));

    universe.supply(us, gate, true);
    run_until(&mut universe.app, 3000, "everything to be there", |app| {
        stored(app, gate, METALS) == REQUIRED
    });
    // There's no point in delivering any more of it
    universe.run(300);
    assert_eq!(REQUIRED, delivered(&universe));
    let gate = universe.gate(LEFT_SECTOR);
    let ship = universe.find("Their Ship");
    assert!(is_idle(&universe.app, ship) && universe.is_closed(gate));
}

#[test]
fn traders_stop_as_soon_as_nobody_wants_them_to_supply_a_gate() {
    let mut universe = TestUniverse::new();
    let us = universe.us;
    let gate = universe.gate(LEFT_SECTOR);
    universe.trade("Left Ship");
    universe.supply(us, gate, true);
    universe.run(30);
    universe.supply(us, gate, false);

    // Whatever is already on its way still arrives
    universe.run(1000);
    let delivered = stored(&universe.app, gate, METALS);
    assert!(delivered > 0 && delivered < REQUIRED);
    universe.run(300);
    assert_eq!(delivered, stored(&universe.app, gate, METALS));
}

/// A nearly empty ship is never as profitable as a full one, but the gate doesn't open without the last goods.
#[test]
fn the_last_goods_are_worth_the_way() {
    let [us, them] = [PersistentFactionId::next(), PersistentFactionId::next()];
    let mut universe = create_test_app();
    // There's always something to do for the only trader
    universe
        .stations
        .add(left(0.0, -150.0), "Buyer", us)
        .with_storage(10, STORAGE_MODULE_T0_ID)
        .with_docking(1, DOCKING_MODULE_T0_ID)
        .with_buys(vec![METALS])
        .inventory = Some(InventorySaveData::default());
    let mut universe = TestUniverse::add_to(universe, us, them, false);
    let gate = universe.gate(LEFT_SECTOR);
    give(&mut universe.app, gate, METALS, REQUIRED - 1);
    universe.trade("Left Ship");
    universe.run(300);
    let buyer = universe.find("Buyer");
    assert!(stored(&universe.app, buyer, METALS) > 0);

    universe.supply(us, gate, true);
    universe.run(600);
    assert_eq!(REQUIRED, stored(&universe.app, gate, METALS));
}

/// It's possible that somebody else claims the sector after everything has been prepared.
#[test]
fn nobody_opens_gates_in_the_sector_of_someone_else() {
    let mut universe = TestUniverse::new();
    let [us, them] = [universe.us, universe.them];
    let gate = universe.gate(LEFT_SECTOR);
    universe.trade("Left Ship");
    universe.supply(us, gate, true);
    let ship = universe.deliver("Other Left Ship", gate, 10);
    universe.claim(LEFT_SECTOR, them);
    universe.run(1000);
    assert_eq!(0, stored(&universe.app, gate, METALS));
    assert!(is_idle(&universe.app, ship));
    assert_eq!(10, stored(&universe.app, ship, METALS));

    universe.fill(gate);
    universe.open(us, gate);
    assert!(universe.is_closed(gate));
    universe.open(them, gate);
    assert!(!universe.is_closed(gate));
}

/// Nobody is waiting for the goods on the other side anymore, no matter how close their ships already are.
#[rstest]
fn deliveries_to_the_other_side_are_cancelled(
    #[values(0, 20, 40, 50, 60, 70, 80, 90, 100)] ticks: usize,
) {
    let mut universe = TestUniverse::new();
    let us = universe.us;
    let [gate, other_gate] = [LEFT_SECTOR, RIGHT_SECTOR].map(|x| universe.gate(x));
    let ship = universe.deliver("Right Ship", other_gate, 10);
    universe.run(ticks);
    universe.fill(gate);
    universe.open(us, gate);
    let is_too_late = stored(&universe.app, ship, METALS) == 0;

    run_until(&mut universe.app, 1000, "the ship to be idle", |app| {
        is_idle(app, ship)
    });
    let expected = if is_too_late { 0 } else { 10 };
    assert_eq!(expected, stored(&universe.app, ship, METALS));
    let inventory = get::<Inventory>(&universe.app, ship);
    assert_eq!(expected, inventory.amount_available_for_sale(&METALS));

    // The ship is still able to do something else
    let sector = find_sector(&mut universe.app, RIGHT_SECTOR);
    let task = move_to(sector, Vec2::new(-150.0, 50.0));
    let sector_position = task.sector_position;
    command(&mut universe.app, ship, task, TaskInsertionMode::Append);
    run_until(&mut universe.app, 1000, "the ship to arrive", |app| {
        distance(app, ship, sector_position) < 20.0
    });
    assert!(!universe.is_docked(ship));
    let scale = get::<SimulationScale>(&universe.app, ship).scale;
    assert_eq!(1.0, scale);
}

/// They would be invisible otherwise, and there's no list of them anywhere.
#[test]
fn everyone_leaves_an_opened_gate() {
    let mut universe = TestUniverse::new();
    let us = universe.us;
    let gate = universe.gate(LEFT_SECTOR);
    let target = TypedEntity::Gate(gate.into());
    let ships = ["Left Ship", "Other Left Ship"].map(|x| universe.find(x));
    for ship in ships {
        let task = DockAtEntity { target };
        command(&mut universe.app, ship, task, TaskInsertionMode::Append);
    }
    run_until(&mut universe.app, 1000, "everyone to dock", |app| {
        let is_docked = |x: &Entity| app.world().get::<IsDocked>(*x).is_some();
        ships.iter().all(is_docked)
    });

    universe.fill(gate);
    universe.open(us, gate);
    run_until(&mut universe.app, 300, "everyone to leave", |app| {
        ships.iter().all(|x| is_idle(app, *x))
    });
    assert!(!ships.iter().any(|x| universe.is_docked(*x)));
    for ship in ships {
        let distance = distance(&universe.app, ship, position_of(&universe.app, gate));
        assert!(distance < 100.0, "{distance}");
    }
}

/// There's nobody left who could send them a signal.
#[test]
fn nobody_waits_for_an_opened_gate() {
    let mut universe = TestUniverse::new();
    let us = universe.us;
    let gate = universe.gate(LEFT_SECTOR);
    let mut entity = universe.app.world_mut().entity_mut(gate);
    entity.insert(DockingBay::new(1, 1));
    let first = universe.deliver("Left Ship", gate, 10);
    let second = universe.deliver("Other Left Ship", gate, 10);
    run_until(&mut universe.app, 1000, "one of them to wait", |app| {
        get::<DockingBay>(app, gate).dock_queue().next().is_some()
    });

    let mut gate_inventory = universe.app.world_mut().entity_mut(gate);
    let mut gate_inventory = gate_inventory.get_mut::<Inventory>().unwrap();
    gate_inventory.set_capacity(100_000);
    universe.fill(gate);
    universe.open(us, gate);
    assert!(!universe.is_closed(gate));
    run_until(&mut universe.app, 300, "nobody to wait", |app| {
        is_idle(app, first) && is_idle(app, second)
    });
}

#[test]
fn unwanted_goods_are_not_accepted() {
    let mut universe = TestUniverse::new();
    let gate = universe.gate(LEFT_SECTOR);
    let ship = universe.find("Left Ship");
    give(&mut universe.app, ship, IRON, 10);
    let data = ExchangeWareData::Sell(IRON, 10);
    let task = ExchangeWares::new(GateEntity::from(gate).into(), data);
    command(&mut universe.app, ship, task, TaskInsertionMode::Append);
    universe.run(1);
    assert!(is_idle(&universe.app, ship));
}
