use super::references::{PendingReferences, PendingShip, PendingTrades};
use super::{LoadingProgress, LoadingState};
use bevy::ecs::system::SystemParam;
use bevy::platform::time::Instant;
use bevy::prelude::{
    Commands, In, IntoSystem, Name, NextState, Query, Res, ResMut, Resource, Result, State, World,
};
use common::components::production_facility::{
    ProductionFacility, ProductionModule, ProductionQueueElement, RunningProductionQueueElement,
};
use common::components::ship_velocity::ShipVelocity;
use common::components::shipyard::{OngoingShipConstructionOrder, Shipyard, ShipyardModule};
use common::components::{
    FoundingDeadline, Guns, Health, PlanetSurface, PulledBy, Retreat, Rotation, Sector,
    SectorWithCelestials, SimulationScale, StationExtensions, TuggedBy, UnexploredGate, Workforce,
};
use common::session_data::ShipConfigurationManifest;
use common::simulation_time::SimulationTime;
use common::stock_planner::StockPlanner;
use common::types::auto_mine_state::AutoMineState;
use common::types::behavior_builder::BehaviorBuilder;
use common::types::entity_id_map::{
    AsteroidIdMap, CargoCrateIdMap, CelestialIdMap, ConstructionSiteIdMap, EvilGateIdMap,
    GateIdMap, GeneratorIdMap, SectorIdMap, ShipIdMap, StationIdMap, WreckIdMap,
};
use common::types::map_layout::MapLayout;
use common::types::module_counts::ModuleCounts;
use common::types::persistent_entity_id::PersistentEntityId;
use common::types::sector_position::SectorPosition;
use economy::StockPlan;
use entity_spawners::spawn_cargo_crate::spawn_cargo_crate;
use entity_spawners::spawn_evil_gate::spawn_evil_gate;
use entity_spawners::spawn_gates::{UnconnectedGate, connect_gates, spawn_gate};
use entity_spawners::spawn_sector::spawn_sector;
use entity_spawners::spawn_ship::{create_inventory, spawn_ship};
use entity_spawners::spawn_station::{
    ColonySpawnData, ConstructionSiteSpawnData, StationSpawnData, spawn_station,
};
use entity_spawners::spawn_wreck::spawn_wreck;
use game_data::{
    AsteroidManifest, BuildingCosts, ConstructableModules, ItemManifest, ProducerId,
    ShipyardModuleId,
};
use hexx::Hex;
use persistence::data::{
    ActiveShipyardOrderSaveData, AutoMineStateSaveData, CargoCrateSaveData, EvilGateSaveData,
    GatePairSaveData, GateSaveData, ProductionModuleSaveData, ProductionSaveData,
    SaveDataCollection, SectorSaveData, ShipBehaviorSaveData, ShipSaveData, ShipyardModuleSaveData,
    ShipyardSaveData, StationSaveData, UnexploredGateSaveData, WreckSaveData,
};
use std::time::Duration;

/// How much of every frame may be spent on spawning things.
///
/// The rest is needed for drawing the loading screen, which should keep moving.
/// This only affects how long it takes, the result has to be the same for any value.
#[derive(Resource)]
pub struct LoadingBudget(pub Duration);

impl Default for LoadingBudget {
    fn default() -> Self {
        Self(Duration::from_millis(10))
    }
}

/// How long every step of loading takes at least.
///
/// That's zero, unless somebody wants to have a closer look at the loading screen.
#[derive(Resource, Default)]
pub struct MinStepDuration(pub Duration);

/// Keeps track of how much time has been spent on the current step.
#[derive(Resource)]
pub(crate) struct CurrentStep {
    started_at: Instant,
    /// How many entries there were in the beginning.
    entries: Option<usize>,
}

impl Default for CurrentStep {
    fn default() -> Self {
        Self {
            started_at: Instant::now(),
            entries: None,
        }
    }
}

impl CurrentStep {
    pub fn restart(mut step: ResMut<Self>) {
        *step = Self::default();
    }

