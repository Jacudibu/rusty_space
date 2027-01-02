use crate::types::entity_wrappers::{
    AsteroidEntity, CargoCrateEntity, CelestialEntity, ConstructionSiteEntity, EvilGateEntity,
    FactionEntity, GateEntity, GeneratorEntity, PlayerEntity, SectorEntity, ShipEntity,
    StationEntity, TypedEntity, WreckEntity,
};
use crate::types::persistent_entity_id::{
    PersistentAsteroidId, PersistentCargoCrateId, PersistentCelestialId,
    PersistentConstructionSiteId, PersistentEntityId, PersistentEvilGateId, PersistentFactionId,
    PersistentGateId, PersistentPlayerId, PersistentShipId, PersistentStationId, PersistentWreckId,
};
use bevy::ecs::system::SystemParam;
use bevy::platform::collections::HashMap;
use bevy::prelude::{Res, Resource};
use hexx::Hex;
use std::hash::Hash;

#[derive(SystemParam)]
pub struct AllEntityIdMaps<'w> {
    pub asteroids: Res<'w, AsteroidIdMap>,
    pub cargo_crates: Res<'w, CargoCrateIdMap>,
    pub wrecks: Res<'w, WreckIdMap>,
    pub gates: Res<'w, GateIdMap>,
    pub generators: Res<'w, GeneratorIdMap>,
    pub celestials: Res<'w, CelestialIdMap>,
    pub sectors: Res<'w, SectorIdMap>,
    pub ships: Res<'w, ShipIdMap>,
    pub stations: Res<'w, StationIdMap>,
    pub construction_sites: Res<'w, ConstructionSiteIdMap>,
}

impl AllEntityIdMaps<'_> {
    /// Returns None if the entity has already been destroyed.
    pub fn get_id(&self, entity: &TypedEntity) -> Option<PersistentEntityId> {
        match entity {
            TypedEntity::Asteroid(asteroid) => self.asteroids.get_id(asteroid).map(Into::into),
            TypedEntity::Wreck(wreck) => self.wrecks.get_id(wreck).map(Into::into),
            TypedEntity::CargoCrate(cargo_crate) => {
                self.cargo_crates.get_id(cargo_crate).map(Into::into)
            }
            TypedEntity::ConstructionSite(site) => {
                self.construction_sites.get_id(site).map(Into::into)
            }
            TypedEntity::Gate(gate) => self.gates.get_id(gate).map(Into::into),
            TypedEntity::Generator(generator) => self
                .generators
                .get_id(generator)
                .copied()
                .map(PersistentEntityId::Generator),
            TypedEntity::Celestial(celestial) => self.celestials.get_id(celestial).map(Into::into),
            TypedEntity::Sector(sector) => self.sectors.get_id(sector).map(Into::into),
            TypedEntity::Ship(ship) => self.ships.get_id(ship).map(Into::into),
            TypedEntity::Station(station) => self.stations.get_id(station).map(Into::into),
            TypedEntity::AnyWithInventory(entity) => {
                let ship = self.ships.get_id(&entity.into()).map(Into::into);
                let station = || self.stations.get_id(&entity.into()).map(Into::into);
                let site = || {
                    self.construction_sites
                        .get_id(&entity.into())
                        .map(Into::into)
                };
                let generator = || {
                    self.generators
                        .get_id(&entity.into())
                        .copied()
                        .map(PersistentEntityId::Generator)
                };
                let gate = || self.gates.get_id(&entity.into()).map(Into::into);
                let cargo_crate = || self.cargo_crates.get_id(&entity.into()).map(Into::into);
                let wreck = || self.wrecks.get_id(&entity.into()).map(Into::into);
                ship.or_else(station)
                    .or_else(site)
                    .or_else(generator)
                    .or_else(gate)
                    .or_else(cargo_crate)
                    .or_else(wreck)
            }
        }
    }

    /// The opposite of [Self::get_id]. Returns None if there's no such entity.
    pub fn get_entity(&self, id: &PersistentEntityId) -> Option<TypedEntity> {
        match id {
            PersistentEntityId::Asteroid(id) => self.asteroids.get_entity(id).map(|x| (*x).into()),
            PersistentEntityId::Wreck(id) => self.wrecks.get_entity(id).map(|x| (*x).into()),
            PersistentEntityId::CargoCrate(id) => {
                self.cargo_crates.get_entity(id).map(|x| (*x).into())
            }
            PersistentEntityId::Celestial(id) => {
                self.celestials.get_entity(id).map(|x| (*x).into())
            }
            PersistentEntityId::ConstructionSite(id) => {
                self.construction_sites.get_entity(id).map(|x| (*x).into())
            }
            PersistentEntityId::Gate(id) => self.gates.get_entity(id).map(|x| (*x).into()),
            PersistentEntityId::Generator(id) => {
                self.generators.get_entity(id).map(|x| (*x).into())
            }
            PersistentEntityId::Sector(id) => {
                self.sectors.get_entity(id).map(|x| TypedEntity::Sector(*x))
            }
            PersistentEntityId::Ship(id) => self.ships.get_entity(id).map(|x| (*x).into()),
            PersistentEntityId::Station(id) => self.stations.get_entity(id).map(|x| (*x).into()),
            // These don't exist within the simulated space
            PersistentEntityId::Player(_) | PersistentEntityId::Faction(_) => None,
        }
    }
}

