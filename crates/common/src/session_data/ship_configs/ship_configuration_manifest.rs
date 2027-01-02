use crate::session_data::ship_configs::evil_ships::EVIL_SHIPS;
use crate::session_data::ship_configs::ship_design::ShipDesign;
use crate::session_data::ship_configs::ship_template::ShipTemplate;
use crate::session_data::ship_configs::starting_templates::StartingTemplates;
use crate::session_data::{ShipConfigId, ShipConfiguration, ShipTemplateId};
use crate::types::persistent_entity_id::PersistentFactionId;
use bevy::platform::collections::HashMap;
use bevy::prelude::{Message, Resource};
use game_data::{ItemId, ShipHullManifest, ShipModuleManifest};
use std::collections::BTreeMap;
use std::num::NonZeroU32;

/// Contains all templates, and everything they used to look like.
#[derive(Resource, Clone, Default)]
pub struct ShipConfigurationManifest {
    templates: HashMap<ShipTemplateId, ShipTemplate>,
}

/// There's a new template, a new version of an existing one, or it has been deleted.
#[derive(Message)]
pub struct ShipTemplateChangedEvent {
    pub template: ShipTemplateId,
}

impl ShipConfigurationManifest {
    #[must_use]
    pub fn get_by_id(&self, version: &ShipConfigId) -> Option<&ShipConfiguration> {
        self.templates
            .get(&version.id)?
            .get_version(&version.version)
    }

    #[must_use]
    pub fn get_latest(&self, id: &ShipTemplateId) -> Option<&ShipConfiguration> {
        self.templates.get(id).map(|x| x.latest())
    }

    #[must_use]
    pub fn get_template(&self, id: &ShipTemplateId) -> Option<&ShipTemplate> {
        self.templates.get(id)
    }

    pub(super) fn get_template_mut(&mut self, id: &ShipTemplateId) -> Option<&mut ShipTemplate> {
        self.templates.get_mut(id)
    }

    /// Adds a template, or replaces it.
    pub fn insert(&mut self, id: ShipTemplateId, template: ShipTemplate) {
        self.templates.insert(id, template);
    }

    /// Every single template, in no particular order.
    pub fn iter(&self) -> impl Iterator<Item = (&ShipTemplateId, &ShipTemplate)> {
        self.templates.iter()
    }

    /// Everything this faction is able to order, in alphabetical order.
    #[must_use]
    pub fn available_to(
        &self,
        faction: PersistentFactionId,
    ) -> Vec<(ShipTemplateId, &ShipTemplate)> {
        let mut result: Vec<_> = self
            .iter()
            .filter(|(_, template)| template.is_available_to(faction))
            .map(|(id, template)| (*id, template))
            .collect();
        result.sort_by_key(|(id, template)| (&template.latest().design.name, *id));
        result
    }

    /// All the materials it takes to build the latest version of these ships.
    #[must_use]
    pub fn required_materials(
        &self,
        ships: impl IntoIterator<Item = (ShipTemplateId, NonZeroU32)>,
    ) -> BTreeMap<ItemId, u32> {
        let mut result = BTreeMap::<_, u32>::new();
        for (id, amount) in ships {
            let configuration = self.get_latest(&id);
            for material in configuration
                .iter()
                .flat_map(|x| &x.computed_stats.required_materials)
            {
                let total = result.entry(material.item_id).or_default();
                // Nobody is going to build that many ships, but players may order as many as they like
                *total = total.saturating_add(material.amount.saturating_mul(amount.get()));
            }
        }
        result
    }

    /// Every faction needs these once, right when a new universe is created. Afterwards, they are part of its save files.
    ///
    /// # Panics
    /// If the data files don't contain what they consist of.
    pub fn add_starting_templates(
        &mut self,
        faction: PersistentFactionId,
        ship_hulls: &ShipHullManifest,
        ship_modules: &ShipModuleManifest,
    ) {
        let templates = StartingTemplates::of(faction);
        self.insert_designs(templates.designs(), faction, ship_hulls, ship_modules);
    }

    /// Everything that might come out of an [EvilGate](crate::components::EvilGate).
    ///
    /// # Panics
    /// If the data files don't contain what they consist of.
    pub fn add_evil_ships(
        &mut self,
        faction: PersistentFactionId,
        ship_hulls: &ShipHullManifest,
        ship_modules: &ShipModuleManifest,
    ) {
        let designs = EVIL_SHIPS
            .iter()
            .map(|x| (x.config_id(faction), x.design()));
        self.insert_designs(designs, faction, ship_hulls, ship_modules);
    }

    /// The starting templates of a single faction, but their ids are constants (`MOCK_...`). Only meant to be used by tests.
    #[must_use]
    pub fn mock_data(
        faction: PersistentFactionId,
        ship_hulls: &ShipHullManifest,
        ship_modules: &ShipModuleManifest,
    ) -> Self {
        let mut result = Self::default();
        let templates = StartingTemplates::MOCK;
        result.insert_designs(templates.designs(), faction, ship_hulls, ship_modules);
        result
    }

    fn insert_designs(
        &mut self,
        designs: impl IntoIterator<Item = (ShipConfigId, ShipDesign)>,
        faction: PersistentFactionId,
        ship_hulls: &ShipHullManifest,
        ship_modules: &ShipModuleManifest,
    ) {
        for (id, design) in designs {
            let name = design.name.clone();
            let configuration = ShipConfiguration::new(id, design, ship_hulls, ship_modules)
                .unwrap_or_else(|error| panic!("{name}: {error}"));
            self.insert(id.id, ShipTemplate::new(faction, configuration));
        }
    }
}