    pub fn has_taken_long_enough(step: Res<Self>, min_duration: Res<MinStepDuration>) -> bool {
        step.started_at.elapsed() >= min_duration.0
    }
}

/// Spreads the entries evenly across the given duration, and returns how many of them are left after some time.
fn entries_after(time: Duration, entries: usize, duration: Duration) -> usize {
    let remaining_time = duration.saturating_sub(time);
    if remaining_time.is_zero() {
        return 0;
    }
    (entries as f32 * remaining_time.div_duration_f32(duration)).ceil() as usize
}

/// Calls the given system for one entry of the save data after another, until there are none left.
/// Continues during the next frame if our [LoadingBudget] is used up.
pub(crate) fn spawn_all<T: Send + Sync + 'static, M: 'static>(
    spawn: impl IntoSystem<In<T>, (), M> + Copy + Send + Sync + 'static,
) -> impl FnMut(&mut World) -> Result {
    move |world| {
        let started_at = Instant::now();
        let budget = world.resource::<LoadingBudget>().0;
        let min_duration = world.resource::<MinStepDuration>().0;
        let entries = world.resource::<SaveDataCollection<T>>().data.len();

        let mut step = world.resource_mut::<CurrentStep>();
        let total_entries = *step.entries.get_or_insert(entries);
        // Time also passes whilst spawning, but anything that isn't due by now has to wait for the next frame
        let step_time = step.started_at.elapsed();
        let entries_for_later = entries_after(step_time, total_entries, min_duration);

        for _ in entries_for_later..entries {
            let Some(next) = world.resource_mut::<SaveDataCollection<T>>().data.pop() else {
                break;
            };
            // Most of the work happens when the commands of the system are applied, which is part of this call.
            world.run_system_cached_with(spawn, next)?;
            world.resource_mut::<LoadingProgress>().spawned += 1;
            if started_at.elapsed() >= budget {
                return Ok(());
            }
        }

        if step_time < min_duration {
            return Ok(());
        }

        let next_state = world.resource::<State<LoadingState>>().next();
        world
            .resource_mut::<NextState<LoadingState>>()
            .set(next_state);
        Ok(())
    }
}

#[derive(SystemParam)]
pub(crate) struct SpawnSectorArgs<'w, 's> {
    commands: Commands<'w, 's>,
    map_layout: Res<'w, MapLayout>,
    asteroid_manifest: Res<'w, AsteroidManifest>,
    simulation_time: Res<'w, SimulationTime>,
    sector_id_map: ResMut<'w, SectorIdMap>,
    generator_id_map: ResMut<'w, GeneratorIdMap>,
    asteroid_id_map: ResMut<'w, AsteroidIdMap>,
    planet_id_map: ResMut<'w, CelestialIdMap>,
    pending: ResMut<'w, PendingReferences>,
}

pub(crate) fn spawn_sector_from_save_data(In(next): In<SectorSaveData>, mut args: SpawnSectorArgs) {
    let coordinate = next.coordinate;
    let entity = spawn_sector(
        &mut args.commands,
        &args.map_layout,
        &next,
        &mut args.generator_id_map,
        &mut args.asteroid_id_map,
        &mut args.planet_id_map,
        &args.asteroid_manifest,
        &args.simulation_time,
    );
    args.sector_id_map.insert(coordinate, entity);

    args.pending
        .generators
        .push((coordinate, next.generator.clone()));

    for celestial in next.features.celestials.iter().flat_map(|x| &x.celestials) {
        args.pending
            .interaction_queues
            .push((celestial.id, celestial.interaction_queue.clone()));
    }
}

#[derive(SystemParam)]
pub(crate) struct SpawnGatesArgs<'w, 's> {
    commands: Commands<'w, 's>,
    sectors: Query<
        'w,
        's,
        (
            &'static Sector,
            &'static Name,
            Option<&'static SectorWithCelestials>,
        ),
    >,
    simulation_time: Res<'w, SimulationTime>,

    sector_id_map: Res<'w, SectorIdMap>,
    items: Res<'w, ItemManifest>,

