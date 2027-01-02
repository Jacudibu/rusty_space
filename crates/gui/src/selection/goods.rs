use crate::selection::details::{DetailsContext, SelectableComponentsItem};
use crate::selection::widgets::{Cell, Column, draw_row, shorten};
use bevy_egui::egui::{Align, Ui};
use economy::{BuyOrders, Inventory, SellOrders, TradeOrder};
use game_data::{BayKind, ItemId};
use std::collections::BTreeSet;

const GOODS: [Column; 5] = [
    (150.0, Align::Min),
    (62.0, Align::Max),
    (78.0, Align::Min),
    (90.0, Align::Min),
    (60.0, Align::Max),
];
const CARGO: [Column; 4] = [
    (140.0, Align::Min),
    (55.0, Align::Max),
    (65.0, Align::Max),
    (50.0, Align::Max),
];
pub const CARGO_WIDTH: f32 = 310.0;

/// Everything a station has, buys or sells. Each item has a single row with everything there is to know about it.
pub fn draw_goods(ui: &mut Ui, context: &DetailsContext, item: &SelectableComponentsItem) {
    if let Some(inventory) = item.inventory {
        draw_goods_table(ui, context, inventory, item.buy_orders, item.sell_orders);
    }
}

pub fn draw_goods_table(
    ui: &mut Ui,
    context: &DetailsContext,
    inventory: &Inventory,
    buy_orders: Option<&BuyOrders>,
    sell_orders: Option<&SellOrders>,
) {
    draw_bays(ui, inventory);
    let items = &context.game_data.items;
    let buy_order = |id: &ItemId| buy_orders.and_then(|x| x.orders().get(id));
    let sell_order = |id: &ItemId| sell_orders.and_then(|x| x.orders().get(id));

    let bought = buy_orders.iter().flat_map(|x| x.orders().keys());
    let sold = sell_orders.iter().flat_map(|x| x.orders().keys());
    let goods: BTreeSet<_> = (inventory.inventory().keys())
        .chain(bought)
        .chain(sold)
        .copied()
        .collect();
    if goods.is_empty() {
        ui.label("Empty");
        return;
    }
    // It only depends on what the station is there for, so rows don't move whenever something is delivered
    let mut goods: Vec<_> = goods.into_iter().collect();
    goods.sort_by_key(|x| {
        let kind = match (buy_order(x), sell_order(x)) {
            (Some(_), _) => 0,
            (None, Some(_)) => 1,
            (None, None) => 2,
        };
        (kind, items[*x].name.as_str())
    });

    draw_row(
        ui,
        &GOODS,
        ["Item", "Stock", "Full", "Trade", "Price"].map(Cell::Title),
    );
    for id in goods {
        let element = inventory.get(&id);
        let stock = element.map_or(0, |x| x.current);
        let limit = element.and_then(|x| x.storage_limit);
        let buys = buy_order(&id).filter(|x| x.amount > 0);
        let limit_or_rest = limit.unwrap_or_else(|| {
            let occupied = element.map_or(0, |x| x.occupied());
            let still_bought = buy_order(&id).map(|x| x.amount);
            let remaining_space = inventory.remaining_space_for(&id, items);
            limit_without_setting(occupied, still_bought, remaining_space)
        });
        let sells = sell_order(&id).filter(|x| x.amount > 0);
        let (trade, price) = match (buys, sells) {
            (Some(x), _) => (format!("Buys {}", shorten(x.amount)), shorten(x.price)),
            (None, Some(x)) => (format!("Sells {}", shorten(x.amount)), shorten(x.price)),
            (None, None) => {
                // Otherwise, nobody would know why it doesn't buy any of them
                let trade = match element.map_or(0, |x| x.planned_incoming) {
                    0 => "–".to_string(),
                    incoming => format!("{} incoming", shorten(incoming)),
                };
                (trade, "–".to_string())
            }
        };
        let data = &items[id];
        let response = draw_row(
            ui,
            &GOODS,
            [
                Cell::Item(context.icons.items[&id], &data.name),
                match stock {
                    0 if buys.is_some() => Cell::Warning("0".to_string()),
                    stock => Cell::Text(shorten(stock)),
                },
                Cell::Bar(stock as f32 / limit_or_rest.max(1) as f32),
                Cell::Text(trade),
                Cell::Text(price),
            ],
        );
        response.on_hover_ui(|ui| {
            ui.strong(&data.name);
            ui.label(format!("In stock: {stock}"));
            if let Some(limit) = limit {
                ui.label(format!("Keeps up to: {limit}"));
            }
            draw_planned(ui, inventory, &id);
            if let Some(order) = buys {
                ui.label(format!("Buys {} for {} each", order.amount, order.price));
            }
            if let Some(order) = sells {
                ui.label(format!("Sells {} for {} each", order.amount, order.price));
            }
        });
    }
}

