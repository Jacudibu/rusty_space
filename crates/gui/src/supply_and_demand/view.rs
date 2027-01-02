use crate::icons::UiIcons;
use crate::scroll_area::draw_visible_rows_of_height;
use crate::selection::widgets::{
    Cell, Column, ROW_HEIGHT, draw_clickable_row, draw_row, paint_triangle, shorten,
};
use crate::station_window::{INCREASE_COLOR, WARNING_COLOR, format_number};
use crate::supply_and_demand::flows::{Building, Flow, OurEconomy, OurSector};
use crate::supply_and_demand::{Scope, SupplyAndDemandWindow};
use bevy::prelude::Entity;
use bevy_egui::egui::{Align, Color32, ScrollArea, Ui, vec2};
use game_data::{GameData, ItemId};
use player_input::Selection;
use std::collections::BTreeSet;

/// Between both groups of numbers.
const GAP: f32 = 12.0;
const GOODS: [Column; 7] = [
    (156.0, Align::Min),
    (62.0, Align::Max),
    (62.0, Align::Max),
    (70.0, Align::Max),
    (GAP, Align::Min),
    (68.0, Align::Max),
    (68.0, Align::Max),
];
const GROUPS_OF_GOODS: [Column; 4] = [
    (GOODS[0].0, Align::Min),
    (GOODS[1].0 + GOODS[2].0 + GOODS[3].0, Align::Center),
    (GAP, Align::Min),
    (GOODS[5].0 + GOODS[6].0, Align::Center),
];
const PLACES: [Column; 3] = [(146.0, Align::Min), (74.0, Align::Max), (154.0, Align::Max)];
const INDENT: f32 = 14.0;
/// Next to each of both columns.
const SCROLL_BAR: f32 = 12.0;
const GOODS_WIDTH: f32 = 498.0 + SCROLL_BAR;
const PLACES_WIDTH: f32 = 374.0 + SCROLL_BAR;
const SEPARATOR: f32 = 22.0;
pub const WIDTH: f32 = GOODS_WIDTH + SEPARATOR + PLACES_WIDTH;

/// An item, and what everything within the current scope does with it.
struct Good<'a> {
    id: ItemId,
    name: &'a str,
    /// Ships bring these from asteroids or gas giants. Nobody knows in advance how many.
    is_raw: bool,
    flow: Flow,
}

/// What the player has clicked on.
enum Click {
    Item(ItemId),
    Sector(Entity),
    Building(Entity),
    Scope(Scope),
}

/// A line in the list of everything that makes, uses, sells or wants an item.
enum Row<'a> {
    Sector(&'a OurSector, Flow, bool),
    Building(&'a Building, Flow),
    Title(String),
    /// Everything that isn't part of the current scope, and the one that would contain it.
    Outside(String, Flow, Scope),
}

struct View<'a> {
    economy: &'a OurEconomy,
    data: &'a GameData<'a>,
    icons: &'a UiIcons,
    scope: Scope,
    sector: &'a OurSector,
}

/// Everything below the header: All goods at the left side, and where the selected one comes from at the right side.
pub fn draw(
    ui: &mut Ui,
    window: &mut SupplyAndDemandWindow,
    economy: &OurEconomy,
    data: &GameData,
    icons: &UiIcons,
    selection: &mut Selection,
) {
    let sector = economy.sectors.iter();
    let Some(sector) = sector.into_iter().find(|x| Some(x.entity) == window.sector) else {
        return;
    };
    let view = View {
        economy,
        data,
        icons,
        scope: window.scope,
        sector,
    };
    let goods = view.goods();
    let groups: [(&str, &str, Vec<&Good>); 3] = [
        (
            "Missing",
            "",
            goods
                .iter()
                .filter(|x| !x.is_raw && x.flow.is_missing())
                .collect(),
        ),
        (
            "Enough",
            "",
            goods
                .iter()
                .filter(|x| !x.is_raw && !x.flow.is_missing())
                .collect(),
        ),
        (
            "Raw Resources",
            "Ships bring more of these",
            goods.iter().filter(|x| x.is_raw).collect(),
        ),
    ];
    let selected = goods.iter().find(|x| Some(x.id) == window.item);
    let Some(selected) = selected.or_else(|| groups.iter().flat_map(|x| &x.2).copied().next())
    else {
        ui.weak("Nothing over here makes or needs anything.");
        ui.allocate_space(ui.available_size());
        return;
    };

    let mut click = None;
    let height = ui.available_height();
    ui.horizontal_top(|ui| {
        ui.allocate_ui(vec2(GOODS_WIDTH, height), |ui| {
            ui.vertical(|ui| {
                ui.set_width(GOODS_WIDTH);
                let header = ["", "Per minute", "", "Right now"].map(Cell::Title);
                draw_row(ui, &GROUPS_OF_GOODS, header).on_hover_text(
                    "Per minute: If no module ever has to wait, and workers stay as happy as they are.\n\
                     Ships, construction, ammunition and recycling only need something from time to time, so they aren't part of it.\n\n\
                     Right now: What could be bought or delivered at this very moment.",
                );
                let header = ["Item", "Made", "Used", "Balance", "", "For sale", "Wanted"];
                draw_row(ui, &GOODS, header.map(Cell::Title));
                scroll_area("goods").show(ui, |ui| {
                    for (name, hint, goods) in groups.iter().filter(|x| !x.2.is_empty()) {
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.strong(*name);
                            ui.weak(*hint);
                        });
                        for good in goods {
                            if view.draw_good(ui, good, good.id == selected.id) {
                                click = Some(Click::Item(good.id));
                            }
                        }
                    }
                });
            });
        });
        ui.separator();
        ui.vertical(|ui| {
            ui.set_width(PLACES_WIDTH);
            let clicked = view.draw_places(ui, selected, window, selection);
            click = clicked.or(click.take());
        });
    });

    match click {
        Some(Click::Item(item)) => {
            window.item = Some(item);
            window.toggled.clear();
        }
        Some(Click::Sector(sector)) => {
            if !window.toggled.remove(&sector) {
                window.toggled.insert(sector);
            }
        }
        Some(Click::Building(building)) => selection.replace_with(building),
        Some(Click::Scope(scope)) => {
            window.item = Some(selected.id);
            window.show(scope);
        }
        None => {}
    }
}

