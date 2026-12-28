use crate::selection::details::{DetailsContext, SelectableComponentsItem};
use bevy_egui::egui::{Button, CollapsingHeader, Id, Ui};
use common::types::module_counts::ModuleCounts;
use common::types::persistent_entity_id::PersistentStationId;
use game_data::{ConstructableModuleId, Tier};
use player_commands::{PlayerCommand, PlayerCommandWriter, SentCommand};

/// Everything that was sent, but hasn't been executed yet. Until then, it should look as if it has already happened.
#[derive(Clone, Default)]
struct SentModules(Vec<(SentCommand, ConstructableModuleId)>);

/// Lists all the modules of one of our stations, and lets the player get rid of them.
pub fn draw_tear_down(
    ui: &mut Ui,
    context: &DetailsContext,
    item: &SelectableComponentsItem,
    station: PersistentStationId,
    player_commands: &mut PlayerCommandWriter,
) {
    let Some(extensions) = item.extensions else {
        return;
    };
    let mut counts = ModuleCounts::new(extensions, item.production, item.shipyard);

    let id = Id::new(("torn down modules", station));
    let mut sent = ui
        .data(|x| x.get_temp::<SentModules>(id))
        .unwrap_or_default();
    let pending = &context.pending_commands;
    sent.0.retain(|(command, _)| pending.contains(*command));
    for (_, module) in &sent.0 {
        // If it has to stay, nothing is going to happen
        let _ = counts.tear_down(module);
    }

    let selected = CollapsingHeader::new("Tear Down Modules")
        .id_salt("tear_down")
        .show(ui, |ui| draw_modules(ui, context, &counts))
        .body_returned
        .flatten();
    if let Some(module) = selected {
        let command = player_commands.send(PlayerCommand::TearDownModule { station, module });
        sent.0.push((command, module));
    }
    ui.data_mut(|x| x.insert_temp(id, sent));
}

/// # Returns
/// The module which should be torn down, if there is any.
fn draw_modules(
    ui: &mut Ui,
    context: &DetailsContext,
    counts: &ModuleCounts,
) -> Option<ConstructableModuleId> {
    let modules = &context.constructable_modules;
    let mut result = None;

    // The oldest ones are the first that nobody needs anymore
    let ids = Tier::ALL.into_iter().flat_map(|x| modules.of_tier(x));
    for (id, _) in ids.filter(|(id, _)| counts.get(id) > 0) {
        ui.push_id(modules.name(&id), |ui| {
            ui.horizontal(|ui| {
                match counts.check_tear_down(&id) {
                    Ok(()) => {
                        // The button is inside a menu, so nobody will press it by accident.
                        ui.menu_button("Tear Down", |ui| {
                            ui.label("Everything it was made of is lost.");
                            ui.label(consequence(&id));
                            if ui.button("Tear down one of these").clicked() {
                                result = Some(id);
                            }
                        });
                    }
                    Err(reason) => {
                        ui.add_enabled(false, Button::new("Tear Down"))
                            .on_disabled_hover_text(reason.to_string());
                    }
                }
                ui.label(format!("{}x {}", counts.get(&id), modules.name(&id)));
            });
        });
    }
    result
}

/// Nobody should be afraid of losing more than the module itself.
fn consequence(module: &ConstructableModuleId) -> &'static str {
    match module {
        ConstructableModuleId::ProductionModule(_) => {
            "If all of them are busy, unfinished goods turn back into their ingredients."
        }
        ConstructableModuleId::ShipyardModule(_) => {
            "Unfinished ships turn back into their materials. Without any shipyard, all orders are gone."
        }
        ConstructableModuleId::StorageModule(_) => {
            "All goods stay, even if there's not enough space for them."
        }
        ConstructableModuleId::DockingModule(_) => "Docked ships aren't affected.",
    }
}
