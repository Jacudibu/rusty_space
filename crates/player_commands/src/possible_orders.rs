use crate::RequestedTask;
use crate::execution::Permissions;
use crate::requested_task::TaskResolver;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Entity, Query, Res};
use common::components::{LocalPlayerFaction, Station};
use common::types::entity_id_map::AllEntityIdMaps;
use common::types::entity_wrappers::{GeneratorEntity, ShipEntity, StationEntity, TypedEntity};
use common::types::persistent_entity_id::{PersistentEntityId, PersistentShipId};
use common::types::ship_tasks::DockAtEntity;
use economy::{ExchangeWareData, TradeIntent};
use game_data::ItemId;
use ship_ai::ShipAbilities;
use std::collections::BTreeMap;

/// Tells what the ships of the local player are able to do before any commands are sent.
/// There's no need to offer anything else, since they'd just ignore it.
#[derive(SystemParam)]
pub struct PossibleOrders<'w, 's> {
    faction: Res<'w, LocalPlayerFaction>,
    ids: AllEntityIdMaps<'w>,
    stations: Query<'w, 's, &'static Station>,
    permissions: Permissions<'w, 's>,
    task_resolver: TaskResolver<'w>,
    abilities: ShipAbilities<'w, 's>,
}

impl PossibleOrders<'_, '_> {
    /// Returns all of these ships that would do this, in the same order.
    pub fn who_is_able_to(
        &mut self,
        task: &RequestedTask,
        ships: &[PersistentShipId],
    ) -> Vec<PersistentShipId> {
        let faction = self.faction.faction_id;
        let Ok(task) = self.task_resolver.resolve(task) else {
            return Vec::new();
        };
        if self.permissions.check_task(faction, &task).is_err() {
            return Vec::new();
        }

        let mut ships = ships.to_vec();
        ships.retain(|x| {
            let ship = self.permissions.ship(faction, *x);
            ship.is_ok_and(|x| self.abilities.is_able_to(x, &task))
        });
        ships
    }

    /// Returns everything these ships could unload at a generator, which claims the sector if it's dormant.
    pub fn generator_supplies(
        &mut self,
        generator: GeneratorEntity,
        ships: &[PersistentShipId],
    ) -> Vec<PossibleExchange> {
        self.exchanges_with(generator.into(), &[TradeIntent::Sell], ships)
    }

    /// Returns everything these ships could load or unload at a station, in no particular order.
    /// If it isn't finished yet, that includes the missing materials.
    pub fn exchanges(
        &mut self,
        station: StationEntity,
        ships: &[PersistentShipId],
    ) -> Vec<PossibleExchange> {
        let everything = [TradeIntent::Buy, TradeIntent::Sell];
        let mut result = self.exchanges_with(station.into(), &everything, ships);

        let station = self.stations.get(station.into());
        if let Some(construction_site) = station.ok().and_then(|x| x.construction_site) {
            let only_unload = [TradeIntent::Sell];
            result.extend(self.exchanges_with(construction_site.into(), &only_unload, ships));
        }
        result
    }

    fn exchanges_with(
        &mut self,
        target: TypedEntity,
        intents: &[TradeIntent],
        ships: &[PersistentShipId],
    ) -> Vec<PossibleExchange> {
        let faction = self.faction.faction_id;
        let Some(target_id) = self.ids.get_id(&target) else {
            return Vec::new();
        };
        // Ships have to dock in order to exchange something
        let dock = DockAtEntity { target }.into();
        let ships: Vec<(PersistentShipId, ShipEntity)> = ships
            .iter()
            .filter_map(|id| Some((*id, self.permissions.ship(faction, *id).ok()?)))
            .filter(|(_, ship)| self.abilities.is_able_to(*ship, &dock))
            .collect();

        let limits = &self.abilities.exchange_limits;
        let mut result = Vec::new();
        for intent in intents.iter().copied() {
            let permission = self.permissions.check_exchange(faction, target, intent);
            if permission.is_err() {
                continue;
            }

            let mut limits_of_ships = BTreeMap::<ItemId, Vec<(PersistentShipId, u32)>>::new();
            for (id, ship) in &ships {
                let stored_in: Entity = match intent {
                    TradeIntent::Buy => target.into(),
                    TradeIntent::Sell => (*ship).into(),
                };
                for item in limits.items_of(stored_in) {
                    let limit = limits.of_ship(*ship, intent, item);
                    if limit > 0 {
                        limits_of_ships.entry(item).or_default().push((*id, limit));
                    }
                }
            }
            result.extend(limits_of_ships.into_iter().filter_map(|(item, ships)| {
                let limit_of_target = limits.of_target(target, intent, item);
                PossibleExchange::new(target_id.clone(), intent, item, limit_of_target, ships)
            }));
        }
        result
    }
}

