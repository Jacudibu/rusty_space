//! Everything inside the simulation is somewhere within a sector, and only moves a few times per second.
//! In order to display that as smooth movement, we need to know where it has been before and after the last tick.

use bevy::ecs::query::QueryData;
use bevy::math::{Quat, Rot2, Vec2};
use bevy::prelude::{
    Component, DetectChanges, Fixed, FloatExt, Local, Query, Ref, Res, Time, Transform,
    ViewVisibility,
};
use common::components::{Rotation, Sector, SimulationScale};
use common::simulation_time::SimulationTime;
use common::types::sector_position::SectorPosition;

/// Where something was before and after the last tick, in global space.
///
/// This is only used to interpolate the [Transform] in between them, and always updated after a tick is over.
/// The simulation itself doesn't know about it, and works with [SectorPosition]s instead.
#[derive(Component)]
pub struct SimulationTransform {
    before: GlobalPlacement,
    after: GlobalPlacement,
}

#[derive(Copy, Clone, PartialEq)]
struct GlobalPlacement {
    translation: Vec2,
    rotation: Rot2,
    scale: f32,
}

impl SimulationTransform {
    fn is_moving(&self) -> bool {
        self.before != self.after
    }

    fn advance(&mut self, placement: GlobalPlacement) {
        self.before = self.after;
        self.after = placement;
    }

    /// Where this was before and after the last tick.
    pub fn before_and_after(&self) -> [Vec2; 2] {
        [self.before.translation, self.after.translation]
    }

    /// 0.0 is where this was before the last tick, 1.0 is where it is right now.
    fn interpolate(&self, overstep_fraction: f32) -> GlobalPlacement {
        let Self { before, after } = self;
        GlobalPlacement {
            translation: before
                .translation
                .lerp(after.translation, overstep_fraction),
            rotation: before.rotation.nlerp(after.rotation, overstep_fraction),
            scale: before.scale.lerp(after.scale, overstep_fraction),
        }
    }
}

impl GlobalPlacement {
    /// The z layer never changes. Neither do the ones of its children, so the icons of ships that shrink while docking stay in
    /// between their hull and the next ship.
    fn apply_to(&self, transform: &mut Transform) {
        transform.translation = self.translation.extend(transform.translation.z);
        transform.rotation = Quat::from_rotation_z(self.rotation.as_radians());
        transform.scale = Vec2::splat(self.scale).extend(1.0);
    }
}

/// Everything the simulation knows about where something is and how that looks like.
#[derive(QueryData)]
pub struct SimulatedPlacement {
    position: Ref<'static, SectorPosition>,
    rotation: Option<Ref<'static, Rotation>>,
    scale: Ref<'static, SimulationScale>,
}

impl SimulatedPlacementItem<'_, '_> {
    /// Creates everything that's required to display something at its current position.
    pub fn create_transforms(
        &self,
        sectors: &Query<&Sector>,
        z_layer: f32,
    ) -> Option<(SimulationTransform, Transform)> {
        let placement = self.to_global(sectors)?;
        let mut transform = Transform::from_xyz(0.0, 0.0, z_layer);
        placement.apply_to(&mut transform);

        let simulation_transform = SimulationTransform {
            before: placement,
            after: placement,
        };
        Some((simulation_transform, transform))
    }

    fn to_global(&self, sectors: &Query<&Sector>) -> Option<GlobalPlacement> {
        let sector = sectors.get(self.position.sector.into()).ok()?;
        Some(GlobalPlacement {
            translation: sector.world_pos + self.position.local_position,
            rotation: self
                .rotation
                .as_ref()
                .map_or(Rot2::IDENTITY, |x| Rot2::from(**x)),
            scale: self.scale.scale,
        })
    }

    fn is_changed(&self) -> bool {
        self.position.is_changed()
            || self.rotation.as_ref().is_some_and(|x| x.is_changed())
            || self.scale.is_changed()
    }
}

/// Needs to run exactly once after every tick.
pub fn update_simulation_transforms(
    mut entities: Query<(SimulatedPlacement, &mut SimulationTransform)>,
    sectors: Query<&Sector>,
) {
    entities
        .par_iter_mut()
        .for_each(|(simulated, mut transform)| {
            // Things which have just stopped still need to be updated once, they'd move back and forth otherwise.
            if (simulated.is_changed() || transform.is_moving())
                && let Some(placement) = simulated.to_global(&sectors)
            {
                transform.advance(placement);
            }
        });
}

/// The simulation only runs a few times per second, so everything is displayed somewhere in between the last two ticks.
pub fn interpolate_transforms(
    time: Res<Time<Fixed>>,
    simulation_time: Res<SimulationTime>,
    mut all_transforms: Query<(
        &SimulationTransform,
        &mut Transform,
        Option<&ViewVisibility>,
    )>,
    mut update_all_next_frame: Local<bool>,
) {
    // Entities outside the screen only need to be updated once after every tick, so we notice when they become visible.
    let update_all = *update_all_next_frame;
    *update_all_next_frame = simulation_time.is_changed();

    let overstep_fraction = time.overstep_fraction();

    all_transforms
        .par_iter_mut()
        .for_each(|(simulation_transform, mut transform, visibility)| {
            // Colonies don't have any visibility on their own, but something might be drawn around them.
            if update_all || visibility.is_none_or(|x| x.get()) {
                simulation_transform
                    .interpolate(overstep_fraction)
                    .apply_to(&mut transform);
            }
        });
}
