use crate::components::Sector;
use crate::types::entity_wrappers::SectorEntity;
use bevy::math::Vec2;
use bevy::prelude::{Component, Query};

/// Defines a position through a sector and the local position within it, whereby `[0, 0]` is the center of the sector.
///
/// As a component, this is where something really is. The simulation doesn't use any other kind of position.
///
/// Having a position doesn't necessarily mean that something can be found [inside the sector](crate::components::InSector):
/// Ships which are travelling through a gate aren't inside any sector, but their position is already
/// relative to the one they are about to enter.
#[derive(Component, Copy, Clone, Debug, PartialEq)]
pub struct SectorPosition {
    /// The sector of this position
    pub sector: SectorEntity,
    /// The local position within the sector
    pub local_position: Vec2,
}

impl SectorPosition {
    #[inline]
    pub fn new(sector: SectorEntity, local_position: Vec2) -> Self {
        Self {
            sector,
            local_position,
        }
    }

    /// Returns the same position as seen from the center of another sector, or None if one of them doesn't exist.
    ///
    /// Nothing gets rounded if it's the same sector.
    pub fn relative_to(&self, sector: SectorEntity, sectors: &Query<&Sector>) -> Option<Vec2> {
        if self.sector == sector {
            return Some(self.local_position);
        }

        let [own_sector, other_sector] =
            sectors.get_many([self.sector.into(), sector.into()]).ok()?;
        Some(self.local_position + own_sector.offset_from(other_sector))
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::types::sector_size::SectorSize;
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::World;
    use hexx::Hex;

    #[test]
    fn positions_are_converted_between_sectors() {
        let mut world = World::new();
        let sectors = [Vec2::new(1000.0, 0.0), Vec2::new(500.0, -200.0)].map(|x| {
            world
                .spawn(Sector::new(Hex::ZERO, x, SectorSize::NORMAL))
                .id()
                .into()
        });
        let missing_sector = world.spawn_empty().id().into();

        world
            .run_system_once(move |query: Query<&Sector>| {
                let [first, second] = sectors;
                let position = SectorPosition::new(first, Vec2::new(0.1, 20.0));
                assert_eq!(
                    Some(Vec2::new(0.1, 20.0)),
                    position.relative_to(first, &query)
                );
                assert_eq!(
                    Some(Vec2::new(500.1, 220.0)),
                    position.relative_to(second, &query)
                );
                assert_eq!(None, position.relative_to(missing_sector, &query));
            })
            .unwrap();
    }
}
