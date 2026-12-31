use crate::selection::details::DetailsContext;
use crate::selection::supply_box::draw_command_box;
use crate::ship_templates::ShipTemplateWindow;
use crate::station_window::WARNING_COLOR;
use bevy_egui::egui::{Button, ComboBox, DragValue, Grid, Id, Ui};
use common::commands::ShipOrderChange;
use common::components::shipyard::Shipyard;
use common::session_data::{ShipConfiguration, ShipTemplateId};
use common::types::persistent_entity_id::{PersistentFactionId, PersistentStationId};
use common::types::ship_order::ShipOrder;
use economy::Inventory;
use game_data::{Constructable, ItemId};
use player_commands::{PlayerCommand, PlayerCommandWriter, SentCommand};
use std::collections::BTreeMap;
use std::num::NonZeroU32;

/// Only limits what can be typed in. Whoever needs more than that may order twice.
const MAX_AMOUNT: u32 = 999;

/// What the player is about to order.
#[derive(Copy, Clone)]
struct PlannedOrder {
    template: Option<ShipTemplateId>,
    amount: u32,
}

impl Default for PlannedOrder {
    fn default() -> Self {
        Self {
            template: None,
            amount: 1,
        }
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

/// Shows what's being built, and what's going to be built after that. Players may order more ships at their own shipyards.
pub fn draw_shipyard(
    ui: &mut Ui,
    context: &DetailsContext,
    shipyard: &Shipyard,
    inventory: &Inventory,
    our_station: Option<PersistentStationId>,
    player_commands: &mut PlayerCommandWriter,
    template_window: &mut ShipTemplateWindow,
) {
    ui.heading("Ship Construction");
    draw_ships_in_progress(ui, context, shipyard);
    if let Some(station) = our_station {
        draw_supply(ui, context, shipyard, station, player_commands);
    }

    let Some(station) = our_station else {
        draw_queue(ui, context, &shipyard.queue, false);
        return;
    };

    let sent_changes = SentChanges::load(ui, context);
    let queue = sent_changes.apply_to(context, station, shipyard);
    let changed_order = draw_queue(ui, context, &queue, true);

    let templates = context.ship_templates.get();
    let required = templates.required_materials(queue.iter().map(|x| (x.template, x.amount)));
    draw_missing_materials(ui, context, &required, inventory);

    let faction = player_commands.faction();
    let new_order = draw_new_order(ui, context, faction, station, &required, inventory);
    if let Some(change) = changed_order.or(new_order) {
        let command = player_commands.send(PlayerCommand::ChangeShipOrders { station, change });
        sent_changes.add(ui, command, station, change);
    }
    if ui.button("Design Ships (T)").clicked() {
        template_window.is_open = true;
    }
}

/// Fleets don't care about which shipyard it is, so all of them have the same list.
fn draw_supply(
    ui: &mut Ui,
    context: &DetailsContext,
    shipyard: &Shipyard,
    station: PersistentStationId,
    player_commands: &mut PlayerCommandWriter,
) {
    let is_enabled = draw_command_box(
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
    if !is_enabled {
        return;
    }
    let requested = context.fleet_overview.requested_ships();
    if requested.is_empty() {
        return;
    }
    let templates = context.ship_templates.get();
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
    for (id, module) in &shipyard.modules {
        let definition = context.game_data.shipyard_modules.get(id).unwrap();
        let name = definition.name_with_tier();
        ui.label(format!("{}x {name}", module.amount));

        for order in &module.active {
            let fleet = order.fleet.and_then(|x| context.fleet_overview.name_of(x));
            let fleet = fleet.map_or(String::new(), |x| format!(" for {x}"));
            ui.label(format!(
                "  - {}{fleet} | {}",
                name_of(templates.get_by_id(&order.ship_config)),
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
    let templates = context.ship_templates.get();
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
    faction: PersistentFactionId,
    station: PersistentStationId,
    required_for_queue: &BTreeMap<ItemId, u32>,
    inventory: &Inventory,
) -> Option<ShipOrderChange> {
    let templates = context.ship_templates.get();
    let options = templates.available_to(faction);

    let id = Id::new(("planned_ship_order", station));
    let mut planned = ui
        .data(|x| x.get_temp::<PlannedOrder>(id))
        .unwrap_or_default();
    let mut selected = options
        .iter()
        .map(|(id, _)| *id)
        .find(|x| planned.template == Some(*x))
        .or(options.first().map(|(id, _)| *id))?;

    ui.strong("Order Ships");
    let is_ordered = ui.horizontal(|ui| {
        ui.add(DragValue::new(&mut planned.amount).range(1..=MAX_AMOUNT));
        ui.label("x");
        ComboBox::from_id_salt("ship_template")
            .selected_text(name_of(templates.get_latest(&selected)))
            .show_ui(ui, |ui| {
                for (id, option) in options {
                    ui.selectable_value(&mut selected, id, &option.latest().design.name);
                }
            });
        ui.button("Order").clicked()
    });
    let is_ordered = is_ordered.inner;

    let amount = NonZeroU32::new(planned.amount)?;
    let required = templates.required_materials([(selected, amount)]);
    draw_required_materials(ui, context, &required, required_for_queue, inventory);

    planned.template = Some(selected);
    if is_ordered {
        planned.amount = PlannedOrder::default().amount;
    }
    ui.data_mut(|x| x.insert_temp(id, planned));
    is_ordered.then_some(ShipOrderChange::Add {
        template: selected,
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

fn name_of(ship: Option<&ShipConfiguration>) -> &str {
    ship.map_or("[Unknown]", |x| x.design.name.as_str())
}
