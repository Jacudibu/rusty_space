use bevy::ecs::system::SystemParam;
use bevy::prelude::{Query, Res};
use common::components::{Rotation, Sector};
use common::constants;
use common::types::entity_wrappers::ShipEntity;
use common::types::map_layout::MapLayout;
use common::types::sector_position::SectorPosition;

/// Knows where cargo ends up if it's thrown out of a ship.
#[derive(SystemParam)]
pub(crate) struct CargoHatch<'w, 's> {
    ships: Query<'w, 's, (&'static SectorPosition, &'static Rotation)>,
    sectors: Query<'w, 's, &'static Sector>,
    map_layout: Res<'w, MapLayout>,
}

impl CargoHatch<'_, '_> {
    /// That's right behind the ship, otherwise nobody would be able to see it.
    pub fn position_behind(&self, ship: ShipEntity) -> Option<SectorPosition> {
        let (position, rotation) = self.ships.get(ship.into()).ok()?;
        let offset = rotation.forward() * constants::DISTANCE_TO_DROPPED_CARGO;
        let behind = position.local_position - offset;

        let sector = self.sectors.get(position.sector.into()).ok()?;
        let is_inside = self.map_layout.is_within_sector(sector.size, behind);
        // Nobody would be able to get there, so it stays below the ship.
        let local_position = if is_inside {
            behind
        } else {
            position.local_position
        };
        Some(SectorPosition::new(position.sector, local_position))
    }
}
