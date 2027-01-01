use crate::physics::gate_curves::update_transit_curves;
use crate::physics::orbit_system::orbit_system;
use bevy::prelude::{
    App, Commands, Entity, FixedPostUpdate, IntoScheduleConfigs, Plugin, Query, Res, Time, With,
    Without, in_state, warn,
};
use common::components::constant_velocity::ConstantVelocity;
use common::components::ship_velocity::ShipVelocity;
use common::components::task_kind::TaskKind;
use common::components::task_queue::TaskQueue;
use common::components::{InSector, IsDocked, Rotation, Sector, Ship, TuggedBy, Wreck};
use common::constants;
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
                move_tugged_wrecks,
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

/// Wrecks trail behind the ship as if there was a rope between them. Those which are further away are pulled closer bit by bit.
///
/// They follow the ship through gates, where they aren't part of any sector either.
#[allow(clippy::type_complexity)]
fn move_tugged_wrecks(
    mut commands: Commands,
    map_layout: Res<MapLayout>,
    sectors: Query<&Sector>,
    ships: Query<(&SectorPosition, Option<&InSector<Ship>>), (With<Ship>, Without<Wreck>)>,
    mut wrecks: Query<
        (
            Entity,
            &TuggedBy,
            &mut SectorPosition,
            Option<&InSector<Wreck>>,
        ),
        With<Wreck>,
    >,
) {
    for (entity, tugged_by, mut position, in_sector) in &mut wrecks {
        let Ok((ship, sector_of_ship)) = ships.get(tugged_by.ship().into()) else {
            continue;
        };
        let Some(current_position) = position.relative_to(ship.sector, &sectors) else {
            continue;
        };

        let offset = current_position - ship.local_position;
        let distance = offset.length();
        let mut new_position = current_position;
        if distance > constants::DISTANCE_TO_TUGGED_WRECK {
            // Ships inside gates are way faster than that
            let new_distance = (distance.min(constants::DISTANCE_TO_TUGGED_WRECK * 2.0)
                - constants::PULL_OF_TRACTOR_BEAM)
                .max(constants::DISTANCE_TO_TUGGED_WRECK);
            new_position = ship.local_position + offset * (new_distance / distance);
        }
        if sector_of_ship.is_some()
            && let Ok(sector) = sectors.get(ship.sector.into())
            && !map_layout.is_within_sector(sector.size, new_position)
        {
            new_position = map_layout.closest_position_within_sector(sector.size, new_position);
        }
        *position = SectorPosition::new(ship.sector, new_position);

        let sector = sector_of_ship.map(|x| x.sector());
        if sector == in_sector.map(|x| x.sector()) {
            continue;
        }
        let mut wreck = commands.entity(entity);
        match sector {
            Some(sector) => wreck.insert(InSector::<Wreck>::new(sector)),
            None => wreck.remove::<InSector<Wreck>>(),
        };
    }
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
