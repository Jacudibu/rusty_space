use crate::tasks::collect_task;
use bevy::color::ColorToComponents;
use bevy::ecs::system::SystemParam;
use bevy::platform::collections::HashSet;
use bevy::prelude::{Color, Entity, EntityRef, Has, Name, Query, Res, With, World};
use common::components::celestials::{Celestial, GasGiant, Planet};
use common::components::constant_velocity::ConstantVelocity;
use common::components::interaction_queue::InteractionQueue;
use common::components::production_facility::{ProductionFacility, ProductionModule};
use common::components::ship_behavior::ShipBehavior;
use common::components::ship_velocity::ShipVelocity;
use common::components::shipyard::Shipyard;
use common::components::task_kind::TaskKind;
use common::components::task_queue::{QueuedTask, TaskQueue};
use common::components::{
    Asteroid, AsteroidBelt, AutomaticTradeOrders, CargoCrate, ClosedGate, ConstantOrbit,
    ConstructionSite, DockingBay, EvilGate, Faction, FoundingDeadline, Gate, GateConnection,
    Generator, Guns, Health, IsDocked, LocalPlayerFaction, OnPlanet, Owner, Player, PulledBy,
    RespawningAsteroidData, Retreat, Rotation, Sector, SectorContents, SectorWithAsteroids,
    SectorWithCelestials, Ship, SimulationScale, Station, StationExtensions, StationIcon, TuggedBy,
    UnexploredGate, Workforce, Wreck,
};
use common::session_data::{Fleets, ShipConfigurationManifest, Wars};
use common::simulation_time::{SimulationTime, SimulationTimestamp};
use common::types::auto_mine_state::AutoMineState;
use common::types::entity_id_map::AllEntityIdMaps;
use common::types::entity_wrappers::{
    AsteroidEntity, GateEntity, SectorEntity, ShipEntity, TypedEntity,
};
use common::types::local_hex_position::LocalHexPosition;
use common::types::map_settings::MapSettings;
use common::types::persistent_entity_id::{
    ComponentWithPersistentId, NextPersistentIds, PersistentAsteroidId, PersistentEntityId,
    PersistentShipId,
};
use common::types::sector_position::SectorPosition;
use common::types::ship_behaviors::{
    AssignedTradeBehavior, AutoConstructBehavior, AutoHarvestBehavior, AutoMineBehavior,
    AutoRecycleBehavior, AutoTradeBehavior, FleetBehavior, FleetReserveBehavior, GuardBehavior,
    HoldPositionBehavior,
};
use common::types::universe_seed::UniverseSeed;
use economy::{BuyOrders, Inventory, SellOrders, TradeOrder};
use game_data::ENERGY_CELL_ITEM_ID;
use hexx::Hex;
use persistence::data::*;

/// Copies everything that's required to restore this universe later on.
///
/// Needs to be called in between two ticks: Halfway through one of them, there might be messages which still need to be
/// processed, and those aren't part of the result.
pub fn create_snapshot(world: &mut World) -> UniverseSaveData {
    match world.run_system_cached(collect) {
        Ok(snapshot) => snapshot,
        Err(error) => panic!("Unable to create a snapshot: {error:?}"),
    }
}

#[allow(clippy::too_many_arguments)]
fn collect(
    session: SessionParams,
    sectors: SectorParams,
    stations: StationParams,
    ships: ShipParams,
    evil_gates: Query<(&EvilGate, &Owner, &SectorPosition, Entity)>,
    cargo_crates: Query<(&CargoCrate, &SectorPosition, &Inventory)>,
    wrecks: Query<WreckData>,
    positions: Positions,
    ids: AllEntityIdMaps,
) -> UniverseSaveData {
    // The order of entities is random, sorting them makes sure that the same universe always results in the same file.
    let sector_data = sectors.collect_sectors(&positions, &ids);
    let targets = Targets::new(&ids, &sector_data);
    UniverseSaveData {
        session: session.collect(),
        sectors: sector_data,
        gate_pairs: sectors.collect_gate_pairs(&positions),
        unexplored_gates: sectors.collect_unexplored_gates(&positions),
        evil_gates: collect_evil_gates(evil_gates, &positions),
        stations: stations.collect(&positions, &ids),
        ships: ships.collect(&positions, &targets),
        cargo_crates: collect_cargo_crates(cargo_crates, &positions),
        wrecks: collect_wrecks(wrecks, &positions, &ids),
    }
}

