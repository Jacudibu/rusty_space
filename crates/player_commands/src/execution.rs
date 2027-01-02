use crate::command::{IssuedPlayerCommand, PlayerCommand, Waypoint};
use crate::construction_site_position::{
    ConstructionSitePositionError, ConstructionSitePositions, Obstacle,
};
use crate::free_planets::{FoundingError, FreePlanets};
use crate::module_requirements::ModuleRequirements;
use crate::requested_task::TaskResolver;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{
    Commands, Entity, MessageReader, MessageWriter, Name, NextState, Query, Res, ResMut, Time,
    Virtual, With, warn,
};
use common::commands::{
    ChangeGeneratorUpgradesCommand, ChangeModulesCommand, ChangeShipOrdersCommand,
    ChangeStationIconCommand, DestroyShipCommand, InsertTaskIntoQueueCommand, JettisonCargoCommand,
    OpenGateCommand, RemoveEmptyStationCommand, RenameStationCommand, ShipOrderChange,
    SupplyFleetsCommand, SupplyGateCommand, SupplyGeneratorCommand, SupplyWorkforceCommand,
};
use common::components::production_facility::ProductionFacility;
use common::components::shipyard::Shipyard;
use common::components::task_kind::TaskKind;
use common::components::{
    ClosedGate, ConstantOrbit, ConstructionSite, IconError, InSector, OnPlanet, Owner,
    PlanetSurface, Retreat, SectorWithCelestials, SelectableEntity, Station, StationExtensions,
};
use common::constants::MAX_AMOUNT_OF_A_MODULE;
use common::events::StationWasPlacedEvent;
use common::sector_ownership::SectorOwnership;
use common::session_data::ship_configs::{ShipDesignError, ShipTemplateChange, ShipTemplateError};
use common::session_data::{
    Fleet, FleetId, Fleets, ShipConfigurationManifest, ShipTemplateChangedEvent, ShipTemplateId,
};
use common::simulation_time::SimulationTime;
use common::states::SimulationState;
use common::stock_planner::StockPlanner;
use common::types::entity_id_map::{
    AllEntityIdMaps, CelestialIdMap, ConstructionSiteIdMap, SectorIdMap, StationIdMap,
};
use common::types::entity_wrappers::{
    GateEntity, GeneratorEntity, ShipEntity, StationEntity, TypedEntity,
};
use common::types::local_hex_position::LocalHexPosition;
use common::types::module_counts::{ModuleCounts, TearDownError};
use common::types::module_plan::{ModuleChanges, ModulePlan};
use common::types::persistent_entity_id::{
    NextPersistentIds, PersistentCelestialId, PersistentEntityId, PersistentEvilGateId,
    PersistentFactionId, PersistentGateId, PersistentShipId, PersistentStationId,
};
use common::types::sector_position::SectorPosition;
use common::types::ship_role::{DefaultShipRole, ShipRole};
use common::types::trade_assignment::{SuppliedBuilding, TradeAssignment};
use common::workforce_demand::WorkforceDemand;
use economy::{Inventory, TradeIntent};
use entity_spawners::spawn_station::{
    ColonySpawnData, ConstructionSiteSpawnData, StationSpawnData, spawn_station,
};
use game_data::{
    ConstructableModuleId, ConstructableModules, ItemId, ItemManifest, PlanetBuildingError,
    SPACEPORT_ID, ShipHullManifest, ShipModuleManifest,
};
use hexx::Hex;
use persistence::data::OrbitSaveData;
use ship_ai::{
    AvailableDefaultRoles, CancelTaskCommand, ChangeRoleCommand, ChangeWaypointCommand,
    IsAbleToJettison, ResupplyFleetCommand, WaypointChange,
};
use std::fmt::{Display, Formatter};

/// Tells why a command has been ignored.
#[derive(Debug, PartialEq)]
pub(crate) enum PlayerCommandError {
    ShipDoesNotExist(PersistentShipId),
    StationDoesNotExist(PersistentStationId),
    TargetDoesNotExist(PersistentEntityId),
    FleetDoesNotExist(FleetId),
    EvilGateDoesNotExist(PersistentEvilGateId),
    InvalidSpawnInterval(u32),
    BelongsToSomeoneElse,
    NotAnEnemy(PersistentEntityId),
    InvalidRetreatLimit(u32),
    NoShipyard,
    NotWithinSector,
    UnknownItem(ItemId),
    UnknownModule(ConstructableModuleId),
    UnknownShip(ShipTemplateId),
    NotArmed(ShipTemplateId),
    InvalidShipTemplate(ShipTemplateError),
    InvalidStationIcon(IconError),
    NotEquippedFor(DefaultShipRole),
    NobodyWants(ItemId),
    NoName,
    StationIsNotEmpty,
    InvalidPosition(ConstructionSitePositionError),
    InvalidPlanet(FoundingError),
    OnlyOnPlanets,
    OnlyInSpace,
    NoSpaceport,
    InvalidBuilding(PlanetBuildingError),
    NoStar,
    TooManyModules,
    ModuleHasToStay(TearDownError),
    GeneratorsKeepTheirEnergyCells,
    GateIsAlreadyOpen,
    GateNeedsMoreGoods,
    GatesKeepTheirGoods,
    NothingFitsIntoWrecks,
    NoSpaceForCrates,
}

impl Display for PlayerCommandError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ShipDoesNotExist(id) => write!(f, "{id:?} doesn't exist"),
            Self::StationDoesNotExist(id) => write!(f, "{id:?} doesn't exist"),
            Self::TargetDoesNotExist(id) => write!(f, "{id:?} doesn't exist"),
            Self::FleetDoesNotExist(id) => write!(f, "{id:?} doesn't exist"),
            Self::EvilGateDoesNotExist(id) => write!(f, "{id:?} doesn't exist"),
            Self::InvalidSpawnInterval(seconds) => {
                write!(f, "Ships can't arrive every {seconds} seconds")
            }
            Self::BelongsToSomeoneElse => write!(f, "It belongs to someone else"),
            Self::NotAnEnemy(id) => write!(f, "{id:?} isn't an enemy"),
            Self::InvalidRetreatLimit(limit) => {
                write!(f, "Ships can't retreat below {limit} % of their hull")
            }
            Self::NoShipyard => write!(f, "The station doesn't have a shipyard"),
            Self::NotWithinSector => write!(f, "The position isn't within any sector"),
            Self::UnknownItem(id) => write!(f, "There's no item like {id:?}"),
            Self::UnknownModule(id) => write!(f, "There's no module like {id:?}"),
            Self::UnknownShip(id) => write!(f, "There's no ship like {id:?}"),
            Self::NotArmed(id) => write!(f, "{id:?} doesn't have any guns"),
            Self::InvalidShipTemplate(error) => write!(f, "{error}"),
            Self::InvalidStationIcon(error) => write!(f, "{error}"),
            Self::NotEquippedFor(role) => write!(f, "The ship isn't equipped for {role:?}"),
            Self::NobodyWants(id) => write!(f, "No worker would ever want {id:?}"),
            Self::NoName => write!(f, "The name is empty"),
            Self::StationIsNotEmpty => write!(f, "There's already something in the station"),
            Self::InvalidPosition(error) => write!(f, "{error}"),
            Self::InvalidPlanet(error) => write!(f, "{error}"),
            Self::OnlyOnPlanets => write!(f, "The building only works on planets"),
            Self::OnlyInSpace => write!(f, "The module only works in space"),
            Self::NoSpaceport => write!(f, "The colony needs a spaceport first"),
            Self::InvalidBuilding(error) => write!(f, "{error}"),
            Self::NoStar => write!(f, "The module only works in sectors with a star"),
            Self::TooManyModules => write!(f, "Nobody needs that many modules"),
            Self::ModuleHasToStay(error) => write!(f, "{error}"),
            Self::GeneratorsKeepTheirEnergyCells => {
                write!(f, "Nobody is able to get anything out of a generator")
            }
            Self::GateIsAlreadyOpen => write!(f, "The gate is already open"),
            Self::GateNeedsMoreGoods => write!(f, "The gate still needs more goods"),
            Self::GatesKeepTheirGoods => {
                write!(f, "Nobody is able to get any goods out of a gate")
            }
            Self::NothingFitsIntoWrecks => {
                write!(f, "Nobody is able to put any goods into a wreck")
            }
            Self::NoSpaceForCrates => {
                write!(
                    f,
                    "There's no space for cargo crates inside a station or a gate"
                )
            }
        }
    }
}

impl From<ShipTemplateError> for PlayerCommandError {
    fn from(error: ShipTemplateError) -> Self {
        Self::InvalidShipTemplate(error)
    }
}

impl From<ShipDesignError> for PlayerCommandError {
    fn from(error: ShipDesignError) -> Self {
        ShipTemplateError::from(error).into()
    }
}

pub(crate) fn warn_about_ignored_command(message: &IssuedPlayerCommand, error: PlayerCommandError) {
    let IssuedPlayerCommand { faction, command } = message;
    warn!("Ignored a command of {faction:?}: {error} ({command:?})");
}

/// Resolves persistent ids, but only if the faction is allowed to do something with whatever they belong to.
#[derive(SystemParam)]
pub(crate) struct Permissions<'w, 's> {
    ids: AllEntityIdMaps<'w>,
    owners: Query<'w, 's, &'static Owner>,
    construction_sites: Query<'w, 's, &'static ConstructionSite>,
    shipyards: Query<'w, 's, (), With<Shipyard>>,
    colonies: Query<'w, 's, &'static OnPlanet>,
    stations: Query<'w, 's, &'static InSector<Station>>,
    #[allow(clippy::type_complexity)]
    modules: Query<
        'w,
        's,
        (
            &'static Station,
            &'static StationExtensions,
            Option<&'static ProductionFacility>,
            Option<&'static Shipyard>,
        ),
    >,
    module_requirements: ModuleRequirements<'w, 's>,
    items: Res<'w, ItemManifest>,
    ship_modules: Res<'w, ShipModuleManifest>,
    closed_gates: Query<'w, 's, (&'static ClosedGate, &'static Inventory)>,
    ownership: SectorOwnership<'w, 's>,
    able_to_jettison: Query<'w, 's, (), IsAbleToJettison>,
}

impl Permissions<'_, '_> {
    pub fn ship(
        &self,
        faction: PersistentFactionId,
        id: PersistentShipId,
    ) -> Result<ShipEntity, PlayerCommandError> {
        let entity = self.ids.ships.get_entity(&id);
        let entity = *entity.ok_or(PlayerCommandError::ShipDoesNotExist(id))?;
        self.check_owner(faction, entity.into()).map(|_| entity)
    }

    fn station(
        &self,
        faction: PersistentFactionId,
        id: PersistentStationId,
    ) -> Result<StationEntity, PlayerCommandError> {
        let entity = self.ids.stations.get_entity(&id);
        let entity = *entity.ok_or(PlayerCommandError::StationDoesNotExist(id))?;
        self.check_owner(faction, entity.into()).map(|_| entity)
    }

    fn shipyard(
        &self,
        faction: PersistentFactionId,
        id: PersistentStationId,
    ) -> Result<StationEntity, PlayerCommandError> {
        let station = self.station(faction, id)?;
        match self.shipyards.contains(station.into()) {
            true => Ok(station),
            false => Err(PlayerCommandError::NoShipyard),
        }
    }

    /// Dormant generators don't belong to anybody, so everyone gets to decide whether they want to claim their sector.
    fn generator(
        &self,
        faction: PersistentFactionId,
        sector: Hex,
    ) -> Result<GeneratorEntity, PlayerCommandError> {
        let id = PersistentEntityId::Generator(sector);
        let entity = self.ids.generators.get_entity(&sector);
        let entity = *entity.ok_or(PlayerCommandError::TargetDoesNotExist(id))?;
        if self.owners.contains(entity.into()) {
            self.check_owner(faction, entity.into())?;
        }
        Ok(entity)
    }

    /// Only whoever owns the sector gets to decide about its upgrades.
    fn own_generator(
        &self,
        faction: PersistentFactionId,
        sector: Hex,
    ) -> Result<GeneratorEntity, PlayerCommandError> {
        let generator = self.generator(faction, sector)?;
        self.check_owner(faction, generator.into())?;
        Ok(generator)
    }

    /// Ships only work for our own buildings. Just like above, dormant generators are there for everyone.
    fn check_assignment(
        &self,
        faction: PersistentFactionId,
        assignment: TradeAssignment,
    ) -> Result<(), PlayerCommandError> {
        match assignment.building() {
            SuppliedBuilding::Station(id) => self.station(faction, id).map(|_| ()),
            SuppliedBuilding::Generator(sector) => self.generator(faction, sector).map(|_| ()),
        }
    }

    /// Everyone may supply and open gates, unless their sector belongs to someone else.
    fn closed_gate(
        &self,
        faction: PersistentFactionId,
        id: PersistentGateId,
    ) -> Result<GateEntity, PlayerCommandError> {
        let entity = self.ids.gates.get_entity(&id);
        let entity = *entity.ok_or(PlayerCommandError::TargetDoesNotExist(id.into()))?;
        if !self.closed_gates.contains(entity.into()) {
            return Err(PlayerCommandError::GateIsAlreadyOpen);
        }
        match self.ownership.may_open(faction, entity) {
            true => Ok(entity),
            false => Err(PlayerCommandError::BelongsToSomeoneElse),
        }
    }

    fn check_goods(&self, gate: GateEntity) -> Result<(), PlayerCommandError> {
        let gate = self.closed_gates.get(gate.into());
        match gate.is_ok_and(|(gate, inventory)| gate.is_ready(inventory)) {
            true => Ok(()),
            false => Err(PlayerCommandError::GateNeedsMoreGoods),
        }
    }

    fn check_requirements(
        &self,
        module: &ConstructableModuleId,
        station: StationEntity,
    ) -> Result<(), PlayerCommandError> {
        let sector = self.stations.get(station.into());
        match sector.is_ok_and(|x| self.module_requirements.are_met(module, x.sector())) {
            true => Ok(()),
            false => Err(PlayerCommandError::NoStar),
        }
    }

