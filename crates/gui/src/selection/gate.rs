use crate::build_order::WARNING_COLOR;
use crate::selection::details::{DetailsContext, SelectableComponentsItem};
use crate::selection::supply_box::draw_supply_box;
use bevy_egui::egui::{Button, Id, Ui};
use common::components::{ClosedGate, Gate};
use common::types::persistent_entity_id::ComponentWithPersistentId;
use economy::Inventory;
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

    ui.heading("Required Goods");
    draw_required_goods(ui, context, closed_gate, inventory);

    if !context
        .ownership
        .may_open(player_commands.faction(), item.entity.into())
    {
        ui.label("Only the owner of this sector is able to open it.");
        return;
    }
    let gate = gate.id();
    draw_supply_box(
        ui,
        item.entity,
        &closed_gate.suppliers,
        player_commands,
        |is_enabled| PlayerCommand::SupplyGate { gate, is_enabled },
    );

    let id = Id::new(("opened gate", item.entity));
    let sent = ui.data(|x| x.get_temp::<SentCommand>(id));
    if sent.is_some_and(|x| player_commands.is_pending(x)) {
        ui.add_enabled(false, Button::new("Opening..."));
        return;
    }
    let button = ui
        .add_enabled(closed_gate.is_ready(inventory), Button::new("Open Gate"))
        .on_hover_text("There's no way to close it again")
        .on_disabled_hover_text("There are still some goods missing");
    if button.clicked() {
        let command = player_commands.send(PlayerCommand::OpenGate { gate });
        ui.data_mut(|x| x.insert_temp(id, command));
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
            ui.image(context.icons.items[item]);
            let name = &context.game_data.items[item].name;
            ui.label(format!("{delivered}/{required} {name}"));
            if incoming > 0 {
                ui.weak(format!("(+{incoming} on their way)"));
            }
        });
    }
}
