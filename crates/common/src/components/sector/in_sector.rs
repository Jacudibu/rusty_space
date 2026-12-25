use crate::components::celestials::Celestial;
use crate::components::{Asteroid, ConstructionSite, Gate, Ship, Station};
use crate::types::entity_wrappers::{SectorEntity, TypedEntityWrapper};
use bevy::ecs::entity::EntityHashSet;
use bevy::ecs::query::QueryData;
use bevy::prelude::{AnyOf, Component, Entity};
use std::marker::PhantomData;

/// Every entity inside a sector has this component, and `T` is the component that tells what kind of entity it is.
/// Things move to a different sector by replacing it, and leave it by either removing it or being despawned.
///
/// This is a [Bevy relationship](bevy::ecs::relationship), so [SectorContents] always knows about all of them.
///
/// See [AnyInSector] for systems which don't care about what kind of thing they are dealing with.
#[derive(Component)]
#[component(immutable)]
#[relationship(relationship_target = SectorContents<T>)]
pub struct InSector<T: Component> {
    #[relationship]
    sector: Entity,
    kind: PhantomData<T>,
}

impl<T: Component> InSector<T> {
    #[inline]
    pub fn new(sector: SectorEntity) -> Self {
        Self {
            sector: sector.into(),
            kind: PhantomData,
        }
    }

    #[inline]
    pub fn sector(&self) -> SectorEntity {
        self.sector.into()
    }
}

/// Everything of one kind that's inside a sector. This is kept up to date by Bevy, and doesn't exist if there's nothing.
///
/// There's one of these for every kind of entity, so nobody has to go through thousands of ships in order to find a gate.
#[derive(Component)]
#[relationship_target(relationship = InSector<T>)]
pub struct SectorContents<T: Component> {
    #[relationship]
    entities: EntityHashSet,
    kind: PhantomData<T>,
}

impl<T: Component> SectorContents<T> {
    /// The order is different on every machine.
    /// Sort by something that's part of the save file whenever it makes a difference!
    pub fn iter(&self) -> impl Iterator<Item = TypedEntityWrapper<T>> {
        self.entities.iter().map(|x| (*x).into())
    }

    pub fn contains(&self, entity: TypedEntityWrapper<T>) -> bool {
        self.entities.contains(&Entity::from(entity))
    }
}

/// Finds out in which sector something is, no matter what it is.
#[derive(QueryData)]
pub struct AnyInSector {
    #[allow(clippy::type_complexity)]
    in_sector: AnyOf<(
        &'static InSector<Asteroid>,
        &'static InSector<Celestial>,
        &'static InSector<ConstructionSite>,
        &'static InSector<Gate>,
        &'static InSector<Ship>,
        &'static InSector<Station>,
    )>,
}

impl AnyInSectorItem<'_, '_> {
    pub fn sector(&self) -> SectorEntity {
        let (asteroid, celestial, construction_site, gate, ship, station) = self.in_sector;
        None.or(asteroid.map(InSector::sector))
            .or(celestial.map(InSector::sector))
            .or(construction_site.map(InSector::sector))
            .or(gate.map(InSector::sector))
            .or(ship.map(InSector::sector))
            .or(station.map(InSector::sector))
            .expect("The query only returns entities with at least one of these")
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::{Query, World};

    /// Which ships are inside the sector, and whether all of them agree that they are.
    fn ships_in(world: &World, sector: Entity) -> EntityHashSet {
        let Some(contents) = world.get::<SectorContents<Ship>>(sector) else {
            return EntityHashSet::new();
        };
        let result: EntityHashSet = contents.iter().map(Entity::from).collect();
        for ship in &result {
            assert!(contents.contains(ship.into()));
            assert_eq!(sector, world.get::<InSector<Ship>>(*ship).unwrap().sector());
        }
        result
    }

    fn enter(world: &mut World, ship: Entity, sector: Entity) {
        world
            .entity_mut(ship)
            .insert(InSector::<Ship>::new(sector.into()));
    }

    #[test]
    fn sectors_always_know_who_is_inside() {
        let mut world = World::new();
        let [left, right, ship, other_ship] = std::array::from_fn(|_| world.spawn_empty().id());
        assert!(ships_in(&world, left).is_empty());

        enter(&mut world, ship, left);
        enter(&mut world, other_ship, left);
        assert_eq!(
            EntityHashSet::from([ship, other_ship]),
            ships_in(&world, left)
        );

        enter(&mut world, ship, right);
        assert_eq!(EntityHashSet::from([other_ship]), ships_in(&world, left));
        assert_eq!(EntityHashSet::from([ship]), ships_in(&world, right));

        world.entity_mut(other_ship).remove::<InSector<Ship>>();
        assert!(ships_in(&world, left).is_empty());

        world.entity_mut(ship).despawn();
        assert!(ships_in(&world, right).is_empty());
    }

    #[test]
    fn different_kinds_of_things_do_not_get_mixed_up() {
        let mut world = World::new();
        let [sector, ship, gate] = std::array::from_fn(|_| world.spawn_empty().id());
        enter(&mut world, ship, sector);
        world
            .entity_mut(gate)
            .insert(InSector::<Gate>::new(sector.into()));

        assert_eq!(EntityHashSet::from([ship]), ships_in(&world, sector));
        let gates = world.get::<SectorContents<Gate>>(sector).unwrap();
        assert_eq!(
            vec![gate],
            gates.iter().map(Entity::from).collect::<Vec<_>>()
        );
    }

    #[test]
    fn any_in_sector_finds_everything() {
        fn spawn<T: Component>(world: &mut World, sector: Entity) -> Entity {
            world.spawn(InSector::<T>::new(sector.into())).id()
        }

        let mut world = World::new();
        let sector = world.spawn_empty().id();
        let expected = EntityHashSet::from([
            spawn::<Asteroid>(&mut world, sector),
            spawn::<Celestial>(&mut world, sector),
            spawn::<ConstructionSite>(&mut world, sector),
            spawn::<Gate>(&mut world, sector),
            spawn::<Ship>(&mut world, sector),
            spawn::<Station>(&mut world, sector),
        ]);

        let found = world
            .run_system_once(move |query: Query<(Entity, AnyInSector)>| {
                query
                    .iter()
                    .filter(|(_, x)| x.sector() == sector)
                    .map(|(entity, _)| entity)
                    .collect::<EntityHashSet>()
            })
            .unwrap();
        assert_eq!(expected, found);
    }
}
