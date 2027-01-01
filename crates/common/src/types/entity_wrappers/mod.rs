use crate::components::celestials::Celestial;
use crate::components::{
    Asteroid, CargoCrate, ConstructionSite, Faction, Gate, Generator, Player, Sector, Ship,
    Station, Wreck,
};

mod typed_entity;
mod typed_entity_wrapper;

pub use typed_entity::TypedEntity;
pub use typed_entity_wrapper::TypedEntityWrapper;

pub type SectorEntity = TypedEntityWrapper<Sector>;
pub type GateEntity = TypedEntityWrapper<Gate>;
pub type GeneratorEntity = TypedEntityWrapper<Generator>;
pub type CelestialEntity = TypedEntityWrapper<Celestial>;
pub type CargoCrateEntity = TypedEntityWrapper<CargoCrate>;
pub type ShipEntity = TypedEntityWrapper<Ship>;
pub type StationEntity = TypedEntityWrapper<Station>;
pub type ConstructionSiteEntity = TypedEntityWrapper<ConstructionSite>;
pub type FactionEntity = TypedEntityWrapper<Faction>;
pub type PlayerEntity = TypedEntityWrapper<Player>;
pub type WreckEntity = TypedEntityWrapper<Wreck>;
pub type AsteroidEntity = TypedEntityWrapper<Asteroid>;
