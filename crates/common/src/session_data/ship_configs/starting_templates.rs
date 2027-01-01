use crate::components::ShipIcon;
use crate::session_data::ShipConfigId;
use crate::session_data::ship_configs::ship_design::ShipDesign;
use crate::session_data::ship_configs::{
    MOCK_CONSTRUCTION_SHIP_CONFIG_ID, MOCK_HARVESTING_SHIP_CONFIG_ID, MOCK_MINING_SHIP_CONFIG_ID,
    MOCK_TRANSPORT_SHIP_CONFIG_ID,
};
use crate::types::persistent_entity_id::PersistentFactionId;
use crate::types::ship_role::{DefaultShipRole, ShipRole};
use game_data::{
    CARGO_BAY_ID, CONSTRUCTION_TOOL_ID, GAS_COLLECTOR_ID, GAS_TANK_ID, ORE_BAY_ID,
    ORE_MINING_LASER_ID, SHIP_HULL_MINER_ID, SHIP_HULL_TRANSPORT_ID,
};

/// Everything a faction is able to order when a new universe starts.
///
/// There's nothing special about these templates, so their owner may change or delete them like any other.
#[derive(Copy, Clone, Debug)]
pub struct StartingTemplates {
    pub transporter: ShipConfigId,
    pub miner: ShipConfigId,
    pub harvester: ShipConfigId,
    pub builder: ShipConfigId,
}

impl StartingTemplates {
    /// These ids are already known while writing a test, but there can only be a single faction that owns them.
    pub(super) const MOCK: Self = Self {
        transporter: MOCK_TRANSPORT_SHIP_CONFIG_ID,
        miner: MOCK_MINING_SHIP_CONFIG_ID,
        harvester: MOCK_HARVESTING_SHIP_CONFIG_ID,
        builder: MOCK_CONSTRUCTION_SHIP_CONFIG_ID,
    };

    /// Every faction has its own ones, so nobody else is affected when somebody changes them.
    #[must_use]
    pub fn of(faction: PersistentFactionId) -> Self {
        let id = |name| ShipConfigId::from_name(&format!("{name}_of_faction_{faction}"));
        Self {
            transporter: id("transporter"),
            miner: id("miner"),
            harvester: id("harvester"),
            builder: id("builder"),
        }
    }

    pub(super) fn designs(&self) -> [(ShipConfigId, ShipDesign); 4] {
        let transporter = ShipDesign {
            name: "Transport".into(),
            hull: SHIP_HULL_TRANSPORT_ID,
            modules: vec![Some(CARGO_BAY_ID); 2],
            ammunition: 0,
            role: ShipRole::Trade.into(),
            icon: ShipIcon::default(),
        };
        let miner = ShipDesign {
            name: "Miner".into(),
            hull: SHIP_HULL_MINER_ID,
            modules: [
                Some(ORE_MINING_LASER_ID),
                Some(ORE_MINING_LASER_ID),
                Some(ORE_BAY_ID),
                Some(ORE_BAY_ID),
            ]
            .into(),
            ammunition: 0,
            role: DefaultShipRole::MineClosestOre,
            icon: ShipIcon::default(),
        };
        let harvester = ShipDesign {
            name: "Harvester".into(),
            hull: SHIP_HULL_MINER_ID,
            modules: [
                Some(GAS_COLLECTOR_ID),
                Some(GAS_COLLECTOR_ID),
                Some(GAS_TANK_ID),
                Some(GAS_TANK_ID),
            ]
            .into(),
            ammunition: 0,
            role: DefaultShipRole::HarvestClosestGas,
            icon: ShipIcon::default(),
        };
        let builder = ShipDesign {
            name: "Builder".into(),
            hull: SHIP_HULL_MINER_ID,
            modules: vec![Some(CONSTRUCTION_TOOL_ID); 2],
            ammunition: 0,
            role: ShipRole::Construct.into(),
            icon: ShipIcon::default(),
        };
        [
            (self.transporter, transporter),
            (self.miner, miner),
            (self.harvester, harvester),
            (self.builder, builder),
        ]
    }
}