/// Something that could be loaded or unloaded.
#[derive(Clone, Debug, PartialEq)]
pub struct PossibleExchange {
    pub target: PersistentEntityId,
    /// From the point of view of the ships, so `Buy` means that they are going to load something.
    pub intent: TradeIntent,
    pub item: ItemId,
    /// How much all ships are able to load or unload together.
    pub maximum: u32,
    /// How much each one of them could load or unload, starting with the largest amount.
    limits: Vec<(PersistentShipId, u32)>,
}

impl PossibleExchange {
    /// Returns None if there's nothing to exchange.
    fn new(
        target: PersistentEntityId,
        intent: TradeIntent,
        item: ItemId,
        limit_of_target: u32,
        mut limits: Vec<(PersistentShipId, u32)>,
    ) -> Option<Self> {
        limits.sort_by_key(|(ship, limit)| (std::cmp::Reverse(*limit), *ship));
        let limit_of_ships = limits
            .iter()
            .fold(0u32, |sum, (_, limit)| sum.saturating_add(*limit));
        let maximum = limit_of_target.min(limit_of_ships);
        (maximum > 0).then_some(Self {
            target,
            intent,
            item,
            maximum,
            limits,
        })
    }

    /// All ships that have some space or cargo for this.
    pub fn ships(&self) -> impl Iterator<Item = PersistentShipId> {
        self.limits.iter().map(|(ship, _)| *ship)
    }

