use crate::session_data::ship_configs::ship_configuration::ShipConfigurationParts;
use crate::session_data::ship_configs::versioned_id::VersionedId;
use crate::session_data::ship_configs::{
    MOCK_CONSTRUCTION_SHIP_CONFIG_ID, MOCK_CONSTRUCTION_SHIP_CONFIG_NAME,
    MOCK_HARVESTING_SHIP_CONFIG_ID, MOCK_HARVESTING_SHIP_CONFIG_NAME, MOCK_MINING_SHIP_CONFIG_ID,
    MOCK_MINING_SHIP_CONFIG_NAME, MOCK_TRANSPORT_SHIP_CONFIG_ID, MOCK_TRANSPORT_SHIP_CONFIG_NAME,
    version,
};
use crate::session_data::{ShipConfigId, ShipConfiguration, ShipConfigurationVersions};
use bevy::platform::collections::HashMap;
use bevy::prelude::{Message, MessageWriter, Resource, World};
use game_data::{
    CONSTRUCTION_TOOL_ID, GAS_COLLECTOR_ID, Id, ItemId, ORE_MINING_LASER_ID, SHIP_HULL_MINER_ID,
    SHIP_HULL_TRANSPORT_ID, ShipHullManifest, ShipWeaponManifest,
};
use std::collections::BTreeMap;
use std::num::NonZeroU32;

#[derive(Resource, Default)]
pub struct ShipConfigurationManifest {
    items: HashMap<Id<ShipConfigurationVersions>, ShipConfigurationVersions>,
}

#[derive(Message)]
pub struct ShipConfigurationAddedEvent {
    pub id: ShipConfigId,
}

impl ShipConfigurationManifest {
    #[must_use]
    pub fn get_by_id(&self, version: &ShipConfigId) -> Option<&ShipConfiguration> {
        self.items.get(&version.id)?.get_version(&version.version)
    }

    #[must_use]
    #[allow(dead_code)]
    pub fn get_latest(&self, version: &ShipConfigId) -> Option<&ShipConfiguration> {
        Some(self.items.get(&version.id)?.latest())
    }

    /// The latest version of every [ShipConfiguration].
    pub fn iter_latest(&self) -> impl Iterator<Item = &ShipConfiguration> {
        self.items.values().map(|x| x.latest())
    }

    /// All the materials it takes to build that many ships of each kind.
    #[must_use]
    pub fn required_materials(
        &self,
        ships: impl IntoIterator<Item = (ShipConfigId, NonZeroU32)>,
    ) -> BTreeMap<ItemId, u32> {
        let mut result = BTreeMap::<_, u32>::new();
        for (id, amount) in ships {
            let configuration = self.get_by_id(&id);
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

    /// Inserts a new [ShipConfiguration] into this collection.
    #[allow(dead_code)]
    pub fn insert_new(
        &mut self,
        name: &str,
        initial_configuration: ShipConfiguration,
        mut added_events: MessageWriter<ShipConfigurationAddedEvent>,
    ) {
        let id = VersionedId::from_name(name).id;
        self.items
            .insert(id, ShipConfigurationVersions::new(initial_configuration));

        added_events.write(ShipConfigurationAddedEvent {
            id: ShipConfigId {
                id,
                version: version::INITIAL_VERSION,
            },
        });
    }

    #[must_use]
    pub fn mock_data(world: &mut World) -> Self {
        let mock_data = Self::create_mock_data(
            world.resource::<ShipHullManifest>(),
            world.resource::<ShipWeaponManifest>(),
        );

        let events: Vec<_> = mock_data
            .items
            .iter()
            .flat_map(|(id, configs)| {
                configs.versions.keys().map(|version| {
                    let (id, version) = (*id, *version);
                    ShipConfigurationAddedEvent {
                        id: ShipConfigId { id, version },
                    }
                })
            })
            .collect();
        world.write_message_batch(events);
        mock_data
    }

    fn create_mock_data(hulls: &ShipHullManifest, weapons: &ShipWeaponManifest) -> Self {
        let mut mock_data = HashMap::new();
        mock_data.insert(
            VersionedId::from_name(MOCK_TRANSPORT_SHIP_CONFIG_NAME).id,
            ShipConfigurationVersions::new(ShipConfiguration::from(
                MOCK_TRANSPORT_SHIP_CONFIG_ID,
                "Transport".into(),
                ShipConfigurationParts {
                    hull: SHIP_HULL_TRANSPORT_ID,
                    weapons: vec![],
                },
                hulls,
                weapons,
            )),
        );

        mock_data.insert(
            VersionedId::from_name(MOCK_MINING_SHIP_CONFIG_NAME).id,
            ShipConfigurationVersions::new(ShipConfiguration::from(
                MOCK_MINING_SHIP_CONFIG_ID,
                "Miner".into(),
                ShipConfigurationParts {
                    hull: SHIP_HULL_MINER_ID,
                    weapons: vec![ORE_MINING_LASER_ID, ORE_MINING_LASER_ID],
                },
                hulls,
                weapons,
            )),
        );

        mock_data.insert(
            VersionedId::from_name(MOCK_HARVESTING_SHIP_CONFIG_NAME).id,
            ShipConfigurationVersions::new(ShipConfiguration::from(
                MOCK_HARVESTING_SHIP_CONFIG_ID,
                "Harvester".into(),
                ShipConfigurationParts {
                    hull: SHIP_HULL_MINER_ID,
                    weapons: vec![GAS_COLLECTOR_ID, GAS_COLLECTOR_ID],
                },
                hulls,
                weapons,
            )),
        );

        mock_data.insert(
            VersionedId::from_name(MOCK_CONSTRUCTION_SHIP_CONFIG_NAME).id,
            ShipConfigurationVersions::new(ShipConfiguration::from(
                MOCK_CONSTRUCTION_SHIP_CONFIG_ID,
                "Builder".into(),
                ShipConfigurationParts {
                    hull: SHIP_HULL_MINER_ID,
                    weapons: vec![CONSTRUCTION_TOOL_ID, CONSTRUCTION_TOOL_ID],
                },
                hulls,
                weapons,
            )),
        );

        Self { items: mock_data }
    }
}
