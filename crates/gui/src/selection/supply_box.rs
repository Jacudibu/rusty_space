use bevy::prelude::Entity;
use bevy_egui::egui::{Checkbox, Id, Ui};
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
    let id = Id::new(("supplied by our traders", entity));
    let sent = ui.data(|x| x.get_temp::<(bool, SentCommand)>(id));
    let pending = sent.filter(|(_, command)| player_commands.is_pending(*command));
    let is_supplied = suppliers.contains(&player_commands.faction());
    let mut is_enabled = pending.map_or(is_supplied, |(is_enabled, _)| is_enabled);

    let checkbox = Checkbox::new(&mut is_enabled, "Supplied by our traders");
    if ui.add(checkbox).changed() {
        let command = player_commands.send(create_command(is_enabled));
        ui.data_mut(|x| x.insert_temp(id, (is_enabled, command)));
    }
}