/// Maps [PersistentAsteroidId]s with the [AsteroidEntity]s they are representing.
pub type AsteroidIdMap = EntityIdMap<PersistentAsteroidId, AsteroidEntity>;

/// Maps [PersistentWreckId]s with the [WreckEntity]s they are representing.
pub type WreckIdMap = EntityIdMap<PersistentWreckId, WreckEntity>;

/// Maps [PersistentCargoCrateId]s with the [CargoCrateEntity]s they are representing.
pub type CargoCrateIdMap = EntityIdMap<PersistentCargoCrateId, CargoCrateEntity>;

/// Maps [PersistentEvilGateId]s with the [EvilGateEntity]s they are representing.
pub type EvilGateIdMap = EntityIdMap<PersistentEvilGateId, EvilGateEntity>;

/// Maps [PersistentGateId]s with the [GateEntity]s they are representing.
pub type GateIdMap = EntityIdMap<PersistentGateId, GateEntity>;

/// Maps the coordinates of sectors with the [GeneratorEntity]s inside of them.
pub type GeneratorIdMap = EntityIdMap<Hex, GeneratorEntity>;

/// Maps [PersistentCelestialId]s with the [CelestialEntity]s they are representing.
pub type CelestialIdMap = EntityIdMap<PersistentCelestialId, CelestialEntity>;

/// Maps [PersistentShipId]s with the [ShipEntity]s they are representing.
pub type ShipIdMap = EntityIdMap<PersistentShipId, ShipEntity>;

/// Maps [Hex]s with the [SectorEntity]s they are representing.
pub type SectorIdMap = EntityIdMap<Hex, SectorEntity>;

/// Maps [PersistentStationId]s with the [StationEntity]s they are representing.
pub type StationIdMap = EntityIdMap<PersistentStationId, StationEntity>;

/// Maps [PersistentConstructionSiteId]s with the [ConstructionSiteEntity]s they are representing.
pub type ConstructionSiteIdMap = EntityIdMap<PersistentConstructionSiteId, ConstructionSiteEntity>;

/// Maps [PersistentFactionId]s with the [FactionEntity]s they are representing.
pub type FactionIdMap = EntityIdMap<PersistentFactionId, FactionEntity>;

/// Maps [PersistentPlayerId]s with the [PlayerEntity]s they are representing.
pub type PlayerIdMap = EntityIdMap<PersistentPlayerId, PlayerEntity>;