/// Finds the ids of everything ships are interacting with.
pub(crate) struct Targets<'a, 'w> {
    pub ids: &'a AllEntityIdMaps<'w>,
    /// Doesn't contain any asteroids which are fading out. These still exist for a moment, but won't be saved.
    asteroids: HashSet<PersistentAsteroidId>,
}

impl<'a, 'w> Targets<'a, 'w> {
    fn new(ids: &'a AllEntityIdMaps<'w>, sectors: &[SectorSaveData]) -> Self {
        let fields = (sectors.iter()).filter_map(|x| x.features.asteroids.as_ref());
        let belts = (sectors.iter()).filter_map(|x| x.features.celestials.as_ref());
        let belts = belts.filter_map(|x| x.asteroid_belt.as_ref());
        let asteroids_in_fields = fields.flat_map(|x| &x.live_asteroids).map(|x| x.id);
        let asteroids_in_belts = belts.flat_map(|x| &x.asteroids).map(|x| x.id);
        Self {
            ids,
            asteroids: asteroids_in_fields.chain(asteroids_in_belts).collect(),
        }
    }

    pub fn get_id(&self, entity: &TypedEntity) -> Option<PersistentEntityId> {
        match entity {
            TypedEntity::Asteroid(asteroid) => self.get_asteroid_id(asteroid).map(Into::into),
            _ => self.ids.get_id(entity),
        }
    }

    pub fn get_asteroid_id(&self, asteroid: &AsteroidEntity) -> Option<PersistentAsteroidId> {
        let id = self.ids.asteroids.get_id(asteroid)?;
        self.asteroids.contains(id).then_some(*id)
    }
}

/// Turns positions into something that can be saved.
#[derive(SystemParam)]
pub(crate) struct Positions<'w, 's> {
    sectors: Query<'w, 's, &'static Sector>,
    positions: Query<'w, 's, &'static SectorPosition>,
    orbits: Query<'w, 's, &'static ConstantOrbit>,
}

impl Positions<'_, '_> {
    fn get(&self, entity: impl Into<Entity>) -> LocalHexPosition {
        let position = self
            .positions
            .get(entity.into())
            .expect("Everything should have a position");
        self.convert(position)
    }

    /// Not everything has something to orbit around.
    fn orbit(&self, entity: impl Into<Entity>) -> Option<OrbitSaveData> {
        self.orbits.get(entity.into()).ok().map(|x| OrbitSaveData {
            radius: x.radius(),
            start_angle: x.start_angle(),
            is_locked: x.is_locked(),
        })
    }

    pub fn convert(&self, position: &SectorPosition) -> LocalHexPosition {
        LocalHexPosition::new(self.coordinate(position.sector), position.local_position)
    }

    pub fn coordinate(&self, sector: SectorEntity) -> Hex {
        self.sectors
            .get(sector.into())
            .expect("Sectors should never disappear")
            .coordinate
    }
}

#[derive(SystemParam)]
struct SessionParams<'w, 's> {
    simulation_time: Res<'w, SimulationTime>,
    seed: Res<'w, UniverseSeed>,
    map_settings: Res<'w, MapSettings>,
    next_ids: Res<'w, NextPersistentIds>,
    local_player_faction: Option<Res<'w, LocalPlayerFaction>>,
    factions: Query<'w, 's, (&'static Faction, &'static Name)>,
    players: Query<'w, 's, (&'static Player, &'static Name)>,
    ship_configurations: Res<'w, ShipConfigurationManifest>,
    fleets: Res<'w, Fleets>,
    wars: Res<'w, Wars>,
}

impl SessionParams<'_, '_> {
    fn collect(&self) -> SessionSaveData {
        let mut factions: Vec<_> = self
            .factions
            .iter()
            .map(|(faction, name)| FactionSaveData {
                id: faction.faction_id,
                name: name.to_string(),
                players: faction.players.clone(),
                color: color_to_array(faction.faction_color),
            })
            .collect();
        factions.sort_by_key(|x| x.id);

        let mut players: Vec<_> = self
            .players
            .iter()
            .map(|(player, name)| PlayerSaveData {
                id: player.player_id,
                name: name.to_string(),
            })
            .collect();
        players.sort_by_key(|x| x.id);

        SessionSaveData {
            simulation_time: self.simulation_time.total(),
            tick: self.simulation_time.tick(),
            seed: *self.seed,
            map_settings: self.map_settings.clone(),
            next_ids: self.next_ids.clone(),
            factions,
            players,
            local_player_faction: self.local_player_faction.as_ref().map(|x| x.faction_id),
            fleets: self.fleets.clone(),
            wars: self.wars.clone(),
            ship_templates: ShipTemplateSaveData::from_manifest(&self.ship_configurations),
        }
    }
}

