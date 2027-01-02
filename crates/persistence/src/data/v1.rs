use bevy::prelude::{Resource, Vec2};
use common::components::{
    AsteroidOrigin, EvilGateSettings, GeneratorUpgrades, RecyclingStep, StationIcon,
};
use common::session_data::ship_configs::{ShipDesign, Version};
use common::session_data::{
    FleetId, Fleets, ShipConfigId, ShipConfigurationManifest, ShipTemplateId, Wars,
};
use common::simulation_time::SimulationTimestamp;
use common::types::belt_area::BeltArea;
use common::types::celestial_mass::CelestialMass;
use common::types::local_hex_position::LocalHexPosition;
use common::types::map_position::MapPosition;
use common::types::map_settings::MapSettings;
use common::types::persistent_entity_id::{
    NextPersistentIds, PersistentAsteroidId, PersistentCargoCrateId, PersistentCelestialId,
    PersistentConstructionSiteId, PersistentEntityId, PersistentEvilGateId, PersistentFactionId,
    PersistentGateId, PersistentPlayerId, PersistentShipId, PersistentStationId, PersistentWreckId,
};
use common::types::queued_module::QueuedModule;
use common::types::sector_size::SectorSize;
use common::types::ship_order::ShipOrder;
use common::types::station_repairs::StationRepairs;
use common::types::task_id::TaskId;
use common::types::trade_assignment::TradeAssignment;
use common::types::universe_seed::UniverseSeed;
use economy::PriceSetting;
use game_data::{
    AsteroidDataId, ConstructableModuleId, DefenseModuleId, DockingModuleId, ItemId,
    PlanetBuildingId, ProducerId, RecipeId, RecyclingModuleId, ShipyardModuleId, StorageModuleId,
};
use hexx::Hex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt::{Display, Formatter};
use std::time::Duration;

/// Everything that's required to continue a universe exactly where we left off.
///
/// Anything that can be derived from the rest isn't part of this, such as planned trades, prices or docked ships.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct UniverseSaveData {
    pub session: SessionSaveData,
    pub sectors: Vec<SectorSaveData>,
    pub gate_pairs: Vec<GatePairSaveData>,
    pub unexplored_gates: Vec<UnexploredGateSaveData>,
    pub evil_gates: Vec<EvilGateSaveData>,
    pub stations: Vec<StationSaveData>,
    pub ships: Vec<ShipSaveData>,
    pub cargo_crates: Vec<CargoCrateSaveData>,
    pub wrecks: Vec<WreckSaveData>,
}

/// Everything that isn't located somewhere inside the universe.
#[derive(Resource, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SessionSaveData {
    /// The total [Duration] since the simulation has started.
    pub simulation_time: Duration,
    pub tick: u32,
    /// Determines what's behind all the gates that haven't been opened yet.
    pub seed: UniverseSeed,
    pub map_settings: MapSettings,
    pub next_ids: NextPersistentIds,
    pub factions: Vec<FactionSaveData>,
    pub players: Vec<PlayerSaveData>,
    pub local_player_faction: Option<PersistentFactionId>,
    pub fleets: Fleets,
    pub wars: Wars,
    pub ship_templates: Vec<ShipTemplateSaveData>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct FactionSaveData {
    pub id: PersistentFactionId,
    pub name: String,
    pub players: Vec<PersistentPlayerId>,
    /// Red, green, blue and alpha in sRGB.
    pub color: [f32; 4],
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PlayerSaveData {
    pub id: PersistentPlayerId,
    pub name: String,
}

/// A ship that was designed by one of the factions, or one of those it started with.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ShipTemplateSaveData {
    pub id: ShipTemplateId,
    pub owner: PersistentFactionId,
    pub is_deleted: bool,
    /// Ships still look like the version with which they've been built.
    pub versions: Vec<(Version, ShipDesign)>,
}

impl ShipTemplateSaveData {
    /// The templates of everyone, always in the same order.
    pub fn from_manifest(manifest: &ShipConfigurationManifest) -> Vec<Self> {
        let templates = manifest.iter().map(|(id, template)| Self {
            id: *id,
            owner: template.owner,
            is_deleted: template.is_deleted,
            versions: template
                .versions()
                .map(|x| (x.id.version, x.design.clone()))
                .collect(),
        });
        let mut result: Vec<_> = templates.collect();
        result.sort_by_key(|x| x.id);
        result
    }
}

#[derive(Resource, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SaveDataCollection<T> {
    pub data: Vec<T>,
}

