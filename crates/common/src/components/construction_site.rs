use crate::types::entity_wrappers::{ShipEntity, StationEntity};
use crate::types::persistent_entity_id::PersistentConstructionSiteId;
use crate::types::queued_module::QueuedModule;
use bevy::prelude::Component;
use game_data::{ConstructableModuleId, ItemId};
use std::collections::BTreeMap;

/// Marker component for ConstructionSites.
/// These are always directly owned by a station, but have their own inventory and buy orders.
/// Build Sites despawn once everything has been built.
#[derive(Component)]
pub struct ConstructionSite {
    /// The PersistentEntityId of this ConstructionSite.
    pub id: PersistentConstructionSiteId,

    /// The Station owning this ConstructionSite.
    pub station: StationEntity,

    /// A queue of the modules which still need to be built. There'll always be at least one element within this queue.
    pub build_order: Vec<QueuedModule>,

    /// How many modules of the station are going to be torn down as soon as everything of the same
    /// [ModuleKind](game_data::ModuleKind) has been built. There's always something like that within the queue.
    pub replaced_modules: BTreeMap<ConstructableModuleId, u32>,

    /// The total amount of build power that's already been applied to the first element inside our [build_order].
    pub current_build_progress: f32,

    /// Reaching this amount of progress will trigger the next construction step.
    pub progress_until_next_step: f32,

    /// Used to identify which materials will be consumed once we exceed the progress required for the next step.
    pub next_construction_step: usize,

    /// The Current Status of this Construction Site, indicating why things aren't progressing.
    pub status: ConstructionSiteStatus,

    /// The construction ships which are currently actively working on this site and their individual strength.
    pub construction_ships: BTreeMap<ShipEntity, u32>,

    /// The total construction power of all construction ships currently working on this site.
    /// A higher construction ship count means less of this will be applied due to inefficiencies.
    /// Do not change this value independently of [construction_ships]
    pub total_build_power_of_ships: u32,
}

impl ConstructionSite {
    /// How many modules at the start of the build order have already consumed some of their materials.
    pub fn modules_in_progress(&self) -> usize {
        if self.next_construction_step > 0 {
            1
        } else {
            0
        }
    }

    /// Registers a ship as an active worker for this construction site.
    pub fn register_ship(&mut self, ship: ShipEntity, build_power: u32) {
        self.deregister_ship(ship);
        self.construction_ships.insert(ship, build_power);
        self.total_build_power_of_ships += build_power;
    }

    /// Needs to be called whenever a ship stops working on this construction site.
    pub fn deregister_ship(&mut self, ship: ShipEntity) {
        if let Some(build_power) = self.construction_ships.remove(&ship) {
            self.total_build_power_of_ships -= build_power;
        }
    }
}

pub enum ConstructionSiteStatus {
    Ok,
    MissingMaterials(Vec<ItemId>),
    MissingBuilders,
    /// Our faction doesn't own the sector anymore, or at least not until its generator is running again.
    NoPower,
}
