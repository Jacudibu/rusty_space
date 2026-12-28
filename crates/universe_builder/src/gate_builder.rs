use bevy::prelude::{Deref, DerefMut};
use common::types::local_hex_position::LocalHexPosition;
use common::types::persistent_entity_id::PersistentGateId;
use game_data::ItemId;
use persistence::data::{ClosedGatePairSaveData, GatePairSaveData, SaveDataCollection};

#[derive(Deref, DerefMut, Default)]
pub struct GatePairBuilder {
    data: Vec<GatePairSaveData>,
}

impl GatePairBuilder {
    /// Adds two gates that are already open.
    pub fn add(&mut self, from: LocalHexPosition, to: LocalHexPosition) -> &mut GatePairSaveData {
        self.data.push(GatePairSaveData {
            from_id: PersistentGateId::next(),
            from_position: from,
            from_orbit: None,
            to_id: PersistentGateId::next(),
            to_position: to,
            to_orbit: None,
            closed: None,
        });
        self.data.last_mut().unwrap()
    }

    /// Nobody is able to use these gates until all of these goods have been delivered to one of them.
    pub fn add_closed(
        &mut self,
        from: LocalHexPosition,
        to: LocalHexPosition,
        required_goods: impl Into<Vec<(ItemId, u32)>>,
    ) -> &mut GatePairSaveData {
        let result = self.add(from, to);
        result.closed = Some(ClosedGatePairSaveData::new(required_goods));
        result
    }

    pub fn build(self) -> SaveDataCollection<GatePairSaveData> {
        SaveDataCollection { data: self.data }
    }
}