    gate_id_map: ResMut<'w, GateIdMap>,
    pending: ResMut<'w, PendingReferences>,
}

impl SpawnGatesArgs<'_, '_> {
    fn name_of(&self, sector: Hex) -> String {
        let sector = self.sector_id_map.id_to_entity()[&sector];
        self.sectors.get(sector.into()).unwrap().1.to_string()
    }

    fn spawn(&mut self, data: GateSaveData, leads_to: &str) -> UnconnectedGate {
        let sector_entity = self.sector_id_map.id_to_entity()[&data.position.sector];
        let (sector, name, celestials) = self.sectors.get(sector_entity.into()).unwrap();

        let entity = spawn_gate(
            &mut self.commands,
            &mut self.gate_id_map,
            &self.items,
            &data,
            [name.as_str(), leads_to],
            sector_entity,
            celestials.map(|x| &x.center_mass),
            &self.simulation_time,
        );

        if let Some(closed) = data.closed {
            let id = PersistentEntityId::from(data.id);
            let inventories = &mut self.pending.inventories;
            inventories.push((id, closed.delivered_goods));
        }

        UnconnectedGate {
            entity,
            local_position: data.position.local_position,
            sector_center: sector.world_pos,
            is_orbiting: celestials.is_some(),
        }
    }
}

pub(crate) fn spawn_gates_from_save_data(In(next): In<GatePairSaveData>, mut args: SpawnGatesArgs) {
    let [from_sector, to_sector] = [&next.from, &next.to].map(|x| args.name_of(x.position.sector));
    let from = args.spawn(next.from, &to_sector);
    let to = args.spawn(next.to, &from_sector);
    connect_gates(&mut args.commands, &from, &to);
}

pub(crate) fn spawn_unexplored_gate_from_save_data(
    In(next): In<UnexploredGateSaveData>,
    mut args: SpawnGatesArgs,
) {
    let gate = args.spawn(next.gate, &next.leads_to_name).entity;
    let mut commands = args.commands.entity(gate.into());
    commands.insert(UnexploredGate {
        leads_to: next.leads_to,
        leads_to_name: next.leads_to_name,
        leads_to_position: next.leads_to_position,
    });
}

pub(crate) fn spawn_evil_gate_from_save_data(
    In(next): In<EvilGateSaveData>,
    mut commands: Commands,
    mut evil_gate_ids: ResMut<EvilGateIdMap>,
    sector_id_map: Res<SectorIdMap>,
    sectors_with_celestials: Query<&SectorWithCelestials>,
    simulation_time: Res<SimulationTime>,
) {
    let sector = sector_id_map.id_to_entity()[&next.position.sector];
    let celestials = sectors_with_celestials.get(sector.into()).ok();
    spawn_evil_gate(
        &mut commands,
        &mut evil_gate_ids,
        &next,
        SectorPosition::new(sector, next.position.local_position),
        celestials.map(|x| &x.center_mass),
        &simulation_time,
    );
}

pub(crate) fn spawn_cargo_crate_from_save_data(
    In(next): In<CargoCrateSaveData>,
    mut commands: Commands,
    mut cargo_crate_id_map: ResMut<CargoCrateIdMap>,
    sector_id_map: Res<SectorIdMap>,
    items: Res<ItemManifest>,
) {
    let sector = sector_id_map.id_to_entity()[&next.position.sector];
    spawn_cargo_crate(
        &mut commands,
        &mut cargo_crate_id_map,
        &items,
        next.id,
        SectorPosition::new(sector, next.position.local_position),
        next.inventory.items,
    );
}

