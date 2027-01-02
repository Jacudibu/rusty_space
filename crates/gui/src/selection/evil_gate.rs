use crate::selection::details::{DetailsContext, SelectableComponentsItem};
use bevy_egui::egui::{Button, DragValue, Id, Ui};
use common::components::{EvilGate, EvilGateBehavior, EvilGateSettings};
use common::types::persistent_entity_id::ComponentWithPersistentId;
use player_commands::{PlayerCommand, PlayerCommandWriter, SentCommand};

const BEHAVIORS: [(EvilGateBehavior, &str); 2] = [
    (EvilGateBehavior::Defend, "Defend their sector"),
    (EvilGateBehavior::Attack, "Attack player sectors"),
];

/// What the player has changed, but the gate doesn't know about yet.
#[derive(Copy, Clone)]
struct Draft {
    settings: EvilGateSettings,
    /// None while the player is still moving the mouse or typing.
    command: Option<SentCommand>,
}

/// Everyone may change these, no matter who owns the gate. It's only meant for development.
pub fn draw_evil_gate(
    ui: &mut Ui,
    context: &DetailsContext,
    item: &SelectableComponentsItem,
    gate: &EvilGate,
    player_commands: &mut PlayerCommandWriter,
) {
    let id = Id::new(("evil gate", item.entity));
    let draft = ui.data(|x| x.get_temp::<Draft>(id));
    let draft = draft.filter(|x| x.command.is_none_or(|x| player_commands.is_pending(x)));
    let mut settings = draft.map_or(gate.settings, |x| x.settings);
    let previous = settings;

    let next_spawn = context
        .simulation_time
        .now()
        .remaining_time(gate.next_spawn());
    ui.label(format!("Next ship in {} s", next_spawn.as_secs()));

    let is_editing = ui
        .horizontal(|ui| {
            ui.label("New ship every");
            let value = DragValue::new(&mut settings.spawn_interval)
                .range(EvilGateSettings::SPAWN_INTERVALS)
                .speed(0.25)
                .suffix(" s");
            let value = ui.add(value);
            value.dragged() || value.has_focus()
        })
        .inner;

    ui.label("New ships:");
    for (behavior, name) in BEHAVIORS {
        ui.radio_value(&mut settings.behavior, behavior, name);
    }

    // Otherwise, there would be a command for every single step in between
    let is_unsent = draft.is_some_and(|x| x.command.is_none());
    if settings != previous || (is_unsent && !is_editing) {
        let gate = gate.id();
        let command = (!is_editing)
            .then(|| player_commands.send(PlayerCommand::ChangeEvilGate { gate, settings }));
        ui.data_mut(|x| x.insert_temp(id, Draft { settings, command }));
    }

    ui.separator();
    let ships = count_ships(context, item);
    ui.label(format!("Evil ships in this sector: {ships}"));
    let button = ui
        .add_enabled(ships > 0, Button::new("Launch invasion"))
        .on_hover_text("All of them leave together to attack the closest sector of a player")
        .on_disabled_hover_text("There aren't any ships yet");
    if button.clicked() {
        player_commands.send(PlayerCommand::LaunchInvasion { gate: gate.id() });
    }
}

fn count_ships(context: &DetailsContext, gate: &SelectableComponentsItem) -> usize {
    let (Some(owner), Some(position)) = (gate.owner, gate.position) else {
        return 0;
    };
    let ships = context.ships_in_sectors.iter();
    ships
        .filter(|(x, sector)| {
            x.faction_id == owner.faction_id && sector.sector() == position.sector
        })
        .count()
}
