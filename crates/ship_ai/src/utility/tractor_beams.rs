//! Ships which are tugging a wreck are a lot slower, and let go of it as soon as they aren't on their way to recycle it anymore.
//! The wreck itself is moved by the physics inside the `simulation` crate.

use bevy::prelude::{Commands, Query, With};
use common::components::ship_velocity::ShipVelocity;
use common::components::task_kind::TaskKind;
use common::components::task_queue::TaskQueue;
use common::components::{Engine, InSector, Ship, TuggedBy, Tugging};
use common::constants;
use common::types::sector_position::SectorPosition;

/// Whether the ship is close enough to attach a wreck, or to hand it over.
pub(crate) fn is_in_range(ship: &SectorPosition, target: &SectorPosition) -> bool {
    let distance_squared = (ship.local_position).distance_squared(target.local_position);
    ship.sector == target.sector
        && distance_squared <= constants::ITEM_TRANSFER_RANGE * constants::ITEM_TRANSFER_RANGE
}

/// Limits are set again in every tick, so there's no need to remove this one. Ships might already be limited by their fleet.
pub(crate) fn slow_down_tugging_ships(
    mut ships: Query<(&Engine, &mut ShipVelocity), With<Tugging>>,
) {
    for (engine, mut velocity) in &mut ships {
        let limit = engine.max_speed * constants::SPEED_WHILE_TUGGING;
        velocity.speed_limit = Some(velocity.speed_limit.map_or(limit, |x| x.min(limit)));
    }
}

/// It doesn't matter why the ship has changed its mind, the wreck always stays where it is.
/// That has to wait if they are inside a gate, because they'll only be in a sector once they've left it.
#[allow(clippy::type_complexity)]
pub(crate) fn release_wrecks(
    mut commands: Commands,
    ships: Query<(&Tugging, Option<&TaskQueue>), (With<Ship>, With<InSector<Ship>>)>,
) {
    for (tugging, queue) in &ships {
        let wreck = tugging.wreck();
        let mut tasks = queue.into_iter().flat_map(|x| x.kinds());
        let is_still_needed =
            tasks.any(|x| matches!(x, TaskKind::RecycleWreck { data } if data.wreck == wreck));
        if !is_still_needed {
            commands.entity(wreck.into()).remove::<TuggedBy>();
        }
    }
}
