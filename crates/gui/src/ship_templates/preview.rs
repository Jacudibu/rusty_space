use bevy::ecs::system::SystemParam;
use bevy::log::warn;
use bevy::prelude::{Res, ResMut, Resource};
use common::session_data::ship_configs::ShipTemplateChange;
use common::session_data::{ShipConfigurationManifest, ShipTemplate, ShipTemplateId};
use common::simulation_time::SimulationTime;
use common::types::persistent_entity_id::NextPersistentIds;
use game_data::{ShipHullManifest, ShipWeaponManifest};
use player_commands::{PlayerCommand, PlayerCommandWriter};

/// What the templates are going to look like once everything has been executed that was sent so far.
///
/// That happens during the next tick, which won't be anytime soon if the game is paused. Players still want to order
/// whatever they've just designed.
#[derive(Resource, Default)]
pub(super) struct Preview(Option<ChangedTemplates>);

struct ChangedTemplates {
    /// The tick in which the changes were sent.
    tick: u32,
    templates: ShipConfigurationManifest,
    next_ids: NextPersistentIds,
}

impl Preview {
    fn get<'a>(
        &'a self,
        current: &'a ShipConfigurationManifest,
        time: &SimulationTime,
    ) -> &'a ShipConfigurationManifest {
        let changed = self.0.as_ref().filter(|x| x.tick == time.tick());
        changed.map_or(current, |x| &x.templates)
    }
}

/// All templates, including changes that are still on their way.
#[derive(SystemParam)]
pub struct ShipTemplates<'w> {
    current: Res<'w, ShipConfigurationManifest>,
    preview: Res<'w, Preview>,
    simulation_time: Res<'w, SimulationTime>,
}

impl ShipTemplates<'_> {
    pub fn get(&self) -> &ShipConfigurationManifest {
        self.preview.get(&self.current, &self.simulation_time)
    }
}

/// Same as [ShipTemplates], but it's also able to change those of the local player.
#[derive(SystemParam)]
pub(super) struct EditableShipTemplates<'w> {
    current: Res<'w, ShipConfigurationManifest>,
    preview: ResMut<'w, Preview>,
    simulation_time: Res<'w, SimulationTime>,
    next_ids: Res<'w, NextPersistentIds>,
    ship_hulls: Res<'w, ShipHullManifest>,
    ship_weapons: Res<'w, ShipWeaponManifest>,
    player_commands: PlayerCommandWriter<'w>,
}

impl EditableShipTemplates<'_> {
    /// Everything the local player is able to order, in alphabetical order.
    pub fn available(&self) -> Vec<(ShipTemplateId, &ShipTemplate)> {
        let templates = self.preview.get(&self.current, &self.simulation_time);
        templates.available_to(self.player_commands.faction())
    }

    pub fn change(&mut self, change: ShipTemplateChange) {
        let tick = self.simulation_time.tick();
        let previous_changes = self.preview.0.take().filter(|x| x.tick == tick);
        let mut changed = previous_changes.unwrap_or_else(|| ChangedTemplates {
            tick,
            templates: self.current.clone(),
            next_ids: self.next_ids.clone(),
        });

        let result = change.apply(
            self.player_commands.faction(),
            &mut changed.templates,
            &self.ship_hulls,
            &self.ship_weapons,
            &mut changed.next_ids,
        );
        self.preview.0 = Some(changed);
        match result {
            Ok(_) => self
                .player_commands
                .send(PlayerCommand::ChangeShipTemplate(change)),
            Err(error) => warn!("Unable to change a ship template: {error}"),
        }
    }
}
