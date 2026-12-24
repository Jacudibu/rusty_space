use crate::simulation_transform::{SimulationScale, SimulationTransform};
use crate::states::SimulationState;
use bevy::app::{App, FixedPreUpdate, Plugin};
use bevy::prelude::{DetectChanges, IntoScheduleConfigs, Mut, Query, in_state};

/// Remembers where everything was before the current tick, so it's possible to display something in between.
pub(crate) struct SimulationTransformPlugin;
impl Plugin for SimulationTransformPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            FixedPreUpdate,
            copy_old_transform_values.run_if(in_state(SimulationState::Running)),
        );
    }
}

fn copy_old_transform_values(
    mut transforms: Query<(Mut<SimulationTransform>, Mut<SimulationScale>)>,
) {
    transforms
        .par_iter_mut()
        .for_each(|(mut transform, mut scale)| {
            if transform.is_changed() {
                transform.copy_old_values();
            }

            if scale.is_changed() {
                scale.copy_old_values();
            }
        });
}
