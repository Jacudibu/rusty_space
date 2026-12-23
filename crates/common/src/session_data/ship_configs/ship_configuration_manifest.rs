use crate::session_data::ship_configs::ship_configuration::ShipConfigurationParts;
use crate::session_data::ship_configs::versioned_id::VersionedId;
use crate::session_data::ship_configs::{
    MOCK_CONSTRUCTION_SHIP_CONFIG_ID, MOCK_CONSTRUCTION_SHIP_CONFIG_NAME,
    MOCK_HARVESTING_SHIP_CONFIG_ID, MOCK_HARVESTING_SHIP_CONFIG_NAME, MOCK_MINING_SHIP_CONFIG_ID,
    MOCK_MINING_SHIP_CONFIG_NAME, MOCK_TRANSPORT_SHIP_CONFIG_ID, MOCK_TRANSPORT_SHIP_CONFIG_NAME,
    version,
};
use crate::session_data::{ShipConfigId, ShipConfiguration, ShipConfigurationVersions};
use bevy::asset::Asset;
use bevy::platform::collections::HashMap;
use bevy::prelude::{Assets, Image, Message, MessageWriter, Mut, Resource, TypePath, World};
use game_data::{
    CONSTRUCTION_TOOL_ID, GAS_COLLECTOR_ID, ORE_MINING_LASER_ID, SHIP_HULL_MINER_ID,
    SHIP_HULL_TRANSPORT_ID, ShipHullManifest, ShipWeaponManifest,
};
use leafwing_manifest::identifier::Id;
use leafwing_manifest::manifest::{Manifest, ManifestFormat};
use serde::Deserialize;

#[derive(Resource, Asset, TypePath, Deserialize, Default)]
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
        let mock_data = world.resource_scope(|world, mut image_assets: Mut<Assets<Image>>| {
            Self::create_mock_data(
                &mut image_assets,
                world.resource::<ShipHullManifest>(),
                world.resource::<ShipWeaponManifest>(),
            )
        });

        Self::from_raw_manifest(mock_data, world).unwrap()
    }

    fn create_mock_data(
        image_assets: &mut Assets<Image>,
        hulls: &ShipHullManifest,
        weapons: &ShipWeaponManifest,
    ) -> Self {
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
                image_assets,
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
                image_assets,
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
                image_assets,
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
                image_assets,
            )),
        );

        Self { items: mock_data }
    }
}

impl Manifest for ShipConfigurationManifest {
    type RawManifest = ShipConfigurationManifest;
    type RawItem = ShipConfigurationVersions;
    type Item = ShipConfigurationVersions;
    type ConversionError = std::convert::Infallible;
    const FORMAT: ManifestFormat = ManifestFormat::Custom;

    fn from_raw_manifest(
        raw_manifest: Self::RawManifest,
        world: &mut World,
    ) -> Result<Self, Self::ConversionError> {
        let mut result = Self::default();
        let mut events = Vec::new();

        for (id, configs) in raw_manifest.items {
            events.extend(configs.versions.iter().map(|(version, _)| {
                ShipConfigurationAddedEvent {
                    id: ShipConfigId {
                        id,
                        version: *version,
                    },
                }
            }));
            result.items.insert(id, configs);
        }

        world.write_message_batch(events);
        Ok(result)
    }

    fn get(&self, id: Id<Self::Item>) -> Option<&Self::Item> {
        self.items.get(&id)
    }
}
