use crate::components::SectorWithAsteroids;
use crate::types::belt_area::BeltArea;
use bevy::ecs::query::QueryData;
use bevy::platform::collections::HashMap;
use bevy::prelude::Component;
use game_data::ItemId;
use std::cmp::Reverse;

/// A sector with this component has a ring of asteroids around its star. They never respawn, and nobody is able to build
/// anything next to their orbit as long as there are any left. Once all of them are mined, this component gets removed.
#[derive(Component, Clone, Debug, PartialEq)]
#[component(immutable)]
pub struct AsteroidBelt {
    area: BeltArea,
    /// Everything that can still be mined, starting with what most of the asteroids consist of.
    ores: Vec<ItemId>,
}

impl AsteroidBelt {
    /// Needs to know what every single one of the asteroids consists of. Returns None if there aren't any.
    pub fn new(
        area: BeltArea,
        ores_of_asteroids: impl IntoIterator<Item = ItemId>,
    ) -> Option<Self> {
        let mut amounts = HashMap::<ItemId, u32>::new();
        for ore in ores_of_asteroids {
            *amounts.entry(ore).or_default() += 1;
        }
        let mut ores: Vec<_> = amounts.into_iter().collect();
        ores.sort_unstable_by_key(|(ore, amount)| (Reverse(*amount), *ore));
        let ores: Vec<_> = ores.into_iter().map(|(ore, _)| ore).collect();
        (!ores.is_empty()).then_some(Self { area, ores })
    }

    pub fn area(&self) -> BeltArea {
        self.area
    }

    pub fn ores(&self) -> &[ItemId] {
        &self.ores
    }
}

/// Everything that can be mined inside of a sector, no matter where its asteroids come from.
#[derive(QueryData)]
pub struct MineableOres {
    field: Option<&'static SectorWithAsteroids>,
    belt: Option<&'static AsteroidBelt>,
}

impl MineableOresItem<'_, '_> {
    /// Starts with the most common one.
    pub fn iter(&self) -> impl Iterator<Item = ItemId> {
        let field = self.field.into_iter().flat_map(|x| x.asteroid_types());
        let belt = self.belt.into_iter().flat_map(|x| x.ores());
        field.chain(belt).copied()
    }
}
