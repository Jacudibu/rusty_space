use crate::task_creation::{TaskQueueParams, create_tasks_for_command};
use crate::task_lifecycle::warn_about_error;
use crate::task_plan::TaskPlanner;
use crate::tasks::exchange_wares::InventoryParams;
use crate::utility::market::Market;
use crate::utility::task_filters::ShipIsIdleFilter;
use bevy::prelude::{Entity, Or, Query, Res, With};
use common::components::InSector;
use common::components::ship_behavior::ShipBehavior;
use common::constants;
use common::constants::BevyResult;
use common::events::task_events::{InsertTaskIntoQueueCommand, TaskInsertionMode};
use common::simulation_time::SimulationTime;
use common::types::entity_wrappers::TypedEntity;
use common::types::ship_behaviors::AutoTradeBehavior;
use common::types::ship_tasks::ExchangeWares;
use economy::{BuyOrders, ExchangeWareData, SellOrders};

/// Every trade influences which deals are available for the next ship.
///
/// That's why ships are processed one after another, and why their tasks are created right away instead of sending an
/// [InsertTaskIntoQueueCommand], which would only be processed once all of them have already made their decision.
#[allow(clippy::type_complexity)]
pub fn handle_idle_ships(
    simulation_time: Res<SimulationTime>,
    mut ships: Query<(Entity, &mut ShipBehavior<AutoTradeBehavior>), ShipIsIdleFilter>,
    traders: Query<Entity, (With<InSector>, Or<(With<BuyOrders>, With<SellOrders>)>)>,
    planner: TaskPlanner,
    mut inventories: InventoryParams,
    mut queue_params: TaskQueueParams,
) {
    let now = simulation_time.now();

    let mut idle_ships = ships
        .iter_mut()
        .filter(|(_, behavior)| now.has_passed(behavior.next_idle_update))
        .peekable();
    if idle_ships.peek().is_none() {
        return;
    }

    // Production and other ships influence prices all the time, so there's no point in keeping this in between ticks.
    let mut market = Market::default();
    for entity in &traders {
        update_market(&mut market, entity, &inventories);
    }

    for (ship, mut behavior) in idle_ships {
        // Avoids trying the same thing again every single tick in case it cannot be done
        behavior.next_idle_update =
            now.add_seconds(constants::SECONDS_BETWEEN_SHIP_BEHAVIOR_IDLE_UPDATES);

        let inventory = inventories.inventories.get(ship).unwrap();
        let Some(plan) = market.find_best_trade_run(inventory, &inventories.item_manifest) else {
            continue;
        };

        let mut trade = |target: TypedEntity, exchange_data: ExchangeWareData| -> BevyResult {
            create_tasks_for_command(
                &InsertTaskIntoQueueCommand {
                    entity: ship,
                    task_data: ExchangeWares::new(target, exchange_data),
                    insertion_mode: TaskInsertionMode::Append,
                },
                &planner,
                &mut inventories,
                &mut queue_params,
            )
        };
        let result = trade(
            plan.seller,
            ExchangeWareData::Buy(plan.item_id, plan.amount),
        )
        .and_then(|_| {
            trade(
                plan.buyer,
                ExchangeWareData::Sell(plan.item_id, plan.amount),
            )
        });
        if let Err(error) = result {
            warn_about_error::<ExchangeWares>("creating", ship, error);
        }

        for entity in [plan.seller, plan.buyer] {
            update_market(&mut market, entity.into(), &inventories);
        }
    }
}

fn update_market(market: &mut Market, entity: Entity, inventories: &InventoryParams) {
    if let Ok(inventory) = inventories.inventories.get(entity) {
        market.update(
            entity,
            inventory,
            inventories.buy_orders.get(entity).ok(),
            inventories.sell_orders.get(entity).ok(),
            &inventories.item_manifest,
        );
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::test_helpers::*;
    use bevy::prelude::App;
    use common::session_data::ship_configs::MOCK_TRANSPORT_SHIP_CONFIG_ID;
    use common::types::persistent_entity_id::PersistentFactionId;
    use economy::TradeOrder;
    use game_data::IRON_ORE_ITEM_ID as IRON;
    use persistence::data::{InventorySaveData, ShipBehaviorSaveData};

    /// Stations are described by a name and the amount of iron in there.
    /// None of them has enough space for more than 100, and each ship is able to carry a few of them.
    fn create_app(sellers: &[(&str, u32)], buyers: &[(&str, u32)], ships: usize) -> App {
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
            station.with_inventory_size(2000);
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
        universe.build()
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

    #[test]
    fn ships_only_trade_what_is_still_available() {
        const SHIPS: usize = 100;
        let mut app = create_app(&[("Seller", 80)], &[("Buyer", 0)], SHIPS);
        run_ticks(&mut app, 2);

        let busy = busy_ships(&mut app, SHIPS);
        assert!(busy > 1, "There's more than a single ship is able to carry");
        assert!(busy < SHIPS, "There isn't enough for everyone");

        // Nobody bought anything without being able to sell it
        let sold = planned_selling(&mut app, "Seller");
        assert!(sold > 0 && sold <= 80);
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
            &[("Seller", 90), ("Other Seller", 85)],
            &[("Buyer", 10), ("Other Buyer", 15)],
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
        assert!(sold < 90 + 85, "Nobody should trade without making profit");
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
                inventory.add_item(IRON, 90, &items);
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
