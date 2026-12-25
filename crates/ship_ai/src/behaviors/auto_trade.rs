use crate::utility::broker::Broker;
use crate::utility::idle_ships::IdleShips;
use common::types::ship_behaviors::AutoTradeBehavior;

pub fn handle_idle_ships(mut ships: IdleShips<AutoTradeBehavior>, mut broker: Broker) {
    let mut market = None;

    for ship in ships.take_due() {
        let market = market.get_or_insert_with(|| broker.create_market());

        // Someone else might want to have whatever is still on board, for example after a sale has been cancelled.
        if !broker.sell_cargo(market, ship.entity) {
            broker.buy_and_sell(market, ship.entity);
        }
    }
}

#[cfg(test)]
mod test {
    use crate::CancelQueuedTaskCommand;
    use crate::test_helpers::*;
    use bevy::prelude::{App, Entity};
    use common::components::task_kind::TaskKind;
    use common::components::task_queue::TaskQueue;
    use common::constants;
    use common::session_data::ship_configs::MOCK_TRANSPORT_SHIP_CONFIG_ID;
    use common::types::persistent_entity_id::PersistentFactionId;
    use economy::{PriceSetting, SellOrders, TradeOrder};
    use game_data::{
        DOCKING_MODULE_ID, IRON_ORE_ITEM_ID as IRON, ItemId, SILICA_ITEM_ID, STORAGE_MODULE_ID,
    };
    use persistence::data::{InventorySaveData, ShipBehaviorSaveData};
    use rstest::rstest;
    use test_utils::test_app::TestApp;

    /// Stations are described by a name and the amount of iron in there.
    /// None of them has enough space for more than 1250, and each ship is able to carry 25 of them.
    fn create_app(sellers: &[(&str, u32)], buyers: &[(&str, u32)], ships: usize) -> App {
        create_universe(sellers, buyers, ships).build()
    }

    /// A seller, a buyer, and a ship with the provided cargo in between them.
    fn create_app_with_cargo(cargo: (ItemId, u32)) -> (App, Entity) {
        let mut universe = create_universe(&[("Seller", 1000)], &[("Buyer", 0)], 1);
        universe.ships.data[0].inventory.items = vec![cargo];
        let mut app = universe.build();
        let ship = find_by_name(&mut app, "Ship 0");
        (app, ship)
    }

    fn create_universe(sellers: &[(&str, u32)], buyers: &[(&str, u32)], ships: usize) -> TestApp {
        let mut universe = create_test_app();
        universe.sectors.add(LEFT_SECTOR);

        let faction = PersistentFactionId::next();
        let stations = sellers
            .iter()
            .map(|x| (x, true))
            .chain(buyers.iter().map(|x| (x, false)));
        for (i, ((name, iron), is_seller)) in stations.enumerate() {
            let station =
                universe
                    .stations
                    .add(left(-300.0 + i as f32 * 100.0, 200.0), *name, faction);
            station
                .with_storage(1, STORAGE_MODULE_ID)
                .with_docking(1, DOCKING_MODULE_ID);
            station.inventory = Some(InventorySaveData {
                items: vec![(IRON, *iron)],
            });
            if is_seller {
                station.with_sells(vec![IRON]);
            } else {
                station.with_buys(vec![IRON]);
            }
        }

        for i in 0..ships {
            universe.add_ship(
                MOCK_TRANSPORT_SHIP_CONFIG_ID,
                left(i as f32, 0.0),
                &format!("Ship {i}"),
                ShipBehaviorSaveData::AutoTrade,
            );
        }
        universe
    }

    fn planned_incoming(app: &mut App, name: &str) -> u32 {
        let entity = find_by_name(app, name);
        get::<economy::Inventory>(app, entity)
            .get(&IRON)
            .map_or(0, |x| x.planned_incoming)
    }

    fn planned_selling(app: &mut App, name: &str) -> u32 {
        let entity = find_by_name(app, name);
        get::<economy::Inventory>(app, entity)
            .get(&IRON)
            .map_or(0, |x| x.planned_selling)
    }

    fn busy_ships(app: &mut App, ships: usize) -> usize {
        (0..ships)
            .filter(|i| {
                let ship = find_by_name(app, &format!("Ship {i}"));
                !is_idle(app, ship)
            })
            .count()
    }

    #[rstest]
    #[case::same_price(150, "Near")]
    #[case::slightly_better_price(151, "Near")]
    #[case::much_better_price(200, "Far")]
    fn ships_only_travel_far_if_it_pays_off(#[case] price_far_away: u32, #[case] expected: &str) {
        let faction = PersistentFactionId::next();
        let mut universe = create_test_app();
        universe.sectors.add(LEFT_SECTOR);
        universe.sectors.add(RIGHT_SECTOR);
        universe
            .gate_pairs
            .add(left(250.0, 0.0), right(-250.0, 0.0));

        let seller = universe
            .stations
            .add(left(0.0, 150.0), "Seller", faction)
            .with_basic_modules()
            .with_sells(vec![IRON]);
        seller.inventory = Some(InventorySaveData {
            items: vec![(IRON, 1000)],
        });
        seller.sell_orders.as_mut().unwrap().orders[0].price_setting =
            Some(PriceSetting::Fixed(50));

        for (name, position, price) in [
            ("Near", left(0.0, -150.0), 150),
            ("Far", right(0.0, 0.0), price_far_away),
        ] {
            let buyer = universe
                .stations
                .add(position, name, faction)
                .with_basic_modules()
                .with_buys(vec![IRON]);
            buyer.buy_orders.as_mut().unwrap().orders[0].price_setting =
                Some(PriceSetting::Fixed(price));
        }
        add_ships(&mut universe, MOCK_TRANSPORT_SHIP_CONFIG_ID, 1);
        universe.ships.data[0].behavior = ShipBehaviorSaveData::AutoTrade;

        let mut app = universe.build();
        run_ticks(&mut app, 2);

        for name in ["Near", "Far"] {
            assert_eq!(name == expected, planned_incoming(&mut app, name) > 0);
        }
    }

