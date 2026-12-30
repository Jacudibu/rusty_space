use crate::utility::broker::{AssignedBuilding, Broker};
use crate::utility::idle_ships::IdleShips;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Commands, Entity, Query, Res};
use common::components::{Owner, Station};
use common::simulation_time::SimulationTime;
use common::types::behavior_builder::BehaviorBuilder;
use common::types::entity_id_map::{GeneratorIdMap, StationIdMap};
use common::types::ship_behaviors::AssignedTradeBehavior;
use common::types::trade_assignment::{SuppliedBuilding, TradeAssignment};

/// Finds the buildings ships are assigned to.
#[derive(SystemParam)]
pub struct AssignedBuildings<'w, 's> {
    station_ids: Res<'w, StationIdMap>,
    generator_ids: Res<'w, GeneratorIdMap>,
    stations: Query<'w, 's, &'static Station>,
    owners: Query<'w, 's, &'static Owner>,
}

impl AssignedBuildings<'_, '_> {
    /// Returns None if it doesn't exist anymore, or if it belongs to somebody else by now.
    fn find(&self, ship: Entity, assignment: TradeAssignment) -> Option<AssignedBuilding> {
        let building: Entity = match assignment.building() {
            SuppliedBuilding::Station(id) => (*self.station_ids.get_entity(&id)?).into(),
            SuppliedBuilding::Generator(sector) => {
                (*self.generator_ids.get_entity(&sector)?).into()
            }
        };
        let is_ours = match (self.owners.get(building), self.owners.get(ship)) {
            (Ok(building), Ok(ship)) => building.faction_id == ship.faction_id,
            // Dormant generators are there for everyone, that's how sectors are claimed
            (Err(_), _) => matches!(assignment.building(), SuppliedBuilding::Generator(_)),
            _ => false,
        };
        if !is_ours {
            return None;
        }

        let (is_supplied, is_selling, at_any_price) = match assignment {
            TradeAssignment::Supplier { at_any_price, .. } => (true, false, at_any_price),
            TradeAssignment::Seller { .. } => (false, true, false),
            TradeAssignment::StationTrader { at_any_price, .. } => (true, true, at_any_price),
        };
        let mut buyers = Vec::new();
        if is_supplied {
            buyers.push(building);
            let station = self.stations.get(building).ok();
            buyers.extend(station.and_then(|x| x.construction_site).map(Entity::from));
        }
        Some(AssignedBuilding {
            buyers,
            seller: is_selling.then_some(building),
            at_any_price,
        })
    }
}

pub fn handle_idle_ships(
    mut commands: Commands,
    simulation_time: Res<SimulationTime>,
    mut ships: IdleShips<AssignedTradeBehavior>,
    buildings: AssignedBuildings,
    mut broker: Broker,
) {
    let mut market = None;

    for ship in ships.take_due() {
        let Some(building) = buildings.find(ship.entity, ship.behavior.assignment) else {
            // It's up to the owner to come up with something else
            BehaviorBuilder::HoldPosition.build_and_replace_component(
                commands.entity(ship.entity),
                simulation_time.now().into(),
            );
            continue;
        };

        let market = market.get_or_insert_with(|| broker.create_market());
        if !broker.sell_cargo_for(market, ship.entity, &building) {
            broker.buy_and_sell_for(market, ship.entity, &building);
        }
    }
}

#[cfg(test)]
mod test {
    use crate::test_helpers::*;
    use bevy::prelude::{App, Entity};
    use common::components::{Owner, Station};
    use common::session_data::ship_configs::MOCK_TRANSPORT_SHIP_CONFIG_ID;
    use common::types::entity_id_map::{GeneratorIdMap, StationIdMap};
    use common::types::persistent_entity_id::{PersistentFactionId, PersistentStationId};
    use common::types::ship_role::ShipRole;
    use common::types::trade_assignment::{SuppliedBuilding, TradeAssignment};
    use economy::{Inventory, PriceSetting};
    use game_data::{
        ConstructableModuleId, ENERGY_CELL_ITEM_ID as ENERGY_CELLS, IRON_ORE_ITEM_ID as IRON,
        ItemId, REFINED_METALS_ITEM_ID as METALS, SILICA_ITEM_ID as SILICA, STORAGE_MODULE_T0_ID,
    };
    use persistence::data::{InventorySaveData, ShipBehaviorSaveData};
    use rstest::rstest;
    use test_utils::test_app::TestApp;

