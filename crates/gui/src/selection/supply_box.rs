use bevy::prelude::Entity;
use bevy_egui::egui::{AsId, Atoms, Checkbox, Id, IntoAtoms, Ui};
use common::types::persistent_entity_id::PersistentFactionId;
use player_commands::{PlayerCommand, PlayerCommandWriter, SentCommand};
use std::collections::BTreeSet;

/// Lets the player decide whether their traders deliver goods to something that wouldn't get any otherwise.
pub fn draw_supply_box(
    ui: &mut Ui,
    entity: Entity,
    suppliers: &BTreeSet<PersistentFactionId>,
    player_commands: &mut PlayerCommandWriter,
    create_command: impl FnOnce(bool) -> PlayerCommand,
) {
    draw_command_box(
        ui,
        ("supplied by our traders", entity),
        "Supplied by our traders",
        suppliers.contains(&player_commands.faction()),
        player_commands,
        create_command,
    );
}

/// A checkbox that changes right away, even though it might take a while until the command gets executed.
///
/// # Returns
/// Whether there's a tick inside the box.
pub fn draw_command_box(
    ui: &mut Ui,
    id: impl AsId,
    label: impl IntoAtoms<'static>,
    is_enabled: bool,
    player_commands: &mut PlayerCommandWriter,
    create_command: impl FnOnce(bool) -> PlayerCommand,
) -> bool {
    let id = Id::new(id);
    let label: Atoms = label.into_atoms();
    let mut is_enabled = sent_or(ui, id, is_enabled, player_commands);

    if ui.add(Checkbox::new(&mut is_enabled, label)).changed() {
        let command = player_commands.send(create_command(is_enabled));
        ui.data_mut(|x| x.insert_temp(id, (is_enabled, command)));
    }
    is_enabled
}

/// Same as the result of [draw_command_box], for everything that depends on a box somewhere else.
pub fn is_ticked(
    ui: &Ui,
    id: impl AsId,
    is_enabled: bool,
    player_commands: &PlayerCommandWriter,
) -> bool {
    sent_or(ui, Id::new(id), is_enabled, player_commands)
}

fn sent_or(ui: &Ui, id: Id, is_enabled: bool, player_commands: &PlayerCommandWriter) -> bool {
    let sent = ui.data(|x| x.get_temp::<(bool, SentCommand)>(id));
    let pending = sent.filter(|(_, command)| player_commands.is_pending(*command));
    pending.map_or(is_enabled, |(is_enabled, _)| is_enabled)
}