impl<T> Default for SaveDataCollection<T> {
    fn default() -> Self {
        Self { data: Vec::new() }
    }
}

/// Two gates that are connected with each other.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct GatePairSaveData {
    pub from: GateSaveData,
    pub to: GateSaveData,
}

/// The sector on the other side of this gate doesn't exist yet.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct UnexploredGateSaveData {
    pub gate: GateSaveData,
    pub leads_to: Hex,
    pub leads_to_name: String,
    pub leads_to_position: MapPosition,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct GateSaveData {
    pub id: PersistentGateId,
    pub position: LocalHexPosition,
    pub orbit: Option<OrbitSaveData>,
    /// None if ships are already able to use it. Always the same on both sides.
    pub closed: Option<ClosedGateSaveData>,
}

/// A gate that needs to be opened first. That's possible from both sides, and each of them has its own goods.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct ClosedGateSaveData {
    pub required_goods: Vec<(ItemId, u32)>,
    pub delivered_goods: InventorySaveData,
    /// All factions whose traders deliver goods to it on their own.
    pub suppliers: Vec<PersistentFactionId>,
}

/// Everything inside a sector with a star or a planet in its center orbits around it.
///
/// If there is no such data, the orbit starts at the current position. That's the case for everything in new universes.
#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq)]
pub struct OrbitSaveData {
    pub radius: f32,
    /// The angle when the simulation started, in degrees. That way it never changes.
    pub start_angle: f64,
    /// Whether it stays at that angle instead of moving.
    pub is_locked: bool,
}

/// The planned trades aren't part of this, as they are derived from the tasks of all ships.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct InventorySaveData {
    pub items: Vec<(ItemId, u32)>,
}

#[derive(Serialize, Deserialize, Debug, PartialEq, Clone)]
pub struct AsteroidSaveData {
    pub id: PersistentAsteroidId,
    pub manifest_id: AsteroidDataId,
    pub ore_item_id: ItemId,
    pub ore_current: u32,
    pub ore_max: u32,
    /// The local position within the sector.
    pub position: Vec2,
    /// In radians.
    pub rotation: f32,
    pub velocity: Vec2,
    pub angular_velocity: f32,
    /// When it's going to leave the sector.
    pub lifetime: SimulationTimestamp,
    /// What it's going to be next time, or None if nothing has changed it.
    pub origin: Option<AsteroidOrigin>,
}

#[derive(Serialize, Deserialize, Debug, PartialEq, Clone)]
pub struct AsteroidRespawnSaveData {
    pub id: PersistentAsteroidId,
    pub manifest_id: AsteroidDataId,
    pub ore_max: u32,
    /// The local position within the sector.
    pub position: Vec2,
    pub velocity: Vec2,
    pub angular_velocity: f32,
    pub timestamp: SimulationTimestamp,
}

#[derive(Serialize, Deserialize, Debug, PartialEq, Clone)]
pub struct SectorAsteroidSaveData {
    pub average_velocity: Vec2,
    pub asteroid_materials: Vec<ItemId>,
    pub live_asteroids: Vec<AsteroidSaveData>,
    pub respawning_asteroids: Vec<AsteroidRespawnSaveData>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct IndividualSectorCelestialSaveData {
    pub id: PersistentCelestialId,
    pub kind: CelestialKindSaveData,
    pub name: String,
    pub mass: CelestialMass,
    pub local_position: Vec2,
    pub orbit: Option<OrbitSaveData>,
    pub interaction_queue: InteractionQueueSaveData,
}

/// Who's using or waiting for something that can only be used by a limited amount of ships at once.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct InteractionQueueSaveData {
    /// Whose turn it is right now, starting with whoever has been there for the longest time.
    pub interacting: Vec<PersistentShipId>,
    pub waiting: Vec<PersistentShipId>,
}

/// Docked ships aren't part of this, as they already know where they are.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct DockingBaySaveData {
    /// Waiting for a slot to dock.
    pub dock_queue: Vec<PersistentShipId>,
    /// Waiting for a slot to undock.
    pub undock_queue: Vec<PersistentShipId>,
    /// Already received a slot to dock.
    pub inbound: Vec<PersistentShipId>,
    /// Already received a slot to undock.
    pub outbound: Vec<PersistentShipId>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum CelestialKindSaveData {
    Star,
    Terrestrial { ores: Vec<ItemId> },
    GasGiant { resources: Vec<ItemId> },
}