    /// How a station trades with something: whether it buys that, and for how much.
    type Trade = (ItemId, bool, u32);

    /// Buys iron and sells metals. There's always something else that pays off more.
    const FORGE: (&str, &[Trade]) = ("Forge", &[(IRON, true, 60), (METALS, false, 100)]);
    const MINE: (&str, &[Trade]) = ("Mine", &[(IRON, false, 50)]);
    const EXPENSIVE_MINE: (&str, &[Trade]) = ("Mine", &[(IRON, false, 70)]);
    const CUSTOMER: (&str, &[Trade]) = ("Customer", &[(METALS, true, 110)]);
    const STINGY_CUSTOMER: (&str, &[Trade]) = ("Customer", &[(METALS, true, 90)]);
    const DISTRACTIONS: [(&str, &[Trade]); 2] = [
        ("Other Forge", &[(IRON, true, 900), (METALS, false, 1)]),
        ("Silica", &[(SILICA, false, 1)]),
    ];

    struct TestUniverse {
        app: App,
        ship: Entity,
    }

    impl TestUniverse {
        /// The assignment is about the first station. Whatever is sold is also in stock.
        /// Stations that don't trade with anything are still being built.
        fn new(
            stations: &[(&str, &[Trade])],
            assign: impl Fn(PersistentStationId) -> TradeAssignment,
        ) -> Self {
            Self::new_with(stations, assign, |_| {})
        }

        fn new_with(
            stations: &[(&str, &[Trade])],
            assign: impl Fn(PersistentStationId) -> TradeAssignment,
            add_more: impl FnOnce(&mut TestApp),
        ) -> Self {
            let faction = PersistentFactionId::next();
            let mut universe = create_test_app();
            universe.sectors.add(LEFT_SECTOR);
            let mut ids = Vec::new();
            for (i, (name, trades)) in stations.iter().enumerate() {
                let position = left(i as f32 * 100.0 - 200.0, 200.0);
                let items = |is_buying: bool| {
                    let trades = trades.iter().filter(move |x| x.1 == is_buying);
                    trades.map(|x| x.0).collect::<Vec<_>>()
                };
                let station = universe
                    .stations
                    .add(position, *name, faction)
                    .with_basic_modules()
                    .with_buys(items(true))
                    .with_sells(items(false));
                ids.push(station.id);
                if trades.is_empty() {
                    station.with_construction_site(vec![ConstructableModuleId::StorageModule(
                        STORAGE_MODULE_T0_ID,
                    )]);
                }
                let stock = items(false).into_iter().map(|x| (x, 100)).collect();
                station.inventory = Some(InventorySaveData { items: stock });
                let price_of = |item: ItemId| {
                    let trade = trades.iter().find(|x| x.0 == item).unwrap();
                    Some(PriceSetting::Fixed(trade.2))
                };
                for order in &mut station.buy_orders.as_mut().unwrap().orders {
                    order.price_setting = price_of(order.item_id);
                }
                for order in &mut station.sell_orders.as_mut().unwrap().orders {
                    order.price_setting = price_of(order.item_id);
                }
            }
            let assignment = assign(ids[0]);
            universe.ships.add(
                MOCK_TRANSPORT_SHIP_CONFIG_ID,
                left(0.0, 0.0),
                0.0,
                "Ship",
                ShipBehaviorSaveData::AssignedTrade { assignment },
                faction,
            );
            add_more(&mut universe);

            let mut app = universe.build();
            let ship = find_by_name(&mut app, "Ship");
            Self { app, ship }
        }