fn color_to_array(color: Color) -> [f32; 4] {
    color.to_srgba().to_f32_array()
}

#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
struct SectorParams<'w, 's> {
    sectors: Query<
        'w,
        's,
        (
            Entity,
            &'static Sector,
            &'static Name,
            Option<&'static Owner>,
            Option<&'static SectorWithAsteroids>,
            Option<&'static SectorWithCelestials>,
            Option<&'static AsteroidBelt>,
        ),
    >,
    asteroids_in_sectors: Query<'w, 's, &'static SectorContents<Asteroid>>,
    celestials_in_sectors: Query<'w, 's, &'static SectorContents<Celestial>>,
    asteroids: Query<
        'w,
        's,
        (
            &'static Asteroid,
            &'static SectorPosition,
            &'static Rotation,
            &'static ConstantVelocity,
        ),
    >,
    celestials: Query<
        'w,
        's,
        (
            Entity,
            &'static Celestial,
            &'static Name,
            Option<&'static Planet>,
            Option<&'static GasGiant>,
            Option<&'static InteractionQueue>,
        ),
    >,
    generators: Query<'w, 's, (&'static Generator, &'static Inventory)>,
    gates: Query<
        'w,
        's,
        (
            &'static Gate,
            Option<(&'static ClosedGate, &'static Inventory)>,
        ),
    >,
    gate_connections: Query<'w, 's, &'static GateConnection>,
    unexplored_gates: Query<'w, 's, (Entity, &'static UnexploredGate)>,
}

impl SectorParams<'_, '_> {
    fn collect_sectors(&self, positions: &Positions, ids: &AllEntityIdMaps) -> Vec<SectorSaveData> {
        let mut result: Vec<_> = self
            .sectors
            .iter()
            .map(
                |(entity, sector, name, owner, asteroids, celestials, belt)| SectorSaveData {
                    coordinate: sector.coordinate,
                    name: name.to_string(),
                    position: sector.position,
                    size: sector.size,
                    owner: owner.map(|x| x.faction_id),
                    features: SectorFeatureSaveData {
                        asteroids: asteroids.map(|x| self.collect_asteroids(entity, x)),
                        celestials: celestials
                            .map(|x| self.collect_celestials(entity, x, belt, positions, ids)),
                    },
                    generator: self.collect_generator(sector.coordinate, positions, ids),
                },
            )
            .collect();
        result.sort_by_key(|x| (x.coordinate.x, x.coordinate.y));
        result
    }

    fn collect_generator(
        &self,
        sector: Hex,
        positions: &Positions,
        ids: &AllEntityIdMaps,
    ) -> GeneratorSaveData {
        let entity = *ids
            .generators
            .get_entity(&sector)
            .expect("Every sector should have a generator");
        let (generator, inventory) = self
            .generators
            .get(entity.into())
            .expect("Generators should never disappear");

        let goods = inventory.inventory().iter();
        let goods = goods.map(|(item, element)| (*item, element.current));
        let mut goods: Vec<_> = goods
            .filter(|(item, amount)| *item != ENERGY_CELL_ITEM_ID && *amount > 0)
            .collect();
        goods.sort_unstable();

        GeneratorSaveData {
            local_position: positions.get(entity).local_position,
            orbit: positions.orbit(entity),
            energy_cells: Some(inventory.get(&ENERGY_CELL_ITEM_ID).map_or(0, |x| x.current)),
            cell_lasts_until: generator.cell_lasts_until,
            suppliers: generator.suppliers.iter().copied().collect(),
            upgrades: generator.upgrades.clone(),
            goods,
        }
    }

