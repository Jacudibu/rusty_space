use crate::types::entity_wrappers::TypedEntity;
use crate::types::sector_position::SectorPosition;
use bevy::prelude::Message;
use game_data::{GunKind, ShipSize};

/// A gun has hit its target. All of its damage has already been done, so this is only for the looks.
///
/// The target might be gone by the time anyone reads this.
#[derive(Message, Clone, Debug)]
pub struct ShotWasFiredEvent {
    /// Either a ship or a station.
    pub shooter: TypedEntity,
    /// The index of the slot this gun is in. Turrets of stations just count up.
    pub slot: usize,
    pub kind: GunKind,
    pub size: ShipSize,
    /// How strong the gun is, no matter how much of that has reached the hull.
    pub damage: u32,
    /// The center of the target.
    pub hit_at: SectorPosition,
}