        /// Where the ship is going to buy which item, and where that's going to end up.
        fn trade_run(&mut self) -> Option<(String, ItemId, String)> {
            let mut result = (None, None);
            let names: Vec<_> = self
                .app
                .world_mut()
                .query::<(Entity, &bevy::prelude::Name, &Inventory)>()
                .iter(self.app.world())
                .filter(|(entity, _, _)| *entity != self.ship)
                .flat_map(|(_, name, inventory)| {
                    let items = [IRON, METALS, SILICA, ENERGY_CELLS].into_iter();
                    items.filter_map(move |item| {
                        let element = inventory.get(&item)?;
                        let planned = (element.planned_selling, element.planned_incoming);
                        Some((name.to_string(), item, planned))
                    })
                })
                .collect();
            for (name, item, (selling, incoming)) in names {
                if selling > 0 {
                    result.0 = Some((name.clone(), item));
                }
                if incoming > 0 {
                    result.1 = Some(name);
                }
            }
            let (seller, item) = result.0?;
            Some((seller, item, result.1?))
        }
    }

    fn supplier(at_any_price: bool) -> impl Fn(PersistentStationId) -> TradeAssignment {
        move |id| TradeAssignment::Supplier {
            building: SuppliedBuilding::Station(id),
            at_any_price,
        }
    }

    fn seller(station: PersistentStationId) -> TradeAssignment {
        TradeAssignment::Seller { station }
    }

    fn station_trader(at_any_price: bool) -> impl Fn(PersistentStationId) -> TradeAssignment {
        move |station| TradeAssignment::StationTrader {
            station,
            at_any_price,
        }
    }

    const SUPPLY: Option<(&str, ItemId, &str)> = Some(("Mine", IRON, "Forge"));
    const SELL: Option<(&str, ItemId, &str)> = Some(("Forge", METALS, "Customer"));

