use crate::task_creation::TaskCreator;
use crate::task_lifecycle::warn_about_error;
use crate::utility::danger::DangerSearch;
use crate::utility::item_exchange::InventoryParams;
use crate::utility::market::{Market, TradeFilter};
use crate::utility::trade_plan::TradePlan;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Entity, Or, Query, With, Without};
use common::commands::{InsertTaskIntoQueueCommand, TaskInsertionMode};
use common::components::task_queue::TaskQueue;
use common::components::{
    CargoCrate, ClosedGate, ConstructionSite, DockingBay, Gate, Generator, InSector, Owner,
    PulledBy, Sector, Station, TuggedBy, Wreck,
};
use common::constants::BevyResult;
use common::sector_ownership::SectorOwnership;
use common::types::entity_wrappers::TypedEntity;
use common::types::persistent_entity_id::ComponentWithPersistentId;
use economy::{BuyOrders, ExchangeWareData, SellOrders};
use navigation::Distances;

/// Finds the best deals for ships, and makes sure that they are going to fulfill them.
///
/// Every trade influences which deals are available for the next ship.
/// That's why ships need to be processed one after another, and why their tasks are created right away instead of sending
/// an [InsertTaskIntoQueueCommand], which would only be processed once all of them have already made their decision.
#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
pub(crate) struct Broker<'w, 's> {
    /// There's no way to trade with a station if we can't dock there.
    traders: Query<
        'w,
        's,
        (
            Entity,
            Option<&'static Station>,
            Option<&'static ConstructionSite>,
            Option<&'static InSector<Generator>>,
            Option<&'static Gate>,
            Option<&'static CargoCrate>,
            Option<&'static Wreck>,
        ),
        (
            Or<(
                With<InSector<Station>>,
                With<InSector<ConstructionSite>>,
                With<InSector<Generator>>,
                With<InSector<Gate>>,
                With<InSector<CargoCrate>>,
                With<InSector<Wreck>>,
            )>,
            // Nobody runs after a wreck that's about to be recycled
            Without<TuggedBy>,
            Without<PulledBy>,
            Or<(With<DockingBay>, Without<Station>)>,
            Or<(With<BuyOrders>, With<SellOrders>)>,
        ),
    >,
    suppliers: Suppliers<'w, 's>,
    sectors: Query<'w, 's, &'static Sector>,
    danger: DangerSearch<'w, 's>,
    task_creator: TaskCreator<'w, 's>,
    pub distances: Distances<'w, 's>,
}

/// The only one a ship is trading for, see [TradeAssignment](common::types::trade_assignment::TradeAssignment).
pub(crate) struct AssignedBuilding {
    /// Everything the ship delivers goods to. That might also be the construction site of a station.
    pub buyers: Vec<Entity>,
    /// Whose products are sold by the ship.
    pub seller: Option<Entity>,
    /// Whether the ship also delivers something if there's no profit to be made.
    pub at_any_price: bool,
}

/// Knows whose traders deliver something to which generators and gates.
#[derive(SystemParam)]
struct Suppliers<'w, 's> {
    generators: Query<'w, 's, &'static Generator>,
    closed_gates: Query<'w, 's, &'static ClosedGate>,
    ownership: SectorOwnership<'w, 's>,
    owners: Query<'w, 's, &'static Owner>,
}

impl Suppliers<'_, '_> {
    /// Whoever delivers energy cells to a dormant generator claims its sector, and running ones keep the stations of their
    /// owner alive. Nobody ever gets anything back from a gate either. So that's only a good idea if the player wants it.
    fn may_sell_to(&self, ship: Entity, buyer: Entity) -> bool {
        let generator = self.generators.get(buyer).ok().map(|x| &x.suppliers);
        let gate = self.closed_gates.get(buyer).ok().map(|x| &x.suppliers);
        let Some(suppliers) = generator.or(gate) else {
            return true;
        };
        self.owners.get(ship).is_ok_and(|x| {
            suppliers.contains(&x.faction_id)
                && (gate.is_none() || self.ownership.may_open(x.faction_id, buyer.into()))
        })
    }
}

