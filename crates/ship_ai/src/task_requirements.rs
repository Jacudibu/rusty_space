//! Not every ship is able to do everything. Transporters aren't going to be of much use on an asteroid.

use crate::task_creation::TaskCreationErrorReason;
use crate::task_kind_extension::TaskKindExtInternal;
use crate::utility::docking_places::DockingPlaces;
use crate::utility::item_exchange::ExchangeLimits;
use crate::utility::recycling_stations::{
    RecyclingStations, find_closest_station, is_within_reach,
};
use crate::utility::shipyards::Shipyards;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Entity, Has, Query, Res, With, Without};
use common::components::celestials::GasGiant;
use common::components::task_kind::TaskKind;
use common::components::{
    AsteroidMiner, ConstructionSite, DespawningAsteroid, DockingBay, GasHarvester, Guns, Health,
    Owner, PulledBy, Ship, Station, TractorBeam, TuggedBy, Wreck,
};
use common::sector_ownership::SectorOwnership;
use common::session_data::{ShipConfigurationManifest, Wars};
use common::types::entity_wrappers::{
    ConstructionSiteEntity, ShipEntity, StationEntity, TypedEntity, WreckEntity,
};
use common::types::sector_position::SectorPosition;
use common::types::ship_tasks::RecycleWreck;
use economy::{Inventory, TradeIntent};
use navigation::Distances;

/// Tells what ships are able to do before anyone asks them to do it.
#[derive(SystemParam)]
pub struct ShipAbilities<'w, 's> {
    pub exchange_limits: ExchangeLimits<'w, 's>,
    requirements: TaskRequirements<'w, 's>,
    distances: Distances<'w, 's>,
}

/// Why a ship isn't able to get a wreck to a station.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CannotRecycle {
    /// None of our stations within reach has a recycling module and enough power for it.
    NoStation,
    NoTractorBeam,
    /// It's gone, or someone else is already tugging it.
    NotAvailable,
    /// It only has to wait until one of the modules is done with everything else.
    AlreadyThere,
}

impl ShipAbilities<'_, '_> {
    /// Returns what the ship would have to do in order to get rid of this wreck, or why it isn't able to.
    pub fn recycle(
        &mut self,
        ship: ShipEntity,
        wreck: WreckEntity,
    ) -> Result<RecycleWreck, CannotRecycle> {
        let position = self.requirements.find_wreck(ship, wreck);
        let position = position.map_err(|error| match error {
            TaskCreationErrorReason::ShipIsNotEquippedForThis => CannotRecycle::NoTractorBeam,
            _ => CannotRecycle::NotAvailable,
        })?;
        let stations: Vec<_> = self.requirements.stations.available_to(ship).collect();
        if is_within_reach(&stations, &position) {
            return Err(CannotRecycle::AlreadyThere);
        }
        let (_, station) = find_closest_station(&stations, position, &mut self.distances)
            .ok_or(CannotRecycle::NoStation)?;
        Ok(RecycleWreck::new(wreck, station))
    }

    /// Returns None if there's no way to get there.
    pub fn distance_to(&mut self, ship: ShipEntity, target: impl Into<Entity>) -> Option<u32> {
        let from = self.distances.position_of(ship)?;
        let to = self.distances.position_of(target)?;
        self.distances.between(from, to)
    }

    /// Uses the same rules that apply once the ship is told to do this, but is a lot faster than planning the way there.
    /// The ship might still have other things to do, in that case it would do this afterwards.
    pub fn is_able_to(&mut self, ship: ShipEntity, task: &TaskKind) -> bool {
        let Ok(destination) = task.check(ship, &self.requirements) else {
            return false;
        };
        let limits = &self.exchange_limits;
        let has_something_to_exchange = match task {
            TaskKind::ExchangeWares { data } => {
                limits.possible_amount(ship, data.target, &data.exchange_data) > 0
            }
            TaskKind::TransferItems { data } => {
                limits.possible_amount(ship, data.target, &data.exchange_data) > 0
            }
            TaskKind::DropCargo { data } => {
                data.amount > 0 && limits.of_ship(ship, TradeIntent::Sell, data.item_id) > 0
            }
            _ => true,
        };
        if !has_something_to_exchange {
            return false;
        }
        // Gates work in both directions, so ships are always able to go back to where they are right now.
        self.distances
            .position_of(ship)
            .and_then(|position| self.distances.between(position, destination))
            .is_some()
    }
}

/// The parameters of [TaskLifecycle::check](crate::task_lifecycle::TaskLifecycle::check).
#[derive(SystemParam)]
pub(crate) struct TaskRequirements<'w, 's> {
    pub equipment: ShipEquipment<'w, 's>,
    pub docking_places: DockingPlaces<'w, 's>,
    pub gas_giants: Query<'w, 's, &'static GasGiant>,
    docking_bays: Query<'w, 's, (), With<DockingBay>>,
    transfer_partners: Query<'w, 's, (), (With<Inventory>, Without<Station>)>,
    construction_sites: Query<'w, 's, &'static ConstructionSite>,
    ownership: SectorOwnership<'w, 's>,
    wars: Res<'w, Wars>,
    owners: Query<'w, 's, &'static Owner>,
    health: Query<'w, 's, &'static Health>,
    shipyards: Shipyards<'w, 's>,
    pub stations: RecyclingStations<'w, 's>,
    wrecks: Query<'w, 's, (Option<&'static TuggedBy>, Has<PulledBy>), With<Wreck>>,
    /// Asteroids which are fading out are still there, but nobody should fly to them anymore.
    positions: Query<'w, 's, &'static SectorPosition, Without<DespawningAsteroid>>,
}

impl TaskRequirements<'_, '_> {
    pub fn find(
        &self,
        target: impl Into<Entity>,
    ) -> Result<SectorPosition, TaskCreationErrorReason> {
        let position = self.positions.get(target.into());
        position
            .copied()
            .map_err(|_| TaskCreationErrorReason::TargetNotFound)
    }

