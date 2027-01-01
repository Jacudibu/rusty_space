use bevy::ecs::system::SystemParam;
use bevy::prelude::Query;
use common::components::Owner;
use common::components::shipyard::Shipyard;
use common::sector_ownership::SectorOwnership;
use common::types::entity_wrappers::StationEntity;
use common::types::persistent_entity_id::PersistentFactionId;

/// Knows who does repairs.
#[derive(SystemParam)]
pub(crate) struct Shipyards<'w, 's> {
    shipyards: Query<'w, 's, (&'static Shipyard, &'static Owner)>,
    ownership: SectorOwnership<'w, 's>,
}

impl Shipyards<'_, '_> {
    /// Just like for new ships, that needs at least one module, and power. Whether there are enough materials doesn't matter.
    pub fn can_repair(&self, faction: PersistentFactionId, station: StationEntity) -> bool {
        let shipyard = self.shipyards.get(station.into());
        let is_ours = shipyard.is_ok_and(|(shipyard, owner)| {
            owner.faction_id == faction && shipyard.modules.values().any(|x| x.amount > 0)
        });
        is_ours && self.ownership.has_power(station)
    }
}
