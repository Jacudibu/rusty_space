use bevy::ecs::entity::EntityHashMap;
use bevy::ecs::system::SystemParam;
use bevy::math::Vec2;
use bevy::prelude::{Entity, Query, With};
use common::components::{Health, Owner, Station};
use common::session_data::Wars;
use common::types::entity_wrappers::{SectorEntity, StationEntity};
use common::types::persistent_entity_id::{PersistentFactionId, PersistentStationId};
use common::types::sector_position::SectorPosition;

/// Every station and colony that can be attacked.
#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
pub(crate) struct EnemyStations<'w, 's> {
    stations: Query<
        'w,
        's,
        (
            Entity,
            &'static Station,
            &'static Owner,
            &'static SectorPosition,
        ),
        With<Health>,
    >,
}

struct EnemyStation {
    entity: StationEntity,
    id: PersistentStationId,
    owner: PersistentFactionId,
    position: Vec2,
}

/// Only valid for a single tick, because all of them are moving.
pub(crate) struct StationsBySector(EntityHashMap<Vec<EnemyStation>>);

impl EnemyStations<'_, '_> {
    pub fn collect(&self) -> StationsBySector {
        let mut result = EntityHashMap::<Vec<EnemyStation>>::default();
        for (entity, station, owner, position) in &self.stations {
            let sector = result.entry(position.sector.into()).or_default();
            sector.push(EnemyStation {
                entity: entity.into(),
                id: station.id,
                owner: owner.faction_id,
                position: position.local_position,
            });
        }
        StationsBySector(result)
    }

    pub fn owners(&self) -> impl Iterator<Item = (PersistentFactionId, SectorEntity)> {
        let stations = self.stations.iter();
        stations.map(|(_, _, owner, position)| (owner.faction_id, position.sector))
    }
}

impl StationsBySector {
    /// Returns None if there's no enemy station within the same sector.
    pub fn closest(
        &self,
        faction: PersistentFactionId,
        position: &SectorPosition,
        wars: &Wars,
    ) -> Option<StationEntity> {
        let stations = self.0.get(&Entity::from(position.sector)).into_iter();
        let enemies = stations
            .flatten()
            .filter(|x| wars.are_enemies(faction, x.owner));
        let distance = |x: &EnemyStation| x.position.distance_squared(position.local_position);
        let closest = enemies.min_by(|a, b| {
            let order = distance(a).total_cmp(&distance(b));
            order.then_with(|| a.id.cmp(&b.id))
        });
        closest.map(|x| x.entity)
    }
}
