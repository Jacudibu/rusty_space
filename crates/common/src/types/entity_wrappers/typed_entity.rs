use crate::types::entity_wrappers::{
    AsteroidEntity, CargoCrateEntity, CelestialEntity, ConstructionSiteEntity, GateEntity,
    GeneratorEntity, SectorEntity, ShipEntity, StationEntity, WreckEntity,
};
use bevy::prelude::Entity;

/// An enum-wrapper around entities to ensure type safety for mutually exclusive component combinations.
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum TypedEntity {
    Asteroid(AsteroidEntity),
    CargoCrate(CargoCrateEntity),
    Celestial(CelestialEntity),
    ConstructionSite(ConstructionSiteEntity),
    Gate(GateEntity),
    Generator(GeneratorEntity),
    Sector(SectorEntity),
    Ship(ShipEntity),
    Station(StationEntity),
    Wreck(WreckEntity),
    AnyWithInventory(Entity),
}

impl From<TypedEntity> for Entity {
    fn from(value: TypedEntity) -> Self {
        match value {
            TypedEntity::Asteroid(inner) => inner.into(),
            TypedEntity::CargoCrate(inner) => inner.into(),
            TypedEntity::Celestial(inner) => inner.into(),
            TypedEntity::ConstructionSite(inner) => inner.into(),
            TypedEntity::Gate(inner) => inner.into(),
            TypedEntity::Generator(inner) => inner.into(),
            TypedEntity::Sector(inner) => inner.into(),
            TypedEntity::Ship(inner) => inner.into(),
            TypedEntity::Station(inner) => inner.into(),
            TypedEntity::Wreck(inner) => inner.into(),
            TypedEntity::AnyWithInventory(inner) => inner,
        }
    }
}

impl From<&TypedEntity> for Entity {
    fn from(value: &TypedEntity) -> Self {
        match value {
            TypedEntity::Asteroid(inner) => inner.into(),
            TypedEntity::CargoCrate(inner) => inner.into(),
            TypedEntity::Celestial(inner) => inner.into(),
            TypedEntity::ConstructionSite(inner) => inner.into(),
            TypedEntity::Gate(inner) => inner.into(),
            TypedEntity::Generator(inner) => inner.into(),
            TypedEntity::Sector(inner) => inner.into(),
            TypedEntity::Ship(inner) => inner.into(),
            TypedEntity::Station(inner) => inner.into(),
            TypedEntity::Wreck(inner) => inner.into(),
            TypedEntity::AnyWithInventory(inner) => *inner,
        }
    }
}

impl From<AsteroidEntity> for TypedEntity {
    fn from(value: AsteroidEntity) -> Self {
        Self::Asteroid(value)
    }
}

impl From<CargoCrateEntity> for TypedEntity {
    fn from(value: CargoCrateEntity) -> Self {
        Self::CargoCrate(value)
    }
}

impl From<CelestialEntity> for TypedEntity {
    fn from(value: CelestialEntity) -> Self {
        Self::Celestial(value)
    }
}

impl From<GateEntity> for TypedEntity {
    fn from(value: GateEntity) -> Self {
        Self::Gate(value)
    }
}

impl From<GeneratorEntity> for TypedEntity {
    fn from(value: GeneratorEntity) -> Self {
        Self::Generator(value)
    }
}

impl From<ShipEntity> for TypedEntity {
    fn from(value: ShipEntity) -> Self {
        Self::Ship(value)
    }
}

impl From<StationEntity> for TypedEntity {
    fn from(value: StationEntity) -> Self {
        Self::Station(value)
    }
}

impl From<ConstructionSiteEntity> for TypedEntity {
    fn from(value: ConstructionSiteEntity) -> Self {
        Self::ConstructionSite(value)
    }
}

impl From<WreckEntity> for TypedEntity {
    fn from(value: WreckEntity) -> Self {
        Self::Wreck(value)
    }
}