    /// Only enemies can be attacked, and only if they have any [Health].
    pub fn find_enemy(
        &self,
        ship: ShipEntity,
        target: TypedEntity,
    ) -> Result<SectorPosition, TaskCreationErrorReason> {
        let owners = self.owners.get_many([ship.into(), target.into()]);
        let are_enemies =
            owners.is_ok_and(|[a, b]| self.wars.are_enemies(a.faction_id, b.faction_id));
        if !are_enemies || !self.health.contains(target.into()) {
            return Err(TaskCreationErrorReason::TargetIsNoEnemy);
        }
        self.find(target)
    }

    /// Only shipyards of the same faction do repairs, and only if there's anything to do.
    pub fn find_shipyard(
        &self,
        ship: ShipEntity,
        target: StationEntity,
    ) -> Result<SectorPosition, TaskCreationErrorReason> {
        let owner = self.owners.get(ship.into());
        if !owner.is_ok_and(|x| self.shipyards.can_repair(x.faction_id, target)) {
            return Err(TaskCreationErrorReason::TargetIsNoShipyard);
        }
        let health = self.health.get(ship.into());
        if health.is_ok_and(|x| x.missing_hull() == 0) {
            return Err(TaskCreationErrorReason::NothingToRepair);
        }
        self.find_docking_bay(target.into())
    }

    /// Only ships with a tractor beam are able to tug a wreck, and only if no other ship or station is already doing that.
    pub fn find_wreck(
        &self,
        ship: ShipEntity,
        wreck: WreckEntity,
    ) -> Result<SectorPosition, TaskCreationErrorReason> {
        if !self.equipment.can_tug_wrecks(ship) {
            return Err(TaskCreationErrorReason::ShipIsNotEquippedForThis);
        }
        let wreck_data = self.wrecks.get(wreck.into());
        let (tugged_by, is_pulled) =
            wreck_data.map_err(|_| TaskCreationErrorReason::TargetNotFound)?;
        if is_pulled || tugged_by.is_some_and(|x| x.ship() != ship) {
            return Err(TaskCreationErrorReason::TargetIsTuggedBySomeoneElse);
        }
        self.find(wreck)
    }

    pub fn is_tugging(&self, ship: ShipEntity, wreck: WreckEntity) -> bool {
        let wreck = self.wrecks.get(wreck.into());
        let tugged_by = wreck.ok().and_then(|(tugged_by, _)| tugged_by);
        tugged_by.is_some_and(|x| x.ship() == ship)
    }

    /// Nothing gets built unless the owner of a construction site also owns its sector.
    pub fn has_power(&self, construction_site: ConstructionSiteEntity) -> bool {
        self.construction_sites
            .get(construction_site.into())
            .is_ok_and(|x| self.ownership.has_power(x.station))
    }

    /// Colonies construct new buildings on their own.
    pub fn needs_ships(&self, construction_site: ConstructionSiteEntity) -> bool {
        let site = self.construction_sites.get(construction_site.into());
        site.is_ok_and(|x| x.needs_ships())
    }

    pub fn find_docking_bay(
        &self,
        target: TypedEntity,
    ) -> Result<SectorPosition, TaskCreationErrorReason> {
        if self.docking_bays.contains(target.into()) {
            self.find(target)
        } else {
            Err(TaskCreationErrorReason::TargetHasNoDockingBay)
        }
    }

    /// Everything with an inventory, unless ships have to dock there first.
    pub fn find_transfer_partner(
        &self,
        ship: ShipEntity,
        target: TypedEntity,
    ) -> Result<SectorPosition, TaskCreationErrorReason> {
        if self.docking_places.for_exchange_with(target).is_some() {
            return Err(TaskCreationErrorReason::TargetDoesNotTransferItems);
        }
        let target = Entity::from(target);
        if target != Entity::from(ship) && self.transfer_partners.contains(target) {
            self.find(target)
        } else {
            Err(TaskCreationErrorReason::TargetDoesNotTransferItems)
        }
    }
}

#[derive(SystemParam)]
pub(crate) struct ShipEquipment<'w, 's> {
    ships: Query<'w, 's, (&'static Ship, Has<AsteroidMiner>, Has<GasHarvester>)>,
    armed_ships: Query<'w, 's, (), (With<Ship>, With<Guns>)>,
    tugs: Query<'w, 's, (), (With<Ship>, With<TractorBeam>)>,
    configurations: Res<'w, ShipConfigurationManifest>,
}

impl ShipEquipment<'_, '_> {
    pub fn can_mine_asteroids(&self, ship: ShipEntity) -> bool {
        self.ships.get(ship.into()).is_ok_and(|x| x.1)
    }

    pub fn can_harvest_gas(&self, ship: ShipEntity) -> bool {
        self.ships.get(ship.into()).is_ok_and(|x| x.2)
    }

    pub fn can_fight(&self, ship: ShipEntity) -> bool {
        self.armed_ships.contains(ship.into())
    }

    pub fn can_tug_wrecks(&self, ship: ShipEntity) -> bool {
        self.tugs.contains(ship.into())
    }

    pub fn can_construct(&self, ship: ShipEntity) -> bool {
        self.ships
            .get(ship.into())
            .ok()
            .and_then(|x| self.configurations.get_by_id(&x.0.config_id()))
            .is_some_and(|x| x.computed_stats.build_power.is_some())
    }
}
