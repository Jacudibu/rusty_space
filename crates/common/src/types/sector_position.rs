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

    /// Always false if they aren't in the same sector.
    pub fn is_within(&self, other: &Self, range: f32) -> bool {
        let distance_squared = (self.local_position).distance_squared(other.local_position);
        self.sector == other.sector && distance_squared <= range * range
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
    use crate::types::map_layout::MapLayout;
    use crate::types::sector_size::SectorSize;
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::World;
    use hexx::Hex;

    #[test]
    fn positions_are_converted_between_sectors() {
        let mut world = World::new();
        let map_layout = MapLayout::default();
        let neighbor = Hex::new(1, 0);
        let distance = map_layout.to_global_position(neighbor.into());
        let sectors = [Hex::ZERO, neighbor].map(|x| {
            world
                .spawn(Sector::new(x, x.into(), SectorSize::NORMAL, &map_layout))
                .id()
                .into()
        });
        let missing_sector = world.spawn_empty().id().into();

        world
            .run_system_once(move |query: Query<&Sector>| {
                let [first, second] = sectors;
                let local_position = Vec2::new(0.1, 20.0);
                let position = SectorPosition::new(first, local_position);
                assert_eq!(Some(local_position), position.relative_to(first, &query));
                assert_eq!(
                    Some(local_position - distance),
                    position.relative_to(second, &query)
                );
                assert_eq!(None, position.relative_to(missing_sector, &query));
            })
            .unwrap();
    }
}
