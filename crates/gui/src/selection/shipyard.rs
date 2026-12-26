use crate::build_order::WARNING_COLOR;
use crate::selection::details::DetailsContext;
use bevy_egui::egui::{Button, ComboBox, DragValue, Grid, Id, Ui};
use common::commands::ShipOrderChange;
use common::components::shipyard::Shipyard;
use common::session_data::ShipConfigId;
use common::types::persistent_entity_id::PersistentStationId;
use common::types::ship_order::ShipOrder;
use economy::Inventory;
use game_data::ItemId;
use player_commands::{PlayerCommand, PlayerCommandWriter};
use std::collections::BTreeMap;
use std::num::NonZeroU32;

/// Only limits what can be typed in. Whoever needs more than that may order twice.
const MAX_AMOUNT: u32 = 999;

/// What the player is about to order.
#[derive(Copy, Clone)]
struct PlannedOrder {
    ship_config: Option<ShipConfigId>,
    amount: u32,
}

impl Default for PlannedOrder {
    fn default() -> Self {
        Self {
            ship_config: None,
            amount: 1,
        }
    }
}

/// Everything that was sent, but hasn't been executed yet. That happens during the next tick, which won't be anytime
/// soon if the game is paused. Until then, it should look as if it has already happened.
#[derive(Clone)]
struct SentChanges {
    /// The tick in which these were sent.
    tick: u32,
    /// Shipyards share their ids, so this includes the changes for all of them.
    changes: Vec<(PersistentStationId, ShipOrderChange)>,
}

impl SentChanges {
    const ID: &'static str = "sent ship orders";

    fn load(ui: &Ui, context: &DetailsContext) -> Self {
        let tick = context.simulation_time.tick();
        ui.data(|x| x.get_temp::<Self>(Id::new(Self::ID)))
            .filter(|x| x.tick == tick)
            .unwrap_or(Self {
                tick,
                changes: Vec::new(),
            })
    }

    fn add(mut self, ui: &Ui, station: PersistentStationId, change: ShipOrderChange) {
        self.changes.push((station, change));
        ui.data_mut(|x| x.insert_temp(Id::new(Self::ID), self));
    }

    /// What the queue is going to look like after the next tick.
    fn apply_to(
        &self,
        context: &DetailsContext,
        station: PersistentStationId,
        shipyard: &Shipyard,
    ) -> Vec<ShipOrder> {
        let mut next_ids = context.next_ids.clone();
        let mut queue = shipyard.queue.clone();
        let mut queue_of_others = Vec::new();
        for (id, change) in &self.changes {
            let queue = if *id == station {
                &mut queue
            } else {
                &mut queue_of_others
            };
            change.apply(queue, &mut next_ids);
        }
        queue
    }
}

/// Shows what's being built, and what's going to be built after that. Players may order more ships at their own shipyards.
pub fn draw_shipyard(
    ui: &mut Ui,
    context: &DetailsContext,
    shipyard: &Shipyard,
    inventory: &Inventory,
    our_station: Option<PersistentStationId>,
    player_commands: &mut PlayerCommandWriter,
) {
    ui.heading("Ship Construction");
    draw_ships_in_progress(ui, context, shipyard);

    let Some(station) = our_station else {
        draw_queue(ui, context, &shipyard.queue, false);
        return;
    };

    let sent_changes = SentChanges::load(ui, context);
    let queue = sent_changes.apply_to(context, station, shipyard);
    let changed_order = draw_queue(ui, context, &queue, true);

    let configurations = &context.session_data.ship_configurations;
    let required =
        configurations.required_materials(queue.iter().map(|x| (x.ship_config, x.amount)));
    draw_missing_materials(ui, context, &required, inventory);

    let new_order = draw_new_order(ui, context, station, &required, inventory);
    if let Some(change) = changed_order.or(new_order) {
        player_commands.send(PlayerCommand::ChangeShipOrders { station, change });
        sent_changes.add(ui, station, change);
    }
}

fn draw_ships_in_progress(ui: &mut Ui, context: &DetailsContext, shipyard: &Shipyard) {
    let now = context.simulation_time.now();
    for (id, module) in &shipyard.modules {
        let definition = context.game_data.shipyard_modules.get(id).unwrap();
        ui.label(format!("{}x {}", module.amount, definition.name));

        for order in &module.active {
            ui.label(format!(
                "  - {} | {}",
                name_of_ship(context, order.ship_config),
                now.remaining_time(order.finished_at).as_secs() + 1
            ));
        }
    }
}