/// A simple Bidirectional Map.
///
/// If we ever need to do anything more complex than numeric id values, use the bimap crate.
#[derive(Resource)]
pub struct EntityIdMap<TId, TEntity>
where
    TId: Eq + Hash + Copy,
    TEntity: Eq + Hash + Copy,
{
    id_to_entity: HashMap<TId, TEntity>,
    entity_to_id: HashMap<TEntity, TId>,
}

impl<TId, TEntity> Default for EntityIdMap<TId, TEntity>
where
    TId: Eq + Hash + Copy,
    TEntity: Eq + Hash + Copy,
{
    fn default() -> Self {
        Self::new()
    }
}

impl<TId, TEntity> EntityIdMap<TId, TEntity>
where
    TId: Eq + Hash + Copy,
    TEntity: Eq + Hash + Copy,
{
    #[inline]
    pub fn new() -> Self {
        Self {
            id_to_entity: HashMap::new(),
            entity_to_id: HashMap::new(),
        }
    }

    /// Read-Only access to the underlying id_to_entity HashMap.
    #[inline]
    pub fn entity_to_id(&self) -> &HashMap<TEntity, TId> {
        &self.entity_to_id
    }

    /// Read-Only access to the underlying entity_to_id HashMap.
    #[inline]
    pub fn id_to_entity(&self) -> &HashMap<TId, TEntity> {
        &self.id_to_entity
    }

    #[inline]
    pub fn insert(&mut self, id: TId, entity: TEntity) {
        self.id_to_entity.insert(id, entity);
        self.entity_to_id.insert(entity, id);
    }

    #[inline]
    #[allow(dead_code)]
    pub fn remove_by_id(&mut self, id: &TId) {
        if let Some(entity) = self.id_to_entity.remove(id) {
            self.entity_to_id.remove(&entity);
        }
    }

    #[inline]
    pub fn remove_by_entity(&mut self, entity: &TEntity) {
        if let Some(id) = self.entity_to_id.remove(entity) {
            self.id_to_entity.remove(&id);
        }
    }

    #[inline]
    pub fn get_entity(&self, id: &TId) -> Option<&TEntity> {
        self.id_to_entity.get(id)
    }

    #[inline]
    pub fn get_id(&self, entity: &TEntity) -> Option<&TId> {
        self.entity_to_id.get(entity)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::prelude::Entity;

    #[test]
    fn inserting_and_getting_data() {
        let id1 = PersistentGateId::next();
        let id2 = PersistentGateId::next();

        let entity1 = GateEntity::from(Entity::from_raw_u32(1).unwrap());
        let entity2 = GateEntity::from(Entity::from_raw_u32(2).unwrap());

        let mut map = GateIdMap::new();
        map.insert(id1, entity1);
        map.insert(id2, entity2);

        assert_eq!(&id1, map.get_id(&entity1).unwrap());
        assert_eq!(&id2, map.get_id(&entity2).unwrap());

        assert_eq!(&entity1, map.get_entity(&id1).unwrap());
        assert_eq!(&entity2, map.get_entity(&id2).unwrap());
    }

    #[test]
    fn removing_data() {
        let id1 = PersistentGateId::next();
        let id2 = PersistentGateId::next();

        let entity1 = GateEntity::from(Entity::from_raw_u32(1).unwrap());
        let entity2 = GateEntity::from(Entity::from_raw_u32(2).unwrap());

        let mut map = GateIdMap::new();
        map.insert(id1, entity1);
        map.insert(id2, entity2);

        map.remove_by_id(&id1);

        assert_eq!(1, map.id_to_entity.len());
        assert_eq!(1, map.entity_to_id.len());

        assert_eq!(None, map.get_entity(&id1));
        assert_eq!(None, map.get_id(&entity1));

        assert_eq!(&entity2, map.get_entity(&id2).unwrap());
        assert_eq!(&id2, map.get_id(&entity2).unwrap());
    }
}
