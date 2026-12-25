use bevy::math::Quat;
use bevy::prelude::{
    DetectChanges, Fixed, Local, Query, Res, Time, Transform, Vec3, ViewVisibility,
};
use common::simulation_time::SimulationTime;
use common::simulation_transform::{SimulationScale, SimulationTransform};

/// Creates a 3D [Transform] which matches the current state of the simulation.
pub fn create_transform(
    transform: &SimulationTransform,
    scale: &SimulationScale,
    z_layer: f32,
) -> Transform {
    Transform {
        translation: transform.translation.extend(z_layer),
        rotation: Quat::from_rotation_z(transform.rotation.as_radians()),
        scale: Vec3::splat(scale.scale),
    }
}

/// The simulation only runs a few times per second, so everything is displayed somewhere in between the last two ticks.
pub fn interpolate_transforms(
    time: Res<Time<Fixed>>,
    simulation_time: Res<SimulationTime>,
    mut all_transforms: Query<(
        &SimulationTransform,
        &SimulationScale,
        &mut Transform,
        &ViewVisibility,
    )>,
    mut update_all_next_frame: Local<bool>,
) {
    // Entities outside the screen only need to be updated once after every tick, so we notice when they become visible.
    let update_all = *update_all_next_frame;
    *update_all_next_frame = simulation_time.is_changed();

    let overstep_fraction = time.overstep_fraction();

    all_transforms.par_iter_mut().for_each(
        |(simulation_transform, simulation_scale, mut transform, visibility)| {
            if update_all || visibility.get() {
                let (translation, rotation) = simulation_transform.interpolate(overstep_fraction);
                transform.translation = translation.extend(transform.translation.z);
                transform.rotation = Quat::from_rotation_z(rotation.as_radians());
                transform.scale = Vec3::splat(simulation_scale.interpolate(overstep_fraction));
            }
        },
    );
}