pub(crate) fn spawn_wreck_from_save_data(
    In(next): In<WreckSaveData>,
    mut commands: Commands,
    mut wreck_id_map: ResMut<WreckIdMap>,
    sector_id_map: Res<SectorIdMap>,
    ship_id_map: Res<ShipIdMap>,
    station_id_map: Res<StationIdMap>,
    items: Res<ItemManifest>,
) {
    let sector = sector_id_map.id_to_entity()[&next.position.sector];
    let wreck = spawn_wreck(
        &mut commands,
        &mut wreck_id_map,
        &items,
        next.id,
        next.config_id,
        SectorPosition::new(sector, next.position.local_position),
        Rotation::from_radians(next.rotation),
        next.parts,
        next.inventory.items,
    );
    if let Some(ship) = next.tugged_by.and_then(|x| ship_id_map.get_entity(&x)) {
        commands.entity(wreck.into()).insert(TuggedBy::new(*ship));
    }
    if let Some(pulled_by) = next.pulled_by
        && let Some(station) = station_id_map.get_entity(&pulled_by.station)
    {
        commands.entity(wreck.into()).insert(PulledBy {
            station: *station,
            module: pulled_by.module,
            step: pulled_by.step,
        });
    }
}

#[derive(SystemParam)]
pub(crate) struct SpawnStationArgs<'w, 's> {
    commands: Commands<'w, 's>,
    sectors_with_celestials: Query<'w, 's, &'static SectorWithCelestials>,
    sector_id_map: Res<'w, SectorIdMap>,
    stock_planner: StockPlanner<'w>,
    constructable_modules: ConstructableModules<'w>,
    simulation_time: Res<'w, SimulationTime>,

    celestial_id_map: Res<'w, CelestialIdMap>,
    planet_surfaces: Query<'w, 's, &'static PlanetSurface>,
    station_id_map: ResMut<'w, StationIdMap>,
    construction_site_id_map: ResMut<'w, ConstructionSiteIdMap>,
    pending: ResMut<'w, PendingReferences>,
}

pub(crate) fn spawn_station_from_save_data(
    In(next): In<StationSaveData>,
    mut args: SpawnStationArgs,
) {
    let sector_entity = args
        .sector_id_map
        .get_entity(&next.position.sector)
        .unwrap();

    let manual_trades = (next.buy_orders.is_some() || next.sell_orders.is_some()).then(|| {
        let buys = next.buy_orders.iter().flat_map(|x| &x.orders);
        let sells = next.sell_orders.iter().flat_map(|x| &x.orders);
        StockPlan::from_trades(buys.map(|x| x.item_id), sells.map(|x| x.item_id))
    });

    let production = next
        .production_modules
        .clone() // TODO: Can we get rid of those clones?
        .map(parse_production_save_data);
    let shipyard = next.shipyard_modules.clone().map(parse_shipyard_save_data);

    args.pending
        .docking_bays
        .push((next.id.into(), next.docking_bay.clone()));
    if let Some(site) = &next.construction_site {
        let id = PersistentEntityId::from(site.id);
        args.pending.inventories.push((id, site.inventory.clone()));
    }
    if manual_trades.is_some() {
        args.pending.trades.push(PendingTrades {
            station: next.id,
            buys: next.buy_orders.clone(),
            sells: next.sell_orders.clone(),
        });
    }

    let colony = next.colony;
    let colony_spawn_data = colony.as_ref().map(|x| {
        let planet = args.celestial_id_map.get_entity(&x.planet);
        let planet = *planet.expect("All planets should have been spawned before their colonies");
        let surface = args.planet_surfaces.get(planet.into());
        let surface = surface.expect("Colonies should only be on planets");
        ColonySpawnData {
            planet,
            climate: surface.climate().id(),
        }
    });
    let extensions = StationExtensions {
        storage_modules: next.storage_modules.into_iter().collect(),
        docking_modules: next.docking_modules.into_iter().collect(),
        defense_modules: next.defense_modules.into_iter().collect(),
        recycling_modules: next.recycling_modules.into_iter().collect(),
        buildings: colony.into_iter().flat_map(|x| x.buildings).collect(),
    };
    let built = ModuleCounts::new(&extensions, production.as_ref(), None);
    let costs = colony_spawn_data.map(|x| BuildingCosts {
        climate: x.climate,
        existing_buildings: built.buildings(),
    });

    let next = StationSpawnData {
        id: next.id,
        name: next.name.clone(),
        icon: next.icon,
        owner: next.owner,
        sector_position: SectorPosition {
            sector: *sector_entity,
            local_position: next.position.local_position,
        },
        orbit: next.orbit,
        extensions,
        colony: colony_spawn_data,
        inventory: next.inventory.map(|x| x.items),
        shipyard,
        production,
        workforce: Workforce {
            happiness: next.workforce.happiness.min(Workforce::MAX_HAPPINESS),
            supplied_until: next.workforce.supplied_until.into_iter().collect(),
            declined_supplies: next.workforce.declined_supplies.into_iter().collect(),
        },
        damage: next.damage.map(|x| (x.hull, x.last_hit)),
        guns_ready_at: next.guns_ready_at,
        manual_trades,
        construction_site: next.construction_site.map(|x| {
            let modules = &args.constructable_modules;
            let items = &args.stock_planner.items;
            let replaced_modules = x.replaced_modules.into_iter().collect();
            let site =
                ConstructionSiteSpawnData::new(x.id, x.repairs, x.queue, costs, modules, items);
            ConstructionSiteSpawnData {
                replaced_modules,
                founding: x.founding.map(|x| FoundingDeadline {
                    construction: x.construction,
                    missing_items: x.missing_items,
                }),
                ..site
            }
        }),
    };

    spawn_station(
        &mut args.commands,
        &args.sectors_with_celestials,
        &mut args.station_id_map,
        &mut args.construction_site_id_map,
        &args.stock_planner,
        &args.constructable_modules,
        &args.simulation_time,
        next,
    );
}