impl Display for CelestialKindSaveData {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            CelestialKindSaveData::Star => f.write_str("Star"),
            CelestialKindSaveData::Terrestrial { .. } => f.write_str("Planet"),
            CelestialKindSaveData::GasGiant { .. } => f.write_str("Gas Giant"),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SectorCelestialsSaveData {
    pub center_mass: CelestialMass,
    pub celestials: Vec<IndividualSectorCelestialSaveData>,
    /// None if there has never been one, or if all of its asteroids have been mined.
    pub asteroid_belt: Option<AsteroidBeltSaveData>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct AsteroidBeltSaveData {
    pub area: BeltArea,
    pub asteroids: Vec<BeltAsteroidSaveData>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct BeltAsteroidSaveData {
    pub id: PersistentAsteroidId,
    pub manifest_id: AsteroidDataId,
    pub ore_current: u32,
    pub ore_max: u32,
    pub local_position: Vec2,
    pub orbit: Option<OrbitSaveData>,
    /// In radians.
    pub rotation: f32,
    pub angular_velocity: f32,
}

#[derive(Serialize, Deserialize, Default, Debug, PartialEq, Clone)]
pub struct SectorFeatureSaveData {
    pub asteroids: Option<SectorAsteroidSaveData>,
    pub celestials: Option<SectorCelestialsSaveData>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SectorSaveData {
    pub coordinate: Hex,
    pub name: String,
    pub position: MapPosition,
    pub size: SectorSize,
    pub features: SectorFeatureSaveData,
    pub owner: Option<PersistentFactionId>,
    pub generator: GeneratorSaveData,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct GeneratorSaveData {
    pub local_position: Vec2,
    pub orbit: Option<OrbitSaveData>,
    /// If there's nothing specified, there are as many as it's able to store.
    pub energy_cells: Option<u32>,
    pub cell_lasts_until: SimulationTimestamp,
    /// All factions whose traders deliver something to it on their own.
    pub suppliers: Vec<PersistentFactionId>,
    pub upgrades: GeneratorUpgrades,
    /// Everything else that's stored in there, for its upgrades.
    pub goods: Vec<(ItemId, u32)>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct EvilGateSaveData {
    pub id: PersistentEvilGateId,
    pub owner: PersistentFactionId,
    pub position: LocalHexPosition,
    pub orbit: Option<OrbitSaveData>,
    pub settings: EvilGateSettings,
    pub last_spawn: SimulationTimestamp,
    /// The ships which are attacking others right now, unless they were sent by an invasion.
    pub raiders: Option<FleetId>,
}

/// Something that has been dropped by a ship.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CargoCrateSaveData {
    pub id: PersistentCargoCrateId,
    pub position: LocalHexPosition,
    pub inventory: InventorySaveData,
}

/// What's left of a destroyed ship.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct WreckSaveData {
    pub id: PersistentWreckId,
    /// What kind of ship it was.
    pub config_id: ShipConfigId,
    /// Same as for the ship if it's being tugged through a gate.
    pub position: LocalHexPosition,
    /// In radians.
    pub rotation: f32,
    /// Whose tractor beam it's attached to.
    pub tugged_by: Option<PersistentShipId>,
    /// Which station is pulling it in.
    pub pulled_by: Option<PulledBySaveData>,
    /// What can still be recovered from the ship itself.
    pub parts: BTreeMap<ItemId, u32>,
    pub inventory: InventorySaveData,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PulledBySaveData {
    pub station: PersistentStationId,
    pub module: RecyclingModuleId,
    pub step: Option<RecyclingStep>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ShipSaveData {
    pub id: PersistentShipId,
    pub config_id: ShipConfigId,
    pub owner: PersistentFactionId,
    pub name: String,
    /// Ships inside a gate are already located within the sector they are heading to.
    pub position: LocalHexPosition,
    pub forward_velocity: f32,
    /// In radians.
    pub rotation: f32,
    pub angular_velocity: f32,
    /// Ships shrink whilst docking.
    pub scale: f32,
    pub behavior: ShipBehaviorSaveData,
    /// When the behavior is going to look for something to do again.
    pub next_idle_update: SimulationTimestamp,
    pub docked_at: Option<PersistentEntityId>,
    pub active_task: Option<QueuedTaskSaveData>,
    pub queued_tasks: Vec<QueuedTaskSaveData>,
    pub inventory: InventorySaveData,
    /// Missing if nobody has ever hit this ship.
    pub damage: Option<DamageSaveData>,
    /// When each of its guns is able to fire again, in the order of their slots.
    pub guns_ready_at: Vec<SimulationTimestamp>,
    /// Missing unless the ship is retreating.
    pub retreat: Option<RetreatSaveData>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct RetreatSaveData {
    /// Where the ship was before that.
    pub from: LocalHexPosition,
    /// When it's going to decide what to do next.
    pub next_update: SimulationTimestamp,
    /// Whether it gets everything it's missing, no matter how little that is.
    pub is_complete_resupply: bool,
}

#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq)]
pub struct DamageSaveData {
    /// The remaining hull points.
    pub hull: u32,
    /// What was left of the shield at the time of the last hit.
    pub shield: u32,
    pub last_hit: SimulationTimestamp,
}

#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq)]
pub enum AutoMineStateSaveData {
    Mining,
    Trading,
}

#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq)]
pub enum ShipBehaviorSaveData {
    AutoTrade,
    AssignedTrade {
        assignment: TradeAssignment,
    },
    AutoConstruct,
    AutoRecycle {
        station: Option<PersistentStationId>,
    },
    AutoMine {
        mined_ore: ItemId,
        state: AutoMineStateSaveData,
    },
    AutoHarvest {
        harvested_gas: ItemId,
        state: AutoMineStateSaveData,
    },
    Fleet {
        fleet: FleetId,
        is_with_fleet: bool,
        is_replacement: bool,
    },
    FleetReserve,
    Guard,
    HoldPosition,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ProductionSaveData {
    pub modules: Vec<ProductionModuleSaveData>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ProductionModuleSaveData {
    pub module_id: ProducerId,
    pub amount: u32,
    pub running_recipes: Vec<RunningProductionModuleQueueElementSaveData>,
    pub queued_recipes: Vec<ProductionModuleQueueElementSaveData>,
}

#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq)]
pub struct ProductionModuleQueueElementSaveData {
    pub recipe: RecipeId,
    pub is_repeating: bool,
}

#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq)]
pub struct RunningProductionModuleQueueElementSaveData {
    pub recipe: RecipeId,
    pub started_at: SimulationTimestamp,
    pub finished_at: SimulationTimestamp,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ShipyardModuleSaveData {
    pub module_id: ShipyardModuleId,
    pub amount: u32,
    pub active: Vec<ActiveShipyardOrderSaveData>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ActiveShipyardOrderSaveData {
    pub finished_at: SimulationTimestamp,
    pub ship_config: ShipConfigId,
    pub fleet: Option<FleetId>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ShipyardSaveData {
    pub is_supplying_fleets: bool,
    pub queue: Vec<ShipOrder>,
    pub modules: Vec<ShipyardModuleSaveData>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct WorkforceSaveData {
    pub happiness: u32,
    pub supplied_until: Vec<(ItemId, SimulationTimestamp)>,
    pub declined_supplies: Vec<ItemId>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ConstructionSiteSaveData {
    pub id: PersistentConstructionSiteId,
    pub repairs: Option<StationRepairs>,
    pub queue: Vec<QueuedModule>,
    /// What's going to be torn down once everything of the same kind has been built.
    pub replaced_modules: Vec<(ConstructableModuleId, u32)>,
    pub inventory: InventorySaveData,
    /// Only exists if this is going to be the first spaceport on a planet.
    pub founding: Option<FoundingSaveData>,
}

/// When there needs to be some progress, otherwise the colony is going to be abandoned.
#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq)]
pub struct FoundingSaveData {
    pub construction: Option<SimulationTimestamp>,
    pub missing_items: u32,
}

/// What makes a station on a planet different from the ones in space.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ColonySaveData {
    pub planet: PersistentCelestialId,
    /// The amount of spaceports, storage and defense buildings. Everything else is a part of the production modules.
    pub buildings: Vec<(PlanetBuildingId, u32)>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct StationSaveData {
    pub id: PersistentStationId,
    pub name: String,
    pub icon: StationIcon,
    pub owner: PersistentFactionId,
    pub position: LocalHexPosition,
    /// Also applies to the construction site.
    pub orbit: Option<OrbitSaveData>,
    /// If there's nothing specified, the station will be filled with some mock data.
    pub inventory: Option<InventorySaveData>,
    pub docking_bay: DockingBaySaveData,
    pub production_modules: Option<ProductionSaveData>,
    pub shipyard_modules: Option<ShipyardSaveData>,
    pub workforce: WorkforceSaveData,
    /// None if nobody has fired at it yet.
    pub damage: Option<DamageSaveData>,
    /// The amount of modules for each kind.
    pub storage_modules: Vec<(StorageModuleId, u32)>,
    /// The amount of modules for each kind.
    pub docking_modules: Vec<(DockingModuleId, u32)>,
    /// The amount of modules for each kind.
    pub defense_modules: Vec<(DefenseModuleId, u32)>,
    /// The amount of modules for each kind.
    pub recycling_modules: Vec<(RecyclingModuleId, u32)>,
    /// When each of the turrets is able to fire again. The order depends on the modules and buildings.
    pub guns_ready_at: Vec<SimulationTimestamp>,
    /// If there are neither buy nor sell orders, what's traded depends on the modules of the station.
    pub buy_orders: Option<SerializedBuyOrder>,
    pub sell_orders: Option<SerializedSellOrder>,
    pub construction_site: Option<ConstructionSiteSaveData>,
    /// None if this station is somewhere in space.
    pub colony: Option<ColonySaveData>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SerializedBuyOrder {
    pub orders: Vec<SerializedBuyOrderData>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SerializedSellOrder {
    pub orders: Vec<SerializedSellOrderData>,
}

#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq)]
pub struct SerializedBuyOrderData {
    pub item_id: ItemId,
    /// Defaults to an even share of the storage space.
    pub buy_up_to: Option<u32>,
    /// Defaults to a dynamic price for the item.
    pub price_setting: Option<PriceSetting>,
}

#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq)]
pub struct SerializedSellOrderData {
    pub item_id: ItemId,
    /// Defaults to 0.
    pub keep_at_least: Option<u32>,
    /// Defaults to a dynamic price for the item.
    pub price_setting: Option<PriceSetting>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct QueuedTaskSaveData {
    pub id: TaskId,
    pub task: TaskSaveData,
}

/// The task of a ship, including all progress that has been made so far.
///
/// Targets are None if they've already been destroyed. Ships only notice that once they start working on the task.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum TaskSaveData {
    Attack {
        target: Option<PersistentEntityId>,
        pursue: bool,
    },
    AwaitingSignal {
        from: Option<PersistentEntityId>,
        goal: RequestAccessGoalSaveData,
    },
    Construct {
        target: Option<PersistentConstructionSiteId>,
    },
    DockAtEntity {
        target: Option<PersistentEntityId>,
    },
    DropCargo {
        position: LocalHexPosition,
        item_id: ItemId,
        amount: u32,
        finishes_at: SimulationTimestamp,
    },
    ExchangeWares {
        target: Option<PersistentEntityId>,
        data: ExchangeWareSaveData,
        finishes_at: SimulationTimestamp,
    },
    Follow {
        target: Option<PersistentShipId>,
    },
    HarvestGas {
        target: Option<PersistentCelestialId>,
        gas: ItemId,
        next_update: Option<SimulationTimestamp>,
    },
    MineAsteroid {
        target: Option<PersistentAsteroidId>,
        next_update: Option<SimulationTimestamp>,
    },
    MoveToEntity {
        target: Option<PersistentEntityId>,
        stop_at_target: bool,
        desired_distance_to_target: f32,
    },
    MoveToPosition {
        position: LocalHexPosition,
    },
    MoveToSector {
        sector: Hex,
    },
    RecycleWreck {
        wreck: Option<PersistentWreckId>,
        station: Option<PersistentStationId>,
    },
    Repair {
        target: Option<PersistentStationId>,
        finishes_at: SimulationTimestamp,
        /// How much of the hull is being repaired.
        hull_points: u32,
    },
    RequestAccess {
        target: Option<PersistentEntityId>,
        goal: RequestAccessGoalSaveData,
    },
    TransferItems {
        target: Option<PersistentEntityId>,
        data: ExchangeWareSaveData,
        finishes_at: SimulationTimestamp,
    },
    TugWreck {
        wreck: Option<PersistentWreckId>,
        finishes_at: SimulationTimestamp,
    },
    Undock {
        from: Option<PersistentEntityId>,
        /// The local position from which the ship started.
        start_position: Option<Vec2>,
    },
    UseGate {
        enter_gate: Option<PersistentGateId>,
        exit_sector: Hex,
        progress: f32,
        traversal_state: GateTraversalSaveData,
    },
}

#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq)]
pub enum RequestAccessGoalSaveData {
    Docking,
    Undocking,
    PlanetOrbit,
}

#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq)]
pub enum GateTraversalSaveData {
    JustCreated,
    BlendingIntoMotion {
        /// Where the ship has entered the gate, relative to the sector it's going to.
        origin: Vec2,
    },
    TraversingLine,
}

#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq)]
pub enum ExchangeWareSaveData {
    Buy(ItemId, u32),
    Sell(ItemId, u32),
}