impl Broker<'_, '_> {
    /// Collects all offers which are available right now.
    ///
    /// Production and other ships influence prices all the time, so there's no point in keeping this in between ticks.
    /// It's also rather expensive, so it shouldn't be done unless there's a ship that wants to trade.
    #[must_use]
    pub fn create_market(&self) -> Market {
        // If multiple traders ask for the same price, the first one is preferred.
        // Entities are different every time a universe is loaded, so they need to be sorted by their persistent ids.
        let mut traders: Vec<_> = self
            .traders
            .iter()
            .map(
                |(entity, station, site, generator, gate, cargo_crate, wreck)| {
                    let sector = generator.and_then(|x| self.sectors.get(x.sector().into()).ok());
                    let id = (
                        station.map(|x| x.id()),
                        site.map(|x| x.id),
                        sector.map(|x| (x.coordinate.x, x.coordinate.y)),
                        gate.map(|x| x.id()),
                        cargo_crate.map(|x| x.id()),
                        wreck.map(|x| x.id()),
                    );
                    (id, entity)
                },
            )
            .collect();
        traders.sort_unstable();

        let mut market = Market::new(self.danger.find());
        for (_, entity) in traders {
            self.update_market(&mut market, entity);
        }
        market
    }

    /// Makes the ship buy something in order to sell it somewhere else, if there's any profit in doing so.
    pub fn buy_and_sell(&mut self, market: &mut Market, ship: Entity) {
        if let Some(plan) = self.find_trade_run(market, ship, TradeFilter::default()) {
            self.start_trade_run(market, ship, plan);
        }
    }

    /// Same as [Self::buy_and_sell], but only for the building this ship is assigned to.
    ///
    /// If there's no profit to be made, the owner decides whether the ship still buys whatever is needed there.
    /// That's never necessary for selling: The fuller a station gets, the cheaper are its goods.
    pub fn buy_and_sell_for(
        &mut self,
        market: &mut Market,
        ship: Entity,
        building: &AssignedBuilding,
    ) {
        let supply = TradeFilter {
            buyers: Some(&building.buyers),
            ..Default::default()
        };
        let sell = TradeFilter {
            sellers: Some(building.seller.as_slice()),
            ..Default::default()
        };
        let supply_at_any_price = TradeFilter {
            ignore_costs: true,
            ..supply
        };

        let mut plan = self.find_trade_run(market, ship, supply);
        if let Some(sale) = self.find_trade_run(market, ship, sell)
            && (plan.as_ref()).is_none_or(|x| sale.income.is_better_than(&x.income))
        {
            plan = Some(sale);
        }
        if plan.is_none() && building.at_any_price {
            plan = self.find_trade_run(market, ship, supply_at_any_price);
        }
        if let Some(plan) = plan {
            self.start_trade_run(market, ship, plan);
        }
    }

    fn find_trade_run(
        &mut self,
        market: &Market,
        ship: Entity,
        filter: TradeFilter,
    ) -> Option<TradePlan> {
        let inventories = &self.task_creator.params.inventories;
        let inventory = inventories.inventories.get(ship).ok()?;
        let position = self.distances.position_of(ship)?;
        let faction = self.suppliers.owners.get(ship).ok().map(|x| x.faction_id);
        market.find_best_trade_run(
            position,
            inventory,
            &inventories.item_manifest,
            filter,
            // Whoever assigned a ship to a generator wants to have it supplied, no matter whether other traders do that
            |buyer| filter.buyers.is_some() || self.suppliers.may_sell_to(ship, buyer),
            |from, to| {
                let is_dangerous = faction.is_some_and(|x| market.danger().threatens(x, to.sector));
                (!is_dangerous).then(|| self.distances.between(from, to))?
            },
        )
    }

    fn start_trade_run(&mut self, market: &mut Market, ship: Entity, plan: TradePlan) {
        let buy = ExchangeWareData::Buy(plan.item_id, plan.amount);
        let sell = ExchangeWareData::Sell(plan.item_id, plan.amount);
        let result = self
            .exchange_wares(ship, plan.seller, buy)
            .and_then(|_| self.exchange_wares(ship, plan.buyer, sell));

        self.finish_trade(market, ship, [plan.seller, plan.buyer], result);
    }

    /// Makes the ship sell whatever is the most valuable thing inside its inventory.
    ///
    /// This only takes care of a single item and buyer, so there might still be something left afterwards.
    ///
    /// # Returns
    /// Whether there is someone who wants to have any of it.
    pub fn sell_cargo(&mut self, market: &mut Market, ship: Entity) -> bool {
        self.sell_cargo_to(market, ship, None)
    }