#[derive(SystemParam)]
pub(crate) struct SpawnShipArgs<'w, 's> {
    commands: Commands<'w, 's>,
    sector_id_map: Res<'w, SectorIdMap>,
    ship_configurations: Res<'w, ShipConfigurationManifest>,

    ship_id_map: ResMut<'w, ShipIdMap>,
    pending: ResMut<'w, PendingReferences>,
}

pub(crate) fn spawn_ship_from_save_data(In(next): In<ShipSaveData>, mut args: SpawnShipArgs) {
    let configuration = args.ship_configurations.get_by_id(&next.config_id);
    let configuration = configuration.unwrap();
    let entity = spawn_ship(
        &mut args.commands,
        next.id,
        next.name,
        next.position.to_sector_position(&args.sector_id_map),
        next.rotation,
        ShipVelocity {
            forward: next.forward_velocity,
            angular: next.angular_velocity,
            speed_limit: None,
        },
        convert_behavior_save_data_to_builder_data(next.behavior),
        next.next_idle_update,
        &mut args.ship_id_map,
        configuration,
        create_inventory(configuration),
        next.owner,
    );

    args.commands
        .entity(entity.into())
        .insert(SimulationScale::from(next.scale));
    let stats = &configuration.computed_stats;
    if let Some(damage) = next.damage {
        let health = Health::new(stats);
        let health = health.with_damage(damage.hull, damage.shield, damage.last_hit);
        args.commands.entity(entity.into()).insert(health);
    }
    if let Some(guns) = Guns::new(&stats.guns) {
        let guns = guns.with_cooldowns(&next.guns_ready_at);
        args.commands.entity(entity.into()).insert(guns);
    }
    if let Some(retreat) = next.retreat {
        args.commands.entity(entity.into()).insert(Retreat {
            from: retreat.from.to_sector_position(&args.sector_id_map),
            next_update: retreat.next_update,
            is_complete_resupply: retreat.is_complete_resupply,
        });
    }

    args.pending
        .inventories
        .push((next.id.into(), next.inventory));
    args.pending.ships.push(PendingShip {
        entity,
        docked_at: next.docked_at,
        active_task: next.active_task,
        queued_tasks: next.queued_tasks,
    });
}