    fn collect_asteroids(
        &self,
        entity: Entity,
        sector: &SectorWithAsteroids,
    ) -> SectorAsteroidSaveData {
        // Asteroids which are fading out right now aren't part of this anymore, and already count as respawning.
        let mut live_asteroids: Vec<_> = self
            .asteroids_in_sectors
            .get(entity)
            .into_iter()
            .flat_map(|x| x.iter())
            .filter_map(|x| self.asteroids.get(x.into()).ok())
            .map(
                |(asteroid, position, rotation, velocity)| AsteroidSaveData {
                    id: asteroid.id(),
                    manifest_id: asteroid.manifest_id(),
                    ore_item_id: asteroid.ore_item_id,
                    ore_current: asteroid.ore_remaining,
                    ore_max: asteroid.ore_max,
                    position: position.local_position,
                    rotation: rotation.as_radians(),
                    velocity: velocity.velocity(),
                    angular_velocity: velocity.sprite_rotation(),
                    lifetime: asteroid.despawn_timestamp,
                    origin: asteroid.changed_origin(),
                },
            )
            .collect();
        live_asteroids.sort_by_key(|x| x.id);

        let mut respawning_asteroids: Vec<_> = sector
            .asteroid_respawns
            .values()
            .flatten()
            .map(|x| collect_respawning_asteroid(&x.0))
            .collect();
        respawning_asteroids.sort_by_key(|x| x.id);

        SectorAsteroidSaveData {
            average_velocity: *sector.average_velocity(),
            asteroid_materials: sector.asteroid_types().clone(),
            live_asteroids,
            respawning_asteroids,
        }
    }

    fn collect_celestials(
        &self,
        entity: Entity,
        sector: &SectorWithCelestials,
        belt: Option<&AsteroidBelt>,
        positions: &Positions,
        ids: &AllEntityIdMaps,
    ) -> SectorCelestialsSaveData {
        let mut celestials: Vec<_> = self
            .celestials_in_sectors
            .get(entity)
            .into_iter()
            .flat_map(|x| x.iter())
            .filter_map(|x| self.celestials.get(x.into()).ok())
            .map(|(entity, celestial, name, planet, gas_giant, queue)| {
                let kind = match (planet, gas_giant) {
                    (Some(planet), _) => CelestialKindSaveData::Terrestrial {
                        ores: planet.ores.clone(),
                    },
                    (None, Some(gas_giant)) => CelestialKindSaveData::GasGiant {
                        resources: gas_giant.resources.clone(),
                    },
                    (None, None) => CelestialKindSaveData::Star,
                };

                IndividualSectorCelestialSaveData {
                    id: celestial.id,
                    kind,
                    name: name.to_string(),
                    mass: celestial.mass,
                    local_position: positions.get(entity).local_position,
                    orbit: positions.orbit(entity),
                    interaction_queue: queue.map_or(Default::default(), |x| {
                        InteractionQueueSaveData {
                            interacting: collect_ship_ids(x.interacting_ships(), ids),
                            waiting: collect_ship_ids(x.waiting_queue(), ids),
                        }
                    }),
                }
            })
            .collect();
        celestials.sort_by_key(|x| x.id);

        SectorCelestialsSaveData {
            center_mass: sector.center_mass,
            celestials,
            asteroid_belt: belt.map(|x| self.collect_asteroid_belt(entity, x, positions)),
        }
    }

    fn collect_asteroid_belt(
        &self,
        entity: Entity,
        belt: &AsteroidBelt,
        positions: &Positions,
    ) -> AsteroidBeltSaveData {
        let contents = self.asteroids_in_sectors.get(entity).into_iter();
        let mut asteroids: Vec<_> = contents
            .flat_map(|x| x.iter())
            .filter_map(|x| Some((x, self.asteroids.get(x.into()).ok()?)))
            .map(
                |(entity, (asteroid, position, rotation, velocity))| BeltAsteroidSaveData {
                    id: asteroid.id(),
                    manifest_id: asteroid.manifest_id(),
                    ore_current: asteroid.ore_remaining,
                    ore_max: asteroid.ore_max,
                    local_position: position.local_position,
                    orbit: positions.orbit(Entity::from(entity)),
                    rotation: rotation.as_radians(),
                    angular_velocity: velocity.sprite_rotation(),
                },
            )
            .collect();
        asteroids.sort_by_key(|x| x.id);

        AsteroidBeltSaveData {
            area: belt.area(),
            asteroids,
        }
    }

    fn collect_gate_pairs(&self, positions: &Positions) -> Vec<GatePairSaveData> {
        let mut result: Vec<_> = self
            .gate_connections
            .iter()
            .map(|connection| GatePairSaveData {
                from: self.collect_gate(connection.from, positions),
                to: self.collect_gate(connection.to, positions),
            })
            .collect();
        result.sort_by_key(|x| x.from.id);
        result
    }

    fn collect_unexplored_gates(&self, positions: &Positions) -> Vec<UnexploredGateSaveData> {
        let mut result: Vec<_> = self
            .unexplored_gates
            .iter()
            .map(|(entity, gate)| UnexploredGateSaveData {
                gate: self.collect_gate(entity.into(), positions),
                leads_to: gate.leads_to,
                leads_to_name: gate.leads_to_name.clone(),
                leads_to_position: gate.leads_to_position,
            })
            .collect();
        result.sort_by_key(|x| x.gate.id);
        result
    }