    fn check_module_changes(
        &self,
        changes: &ModuleChanges,
        station: StationEntity,
        modules: &ConstructableModules,
    ) -> Result<(), PlayerCommandError> {
        let planet = self.colonies.get(station.into()).ok().map(|x| x.planet());
        for (module, amount) in &changes.amounts {
            check_module(module, modules)?;
            if *amount > MAX_AMOUNT_OF_A_MODULE {
                return Err(PlayerCommandError::TooManyModules);
            }
            match (module, planet) {
                (ConstructableModuleId::PlanetBuilding(_), None) => {
                    return Err(PlayerCommandError::OnlyOnPlanets);
                }
                (ConstructableModuleId::PlanetBuilding(building), Some(planet)) if *amount > 0 => {
                    let result = self.module_requirements.check_planet(building, planet);
                    result.map_err(PlayerCommandError::InvalidBuilding)?;
                }
                (ConstructableModuleId::PlanetBuilding(_), Some(_)) | (_, None) => {}
                (_, Some(_)) => return Err(PlayerCommandError::OnlyInSpace),
            }
            if *amount > 0 {
                self.check_requirements(module, station)?;
            }
        }

        let Ok((station, extensions, production, shipyard)) = self.modules.get(station.into())
        else {
            return Ok(());
        };
        let construction_site = station.construction_site;
        let built = ModuleCounts::new(extensions, production, shipyard);
        if planet.is_some() && built.get(&ConstructableModuleId::PlanetBuilding(SPACEPORT_ID)) == 0
        {
            return Err(PlayerCommandError::NoSpaceport);
        }
        let mut plan = ModulePlan::new(
            built,
            construction_site.and_then(|x| self.construction_sites.get(x.into()).ok()),
        );
        // The simulation is going to do the same thing with the actual ids
        let mut next_ids = NextPersistentIds::default();
        plan.apply(changes, &mut next_ids);
        plan.check().map_err(PlayerCommandError::ModuleHasToStay)
    }

    fn check_is_empty(&self, station: StationEntity) -> Result<(), PlayerCommandError> {
        let station = self.modules.get(station.into());
        let is_empty = station.is_ok_and(|(station, extensions, production, shipyard)| {
            station.construction_site.is_none()
                && ModuleCounts::new(extensions, production, shipyard).is_empty()
        });
        match is_empty {
            true => Ok(()),
            false => Err(PlayerCommandError::StationIsNotEmpty),
        }
    }

    /// Everyone may fly wherever they want, but nobody gets to take goods from the stations or ships of somebody else.
    pub fn check_task(
        &self,
        faction: PersistentFactionId,
        task: &TaskKind,
    ) -> Result<(), PlayerCommandError> {
        match task {
            TaskKind::ExchangeWares { data } => {
                self.check_exchange(faction, data.target, data.exchange_data.intent())
            }
            TaskKind::TransferItems { data } => {
                self.check_exchange(faction, data.target, data.exchange_data.intent())
            }
            _ => Ok(()),
        }
    }

    /// The intent is from the point of view of the ship, so `Buy` means that it wants to load something.
    pub fn check_exchange(
        &self,
        faction: PersistentFactionId,
        target: TypedEntity,
        intent: TradeIntent,
    ) -> Result<(), PlayerCommandError> {
        let target = Entity::from(target);
        let error = if let Some(sector) = self.ids.generators.get_id(&target.into()) {
            self.generator(faction, *sector)?;
            PlayerCommandError::GeneratorsKeepTheirEnergyCells
        } else if let Some(gate) = self.ids.gates.get_id(&target.into()) {
            self.closed_gate(faction, *gate)?;
            PlayerCommandError::GatesKeepTheirGoods
        } else if self.ids.cargo_crates.get_id(&target.into()).is_some() {
            // These are there for everyone
            return Ok(());
        } else if self.ids.wrecks.get_id(&target.into()).is_some() {
            return match intent {
                TradeIntent::Buy => Ok(()),
                TradeIntent::Sell => Err(PlayerCommandError::NothingFitsIntoWrecks),
            };
        } else {
            return self.check_owner(faction, target);
        };
        match intent {
            TradeIntent::Buy => Err(error),
            TradeIntent::Sell => Ok(()),
        }
    }

    pub fn check_owner(
        &self,
        faction: PersistentFactionId,
        entity: Entity,
    ) -> Result<(), PlayerCommandError> {
        // Construction sites belong to whoever owns the station
        let construction_site = self.construction_sites.get(entity);
        let entity = construction_site.map_or(entity, |x| x.station.into());
        match self.owners.get(entity) {
            Ok(owner) if owner.faction_id == faction => Ok(()),
            _ => Err(PlayerCommandError::BelongsToSomeoneElse),
        }
    }
}

/// Everything that can be ordered at a shipyard. Templates are changed right away, so they can already be ordered with the
/// very next command.
#[derive(SystemParam)]
pub(crate) struct ShipTemplates<'w, 's> {
    templates: ResMut<'w, ShipConfigurationManifest>,
    ship_hulls: Res<'w, ShipHullManifest>,
    ship_modules: Res<'w, ShipModuleManifest>,
    items: Res<'w, ItemManifest>,
    available_roles: AvailableDefaultRoles<'w, 's>,
    next_ids: ResMut<'w, NextPersistentIds>,
    changed_events: MessageWriter<'w, ShipTemplateChangedEvent>,
}

impl ShipTemplates<'_, '_> {
    fn change(
        &mut self,
        faction: PersistentFactionId,
        change: &ShipTemplateChange,
    ) -> Result<(), PlayerCommandError> {
        if let Some(design) = change.design() {
            let stats = design.compute_stats(&self.ship_hulls, &self.ship_modules)?;
            design.check_items(&stats, &self.items, &self.ship_modules)?;
            if !self.available_roles.of(&stats).contains(&design.role) {
                return Err(PlayerCommandError::NotEquippedFor(design.role));
            }
        }

        let new_version = change.apply(
            faction,
            &mut self.templates,
            &self.ship_hulls,
            &self.ship_modules,
            &mut self.next_ids,
        )?;
        let changed_template = match change {
            ShipTemplateChange::Delete(template) => Some(*template),
            _ => new_version.map(|x| x.id),
        };
        if let Some(template) = changed_template {
            let event = ShipTemplateChangedEvent { template };
            self.changed_events.write(event);
        }
        Ok(())
    }

    fn check_order(
        &self,
        faction: PersistentFactionId,
        id: ShipTemplateId,
    ) -> Result<(), PlayerCommandError> {
        match self.templates.get_template(&id) {
            Some(template) if template.is_available_to(faction) => Ok(()),
            _ => Err(PlayerCommandError::UnknownShip(id)),
        }
    }

    fn check_warship(
        &self,
        faction: PersistentFactionId,
        id: ShipTemplateId,
    ) -> Result<(), PlayerCommandError> {
        self.check_order(faction, id)?;
        match self.templates.get_latest(&id).is_some_and(|x| x.is_armed()) {
            true => Ok(()),
            false => Err(PlayerCommandError::NotArmed(id)),
        }
    }
}

/// The messages which are used by the simulation, none of which care about who sent them.
#[derive(SystemParam)]
pub(crate) struct InternalMessageWriters<'w> {
    insert_task: MessageWriter<'w, InsertTaskIntoQueueCommand>,
    cancel_task: MessageWriter<'w, CancelTaskCommand>,
    change_waypoint: MessageWriter<'w, ChangeWaypointCommand>,
    change_role: MessageWriter<'w, ChangeRoleCommand>,
    change_modules: MessageWriter<'w, ChangeModulesCommand>,
    change_station_icon: MessageWriter<'w, ChangeStationIconCommand>,
    rename_station: MessageWriter<'w, RenameStationCommand>,
    remove_empty_station: MessageWriter<'w, RemoveEmptyStationCommand>,
    change_ship_orders: MessageWriter<'w, ChangeShipOrdersCommand>,
    supply_fleets: MessageWriter<'w, SupplyFleetsCommand>,
    resupply_fleet: MessageWriter<'w, ResupplyFleetCommand>,
    destroy_ship: MessageWriter<'w, DestroyShipCommand>,
    jettison_cargo: MessageWriter<'w, JettisonCargoCommand>,
    supply_workforce: MessageWriter<'w, SupplyWorkforceCommand>,
    supply_generator: MessageWriter<'w, SupplyGeneratorCommand>,
    change_generator_upgrades: MessageWriter<'w, ChangeGeneratorUpgradesCommand>,
    supply_gate: MessageWriter<'w, SupplyGateCommand>,
    open_gate: MessageWriter<'w, OpenGateCommand>,
}

/// Translates commands into messages for the simulation, in case the player is allowed to send them.
///
/// Whoever gets an order or another role isn't retreating anymore.
#[allow(clippy::too_many_arguments)]
pub(crate) fn execute_commands(
    mut messages: MessageReader<IssuedPlayerCommand>,
    permissions: Permissions,
    task_resolver: TaskResolver,
    modules: ConstructableModules,
    workforce_demand: WorkforceDemand,
    mut ship_templates: ShipTemplates,
    mut fleets: ResMut<Fleets>,
    mut writers: InternalMessageWriters,
    mut commands: Commands,
) {
    for message in messages.read() {
        let faction = message.faction;
        let result = match &message.command {
            PlayerCommand::GiveTask {
                ships,
                task,
                insertion_mode,
            } => task_resolver.resolve(task).and_then(|task| {
                permissions.check_task(faction, &task)?;
                for ship in ships {
                    // The other ships shouldn't have to suffer if one of them doesn't exist anymore
                    match permissions.ship(faction, *ship) {
                        Ok(entity) => {
                            commands.entity(entity.into()).remove::<Retreat>();
                            writers.insert_task.write(InsertTaskIntoQueueCommand {
                                entity: entity.into(),
                                task: task.clone(),
                                insertion_mode: *insertion_mode,
                            });
                        }
                        Err(error) => warn_about_ignored_command(message, error),
                    }
                }
                Ok(())
            }),
            PlayerCommand::CancelTask { ship, task } => {
                permissions.ship(faction, *ship).map(|entity| {
                    commands.entity(entity.into()).remove::<Retreat>();
                    writers.cancel_task.write(CancelTaskCommand {
                        entity,
                        task: *task,
                    });
                })
            }
            PlayerCommand::MoveWaypoints {
                waypoints,
                position,
            } => task_resolver.position(position).map(|position| {
                let change = WaypointChange::MoveTo(position);
                change_waypoints(message, waypoints, change, &permissions, &mut writers);
            }),
            PlayerCommand::RemoveWaypoints { waypoints } => {
                let change = WaypointChange::Remove;
                change_waypoints(message, waypoints, change, &permissions, &mut writers);
                Ok(())
            }
            PlayerCommand::ChangeRole {
                ship,
                role,
                cancel_tasks,
            } => permissions.ship(faction, *ship).and_then(|entity| {
                if let ShipRole::AssignedTrade(assignment) = role {
                    permissions.check_assignment(faction, *assignment)?;
                }
                if let ShipRole::Recycle { station: Some(x) } = role {
                    permissions.station(faction, *x)?;
                }
                if let ShipRole::Fleet(fleet) = role {
                    find_fleet(&mut fleets, faction, *fleet)?;
                }
                commands.entity(entity.into()).remove::<Retreat>();
                writers.change_role.write(ChangeRoleCommand {
                    entity,
                    role: *role,
                    cancel_tasks: *cancel_tasks,
                });
                Ok(())
            }),
            PlayerCommand::CreateFleet { name, ships } => check_name(name).map(|_| {
                let fleet = fleets.create(faction, name.clone(), &mut ship_templates.next_ids);
                join_fleet(
                    message,
                    fleet,
                    ships,
                    &permissions,
                    &mut commands,
                    &mut writers,
                );
            }),
            PlayerCommand::JoinFleet { fleet, ships } => find_fleet(&mut fleets, faction, *fleet)
                .map(|_| {
                    join_fleet(
                        message,
                        *fleet,
                        ships,
                        &permissions,
                        &mut commands,
                        &mut writers,
                    );
                }),
            PlayerCommand::RenameFleet { fleet, name } => find_fleet(&mut fleets, faction, *fleet)
                .and_then(|fleet| {
                    check_name(name)?;
                    fleet.name = name.clone();
                    Ok(())
                }),
            PlayerCommand::GiveFleetOrder {
                fleet,
                order,
                insertion_mode,
            } => find_fleet(&mut fleets, faction, *fleet).and_then(|fleet| {
                task_resolver.check_fleet_order(faction, order)?;
                fleet.add_order(order.clone(), *insertion_mode);
                Ok(())
            }),
            PlayerCommand::CancelFleetOrder { fleet, order } => {
                find_fleet(&mut fleets, faction, *fleet).map(|fleet| fleet.cancel_order(*order))
            }
            PlayerCommand::StopFleet { fleet } => {
                find_fleet(&mut fleets, faction, *fleet).map(|fleet| fleet.stop())
            }
            PlayerCommand::ResupplyFleet { fleet: id } => find_fleet(&mut fleets, faction, *id)
                .map(|fleet| {
                    fleet.start_resupply();
                    let command = ResupplyFleetCommand { fleet: *id };
                    writers.resupply_fleet.write(command);
                }),
            PlayerCommand::ChangeFleetSupplies { fleet, supplies } => {
                find_fleet(&mut fleets, faction, *fleet).and_then(|fleet| {
                    if !supplies.is_valid() {
                        return Err(PlayerCommandError::InvalidRetreatLimit(
                            supplies.retreat_below,
                        ));
                    }
                    fleet.supplies = *supplies;
                    Ok(())
                })
            }
            PlayerCommand::PlanFleet { fleet, ships } => {
                find_fleet(&mut fleets, faction, *fleet).and_then(|fleet| {
                    for template in ships.keys() {
                        // These might have been deleted or disarmed after they were added
                        if !fleet.wanted_ships().contains_key(template) {
                            ship_templates.check_warship(faction, *template)?;
                        }
                    }
                    fleet.set_wanted_ships(ships.iter().map(|(id, amount)| (*id, *amount)));
                    Ok(())
                })
            }
            PlayerCommand::DisbandFleet { fleet } => {
                let exists = find_fleet(&mut fleets, faction, *fleet).map(|_| ());
                exists.map(|_| fleets.disband(*fleet))
            }
            PlayerCommand::ChangeModules { station, changes } => {
                permissions.station(faction, *station).and_then(|station| {
                    permissions.check_module_changes(changes, station, &modules)?;
                    writers.change_modules.write(ChangeModulesCommand {
                        station,
                        changes: changes.clone(),
                    });
                    Ok(())
                })
            }
            PlayerCommand::ChangeStationIcon { station, icon } => {
                permissions.station(faction, *station).and_then(|station| {
                    let result = icon.check(&permissions.items, &permissions.ship_modules);
                    result.map_err(PlayerCommandError::InvalidStationIcon)?;
                    writers.change_station_icon.write(ChangeStationIconCommand {
                        station,
                        icon: icon.clone(),
                    });
                    Ok(())
                })
            }
            PlayerCommand::RenameStation { station, name } => {
                permissions.station(faction, *station).and_then(|station| {
                    check_name(name)?;
                    writers.rename_station.write(RenameStationCommand {
                        station,
                        name: name.clone(),
                    });
                    Ok(())
                })
            }
            PlayerCommand::RemoveEmptyStation { station } => {
                permissions.station(faction, *station).and_then(|station| {
                    permissions.check_is_empty(station)?;
                    let command = RemoveEmptyStationCommand { station };
                    writers.remove_empty_station.write(command);
                    Ok(())
                })
            }
            PlayerCommand::ChangeShipOrders { station, change } => {
                permissions.shipyard(faction, *station).and_then(|station| {
                    if let ShipOrderChange::Add { template, .. } = change {
                        ship_templates.check_order(faction, *template)?;
                    }
                    writers.change_ship_orders.write(ChangeShipOrdersCommand {
                        station,
                        change: *change,
                    });
                    Ok(())
                })
            }
            PlayerCommand::SupplyFleets {
                station,
                is_enabled,
            } => permissions.shipyard(faction, *station).map(|station| {
                writers.supply_fleets.write(SupplyFleetsCommand {
                    station,
                    is_enabled: *is_enabled,
                });
            }),
            PlayerCommand::ChangeShipTemplate(change) => ship_templates.change(faction, change),
            PlayerCommand::SupplyWorkforce {
                station,
                item,
                is_enabled,
            } => permissions.station(faction, *station).and_then(|station| {
                if !workforce_demand.is_supply(item) {
                    return Err(PlayerCommandError::NobodyWants(*item));
                }
                writers.supply_workforce.write(SupplyWorkforceCommand {
                    station,
                    item: *item,
                    is_enabled: *is_enabled,
                });
                Ok(())
            }),
            PlayerCommand::SupplyGenerator { sector, is_enabled } => {
                permissions.generator(faction, *sector).map(|generator| {
                    writers.supply_generator.write(SupplyGeneratorCommand {
                        generator,
                        faction,
                        is_enabled: *is_enabled,
                    });
                })
            }
            PlayerCommand::ChangeGeneratorUpgrades { sector, change } => permissions
                .own_generator(faction, *sector)
                .map(|generator| {
                    // Whether there's space for it depends on all the changes before this one, so the simulation checks that
                    let command = ChangeGeneratorUpgradesCommand {
                        generator,
                        faction,
                        change: *change,
                    };
                    writers.change_generator_upgrades.write(command);
                }),
            PlayerCommand::SupplyGate { gate, is_enabled } => {
                permissions.closed_gate(faction, *gate).map(|gate| {
                    writers.supply_gate.write(SupplyGateCommand {
                        gate,
                        faction,
                        is_enabled: *is_enabled,
                    });
                })
            }
            PlayerCommand::OpenGate { gate } => {
                permissions.closed_gate(faction, *gate).and_then(|gate| {
                    permissions.check_goods(gate)?;
                    writers.open_gate.write(OpenGateCommand { gate, faction });
                    Ok(())
                })
            }
            PlayerCommand::JettisonCargo { ship } => {
                permissions.ship(faction, *ship).and_then(|ship| {
                    if !permissions.able_to_jettison.contains(ship.into()) {
                        return Err(PlayerCommandError::NoSpaceForCrates);
                    }
                    writers.jettison_cargo.write(JettisonCargoCommand { ship });
                    Ok(())
                })
            }
            PlayerCommand::DestroyShip { ship } => permissions.ship(faction, *ship).map(|ship| {
                writers.destroy_ship.write(DestroyShipCommand { ship });
            }),
            // These have a system of their own
            PlayerCommand::PlaceStation { .. }
            | PlayerCommand::FoundColony { .. }
            | PlayerCommand::PlaceEvilGate { .. }
            | PlayerCommand::ChangeEvilGate { .. }
            | PlayerCommand::LaunchInvasion { .. }
            | PlayerCommand::SetPaused(_) => Ok(()),
        };

        if let Err(error) = result {
            warn_about_ignored_command(message, error);
        }
    }
}

