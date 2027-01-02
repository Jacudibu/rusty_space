use crate::components::celestials::Celestial;
use crate::components::{
    Asteroid, CargoCrate, ConstructionSite, EvilGate, Faction, Gate, Player, Ship, Station, Wreck,
};
use crate::session_data::{FleetId, ShipTemplateId};
use crate::types::queued_module::{NEXT_QUEUED_MODULE_ID, QueuedModule, QueuedModuleId};
use crate::types::ship_order::{NEXT_SHIP_ORDER_ID, ShipOrder, ShipOrderId};
use crate::types::task_id::TaskId;
use bevy::prelude::{Component, Resource};
use game_data::ConstructableModuleId;
use hexx::Hex;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::fmt::{Debug, Display, Formatter};
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;
use std::num::NonZeroU32;
use std::sync::atomic::{AtomicU32, Ordering};

/// A unique ID used to identify all entities relevant for the simulation.
/// It's supposed to always remain the same between sessions and across different clients in multiplayer sessions.
/// Should be used for persistence and networking.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum PersistentEntityId {
    Asteroid(PersistentAsteroidId),
    CargoCrate(PersistentCargoCrateId),
    Celestial(PersistentCelestialId),
    ConstructionSite(PersistentConstructionSiteId),
    Gate(PersistentGateId),
    /// Every sector has exactly one, so its coordinate is all we need.
    Generator(Hex),
    Player(PersistentPlayerId),
    Faction(PersistentFactionId),
    Sector(Hex),
    Ship(PersistentShipId),
    Station(PersistentStationId),
    Wreck(PersistentWreckId),
}

#[derive(Serialize, Deserialize)]
pub struct TypedPersistentEntityId<T: Component>(u32, PhantomData<T>);

pub trait ComponentWithPersistentId<T: Component> {
    fn id(&self) -> TypedPersistentEntityId<T>;
}

macro_rules! impl_typed_persistent_entity_id {
    ($entity_type:ty, $name:ident) => {
        static $name: AtomicU32 = AtomicU32::new(0);

        impl TypedPersistentEntityId<$entity_type> {
            /// Only meant to be used whilst building a new universe.
            /// Use [NextPersistentIds] for everything that's created whilst the simulation is running.
            pub fn next() -> Self {
                Self($name.fetch_add(1, Ordering::Relaxed), PhantomData)
            }
        }
    };
}

macro_rules! impl_traits {
    ($entity_type:ty, $variant:ident) => {
        impl From<$entity_type> for PersistentEntityId {
            fn from(value: $entity_type) -> Self {
                Self::$variant(value)
            }
        }

        impl From<&$entity_type> for PersistentEntityId {
            fn from(value: &$entity_type) -> Self {
                Self::$variant(*value)
            }
        }
    };
}

/// A [PersistentEntityId] for [Asteroid]s.
pub type PersistentAsteroidId = TypedPersistentEntityId<Asteroid>;
impl_traits!(PersistentAsteroidId, Asteroid);
impl_typed_persistent_entity_id!(Asteroid, NEXT_ASTEROID_ID);

/// A [PersistentEntityId] for [CargoCrate]s.
pub type PersistentCargoCrateId = TypedPersistentEntityId<CargoCrate>;
impl_traits!(PersistentCargoCrateId, CargoCrate);
impl_typed_persistent_entity_id!(CargoCrate, NEXT_CARGO_CRATE_ID);

/// Identifies an [EvilGate]. Ships can't do anything with those, so there's no [PersistentEntityId] for them.
pub type PersistentEvilGateId = TypedPersistentEntityId<EvilGate>;
impl_typed_persistent_entity_id!(EvilGate, NEXT_EVIL_GATE_ID);

/// A [PersistentEntityId] for [Gate]s.
pub type PersistentGateId = TypedPersistentEntityId<Gate>;
impl_traits!(PersistentGateId, Gate);
impl_typed_persistent_entity_id!(Gate, NEXT_GATE_ID);

/// A [PersistentEntityId] for [Celestial]s.
pub type PersistentCelestialId = TypedPersistentEntityId<Celestial>;
impl_traits!(PersistentCelestialId, Celestial);
impl_typed_persistent_entity_id!(Celestial, NEXT_PLANET_ID);

/// A [PersistentEntityId] for [Ship]s.
pub type PersistentShipId = TypedPersistentEntityId<Ship>;
impl_traits!(PersistentShipId, Ship);
impl_typed_persistent_entity_id!(Ship, NEXT_SHIP_ID);

/// A [PersistentEntityId] for [Station]s.
pub type PersistentStationId = TypedPersistentEntityId<Station>;
impl_traits!(PersistentStationId, Station);
impl_typed_persistent_entity_id!(Station, NEXT_STATION_ID);

/// A [PersistentEntityId] for [Wreck]s.
pub type PersistentWreckId = TypedPersistentEntityId<Wreck>;
impl_traits!(PersistentWreckId, Wreck);
impl_typed_persistent_entity_id!(Wreck, NEXT_WRECK_ID);

/// A [PersistentEntityId] for [ConstructionSite]s.
pub type PersistentConstructionSiteId = TypedPersistentEntityId<ConstructionSite>;
impl_traits!(PersistentConstructionSiteId, ConstructionSite);
impl_typed_persistent_entity_id!(ConstructionSite, NEXT_CONSTRUCTION_SITE_ID);