fn scroll_area(id: &str) -> ScrollArea {
    ScrollArea::vertical().id_salt(id).auto_shrink(false)
}

impl<'a> View<'a> {
    fn sector_of(&self, building: &Building) -> Option<&'a OurSector> {
        let mut sectors = self.economy.sectors.iter();
        sectors.find(|x| x.entity == building.sector)
    }

    fn is_part_of(&self, building: &Building, scope: Scope) -> bool {
        match scope {
            Scope::Sector => building.sector == self.sector.entity,
            Scope::Cluster => {
                let sector = self.sector_of(building);
                sector.is_some_and(|x| x.cluster == self.sector.cluster)
            }
            Scope::Universe => true,
        }
    }

    fn buildings(&self) -> impl Iterator<Item = &'a Building> {
        let buildings = self.economy.buildings.iter();
        buildings.filter(|x| self.is_part_of(x, self.scope))
    }

    /// Whatever should be made more of comes first.
    fn goods(&self) -> Vec<Good<'a>> {
        let buildings: Vec<_> = self.buildings().collect();
        let ids: BTreeSet<_> = buildings.iter().flat_map(|x| x.items()).collect();
        let goods = ids.into_iter().map(|id| {
            let item = &self.data.items[id];
            let asteroid = self.data.asteroids.made_of(&id);
            Good {
                id,
                name: &item.name,
                is_raw: item.is_gas || asteroid.is_some(),
                flow: sum_of(buildings.iter().copied(), &id),
            }
        });
        let mut goods: Vec<_> = goods.collect();
        goods.sort_by(|a, b| {
            let balance = a.flow.balance().total_cmp(&b.flow.balance());
            balance.then_with(|| a.name.cmp(b.name))
        });
        goods
    }

    /// Returns whether the player has clicked on it.
    fn draw_good(&self, ui: &mut Ui, good: &Good, is_selected: bool) -> bool {
        let flow = &good.flow;
        let balance = flow.balance();
        let balance = match balance {
            _ if good.is_raw => Cell::Text(format_balance(balance)),
            0.0 => Cell::Text(format_balance(balance)),
            x if x < 0.0 => Cell::Warning(format_balance(balance)),
            _ => Cell::Colored(format_balance(balance), INCREASE_COLOR),
        };
        let wanted = format_amount(flow.wanted);
        let cells = [
            Cell::Item(self.icons.items[&good.id], good.name),
            Cell::Text(format_rate(flow.made)),
            Cell::Text(format_rate(flow.used_by_all())),
            balance,
            Cell::Text(String::new()),
            Cell::Text(format_amount(flow.for_sale)),
            match flow.has_unmet_demand() {
                true => Cell::Warning(wanted),
                false => Cell::Text(wanted),
            },
        ];
        draw_clickable_row(ui, &GOODS, cells, (good.name, is_selected)).clicked()
    }

    fn draw_places(
        &self,
        ui: &mut Ui,
        good: &Good,
        window: &SupplyAndDemandWindow,
        selection: &Selection,
    ) -> Option<Click> {
        ui.horizontal(|ui| {
            ui.add(self.icons.items[&good.id]);
            ui.heading(good.name);
        });
        let (text, color) = self.describe(good);
        match color {
            Some(color) => ui.colored_label(color, text),
            None => ui.label(text),
        };
        draw_row(
            ui,
            &PLACES,
            ["Where", "Per minute", "Right now"].map(Cell::Title),
        );

        let rows = self.rows(&good.id, window);
        let mut click = None;
        scroll_area("places").show(ui, |ui| {
            draw_visible_rows_of_height(ui, ROW_HEIGHT, rows.len(), |ui, index| {
                click = self
                    .draw_place(ui, &rows[index], selection)
                    .or(click.take());
            });
        });
        click
    }

    /// What to do about it, and a color if it's important.
    fn describe(&self, good: &Good) -> (String, Option<Color32>) {
        let flow = &good.flow;
        let balance = flow.balance();
        let amount = format_rate(balance.abs());
        let place = match self.scope {
            Scope::Sector => format!("in {}", self.sector.name),
            Scope::Cluster => format!("in {}", self.sector.cluster),
            Scope::Universe => "by any of your stations".to_string(),
        };
        if good.is_raw {
            return match balance {
                x if x < 0.0 => (format!("Ships have to bring {amount} per minute"), None),
                _ if flow.used_by_all() > 0.0 => {
                    ("Ships don't have to bring any".to_string(), None)
                }
                _ => (format!("Not used {place}"), None),
            };
        }
        if balance < 0.0 {
            let text = format!("{amount} more per minute are needed");
            return (text, Some(WARNING_COLOR));
        }
        if flow.is_missing() {
            return (format!("Not made {place}"), Some(WARNING_COLOR));
        }
        let text = match balance {
            _ if flow.has_unmet_demand() => {
                "Enough is made, but somebody is still waiting".to_string()
            }
            0.0 => "Exactly as much as needed".to_string(),
            _ => format!("{amount} more per minute than needed"),
        };
        (text, None)
    }

    /// Whoever makes the most comes first.
    fn rows(&self, item: &ItemId, window: &SupplyAndDemandWindow) -> Vec<Row<'a>> {
        let buildings = self.buildings();
        let mut buildings: Vec<_> = buildings
            .filter_map(|x| Some((x, *x.flow(item)?)))
            .collect();
        // The ones with the same balance stay sorted by name
        buildings.sort_by(|(_, a), (_, b)| b.balance().total_cmp(&a.balance()));

        let mut rows = Vec::new();
        if self.scope == Scope::Sector {
            rows.extend(buildings.iter().map(|(x, flow)| Row::Building(x, *flow)));
        } else {
            for sector in &self.economy.sectors {
                let inside = buildings.iter().filter(|(x, _)| x.sector == sector.entity);
                let inside: Vec<_> = inside.collect();
                if inside.is_empty() {
                    continue;
                }
                let is_usually_open = self.scope == Scope::Cluster;
                let is_open = is_usually_open != window.toggled.contains(&sector.entity);
                let flow = inside.iter().map(|(_, flow)| *flow).sum();
                rows.push(Row::Sector(sector, flow, is_open));
                if is_open {
                    rows.extend(inside.iter().map(|(x, flow)| Row::Building(x, *flow)));
                }
            }
        }

        let cluster = &self.sector.cluster;
        let (title, others) = match self.scope {
            Scope::Universe => return rows,
            Scope::Cluster => (cluster, [None, Some("Other Clusters".to_string())]),
            Scope::Sector => (
                &self.sector.name,
                [
                    Some(format!("Rest of {cluster}")),
                    Some("Other Clusters".to_string()),
                ],
            ),
        };
        let scopes = [
            (Scope::Sector, Scope::Cluster),
            (Scope::Cluster, Scope::Universe),
        ];
        let mut outside = Vec::new();
        for (name, (inner, outer)) in others.into_iter().zip(scopes) {
            let buildings = self.economy.buildings.iter();
            let buildings =
                buildings.filter(|x| self.is_part_of(x, outer) && !self.is_part_of(x, inner));
            let mut buildings = buildings.peekable();
            // Everyone starts with a single sector
            if let Some(name) = name
                && buildings.peek().is_some()
            {
                outside.push(Row::Outside(name, sum_of(buildings, item), outer));
            }
        }
        if !outside.is_empty() {
            rows.push(Row::Title(format!("Outside of {title}")));
            rows.extend(outside);
        }
        rows
    }

    fn draw_place(&self, ui: &mut Ui, row: &Row, selection: &Selection) -> Option<Click> {
        match row {
            Row::Title(text) => {
                ui.weak(text);
                None
            }
            Row::Outside(name, flow, scope) => {
                let cells = cells_of(name, 0.0, flow);
                let response = draw_clickable_row(ui, &PLACES, cells, (name, false));
                response.clicked().then_some(Click::Scope(*scope))
            }
            Row::Sector(sector, flow, is_open) => {
                let cells = cells_of(&sector.name, INDENT, flow);
                let response = draw_clickable_row(ui, &PLACES, cells, (&sector.name, false));
                let center = response.rect.left_center() + vec2(8.0, 0.0);
                paint_triangle(ui, center, *is_open, ui.visuals().text_color());
                response.clicked().then_some(Click::Sector(sector.entity))
            }
            Row::Building(building, flow) => {
                let indent = match self.scope {
                    Scope::Sector => 0.0,
                    Scope::Cluster | Scope::Universe => 2.0 * INDENT,
                };
                let is_selected = selection.iter().any(|x| x == building.entity);
                let cells = cells_of(&building.name, indent, flow);
                let label = (building.name.as_str(), is_selected);
                let response = draw_clickable_row(ui, &PLACES, cells, label);
                let is_clicked = response.clicked();
                response.on_hover_ui(|ui| draw_reasons(ui, building, flow));
                is_clicked.then_some(Click::Building(building.entity))
            }
        }
    }
}

