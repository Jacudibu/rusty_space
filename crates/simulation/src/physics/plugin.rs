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
use common::components::{
    InSector, IsDocked, PulledBy, Rotation, Sector, Ship, Station, TuggedBy, Wreck,
};
use common::constants;
use common::session_data::{ShipConfigId, ShipConfigurationManifest};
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
                pull_wrecks_to_stations,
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

/// Wrecks are right behind the ship. They need a moment to get there after they've been attached, and whenever it turns around.
///
/// They follow the ship through gates, where they aren't part of any sector either.
#[allow(clippy::type_complexity)]
fn move_tugged_wrecks(
    mut commands: Commands,
    time: Res<Time>,
    map_layout: Res<MapLayout>,
    configurations: Res<ShipConfigurationManifest>,
    sectors: Query<&Sector>,
    ships: Query<
        (
            &Ship,
            &SectorPosition,
            &Rotation,
            &ShipVelocity,
            Option<&InSector<Ship>>,
        ),
        Without<Wreck>,
    >,
    mut wrecks: Query<(
        Entity,
        &Wreck,
        &TuggedBy,
        &mut SectorPosition,
        Option<&InSector<Wreck>>,
    )>,
) {
    let radius = |id: &ShipConfigId| {
        let configuration = configurations.get_by_id(id);
        configuration.map_or(0.0, |x| x.computed_stats.size.radius())
    };

    for (entity, wreck, tugged_by, mut position, in_sector) in &mut wrecks {
        let Ok((data, ship, rotation, velocity, sector_of_ship)) =
            ships.get(tugged_by.ship().into())
        else {
            continue;
        };
        let Some(current_position) = position.relative_to(ship.sector, &sectors) else {
            continue;
        };

        let distance = radius(&data.config_id()) + radius(&wreck.config_id());
        let target = ship.local_position - rotation.forward() * distance;
        let mut new_position = if sector_of_ship.is_some() {
            let step = velocity.forward * time.delta_secs() + constants::PULL_OF_TRACTOR_BEAM;
            current_position.move_towards(target, step)
        } else {
            // Ships inside gates are way faster than that
            target
        };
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

/// They stop right next to the station. It might be in orbit, so this always depends on where it is right now.
fn pull_wrecks_to_stations(
    stations: Query<&SectorPosition, (With<Station>, Without<Wreck>)>,
    mut wrecks: Query<(&PulledBy, &mut SectorPosition), With<Wreck>>,
) {
    for (pulled_by, mut position) in &mut wrecks {
        if let Ok(station) = stations.get(pulled_by.station.into()) {
            let delta = position.local_position - station.local_position;
            let target = station.local_position
                + delta.clamp_length_max(constants::DISTANCE_TO_RECYCLED_WRECKS);
            let step = constants::PULL_OF_TRACTOR_BEAM;
            position.local_position = position.local_position.move_towards(target, step);
        }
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