/// A [PersistentEntityId] for [Player]s.
pub type PersistentPlayerId = TypedPersistentEntityId<Player>;
impl_traits!(PersistentPlayerId, Player);
impl_typed_persistent_entity_id!(Player, NEXT_PLAYER_ID);

/// A [PersistentEntityId] for [Faction]s.
pub type PersistentFactionId = TypedPersistentEntityId<Faction>;
impl_traits!(PersistentFactionId, Faction);
impl_typed_persistent_entity_id!(Faction, NEXT_FACTION_ID);

impl_traits!(Hex, Sector);

macro_rules! impl_next_persistent_ids {
    ($(($field:ident, $id:ty, $name:ident)),*) => {
        /// The ids which will be assigned to the next entities of a running universe.
        ///
        /// Needs to be persisted, so ids are never used twice, and so everyone who loads the same universe assigns the same ids from there on.
        /// That's why every universe has its own one, no matter what else is going on inside the same process.
        #[derive(Resource, Serialize, Deserialize, Clone, Debug, Default, PartialEq, Hash)]
        pub struct NextPersistentIds {
            $($field: u32,)*
            fleet: u64,
            queued_module: u64,
            ship_order: u64,
            ship_template: u64,
            task: u64,
        }

        impl NextPersistentIds {
            /// Continues with the ids which haven't been in use whilst building a new universe.
            pub fn after_building_universe() -> Self {
                Self {
                    $($field: $name.load(Ordering::Relaxed),)*
                    // Nobody has given any orders yet
                    fleet: 0,
                    queued_module: NEXT_QUEUED_MODULE_ID.load(Ordering::Relaxed),
                    ship_order: NEXT_SHIP_ORDER_ID.load(Ordering::Relaxed),
                    // Nobody has designed anything yet
                    ship_template: 0,
                    // Ships only receive tasks once the simulation is running
                    task: 0,
                }
            }

            $(
                #[must_use]
                pub fn $field(&mut self) -> $id {
                    let id = TypedPersistentEntityId(self.$field, PhantomData);
                    self.$field += 1;
                    id
                }
            )*

            #[must_use]
            pub fn fleet(&mut self) -> FleetId {
                let id = FleetId(self.fleet);
                self.fleet += 1;
                id
            }

            /// Turns a module into something that can be added to a build order.
            #[must_use]
            pub fn queued_module(&mut self, module: ConstructableModuleId) -> QueuedModule {
                let id = QueuedModuleId(self.queued_module);
                self.queued_module += 1;
                QueuedModule::new(id, module)
            }

            /// Creates an order that can be added to the queue of a shipyard.
            #[must_use]
            pub fn ship_order(&mut self, template: ShipTemplateId, amount: NonZeroU32) -> ShipOrder {
                let id = ShipOrderId(self.ship_order);
                self.ship_order += 1;
                ShipOrder { id, template, amount }
            }

            /// Players may use the same name twice, so this doesn't have anything to do with the name of the ship.
            #[must_use]
            pub fn ship_template(&mut self) -> ShipTemplateId {
                let id = ShipTemplateId::from_name(&format!("ship_template_{}", self.ship_template));
                self.ship_template += 1;
                id
            }

            #[must_use]
            pub fn task(&mut self) -> TaskId {
                let id = TaskId(self.task);
                self.task += 1;
                id
            }
        }
    };
}

impl_next_persistent_ids!(
    (asteroid, PersistentAsteroidId, NEXT_ASTEROID_ID),
    (cargo_crate, PersistentCargoCrateId, NEXT_CARGO_CRATE_ID),
    (evil_gate, PersistentEvilGateId, NEXT_EVIL_GATE_ID),
    (gate, PersistentGateId, NEXT_GATE_ID),
    (celestial, PersistentCelestialId, NEXT_PLANET_ID),
    (ship, PersistentShipId, NEXT_SHIP_ID),
    (station, PersistentStationId, NEXT_STATION_ID),
    (
        construction_site,
        PersistentConstructionSiteId,
        NEXT_CONSTRUCTION_SITE_ID
    ),
    (player, PersistentPlayerId, NEXT_PLAYER_ID),
    (faction, PersistentFactionId, NEXT_FACTION_ID),
    (wreck, PersistentWreckId, NEXT_WRECK_ID)
);

impl<T: Component> TypedPersistentEntityId<T> {
    /// Useful as a seed for things that should always be the same for the same entity.
    pub fn as_u32(&self) -> u32 {
        self.0
    }
}

impl<T: Component> Copy for TypedPersistentEntityId<T> {}
impl<T: Component> Clone for TypedPersistentEntityId<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: Component> Eq for TypedPersistentEntityId<T> {}
impl<T: Component> PartialEq<Self> for TypedPersistentEntityId<T> {
    fn eq(&self, other: &Self) -> bool {
        self.0.eq(&other.0)
    }
}

impl<T: Component> Ord for TypedPersistentEntityId<T> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.cmp(&other.0)
    }
}
impl<T: Component> PartialOrd<Self> for TypedPersistentEntityId<T> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl<T: Component> Hash for TypedPersistentEntityId<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}

impl<T: Component> Display for TypedPersistentEntityId<T> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}
impl<T: Component> Debug for TypedPersistentEntityId<T> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}", std::any::type_name::<T>(), self.0)
    }
}