fn sum_of<'a>(buildings: impl Iterator<Item = &'a Building>, item: &ItemId) -> Flow {
    buildings.filter_map(|x| x.flow(item)).copied().sum()
}

fn cells_of<'a>(name: &'a str, indent: f32, flow: &Flow) -> [Cell<'a>; 3] {
    let balance = flow.balance();
    let rate = match balance {
        0.0 if flow.made == 0.0 => Cell::Weak("–".to_string()),
        x if x > 0.0 => Cell::Colored(format_balance(balance), INCREASE_COLOR),
        _ => Cell::Text(format_balance(balance)),
    };
    let sells = (flow.for_sale > 0).then(|| format!("Sells {}", shorten(flow.for_sale)));
    let buys = (flow.wanted > 0).then(|| format!("Buys {}", shorten(flow.wanted)));
    let trades: Vec<_> = sells.into_iter().chain(buys).collect();
    let trades = match trades.is_empty() {
        true => Cell::Weak("–".to_string()),
        false => Cell::Text(trades.join(", ")),
    };
    [Cell::Name(name, indent), rate, trades]
}

/// Why it makes or needs this.
fn draw_reasons(ui: &mut Ui, building: &Building, flow: &Flow) {
    ui.strong(&building.name);
    let used = match building.is_generator {
        true => "Used by the generator",
        false => "Used by modules",
    };
    let rates = [
        ("Made", flow.made),
        (used, flow.used),
        ("Used by workers", flow.used_by_workers),
    ];
    for (text, rate) in rates.into_iter().filter(|(_, rate)| *rate > 0.0) {
        ui.label(format!("{text}: {} per minute", format_rate(rate)));
    }
    if rates.iter().all(|(_, rate)| *rate == 0.0) {
        ui.label("Only needed from time to time");
    }
}

