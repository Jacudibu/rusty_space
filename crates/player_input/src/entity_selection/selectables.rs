use bevy::ecs::system::SystemParam;
use bevy::prelude::{Entity, GlobalTransform, InheritedVisibility, Query, Vec2, Vec3};
use common::components::{RADIUS_CURSOR, SelectableEntity};
use common::geometry;

/// Everything the player is able to click on.
#[derive(SystemParam)]
pub(crate) struct Selectables<'w, 's> {
    entities: Query<
        'w,
        's,
        (
            Entity,
            &'static GlobalTransform,
            &'static SelectableEntity,
            &'static InheritedVisibility,
        ),
    >,
}

impl Selectables<'_, '_> {
    pub fn visible(&self) -> impl Iterator<Item = (Entity, &GlobalTransform, &SelectableEntity)> {
        self.entities
            .iter()
            .filter(|(_, _, _, visibility)| visibility.get())
            .map(|(entity, transform, selectable, _)| (entity, transform, selectable))
    }

    /// Returns everything that's below the mouse. Starts with whatever is in front of everything else, and then with the closest one.
    pub fn below(&self, cursor: Vec2) -> Vec<(Entity, &SelectableEntity)> {
        let cursor = cursor.extend(0.0);
        let mut result: Vec<_> = self
            .visible()
            .map(|(entity, transform, selectable)| (entity, transform.translation(), selectable))
            .filter(|(_, position, selectable)| {
                geometry::overlap_circle_with_circle(
                    cursor,
                    RADIUS_CURSOR,
                    *position,
                    selectable.radius(),
                )
            })
            .collect();
        result.sort_by(|(_, a, _), (_, b, _)| {
            let distance = |x: &Vec3| x.truncate().distance_squared(cursor.truncate());
            b.z.total_cmp(&a.z)
                .then_with(|| distance(a).total_cmp(&distance(b)))
        });
        result
            .into_iter()
            .map(|(entity, _, selectable)| (entity, selectable))
            .collect()
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::World;

    #[test]
    fn whatever_is_in_front_comes_first() {
        let mut world = World::new();
        let mut spawn = |x: f32, z: f32, visibility: InheritedVisibility| {
            let transform = GlobalTransform::from_xyz(x, 0.0, z);
            let selectable = SelectableEntity::Station;
            world.spawn((selectable, transform, visibility)).id()
        };
        let far_away = spawn(-5.0, 0.0, InheritedVisibility::VISIBLE);
        let close = spawn(1.0, 0.0, InheritedVisibility::VISIBLE);
        let in_front = spawn(10.0, 1.0, InheritedVisibility::VISIBLE);
        spawn(0.0, 2.0, InheritedVisibility::HIDDEN);
        spawn(100.0, 2.0, InheritedVisibility::VISIBLE);

        let result = world.run_system_once(|selectables: Selectables| {
            let below = selectables.below(Vec2::ZERO).into_iter();
            below.map(|(entity, _)| entity).collect::<Vec<_>>()
        });
        assert_eq!(vec![in_front, close, far_away], result.unwrap());
    }
}
