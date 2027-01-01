//! Players start with almost nothing, so it has to be possible to get anywhere from there.

use bevy::ecs::system::SystemState;
use bevy::prelude::{App, Entity, Name, With};
use common::commands::ShipOrderChange;
use common::components::{ClosedGate, ConstructionSite, Gate, InSector, Owner, Ship, Station};
use common::session_data::StartingTemplates;
use common::types::module_plan::ModuleChanges;
use common::types::persistent_entity_id::{ComponentWithPersistentId, PersistentFactionId};
use common::types::ship_role::ShipRole;
use economy::{BuyOrders, Inventory, TradeOrder};
use game_data::{
    CRYSTAL_ORE_ITEM_ID, ConstructableModuleId, DOCKING_MODULE_T0_ID, IRON_ORE_ITEM_ID, ItemId,
    REFINED_METALS_PRODUCTION_MODULE_T0_ID, SHIPYARD_MODULE_T0_ID, SILICA_PRODUCTION_MODULE_T0_ID,
    STORAGE_MODULE_T0_ID, WAFERS_PRODUCTION_MODULE_T0_ID,
};
use hexx::Hex;
use map_generation::CurrentMap;
use new_game::{NewGameSettings, create_random_universe};
use player_commands::{IssuedPlayerCommand, PlayerCommand, PlayerCommandsPlugin};
use save_games::load_universe;
use ship_ai::ShipAiPlugin;
use simulation::plugin::SimulationPlugin;
use std::num::NonZeroU32;
use test_utils::helpers::*;
use test_utils::test_app::TestApp;

const MINUTE: usize = 600;

const ORES: [ItemId; 2] = [IRON_ORE_ITEM_ID, CRYSTAL_ORE_ITEM_ID];

struct Playthrough {
    app: App,
    faction: PersistentFactionId,
}

impl Playthrough {
    fn new(seed: u64) -> Self {
        let universe = TestApp::default()
            .with_one_tick_per_update()
            .with_setup(|app| {
                app.add_plugins((PlayerCommandsPlugin, SimulationPlugin, ShipAiPlugin));
            });
        let mut app = universe.build();
        leave_universe(&mut app);
        let settings = NewGameSettings {
            seed,
            ..Default::default()
        };
        let universe = create_random_universe(app.world_mut(), &settings);
        let faction = universe.session.factions[0].id;
        load_universe(app.world_mut(), universe);
        run_until(&mut app, 1000, "the universe to load", |app| {
            count::<With<Ship>>(app) == 3
        });
        // Commands don't do anything before the simulation is running
        run_ticks(&mut app, 5);
        Self { app, faction }
    }

    fn send(&mut self, command: PlayerCommand) {
        let faction = self.faction;
        (self.app.world_mut()).write_message(IssuedPlayerCommand { faction, command });
        run_ticks(&mut self.app, 2);
    }

    fn run_until(&mut self, minutes: usize, what: &str, condition: impl Fn(&mut App) -> bool) {
        for _ in 0..minutes {
            self.mine_whatever_is_needed();
            for _ in 0..MINUTE / 10 {
                if condition(&mut self.app) {
                    return;
                }
                run_ticks(&mut self.app, 10);
            }
        }
        panic!("Gave up waiting for: {what}");
    }

    /// The miner needs about half an hour for each station, which is too long for a test. Everything else still has to
    /// get there on its own.
    fn finish_station(&mut self, minutes: usize, what: &str) {
        let site = single::<ConstructionSite>(&mut self.app);
        for ore in ORES {
            let order = get::<BuyOrders>(&self.app, site).orders().get(&ore);
            if let Some(amount) = order.map(|x| x.amount) {
                give(&mut self.app, site, ore, amount);
            }
        }
        self.run_until(minutes, what, |app| {
            count::<With<ConstructionSite>>(app) == 0
        });
    }

    /// There's only a single miner at first, so it has to bring a bit of everything.
    fn mine_whatever_is_needed(&mut self) {
        let miner = find_by_name(&mut self.app, "Iron Miner 1");
        let world = self.app.world_mut();
        let mut buyers = world.query::<&BuyOrders>();
        let mut needed = |ore: &ItemId| {
            let orders = buyers.iter(world).filter_map(|x| x.orders().get(ore));
            orders.map(|x| x.amount).max().unwrap_or(0)
        };
        let ores = ORES.map(|ore| (needed(&ore), ore));
        let has_cargo_to_sell = ores
            .iter()
            .any(|(amount, ore)| *amount > 0 && stored(&self.app, miner, *ore) > 0);
        if !has_cargo_to_sell {
            let (_, ore) = ores.into_iter().max_by_key(|x| x.0).unwrap();
            self.mine("Iron Miner 1", ore);
        }
    }

