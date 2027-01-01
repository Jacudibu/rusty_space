use crate::types::entity_wrappers::{ShipEntity, StationEntity};
use crate::types::persistent_entity_id::PersistentConstructionSiteId;
use crate::types::queued_module::QueuedModule;
use crate::types::station_repairs::StationRepairs;
use bevy::prelude::Component;
use game_data::{
    BuildingCosts, ConstructableModuleId, ConstructableModules, ConstructableSiteData, ItemId,
};
use std::borrow::Cow;
use std::collections::BTreeMap;

/// Marker component for ConstructionSites.
/// These are always directly owned by a station, but have their own inventory and buy orders.
/// Build Sites despawn once everything has been repaired and built.
#[derive(Component)]
pub struct ConstructionSite {
    /// The PersistentEntityId of this ConstructionSite.
    pub id: PersistentConstructionSiteId,

    /// The Station owning this ConstructionSite.
    pub station: StationEntity,

    /// Always happens before anything else gets built.
    pub repairs: Option<StationRepairs>,

    /// A queue of the modules which still need to be built. It's only empty if there's something to repair.
    pub build_order: Vec<QueuedModule>,

    /// How many modules of the station are going to be torn down as soon as everything of the same
    /// [ModuleKind](game_data::ModuleKind) has been built. There's always something like that within the queue.
    pub replaced_modules: BTreeMap<ConstructableModuleId, u32>,

    /// How expensive the first element inside our [build_order] is, everything after it costs a bit more.
    /// None if this isn't on a planet.
    pub costs: Option<BuildingCosts>,

    /// The Current Status of this Construction Site, indicating why things aren't progressing.
    pub status: ConstructionSiteStatus,

    /// The construction ships which are currently actively working on this site and their individual strength.
    pub construction_ships: BTreeMap<ShipEntity, u32>,

    /// The total construction power of all construction ships currently working on this site.
    /// A higher construction ship count means less of this will be applied due to inefficiencies.
    /// Do not change this value independently of [construction_ships]
    pub total_build_power_of_ships: u32,

    /// Colonies build everything on their own, except for their first spaceport. In that case, there's no need for any
    /// ships. Always 0 in space.
    pub build_power_of_colony: u32,
}

impl ConstructionSite {
    /// How much build power has already been applied to the [repairs], or the first element inside our [build_order].
    pub fn current_build_progress(&self) -> f32 {
        self.current_progress()
            .map_or(0.0, |(progress, _)| progress)
    }

    /// The build power that has already been applied, and which materials are going to be consumed next.
    pub fn current_progress(&self) -> Option<(f32, usize)> {
        if let Some(repairs) = &self.repairs {
            return Some((repairs.progress, repairs.next_step));
        }
        self.build_order.first().map(|x| (x.progress, x.next_step))
    }

    /// Same as [Self::current_progress], but it can be changed.
    pub fn current_progress_mut(&mut self) -> Option<(&mut f32, &mut usize)> {
        if let Some(repairs) = &mut self.repairs {
            return Some((&mut repairs.progress, &mut repairs.next_step));
        }
        let module = self.build_order.first_mut()?;
        Some((&mut module.progress, &mut module.next_step))
    }

    /// Whether construction ships are able to help. Colonies don't need them anymore.
    pub fn needs_ships(&self) -> bool {
        self.build_power_of_colony == 0
    }

    /// Where ships have to land in order to deliver something. Only colonies have a spaceport, and the first one still needs
    /// to be built without it. Ships don't have to dock if this is None, it's enough to be close to the construction site.
    pub fn spaceport(&self) -> Option<StationEntity> {
        (!self.needs_ships()).then_some(self.station)
    }

    pub fn total_build_power(&self) -> u32 {
        self.total_build_power_of_ships + self.build_power_of_colony
    }

    /// What it takes to finish the [repairs], or to build the first element inside our [build_order].
    pub fn current_job<'a>(
        &self,
        modules: &'a ConstructableModules,
    ) -> Option<Cow<'a, ConstructableSiteData>> {
        if let Some(repairs) = &self.repairs {
            return Some(Cow::Owned(repairs.data()));
        }
        let module = self.build_order.first()?;
        modules.get_with_costs(&module.module, self.costs)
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
