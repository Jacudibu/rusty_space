use crate::selection::details::{DetailsContext, SelectableComponentsItem};
use crate::selection::supply_box::draw_supply_box;
use crate::station_window::WARNING_COLOR;
use bevy::prelude::Entity;
use bevy_egui::egui::{Button, Id, Ui};
use common::components::{ClosedGate, Gate};
use common::types::persistent_entity_id::ComponentWithPersistentId;
use economy::Inventory;
use map_generation::SectorKind;
use player_commands::{PlayerCommand, PlayerCommandWriter, SentCommand};

/// Tells whether ships are able to use it. Otherwise, it's up to the player to change that.
pub fn draw_gate(
    ui: &mut Ui,
    context: &DetailsContext,
    item: &SelectableComponentsItem,
    gate: &Gate,
    player_commands: &mut PlayerCommandWriter,
) {
    let (Some(closed_gate), Some(inventory)) = (item.closed_gate, item.inventory) else {
        ui.label("Open");
        return;
    };
    ui.colored_label(WARNING_COLOR, "Closed, so nobody gets through");
    if let Some(unexplored) = item.unexplored_gate {
        ui.label(describe_unexplored(
            context.map.generator().kind_of(unexplored.leads_to),
        ));
    }

    ui.heading("Required Goods");
    draw_required_goods(ui, context, closed_gate, inventory);

    if !context
        .ownership
        .may_open(player_commands.faction(), item.entity.into())
    {
        ui.label("Only the owner of this sector is able to open it.");
        return;
    }
    draw_supply_box_of_gate(ui, item.entity, gate, closed_gate, player_commands);
    let is_ready = closed_gate.is_ready(inventory);
    draw_open_button(ui, item.entity, gate, is_ready, player_commands);
}

pub fn draw_supply_box_of_gate(
    ui: &mut Ui,
    entity: Entity,
    gate: &Gate,
    closed_gate: &ClosedGate,
    player_commands: &mut PlayerCommandWriter,
) {
    let gate = gate.id();
    draw_supply_box(
        ui,
        entity,
        &closed_gate.suppliers,
        player_commands,
        |is_enabled| PlayerCommand::SupplyGate { gate, is_enabled },
    );
}

pub fn draw_open_button(
    ui: &mut Ui,
    entity: Entity,
    gate: &Gate,
    is_ready: bool,
    player_commands: &mut PlayerCommandWriter,
) {
    let id = Id::new(("opened gate", entity));
    let sent = ui.data(|x| x.get_temp::<SentCommand>(id));
    if sent.is_some_and(|x| player_commands.is_pending(x)) {
        ui.add_enabled(false, Button::new("Opening..."));
        return;
    }
    let button = ui
        .add_enabled(is_ready, Button::new("Open Gate"))
        .on_hover_text("There's no way to close it again")
        .on_disabled_hover_text("There are still some goods missing");
    if button.clicked() {
        let command = player_commands.send(PlayerCommand::OpenGate { gate: gate.id() });
        ui.data_mut(|x| x.insert_temp(id, command));
    }
}

/// Same as [describe_unexplored], for when there isn't enough space for an entire sentence.
pub fn hint_about(kind: SectorKind) -> &'static str {
    match kind {
        SectorKind::Empty => "Dark and quiet",
        SectorKind::AsteroidField => "Lots of rocks",
        SectorKind::StarSystem => "Something bright",
    }
}

/// Players shouldn't have to open a gate just to find out that it isn't worth it, but it still needs to be a surprise.
fn describe_unexplored(kind: SectorKind) -> &'static str {
    match kind {
        SectorKind::Empty => "Nobody has ever been on the other side. It's dark and quiet.",
        SectorKind::AsteroidField => {
            "Nobody has ever been on the other side. There seem to be lots of rocks."
        }
        SectorKind::StarSystem => {
            "Nobody has ever been on the other side. There seems to be something bright."
        }
    }
}

fn draw_required_goods(
    ui: &mut Ui,
    context: &DetailsContext,
    closed_gate: &ClosedGate,
    inventory: &Inventory,
) {
    for (item, required) in &closed_gate.required_goods {
        let (delivered, incoming) = inventory
            .get(item)
            .map_or((0, 0), |x| (x.current, x.planned_incoming));
        ui.horizontal(|ui| {
            ui.add(context.icons.items[item]);
            let name = &context.game_data.items[item].name;
            ui.label(format!("{delivered}/{required} {name}"));
            if incoming > 0 {
                ui.weak(format!("(+{incoming} on their way)"));
            }
        });
    }
}
