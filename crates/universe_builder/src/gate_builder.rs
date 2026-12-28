use bevy::prelude::{Deref, DerefMut};
use common::types::local_hex_position::LocalHexPosition;
use common::types::persistent_entity_id::PersistentGateId;
use game_data::ItemId;
use persistence::data::{ClosedGateSaveData, GatePairSaveData, GateSaveData, SaveDataCollection};

#[derive(Deref, DerefMut, Default)]
pub struct GatePairBuilder {
    data: Vec<GatePairSaveData>,
}

impl GatePairBuilder {
    /// Adds two gates that are already open.
    pub fn add(&mut self, from: LocalHexPosition, to: LocalHexPosition) -> &mut GatePairSaveData {
        let [from, to] = [from, to].map(|x| open_gate(PersistentGateId::next(), x));
        self.data.push(GatePairSaveData { from, to });
        self.data.last_mut().unwrap()
    }

    /// Nobody is able to use these gates until all of these goods have been delivered to one of them.
    pub fn add_closed(
        &mut self,
        from: LocalHexPosition,
        to: LocalHexPosition,
        required_goods: impl Into<Vec<(ItemId, u32)>>,
    ) -> &mut GatePairSaveData {
        let [from, to] = [from, to].map(|x| (PersistentGateId::next(), x));
        let required_goods = required_goods.into();
        self.data.push(GatePairSaveData {
            from: closed_gate(from.0, from.1, required_goods.clone()),
            to: closed_gate(to.0, to.1, required_goods),
        });
        self.data.last_mut().unwrap()
    }

    pub fn build(self) -> SaveDataCollection<GatePairSaveData> {
        SaveDataCollection { data: self.data }
    }
}

pub fn open_gate(id: PersistentGateId, position: LocalHexPosition) -> GateSaveData {
    GateSaveData {
        id,
        position,
        orbit: None,
        closed: None,
    }
}

/// Nothing has been delivered yet.
pub fn closed_gate(
    id: PersistentGateId,
    position: LocalHexPosition,
    required_goods: impl Into<Vec<(ItemId, u32)>>,
) -> GateSaveData {
    GateSaveData {
        closed: Some(ClosedGateSaveData {
            required_goods: required_goods.into(),
            ..Default::default()
        }),
        ..open_gate(id, position)
    }
}
