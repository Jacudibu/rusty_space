use crate::session_data::ship_configs::ship_design::ShipDesign;
use crate::session_data::ship_configs::ship_template::ShipTemplate;
use crate::session_data::ship_configs::{
    MOCK_CONSTRUCTION_SHIP_CONFIG_ID, MOCK_HARVESTING_SHIP_CONFIG_ID, MOCK_MINING_SHIP_CONFIG_ID,
    MOCK_TRANSPORT_SHIP_CONFIG_ID,
};
use crate::session_data::{ShipConfigId, ShipConfiguration, ShipTemplateId};
use crate::types::persistent_entity_id::PersistentFactionId;
use crate::types::ship_role::{DefaultShipRole, ShipRole};
use bevy::platform::collections::HashMap;
use bevy::prelude::{Message, Resource};
use game_data::{
    CONSTRUCTION_TOOL_ID, GAS_COLLECTOR_ID, ItemId, ORE_MINING_LASER_ID, SHIP_HULL_MINER_ID,
    SHIP_HULL_TRANSPORT_ID, ShipHullManifest, ShipWeaponManifest,
};
use std::collections::BTreeMap;
use std::num::NonZeroU32;

/// Contains all templates, and everything they used to look like.
#[derive(Resource, Clone, Default)]
pub struct ShipConfigurationManifest {
    templates: HashMap<ShipTemplateId, ShipTemplate>,
}

/// There's a new template, or a new version of an existing one.
#[derive(Message)]
pub struct ShipConfigurationAddedEvent {
    pub id: ShipConfigId,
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

    /// Everyone is able to build these. They aren't part of any save file, as they are always the same.
    ///
    /// # Panics
    /// If the data files don't contain what they consist of.
    #[must_use]
    pub fn mock_data(ship_hulls: &ShipHullManifest, ship_weapons: &ShipWeaponManifest) -> Self {
        let transporter = ShipDesign {
            name: "Transport".into(),
            hull: SHIP_HULL_TRANSPORT_ID,
            weapons: vec![],
            role: ShipRole::Trade.into(),
        };
        let miner = ShipDesign {
            name: "Miner".into(),
            hull: SHIP_HULL_MINER_ID,
            weapons: vec![ORE_MINING_LASER_ID; 2],
            role: DefaultShipRole::MineClosestOre,
        };
        let harvester = ShipDesign {
            name: "Harvester".into(),
            hull: SHIP_HULL_MINER_ID,
            weapons: vec![GAS_COLLECTOR_ID; 2],
            role: DefaultShipRole::HarvestClosestGas,
        };
        let builder = ShipDesign {
            name: "Builder".into(),
            hull: SHIP_HULL_MINER_ID,
            weapons: vec![CONSTRUCTION_TOOL_ID; 2],
            role: ShipRole::Construct.into(),
        };

        let mut result = Self::default();
        for (id, design) in [
            (MOCK_TRANSPORT_SHIP_CONFIG_ID, transporter),
            (MOCK_MINING_SHIP_CONFIG_ID, miner),
            (MOCK_HARVESTING_SHIP_CONFIG_ID, harvester),
            (MOCK_CONSTRUCTION_SHIP_CONFIG_ID, builder),
        ] {
            let name = design.name.clone();
            let configuration = ShipConfiguration::new(id, design, ship_hulls, ship_weapons)
                .unwrap_or_else(|error| panic!("{name}: {error}"));
            result.insert(id.id, ShipTemplate::new(None, configuration));
        }
        result
    }
}