pub fn convert_behavior_save_data_to_builder_data(value: ShipBehaviorSaveData) -> BehaviorBuilder {
    match value {
        ShipBehaviorSaveData::AutoTrade => BehaviorBuilder::AutoTrade,
        ShipBehaviorSaveData::AssignedTrade { assignment } => {
            BehaviorBuilder::AssignedTrade { assignment }
        }
        ShipBehaviorSaveData::AutoConstruct => BehaviorBuilder::AutoConstruct,
        ShipBehaviorSaveData::AutoRecycle { station } => BehaviorBuilder::AutoRecycle { station },
        ShipBehaviorSaveData::AutoMine { mined_ore, state } => BehaviorBuilder::AutoMine {
            mined_ore,
            state: convert_auto_mine_state(state),
        },
        ShipBehaviorSaveData::AutoHarvest {
            harvested_gas,
            state,
        } => BehaviorBuilder::AutoHarvest {
            harvested_gas,
            state: convert_auto_mine_state(state),
        },
        ShipBehaviorSaveData::Fleet {
            fleet,
            is_with_fleet,
            is_replacement,
        } => BehaviorBuilder::Fleet {
            fleet,
            is_with_fleet,
            is_replacement,
        },
        ShipBehaviorSaveData::Guard => BehaviorBuilder::Guard,
        ShipBehaviorSaveData::FleetReserve => BehaviorBuilder::FleetReserve,
        ShipBehaviorSaveData::HoldPosition => BehaviorBuilder::HoldPosition,
    }
}

fn convert_auto_mine_state(state: AutoMineStateSaveData) -> AutoMineState {
    match state {
        AutoMineStateSaveData::Mining => AutoMineState::Mining,
        AutoMineStateSaveData::Trading => AutoMineState::Trading,
    }
}

pub(crate) fn parse_production_save_data(data: ProductionSaveData) -> ProductionFacility {
    ProductionFacility {
        modules: data
            .modules
            .iter()
            .map(parse_production_module_save_data)
            .collect(),
    }
}

pub fn parse_shipyard_save_data(data: ShipyardSaveData) -> Shipyard {
    Shipyard {
        modules: data
            .modules
            .iter()
            .map(parse_shipyard_module_save_data)
            .collect(),
        queue: data.queue,
        is_supplying_fleets: data.is_supplying_fleets,
    }
}

fn parse_production_module_save_data(
    data: &ProductionModuleSaveData,
) -> (ProducerId, ProductionModule) {
    (
        data.module_id,
        ProductionModule {
            amount: data.amount,
            queued_recipes: data
                .queued_recipes
                .iter()
                .map(|x| ProductionQueueElement {
                    recipe: x.recipe,
                    is_repeating: x.is_repeating,
                })
                .collect(),
            running_recipes: data
                .running_recipes
                .iter()
                .map(|x| RunningProductionQueueElement {
                    recipe: x.recipe,
                    started_at: x.started_at,
                    finished_at: x.finished_at,
                })
                .collect(),
        },
    )
}

pub fn parse_shipyard_module_save_data(
    data: &ShipyardModuleSaveData,
) -> (ShipyardModuleId, ShipyardModule) {
    (
        data.module_id,
        ShipyardModule {
            amount: data.amount,
            active: data
                .active
                .iter()
                .map(parse_active_shipyard_order)
                .collect(),
        },
    )
}

pub fn parse_active_shipyard_order(
    data: &ActiveShipyardOrderSaveData,
) -> OngoingShipConstructionOrder {
    OngoingShipConstructionOrder {
        ship_config: data.ship_config,
        fleet: data.fleet,
        finished_at: data.finished_at,
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case::start(0, 10, 2000, 10)]
    #[case::shortly_before_the_first_entry(199, 10, 2000, 10)]
    #[case::first_entry(200, 10, 2000, 9)]
    #[case::half_time(1000, 10, 2000, 5)]
    #[case::end(2000, 10, 2000, 0)]
    #[case::too_late(5000, 10, 2000, 0)]
    #[case::no_entries(1000, 0, 2000, 0)]
    #[case::as_fast_as_possible(0, 10, 0, 0)]
    fn entries_are_spread_evenly(
        #[case] time: u64,
        #[case] entries: usize,
        #[case] duration: u64,
        #[case] expected: usize,
    ) {
        let [time, duration] = [time, duration].map(Duration::from_millis);
        assert_eq!(expected, entries_after(time, entries, duration));
    }
}