    fn collect_gate(&self, entity: GateEntity, positions: &Positions) -> GateSaveData {
        let (gate, closed) = self
            .gates
            .get(entity.into())
            .expect("Gates should never disappear");

        GateSaveData {
            id: gate.id(),
            position: positions.get(entity),
            orbit: positions.orbit(entity),
            closed: closed.map(|(gate, inventory)| ClosedGateSaveData {
                required_goods: gate.required_goods.iter().map(|(x, n)| (*x, *n)).collect(),
                delivered_goods: collect_inventory(inventory),
                suppliers: gate.suppliers.iter().copied().collect(),
            }),
        }
    }
}

fn collect_respawning_asteroid(data: &RespawningAsteroidData) -> AsteroidRespawnSaveData {
    AsteroidRespawnSaveData {
        id: data.id,
        manifest_id: data.item_id,
        ore_max: data.ore_max,
        position: data.local_respawn_position,
        velocity: data.velocity,
        angular_velocity: data.angular_velocity,
        timestamp: data.timestamp,
    }
}

#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
struct StationParams<'w, 's> {
    stations: Query<
        'w,
        's,
        (
            Entity,
            &'static Station,
            &'static Name,
            &'static Owner,
            &'static Inventory,
            (Option<&'static DockingBay>, &'static StationExtensions),
            &'static StationIcon,
            &'static Workforce,
            (
                Option<&'static ProductionFacility>,
                Option<&'static Shipyard>,
            ),
            (&'static BuyOrders, &'static SellOrders),
            Has<AutomaticTradeOrders>,
            (
                Option<&'static OnPlanet>,
                Option<&'static Health>,
                Option<&'static Guns>,
            ),
        ),
    >,
    construction_sites: Query<
        'w,
        's,
        (
            &'static ConstructionSite,
            &'static Inventory,
            Option<&'static FoundingDeadline>,
        ),
    >,
}

impl StationParams<'_, '_> {
    fn collect(&self, positions: &Positions, ids: &AllEntityIdMaps) -> Vec<StationSaveData> {
        let mut result: Vec<_> = self
            .stations
            .iter()
            .map(
                |(
                    entity,
                    station,
                    name,
                    owner,
                    inventory,
                    (docking_bay, extensions),
                    icon,
                    workforce,
                    (production, shipyard),
                    (buy_orders, sell_orders),
                    has_automatic_orders,
                    (on_planet, health, guns),
                )| StationSaveData {
                    id: station.id,
                    name: name.to_string(),
                    icon: icon.clone(),
                    owner: owner.faction_id,
                    position: positions.get(entity),
                    orbit: positions.orbit(entity),
                    inventory: Some(collect_inventory(inventory)),
                    docking_bay: docking_bay
                        .map(|x| collect_docking_bay(x, ids))
                        .unwrap_or_default(),
                    production_modules: production.map(collect_production),
                    shipyard_modules: shipyard.map(collect_shipyard),
                    workforce: collect_workforce(workforce),
                    damage: health.and_then(collect_damage),
                    storage_modules: extensions
                        .storage_modules
                        .iter()
                        .map(|(id, amount)| (*id, *amount))
                        .collect(),
                    docking_modules: extensions
                        .docking_modules
                        .iter()
                        .map(|(id, amount)| (*id, *amount))
                        .collect(),
                    defense_modules: extensions
                        .defense_modules
                        .iter()
                        .map(|(id, amount)| (*id, *amount))
                        .collect(),
                    recycling_modules: extensions
                        .recycling_modules
                        .iter()
                        .map(|(id, amount)| (*id, *amount))
                        .collect(),
                    guns_ready_at: collect_cooldowns(guns),
                    buy_orders: (!has_automatic_orders).then(|| collect_buy_orders(buy_orders)),
                    sell_orders: (!has_automatic_orders).then(|| collect_sell_orders(sell_orders)),
                    construction_site: station
                        .construction_site
                        .and_then(|x| self.construction_sites.get(x.into()).ok())
                        .map(|(site, inventory, founding)| ConstructionSiteSaveData {
                            id: site.id,
                            repairs: site.repairs.clone(),
                            queue: site.build_order.clone(),
                            replaced_modules: site
                                .replaced_modules
                                .iter()
                                .map(|(id, amount)| (*id, *amount))
                                .collect(),
                            inventory: collect_inventory(inventory),
                            founding: founding.map(|x| FoundingSaveData {
                                construction: x.construction,
                                missing_items: x.missing_items,
                            }),
                        }),
                    colony: on_planet
                        .and_then(|x| ids.celestials.get_id(&x.planet()))
                        .map(|planet| ColonySaveData {
                            planet: *planet,
                            buildings: extensions
                                .buildings
                                .iter()
                                .map(|(id, amount)| (*id, *amount))
                                .collect(),
                        }),
                },
            )
            .collect();
        result.sort_by_key(|x| x.id);
        result
    }
}

fn collect_cooldowns(guns: Option<&Guns>) -> Vec<SimulationTimestamp> {
    let guns = guns.into_iter().flat_map(|x| x.iter());
    guns.map(|x| x.ready_at).collect()
}

fn collect_workforce(workforce: &Workforce) -> WorkforceSaveData {
    let supplied_until = workforce.supplied_until.iter();
    WorkforceSaveData {
        happiness: workforce.happiness,
        supplied_until: supplied_until.map(|(item, x)| (*item, *x)).collect(),
        declined_supplies: workforce.declined_supplies.iter().copied().collect(),
    }
}

fn collect_inventory(inventory: &Inventory) -> InventorySaveData {
    let mut items: Vec<_> = inventory
        .inventory()
        .iter()
        .filter(|(_, element)| element.current > 0)
        .map(|(item, element)| (*item, element.current))
        .collect();
    items.sort();
    InventorySaveData { items }
}

fn collect_docking_bay(docking_bay: &DockingBay, ids: &AllEntityIdMaps) -> DockingBaySaveData {
    let sorted = |mut ships: Vec<PersistentShipId>| {
        ships.sort();
        ships
    };

    DockingBaySaveData {
        dock_queue: collect_ship_ids(docking_bay.dock_queue(), ids),
        undock_queue: collect_ship_ids(docking_bay.undock_queue(), ids),
        inbound: sorted(collect_ship_ids(docking_bay.inbound_ships(), ids)),
        outbound: sorted(collect_ship_ids(docking_bay.outbound_ships(), ids)),
    }
}

fn collect_ship_ids<'a>(
    ships: impl IntoIterator<Item = &'a ShipEntity>,
    ids: &AllEntityIdMaps,
) -> Vec<PersistentShipId> {
    ships
        .into_iter()
        .filter_map(|x| ids.ships.get_id(x))
        .copied()
        .collect()
}

