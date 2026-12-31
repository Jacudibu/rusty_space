use bevy::prelude::{Deref, DerefMut};
use common::session_data::ShipConfigId;
use common::simulation_time::SimulationTimestamp;
use common::types::local_hex_position::LocalHexPosition;
use common::types::persistent_entity_id::{PersistentFactionId, PersistentShipId};
use persistence::data::{
    InventorySaveData, SaveDataCollection, ShipBehaviorSaveData, ShipSaveData,
};

#[derive(Deref, DerefMut, Default)]
pub struct ShipBuilder {
    pub data: Vec<ShipSaveData>,
}

impl ShipBuilder {
    pub fn add(
        &mut self,
        config_id: ShipConfigId,
        position: LocalHexPosition,
        rotation: f32,
        name: impl Into<String>,
        behavior: ShipBehaviorSaveData,
        owner: PersistentFactionId,
    ) -> &mut ShipSaveData {
        self.push(ShipSaveData {
            id: PersistentShipId::next(),
            owner,
            config_id,
            name: name.into(),
            position,
            rotation,
            behavior,
            forward_velocity: 0.0,
            angular_velocity: 0.0,
            scale: 1.0,
            next_idle_update: SimulationTimestamp::MIN,
            docked_at: None,
            active_task: None,
            queued_tasks: Vec::new(),
            inventory: InventorySaveData::default(),
            damage: None,
            guns_ready_at: Vec::new(),
            retreat: None,
        });
        self.data.last_mut().unwrap()
    }

    pub fn build(self) -> SaveDataCollection<ShipSaveData> {
        SaveDataCollection { data: self.data }
    }
}
