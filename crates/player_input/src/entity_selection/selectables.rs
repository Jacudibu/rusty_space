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

/// Rich asteroids are a lot larger than usual, and players are able to click on all of it.
/// Something that's smaller than usual, such as an asteroid that's almost empty, is still as easy to hit as everything else.
pub(crate) fn clickable_radius(selectable: &SelectableEntity, transform: &GlobalTransform) -> f32 {
    selectable.radius() * transform.scale().x.max(1.0)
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
            .filter(|(_, transform, selectable)| {
                geometry::overlap_circle_with_circle(
                    cursor,
                    RADIUS_CURSOR,
                    transform.translation(),
                    clickable_radius(selectable, transform),
                )
            })
            .map(|(entity, transform, selectable)| (entity, transform.translation(), selectable))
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
    use game_data::IRON_ASTEROID_ID;
    use rstest::rstest;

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

    #[rstest]
    #[case::huge(5.0, 40.0)]
    #[case::normal(1.0, 8.0)]
    #[case::almost_empty(0.3, 8.0)]
    fn the_entire_asteroid_can_be_clicked(#[case] scale: f32, #[case] radius: f32) {
        let mut world = World::new();
        world.spawn((
            SelectableEntity::Asteroid(IRON_ASTEROID_ID),
            GlobalTransform::from_scale(Vec3::splat(scale)),
            InheritedVisibility::VISIBLE,
        ));

        for (distance, expected) in [(-1.0, 1), (1.0, 0)] {
            let cursor = Vec2::new(0.0, radius + RADIUS_CURSOR + distance);
            let amount = world
                .run_system_once(move |selectables: Selectables| selectables.below(cursor).len());
            assert_eq!(expected, amount.unwrap(), "{distance}");
        }
    }
}
