use crate::physics::gate_curves::update_transit_curves;
use crate::physics::orbit_system::orbit_system;
use bevy::prelude::{
    App, FixedPostUpdate, IntoScheduleConfigs, Plugin, Query, Res, Time, With, Without, in_state,
    warn,
};
use common::components::constant_velocity::ConstantVelocity;
use common::components::ship_velocity::ShipVelocity;
use common::components::task_kind::TaskKind;
use common::components::task_queue::TaskQueue;
use common::components::{InSector, IsDocked, Rotation, Sector, Ship};
use common::states::SimulationState;
use common::types::map_layout::MapLayout;
use common::types::persistent_entity_id::ComponentWithPersistentId;
use common::types::sector_position::SectorPosition;

/// Beautifully simplified fake physics.
pub struct PhysicsPlugin;
impl Plugin for PhysicsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            FixedPostUpdate,
            (
                move_ships,
                move_constant_stuff,
                orbit_system,
                update_transit_curves,
            )
                .chain()
                .run_if(in_state(SimulationState::Running)),
        );
    }
}

/// There's nothing beyond the border of a sector (see docs/design/map.md), so that's where ships have to stop.
///
/// Those which are travelling through a gate are allowed to leave, since they aren't inside any sector.
#[allow(clippy::type_complexity)]
fn move_ships(
    time: Res<Time>,
    map_layout: Res<MapLayout>,
    sectors: Query<&Sector>,
    mut ships: Query<
        (
            &Ship,
            &mut SectorPosition,
            &mut Rotation,
            &mut ShipVelocity,
            &TaskQueue,
        ),
        (With<InSector<Ship>>, Without<IsDocked>),
    >,
) {
    ships.par_iter_mut().for_each(
        |(ship, mut position, mut rotation, mut velocity, task_queue)| {
            rotation.rotate(velocity.angular * time.delta_secs());
            position.local_position += rotation.forward() * velocity.forward * time.delta_secs();

            let Ok(sector) = sectors.get(position.sector.into()) else {
                return;
            };
            if !map_layout.is_within_sector(sector.size, position.local_position) {
                if cfg!(debug_assertions) && is_flying_to_target(task_queue) {
                    // Ships might get here if they've been too fast to turn around, but not every time.
                    warn!("{:?} had to be stopped at the border", ship.id());
                }
                position.local_position =
                    map_layout.closest_position_within_sector(sector.size, position.local_position);
                velocity.forward = 0.0;
            }
        },
    );
}

/// All targets are inside of the sector, so there's no reason to leave it.
fn is_flying_to_target(task_queue: &TaskQueue) -> bool {
    task_queue.active_task().is_some_and(|x| {
        matches!(
            x.kind,
            TaskKind::MoveToEntity { .. } | TaskKind::MoveToPosition { .. }
        )
    })
}

fn move_constant_stuff(
    time: Res<Time>,
    mut items: Query<(&mut SectorPosition, &mut Rotation, &ConstantVelocity)>,
) {
    items
        .par_iter_mut()
        .for_each(|(mut position, mut rotation, velocity)| {
            rotation.rotate(velocity.sprite_rotation() * time.delta_secs());
            position.local_position += velocity.velocity() * time.delta_secs();
        });
}