/// Construction sites buy exactly what they need, so they are full as soon as there's nothing left to buy.
/// Everything else may use up all the space.
fn limit_without_setting(occupied: u32, still_bought: Option<u32>, remaining_space: u32) -> u32 {
    occupied.saturating_add(still_bought.unwrap_or(remaining_space))
}

/// What a ship has on board, and what it's going to pick up. There's already some space reserved for that.
pub fn draw_cargo(ui: &mut Ui, context: &DetailsContext, inventory: &Inventory) {
    draw_bays(ui, inventory);
    let items = &context.game_data.items;
    let cargo = inventory.inventory().iter();
    let mut cargo: Vec<_> = cargo.filter(|(_, x)| x.occupied() > 0).collect();
    if cargo.is_empty() {
        ui.label("Empty");
        return;
    }
    cargo.sort_by_key(|(id, _)| items[**id].name.as_str());

    draw_row(
        ui,
        &CARGO,
        ["Item", "Amount", "Incoming", "Space"].map(Cell::Title),
    );
    for (id, amount) in cargo {
        let data = &items[*id];
        let response = draw_row(
            ui,
            &CARGO,
            [
                Cell::Item(context.icons.items[id], &data.name),
                Cell::Text(shorten(amount.current)),
                match amount.planned_incoming {
                    0 => Cell::Weak("–".to_string()),
                    incoming => Cell::Text(shorten(incoming)),
                },
                Cell::Text(shorten(amount.occupied() * data.size)),
            ],
        );
        if amount.planned_incoming + amount.planned_selling > 0 {
            response.on_hover_ui(|ui| draw_planned(ui, inventory, id));
        }
    }
}

/// Some space might only be there for ore or gas.
fn draw_bays(ui: &mut Ui, inventory: &Inventory) {
    for (bay, name) in [(BayKind::Ore, "Ore"), (BayKind::Gas, "Gas")] {
        let (used, capacity) = inventory.usage_of(bay);
        if capacity > 0 {
            ui.label(format!("{name} only: {used} / {capacity}"));
        }
    }
}

fn draw_planned(ui: &mut Ui, inventory: &Inventory, item: &ItemId) {
    let element = inventory.get(item);
    let (incoming, reserved) = element.map_or((0, 0), |x| (x.planned_incoming, x.planned_selling));
    if incoming > 0 {
        ui.label(format!("On their way: {incoming}"));
    }
    if reserved > 0 {
        ui.label(format!("Reserved by others: {reserved}"));
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case::waiting_for_deliveries(20, Some(80), 100)]
    #[case::everything_is_there(100, Some(0), 100)]
    #[case::not_bought_at_all(100, None, 1_000_100)]
    fn construction_sites_are_full_once_everything_is_there(
        #[case] occupied: u32,
        #[case] still_bought: Option<u32>,
        #[case] expected: u32,
    ) {
        let limit = limit_without_setting(occupied, still_bought, 1_000_000);
        assert_eq!(expected, limit);
    }
}