    #[test]
    fn ships_only_trade_what_is_still_available() {
        const SHIPS: usize = 100;
        let mut app = create_app(&[("Seller", 1000)], &[("Buyer", 0)], SHIPS);
        run_ticks(&mut app, 2);

        let busy = busy_ships(&mut app, SHIPS);
        assert!(busy > 1, "There's more than a single ship is able to carry");
        assert!(busy < SHIPS, "There isn't enough for everyone");

        // Nobody bought anything without being able to sell it
        let sold = planned_selling(&mut app, "Seller");
        assert!(sold > 0 && sold <= 1000);
        assert_eq!(sold, planned_incoming(&mut app, "Buyer"));
        for i in 0..SHIPS {
            let name = format!("Ship {i}");
            assert_eq!(
                planned_incoming(&mut app, &name),
                planned_selling(&mut app, &name)
            );
        }
    }

    #[test]
    fn ships_react_to_the_decisions_of_other_ships() {
        const SHIPS: usize = 100;
        let mut app = create_app(
            &[("Seller", 1125), ("Other Seller", 1060)],
            &[("Buyer", 125), ("Other Buyer", 190)],
            SHIPS,
        );
        run_ticks(&mut app, 2);

        for seller in ["Seller", "Other Seller"] {
            assert!(planned_selling(&mut app, seller) > 0, "{seller}");
        }
        for buyer in ["Buyer", "Other Buyer"] {
            assert!(planned_incoming(&mut app, buyer) > 0, "{buyer}");
        }

        // All of them settle for a similar price, at which point there's no more profit to be made
        assert!(busy_ships(&mut app, SHIPS) < SHIPS);
        let sold = planned_selling(&mut app, "Seller") + planned_selling(&mut app, "Other Seller");
        assert!(
            sold < 1125 + 1060,
            "Nobody should trade without making profit"
        );
    }

    #[test]
    fn ships_get_rid_of_their_cargo_before_buying_anything_new() {
        let (mut app, ship) = create_app_with_cargo((IRON, 10));
        run_ticks(&mut app, 2);

        assert_eq!(10, planned_incoming(&mut app, "Buyer"));
        assert_eq!(0, planned_selling(&mut app, "Seller"));

        run_until(&mut app, 2000, "The next trade run", |app| {
            planned_selling(app, "Seller") > 0
        });
        assert_eq!(0, stored(&app, ship, IRON));
    }

    #[test]
    fn cargo_that_nobody_wants_does_not_stop_ships_from_trading() {
        let (mut app, ship) = create_app_with_cargo((SILICA_ITEM_ID, 1));
        run_ticks(&mut app, 2);

        assert!(planned_selling(&mut app, "Seller") > 0);
        assert_eq!(1, stored(&app, ship, SILICA_ITEM_ID));
    }

    #[test]
    fn ships_sell_their_cargo_after_their_sale_has_been_cancelled() {
        let mut app = create_app(&[("Seller", 1000)], &[("Buyer", 0)], 1);
        let ship = find_by_name(&mut app, "Ship 0");
        run_until(&mut app, 1000, "The way to the buyer", |app| {
            stored(app, ship, IRON) > 0
                && matches!(active_task(app, ship), Some(TaskKind::MoveToEntity { .. }))
        });
        let cargo = stored(&app, ship, IRON);

        let sale = get::<TaskQueue>(&app, ship).queue.len() - 1;
        app.world_mut().write_message(CancelQueuedTaskCommand {
            entity: ship.into(),
            task_position_in_queue: sale,
        });
        app.update();
        assert_eq!(0, planned_incoming(&mut app, "Buyer"));

        run_until(&mut app, 1000, "Another sale", |app| {
            planned_incoming(app, "Buyer") == cargo
        });
    }

    #[test]
    fn ships_try_again_once_there_is_something_to_trade() {
        let mut app = create_app(&[("Seller", 0)], &[("Buyer", 0)], 10);
        run_ticks(&mut app, 5);
        assert_eq!(0, busy_ships(&mut app, 10));

        let seller = find_by_name(&mut app, "Seller");
        app.world_mut()
            .resource_scope::<game_data::ItemManifest, _>(|world, items| {
                let mut seller = world.entity_mut(seller);
                let mut inventory = seller.get_mut::<economy::Inventory>().unwrap();
                inventory.add_item(IRON, 1125, &items);
                let (mut sells, inventory) = seller
                    .get_components_mut::<(&mut SellOrders, &economy::Inventory)>()
                    .unwrap();
                sells.update(inventory, &items);
            });

        run_ticks(
            &mut app,
            constants::SECONDS_BETWEEN_SHIP_BEHAVIOR_IDLE_UPDATES as usize * 10 + 1,
        );
        assert!(busy_ships(&mut app, 10) > 1);
    }
}