    fn mine(&mut self, ship: &str, ore: ItemId) {
        let ship = find_by_name(&mut self.app, ship);
        self.send(PlayerCommand::ChangeRole {
            ship: get::<Ship>(&self.app, ship).id(),
            role: ShipRole::MineAsteroids { ore },
            cancel_tasks: false,
        });
    }

    fn build_station(&mut self, name: &str, modules: &[ConstructableModuleId]) -> Entity {
        let mut map = SystemState::<CurrentMap>::new(self.app.world_mut());
        let map = map.get(self.app.world()).unwrap();
        let positions = map.generator().free_positions(Hex::ZERO);
        let name = name.to_string();
        // Some of them are already taken by the other stations
        for position in positions {
            self.send(PlayerCommand::PlaceStation {
                position,
                name: name.clone(),
            });
            let world = self.app.world_mut();
            let mut stations = world.query_filtered::<&Name, With<Station>>();
            if stations.iter(world).any(|x| x.as_str() == name) {
                break;
            }
        }
        let entity = find_by_name(&mut self.app, &name);
        let amounts = modules.iter().map(|x| (*x, 1)).collect();
        self.send(PlayerCommand::ChangeModules {
            station: get::<Station>(&self.app, entity).id,
            changes: ModuleChanges {
                amounts,
                build_order: modules.to_vec(),
                ..Default::default()
            },
        });
        entity
    }
}

#[test]
fn players_get_from_almost_nothing_to_the_first_open_gate() {
    let mut game = Playthrough::new(42);
    let home = find_sector(&mut game.app, Hex::ZERO);
    assert!(game.app.world().get::<Owner>(home).is_none());

    game.send(PlayerCommand::SupplyGenerator {
        sector: Hex::ZERO,
        is_enabled: true,
    });
    game.run_until(5, "the generator", |app| {
        app.world().get::<Owner>(home).is_some()
    });

    let storage = ConstructableModuleId::StorageModule(STORAGE_MODULE_T0_ID);
    let docking = ConstructableModuleId::DockingModule(DOCKING_MODULE_T0_ID);
    let production = ConstructableModuleId::ProductionModule;
    game.build_station(
        "Forge",
        &[
            storage,
            docking,
            production(REFINED_METALS_PRODUCTION_MODULE_T0_ID),
        ],
    );
    let site = single::<ConstructionSite>(&mut game.app);
    game.run_until(5, "the first ores", |app| {
        stored(app, site, IRON_ORE_ITEM_ID) > 0
    });
    game.finish_station(10, "the forge");
    game.build_station(
        "Wafer Fab",
        &[
            storage,
            docking,
            production(SILICA_PRODUCTION_MODULE_T0_ID),
            production(WAFERS_PRODUCTION_MODULE_T0_ID),
        ],
    );
    game.finish_station(20, "the wafer fab");
    let shipyard = game.build_station(
        "Shipyard",
        &[
            storage,
            docking,
            ConstructableModuleId::ShipyardModule(SHIPYARD_MODULE_T0_ID),
        ],
    );
    game.finish_station(20, "the shipyard");

    let miner = StartingTemplates::of(game.faction).miner.id;
    game.send(PlayerCommand::ChangeShipOrders {
        station: get::<Station>(&game.app, shipyard).id,
        change: ShipOrderChange::Add {
            template: miner,
            amount: NonZeroU32::MIN,
        },
    });
    game.run_until(30, "another ship", |app| count::<With<Ship>>(app) == 4);

    let world = game.app.world_mut();
    let mut gates = world.query_filtered::<(Entity, &Gate, &InSector<Gate>), With<ClosedGate>>();
    let gates = gates.iter(world);
    let gates = gates.filter(|(_, _, x)| Entity::from(x.sector()) == home);
    let (gate, id) = gates
        .map(|(entity, gate, _)| (entity, gate.id()))
        .min_by_key(|x| x.1)
        .unwrap();
    game.send(PlayerCommand::SupplyGate {
        gate: id,
        is_enabled: true,
    });
    game.run_until(30, "the goods for the gate", |app| {
        get::<ClosedGate>(app, gate).is_ready(get::<Inventory>(app, gate))
    });
    game.send(PlayerCommand::OpenGate { gate: id });
    assert!(game.app.world().get::<ClosedGate>(gate).is_none());

    // Nobody had to do without energy in the meantime
    assert!(game.app.world().get::<Owner>(home).is_some());
}