fn collect_production(production: &ProductionFacility) -> ProductionSaveData {
    let collect_module = |module: &ProductionModule, module_id| ProductionModuleSaveData {
        module_id,
        amount: module.amount,
        running_recipes: module
            .running_recipes
            .iter()
            .map(|x| RunningProductionModuleQueueElementSaveData {
                recipe: x.recipe,
                started_at: x.started_at,
                finished_at: x.finished_at,
            })
            .collect(),
        queued_recipes: module
            .queued_recipes
            .iter()
            .map(|x| ProductionModuleQueueElementSaveData {
                recipe: x.recipe,
                is_repeating: x.is_repeating,
            })
            .collect(),
    };

    let mut modules: Vec<_> = production
        .modules
        .iter()
        .map(|(id, module)| collect_module(module, *id))
        .collect();
    modules.sort_by_key(|x| x.module_id);
    ProductionSaveData { modules }
}

fn collect_shipyard(shipyard: &Shipyard) -> ShipyardSaveData {
    let mut modules: Vec<_> = shipyard
        .modules
        .iter()
        .map(|(id, module)| ShipyardModuleSaveData {
            module_id: *id,
            amount: module.amount,
            active: module
                .active
                .iter()
                .map(|x| ActiveShipyardOrderSaveData {
                    finished_at: x.finished_at,
                    ship_config: x.ship_config,
                    fleet: x.fleet,
                })
                .collect(),
        })
        .collect();
    modules.sort_by_key(|x| x.module_id);

    ShipyardSaveData {
        is_supplying_fleets: shipyard.is_supplying_fleets,
        queue: shipyard.queue.clone(),
        modules,
    }
}

fn collect_buy_orders(orders: &BuyOrders) -> SerializedBuyOrder {
    let mut orders: Vec<_> = orders
        .orders()
        .iter()
        .map(|(item_id, data)| SerializedBuyOrderData {
            item_id: *item_id,
            buy_up_to: Some(data.buy_up_to),
            price_setting: Some(data.price_setting),
        })
        .collect();
    orders.sort_by_key(|x| x.item_id);
    SerializedBuyOrder { orders }
}

