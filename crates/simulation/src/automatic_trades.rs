use bevy::ecs::system::SystemParam;
use bevy::prelude::{Entity, Has, Query};
use common::components::production_facility::ProductionFacility;
use common::components::shipyard::Shipyard;
use common::components::{AutomaticTradeOrders, Owner, StationExtensions, Workforce};
use common::producers::LocalConditionsQuery;
use common::stock_planner::StockPlanner;
use economy::{BuyOrders, Inventory, SellOrders, StockPlan, TradeOrder};

/// Changes what stations trade, and how much space there is for it.
#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
pub struct AutomaticTrades<'w, 's> {
    stations: Query<
        'w,
        's,
        (
            &'static Owner,
            Option<&'static ProductionFacility>,
            Option<&'static Shipyard>,
            &'static StationExtensions,
            &'static Workforce,
            LocalConditionsQuery,
            &'static mut Inventory,
            &'static mut BuyOrders,
            &'static mut SellOrders,
            Has<AutomaticTradeOrders>,
        ),
    >,
    stock_planner: StockPlanner<'w>,
}

impl AutomaticTrades<'_, '_> {
    /// Needs to be called whenever something changes that is part of the [StockPlan].
    pub fn update(&mut self, station: Entity) {
        let Ok((
            owner,
            production,
            shipyard,
            extensions,
            workforce,
            conditions,
            mut inventory,
            mut buys,
            mut sells,
            is_automatic,
        )) = self.stations.get_mut(station)
        else {
            return;
        };

        let items = &self.stock_planner.items;
        if is_automatic {
            let plan = self.stock_planner.create_plan(
                Some(owner.faction_id),
                production,
                shipyard,
                Some(extensions),
                Some(workforce),
                conditions.get(),
                [],
            );
            (*buys, *sells) = plan.apply(&mut inventory, items);
            if !extensions.recycling_modules.is_empty() {
                sells.add_leftovers(&inventory, items);
            }
        } else {
            // Someone decided what should be traded, so this may only change how much space there is for it.
            let trades = (
                buys.orders().keys().copied(),
                sells.orders().keys().copied(),
            );
            StockPlan::from_trades(trades.0, trades.1).limit_storage(&mut inventory, items);
            buys.update(&inventory, items);
            sells.update(&inventory, items);
        }
    }
}
