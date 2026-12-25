use crate::physics::gate_curves::update_transit_curves;
use crate::physics::orbit_system::orbit_system;
use bevy::prelude::{
    App, FixedPostUpdate, IntoScheduleConfigs, Plugin, Query, Res, Time, With, Without, in_state,
};
use common::components::constant_velocity::ConstantVelocity;
use common::components::ship_velocity::ShipVelocity;
use common::components::{InSector, IsDocked, Rotation, Ship};
use common::states::SimulationState;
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

#[allow(clippy::type_complexity)]
fn move_ships(
    time: Res<Time>,
    mut ships: Query<
        (&mut SectorPosition, &mut Rotation, &ShipVelocity),
        (With<InSector<Ship>>, Without<IsDocked>),
    >,
) {
    ships
        .par_iter_mut()
        .for_each(|(mut position, mut rotation, velocity)| {
            rotation.rotate(velocity.angular * time.delta_secs());
            position.local_position += rotation.forward() * velocity.forward * time.delta_secs();
        });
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
