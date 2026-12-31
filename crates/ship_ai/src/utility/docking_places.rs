use bevy::ecs::system::SystemParam;
use bevy::prelude::{Entity, Query, With};
use common::components::task_kind::TaskKind;
use common::components::{ConstructionSite, Station};
use common::types::entity_wrappers::TypedEntity;
use common::types::ship_tasks::{ExchangeWares, TransferItems};
use economy::ExchangeWareData;

/// Knows whose goods can only be loaded and unloaded by ships which are docked, and where these have to go.
#[derive(SystemParam)]
pub struct DockingPlaces<'w, 's> {
    stations: Query<'w, 's, (), With<Station>>,
    construction_sites: Query<'w, 's, &'static ConstructionSite>,
}

impl DockingPlaces<'_, '_> {
    /// Returns None if it's enough for ships to be close to the target.
    pub fn for_exchange_with(&self, target: TypedEntity) -> Option<TypedEntity> {
        // Not everyone who asks knows what kind of entity it is, so we can't rely on the variant
        let entity = Entity::from(target);
        if self.stations.contains(entity) {
            return Some(target);
        }
        let site = self.construction_sites.get(entity).ok()?;
        site.spaceport().map(TypedEntity::from)
    }

    /// Creates the kind of task that's necessary to exchange something with this target.
    pub fn create_task(&self, target: TypedEntity, data: ExchangeWareData) -> TaskKind {
        match self.for_exchange_with(target) {
            Some(_) => ExchangeWares::new(target, data).into(),
            None => TransferItems::new(target, data).into(),
        }
    }
}
