use crate::selection::details::DetailsContext;
use crate::selection::supply_box::{draw_command_box, is_ticked};
use crate::selection::widgets::{Cell, Column, Value, draw_labeled_value, draw_row, shorten};
use crate::station_window::{WARNING_COLOR, format_duration};
use bevy_egui::egui::{Align, Button, ComboBox, DragValue, Id, Layout, Ui};
use common::commands::ShipOrderChange;
use common::components::shipyard::Shipyard;
use common::session_data::{ShipConfiguration, ShipTemplateId};
use common::types::persistent_entity_id::PersistentStationId;
use common::types::ship_order::ShipOrder;
use economy::Inventory;
use game_data::ItemId;
use player_commands::{PlayerCommand, PlayerCommandWriter, SentCommand};
use std::collections::BTreeMap;
use std::num::NonZeroU32;

/// Only limits what can be typed in. Whoever needs more than that may order twice.
const MAX_AMOUNT: u32 = 999;

const SPACE_ABOVE_TITLES: f32 = 8.0;
const MATERIALS: [Column; 3] = [(180.0, Align::Min), (90.0, Align::Max), (90.0, Align::Max)];

/// What the player is about to order.
#[derive(Copy, Clone)]
struct PlannedOrder {
    template: ShipTemplateId,
    amount: u32,
}

impl PlannedOrder {
    fn id_of(station: PersistentStationId) -> Id {
        Id::new(("planned_ship_order", station))
    }

    /// None if there aren't any templates.
    fn load(
        ui: &Ui,
        context: &DetailsContext,
        station: PersistentStationId,
        player_commands: &PlayerCommandWriter,
    ) -> Option<Self> {
        let planned = ui.data(|x| x.get_temp::<Self>(Self::id_of(station)));
        let templates = context.ship_templates.get();
        let options = templates.available_to(player_commands.faction());
        planned
            .filter(|planned| options.iter().any(|(id, _)| *id == planned.template))
            .or(options.first().map(|(template, _)| Self {
                template: *template,
                amount: planned.map_or(1, |x| x.amount),
            }))
    }

    fn save(self, ui: &Ui, station: PersistentStationId) {
        ui.data_mut(|x| x.insert_temp(Self::id_of(station), self));
    }
}

/// Everything that was sent, but hasn't been executed yet. Until then, it should look as if it has already happened.
///
/// Shipyards share their ids, so this includes the changes for all of them.
#[derive(Clone, Default)]
struct SentChanges(Vec<(SentCommand, PersistentStationId, ShipOrderChange)>);

impl SentChanges {
    const ID: &'static str = "sent ship orders";

    fn load(ui: &Ui, context: &DetailsContext) -> Self {
        let mut result = ui
            .data(|x| x.get_temp::<Self>(Id::new(Self::ID)))
            .unwrap_or_default();
        let pending = &context.pending_commands;
        result.0.retain(|(command, ..)| pending.contains(*command));
        result
    }

    fn add(
        mut self,
        ui: &Ui,
        command: SentCommand,
        station: PersistentStationId,
        change: ShipOrderChange,
    ) {
        self.0.push((command, station, change));
        ui.data_mut(|x| x.insert_temp(Id::new(Self::ID), self));
    }