    /// Splits the amount between the ships. One of them is filled up or emptied, then it's the turn of the next one.
    /// The largest ones go first, so there are as few of them on the way as possible.
    pub fn split(&self, amount: u32) -> Vec<(PersistentShipId, RequestedTask)> {
        let mut remaining = amount.min(self.maximum);
        let mut result = Vec::new();
        for (ship, limit) in &self.limits {
            let amount = remaining.min(*limit);
            if amount == 0 {
                break;
            }
            remaining -= amount;
            let task = RequestedTask::ExchangeWares {
                target: self.target.clone(),
                data: ExchangeWareData::new(self.intent, self.item, amount),
            };
            result.push((*ship, task));
        }
        result
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::{IssuedPlayerCommand, PlayerCommand, PlayerCommandsPlugin};
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::{App, Vec2};
    use common::commands::TaskInsertionMode;
    use common::components::Ship;
    use common::session_data::ship_configs::MOCK_TRANSPORT_SHIP_CONFIG_ID;
    use common::types::entity_id_map::GeneratorIdMap;
    use common::types::local_hex_position::LocalHexPosition;
    use common::types::persistent_entity_id::{ComponentWithPersistentId, PersistentFactionId};
    use economy::TradeIntent::{Buy, Sell};
    use game_data::{
        ConstructableModuleId, ENERGY_CELL_ITEM_ID as ENERGY_CELLS, IRON_ORE_ITEM_ID as IRON,
        SILICA_ITEM_ID as SILICA, STORAGE_MODULE_ID,
    };
    use hexx::Hex;
    use persistence::data::ShipBehaviorSaveData;
    use ship_ai::ShipAiPlugin;
    use simulation::plugin::SimulationPlugin;
    use test_utils::helpers::*;
    use test_utils::test_app::TestApp;

    /// There's no way to get there.
    const ISOLATED_SECTOR: Hex = Hex::new(0, 5);
    const STATION: &str = "Station";
    const OTHER_STATION: &str = "Other Station";
    /// The last two are either not ours, or not able to get to the stations.
    const SHIPS: [&str; 5] = ["Ship 0", "Ship 1", "Ship 2", "Other Ship", "Lost Ship"];

    /// Everything is empty, and all ships have enough space for ten pieces of iron.
    /// Our station is going to be expanded with a storage module, which needs 100 of them.
    struct Universe {
        app: App,
        ships: [Entity; 5],
    }

    impl Universe {
        fn new() -> Self {
            let mut universe = TestApp::default()
                .with_one_tick_per_update()
                .with_setup(|app| {
                    app.add_plugins((PlayerCommandsPlugin, SimulationPlugin, ShipAiPlugin));
                });
            universe.sectors.add(LEFT_SECTOR);
            universe.sectors.add(ISOLATED_SECTOR);

            let [player, someone_else] = [PersistentFactionId::next(), PersistentFactionId::next()];
            for (name, x, owner) in [(STATION, 0.0, player), (OTHER_STATION, 200.0, someone_else)] {
                let storage_module = ConstructableModuleId::StorageModule(STORAGE_MODULE_ID);
                universe
                    .stations
                    .add(left(x, 200.0), name, owner)
                    .with_basic_modules()
                    .with_construction_site(vec![storage_module], 0.0);
            }
            for name in SHIPS {
                let (sector, owner) = match name {
                    "Other Ship" => (LEFT_SECTOR, someone_else),
                    "Lost Ship" => (ISOLATED_SECTOR, player),
                    _ => (LEFT_SECTOR, player),
                };
                universe.ships.add(
                    MOCK_TRANSPORT_SHIP_CONFIG_ID,
                    LocalHexPosition::new(sector, Vec2::ZERO),
                    0.0,
                    name,
                    ShipBehaviorSaveData::HoldPosition,
                    owner,
                );
            }

            let mut app = universe.build();
            app.insert_resource(LocalPlayerFaction { faction_id: player });
            let ships = SHIPS.map(|x| find_by_name(&mut app, x));
            for ship in ships {
                set_storage_space(&mut app, ship, IRON, 10);
            }
            Self { app, ships }
        }

        fn find(&mut self, name: &str) -> Entity {
            find_by_name(&mut self.app, name)
        }

        fn ids(&self) -> [PersistentShipId; 5] {
            self.ships.map(|x| get::<Ship>(&self.app, x).id())
        }

        /// Everything all of the ships could exchange with the station.
        fn exchanges_with(&mut self, station: &str) -> Vec<PossibleExchange> {
            let station = self.find(station).into();
            let ships = self.ids();
            let world = self.app.world_mut();
            world
                .run_system_once(move |mut orders: PossibleOrders| {
                    orders.exchanges(station, &ships)
                })
                .unwrap()
        }

        /// The target, what's going to happen, and how much all ships could exchange at most.
        fn summary(&mut self, station: &str) -> Vec<(&'static str, TradeIntent, ItemId, u32)> {
            let exchanges = self.exchanges_with(station).into_iter().map(|x| {
                let target = match x.target {
                    PersistentEntityId::Station(_) => "Station",
                    PersistentEntityId::ConstructionSite(_) => "Construction Site",
                    _ => "Something else",
                };
                (target, x.intent, x.item, x.maximum)
            });
            exchanges.collect()
        }
    }

    /// How much each of the ships would load or unload.
    fn split(exchange: &PossibleExchange, amount: u32) -> Vec<(PersistentShipId, u32)> {
        let tasks = exchange.split(amount).into_iter();
        let amounts = tasks.map(|(ship, task)| match task {
            RequestedTask::ExchangeWares { data, .. } => (ship, data.amount()),
            _ => panic!("Unexpected task: {task:?}"),
        });
        amounts.collect()
    }

    #[test]
    fn goods_can_be_loaded_and_unloaded() {
        let mut universe = Universe::new();
        assert!(universe.summary(STATION).is_empty());

        let station = universe.find(STATION);
        give(&mut universe.app, station, IRON, 25);
        assert_eq!(vec![("Station", Buy, IRON, 25)], universe.summary(STATION));

        // Three of the ships are able to get there, and each of them has enough space for ten.
        give(&mut universe.app, station, IRON, 100);
        assert_eq!(vec![("Station", Buy, IRON, 30)], universe.summary(STATION));

        for ship in universe.ships {
            give(&mut universe.app, ship, IRON, 4);
            give(&mut universe.app, ship, SILICA, 1);
        }
        assert_eq!(
            vec![
                // Silica is smaller, but it still takes up the space for a piece of iron
                ("Station", Buy, IRON, 15),
                ("Station", Sell, SILICA, 3),
                ("Station", Sell, IRON, 12),
                // Nobody needs silica in here
                ("Construction Site", Sell, IRON, 12),
            ],
            universe.summary(STATION)
        );
    }

    #[test]
    fn construction_sites_only_accept_what_they_need() {
        let mut universe = Universe::new();
        let ship = universe.ships[0];
        set_storage_space(&mut universe.app, ship, IRON, 200);
        give(&mut universe.app, ship, IRON, 150);
        assert_eq!(
            vec![
                ("Station", Sell, IRON, 150),
                ("Construction Site", Sell, IRON, 100)
            ],
            universe.summary(STATION)
        );

        let exchanges = universe.exchanges_with(STATION);
        let expected = vec![(universe.ids()[0], 100)];
        assert_eq!(expected, split(&exchanges[1], u32::MAX));
    }

    #[test]
    fn energy_cells_can_only_be_unloaded_at_generators() {
        let mut universe = Universe::new();
        let supplies = |universe: &mut Universe| {
            let generators = universe.app.world().resource::<GeneratorIdMap>();
            let generator = *generators.get_entity(&LEFT_SECTOR).unwrap();
            let ships = universe.ids();
            let world = universe.app.world_mut();
            world
                .run_system_once(move |mut orders: PossibleOrders| {
                    orders.generator_supplies(generator, &ships)
                })
                .unwrap()
        };
        assert!(supplies(&mut universe).is_empty());

        for ship in universe.ships {
            for item in [ENERGY_CELLS, IRON] {
                give(&mut universe.app, ship, item, 2);
            }
        }
        let supplies = supplies(&mut universe);
        let [exchange] = supplies.as_slice() else {
            panic!("Expected a single one: {supplies:?}");
        };
        assert_eq!(PersistentEntityId::Generator(LEFT_SECTOR), exchange.target);
        assert_eq!((Sell, ENERGY_CELLS), (exchange.intent, exchange.item));
        // Two for each of the ships that are ours and able to get there
        assert_eq!(6, exchange.maximum);
    }

    #[test]
    fn whatever_has_been_delivered_to_a_construction_site_stays_there() {
        let mut universe = Universe::new();
        let station = universe.find(STATION);
        let station = get::<Station>(&universe.app, station);
        let construction_site = station.construction_site.unwrap().into();
        give(&mut universe.app, construction_site, IRON, 10);
        assert!(universe.summary(STATION).is_empty());
    }

    #[test]
    fn goods_of_someone_else_are_off_limits() {
        let mut universe = Universe::new();
        let station = universe.find(OTHER_STATION);
        give(&mut universe.app, station, IRON, 100);
        for ship in universe.ships {
            give(&mut universe.app, ship, IRON, 5);
        }
        assert!(universe.summary(OTHER_STATION).is_empty());
    }

    #[test]
    fn goods_are_split_between_as_few_ships_as_possible() {
        let mut universe = Universe::new();
        let station = universe.find(STATION);
        give(&mut universe.app, station, IRON, 1000);
        let ships = universe.ships;
        set_storage_space(&mut universe.app, ships[1], IRON, 50);

        let exchanges = universe.exchanges_with(STATION);
        let [exchange] = exchanges.as_slice() else {
            panic!("Expected a single one: {exchanges:?}");
        };
        let ids = universe.ids();
        assert_eq!(70, exchange.maximum);
        assert_eq!(
            vec![ids[1], ids[0], ids[2]],
            exchange.ships().collect::<Vec<_>>()
        );

        assert!(split(exchange, 0).is_empty());
        assert_eq!(vec![(ids[1], 50)], split(exchange, 50));
        assert_eq!(vec![(ids[1], 50), (ids[0], 1)], split(exchange, 51));
        let everything = vec![(ids[1], 50), (ids[0], 10), (ids[2], 10)];
        assert_eq!(everything, split(exchange, 70));

        for (ship, task) in exchange.split(55) {
            let world = universe.app.world_mut();
            let faction = world.resource::<LocalPlayerFaction>().faction_id;
            world.write_message(IssuedPlayerCommand {
                faction,
                command: PlayerCommand::GiveTask {
                    ships: vec![ship],
                    task,
                    insertion_mode: TaskInsertionMode::Append,
                },
            });
        }
        run_until(&mut universe.app, 5000, "all goods to be loaded", |app| {
            ships.map(|x| stored(app, x, IRON)) == [5, 50, 0, 0, 0]
        });
        assert_eq!(945, stored(&universe.app, station, IRON));
    }
}
