use crate::icons::UiIcons;
use bevy_egui::egui::{Grid, Id, Slider, Ui};
use common::types::persistent_entity_id::{PersistentEntityId, PersistentShipId};
use economy::TradeIntent;
use game_data::ItemManifest;
use player_commands::{ExchangePartner, PossibleExchange, RequestedTask};

/// Where the goods are right now, or why somebody needs them. They're also listed in this order.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
enum Category {
    InStorage,
    AtConstructionSite,
    InCrate,
    OnOtherShip,
    OnBoard,
    NeededForConstruction,
}

impl Category {
    const ALL: [Self; 6] = [
        Self::InStorage,
        Self::AtConstructionSite,
        Self::InCrate,
        Self::OnOtherShip,
        Self::OnBoard,
        Self::NeededForConstruction,
    ];

    fn of(exchange: &PossibleExchange) -> Self {
        use PersistentEntityId::{CargoCrate, ConstructionSite, Ship};
        let partner = match &exchange.partner {
            ExchangePartner::Entity(id) => Some(id),
            ExchangePartner::Space(_) => None,
        };
        match (exchange.intent, partner) {
            (TradeIntent::Buy, Some(ConstructionSite(_))) => Self::AtConstructionSite,
            (TradeIntent::Buy, Some(CargoCrate(_))) => Self::InCrate,
            (TradeIntent::Buy, Some(Ship(_))) => Self::OnOtherShip,
            (TradeIntent::Buy, _) => Self::InStorage,
            (TradeIntent::Sell, Some(ConstructionSite(_))) => Self::NeededForConstruction,
            (TradeIntent::Sell, _) => Self::OnBoard,
        }
    }

    fn name(&self) -> &str {
        match self {
            Self::InStorage => "In Storage",
            Self::AtConstructionSite => "At the Construction Site",
            Self::InCrate => "Inside the Crate",
            Self::OnOtherShip => "On the Other Ship",
            Self::OnBoard => "On Board",
            Self::NeededForConstruction => "Needed for Construction",
        }
    }
}

/// Lists everything that could be loaded or unloaded, together with a slider for the amount.
///
/// # Returns
/// What each of the ships has to do. None until the player has picked something.
pub fn draw_exchanges(
    ui: &mut Ui,
    icons: &UiIcons,
    items: &ItemManifest,
    exchanges: &[PossibleExchange],
    ships: usize,
) -> Option<Vec<(PersistentShipId, RequestedTask)>> {
    if exchanges.is_empty() {
        return None;
    }

    let menu_id = ui.id();
    let mut result = None;
    Grid::new("exchanges").show(ui, |ui| {
        for category in Category::ALL {
            let exchanges = exchanges.iter().filter(|x| Category::of(x) == category);
            let mut exchanges: Vec<_> = exchanges.collect();
            exchanges.sort_by_key(|x| &items[x.item].name);
            if !exchanges.is_empty() {
                ui.strong(category.name());
                ui.end_row();
            }

            for exchange in exchanges {
                ui.horizontal(|ui| {
                    ui.add(icons.items[&exchange.item]);
                    ui.label(&items[exchange.item].name);
                });
                let id = menu_id.with((category, exchange.item));
                let amount = draw_slider(ui, id, exchange.maximum);
                let tasks = exchange.split(amount);
                if ships > 1 {
                    ui.label(format!("{} of {ships} ships", tasks.len()));
                }
                let button = match (exchange.intent, &exchange.partner) {
                    (_, ExchangePartner::Space(_)) => "Drop",
                    (TradeIntent::Buy, _) => "Load",
                    (TradeIntent::Sell, _) => "Unload",
                };
                if ui.button(button).clicked() {
                    result = Some(tasks);
                }
                ui.end_row();
            }
        }
    });
    result
}

/// Players usually want everything, so that's where it starts.
fn draw_slider(ui: &mut Ui, id: Id, maximum: u32) -> u32 {
    let mut amount = ui.data(|x| x.get_temp(id)).unwrap_or(maximum);
    // Somebody else might have been faster in the meantime, but the slider never exceeds the maximum.
    if ui.add(Slider::new(&mut amount, 1..=maximum)).changed() {
        ui.data_mut(|x| x.insert_temp(id, amount));
    }
    amount
}