    #[rstest]
    #[case::supplier(supplier(true), &[MINE, CUSTOMER], SUPPLY)]
    #[case::supplier_without_profit(supplier(true), &[EXPENSIVE_MINE, CUSTOMER], SUPPLY)]
    #[case::greedy_supplier(supplier(false), &[MINE, CUSTOMER], SUPPLY)]
    #[case::greedy_supplier_without_profit(supplier(false), &[EXPENSIVE_MINE, CUSTOMER], None)]
    #[case::supplier_without_goods(supplier(true), &[CUSTOMER], None)]
    #[case::seller(seller, &[MINE, CUSTOMER], SELL)]
    #[case::seller_without_profit(seller, &[MINE, STINGY_CUSTOMER], None)]
    #[case::trader_supplies(station_trader(true), &[MINE, STINGY_CUSTOMER], SUPPLY)]
    #[case::trader_sells(station_trader(true), &[EXPENSIVE_MINE, CUSTOMER], SELL)]
    #[case::trader_without_profit(
        station_trader(true), &[EXPENSIVE_MINE, STINGY_CUSTOMER], SUPPLY
    )]
    #[case::greedy_trader_without_profit(
        station_trader(false), &[EXPENSIVE_MINE, STINGY_CUSTOMER], None
    )]
    fn ships_only_trade_for_their_station(
        #[case] assign: impl Fn(PersistentStationId) -> TradeAssignment,
        #[case] partners: &[(&str, &[Trade])],
        #[case] expected: Option<(&str, ItemId, &str)>,
        #[values(false, true)] is_distracted: bool,
    ) {
        let mut stations = vec![FORGE];
        stations.extend(partners);
        if is_distracted {
            // Both of them are part of better deals, but those aren't any of our business.
            let silica_buyer: (&str, &[Trade]) = ("Glassworks", &[(SILICA, true, 900)]);
            stations.extend([DISTRACTIONS[1], silica_buyer]);
        }
        let mut universe = TestUniverse::new(&stations, assign);
        run_ticks(&mut universe.app, 2);
        let expected =
            expected.map(|(seller, item, buyer)| (seller.to_string(), item, buyer.to_string()));
        assert_eq!(expected, universe.trade_run());
    }

    /// The other forge pays a lot more, and also sells everything for less.
    #[test]
    fn better_deals_with_others_are_ignored() {
        let stations = [FORGE, MINE, CUSTOMER, DISTRACTIONS[0]];
        for (assign, expected) in [
            (Box::new(supplier(true)) as Box<dyn Fn(_) -> _>, SUPPLY),
            (Box::new(seller), SELL),
        ] {
            let mut universe = TestUniverse::new(&stations, assign);
            run_ticks(&mut universe.app, 2);
            let (seller, item, buyer) = universe.trade_run().unwrap();
            assert_eq!(expected, Some((seller.as_str(), item, buyer.as_str())));
        }
    }

    #[test]
    fn deliveries_arrive() {
        let mut universe = TestUniverse::new(&[FORGE, EXPENSIVE_MINE], supplier(true));
        let forge = find_by_name(&mut universe.app, "Forge");
        run_until(&mut universe.app, 5000, "all of the iron", |app| {
            stored(app, forge, IRON) == 100
        });
        assert_eq!(0, total_planned(&mut universe.app, IRON));
    }

    /// Nobody would ever be able to use the space otherwise.
    #[rstest]
    #[case::needed(IRON, "Forge")]
    #[case::not_needed(SILICA, "Glassworks")]
    fn remaining_cargo_goes_to_whoever_needs_it(#[case] item: ItemId, #[case] expected: &str) {
        let glassworks: (&str, &[Trade]) = ("Glassworks", &[(SILICA, true, 900)]);
        let stations = [FORGE, DISTRACTIONS[0], glassworks];
        let mut universe = TestUniverse::new(&stations, supplier(true));
        give(&mut universe.app, universe.ship, item, 5);
        let target = find_by_name(&mut universe.app, expected);
        run_until(&mut universe.app, 2000, "the delivery", |app| {
            stored(app, target, item) == 5
        });
    }

    #[test]
    fn construction_materials_are_part_of_the_supplies() {
        let new_station: (&str, &[Trade]) = ("New Station", &[]);
        let mut universe = TestUniverse::new(&[new_station, MINE], supplier(true));
        let station = find_by_name(&mut universe.app, "New Station");
        let site = get::<Station>(&universe.app, station).construction_site;
        let site = site.unwrap().into();
        run_until(&mut universe.app, 5000, "the materials", |app| {
            stored(app, site, IRON) == 100
        });
    }

    /// Nobody else delivers anything to it, but whoever gave that order wants to claim the sector.
    #[rstest]
    #[case::supplier(true)]
    #[case::regular_trader(false)]
    fn dormant_generators_are_only_supplied_by_assigned_ships(#[case] is_assigned: bool) {
        let solar_farm: (&str, &[Trade]) = ("Solar Farm", &[(ENERGY_CELLS, false, 5)]);
        let mut universe = TestUniverse::new_with(
            &[solar_farm],
            |_| TradeAssignment::Supplier {
                building: SuppliedBuilding::Generator(LEFT_SECTOR),
                at_any_price: true,
            },
            |universe| {
                if !is_assigned {
                    universe.ships.data[0].behavior = ShipBehaviorSaveData::AutoTrade;
                }
            },
        );
        run_ticks(&mut universe.app, 2);
        assert_eq!(is_assigned, universe.trade_run().is_some());

        let generators = universe.app.world().resource::<GeneratorIdMap>();
        let generator = Entity::from(*generators.get_entity(&LEFT_SECTOR).unwrap());
        run_ticks(&mut universe.app, 1000);
        let owner = universe.app.world().get::<Owner>(generator);
        assert_eq!(is_assigned, owner.is_some());
    }

    #[rstest]
    #[case::new_owner(false)]
    #[case::destroyed(true)]
    fn ships_wait_for_orders_once_their_building_is_gone(#[case] is_destroyed: bool) {
        let mut universe = TestUniverse::new(&[FORGE], station_trader(true));
        run_ticks(&mut universe.app, 2);
        let role = role_of(&universe.app, universe.ship);
        assert!(matches!(role, ShipRole::AssignedTrade(_)));

        let forge = find_by_name(&mut universe.app, "Forge");
        let world = universe.app.world_mut();
        if is_destroyed {
            world
                .resource_mut::<StationIdMap>()
                .remove_by_entity(&forge.into());
            world.despawn(forge);
        } else {
            let faction_id = PersistentFactionId::next();
            world.entity_mut(forge).insert(Owner { faction_id });
        }
        run_ticks(&mut universe.app, 100);
        assert_eq!(
            ShipRole::HoldPosition,
            role_of(&universe.app, universe.ship)
        );
    }
}