    /// Same as [Self::sell_cargo], but the building this ship is assigned to comes first.
    /// Everyone else only gets what isn't needed there, otherwise the ship would never get rid of it.
    pub fn sell_cargo_for(
        &mut self,
        market: &mut Market,
        ship: Entity,
        building: &AssignedBuilding,
    ) -> bool {
        self.sell_cargo_to(market, ship, Some(&building.buyers))
            || self.sell_cargo_to(market, ship, None)
    }

    /// Nobody else gets anything if there's a list of buyers.
    fn sell_cargo_to(
        &mut self,
        market: &mut Market,
        ship: Entity,
        buyers: Option<&[Entity]>,
    ) -> bool {
        let inventories = &self.task_creator.params.inventories;
        let (Ok(inventory), Some(position)) = (
            inventories.inventories.get(ship),
            self.distances.position_of(ship),
        ) else {
            return false;
        };
        let faction = self.suppliers.owners.get(ship).ok().map(|x| x.faction_id);
        let Some(sale) = market.find_best_sale(
            ship,
            position,
            inventory,
            |buyer| match buyers {
                Some(buyers) => buyers.contains(&buyer),
                None => self.suppliers.may_sell_to(ship, buyer),
            },
            |from, to| {
                let is_dangerous = faction.is_some_and(|x| market.danger().threatens(x, to.sector));
                (!is_dangerous).then(|| self.distances.between(from, to))?
            },
        ) else {
            return false;
        };

        let sell = ExchangeWareData::Sell(sale.item_id, sale.amount);
        let result = self.exchange_wares(ship, sale.buyer, sell);

        self.finish_trade(market, ship, [sale.buyer], result);
        true
    }

    pub fn inventories(&self) -> &InventoryParams<'_, '_> {
        &self.task_creator.params.inventories
    }

    /// The tasks of all ships.
    pub fn task_queues(&self) -> impl Iterator<Item = (Entity, &TaskQueue)> {
        self.task_creator.task_queues()
    }

    fn exchange_wares(
        &mut self,
        ship: Entity,
        target: TypedEntity,
        exchange_data: ExchangeWareData,
    ) -> BevyResult {
        let docking_places = &self.task_creator.params.requirements.docking_places;
        let task = docking_places.create_task(target, exchange_data);
        self.task_creator.execute(&InsertTaskIntoQueueCommand {
            entity: ship,
            task,
            insertion_mode: TaskInsertionMode::Append,
        })
    }

    /// The next ship needs to know about the prices and amounts that are left over by this one.
    fn finish_trade<const N: usize>(
        &self,
        market: &mut Market,
        ship: Entity,
        trading_partners: [TypedEntity; N],
        result: BevyResult,
    ) {
        if let Err(error) = result {
            warn_about_error("planning", "a trade", ship, error);
        }

        for entity in trading_partners {
            self.update_market(market, entity.into());
        }
    }

