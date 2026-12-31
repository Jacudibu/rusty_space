use bevy::ecs::system::SystemParam;
use bevy::log::warn;
use bevy::prelude::{Res, ResMut, Resource};
use common::session_data::ship_configs::ShipTemplateChange;
use common::session_data::{ShipConfigurationManifest, ShipTemplate, ShipTemplateId};
use common::types::persistent_entity_id::NextPersistentIds;
use game_data::{ShipHullManifest, ShipModuleManifest};
use player_commands::{PendingCommands, PlayerCommand, PlayerCommandWriter, SentCommand};

/// What the templates are going to look like once everything has been executed that was sent so far.
///
/// Players want to order whatever they've just designed, even if the game is paused.
#[derive(Resource, Default)]
pub(super) struct Preview(Option<ChangedTemplates>);

struct ChangedTemplates {
    last_change: SentCommand,
    templates: ShipConfigurationManifest,
    next_ids: NextPersistentIds,
}

impl Preview {
    fn get<'a>(
        &'a self,
        current: &'a ShipConfigurationManifest,
        pending: &PendingCommands,
    ) -> &'a ShipConfigurationManifest {
        let changed = self.0.as_ref();
        let changed = changed.filter(|x| pending.contains(x.last_change));
        changed.map_or(current, |x| &x.templates)
    }
}

/// All templates, including changes that are still on their way.
#[derive(SystemParam)]
pub struct ShipTemplates<'w> {
    current: Res<'w, ShipConfigurationManifest>,
    preview: Res<'w, Preview>,
    pending_commands: Res<'w, PendingCommands>,
}

impl ShipTemplates<'_> {
    pub fn get(&self) -> &ShipConfigurationManifest {
        self.preview.get(&self.current, &self.pending_commands)
    }
}

/// Same as [ShipTemplates], but it's also able to change those of the local player.
#[derive(SystemParam)]
pub(super) struct EditableShipTemplates<'w> {
    current: Res<'w, ShipConfigurationManifest>,
    preview: ResMut<'w, Preview>,
    pending_commands: Res<'w, PendingCommands>,
    next_ids: Res<'w, NextPersistentIds>,
    ship_hulls: Res<'w, ShipHullManifest>,
    ship_modules: Res<'w, ShipModuleManifest>,
    player_commands: PlayerCommandWriter<'w>,
}

impl EditableShipTemplates<'_> {
    /// Everything the local player is able to order, in alphabetical order.
    pub fn available(&self) -> Vec<(ShipTemplateId, &ShipTemplate)> {
        let templates = self.preview.get(&self.current, &self.pending_commands);
        templates.available_to(self.player_commands.faction())
    }

    /// # Returns
    /// The template that was changed, or the one that has been created. None if it isn't possible.
    pub fn change(&mut self, change: ShipTemplateChange) -> Option<ShipTemplateId> {
        let previous_changes = self.preview.0.as_ref();
        let (templates, next_ids) = previous_changes
            .filter(|x| self.pending_commands.contains(x.last_change))
            .map_or((&*self.current, &*self.next_ids), |x| {
                (&x.templates, &x.next_ids)
            });
        let mut templates = templates.clone();
        let mut next_ids = next_ids.clone();

        let result = change.apply(
            self.player_commands.faction(),
            &mut templates,
            &self.ship_hulls,
            &self.ship_modules,
            &mut next_ids,
        );
        match result {
            Ok(version) => {
                let changed = match &change {
                    ShipTemplateChange::Create(_) => version.map(|x| x.id),
                    ShipTemplateChange::Update { template, .. }
                    | ShipTemplateChange::Delete(template) => Some(*template),
                };
                let command = PlayerCommand::ChangeShipTemplate(change);
                self.preview.0 = Some(ChangedTemplates {
                    last_change: self.player_commands.send(command),
                    templates,
                    next_ids,
                });
                changed
            }
            Err(error) => {
                warn!("Unable to change a ship template: {error}");
                None
            }
        }
    }
}