fn collect_sell_orders(orders: &SellOrders) -> SerializedSellOrder {
    let mut orders: Vec<_> = orders
        .orders()
        .iter()
        .map(|(item_id, data)| SerializedSellOrderData {
            item_id: *item_id,
            keep_at_least: Some(data.keep_at_least),
            price_setting: Some(data.price_setting),
        })
        .collect();
    orders.sort_by_key(|x| x.item_id);
    SerializedSellOrder { orders }
}

fn collect_evil_gates(
    evil_gates: Query<(&EvilGate, &Owner, &SectorPosition, Entity)>,
    positions: &Positions,
) -> Vec<EvilGateSaveData> {
    let evil_gates = evil_gates.iter();
    let mut result: Vec<_> = evil_gates
        .map(|(gate, owner, position, entity)| EvilGateSaveData {
            id: gate.id(),
            owner: owner.faction_id,
            position: positions.convert(position),
            orbit: positions.orbit(entity),
            settings: gate.settings,
            last_spawn: gate.last_spawn,
            raiders: gate.raiders,
        })
        .collect();
    result.sort_by_key(|x| x.id);
    result
}

fn collect_cargo_crates(
    cargo_crates: Query<(&CargoCrate, &SectorPosition, &Inventory)>,
    positions: &Positions,
) -> Vec<CargoCrateSaveData> {
    let mut result: Vec<_> = cargo_crates
        .iter()
        .map(|(cargo_crate, position, inventory)| CargoCrateSaveData {
            id: cargo_crate.id(),
            position: positions.convert(position),
            inventory: collect_inventory(inventory),
        })
        .collect();
    result.sort_by_key(|x| x.id);
    result
}

type WreckData = (
    &'static Wreck,
    &'static SectorPosition,
    &'static Rotation,
    &'static Inventory,
    Option<&'static TuggedBy>,
    Option<&'static PulledBy>,
);

fn collect_wrecks(
    wrecks: Query<WreckData>,
    positions: &Positions,
    ids: &AllEntityIdMaps,
) -> Vec<WreckSaveData> {
    let mut result: Vec<_> = wrecks
        .iter()
        .map(
            |(wreck, position, rotation, inventory, tugged_by, pulled_by)| WreckSaveData {
                id: wreck.id(),
                config_id: wreck.config_id(),
                position: positions.convert(position),
                rotation: rotation.as_radians(),
                tugged_by: tugged_by.and_then(|x| ids.ships.get_id(&x.ship()).copied()),
                pulled_by: pulled_by.and_then(|x| {
                    Some(PulledBySaveData {
                        station: *ids.stations.get_id(&x.station)?,
                        module: x.module,
                        step: x.step,
                    })
                }),
                parts: wreck.parts().clone(),
                inventory: collect_inventory(inventory),
            },
        )
        .collect();
    result.sort_by_key(|x| x.id);
    result
}

#[derive(SystemParam)]
struct ShipParams<'w, 's> {
    ships: Query<'w, 's, EntityRef<'static>, With<Ship>>,
}

impl ShipParams<'_, '_> {
    fn collect(&self, positions: &Positions, targets: &Targets) -> Vec<ShipSaveData> {
        let mut result: Vec<_> = self
            .ships
            .iter()
            .filter_map(|ship| {
                let result = collect_ship(ship, positions, targets);
                if result.is_none() {
                    bevy::log::error!("Unable to save {}, it's incomplete!", ship.id());
                }
                result
            })
            .collect();
        result.sort_by_key(|x| x.id);
        result
    }
}