    /// What the queue is going to look like once all of them have been executed.
    fn apply_to(
        &self,
        context: &DetailsContext,
        station: PersistentStationId,
        shipyard: &Shipyard,
    ) -> Vec<ShipOrder> {
        let mut next_ids = context.next_ids.clone();
        let mut queue = shipyard.queue.clone();
        let mut queue_of_others = Vec::new();
        for (_, id, change) in &self.0 {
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

/// The queue as it's going to be, and everything it takes to build that.
fn queue_of(
    ui: &Ui,
    context: &DetailsContext,
    shipyard: &Shipyard,
    our_station: Option<PersistentStationId>,
) -> (Vec<ShipOrder>, BTreeMap<ItemId, u32>) {
    let queue = match our_station {
        Some(station) => SentChanges::load(ui, context).apply_to(context, station, shipyard),
        None => shipyard.queue.clone(),
    };
    let templates = context.ship_templates.get();
    let required = templates.required_materials(queue.iter().map(|x| (x.template, x.amount)));
    (queue, required)
}

fn change_orders(
    ui: &Ui,
    context: &DetailsContext,
    station: PersistentStationId,
    change: ShipOrderChange,
    player_commands: &mut PlayerCommandWriter,
) {
    let command = player_commands.send(PlayerCommand::ChangeShipOrders { station, change });
    SentChanges::load(ui, context).add(ui, command, station, change);
}

/// Whether the shipyard has anything to do.
pub fn describe_shipyard(
    ui: &Ui,
    context: &DetailsContext,
    shipyard: &Shipyard,
    inventory: &Inventory,
    our_station: Option<PersistentStationId>,
) -> Value {
    let in_progress: usize = shipyard.modules.values().map(|x| x.active.len()).sum();
    if in_progress > 0 {
        return Value::normal(format!("{in_progress} in progress"));
    }
    let (queue, required) = queue_of(ui, context, shipyard, our_station);
    let in_queue: u32 = queue.iter().map(|x| x.amount.get()).sum();
    let mut required = required.iter();
    if in_queue == 0 {
        Value::weak("idle")
    } else if required.any(|(item, amount)| inventory.available_right_now(item) < *amount) {
        Value::warning("missing materials")
    } else {
        Value::normal(format!("{} in queue", shorten(in_queue)))
    }
}

/// Lets the player choose which ships should be built next, and how many of them.
///
/// # Returns
/// Whether the player is doing something in here. They probably want to see what it takes.
pub fn draw_new_order(
    ui: &mut Ui,
    context: &DetailsContext,
    shipyard: &Shipyard,
    station: PersistentStationId,
    player_commands: &mut PlayerCommandWriter,
) -> bool {
    let mut is_in_use = false;
    if let Some(mut planned) = PlannedOrder::load(ui, context, station, player_commands) {
        let templates = context.ship_templates.get();
        let options = templates.available_to(player_commands.faction());
        let previous = planned.template;
        let (amount, order) = ui
            .horizontal(|ui| {
                let amount = ui.add(DragValue::new(&mut planned.amount).range(1..=MAX_AMOUNT));
                // The button always stays at the same place
                let order = ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let order = ui.button("Order");
                    let combo_box = ComboBox::from_id_salt("ship_template")
                        .width(ui.available_width())
                        .truncate()
                        .selected_text(name_of(templates.get_latest(&previous)))
                        .show_ui(ui, |ui| {
                            for (id, option) in options {
                                let name = &option.latest().design.name;
                                ui.selectable_value(&mut planned.template, id, name);
                            }
                        });
                    is_in_use |= combo_box.response.clicked();
                    order
                });
                (amount, order.inner)
            })
            .inner;
        is_in_use |= amount.changed() || amount.gained_focus() || order.clicked();
        is_in_use |= planned.template != previous;

        if order.clicked()
            && let Some(amount) = NonZeroU32::new(planned.amount)
        {
            let template = planned.template;
            let change = ShipOrderChange::Add { template, amount };
            change_orders(ui, context, station, change, player_commands);
            // Nobody wants to order another dozen by accident
            planned.amount = 1;
        }
        planned.save(ui, station);
    }

    draw_command_box(
        ui,
        ("supply fleets", station),
        "Supply fleets with ships",
        shipyard.is_supplying_fleets,
        player_commands,
        |is_enabled| PlayerCommand::SupplyFleets {
            station,
            is_enabled,
        },
    );
    is_in_use
}

/// Shows what's being built, and what's going to be built after that. Players may change that at their own shipyards.
pub fn draw_shipyard(
    ui: &mut Ui,
    context: &DetailsContext,
    shipyard: &Shipyard,
    inventory: &Inventory,
    our_station: Option<PersistentStationId>,
    player_commands: &mut PlayerCommandWriter,
) {
    draw_ships_in_progress(ui, context, shipyard);
    let (queue, required) = queue_of(ui, context, shipyard, our_station);
    let change = draw_queue(ui, context, &queue, our_station.is_some());
    let Some(station) = our_station else {
        return;
    };
    if let Some(change) = change {
        change_orders(ui, context, station, change, player_commands);
    }
    draw_missing_materials(ui, context, &required, inventory);
    draw_requested_ships(ui, context, shipyard, station, player_commands);
    if let Some(planned) = PlannedOrder::load(ui, context, station, player_commands) {
        draw_planned_order(ui, context, planned, &required, inventory);
    }
}

/// Fleets don't care about which shipyard it is, so all of them have the same list.
fn draw_requested_ships(
    ui: &mut Ui,
    context: &DetailsContext,
    shipyard: &Shipyard,
    station: PersistentStationId,
    player_commands: &PlayerCommandWriter,
) {
    let id = ("supply fleets", station);
    if !is_ticked(ui, id, shipyard.is_supplying_fleets, player_commands) {
        return;
    }
    let requested = context.fleet_overview.requested_ships();
    if requested.is_empty() {
        return;
    }
    let templates = context.ship_templates.get();
    ui.add_space(SPACE_ABOVE_TITLES);
    ui.strong("Requested by Fleets")
        .on_hover_text("Your orders in the queue always come first");
    for (template, fleet, amount) in requested {
        let name = name_of(templates.get_latest(&template));
        ui.label(format!("{amount} x {name} for {}", fleet.name));
    }
}

fn draw_ships_in_progress(ui: &mut Ui, context: &DetailsContext, shipyard: &Shipyard) {
    let now = context.simulation_time.now();
    let templates = context.ship_templates.get();
    let active = shipyard.modules.values().flat_map(|x| &x.active);
    let mut is_idle = true;
    for order in active {
        is_idle = false;
        let fleet = order.fleet.and_then(|x| context.fleet_overview.name_of(x));
        let fleet = fleet.map_or(String::new(), |x| format!(" for {x}"));
        let name = name_of(templates.get_by_id(&order.ship_config));
        let seconds = now.remaining_time(order.finished_at).as_secs() + 1;
        let time = Value::normal(format_duration(seconds as u32));
        draw_labeled_value(ui, &format!("{name}{fleet}"), &time);
    }
    if is_idle {
        ui.label("Nothing is under construction");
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
    let templates = context.ship_templates.get();
    ui.add_space(SPACE_ABOVE_TITLES);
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
                let name = name_of(templates.get_latest(&order.template));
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

    ui.add_space(SPACE_ABOVE_TITLES);
    ui.strong("Missing Materials");
    for (name, _, amount) in missing {
        ui.colored_label(WARNING_COLOR, format!("{amount} x {name}"));
    }
}

/// What it takes to build whatever the player is about to order.
fn draw_planned_order(
    ui: &mut Ui,
    context: &DetailsContext,
    planned: PlannedOrder,
    required_for_queue: &BTreeMap<ItemId, u32>,
    inventory: &Inventory,
) {
    let Some(amount) = NonZeroU32::new(planned.amount) else {
        return;
    };
    let templates = context.ship_templates.get();
    let required = templates.required_materials([(planned.template, amount)]);
    let name = name_of(templates.get_latest(&planned.template));

    ui.add_space(SPACE_ABOVE_TITLES);
    ui.strong(format!("Needed for {amount} x {name}"));
    draw_row(
        ui,
        &MATERIALS,
        ["Item", "Required", "Missing"].map(Cell::Title),
    )
    .on_hover_text("Whatever is in stock is used for the queue first");
    for (name, item, required) in sort_by_name(context, &required) {
        let in_queue = required_for_queue.get(&item).copied().unwrap_or(0);
        let left = inventory
            .available_right_now(&item)
            .saturating_sub(in_queue);
        let missing = required.saturating_sub(left);
        let missing_cell = match missing {
            0 => Cell::Weak("-".to_string()),
            missing => Cell::Warning(shorten(missing)),
        };
        let icon = context.icons.items[&item];
        let cells = [
            Cell::Item(icon, name),
            Cell::Text(shorten(required)),
            missing_cell,
        ];
        draw_row(ui, &MATERIALS, cells).on_hover_ui(|ui| {
            ui.strong(name);
            ui.label(format!("Required: {required}"));
            ui.label(format!("Missing: {missing}"));
        });
    }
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

fn name_of(ship: Option<&ShipConfiguration>) -> &str {
    ship.map_or("[Unknown]", |x| x.design.name.as_str())
}