fn change_waypoints(
    message: &IssuedPlayerCommand,
    waypoints: &[Waypoint],
    change: WaypointChange,
    permissions: &Permissions,
    writers: &mut InternalMessageWriters,
) {
    for Waypoint { ship, task } in waypoints {
        match permissions.ship(message.faction, *ship) {
            Ok(entity) => {
                writers.change_waypoint.write(ChangeWaypointCommand {
                    entity,
                    task: *task,
                    change,
                });
            }
            Err(error) => warn_about_ignored_command(message, error),
        }
    }
}

fn find_fleet(
    fleets: &mut Fleets,
    faction: PersistentFactionId,
    id: FleetId,
) -> Result<&mut Fleet, PlayerCommandError> {
    match fleets.get_mut(id) {
        Some(fleet) if fleet.owner == faction => Ok(fleet),
        Some(_) => Err(PlayerCommandError::BelongsToSomeoneElse),
        None => Err(PlayerCommandError::FleetDoesNotExist(id)),
    }
}

fn join_fleet(
    message: &IssuedPlayerCommand,
    fleet: FleetId,
    ships: &[PersistentShipId],
    permissions: &Permissions,
    commands: &mut Commands,
    writers: &mut InternalMessageWriters,
) {
    for ship in ships {
        match permissions.ship(message.faction, *ship) {
            Ok(entity) => {
                commands.entity(entity.into()).remove::<Retreat>();
                writers.change_role.write(ChangeRoleCommand {
                    entity,
                    role: ShipRole::Fleet(fleet),
                    cancel_tasks: true,
                });
            }
            Err(error) => warn_about_ignored_command(message, error),
        }
    }
}

fn check_name(name: &str) -> Result<(), PlayerCommandError> {
    match name.trim() {
        "" => Err(PlayerCommandError::NoName),
        _ => Ok(()),
    }
}

fn check_module(
    module: &ConstructableModuleId,
    modules: &ConstructableModules,
) -> Result<(), PlayerCommandError> {
    match modules.get(module) {
        Some(_) => Ok(()),
        None => Err(PlayerCommandError::UnknownModule(*module)),
    }
}

#[derive(SystemParam)]
pub(crate) struct StationSpawner<'w, 's> {
    commands: Commands<'w, 's>,
    sectors_with_celestials: Query<'w, 's, &'static SectorWithCelestials>,
    station_ids: ResMut<'w, StationIdMap>,
    construction_site_ids: ResMut<'w, ConstructionSiteIdMap>,
    next_ids: ResMut<'w, NextPersistentIds>,
    modules: ConstructableModules<'w>,
    stock_planner: StockPlanner<'w>,
    simulation_time: Res<'w, SimulationTime>,
}

/// Everyone is allowed to build new stations in their own sectors, as long as there's enough space for them and no asteroids.
pub(crate) fn place_stations(
    mut messages: MessageReader<IssuedPlayerCommand>,
    positions: ConstructionSitePositions,
    sector_ids: Res<SectorIdMap>,
    mut spawner: StationSpawner,
    mut placed_events: MessageWriter<StationWasPlacedEvent>,
) {
    // Stations don't exist until this system is done
    let mut new_stations = Vec::<LocalHexPosition>::new();

    for message in messages.read() {
        let PlayerCommand::PlaceStation { position, name } = &message.command else {
            continue;
        };
        if let Err(error) = check_name(name) {
            warn_about_ignored_command(message, error);
            continue;
        }

        let conflicts: Vec<_> = new_stations
            .iter()
            .filter(|x| x.sector == position.sector)
            .map(|x| Obstacle::new(x.local_position, &SelectableEntity::Station))
            .filter(|x| x.is_too_close_to(position.local_position))
            .collect();
        let result = match positions.validate(message.faction, position) {
            Ok(()) if !conflicts.is_empty() => {
                Err(ConstructionSitePositionError::TooCloseTo(conflicts))
            }
            result => result,
        };
        if let Err(error) = result {
            warn_about_ignored_command(message, PlayerCommandError::InvalidPosition(error));
            continue;
        }

        new_stations.push(position.clone());
        let id = spawner.next_ids.station();
        spawn_station(
            &mut spawner.commands,
            &spawner.sectors_with_celestials,
            &mut spawner.station_ids,
            &mut spawner.construction_site_ids,
            &spawner.stock_planner,
            &spawner.modules,
            &spawner.simulation_time,
            StationSpawnData::new(
                id,
                name,
                message.faction,
                position.to_sector_position(&sector_ids),
            ),
        );
        placed_events.write(StationWasPlacedEvent {
            station: id,
            faction: message.faction,
            position: position.clone(),
        });
    }
}

/// Everyone is allowed to settle on free planets in their own sectors.
pub(crate) fn found_colonies(
    mut messages: MessageReader<IssuedPlayerCommand>,
    free_planets: FreePlanets,
    planet_ids: Res<CelestialIdMap>,
    planets: Query<(
        &Name,
        &SectorPosition,
        Option<&ConstantOrbit>,
        &PlanetSurface,
    )>,
    mut spawner: StationSpawner,
) {
    // Colonies don't exist until this system is done
    let mut new_colonies = Vec::<PersistentCelestialId>::new();

    for message in messages.read() {
        let PlayerCommand::FoundColony { planet: id } = &message.command else {
            continue;
        };
        let Some((planet, (name, position, orbit, surface))) = planet_ids
            .get_entity(id)
            .and_then(|x| Some((*x, planets.get((*x).into()).ok()?)))
        else {
            let error = PlayerCommandError::TargetDoesNotExist((*id).into());
            warn_about_ignored_command(message, error);
            continue;
        };
        let result = match new_colonies.contains(id) {
            true => Err(FoundingError::AlreadyTaken),
            false => free_planets.check(message.faction, planet.into()),
        };
        if let Err(error) = result {
            warn_about_ignored_command(message, PlayerCommandError::InvalidPlanet(error));
            continue;
        }

        new_colonies.push(*id);
        let climate = surface.climate().id();
        let site = ConstructionSiteSpawnData::for_new_colony(
            &mut spawner.next_ids,
            climate,
            &spawner.modules,
            &spawner.stock_planner.items,
        );
        let id = spawner.next_ids.station();
        let data = StationSpawnData {
            colony: Some(ColonySpawnData { planet, climate }),
            orbit: orbit.map(|x| OrbitSaveData {
                radius: x.radius(),
                start_angle: x.start_angle(),
                is_locked: x.is_locked(),
            }),
            construction_site: Some(site),
            ..StationSpawnData::new(id, name.as_str(), message.faction, *position)
        };
        spawn_station(
            &mut spawner.commands,
            &spawner.sectors_with_celestials,
            &mut spawner.station_ids,
            &mut spawner.construction_site_ids,
            &spawner.stock_planner,
            &spawner.modules,
            &spawner.simulation_time,
            data,
        );
    }
}