fn collect_ship(
    entity: EntityRef,
    positions: &Positions,
    targets: &Targets,
) -> Option<ShipSaveData> {
    let ship = entity.get::<Ship>()?;
    let position = entity.get::<SectorPosition>()?;
    let velocity = entity.get::<ShipVelocity>()?;
    let (behavior, next_idle_update) = collect_behavior(entity)?;

    let task_queue = entity.get::<TaskQueue>()?;
    let active_task = task_queue.active_task().and_then(|x| {
        // The queue only knows what the ship is doing, but not how far it is
        let kind = TaskKind::from_active_task_of(entity)?;
        Some(QueuedTask { id: x.id, kind })
    });

    Some(ShipSaveData {
        id: ship.id(),
        config_id: ship.config_id(),
        owner: entity.get::<Owner>()?.faction_id,
        name: entity.get::<Name>()?.to_string(),
        position: positions.convert(position),
        forward_velocity: velocity.forward,
        rotation: entity.get::<Rotation>()?.as_radians(),
        angular_velocity: velocity.angular,
        scale: entity.get::<SimulationScale>()?.scale,
        behavior,
        next_idle_update,
        docked_at: entity.get::<IsDocked>().and_then(|x| targets.get_id(&x.at)),
        active_task: active_task.map(|x| collect_queued_task(&x, positions, targets)),
        queued_tasks: task_queue
            .queue
            .iter()
            .map(|x| collect_queued_task(x, positions, targets))
            .collect(),
        inventory: collect_inventory(entity.get::<Inventory>()?),
        damage: collect_damage(entity.get::<Health>()?),
        guns_ready_at: collect_cooldowns(entity.get::<Guns>()),
        retreat: entity.get::<Retreat>().map(|x| RetreatSaveData {
            from: positions.convert(&x.from),
            next_update: x.next_update,
            is_complete_resupply: x.is_complete_resupply,
        }),
    })
}

fn collect_damage(health: &Health) -> Option<DamageSaveData> {
    let has_been_hit = health.last_hit() != SimulationTimestamp::MIN;
    has_been_hit.then(|| DamageSaveData {
        hull: health.hull(),
        shield: health.shield_after_last_hit(),
        last_hit: health.last_hit(),
    })
}

fn collect_behavior(entity: EntityRef) -> Option<(ShipBehaviorSaveData, SimulationTimestamp)> {
    if let Some(x) = entity.get::<ShipBehavior<AutoTradeBehavior>>() {
        return Some((ShipBehaviorSaveData::AutoTrade, x.next_idle_update));
    }
    if let Some(x) = entity.get::<ShipBehavior<AssignedTradeBehavior>>() {
        let assignment = x.assignment;
        let behavior = ShipBehaviorSaveData::AssignedTrade { assignment };
        return Some((behavior, x.next_idle_update));
    }
    if let Some(x) = entity.get::<ShipBehavior<AutoConstructBehavior>>() {
        return Some((ShipBehaviorSaveData::AutoConstruct, x.next_idle_update));
    }
    if let Some(x) = entity.get::<ShipBehavior<AutoRecycleBehavior>>() {
        let behavior = ShipBehaviorSaveData::AutoRecycle { station: x.station };
        return Some((behavior, x.next_idle_update));
    }
    if let Some(x) = entity.get::<ShipBehavior<AutoMineBehavior>>() {
        let behavior = ShipBehaviorSaveData::AutoMine {
            mined_ore: x.mined_ore,
            state: collect_auto_mine_state(x.state),
        };
        return Some((behavior, x.next_idle_update));
    }
    if let Some(x) = entity.get::<ShipBehavior<AutoHarvestBehavior>>() {
        let behavior = ShipBehaviorSaveData::AutoHarvest {
            harvested_gas: x.harvested_gas,
            state: collect_auto_mine_state(x.state),
        };
        return Some((behavior, x.next_idle_update));
    }
    if let Some(x) = entity.get::<ShipBehavior<FleetBehavior>>() {
        let behavior = ShipBehaviorSaveData::Fleet {
            fleet: x.fleet,
            is_with_fleet: x.is_with_fleet,
            is_replacement: x.is_replacement,
        };
        return Some((behavior, x.next_idle_update));
    }
    if let Some(x) = entity.get::<ShipBehavior<FleetReserveBehavior>>() {
        return Some((ShipBehaviorSaveData::FleetReserve, x.next_idle_update));
    }
    if let Some(x) = entity.get::<ShipBehavior<GuardBehavior>>() {
        return Some((ShipBehaviorSaveData::Guard, x.next_idle_update));
    }
    if let Some(x) = entity.get::<ShipBehavior<HoldPositionBehavior>>() {
        return Some((ShipBehaviorSaveData::HoldPosition, x.next_idle_update));
    }
    None
}

fn collect_auto_mine_state(state: AutoMineState) -> AutoMineStateSaveData {
    match state {
        AutoMineState::Mining => AutoMineStateSaveData::Mining,
        AutoMineState::Trading => AutoMineStateSaveData::Trading,
    }
}

fn collect_queued_task(
    task: &QueuedTask,
    positions: &Positions,
    targets: &Targets,
) -> QueuedTaskSaveData {
    QueuedTaskSaveData {
        id: task.id,
        task: collect_task(&task.kind, positions, targets),
    }
}
