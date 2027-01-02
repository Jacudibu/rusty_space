use crate::MapOverview;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Entity, GlobalTransform, InheritedVisibility, Query, Res, Vec2, Vec3};
use common::components::{RADIUS_CURSOR, SelectableEntity};
use common::geometry;
use common::session_data::ShipConfigurationManifest;
use game_data::ShipSize;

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
    pub clickable_radius: ClickableRadius<'w>,
    overview: Option<Res<'w, MapOverview>>,
}

/// Large ships and rich asteroids are a lot larger than usual, and players are able to click on all of them.
/// Something that's smaller than usual, such as an asteroid that's almost empty, is still as easy to hit as everything else.
#[derive(SystemParam)]
pub(crate) struct ClickableRadius<'w> {
    ship_configurations: Option<Res<'w, ShipConfigurationManifest>>,
}

impl ClickableRadius<'_> {
    pub fn of(&self, selectable: &SelectableEntity, transform: &GlobalTransform) -> f32 {
        self.without_scale(selectable) * transform.scale().x.max(1.0)
    }

    fn without_scale(&self, selectable: &SelectableEntity) -> f32 {
        let configurations = self.ship_configurations.as_ref();
        let size = match selectable {
            SelectableEntity::Ship(id) => configurations.and_then(|x| x.get_by_id(id)),
            _ => None,
        };
        match size.map(|x| x.computed_stats.size) {
            Some(ShipSize::M) => 12.0,
            Some(ShipSize::L) => 20.0,
            Some(ShipSize::XL) => 32.0,
            Some(ShipSize::S) | None => selectable.radius(),
        }
    }
}

impl Selectables<'_, '_> {
    pub fn visible(&self) -> impl Iterator<Item = (Entity, &GlobalTransform, &SelectableEntity)> {
        self.entities
            .iter()
            .filter(|(_, _, _, visibility)| visibility.get())
            .map(|(entity, transform, selectable, _)| (entity, transform, selectable))
    }

    /// Returns everything that's below the mouse. Starts with whatever is in front of everything else, and then with the closest one.
    /// Every ship has its own layer, but they all start with the same whole number. Their clickable circles are larger than they
    /// look, so the closest one still comes first.
    /// That's nothing at all in the overview, since nobody would know what they are clicking on.
    pub fn below(&self, cursor: Vec2) -> Vec<(Entity, &SelectableEntity)> {
        if self.overview.as_ref().is_some_and(|x| x.hides_details()) {
            return Vec::new();
        }
        let cursor = cursor.extend(0.0);
        let mut result: Vec<_> = self
            .visible()
            .filter(|(_, transform, selectable)| {
                geometry::overlap_circle_with_circle(
                    cursor,
                    RADIUS_CURSOR,
                    transform.translation(),
                    self.clickable_radius.of(selectable, transform),
                )
            })
            .map(|(entity, transform, selectable)| (entity, transform.translation(), selectable))
            .collect();
        result.sort_by(|(_, a, _), (_, b, _)| {
            let distance = |x: &Vec3| x.truncate().distance_squared(cursor.truncate());
            (b.z.floor().total_cmp(&a.z.floor()))
                .then_with(|| distance(a).total_cmp(&distance(b)))
                .then_with(|| b.z.total_cmp(&a.z))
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
    use bevy::prelude::{Mut, World};
    use common::session_data::ship_configs::{ShipDesign, ShipTemplateChange};
    use common::types::persistent_entity_id::{NextPersistentIds, PersistentFactionId};
    use common::types::ship_role::ShipRole;
    use game_data::{GameData, IRON_ASTEROID_ID, ShipHullId, ShipHullManifest};
    use rstest::rstest;
    use std::path::Path;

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

    #[test]
    fn the_closest_ship_comes_first_no_matter_which_one_is_in_front() {
        let mut world = World::new();
        let mut spawn = |x: f32, z: f32| {
            let transform = GlobalTransform::from_xyz(x, 0.0, z);
            let visibility = InheritedVisibility::VISIBLE;
            world
                .spawn((SelectableEntity::Station, transform, visibility))
                .id()
        };
        let in_front = spawn(5.0, 10.75);
        let behind = spawn(1.0, 10.25);
        let same_place_but_in_front = spawn(1.0, 10.5);

        let result = world.run_system_once(|selectables: Selectables| {
            let below = selectables.below(Vec2::ZERO).into_iter();
            below.map(|(entity, _)| entity).collect::<Vec<_>>()
        });
        assert_eq!(
            vec![same_place_but_in_front, behind, in_front],
            result.unwrap()
        );
    }

    #[rstest]
    #[case::close(1.0, 1)]
    #[case::still_visible(5.0, 1)]
    #[case::only_the_overview(10.0, 0)]
    fn nobody_clicks_on_something_invisible(#[case] pixel_size: f32, #[case] expected: usize) {
        let mut world = World::new();
        world.insert_resource(MapOverview::new(pixel_size));
        world.spawn((
            SelectableEntity::Station,
            GlobalTransform::IDENTITY,
            InheritedVisibility::VISIBLE,
        ));
        let amount =
            world.run_system_once(|selectables: Selectables| selectables.below(Vec2::ZERO).len());
        assert_eq!(expected, amount.unwrap());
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
    #[rstest]
    #[case::small("miner", 8.0)]
    #[case::large("destroyer", 20.0)]
    fn the_entire_ship_can_be_clicked(#[case] hull: &str, #[case] radius: f32) {
        let mut world = World::new();
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/data");
        GameData::load(&data, &mut world).unwrap();
        let design = ShipDesign {
            name: "Ship".to_string(),
            hull: ShipHullId::from_name(&format!("ship_hull_{hull}")),
            modules: Vec::new(),
            ammunition: 0,
            icon: Default::default(),
            role: ShipRole::Trade.into(),
        };
        let mut next_ids = NextPersistentIds::default();
        let id = world.resource_scope(|world, hulls: Mut<ShipHullManifest>| {
            let mut templates = ShipConfigurationManifest::default();
            let id = ShipTemplateChange::Create(design).apply(
                PersistentFactionId::next(),
                &mut templates,
                &hulls,
                world.resource(),
                &mut next_ids,
            );
            world.insert_resource(templates);
            id.unwrap().unwrap()
        });

        let radius_of_ship = world.run_system_once(move |clickable_radius: ClickableRadius| {
            clickable_radius.of(&SelectableEntity::Ship(id), &GlobalTransform::IDENTITY)
        });
        assert_eq!(radius, radius_of_ship.unwrap());
    }
}