/// There aren't any ticks whilst the game is paused, so this can't be part of the simulation.
pub(crate) fn set_paused(
    mut messages: MessageReader<IssuedPlayerCommand>,
    mut next_state: ResMut<NextState<SimulationState>>,
    mut time: ResMut<Time<Virtual>>,
) {
    for message in messages.read() {
        match message.command {
            PlayerCommand::SetPaused(true) => {
                time.pause();
                next_state.set(SimulationState::Paused);
            }
            PlayerCommand::SetPaused(false) => {
                time.unpause();
                next_state.set(SimulationState::Running);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::{PlayerCommandsPlugin, RequestedTask};
    use bevy::prelude::Component;
    use bevy::prelude::{App, State, Vec2, With};
    use common::commands::GeneratorUpgradeChange;
    use common::commands::TaskInsertionMode;
    use common::components::Guns;
    use common::components::celestials::{Celestial, GasGiant, Planet, Star};
    use common::components::task_kind::TaskKind;
    use common::components::task_queue::TaskQueue;
    use common::components::{
        CargoCrate, ConstructionSite, Generator, IsDocked, OnPlanet, Ship, Station, Workforce,
    };
    use common::components::{IconImage, IconSign, ShipIcon, StationIcon, SubIcon};
    use common::constants;
    use common::session_data::ship_configs::{
        MOCK_MINING_SHIP_CONFIG_ID, MOCK_TRANSPORT_SHIP_CONFIG_ID, ShipDesign,
    };
    use common::session_data::{FleetOrder, FleetSupplies, Wars};
    use common::simulation_time::SimulationTimestamp;
    use common::types::celestial_mass::{CelestialMass, SolarMass};
    use common::types::entity_id_map::{GateIdMap, GeneratorIdMap, ShipIdMap};
    use common::types::local_hex_position::LocalHexPosition;
    use common::types::persistent_entity_id::ComponentWithPersistentId;
    use common::types::sector_size::SectorSize;
    use common::types::ship_role::ShipRole;
    use game_data::GeneratorUpgradeId;
    use game_data::SPACEPORT_ID;
    use game_data::{
        COPPER_ORE_ITEM_ID, CRYSTAL_ORE_ITEM_ID, DOCKING_MODULE_T0_ID, IRON_ORE_ITEM_ID,
        MEAL_ITEM_ID, ORE_MINING_LASER_ID, PlanetBuildingId, ProductionModuleId,
        SHIP_HULL_MINER_ID, SHIPYARD_MODULE_T0_ID, SILICA_PRODUCTION_MODULE_T0_ID,
        SOLAR_PANELS_MODULE_T0_ID, STORAGE_MODULE_T0_ID, ShipHullId, ShipModuleId, TOOL_ITEM_ID,
    };
    use hexx::Hex;
    use persistence::data::{CelestialKindSaveData, ShipBehaviorSaveData};
    use rstest::rstest;
    use ship_ai::ShipAiPlugin;
    use simulation::plugin::SimulationPlugin;
    use std::collections::{BTreeMap, BTreeSet};
    use std::num::NonZeroU32;
    use test_utils::helpers::*;
    use test_utils::test_app::{
        FIGHTER_SHIP_CONFIG_ID, TestApp, add_ship_template, use_mock_ship_templates,
    };
    use universe_builder::celestial_builder::SectorCelestialBuilder;
    use universe_builder::sector_builder::SectorAsteroidBuilder;

    const MODULE: ConstructableModuleId =
        ConstructableModuleId::ProductionModule(SILICA_PRODUCTION_MODULE_T0_ID);

    /// There's one of these inside the station.
    const SHIPYARD: ConstructableModuleId =
        ConstructableModuleId::ShipyardModule(SHIPYARD_MODULE_T0_ID);

    const MINER: ShipTemplateId = MOCK_MINING_SHIP_CONFIG_ID.id;

    /// There's a star in its center.
    const STAR_SECTOR: Hex = Hex::new(0, 1);

    /// Its generator is dormant.
    const NEUTRAL_SECTOR: Hex = Hex::new(1, 1);
    const ASTEROID_SECTOR: Hex = Hex::new(3, 0);
    const SMALL_SECTOR: Hex = Hex::new(5, 0);
    const LARGE_SECTOR: Hex = Hex::new(8, 0);
    const LARGE_STAR_SECTOR: Hex = Hex::new(0, 5);

    /// There's nothing in there, apart from a planet and a gas giant.
    const PLANET_SECTOR: Hex = Hex::new(0, -3);
    /// Same as [PLANET_SECTOR], but its generator is dormant.
    const NEUTRAL_PLANET_SECTOR: Hex = Hex::new(0, -6);

    /// Within [LEFT_SECTOR].
    const GENERATOR_POSITION: Vec2 = Vec2::new(-300.0, 0.0);

    /// There's a ship and a station, both of which belong to the same player.
    struct TestUniverse {
        app: App,
        owner: PersistentFactionId,
        ship: PersistentShipId,
        station: PersistentStationId,
        /// They connect [LEFT_SECTOR] and [NEUTRAL_SECTOR].
        closed_gates: [PersistentGateId; 2],
    }

    impl TestUniverse {
        fn new() -> Self {
            let owner = PersistentFactionId::next();
            let mut universe = TestApp::default()
                .with_one_tick_per_update()
                .with_setup(|app| {
                    app.add_plugins((PlayerCommandsPlugin, SimulationPlugin, ShipAiPlugin));
                })
                .with_setup(move |app| use_mock_ship_templates(app, owner));
            let star = || {
                SectorCelestialBuilder::new(CelestialKindSaveData::Star, Vec2::ZERO)
                    .with_mass(CelestialMass::SolarMass(SolarMass::from_solar_mass(1, 0)))
            };
            let mut asteroids = SectorAsteroidBuilder::new();
            asteroids.asteroid_materials = vec![CRYSTAL_ORE_ITEM_ID, COPPER_ORE_ITEM_ID];
            universe
                .sectors
                .add(LEFT_SECTOR)
                .with_owner(owner)
                .with_generator_at(GENERATOR_POSITION);
            universe.sectors.add(RIGHT_SECTOR).with_owner(owner);
            universe
                .sectors
                .add(STAR_SECTOR)
                .with_owner(owner)
                .with_celestial(star());
            universe.sectors.add(NEUTRAL_SECTOR);
            universe
                .sectors
                .add(ASTEROID_SECTOR)
                .with_owner(owner)
                .with_asteroids(asteroids);
            for (sector, size) in [
                (SMALL_SECTOR, SectorSize::SMALLEST),
                (LARGE_SECTOR, SectorSize::LARGEST),
            ] {
                let sector = universe.sectors.add(sector);
                sector.with_owner(owner).with_size(size);
            }
            universe
                .sectors
                .add(LARGE_STAR_SECTOR)
                .with_owner(owner)
                .with_size(SectorSize::LARGEST)
                .with_celestial(star());
            for (coordinate, is_ours) in [(PLANET_SECTOR, true), (NEUTRAL_PLANET_SECTOR, false)] {
                let sector = universe.sectors.add(coordinate);
                if is_ours {
                    sector.with_owner(owner);
                }
                for (kind, distance) in [
                    (CelestialKindSaveData::Star, 0.0),
                    (
                        CelestialKindSaveData::Terrestrial {
                            ores: vec![IRON_ORE_ITEM_ID],
                        },
                        200.0,
                    ),
                    (CelestialKindSaveData::GasGiant { resources: vec![] }, 400.0),
                ] {
                    let position = Vec2::new(distance, 0.0);
                    sector.with_celestial(SectorCelestialBuilder::new(kind, position));
                }
            }
            let closed_gates = universe.gate_pairs.add_closed(
                left(300.0, 0.0),
                LocalHexPosition::new(NEUTRAL_SECTOR, Vec2::new(-300.0, 0.0)),
                [(IRON_ORE_ITEM_ID, 10)],
            );
            let closed_gates = [closed_gates.from.id, closed_gates.to.id];

            universe
                .stations
                .add(left(0.0, 0.0), "Station", owner)
                .with_basic_modules()
                .with_shipyard(1, SHIPYARD_MODULE_T0_ID);
            universe.ships.add(
                MOCK_TRANSPORT_SHIP_CONFIG_ID,
                left(100.0, 0.0),
                0.0,
                "Ship",
                ShipBehaviorSaveData::HoldPosition,
                owner,
            );

            let mut app = universe.build();
            let ship = find_by_name(&mut app, "Ship");
            let station = find_by_name(&mut app, "Station");
            Self {
                ship: get::<Ship>(&app, ship).id(),
                station: get::<Station>(&app, station).id(),
                closed_gates,
                owner,
                app,
            }
        }

        fn send(&mut self, faction: PersistentFactionId, command: PlayerCommand) {
            self.app
                .world_mut()
                .write_message(IssuedPlayerCommand { faction, command });
        }

        fn execute(&mut self, faction: PersistentFactionId, command: PlayerCommand) {
            self.send(faction, command);
            self.app.update();
        }

        fn ship_entity(&self) -> Option<Entity> {
            let ships = self.app.world().resource::<ShipIdMap>();
            ships.get_entity(&self.ship).map(|x| (*x).into())
        }

        fn cancel_task(&self, position: usize) -> PlayerCommand {
            PlayerCommand::CancelTask {
                ship: self.ship,
                task: task_id(&self.app, self.ship_entity().unwrap(), position).unwrap(),
            }
        }

        fn waypoint(&self, position: usize) -> Waypoint {
            Waypoint {
                ship: self.ship,
                task: task_id(&self.app, self.ship_entity().unwrap(), position).unwrap(),
            }
        }

        fn waypoint_positions(&self) -> Option<Vec<Vec2>> {
            let queue = self.app.world().get::<TaskQueue>(self.ship_entity()?)?;
            let positions = queue.kinds().filter_map(|x| match x {
                TaskKind::MoveToPosition { data } => Some(data.sector_position.local_position),
                _ => None,
            });
            Some(positions.collect())
        }

        fn planned_tasks(&self) -> Option<Vec<&'static str>> {
            let queue = self.app.world().get::<TaskQueue>(self.ship_entity()?)?;
            Some(queue.kinds().map(|x| x.name()).collect())
        }

        fn supply_workforce(&self, item: ItemId, is_enabled: bool) -> PlayerCommand {
            PlayerCommand::SupplyWorkforce {
                station: self.station,
                item,
                is_enabled,
            }
        }

        fn declined_supplies(&self) -> BTreeSet<ItemId> {
            let stations = self.app.world().resource::<StationIdMap>();
            let station = (*stations.get_entity(&self.station).unwrap()).into();
            get::<Workforce>(&self.app, station)
                .declined_supplies
                .clone()
        }

        /// How many there are of all kinds.
        fn upgrades(&self, sector: Hex) -> u32 {
            let ids = self.app.world().resource::<GeneratorIdMap>();
            let generator = *ids.get_entity(&sector).unwrap();
            let generator = get::<Generator>(&self.app, generator.into());
            generator.upgrades.amount()
        }

        fn suppliers(&self, sector: Hex) -> Vec<PersistentFactionId> {
            let generators = self.app.world().resource::<GeneratorIdMap>();
            let generator = (*generators.get_entity(&sector).unwrap()).into();
            let suppliers = &get::<Generator>(&self.app, generator).suppliers;
            suppliers.iter().copied().collect()
        }

        fn gate_entity(&self, gate: PersistentGateId) -> Entity {
            let gates = self.app.world().resource::<GateIdMap>();
            (*gates.get_entity(&gate).unwrap()).into()
        }

        fn gate_suppliers(&self, gate: PersistentGateId) -> Vec<PersistentFactionId> {
            let gate = get::<ClosedGate>(&self.app, self.gate_entity(gate));
            gate.suppliers.iter().copied().collect()
        }

        fn is_closed(&self, gate: PersistentGateId) -> bool {
            let gate = self.app.world().entity(self.gate_entity(gate));
            gate.contains::<ClosedGate>()
        }

        fn role(&self) -> Option<ShipRole> {
            self.ship_entity().map(|x| role_of(&self.app, x))
        }

        fn change_role(&self, role: ShipRole) -> PlayerCommand {
            PlayerCommand::ChangeRole {
                ship: self.ship,
                role,
                cancel_tasks: false,
            }
        }

        fn order_ships(&self, template: ShipTemplateId) -> PlayerCommand {
            PlayerCommand::ChangeShipOrders {
                station: self.station,
                change: ShipOrderChange::Add {
                    template,
                    amount: NonZeroU32::new(3).unwrap(),
                },
            }
        }

        /// Everything this faction is able to order.
        fn templates_of(&self, faction: PersistentFactionId) -> Vec<(ShipTemplateId, ShipDesign)> {
            let templates = self.app.world().resource::<ShipConfigurationManifest>();
            let templates = templates.available_to(faction).into_iter();
            templates
                .map(|(id, template)| (id, template.latest().design.clone()))
                .collect()
        }

        /// How many ships were ordered, but aren't under construction yet.
        fn queued_ships(&mut self) -> u32 {
            let world = self.app.world_mut();
            let mut shipyards = world.query::<&Shipyard>();
            let orders = shipyards.iter(world).flat_map(|x| &x.queue);
            orders.map(|x| x.amount.get()).sum()
        }

        fn stations_and_modules(&mut self) -> (usize, usize) {
            let world = self.app.world_mut();
            let modules = world
                .query::<&ConstructionSite>()
                .iter(world)
                .map(|x| x.build_order.len())
                .sum();
            (count::<With<Station>>(&mut self.app), modules)
        }

        /// All the modules of [Self::station].
        fn modules(&self) -> ModuleCounts {
            let stations = self.app.world().resource::<StationIdMap>();
            let station = Entity::from(*stations.get_entity(&self.station).unwrap());
            let station = self.app.world().entity(station);
            ModuleCounts::new(
                station.get().unwrap(),
                station.get::<ProductionFacility>(),
                station.get::<Shipyard>(),
            )
        }

        fn entity_of(&self, station: PersistentStationId) -> Entity {
            let stations = self.app.world().resource::<StationIdMap>();
            (*stations.get_entity(&station).unwrap()).into()
        }

        /// It's called "New Station", so there should only be one of them.
        fn place_station(&mut self, position: LocalHexPosition) -> PersistentStationId {
            self.execute(self.owner, place_station(position));
            let station = find_by_name(&mut self.app, "New Station");
            get::<Station>(&self.app, station).id
        }

        fn change_modules(&self, amounts: &[(ConstructableModuleId, u32)]) -> PlayerCommand {
            change_modules(self.station, amounts)
        }

        fn is_paused(&self) -> bool {
            let state = self.app.world().resource::<State<SimulationState>>();
            state.get() == &SimulationState::Paused
        }
    }

    fn move_somewhere(ships: Vec<PersistentShipId>) -> PlayerCommand {
        PlayerCommand::GiveTask {
            ships,
            task: RequestedTask::MoveToPosition {
                position: left(300.0, 0.0),
            },
            insertion_mode: TaskInsertionMode::Append,
        }
    }

    fn move_waypoints(waypoints: Vec<Waypoint>, position: LocalHexPosition) -> PlayerCommand {
        PlayerCommand::MoveWaypoints {
            waypoints,
            position,
        }
    }

    fn change_modules(
        station: PersistentStationId,
        amounts: &[(ConstructableModuleId, u32)],
    ) -> PlayerCommand {
        PlayerCommand::ChangeModules {
            station,
            changes: ModuleChanges {
                amounts: amounts.iter().copied().collect(),
                build_order: Vec::new(),
                cancelled: Default::default(),
            },
        }
    }

    fn place_station(position: LocalHexPosition) -> PlayerCommand {
        PlayerCommand::PlaceStation {
            position,
            name: "New Station".to_string(),
        }
    }

    /// Ships that are able to mine, and nothing else.
    fn digger(role: impl Into<DefaultShipRole>) -> ShipDesign {
        ShipDesign {
            name: "Digger".to_string(),
            hull: SHIP_HULL_MINER_ID,
            modules: vec![Some(ORE_MINING_LASER_ID)],
            ammunition: 0,
            icon: ShipIcon::default(),
            role: role.into(),
        }
    }

    fn create_template(design: ShipDesign) -> PlayerCommand {
        PlayerCommand::ChangeShipTemplate(ShipTemplateChange::Create(design))
    }

    fn update_template(template: ShipTemplateId, design: ShipDesign) -> PlayerCommand {
        PlayerCommand::ChangeShipTemplate(ShipTemplateChange::Update { template, design })
    }

    fn delete_template(template: ShipTemplateId) -> PlayerCommand {
        PlayerCommand::ChangeShipTemplate(ShipTemplateChange::Delete(template))
    }

    /// Nobody should be able to do any of this with things that belong to someone else.
    #[rstest]
    #[case::give_task(|x: &TestUniverse| move_somewhere(vec![x.ship]))]
    #[case::cancel_active_task(|x: &TestUniverse| x.cancel_task(0))]
    #[case::cancel_queued_task(|x: &TestUniverse| x.cancel_task(1))]
    #[case::move_waypoint(|x: &TestUniverse| move_waypoints(vec![x.waypoint(0)], left(200.0, 0.0)))]
    #[case::remove_waypoint(|x: &TestUniverse| PlayerCommand::RemoveWaypoints {
        waypoints: vec![x.waypoint(1)],
    })]
    #[case::change_role(|x: &TestUniverse| x.change_role(ShipRole::Trade))]
    #[case::assign_ship(|x: &TestUniverse| x.change_role(sell_for(x.station)))]
    #[case::build_module(|x: &TestUniverse| x.change_modules(&[(MODULE, 1)]))]
    #[case::tear_down_module(|x: &TestUniverse| x.change_modules(&[(SHIPYARD, 0)]))]
    #[case::order_ships(|x: &TestUniverse| x.order_ships(MINER))]
    #[case::supply_workforce(|x: &TestUniverse| x.supply_workforce(MEAL_ITEM_ID, false))]
    #[case::update_ship_template(|_: &TestUniverse| update_template(MINER, digger(ShipRole::Trade)))]
    #[case::delete_ship_template(|_: &TestUniverse| delete_template(MINER))]
    #[case::jettison_cargo(|x: &TestUniverse| PlayerCommand::JettisonCargo { ship: x.ship })]
    #[case::destroy_ship(|x: &TestUniverse| PlayerCommand::DestroyShip { ship: x.ship })]
    fn only_owners_are_allowed_to_do_this(
        #[case] create_command: impl Fn(&TestUniverse) -> PlayerCommand,
    ) {
        let mut universe = TestUniverse::new();
        for _ in 0..2 {
            universe.execute(universe.owner, move_somewhere(vec![universe.ship]));
        }
        let state = |universe: &mut TestUniverse| {
            (
                universe.waypoint_positions(),
                universe.role(),
                universe.stations_and_modules(),
                universe.modules(),
                universe.queued_ships(),
                universe.declined_supplies(),
                universe.templates_of(universe.owner),
            )
        };
        let before = state(&mut universe);
        assert_eq!(2, before.0.as_ref().unwrap().len());

        let command = create_command(&universe);
        universe.execute(PersistentFactionId::next(), command.clone());
        assert_eq!(before, state(&mut universe));

        universe.execute(universe.owner, command);
        assert_ne!(before, state(&mut universe));
    }

    #[test]
    fn only_ships_in_space_are_able_to_jettison_their_cargo() {
        let mut universe = TestUniverse::new();
        let owner = universe.owner;
        let ship = universe.ship_entity().unwrap();
        give(&mut universe.app, ship, IRON_ORE_ITEM_ID, 3);
        let missing_ship = PersistentShipId::next();
        universe.execute(owner, PlayerCommand::JettisonCargo { ship: missing_ship });

        let dock = PlayerCommand::GiveTask {
            ships: vec![universe.ship],
            task: RequestedTask::DockAtEntity {
                target: universe.station.into(),
            },
            insertion_mode: TaskInsertionMode::Append,
        };
        universe.execute(owner, dock);
        run_until(&mut universe.app, 1000, "the ship to dock", |app| {
            is_idle(app, ship)
        });
        let jettison = PlayerCommand::JettisonCargo {
            ship: universe.ship,
        };
        universe.execute(owner, jettison.clone());
        assert_eq!(0, count::<With<CargoCrate>>(&mut universe.app));
        assert_eq!(3, stored(&universe.app, ship, IRON_ORE_ITEM_ID));

        universe.execute(owner, move_somewhere(vec![universe.ship]));
        run_until(&mut universe.app, 1000, "the ship to leave", |app| {
            app.world().get::<IsDocked>(ship).is_none() && is_idle(app, ship)
        });
        universe.execute(owner, jettison);
        assert_eq!(0, stored(&universe.app, ship, IRON_ORE_ITEM_ID));
        let cargo_crate = single::<CargoCrate>(&mut universe.app);
        assert_eq!(3, stored(&universe.app, cargo_crate, IRON_ORE_ITEM_ID));
    }

    #[test]
    fn ships_which_do_not_exist_anymore_do_not_affect_the_others() {
        let mut universe = TestUniverse::new();
        let missing_ship = PersistentShipId::next();
        universe.execute(
            universe.owner,
            move_somewhere(vec![missing_ship, universe.ship]),
        );
        assert_eq!(Some(vec!["MoveToPosition"]), universe.planned_tasks());
    }

    /// Everything else inside the same command should still work.
    #[test]
    fn missing_ships_and_tasks_do_not_affect_other_waypoints() {
        let mut universe = TestUniverse::new();
        for _ in 0..2 {
            universe.execute(universe.owner, move_somewhere(vec![universe.ship]));
        }
        let waypoint = universe.waypoint(1);
        let missing_ship = Waypoint {
            ship: PersistentShipId::next(),
            ..waypoint
        };
        let mut next_ids = universe.app.world_mut().resource_mut::<NextPersistentIds>();
        let missing_task = Waypoint {
            task: next_ids.task(),
            ..waypoint
        };
        let waypoints = vec![missing_ship, missing_task, waypoint];

        let command = move_waypoints(waypoints.clone(), left(0.0, 200.0));
        universe.execute(universe.owner, command);
        let expected = vec![Vec2::new(300.0, 0.0), Vec2::new(0.0, 200.0)];
        assert_eq!(Some(expected), universe.waypoint_positions());

        universe.execute(universe.owner, PlayerCommand::RemoveWaypoints { waypoints });
        let expected = vec![Vec2::new(300.0, 0.0)];
        assert_eq!(Some(expected), universe.waypoint_positions());
    }

    #[rstest]
    #[case::outside_of_the_sector(left(constants::SECTOR_SIZE * 10.0, 0.0))]
    #[case::missing_sector(LocalHexPosition::new(Hex::new(5, 5), Vec2::ZERO))]
    #[case::not_a_position(left(f32::NAN, f32::NAN))]
    fn waypoints_can_not_be_everywhere(#[case] position: LocalHexPosition) {
        let mut universe = TestUniverse::new();
        universe.execute(universe.owner, move_somewhere(vec![universe.ship]));
        let before = universe.waypoint_positions();

        let command = move_waypoints(vec![universe.waypoint(0)], position);
        universe.execute(universe.owner, command);
        assert_eq!(before, universe.waypoint_positions());
    }

    fn sell_for(station: PersistentStationId) -> ShipRole {
        ShipRole::AssignedTrade(TradeAssignment::Seller { station })
    }

    fn supply_generator(sector: Hex) -> ShipRole {
        ShipRole::AssignedTrade(TradeAssignment::Supplier {
            building: SuppliedBuilding::Generator(sector),
            at_any_price: true,
        })
    }

    #[test]
    fn ships_only_work_for_our_own_buildings() {
        let mut universe = TestUniverse::new();
        let us = universe.owner;
        let assign = |universe: &mut TestUniverse, role: ShipRole| {
            universe.execute(us, universe.change_role(ShipRole::HoldPosition));
            universe.execute(us, universe.change_role(role));
            universe.role() == Some(role)
        };
        let station = sell_for(universe.station);
        let [generator, dormant] = [LEFT_SECTOR, NEUTRAL_SECTOR].map(supply_generator);
        for role in [station, generator, dormant] {
            assert!(assign(&mut universe, role), "{role:?}");
        }
        for role in [
            sell_for(PersistentStationId::next()),
            supply_generator(Hex::new(50, 50)),
        ] {
            assert!(!assign(&mut universe, role), "{role:?}");
        }

        // Somebody else is faster
        let faction_id = PersistentFactionId::next();
        let world = universe.app.world_mut();
        let station_entity = *world
            .resource::<StationIdMap>()
            .get_entity(&universe.station)
            .unwrap();
        let generator_entity = *world
            .resource::<GeneratorIdMap>()
            .get_entity(&NEUTRAL_SECTOR)
            .unwrap();
        for entity in [Entity::from(station_entity), generator_entity.into()] {
            world.entity_mut(entity).insert(Owner { faction_id });
        }
        // Otherwise, it's going to be dormant again right away
        give(
            &mut universe.app,
            generator_entity.into(),
            game_data::ENERGY_CELL_ITEM_ID,
            10,
        );
        for role in [station, dormant] {
            assert!(!assign(&mut universe, role), "{role:?}");
        }
    }

    /// It would be a transporter without any mining equipment.
    #[test]
    fn ships_ignore_roles_that_do_not_make_sense() {
        let mut universe = TestUniverse::new();
        for item in [IRON_ORE_ITEM_ID, ItemId::from_name("unknown")] {
            let command = universe.change_role(ShipRole::MineAsteroids { ore: item });
            universe.execute(universe.owner, command);
            assert_eq!(Some(ShipRole::HoldPosition), universe.role());
        }
    }

    #[test]
    fn tasks_can_be_cancelled_together_with_the_role() {
        let mut universe = TestUniverse::new();
        universe.execute(universe.owner, move_somewhere(vec![universe.ship]));
        for (cancel_tasks, expected) in [(false, vec!["MoveToPosition"]), (true, vec![])] {
            let command = PlayerCommand::ChangeRole {
                ship: universe.ship,
                role: ShipRole::HoldPosition,
                cancel_tasks,
            };
            universe.execute(universe.owner, command);
            assert_eq!(Some(expected), universe.planned_tasks());
        }
    }

    /// Otherwise, the ship would only do what it's told once it's done with taking care of itself.
    #[rstest]
    #[case::task(|x: &TestUniverse| move_somewhere(vec![x.ship]), false)]
    #[case::role(|x: &TestUniverse| x.change_role(ShipRole::Trade), false)]
    #[case::cancelled_task(|x: &TestUniverse| x.cancel_task(0), false)]
    #[case::something_else(|_: &TestUniverse| place_station(left(0.0, 300.0)), true)]
    fn orders_end_a_retreat(
        #[case] create_command: impl Fn(&TestUniverse) -> PlayerCommand,
        #[case] expected: bool,
    ) {
        let mut universe = TestUniverse::new();
        universe.execute(universe.owner, move_somewhere(vec![universe.ship]));
        let ship = universe.ship_entity().unwrap();
        let retreat = Retreat {
            from: *get(&universe.app, ship),
            next_update: SimulationTimestamp::MAX,
            is_complete_resupply: false,
        };
        universe.app.world_mut().entity_mut(ship).insert(retreat);

        let command = create_command(&universe);
        universe.execute(PersistentFactionId::next(), command.clone());
        assert!(universe.app.world().get::<Retreat>(ship).is_some());
        universe.execute(universe.owner, command);
        let is_retreating = universe.app.world().get::<Retreat>(ship).is_some();
        assert_eq!(expected, is_retreating);
    }

    #[test]
    fn new_stations_belong_to_whoever_placed_them() {
        let mut universe = TestUniverse::new();
        universe.execute(universe.owner, place_station(left(0.0, 300.0)));

        let station = find_by_name(&mut universe.app, "New Station");
        let owner = get::<Owner>(&universe.app, station);
        assert_eq!(universe.owner, owner.faction_id);
        assert_eq!((2, 0), universe.stations_and_modules());
    }

    #[test]
    fn owners_decide_what_their_workers_get() {
        let mut universe = TestUniverse::new();
        let owner = universe.owner;
        assert!(universe.declined_supplies().is_empty());

        universe.execute(owner, universe.supply_workforce(MEAL_ITEM_ID, false));
        universe.execute(owner, universe.supply_workforce(TOOL_ITEM_ID, false));
        assert_eq!(
            BTreeSet::from([MEAL_ITEM_ID, TOOL_ITEM_ID]),
            universe.declined_supplies()
        );
        universe.execute(owner, universe.supply_workforce(TOOL_ITEM_ID, true));
        assert_eq!(BTreeSet::from([MEAL_ITEM_ID]), universe.declined_supplies());
    }

    #[rstest]
    #[case::ore(IRON_ORE_ITEM_ID)]
    #[case::missing(ItemId::from_name("missing"))]
    fn workers_do_not_want_everything(#[case] item: ItemId) {
        let mut universe = TestUniverse::new();
        universe.execute(universe.owner, universe.supply_workforce(item, false));
        assert!(universe.declined_supplies().is_empty());
    }

    /// Everyone may decide on their own whether they want to claim a neutral sector.
    #[test]
    fn only_owners_decide_who_supplies_their_generators() {
        let mut universe = TestUniverse::new();
        let someone_else = PersistentFactionId::next();
        let owner = universe.owner;
        let supply = |sector, is_enabled| PlayerCommand::SupplyGenerator { sector, is_enabled };

        assert_eq!(vec![owner], universe.suppliers(LEFT_SECTOR));
        universe.execute(someone_else, supply(LEFT_SECTOR, true));
        universe.execute(someone_else, supply(LEFT_SECTOR, false));
        assert_eq!(vec![owner], universe.suppliers(LEFT_SECTOR));
        universe.execute(owner, supply(LEFT_SECTOR, false));
        assert!(universe.suppliers(LEFT_SECTOR).is_empty());
        universe.execute(owner, supply(LEFT_SECTOR, true));
        assert_eq!(vec![owner], universe.suppliers(LEFT_SECTOR));

        assert!(universe.suppliers(NEUTRAL_SECTOR).is_empty());
        for faction in [owner, someone_else] {
            universe.execute(faction, supply(NEUTRAL_SECTOR, true));
        }
        assert_eq!(2, universe.suppliers(NEUTRAL_SECTOR).len());
        universe.execute(owner, supply(NEUTRAL_SECTOR, false));
        assert_eq!(vec![someone_else], universe.suppliers(NEUTRAL_SECTOR));

        // There's no such sector
        universe.execute(owner, supply(Hex::new(5, 5), true));
    }

    /// Unlike with energy cells, there's nothing to decide for anyone else in a neutral sector.
    #[test]
    fn only_owners_change_the_upgrades_of_their_generator() {
        let mut universe = TestUniverse::new();
        let owner = universe.owner;
        let add = |sector| change_upgrades(sector, add_upgrade("slipstream", None));
        let remove = |sector| change_upgrades(sector, remove_upgrade("slipstream"));

        universe.execute(PersistentFactionId::next(), add(LEFT_SECTOR));
        universe.execute(owner, add(NEUTRAL_SECTOR));
        for sector in [LEFT_SECTOR, NEUTRAL_SECTOR] {
            assert_eq!(0, universe.upgrades(sector));
        }
        universe.execute(owner, add(LEFT_SECTOR));
        assert_eq!(1, universe.upgrades(LEFT_SECTOR));
        universe.execute(PersistentFactionId::next(), remove(LEFT_SECTOR));
        assert_eq!(1, universe.upgrades(LEFT_SECTOR));
        universe.execute(owner, remove(LEFT_SECTOR));
        assert_eq!(0, universe.upgrades(LEFT_SECTOR));

        // There's nothing left, and there's no such sector
        universe.execute(owner, remove(LEFT_SECTOR));
        universe.execute(owner, add(Hex::new(50, 50)));
        universe.execute(owner, remove(Hex::new(50, 50)));
    }

    /// Each of them has to be possible on its own, after all the previous ones were added.
    #[rstest]
    #[case::stacked(LEFT_SECTOR, &[("slipstream", None); 4], 3)]
    #[case::only_once(LEFT_SECTOR, &[("deep_storage", None); 2], 1)]
    #[case::three_are_enough(
        LEFT_SECTOR,
        &[("slipstream", None), ("overdrive", None), ("deep_storage", None), ("docking_control", None)],
        3
    )]
    #[case::unknown(LEFT_SECTOR, &[("free_energy", None)], 0)]
    #[case::no_star(LEFT_SECTOR, &[("orbital_lock", None)], 0)]
    #[case::no_asteroids(STAR_SECTOR, &[("asteroid_deflector", None), ("rich_veins", None)], 0)]
    #[case::star(STAR_SECTOR, &[("orbital_lock", None), ("planetary_engineering", None)], 2)]
    #[case::asteroids_are_gone(
        ASTEROID_SECTOR,
        &[("asteroid_deflector", None), ("rich_veins", None), ("transmutation", Some(CRYSTAL_ORE_ITEM_ID))],
        1
    )]
    #[case::asteroids_are_needed(ASTEROID_SECTOR, &[("rich_veins", None), ("asteroid_deflector", None)], 1)]
    #[case::ore(ASTEROID_SECTOR, &[("transmutation", Some(CRYSTAL_ORE_ITEM_ID)); 2], 2)]
    #[case::without_ore(ASTEROID_SECTOR, &[("transmutation", None)], 0)]
    #[case::ore_from_somewhere_else(ASTEROID_SECTOR, &[("transmutation", Some(MEAL_ITEM_ID))], 0)]
    #[case::another_ore(
        ASTEROID_SECTOR,
        &[("transmutation", Some(CRYSTAL_ORE_ITEM_ID)), ("transmutation", Some(COPPER_ORE_ITEM_ID))],
        1
    )]
    #[case::useless_ore(ASTEROID_SECTOR, &[("rich_veins", Some(CRYSTAL_ORE_ITEM_ID))], 0)]
    fn upgrades_have_to_fit(
        #[case] sector: Hex,
        #[case] upgrades: &[(&str, Option<ItemId>)],
        #[case] expected: u32,
        #[values(true, false)] in_the_same_tick: bool,
    ) {
        let mut universe = TestUniverse::new();
        for (name, ore) in upgrades {
            let command = change_upgrades(sector, add_upgrade(name, *ore));
            if in_the_same_tick {
                let faction = universe.owner;
                let world = universe.app.world_mut();
                world.write_message(IssuedPlayerCommand { faction, command });
            } else {
                universe.execute(universe.owner, command);
            }
        }
        run_ticks(&mut universe.app, 2);
        assert_eq!(expected, universe.upgrades(sector));
    }

    /// There's no space for the last one before the others are gone.
    #[rstest]
    #[case::full(LEFT_SECTOR, &[("slipstream", None); 3], "overdrive")]
    #[case::incompatible(ASTEROID_SECTOR, &[("rich_veins", None)], "asteroid_deflector")]
    fn upgrades_can_be_replaced_in_the_same_tick(
        #[case] sector: Hex,
        #[case] previous: &[(&str, Option<ItemId>)],
        #[case] next: &str,
    ) {
        let mut universe = TestUniverse::new();
        let faction = universe.owner;
        for (name, ore) in previous {
            universe.execute(faction, change_upgrades(sector, add_upgrade(name, *ore)));
        }
        for change in [remove_upgrade(previous[0].0), add_upgrade(next, None)] {
            let command = change_upgrades(sector, change);
            let world = universe.app.world_mut();
            world.write_message(IssuedPlayerCommand { faction, command });
        }
        run_ticks(&mut universe.app, 2);
        assert_eq!(previous.len() as u32, universe.upgrades(sector));
    }

    fn change_upgrades(sector: Hex, change: GeneratorUpgradeChange) -> PlayerCommand {
        PlayerCommand::ChangeGeneratorUpgrades { sector, change }
    }

    fn add_upgrade(name: &str, ore: Option<ItemId>) -> GeneratorUpgradeChange {
        let upgrade = GeneratorUpgradeId::from_name(name);
        GeneratorUpgradeChange::Add { upgrade, ore }
    }

    fn remove_upgrade(name: &str) -> GeneratorUpgradeChange {
        let upgrade = GeneratorUpgradeId::from_name(name);
        GeneratorUpgradeChange::Remove { upgrade }
    }

    /// Same as for generators, everyone may open gates in neutral sectors.
    #[test]
    fn only_owners_decide_who_supplies_their_gates() {
        let mut universe = TestUniverse::new();
        let someone_else = PersistentFactionId::next();
        let owner = universe.owner;
        let [ours, neutral] = universe.closed_gates;
        let supply = |gate, is_enabled| PlayerCommand::SupplyGate { gate, is_enabled };

        universe.execute(someone_else, supply(ours, true));
        assert!(universe.gate_suppliers(ours).is_empty());
        universe.execute(owner, supply(ours, true));
        universe.execute(someone_else, supply(ours, false));
        assert_eq!(vec![owner], universe.gate_suppliers(ours));
        assert!(universe.gate_suppliers(neutral).is_empty());

        for faction in [owner, someone_else] {
            universe.execute(faction, supply(neutral, true));
        }
        assert_eq!(2, universe.gate_suppliers(neutral).len());
        universe.execute(owner, supply(neutral, false));
        assert_eq!(vec![someone_else], universe.gate_suppliers(neutral));

        // There's no such gate
        universe.execute(owner, supply(PersistentGateId::next(), true));
    }

    #[test]
    fn gates_are_only_opened_once_everything_is_there() {
        let mut universe = TestUniverse::new();
        let someone_else = PersistentFactionId::next();
        let owner = universe.owner;
        let [ours, neutral] = universe.closed_gates;
        let open = |gate| PlayerCommand::OpenGate { gate };

        for amount in [0, 9] {
            let gate = universe.gate_entity(ours);
            give(&mut universe.app, gate, IRON_ORE_ITEM_ID, amount);
            universe.execute(owner, open(ours));
            assert!(universe.is_closed(ours));
        }
        let gate = universe.gate_entity(ours);
        give(&mut universe.app, gate, IRON_ORE_ITEM_ID, 1);
        universe.execute(someone_else, open(ours));
        universe.execute(owner, open(neutral));
        assert!(universe.is_closed(ours));

        universe.execute(owner, open(ours));
        assert!(!universe.is_closed(ours) && !universe.is_closed(neutral));

        // It's too late for these ones, and there's no such gate
        universe.execute(owner, open(neutral));
        universe.execute(owner, open(PersistentGateId::next()));
        let supply = |gate| PlayerCommand::SupplyGate {
            gate,
            is_enabled: true,
        };
        universe.execute(owner, supply(ours));
        assert!(!universe.is_closed(ours));
    }

    #[test]
    fn everyone_may_open_gates_in_neutral_sectors() {
        let mut universe = TestUniverse::new();
        let [ours, neutral] = universe.closed_gates;
        let gate = universe.gate_entity(neutral);
        give(&mut universe.app, gate, IRON_ORE_ITEM_ID, 10);
        let command = PlayerCommand::OpenGate { gate: neutral };
        universe.execute(PersistentFactionId::next(), command);
        assert!(!universe.is_closed(ours) && !universe.is_closed(neutral));
    }

    #[test]
    fn only_owners_decide_what_their_stations_look_like() {
        let mut universe = TestUniverse::new();
        let icon_of = |universe: &TestUniverse| {
            let stations = universe.app.world().resource::<StationIdMap>();
            let station = (*stations.get_entity(&universe.station).unwrap()).into();
            get::<StationIcon>(&universe.app, station).clone()
        };
        let sub_icon = SubIcon {
            image: IconImage::Sign(IconSign::Star),
            position: Vec2::new(4.8, 8.5),
            size: SubIcon::DEFAULT_SIZE,
        };
        let icon = StationIcon {
            main_image: Some(IconImage::Item(IRON_ORE_ITEM_ID)),
            main_position: Vec2::new(1.0, -2.0),
            sub_icons: vec![sub_icon],
        };
        let change =
            |universe: &TestUniverse, icon: &StationIcon| PlayerCommand::ChangeStationIcon {
                station: universe.station,
                icon: icon.clone(),
            };

        let command = change(&universe, &icon);
        universe.execute(PersistentFactionId::next(), command.clone());
        assert_eq!(StationIcon::default(), icon_of(&universe));
        universe.execute(universe.owner, command);
        assert_eq!(icon, icon_of(&universe));

        let with = |change: fn(&mut StationIcon)| {
            let mut result = icon.clone();
            change(&mut result);
            result
        };
        let invalid = [
            with(|x| x.main_position.x = 20.0),
            with(|x| x.main_position.x = f32::NAN),
            with(|x| x.sub_icons[0].position.y = 30.0),
            with(|x| x.sub_icons[0].size = 1.0),
            with(|x| x.sub_icons[0].size = f32::NAN),
            with(|x| x.sub_icons = vec![x.sub_icons[0]; 7]),
            with(|x| x.main_image = Some(IconImage::Item(ItemId::from_name("nonsense")))),
            with(|x| {
                x.sub_icons[0].image = IconImage::ShipModule(ShipModuleId::from_name("nonsense"))
            }),
        ];
        for invalid in invalid {
            let command = change(&universe, &invalid);
            universe.execute(universe.owner, command);
            assert_eq!(icon, icon_of(&universe), "{invalid:?}");
        }
    }

    #[rstest]
    #[case::without_a_star(LEFT_SECTOR, 0)]
    #[case::with_a_star(STAR_SECTOR, 1)]
    fn some_modules_need_a_star(#[case] sector: Hex, #[case] expected: usize) {
        let solar_panels = ConstructableModuleId::ProductionModule(SOLAR_PANELS_MODULE_T0_ID);
        let mut universe = TestUniverse::new();
        let station = universe.place_station(LocalHexPosition::new(sector, Vec2::new(0.0, 300.0)));
        universe.execute(
            universe.owner,
            change_modules(station, &[(MODULE, 1), (solar_panels, 1)]),
        );
        assert_eq!((2, 2 * expected), universe.stations_and_modules());
    }

    #[rstest]
    #[case::shipyard(SHIPYARD, 1, 0)]
    #[case::missing(MODULE, 0, 0)]
    #[case::storage(ConstructableModuleId::StorageModule(STORAGE_MODULE_T0_ID), 2, 1)]
    #[case::docking_bay(ConstructableModuleId::DockingModule(DOCKING_MODULE_T0_ID), 2, 1)]
    fn some_modules_have_to_stay(
        #[case] module: ConstructableModuleId,
        #[case] before: u32,
        #[case] minimum: u32,
    ) {
        let mut universe = TestUniverse::new();
        assert_eq!(before, universe.modules().get(&module));
        universe.execute(universe.owner, universe.change_modules(&[(module, 0)]));
        let expected = if minimum > 0 { before } else { 0 };
        assert_eq!(expected, universe.modules().get(&module));

        universe.execute(
            universe.owner,
            universe.change_modules(&[(module, minimum)]),
        );
        assert_eq!(minimum, universe.modules().get(&module));
    }

    /// Nobody should be able to fill up the memory of everyone else.
    #[test]
    fn there_is_a_limit_for_modules() {
        let mut universe = TestUniverse::new();
        for amount in [u32::MAX, MAX_AMOUNT_OF_A_MODULE + 1] {
            universe.execute(universe.owner, universe.change_modules(&[(MODULE, amount)]));
            assert_eq!((1, 0), universe.stations_and_modules());
        }
        universe.execute(universe.owner, universe.change_modules(&[(MODULE, 3)]));
        assert_eq!((1, 3), universe.stations_and_modules());
    }

    #[test]
    fn stations_can_only_be_placed_in_our_own_sectors() {
        let mut universe = TestUniverse::new();
        let someone_else = PersistentFactionId::next();
        universe.execute(someone_else, place_station(left(0.0, 300.0)));
        let neutral = LocalHexPosition::new(NEUTRAL_SECTOR, Vec2::new(0.0, 300.0));
        universe.execute(universe.owner, place_station(neutral));
        assert_eq!((1, 0), universe.stations_and_modules());
    }

    #[test]
    fn new_stations_start_to_orbit_from_where_they_have_been_placed() {
        let mut universe = TestUniverse::new();
        run_ticks(&mut universe.app, 1000);
        let start = LocalHexPosition::new(STAR_SECTOR, Vec2::new(0.0, 300.0));
        universe.execute(universe.owner, place_station(start.clone()));

        let app = &mut universe.app;
        let station = find_by_name(app, "New Station");
        let position = |app: &App| position_of(app, station).local_position;
        assert!(position(app).distance(start.local_position) < 0.1);

        run_ticks(app, 1000);
        assert!(position(app).distance(start.local_position) > 10.0);
        assert!((position(app).length() - 300.0).abs() < 0.1);
    }

    #[rstest]
    #[case::too_close_to_another_station(left(10.0, 0.0))]
    #[case::too_close_to_the_generator(left(GENERATOR_POSITION.x + 10.0, 0.0))]
    // That would be far enough away from another station, but stars are larger.
    #[case::too_close_to_the_star(LocalHexPosition::new(STAR_SECTOR, Vec2::new(0.0, 120.0)))]
    #[case::too_close_to_the_edge(left(0.0, constants::SECTOR_SIZE - 1.0))]
    #[case::next_to_asteroids(LocalHexPosition::new(ASTEROID_SECTOR, Vec2::new(0.0, 300.0)))]
    #[case::outside_of_the_sector(left(constants::SECTOR_SIZE * 10.0, 0.0))]
    #[case::missing_sector(LocalHexPosition::new(Hex::new(5, 5), Vec2::ZERO))]
    #[case::not_a_position(left(f32::NAN, f32::NAN))]
    fn stations_can_not_be_placed_everywhere(#[case] position: LocalHexPosition) {
        let mut universe = TestUniverse::new();
        universe.execute(universe.owner, place_station(position));
        assert_eq!((1, 0), universe.stations_and_modules());
    }

    /// Everything in here is close to the border, either on this side of it or on the other one.
    #[rstest]
    #[case::small(SMALL_SECTOR, 280.0, 290.0)]
    #[case::normal(RIGHT_SECTOR, 410.0, 420.0)]
    #[case::large(LARGE_SECTOR, 925.0, 935.0)]
    #[case::normal_star(STAR_SECTOR, 410.0, 420.0)]
    #[case::large_star(LARGE_STAR_SECTOR, 925.0, 935.0)]
    fn there_is_more_space_for_stations_in_larger_sectors(
        #[case] sector: Hex,
        #[case] close_enough: f32,
        #[case] too_far_away: f32,
    ) {
        let mut universe = TestUniverse::new();
        for (x, expected) in [(too_far_away, 1), (-too_far_away, 1), (close_enough, 2)] {
            let position = LocalHexPosition::new(sector, Vec2::new(x, 0.0));
            universe.execute(universe.owner, place_station(position));
            assert_eq!(expected, universe.stations_and_modules().0, "{x}");
        }
    }

    /// Double-clicks are faster than the simulation.
    #[test]
    fn stations_which_are_placed_within_the_same_tick_need_space_as_well() {
        let mut universe = TestUniverse::new();
        for position in [left(0.0, 300.0), left(0.0, 301.0), left(0.0, -300.0)] {
            universe.send(universe.owner, place_station(position));
        }
        // It's in the same spot, but within another sector
        universe.send(universe.owner, place_station(right(0.0, 300.0)));
        universe.app.update();
        assert_eq!((4, 0), universe.stations_and_modules());
    }

    #[rstest]
    #[case("")]
    #[case("  ")]
    fn stations_need_a_name(#[case] name: &str) {
        let mut universe = TestUniverse::new();
        let name = name.to_string();
        let position = left(0.0, 300.0);
        let command = PlayerCommand::PlaceStation { position, name };
        universe.execute(universe.owner, command);
        assert_eq!((1, 0), universe.stations_and_modules());
    }

    #[test]
    fn stations_can_be_renamed() {
        let mut universe = TestUniverse::new();
        let owner = universe.owner;
        let station = universe.place_station(left(0.0, 300.0));
        let rename = |name: &str| PlayerCommand::RenameStation {
            station,
            name: name.to_string(),
        };
        universe.execute(PersistentFactionId::next(), rename("Mine"));
        universe.execute(owner, rename(" "));
        find_by_name(&mut universe.app, "New Station");

        // Both happens within the same tick if somebody has just set up a new station
        universe.send(owner, rename("Forge"));
        universe.send(owner, change_modules(station, &[(MODULE, 1)]));
        universe.app.update();
        find_by_name(&mut universe.app, "Forge");
        find_by_name(&mut universe.app, "Forge (Construction Site)");

        universe.execute(owner, rename("Foundry"));
        find_by_name(&mut universe.app, "Foundry");
        find_by_name(&mut universe.app, "Foundry (Construction Site)");
    }

    #[test]
    fn empty_stations_can_be_removed() {
        let mut universe = TestUniverse::new();
        let owner = universe.owner;
        let remove = |station| PlayerCommand::RemoveEmptyStation { station };
        // There's already something in this one
        universe.execute(owner, remove(universe.station));
        assert_eq!((1, 0), universe.stations_and_modules());

        let station = universe.place_station(left(0.0, 300.0));
        universe.execute(PersistentFactionId::next(), remove(station));
        assert_eq!((2, 0), universe.stations_and_modules());

        // Nobody should be stuck because of this
        let entity = universe.entity_of(station);
        let move_there = PlayerCommand::GiveTask {
            ships: vec![universe.ship],
            task: RequestedTask::MoveToEntity {
                target: station.into(),
            },
            insertion_mode: TaskInsertionMode::Append,
        };
        universe.execute(owner, move_there);
        assert_eq!(Some(vec!["MoveToEntity"]), universe.planned_tasks());

        universe.send(owner, remove(station));
        universe.send(owner, remove(station));
        universe.app.update();
        assert_eq!((1, 0), universe.stations_and_modules());
        assert!(universe.app.world().get_entity(entity).is_err());
        run_ticks(&mut universe.app, 5);
        assert_eq!(Some(vec![]), universe.planned_tasks());

        // It's enough if something is going to be there soon, even if that has only just been decided
        let station = universe.place_station(left(0.0, 300.0));
        universe.send(owner, change_modules(station, &[(MODULE, 1)]));
        universe.send(owner, remove(station));
        universe.app.update();
        assert_eq!((2, 1), universe.stations_and_modules());
        universe.execute(owner, remove(station));
        assert_eq!((2, 1), universe.stations_and_modules());
    }

    /// Every player has their own data files, so they might know something we don't.
    #[test]
    fn unknown_modules_can_not_be_built() {
        let mut universe = TestUniverse::new();
        let unknown_module =
            ConstructableModuleId::ProductionModule(ProductionModuleId::from_name("unknown"));

        universe.execute(
            universe.owner,
            universe.change_modules(&[(MODULE, 1), (unknown_module, 1)]),
        );
        assert_eq!((1, 0), universe.stations_and_modules());
    }

    /// The same goes for ships.
    #[test]
    fn unknown_ships_can_not_be_ordered() {
        let mut universe = TestUniverse::new();
        let command = universe.order_ships(ShipTemplateId::from_name("unknown"));
        universe.execute(universe.owner, command);
        assert_eq!(0, universe.queued_ships());
    }

    #[test]
    fn ships_can_not_be_ordered_without_a_shipyard() {
        let mut universe = TestUniverse::new();
        universe.execute(universe.owner, place_station(left(0.0, 300.0)));
        let new_station = find_by_name(&mut universe.app, "New Station");
        universe.station = get::<Station>(&universe.app, new_station).id();

        let command = universe.order_ships(MINER);
        universe.execute(universe.owner, command);
        assert_eq!(0, universe.queued_ships());
    }

    /// Players don't want to wait for the next tick, especially if there won't be any because the game is paused.
    #[test]
    fn new_templates_can_be_ordered_right_away() {
        let mut universe = TestUniverse::new();
        let previous_templates = universe.templates_of(universe.owner);
        let next_ids = universe.app.world().resource::<NextPersistentIds>();
        let new_template = next_ids.clone().ship_template();
        let design = digger(DefaultShipRole::MineClosestOre);
        universe.send(universe.owner, create_template(design.clone()));
        universe.send(universe.owner, universe.order_ships(new_template));
        universe.app.update();
        let templates = universe.templates_of(universe.owner);
        assert!(templates.contains(&(new_template, design)));
        let queued_ships = universe.queued_ships();
        assert!(queued_ships > 0);

        // Whatever has already been ordered will still be built
        universe.send(universe.owner, delete_template(new_template));
        universe.send(universe.owner, universe.order_ships(new_template));
        universe.app.update();
        let templates = universe.templates_of(universe.owner);
        assert_eq!(previous_templates, templates);
        assert_eq!(queued_ships, universe.queued_ships());
    }

    #[test]
    fn templates_of_others_can_not_be_ordered() {
        let mut universe = TestUniverse::new();
        let someone_else = PersistentFactionId::next();
        let design = digger(DefaultShipRole::MineClosestOre);
        universe.execute(someone_else, create_template(design));
        let (template, _) = universe.templates_of(someone_else)[0];

        universe.execute(universe.owner, universe.order_ships(template));
        assert_eq!(0, universe.queued_ships());
    }

    #[rstest]
    #[case::unknown_hull(ShipDesign {
        hull: ShipHullId::from_name("unknown"),
        ..digger(ShipRole::Trade)
    })]
    #[case::invalid_icon(ShipDesign {
        icon: ShipIcon {
            sub_icons: vec![SubIcon {
                image: IconImage::Sign(IconSign::Star),
                position: Vec2::new(0.0, 100.0),
                size: SubIcon::DEFAULT_SIZE,
            }],
        },
        ..digger(ShipRole::Trade)
    })]
    #[case::too_much_ammunition(ShipDesign {
        ammunition: u32::MAX,
        ..digger(ShipRole::Trade)
    })]
    #[case::wrong_equipment(digger(ShipRole::Construct))]
    #[case::wrong_equipment_for_the_closest_gas(digger(DefaultShipRole::HarvestClosestGas))]
    // There isn't any iron in this universe
    #[case::unavailable_ore(digger(ShipRole::MineAsteroids { ore: IRON_ORE_ITEM_ID }))]
    fn templates_have_to_make_sense(#[case] design: ShipDesign) {
        let mut universe = TestUniverse::new();
        let owner = universe.owner;
        let before = universe.templates_of(owner);
        universe.execute(owner, update_template(MINER, design.clone()));
        universe.execute(owner, create_template(design));
        assert_eq!(before, universe.templates_of(owner));
    }

    #[test]
    fn commands_have_to_wait_until_the_game_continues() {
        let mut universe = TestUniverse::new();
        let set_paused = |universe: &mut TestUniverse, is_paused| {
            universe.send(universe.owner, PlayerCommand::SetPaused(is_paused));
            // The state changes right at the start of the next frame
            run_ticks(&mut universe.app, 2);
            assert_eq!(is_paused, universe.is_paused());
        };
        set_paused(&mut universe, true);

        universe.send(universe.owner, move_somewhere(vec![universe.ship]));
        run_ticks(&mut universe.app, 10);
        assert_eq!(Some(vec![]), universe.planned_tasks());

        set_paused(&mut universe, false);
        assert_eq!(Some(vec!["MoveToPosition"]), universe.planned_tasks());
    }

    fn found_colony<T: Component>(universe: &mut TestUniverse, sector: Hex) -> PlayerCommand {
        let sector = find_sector(&mut universe.app, sector);
        let world = universe.app.world_mut();
        let mut planets = world.query_filtered::<(&Celestial, &SectorPosition), With<T>>();
        let mut planets = planets.iter(world);
        let planet = planets.find(|(_, x)| Entity::from(x.sector) == sector);
        PlayerCommand::FoundColony {
            planet: planet.unwrap().0.id,
        }
    }

    #[test]
    fn colonies_need_a_free_planet_in_our_own_sector() {
        let mut universe = TestUniverse::new();
        let owner = universe.owner;
        let before = universe.stations_and_modules();
        for command in [
            found_colony::<Planet>(&mut universe, NEUTRAL_PLANET_SECTOR),
            found_colony::<GasGiant>(&mut universe, PLANET_SECTOR),
            found_colony::<Star>(&mut universe, PLANET_SECTOR),
        ] {
            universe.execute(owner, command);
            assert_eq!(before, universe.stations_and_modules());
        }

        let command = found_colony::<Planet>(&mut universe, PLANET_SECTOR);
        universe.execute(PersistentFactionId::next(), command.clone());
        assert_eq!(before, universe.stations_and_modules());
        for _ in 0..2 {
            universe.execute(owner, command.clone());
            assert_eq!(
                (before.0 + 1, before.1 + 1),
                universe.stations_and_modules()
            );
        }
    }

    #[test]
    fn stations_and_colonies_do_not_have_anything_in_common() {
        let mut universe = TestUniverse::new();
        let owner = universe.owner;
        let spaceport = ConstructableModuleId::PlanetBuilding(SPACEPORT_ID);
        let before = universe.stations_and_modules();
        universe.execute(owner, universe.change_modules(&[(spaceport, 1)]));
        assert_eq!(before, universe.stations_and_modules());

        let command = found_colony::<Planet>(&mut universe, PLANET_SECTOR);
        universe.execute(owner, command);
        let colony = single::<OnPlanet>(&mut universe.app);
        let colony = get::<Station>(&universe.app, colony).id;
        let before = universe.stations_and_modules();
        for command in [
            change_modules(colony, &[(MODULE, 1)]),
            // Nobody can block a planet without ever building anything there
            change_modules(colony, &[(spaceport, 0)]),
            PlayerCommand::RemoveEmptyStation { station: colony },
        ] {
            universe.execute(owner, command);
            assert_eq!(before, universe.stations_and_modules());
        }
    }

    #[test]
    fn colonies_have_the_same_name_as_their_planet() {
        let mut universe = TestUniverse::new();
        let owner = universe.owner;
        let command = found_colony::<Planet>(&mut universe, PLANET_SECTOR);
        universe.execute(owner, command);
        let colony = single::<OnPlanet>(&mut universe.app);
        let planet = get::<OnPlanet>(&universe.app, colony).planet();
        let rename = PlayerCommand::RenameStation {
            station: get::<Station>(&universe.app, colony).id,
            name: "Home".to_string(),
        };
        universe.execute(owner, rename);
        let site = single::<ConstructionSite>(&mut universe.app);
        let name = |entity| get::<Name>(&universe.app, entity).as_str();
        assert_eq!("Home", name(colony));
        assert_eq!("Home", name(planet.into()));
        assert_eq!("Home (Construction Site)", name(site));
    }

    #[test]
    fn buildings_have_to_match_the_planet() {
        let mut universe = TestUniverse::new();
        let owner = universe.owner;
        let command = found_colony::<Planet>(&mut universe, PLANET_SECTOR);
        universe.execute(owner, command);
        let building = |name| {
            let id = PlanetBuildingId::from_name(name);
            ConstructableModuleId::PlanetBuilding(id)
        };
        let spaceport = ConstructableModuleId::PlanetBuilding(SPACEPORT_ID);
        let iron_mine = building("iron_ore_mine");
        let entity = single::<OnPlanet>(&mut universe.app);
        let colony = get::<Station>(&universe.app, entity).id;

        // Nothing works without a spaceport
        let before = universe.stations_and_modules();
        universe.execute(owner, change_modules(colony, &[(iron_mine, 1)]));
        assert_eq!(before, universe.stations_and_modules());

        let site = single::<ConstructionSite>(&mut universe.app);
        let world = universe.app.world_mut();
        world.despawn(site);
        let mut colony_entity = world.entity_mut(entity);
        colony_entity
            .get_mut::<Station>()
            .unwrap()
            .construction_site = None;
        let mut extensions = colony_entity.get_mut::<StationExtensions>().unwrap();
        extensions.add_building(SPACEPORT_ID);
        let before = universe.stations_and_modules();
        for (module, amount) in [
            (building("copper_ore_mine"), 1),
            // This one is only for oceans, but there's nothing but ice
            (building("pump"), 1),
            (building("unknown"), 1),
            (iron_mine, MAX_AMOUNT_OF_A_MODULE + 1),
            (spaceport, 0),
            (MODULE, 1),
        ] {
            universe.execute(owner, change_modules(colony, &[(module, amount)]));
            assert_eq!(before, universe.stations_and_modules(), "{module:?}");
        }

        for (module, amount) in [(iron_mine, 2), (building("ice_mine"), 1), (spaceport, 2)] {
            universe.execute(owner, change_modules(colony, &[(module, amount)]));
        }
        assert_eq!((before.0, 4), universe.stations_and_modules());
    }

    /// The ship is able to fight now. There's also a fleet, but the ship isn't a part of it yet.
    fn create_universe_with_fleet() -> (TestUniverse, FleetId) {
        let mut universe = TestUniverse::new();
        let ship = universe.ship_entity().unwrap();
        let templates = universe.app.world().resource::<ShipConfigurationManifest>();
        let fighter = templates.get_by_id(&FIGHTER_SHIP_CONFIG_ID).unwrap();
        let guns = Guns::new(&fighter.computed_stats.guns).unwrap();
        universe.app.world_mut().entity_mut(ship).insert(guns);
        let warship = common::session_data::ShipConfigId {
            id: WARSHIP,
            ..FIGHTER_SHIP_CONFIG_ID
        };
        let parts = ["fighter", "kinetic_gun"];
        add_ship_template(&mut universe.app, warship, universe.owner, &parts, 0);

        let name = "Vanguard".to_string();
        let ships = Vec::new();
        universe.execute(universe.owner, PlayerCommand::CreateFleet { name, ships });
        let (id, fleet) = fleets(&universe).iter().next().unwrap();
        assert_eq!(universe.owner, fleet.owner);
        assert_eq!("Vanguard", fleet.name);
        (universe, id)
    }

    fn fleets(universe: &TestUniverse) -> &Fleets {
        universe.app.world().resource::<Fleets>()
    }

    const WARSHIP: ShipTemplateId = ShipTemplateId::from_name("warship");

    fn plan_fleet(fleet: FleetId, template: ShipTemplateId, amount: u32) -> PlayerCommand {
        PlayerCommand::PlanFleet {
            fleet,
            ships: [(template, amount)].into(),
        }
    }

    fn move_fleet(fleet: FleetId, position: LocalHexPosition) -> PlayerCommand {
        PlayerCommand::GiveFleetOrder {
            fleet,
            order: FleetOrder::Move(position),
            insertion_mode: TaskInsertionMode::Append,
        }
    }

    fn attack(fleet: FleetId, target: impl Into<PersistentEntityId>) -> PlayerCommand {
        PlayerCommand::GiveFleetOrder {
            fleet,
            order: FleetOrder::Attack(target.into()),
            insertion_mode: TaskInsertionMode::Append,
        }
    }

    fn change_retreat_limit(fleet: FleetId, retreat_below: u32) -> PlayerCommand {
        let supplies = FleetSupplies {
            retreat_below,
            ..Default::default()
        };
        PlayerCommand::ChangeFleetSupplies { fleet, supplies }
    }

    fn escort(fleet: FleetId, ship: PersistentShipId) -> PlayerCommand {
        PlayerCommand::GiveFleetOrder {
            fleet,
            order: FleetOrder::Escort(ship),
            insertion_mode: TaskInsertionMode::Append,
        }
    }

    /// Neither with somebody else's fleet, nor with somebody else's ships.
    #[rstest]
    #[case::create(|x: &TestUniverse, _| PlayerCommand::CreateFleet {
        name: "Hammer".to_string(),
        ships: vec![x.ship],
    })]
    #[case::join(|x: &TestUniverse, fleet| PlayerCommand::JoinFleet { fleet, ships: vec![x.ship] })]
    #[case::change_role(|x: &TestUniverse, fleet| x.change_role(ShipRole::Fleet(fleet)))]
    #[case::rename(|_: &TestUniverse, fleet| PlayerCommand::RenameFleet {
        fleet,
        name: "Hammer".to_string(),
    })]
    #[case::give_order(|_: &TestUniverse, fleet| move_fleet(fleet, right(0.0, 0.0)))]
    #[case::escort(|x: &TestUniverse, fleet| escort(fleet, x.ship))]
    #[case::change_supplies(|_: &TestUniverse, fleet| PlayerCommand::ChangeFleetSupplies {
        fleet,
        supplies: FleetSupplies {
            is_reloading: false,
            is_retreating: false,
            is_requesting_ships: false,
            ..Default::default()
        },
    })]
    #[case::cancel_order(|x: &TestUniverse, fleet| PlayerCommand::CancelFleetOrder {
        fleet,
        order: fleets(x).get(fleet).unwrap().orders()[0].id,
    })]
    #[case::stop(|_: &TestUniverse, fleet| PlayerCommand::StopFleet { fleet })]
    #[case::resupply(|_: &TestUniverse, fleet| PlayerCommand::ResupplyFleet { fleet })]
    #[case::plan(|_: &TestUniverse, fleet| plan_fleet(fleet, WARSHIP, 3))]
    #[case::disband(|_: &TestUniverse, fleet| PlayerCommand::DisbandFleet { fleet })]
    fn only_owners_command_their_fleets(
        #[case] create_command: fn(&TestUniverse, FleetId) -> PlayerCommand,
    ) {
        let (mut universe, fleet) = create_universe_with_fleet();
        let state = |x: &TestUniverse| {
            let ours = fleets(x).of(x.owner);
            let ours: Vec<_> = ours.map(|(id, fleet)| (id, fleet.clone())).collect();
            (x.role(), ours)
        };
        universe.execute(universe.owner, move_fleet(fleet, left(0.0, 0.0)));
        let before = state(&universe);
        let command = create_command(&universe, fleet);
        universe.execute(PersistentFactionId::next(), command.clone());
        assert_eq!(before, state(&universe));
        universe.execute(universe.owner, command);
        assert_ne!(before, state(&universe));
    }

    #[test]
    fn fleets_have_to_make_sense() {
        let (mut universe, fleet) = create_universe_with_fleet();
        let nowhere = LocalHexPosition::new(Hex::new(20, 20), Vec2::ZERO);
        let missing_ship = NextPersistentIds::after_building_universe().ship();
        let before = fleets(&universe).clone();
        for command in [
            PlayerCommand::CreateFleet {
                name: " ".to_string(),
                ships: vec![universe.ship],
            },
            PlayerCommand::RenameFleet {
                fleet,
                name: String::new(),
            },
            move_fleet(fleet, nowhere),
            escort(fleet, missing_ship),
            attack(fleet, missing_ship),
            // There's no reason to fight against these
            attack(fleet, universe.ship),
            attack(fleet, universe.station),
            change_retreat_limit(fleet, 0),
            change_retreat_limit(fleet, 35),
            change_retreat_limit(fleet, 100),
            // The first one isn't armed, the second one belongs to someone else, and the last one doesn't exist
            plan_fleet(fleet, MINER, 1),
            plan_fleet(fleet, FIGHTER_SHIP_CONFIG_ID.id, 1),
            plan_fleet(fleet, ShipTemplateId::from_name("missing"), 1),
        ] {
            universe.execute(universe.owner, command);
            assert_eq!(&before, fleets(&universe));
        }
        assert_eq!(Some(ShipRole::HoldPosition), universe.role());
    }

    /// Nobody has to forget about them just because the template is gone.
    #[test]
    fn deleted_templates_may_stay_in_a_plan() {
        let (mut universe, fleet) = create_universe_with_fleet();
        universe.execute(universe.owner, plan_fleet(fleet, WARSHIP, 3));
        universe.execute(universe.owner, delete_template(WARSHIP));
        universe.execute(universe.owner, plan_fleet(fleet, WARSHIP, 2));
        let wanted = |x: &TestUniverse| fleets(x).get(fleet).unwrap().wanted_ships().clone();
        assert_eq!(BTreeMap::from([(WARSHIP, 2)]), wanted(&universe));

        universe.execute(universe.owner, plan_fleet(fleet, WARSHIP, 0));
        assert!(wanted(&universe).is_empty());
        universe.execute(universe.owner, plan_fleet(fleet, WARSHIP, 1));
        assert!(wanted(&universe).is_empty());
    }

    #[test]
    fn only_owners_decide_who_supplies_fleets() {
        let mut universe = TestUniverse::new();
        let supply = |station, is_enabled| PlayerCommand::SupplyFleets {
            station,
            is_enabled,
        };
        let is_supplying = |universe: &mut TestUniverse| {
            let world = universe.app.world_mut();
            let mut shipyards = world.query::<&Shipyard>();
            shipyards.iter(world).all(|x| x.is_supplying_fleets)
        };
        let someone_else = PersistentFactionId::next();
        universe.execute(someone_else, supply(universe.station, false));
        universe.execute(universe.owner, supply(PersistentStationId::next(), false));
        assert!(is_supplying(&mut universe));
        universe.execute(universe.owner, supply(universe.station, false));
        assert!(!is_supplying(&mut universe));
        universe.execute(universe.owner, supply(universe.station, true));
        assert!(is_supplying(&mut universe));
    }

    /// Somebody else might have disbanded it in the meantime.
    #[test]
    fn missing_fleets_are_ignored() {
        let (mut universe, fleet) = create_universe_with_fleet();
        universe.execute(universe.owner, PlayerCommand::DisbandFleet { fleet });
        assert!(fleets(&universe).is_empty());
        for command in [
            PlayerCommand::JoinFleet {
                fleet,
                ships: vec![universe.ship],
            },
            universe.change_role(ShipRole::Fleet(fleet)),
            PlayerCommand::RenameFleet {
                fleet,
                name: "Hammer".to_string(),
            },
            move_fleet(fleet, right(0.0, 0.0)),
            plan_fleet(fleet, WARSHIP, 1),
            PlayerCommand::DisbandFleet { fleet },
        ] {
            universe.execute(universe.owner, command);
            assert!(fleets(&universe).is_empty());
            assert_eq!(Some(ShipRole::HoldPosition), universe.role());
        }
    }

    #[test]
    fn ships_which_do_not_exist_anymore_do_not_keep_others_from_joining() {
        let (mut universe, fleet) = create_universe_with_fleet();
        let missing_ship = NextPersistentIds::after_building_universe().ship();
        let command = PlayerCommand::JoinFleet {
            fleet,
            ships: vec![missing_ship, universe.ship],
        };
        universe.execute(universe.owner, command);
        assert_eq!(Some(ShipRole::Fleet(fleet)), universe.role());
    }

    #[test]
    fn fleets_only_attack_their_enemies() {
        let (mut universe, fleet) = create_universe_with_fleet();
        let them = PersistentFactionId::next();
        let ship = universe.ship;
        // Somebody else takes our ship, and declares war on us
        let entity = find_by_name(&mut universe.app, "Ship");
        let mut ships = universe.app.world_mut().entity_mut(entity);
        ships.insert(Owner { faction_id: them });
        let target = attack(fleet, ship);
        universe.execute(universe.owner, target.clone());
        assert_eq!(None, fleets(&universe).get(fleet).unwrap().order());
        let mut wars = universe.app.world_mut().resource_mut::<Wars>();
        wars.start(universe.owner, them);
        universe.execute(universe.owner, target);
        let order = FleetOrder::Attack(ship.into());
        assert_eq!(Some(&order), fleets(&universe).get(fleet).unwrap().order());
    }

    /// They'll be sent through the network one day.
    #[test]
    fn commands_can_be_serialized() {
        let (universe, fleet) = create_universe_with_fleet();
        let waypoint = Waypoint {
            ship: universe.ship,
            task: NextPersistentIds::default().task(),
        };
        for command in [
            move_somewhere(vec![universe.ship]),
            PlayerCommand::CancelTask {
                ship: universe.ship,
                task: waypoint.task,
            },
            move_waypoints(vec![waypoint], left(1.0, 2.0)),
            PlayerCommand::RemoveWaypoints {
                waypoints: vec![waypoint],
            },
            universe.change_role(ShipRole::MineAsteroids {
                ore: IRON_ORE_ITEM_ID,
            }),
            universe.change_role(ShipRole::Fleet(fleet)),
            PlayerCommand::CreateFleet {
                name: "Hammer".to_string(),
                ships: vec![universe.ship],
            },
            move_fleet(fleet, right(1.0, 2.0)),
            escort(fleet, universe.ship),
            PlayerCommand::ChangeFleetSupplies {
                fleet,
                supplies: FleetSupplies::default(),
            },
            attack(fleet, universe.station),
            PlayerCommand::CancelFleetOrder { fleet, order: 1 },
            PlayerCommand::StopFleet { fleet },
            PlayerCommand::ResupplyFleet { fleet },
            plan_fleet(fleet, WARSHIP, 1),
            PlayerCommand::SupplyFleets {
                station: universe.station,
                is_enabled: false,
            },
            universe.change_modules(&[(MODULE, 1), (SHIPYARD, 0)]),
            universe.order_ships(MINER),
            create_template(digger(DefaultShipRole::MineClosestOre)),
            update_template(MINER, digger(ShipRole::Trade)),
            delete_template(MINER),
            place_station(left(1.0, 2.0)),
            PlayerCommand::FoundColony {
                planet: PersistentCelestialId::next(),
            },
            PlayerCommand::RenameStation {
                station: universe.station,
                name: "Forge".to_string(),
            },
            PlayerCommand::RemoveEmptyStation {
                station: universe.station,
            },
            PlayerCommand::DestroyShip {
                ship: universe.ship,
            },
            PlayerCommand::SetPaused(true),
        ] {
            let message = IssuedPlayerCommand {
                faction: universe.owner,
                command,
            };
            let serialized = ron::to_string(&message).unwrap();
            assert_eq!(message, ron::from_str(&serialized).unwrap());
        }
    }
}