    fn update_market(&self, market: &mut Market, entity: Entity) {
        let inventories = self.inventories();
        if let Ok(inventory) = inventories.inventories.get(entity)
            && let Some(position) = self.distances.position_of(entity)
        {
            market.update(
                entity,
                position,
                inventory,
                inventories.buy_orders.get(entity).ok(),
                inventories.sell_orders.get(entity).ok(),
                &inventories.item_manifest,
            );
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::test_helpers::*;
    use bevy::prelude::{App, Vec2, With};
    use common::components::{CargoCrate, IsDocked};
    use common::session_data::ShipConfigId;
    use common::session_data::ship_configs::{
        MOCK_HARVESTING_SHIP_CONFIG_ID, MOCK_MINING_SHIP_CONFIG_ID, MOCK_TRANSPORT_SHIP_CONFIG_ID,
    };
    use common::types::celestial_mass::{CelestialMass, SolarMass};
    use common::types::persistent_entity_id::PersistentFactionId;
    use economy::{Inventory, TradeOrder};
    use game_data::{
        ConstructableModuleId, DOCKING_MODULE_T0_ID, HYDROGEN_ITEM_ID, IRON_ORE_ITEM_ID, ItemId,
        PlanetBuildingId, STORAGE_MODULE_T0_ID,
    };
    use persistence::data::{
        AutoMineStateSaveData, CelestialKindSaveData, InventorySaveData, ShipBehaviorSaveData,
    };
    use rstest::rstest;
    use universe_builder::celestial_builder::SectorCelestialBuilder;

    const CARGO: u32 = 3;
    const BUYERS: [&str; 2] = ["Buyer", "Other Buyer"];

    fn miner() -> (ItemId, ShipConfigId, ShipBehaviorSaveData) {
        let behavior = ShipBehaviorSaveData::AutoMine {
            mined_ore: IRON_ORE_ITEM_ID,
            state: AutoMineStateSaveData::Trading,
        };
        (IRON_ORE_ITEM_ID, MOCK_MINING_SHIP_CONFIG_ID, behavior)
    }

    fn harvester() -> (ItemId, ShipConfigId, ShipBehaviorSaveData) {
        let behavior = ShipBehaviorSaveData::AutoHarvest {
            harvested_gas: HYDROGEN_ITEM_ID,
            state: AutoMineStateSaveData::Trading,
        };
        (HYDROGEN_ITEM_ID, MOCK_HARVESTING_SHIP_CONFIG_ID, behavior)
    }

    /// Two empty stations in need of the same item, and a bunch of ships right in between which want to get rid of it.
    fn create_app(
        (item, config, behavior): (ItemId, ShipConfigId, ShipBehaviorSaveData),
        ships: usize,
    ) -> App {
        let mut universe = create_test_app();
        universe.sectors.add(LEFT_SECTOR);

        for (i, name) in BUYERS.into_iter().enumerate() {
            let position = left(i as f32 * 400.0 - 200.0, 0.0);
            let station = universe
                .stations
                .add(position, name, PersistentFactionId::next());
            station
                .with_storage(1, STORAGE_MODULE_T0_ID)
                .with_docking(1, DOCKING_MODULE_T0_ID)
                .with_buys(vec![item]);
            station.inventory = Some(InventorySaveData::default());
        }

        for i in 0..ships {
            universe
                .ships
                .add(
                    config,
                    left(0.0, i as f32),
                    0.0,
                    format!("Ship {i}"),
                    behavior,
                    PersistentFactionId::next(),
                )
                .inventory = InventorySaveData {
                items: vec![(item, CARGO)],
            };
        }
        universe.build()
    }

    /// The amount each of the buyers is going to receive.
    fn planned_deliveries(app: &mut App, item: ItemId) -> [u32; 2] {
        BUYERS.map(|name| {
            let entity = find_by_name(app, name);
            get::<Inventory>(app, entity)
                .get(&item)
                .map_or(0, |x| x.planned_incoming)
        })
    }

    #[rstest]
    #[case::miner(miner())]
    #[case::harvester(harvester())]
    fn ships_spread_out_when_selling_their_cargo(
        #[case] ship: (ItemId, ShipConfigId, ShipBehaviorSaveData),
    ) {
        let item = ship.0;
        let mut app = create_app(ship, 6);
        run_ticks(&mut app, 2);

        assert_eq!([3 * CARGO, 3 * CARGO], planned_deliveries(&mut app, item));
    }

    #[rstest]
    #[case::miner(miner())]
    #[case::harvester(harvester())]
    fn ships_do_not_sell_more_than_requested(
        #[case] ship: (ItemId, ShipConfigId, ShipBehaviorSaveData),
    ) {
        const SHIPS: usize = 1000;
        let item = ship.0;
        let mut app = create_app(ship, SHIPS);
        run_ticks(&mut app, 2);

        for name in BUYERS {
            let buyer = find_by_name(&mut app, name);
            let order = &get::<BuyOrders>(&app, buyer).orders()[&item];
            assert_eq!(0, order.amount, "{name} should be fully supplied");
            assert!(get::<Inventory>(&app, buyer).ratio() <= 1.0);
        }

        let deliveries: u32 = planned_deliveries(&mut app, item).iter().sum();
        assert_eq!(2 * deliveries, total_planned(&mut app, item));

        let busy_ships = (0..SHIPS)
            .filter(|i| {
                let ship = find_by_name(&mut app, &format!("Ship {i}"));
                !is_idle(&app, ship)
            })
            .count() as u32;
        assert!(busy_ships >= deliveries.div_ceil(CARGO));
        assert!(busy_ships < SHIPS as u32);
    }

    /// Miners are the only ones who sell something they already have on board, everyone else has to buy it first.
    #[test]
    fn traders_pick_up_whatever_somebody_has_dropped() {
        let mut universe = create_test_app();
        let owner = PersistentFactionId::next();
        universe.sectors.add(LEFT_SECTOR);
        let station = universe.stations.add(left(100.0, 0.0), "Buyer", owner);
        station
            .with_storage(1, STORAGE_MODULE_T0_ID)
            .with_docking(1, DOCKING_MODULE_T0_ID)
            .with_buys(vec![IRON_ORE_ITEM_ID]);
        station.inventory = Some(InventorySaveData::default());
        universe.add_cargo_crate(left(-100.0, 0.0), vec![(IRON_ORE_ITEM_ID, CARGO)]);
        universe.add_ship(
            MOCK_TRANSPORT_SHIP_CONFIG_ID,
            left(0.0, 0.0),
            "Trader",
            ShipBehaviorSaveData::AutoTrade,
        );

        let mut app = universe.build();
        let trader = find_by_name(&mut app, "Trader");
        run_until(&mut app, 100, "the trader to notice it", |app| {
            !is_idle(app, trader)
        });
        let expected = [
            "MoveToEntity",
            "TransferItems",
            "MoveToEntity",
            "RequestAccess",
            "DockAtEntity",
            "ExchangeWares",
        ];
        assert_eq!(expected.as_slice(), planned_tasks(&app, trader));

        let buyer = find_by_name(&mut app, "Buyer");
        run_until(&mut app, 2000, "the goods to be delivered", |app| {
            stored(app, buyer, IRON_ORE_ITEM_ID) == CARGO
        });
        assert_eq!(0, count::<With<CargoCrate>>(&mut app));
    }

    /// The materials for its next building are brought to the spaceport, not to the construction site.
    #[test]
    fn traders_land_on_planets_to_deliver_materials() {
        let mut universe = create_test_app();
        let owner = PersistentFactionId::next();
        let terrestrial = CelestialKindSaveData::Terrestrial { ores: Vec::new() };
        let planet = SectorCelestialBuilder::new(terrestrial, Vec2::new(0.0, 200.0));
        let planet_id = planet.id;
        let star = SectorCelestialBuilder::new(CelestialKindSaveData::Star, Vec2::ZERO);
        let sun = CelestialMass::SolarMass(SolarMass::from_solar_mass(1, 0));
        let sector = universe.sectors.add(LEFT_SECTOR).with_owner(owner);
        sector
            .with_celestial(star.with_mass(sun))
            .with_celestial(planet);
        let building = PlanetBuildingId::from_name("storage");
        let colony = universe.stations.add(left(0.0, 200.0), "Colony", owner);
        colony
            .with_colony(planet_id)
            .with_construction_site(vec![ConstructableModuleId::PlanetBuilding(building)]);
        let steel_beam = ItemId::from_name("steel_beam_item");
        universe.add_cargo_crate(left(-100.0, 0.0), vec![(steel_beam, 5)]);
        universe.ships.add(
            MOCK_TRANSPORT_SHIP_CONFIG_ID,
            left(0.0, 0.0),
            0.0,
            "Trader",
            ShipBehaviorSaveData::AutoTrade,
            owner,
        );

        let mut app = universe.build();
        let trader = find_by_name(&mut app, "Trader");
        run_until(&mut app, 100, "the trader to notice it", |app| {
            !is_idle(app, trader)
        });
        let expected = [
            "MoveToEntity",
            "TransferItems",
            "MoveToEntity",
            "RequestAccess",
            "DockAtEntity",
            "ExchangeWares",
        ];
        assert_eq!(expected.as_slice(), planned_tasks(&app, trader));

        let site = single::<ConstructionSite>(&mut app);
        run_until(&mut app, 2000, "the materials to be delivered", |app| {
            stored(app, site, steel_beam) == 5
        });
        let colony = find_by_name(&mut app, "Colony");
        assert_eq!(colony, Entity::from(get::<IsDocked>(&app, trader).at));
    }
}