fn format_balance(balance: f32) -> String {
    match balance {
        0.0 => "0".to_string(),
        x if x < 0.0 => format!("−{}", format_rate(-balance)),
        _ => format!("+{}", format_rate(balance)),
    }
}

/// Decimals only matter for small numbers.
fn format_rate(rate: f32) -> String {
    match rate {
        0.0 => "–".to_string(),
        x if x < 99.95 => format_number(rate),
        _ => shorten(rate.round() as u32),
    }
}

fn format_amount(amount: u32) -> String {
    match amount {
        0 => "–".to_string(),
        _ => shorten(amount),
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use rstest::rstest;

    #[test]
    fn the_window_is_wide_enough_for_all_columns() {
        let width = |columns: &[Column]| columns.iter().map(|x| x.0).sum::<f32>() + SCROLL_BAR;
        assert_eq!(GOODS_WIDTH, width(&GOODS));
        assert_eq!(GOODS_WIDTH, width(&GROUPS_OF_GOODS));
        assert_eq!(PLACES_WIDTH, width(&PLACES));
    }

    #[rstest]
    #[case(0.0, "0")]
    #[case(0.5, "+0.5")]
    #[case(-25.04, "−25")]
    #[case(-99.96, "−100")]
    #[case(1_234.5, "+1,235")]
    #[case(-43_299.0, "−43.2k")]
    fn balances_always_have_a_sign(#[case] balance: f32, #[case] expected: &str) {
        assert_eq!(expected, format_balance(balance));
    }
}