/// Lists everything that isn't under construction yet.
///
/// # Returns
/// The change requested by the user, if there is any.
fn draw_queue(
    ui: &mut Ui,
    context: &DetailsContext,
    queue: &[ShipOrder],
    is_ours: bool,
) -> Option<ShipOrderChange> {
    if queue.is_empty() {
        return None;
    }

    let mut result = None;
    ui.strong("Queue");
    for (index, order) in queue.iter().enumerate() {
        // The next order takes its place once there's nothing left of it, even if the mouse button is still held down
        ui.push_id(("ship_order", order.id), |ui| {
            ui.horizontal(|ui| {
                if is_ours {
                    let move_forward = Button::new("⬆").small();
                    if ui.add_enabled(index > 0, move_forward).clicked() {
                        result = Some(ShipOrderChange::MoveForward(order.id));
                    }
                    if ui.small_button("x").clicked() {
                        result = Some(ShipOrderChange::Remove(order.id));
                    }
                }
                let name = name_of_ship(context, order.ship_config);
                ui.label(format!("{} x {name}", order.amount));
            });
        });
    }
    result
}

/// Tells why nothing is being built.
fn draw_missing_materials(
    ui: &mut Ui,
    context: &DetailsContext,
    required: &BTreeMap<ItemId, u32>,
    inventory: &Inventory,
) {
    let mut missing = sort_by_name(context, required);
    missing.retain_mut(|(_, item, amount)| {
        *amount = amount.saturating_sub(inventory.available_right_now(item));
        *amount > 0
    });
    if missing.is_empty() {
        return;
    }

    ui.strong("Missing Materials");
    for (name, _, amount) in missing {
        ui.colored_label(WARNING_COLOR, format!("{amount} x {name}"));
    }
}

/// Lets the player choose which ships should be built next, and how many of them.
///
/// # Returns
/// The new order, as soon as the player is happy with it.
fn draw_new_order(
    ui: &mut Ui,
    context: &DetailsContext,
    station: PersistentStationId,
    required_for_queue: &BTreeMap<ItemId, u32>,
    inventory: &Inventory,
) -> Option<ShipOrderChange> {
    let configurations = &context.session_data.ship_configurations;
    let mut options: Vec<_> = configurations.iter_latest().collect();
    options.sort_by(|a, b| a.name.cmp(&b.name));

    let id = Id::new(("planned_ship_order", station));
    let mut planned = ui
        .data(|x| x.get_temp::<PlannedOrder>(id))
        .unwrap_or_default();
    let mut selected = options
        .iter()
        .map(|x| x.id)
        .find(|x| planned.ship_config == Some(*x))
        .or(options.first().map(|x| x.id))?;

    ui.strong("Order Ships");
    let is_ordered = ui.horizontal(|ui| {
        ui.add(DragValue::new(&mut planned.amount).range(1..=MAX_AMOUNT));
        ui.label("x");
        ComboBox::from_id_salt("ship_config")
            .selected_text(name_of_ship(context, selected))
            .show_ui(ui, |ui| {
                for option in options {
                    ui.selectable_value(&mut selected, option.id, &option.name);
                }
            });
        ui.button("Order").clicked()
    });
    let is_ordered = is_ordered.inner;

    let amount = NonZeroU32::new(planned.amount)?;
    let required = configurations.required_materials([(selected, amount)]);
    draw_required_materials(ui, context, &required, required_for_queue, inventory);

    planned.ship_config = Some(selected);
    if is_ordered {
        planned.amount = PlannedOrder::default().amount;
    }
    ui.data_mut(|x| x.insert_temp(id, planned));
    is_ordered.then_some(ShipOrderChange::Add {
        ship_config: selected,
        amount,
    })
}

fn draw_required_materials(
    ui: &mut Ui,
    context: &DetailsContext,
    required: &BTreeMap<ItemId, u32>,
    required_for_queue: &BTreeMap<ItemId, u32>,
    inventory: &Inventory,
) {
    Grid::new("required_materials").show(ui, |ui| {
        ui.label("");
        ui.strong("Required");
        ui.strong("Missing")
            .on_hover_text("Whatever is in stock is used for the queue first.");
        ui.end_row();

        for (name, item, required) in sort_by_name(context, required) {
            let in_queue = required_for_queue.get(&item).copied().unwrap_or(0);
            let left = inventory
                .available_right_now(&item)
                .saturating_sub(in_queue);
            let missing = required.saturating_sub(left);

            ui.label(name);
            ui.label(required.to_string());
            if missing > 0 {
                ui.colored_label(WARNING_COLOR, missing.to_string());
            } else {
                ui.label("-");
            }
            ui.end_row();
        }
    });
}

fn sort_by_name<'a>(
    context: &'a DetailsContext,
    materials: &BTreeMap<ItemId, u32>,
) -> Vec<(&'a str, ItemId, u32)> {
    let items = &context.game_data.items;
    let mut result: Vec<_> = materials
        .iter()
        .map(|(item, amount)| (items[item].name.as_str(), *item, *amount))
        .collect();
    result.sort();
    result
}

fn name_of_ship<'a>(context: &'a DetailsContext, id: ShipConfigId) -> &'a str {
    let configurations = &context.session_data.ship_configurations;
    configurations
        .get_by_id(&id)
        .map_or("[Unknown]", |x| x.name.as_str())
}
