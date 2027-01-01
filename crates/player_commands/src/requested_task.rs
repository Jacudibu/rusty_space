use crate::execution::PlayerCommandError;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Entity, Query, Res, With};
use common::components::task_kind::TaskKind;
use common::components::{Health, Owner, Sector};
use common::constants;
use common::session_data::{FleetOrder, Wars};
use common::types::entity_id_map::AllEntityIdMaps;
use common::types::entity_wrappers::{SectorEntity, TypedEntity};
use common::types::local_hex_position::LocalHexPosition;
use common::types::map_layout::MapLayout;
use common::types::persistent_entity_id::{
    PersistentAsteroidId, PersistentCelestialId, PersistentConstructionSiteId, PersistentEntityId,
    PersistentFactionId, PersistentShipId, PersistentStationId, PersistentWreckId,
};
use common::types::sector_position::SectorPosition;
use common::types::ship_tasks::{
    Attack, Construct, DockAtEntity, DropCargo, Follow, HarvestGas, MineAsteroid, MoveToEntity,
    MoveToPosition, MoveToSector, RecycleWreck, Repair,
};
use economy::ExchangeWareData;
use game_data::{ItemId, ItemManifest};
use hexx::Hex;
use serde::{Deserialize, Serialize};
use ship_ai::DockingPlaces;

/// Everything a player can tell a ship to do.
///
/// Ships take care of everything that's necessary to get there, such as undocking or travelling to another sector.
/// That's also what all the other kinds of tasks are for, so there's no need to ask for any of them.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum RequestedTask {
    /// Follows the target wherever it goes, and fires at it until nothing is left. Only possible for enemies.
    Attack {
        /// Either a ship or a station.
        target: PersistentEntityId,
    },
    Construct {
        target: PersistentConstructionSiteId,
    },
    DockAtEntity {
        target: PersistentEntityId,
    },
    /// Flies to the position, and leaves some of its cargo there.
    DropCargo {
        position: LocalHexPosition,
        item: ItemId,
        amount: u32,
    },
    /// Ships only have to dock for that if the target is a station, or a construction site on a planet with a spaceport.
    ExchangeWares {
        target: PersistentEntityId,
        /// From the ship's point of view.
        data: ExchangeWareData,
    },
    /// Stays close to the target until the ship gets something else to do.
    Follow {
        target: PersistentShipId,
    },
    HarvestGas {
        target: PersistentCelestialId,
        gas: ItemId,
    },
    MineAsteroid {
        target: PersistentAsteroidId,
    },
    /// Stops right next to the target.
    MoveToEntity {
        target: PersistentEntityId,
    },
    MoveToPosition {
        position: LocalHexPosition,
    },
    MoveToSector {
        sector: Hex,
    },
    /// Takes the wreck to one of our stations, which takes it apart. Ships need a tractor beam for that.
    RecycleWreck {
        target: PersistentWreckId,
        station: PersistentStationId,
    },
    /// Docks at one of our shipyards, which repairs as much as it has materials for.
    Repair {
        target: PersistentStationId,
    },
}

/// Turns [RequestedTask]s into something ships are able to work with.
#[derive(SystemParam)]
pub(crate) struct TaskResolver<'w, 's> {
    ids: AllEntityIdMaps<'w>,
    items: Res<'w, ItemManifest>,
    map_layout: Res<'w, MapLayout>,
    sectors: Query<'w, 's, &'static Sector>,
    docking_places: DockingPlaces<'w, 's>,
    /// Everything that can be attacked.
    targets: Query<'w, 's, &'static Owner, With<Health>>,
    wars: Res<'w, Wars>,
}

impl TaskResolver<'_, '_> {
    /// Makes sure that everything that's mentioned by the task really exists.
    ///
    /// Whether a specific ship is able to do this gets checked once it starts planning, see `TaskLifecycle::create_tasks`.
    pub fn resolve(&self, task: &RequestedTask) -> Result<TaskKind, PlayerCommandError> {
        Ok(match task {
            RequestedTask::Attack { target } => Attack {
                target: self.target(target)?,
                pursue: true,
            }
            .into(),
            RequestedTask::Construct { target } => Construct {
                target: found(self.ids.construction_sites.get_entity(target), target)?,
            }
            .into(),
            RequestedTask::DockAtEntity { target } => DockAtEntity {
                target: self.target(target)?,
            }
            .into(),
            RequestedTask::DropCargo {
                position,
                item,
                amount,
            } => {
                self.check_item(*item)?;
                DropCargo::new(self.position(position)?, *item, *amount).into()
            }
            RequestedTask::ExchangeWares { target, data } => {
                self.check_item(data.item_id())?;
                self.docking_places.create_task(self.target(target)?, *data)
            }
            RequestedTask::Follow { target } => Follow {
                target: found(self.ids.ships.get_entity(target), target)?,
            }
            .into(),
            RequestedTask::HarvestGas { target, gas } => {
                let target = found(self.ids.celestials.get_entity(target), target)?;
                HarvestGas::new(target, *gas).into()
            }
            RequestedTask::MineAsteroid { target } => {
                MineAsteroid::new(found(self.ids.asteroids.get_entity(target), target)?).into()
            }
            RequestedTask::MoveToEntity { target } => MoveToEntity {
                target: self.target(target)?,
                stop_at_target: true,
                desired_distance_to_target: constants::DOCKING_DISTANCE_TO_STATION,
            }
            .into(),
            RequestedTask::MoveToPosition { position } => MoveToPosition {
                sector_position: self.position(position)?,
            }
            .into(),
            RequestedTask::MoveToSector { sector } => MoveToSector {
                sector: self.sector(*sector)?,
            }
            .into(),
            RequestedTask::RecycleWreck { target, station } => {
                let wreck = found(self.ids.wrecks.get_entity(target), target)?;
                let station = found(self.ids.stations.get_entity(station), station)?;
                RecycleWreck::new(wreck, station).into()
            }
            RequestedTask::Repair { target } => {
                Repair::new(found(self.ids.stations.get_entity(target), target)?).into()
            }
        })
    }

    /// Makes sure that it's possible for ships to be there.
    pub fn position(
        &self,
        position: &LocalHexPosition,
    ) -> Result<SectorPosition, PlayerCommandError> {
        let sector = self.sector(position.sector)?;
        let is_inside = self.sectors.get(sector.into()).is_ok_and(|x| {
            self.map_layout
                .is_within_sector(x.size, position.local_position)
        });
        if !is_inside {
            return Err(PlayerCommandError::NotWithinSector);
        }
        Ok(SectorPosition::new(sector, position.local_position))
    }

    pub fn check_fleet_order(
        &self,
        faction: PersistentFactionId,
        order: &FleetOrder,
    ) -> Result<(), PlayerCommandError> {
        match order {
            FleetOrder::Move(position)
            | FleetOrder::Clear(position)
            | FleetOrder::Defend(position) => self.position(position).map(|_| ()),
            FleetOrder::Attack(target) => {
                let entity = Entity::from(self.target(target)?);
                let owner = self.targets.get(entity).ok();
                match owner.is_some_and(|x| self.wars.are_enemies(faction, x.faction_id)) {
                    true => Ok(()),
                    false => Err(PlayerCommandError::NotAnEnemy(target.clone())),
                }
            }
            FleetOrder::Escort(ship) => self.target(&(*ship).into()).map(|_| ()),
        }
    }

    fn target(&self, id: &PersistentEntityId) -> Result<TypedEntity, PlayerCommandError> {
        let target = self.ids.get_entity(id);
        target.ok_or_else(|| PlayerCommandError::TargetDoesNotExist(id.clone()))
    }

    fn sector(&self, coordinates: Hex) -> Result<SectorEntity, PlayerCommandError> {
        found(self.ids.sectors.get_entity(&coordinates), &coordinates)
    }

    fn check_item(&self, item: ItemId) -> Result<(), PlayerCommandError> {
        match self.items.get(&item) {
            Some(_) => Ok(()),
            None => Err(PlayerCommandError::UnknownItem(item)),
        }
    }
}

fn found<'a, T: Copy, Id>(entity: Option<&T>, id: &'a Id) -> Result<T, PlayerCommandError>
where
    PersistentEntityId: From<&'a Id>,
{
    entity
        .copied()
        .ok_or_else(|| PlayerCommandError::TargetDoesNotExist(id.into()))
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::{IssuedPlayerCommand, PlayerCommand, PlayerCommandsPlugin, PossibleOrders};
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::{App, Entity, Vec2};
    use common::commands::TaskInsertionMode;
    use common::components::celestials::{Celestial, GasGiant, Star};
    use common::components::{
        Asteroid, CargoCrate, ConstructionSite, LocalPlayerFaction, Owner, Ship, Station, Wreck,
    };
    use common::session_data::Wars;
    use common::session_data::ship_configs::{
        MOCK_CONSTRUCTION_SHIP_CONFIG_ID, MOCK_HARVESTING_SHIP_CONFIG_ID,
        MOCK_MINING_SHIP_CONFIG_ID, MOCK_TRANSPORT_SHIP_CONFIG_ID,
    };
    use common::types::celestial_mass::{CelestialMass, SolarMass};
    use common::types::entity_id_map::{GateIdMap, GeneratorIdMap, SectorIdMap};
    use common::types::module_plan::ModuleChanges;
    use common::types::persistent_entity_id::{
        ComponentWithPersistentId, PersistentCargoCrateId, PersistentFactionId, PersistentGateId,
        PersistentStationId,
    };
    use economy::ExchangeWareData::{Buy, Sell};
    use game_data::{
        ConstructableModuleId, ENERGY_CELL_ITEM_ID as ENERGY_CELLS, HYDROGEN_ITEM_ID as HYDROGEN,
        IRON_ORE_ITEM_ID as IRON, RECYCLING_MODULE_T1_ID, SILICA_ITEM_ID as SILICA,
        STORAGE_MODULE_T0_ID,
    };
    use persistence::data::{CelestialKindSaveData, InventorySaveData, ShipBehaviorSaveData};
    use rstest::rstest;
    use ship_ai::ShipAiPlugin;
    use simulation::plugin::SimulationPlugin;
    use test_utils::helpers::*;
    use test_utils::test_app::{FIGHTER_SHIP_CONFIG_ID, TUG_SHIP_CONFIG_ID, TestApp};
    use universe_builder::celestial_builder::SectorCelestialBuilder;

    const TRANSPORTER: &str = "Transporter";
    const MINER: &str = "Miner";
    const HARVESTER: &str = "Harvester";
    const BUILDER: &str = "Builder";
    const FIGHTER: &str = "Fighter";
    const TUG: &str = "Tug";
    /// Except for the fighter, which is only necessary for a single task.
    const EVERYONE: [&str; 4] = [TRANSPORTER, MINER, HARVESTER, BUILDER];
    /// There's no way to get there, because its only gate is closed.
    const ISOLATED_SECTOR: Hex = Hex::new(0, 5);

    /// One ship of every kind, and something to do for each one of them.
    struct TestUniverse {
        app: App,
        owner: PersistentFactionId,
        asteroid: PersistentAsteroidId,
        cargo_crate: PersistentCargoCrateId,
        /// Within our own sector, and on the other side.
        closed_gates: [PersistentGateId; 2],
        construction_site: PersistentConstructionSiteId,
        gas_giant: PersistentCelestialId,
        star: PersistentCelestialId,
        station: PersistentStationId,
        /// Belongs to someone else.
        other_station: PersistentStationId,
        /// Belongs to someone else as well.
        other_ship: PersistentShipId,
        transporter: PersistentShipId,
        wreck: PersistentWreckId,
    }

    impl TestUniverse {
        fn new() -> Self {
            let mut universe = TestApp::default()
                .with_one_tick_per_update()
                .with_setup(|app| {
                    app.add_plugins((PlayerCommandsPlugin, SimulationPlugin, ShipAiPlugin));
                });
            let owner = PersistentFactionId::next();
            universe
                .sectors
                .add(LEFT_SECTOR)
                .with_owner(owner)
                .with_energy_cells(50)
                .with_generator_at(Vec2::new(-200.0, 0.0))
                .with_asteroids(stationary_iron_asteroid(100, Vec2::new(0.0, -200.0)));
            universe
                .sectors
                .add(RIGHT_SECTOR)
                .with_celestial(
                    SectorCelestialBuilder::new(CelestialKindSaveData::Star, Vec2::ZERO)
                        .with_mass(CelestialMass::SolarMass(SolarMass::from_solar_mass(1, 0))),
                )
                .with_celestial(SectorCelestialBuilder::new(
                    CelestialKindSaveData::GasGiant {
                        resources: vec![HYDROGEN],
                    },
                    Vec2::new(0.0, 100.0),
                ));
            universe.sectors.add(ISOLATED_SECTOR);
            universe
                .gate_pairs
                .add(left(300.0, 0.0), right(-300.0, 0.0));
            let isolated = LocalHexPosition::new(ISOLATED_SECTOR, Vec2::ZERO);
            let gate_pairs = &mut universe.gate_pairs;
            let closed_gates = gate_pairs.add_closed(left(-300.0, 0.0), isolated, [(IRON, 10)]);
            let closed_gates = [closed_gates.from.id, closed_gates.to.id];

            for (name, x, owner) in [
                ("Station", 0.0, owner),
                ("Other Station", 200.0, PersistentFactionId::next()),
            ] {
                universe
                    .stations
                    .add(left(x, 200.0), name, owner)
                    .with_basic_modules()
                    .with_recycling(1, RECYCLING_MODULE_T1_ID)
                    .inventory = Some(InventorySaveData::default());
            }
            for (index, (name, config)) in [
                (TRANSPORTER, MOCK_TRANSPORT_SHIP_CONFIG_ID),
                (MINER, MOCK_MINING_SHIP_CONFIG_ID),
                (HARVESTER, MOCK_HARVESTING_SHIP_CONFIG_ID),
                (BUILDER, MOCK_CONSTRUCTION_SHIP_CONFIG_ID),
            ]
            .into_iter()
            .enumerate()
            {
                let position = left(index as f32 * 20.0, 0.0);
                let behavior = ShipBehaviorSaveData::HoldPosition;
                universe
                    .ships
                    .add(config, position, 0.0, name, behavior, owner);
            }

            universe.ships.add(
                FIGHTER_SHIP_CONFIG_ID,
                left(-20.0, 0.0),
                0.0,
                FIGHTER,
                ShipBehaviorSaveData::HoldPosition,
                owner,
            );
            universe.ships.add(
                MOCK_TRANSPORT_SHIP_CONFIG_ID,
                left(0.0, 50.0),
                0.0,
                "Other Ship",
                ShipBehaviorSaveData::HoldPosition,
                PersistentFactionId::next(),
            );
            universe.ships.add(
                TUG_SHIP_CONFIG_ID,
                left(-40.0, 0.0),
                0.0,
                TUG,
                ShipBehaviorSaveData::HoldPosition,
                owner,
            );
            universe.add_cargo_crate(left(0.0, -50.0), vec![(IRON, 100)]);
            universe.add_wreck(
                MOCK_MINING_SHIP_CONFIG_ID,
                left(50.0, -50.0),
                vec![(IRON, 100)],
            );

            let mut app = universe.build();
            app.insert_resource(LocalPlayerFaction { faction_id: owner });
            let [station, other_station] = ["Station", "Other Station"].map(|x| {
                let station = find_by_name(&mut app, x);
                give(&mut app, station, IRON, 100);
                get::<Station>(&app, station).id()
            });
            for ship in EVERYONE.into_iter().chain(["Other Ship"]) {
                let ship = find_by_name(&mut app, ship);
                give(&mut app, ship, IRON, 1);
                give(&mut app, ship, SILICA, 1);
                give(&mut app, ship, ENERGY_CELLS, 1);
            }

            let [transporter, other_ship] =
                [TRANSPORTER, "Other Ship"].map(|x| find_by_name(&mut app, x));
            let cargo_crate = single::<CargoCrate>(&mut app);
            let wreck = single::<Wreck>(&mut app);
            app.world_mut().write_message(IssuedPlayerCommand {
                faction: owner,
                command: PlayerCommand::ChangeModules {
                    station,
                    changes: ModuleChanges {
                        amounts: [(
                            ConstructableModuleId::StorageModule(STORAGE_MODULE_T0_ID),
                            10,
                        )]
                        .into(),
                        build_order: Vec::new(),
                        cancelled: Default::default(),
                    },
                },
            });
            app.update();

            let [asteroid, construction_site, gas_giant, star] = [
                single::<Asteroid>(&mut app),
                single::<ConstructionSite>(&mut app),
                single::<GasGiant>(&mut app),
                single::<Star>(&mut app),
            ];
            Self {
                owner,
                asteroid: get::<Asteroid>(&app, asteroid).id(),
                closed_gates,
                construction_site: get::<ConstructionSite>(&app, construction_site).id,
                gas_giant: get::<Celestial>(&app, gas_giant).id,
                star: get::<Celestial>(&app, star).id,
                station,
                other_station,
                other_ship: get::<Ship>(&app, other_ship).id(),
                cargo_crate: get::<CargoCrate>(&app, cargo_crate).id(),
                transporter: get::<Ship>(&app, transporter).id(),
                wreck: get::<Wreck>(&app, wreck).id(),
                app,
            }
        }

        /// Tells everyone to do this, and returns the names of all ships that are going to.
        fn who_is_able_to(&mut self, task: RequestedTask) -> Vec<&'static str> {
            self.who_of(EVERYONE, task)
        }

        fn who_of<const N: usize>(
            &mut self,
            names: [&'static str; N],
            task: RequestedTask,
        ) -> Vec<&'static str> {
            let ships = names.map(|x| find_by_name(&mut self.app, x));
            let ids = ships.map(|x| get::<Ship>(&self.app, x).id());

            // Players get to know that even before they send the command
            let world = self.app.world_mut();
            let requested_task = task.clone();
            let expected = world
                .run_system_once(move |mut orders: PossibleOrders| {
                    let able_ships = orders.who_is_able_to(&requested_task, &ids);
                    ids.map(|x| able_ships.contains(&x))
                })
                .unwrap();

            self.app.world_mut().write_message(IssuedPlayerCommand {
                faction: self.owner,
                command: PlayerCommand::GiveTask {
                    ships: ids.to_vec(),
                    task,
                    insertion_mode: TaskInsertionMode::Append,
                },
            });
            self.app.update();

            assert_eq!(expected, ships.map(|x| !is_idle(&self.app, x)));
            let ships = names.into_iter().zip(expected);
            ships
                .filter(|(_, is_able)| *is_able)
                .map(|(name, _)| name)
                .collect()
        }
    }

    fn move_to_position(position: LocalHexPosition) -> RequestedTask {
        RequestedTask::MoveToPosition { position }
    }

    fn dock(target: impl Into<PersistentEntityId>) -> RequestedTask {
        let target = target.into();
        RequestedTask::DockAtEntity { target }
    }

    fn exchange(target: impl Into<PersistentEntityId>, data: ExchangeWareData) -> RequestedTask {
        let target = target.into();
        RequestedTask::ExchangeWares { target, data }
    }

    fn drop(position: LocalHexPosition, item: ItemId, amount: u32) -> RequestedTask {
        RequestedTask::DropCargo {
            position,
            item,
            amount,
        }
    }

    /// The left one is ours, and the right one is dormant.
    fn generator(sector: Hex) -> PersistentEntityId {
        PersistentEntityId::Generator(sector)
    }

    fn missing_construction_site() -> PersistentConstructionSiteId {
        // The first one is the id of the construction site that was added while the simulation was running
        PersistentConstructionSiteId::next();
        PersistentConstructionSiteId::next()
    }

    #[rstest]
    #[case::construct(|x: &TestUniverse| RequestedTask::Construct { target: x.construction_site }, &[BUILDER])]
    #[case::harvest(|x: &TestUniverse| RequestedTask::HarvestGas { target: x.gas_giant, gas: HYDROGEN }, &[HARVESTER])]
    #[case::mine(|x: &TestUniverse| RequestedTask::MineAsteroid { target: x.asteroid }, &[MINER])]
    #[case::dock(|x: &TestUniverse| dock(x.station), &EVERYONE)]
    #[case::dock_at_someone_else(|x: &TestUniverse| dock(x.other_station), &EVERYONE)]
    #[case::follow(|x: &TestUniverse| RequestedTask::Follow { target: x.transporter }, &[MINER, HARVESTER, BUILDER])]
    #[case::buy(|x: &TestUniverse| exchange(x.station, Buy(IRON, 1)), &EVERYONE)]
    #[case::sell(|x: &TestUniverse| exchange(x.station, Sell(IRON, 1)), &EVERYONE)]
    #[case::sell_construction_materials(|x: &TestUniverse| exchange(x.construction_site, Sell(IRON, 1)), &EVERYONE)]
    #[case::supply_our_generator(|_: &TestUniverse| exchange(generator(LEFT_SECTOR), Sell(ENERGY_CELLS, 1)), &EVERYONE)]
    #[case::claim_a_sector(|_: &TestUniverse| exchange(generator(RIGHT_SECTOR), Sell(ENERGY_CELLS, 1)), &EVERYONE)]
    #[case::supply_a_gate(|x: &TestUniverse| exchange(x.closed_gates[0], Sell(IRON, 1)), &EVERYONE)]
    #[case::load_from_a_crate(|x: &TestUniverse| exchange(x.cargo_crate, Buy(IRON, 1)), &EVERYONE)]
    #[case::unload_into_a_crate(|x: &TestUniverse| exchange(x.cargo_crate, Sell(SILICA, 1)), &EVERYONE)]
    #[case::unload_onto_our_ship(|x: &TestUniverse| exchange(x.transporter, Sell(IRON, 1)), &[MINER, HARVESTER, BUILDER])]
    #[case::load_from_a_wreck(|x: &TestUniverse| exchange(x.wreck, Buy(IRON, 1)), &EVERYONE)]
    #[case::drop_cargo(|_: &TestUniverse| drop(left(50.0, 0.0), IRON, 1), &EVERYONE)]
    #[case::drop_cargo_elsewhere(|_: &TestUniverse| drop(right(50.0, 0.0), IRON, 1), &EVERYONE)]
    #[case::move_to_entity(|x: &TestUniverse| RequestedTask::MoveToEntity { target: x.star.into() }, &EVERYONE)]
    #[case::move_to_position(|_: &TestUniverse| move_to_position(right(100.0, 0.0)), &EVERYONE)]
    #[case::move_to_sector(|_: &TestUniverse| RequestedTask::MoveToSector { sector: RIGHT_SECTOR }, &EVERYONE)]
    fn ships_only_do_what_they_are_able_to(
        #[case] create_task: impl Fn(&TestUniverse) -> RequestedTask,
        #[case] expected: &[&str],
    ) {
        let mut universe = TestUniverse::new();
        let task = create_task(&universe);
        assert_eq!(expected, universe.who_is_able_to(task));
    }

    /// None of this should ever be sent by the UI, but there might be other versions of the game on the other side.
    #[rstest]
    #[case::missing_asteroid(|_: &TestUniverse| RequestedTask::MineAsteroid { target: PersistentAsteroidId::next() })]
    #[case::missing_celestial(|_: &TestUniverse| RequestedTask::HarvestGas { target: PersistentCelestialId::next(), gas: HYDROGEN })]
    #[case::missing_construction_site(|_: &TestUniverse| RequestedTask::Construct { target: missing_construction_site() })]
    #[case::missing_ship(|_: &TestUniverse| RequestedTask::Follow { target: PersistentShipId::next() })]
    #[case::missing_station(|_: &TestUniverse| dock(PersistentStationId::next()))]
    #[case::missing_sector(|_: &TestUniverse| RequestedTask::MoveToSector { sector: Hex::new(5, 5) })]
    #[case::missing_sector_of_position(|_: &TestUniverse| move_to_position(LocalHexPosition::new(Hex::new(5, 5), Vec2::ZERO)))]
    #[case::gas_from_a_star(|x: &TestUniverse| RequestedTask::HarvestGas { target: x.star, gas: HYDROGEN })]
    #[case::iron_from_a_gas_giant(|x: &TestUniverse| RequestedTask::HarvestGas { target: x.gas_giant, gas: IRON })]
    #[case::docking_at_an_asteroid(|x: &TestUniverse| dock(x.asteroid))]
    #[case::buying_nothing(|x: &TestUniverse| exchange(x.station, Buy(IRON, 0)))]
    #[case::buying_something_that_is_not_there(|x: &TestUniverse| exchange(x.station, Buy(SILICA, 1)))]
    #[case::buying_an_unknown_item(|x: &TestUniverse| exchange(x.station, Buy(ItemId::from_name("unknown"), 1)))]
    #[case::selling_something_that_is_not_there(|x: &TestUniverse| exchange(x.station, Sell(HYDROGEN, 1)))]
    #[case::selling_an_unknown_item(|x: &TestUniverse| exchange(x.station, Sell(ItemId::from_name("unknown"), 1)))]
    #[case::selling_the_wrong_construction_materials(|x: &TestUniverse| exchange(x.construction_site, Sell(SILICA, 1)))]
    #[case::buying_from_someone_else(|x: &TestUniverse| exchange(x.other_station, Buy(IRON, 1)))]
    #[case::selling_to_someone_else(|x: &TestUniverse| exchange(x.other_station, Sell(IRON, 1)))]
    #[case::buying_from_our_generator(|_: &TestUniverse| exchange(generator(LEFT_SECTOR), Buy(ENERGY_CELLS, 1)))]
    #[case::buying_from_a_dormant_generator(|_: &TestUniverse| exchange(generator(RIGHT_SECTOR), Buy(ENERGY_CELLS, 1)))]
    #[case::selling_the_wrong_goods_to_a_generator(|_: &TestUniverse| exchange(generator(LEFT_SECTOR), Sell(IRON, 1)))]
    #[case::missing_generator(|_: &TestUniverse| exchange(generator(Hex::new(5, 5)), Sell(ENERGY_CELLS, 1)))]
    #[case::generator_which_is_too_far_away(|_: &TestUniverse| exchange(generator(ISOLATED_SECTOR), Sell(ENERGY_CELLS, 1)))]
    #[case::buying_from_a_gate(|x: &TestUniverse| exchange(x.closed_gates[0], Buy(IRON, 1)))]
    #[case::selling_the_wrong_goods_to_a_gate(|x: &TestUniverse| exchange(x.closed_gates[0], Sell(SILICA, 1)))]
    #[case::other_side_of_a_closed_gate(|x: &TestUniverse| exchange(x.closed_gates[1], Sell(IRON, 1)))]
    #[case::missing_gate(|_: &TestUniverse| exchange(PersistentGateId::next(), Sell(IRON, 1)))]
    #[case::taking_from_the_ship_of_someone_else(|x: &TestUniverse| exchange(x.other_ship, Buy(IRON, 1)))]
    #[case::giving_to_the_ship_of_someone_else(|x: &TestUniverse| exchange(x.other_ship, Sell(IRON, 1)))]
    #[case::missing_crate(|_: &TestUniverse| exchange(PersistentCargoCrateId::next(), Buy(IRON, 1)))]
    #[case::taking_something_that_is_not_in_the_crate(|x: &TestUniverse| exchange(x.cargo_crate, Buy(SILICA, 1)))]
    #[case::putting_something_into_a_wreck(|x: &TestUniverse| exchange(x.wreck, Sell(IRON, 1)))]
    #[case::missing_wreck(|_: &TestUniverse| exchange(PersistentWreckId::next(), Buy(IRON, 1)))]
    #[case::dropping_nothing(|_: &TestUniverse| drop(left(50.0, 0.0), IRON, 0))]
    #[case::dropping_something_that_is_not_there(|_: &TestUniverse| drop(left(50.0, 0.0), HYDROGEN, 1))]
    #[case::dropping_an_unknown_item(|_: &TestUniverse| drop(left(50.0, 0.0), ItemId::from_name("unknown"), 1))]
    #[case::dropping_too_far_away(|_: &TestUniverse| drop(left(100_000.0, 0.0), IRON, 1))]
    #[case::no_way_to_get_there(|_: &TestUniverse| RequestedTask::MoveToSector { sector: ISOLATED_SECTOR })]
    #[case::too_far_away(|_: &TestUniverse| move_to_position(left(100_000.0, 0.0)))]
    #[case::infinitely_far_away(|_: &TestUniverse| move_to_position(left(0.0, f32::INFINITY)))]
    #[case::not_a_position(|_: &TestUniverse| move_to_position(left(f32::NAN, f32::NAN)))]
    fn nobody_does_something_that_does_not_make_sense(
        #[case] create_task: impl Fn(&TestUniverse) -> RequestedTask,
    ) {
        let mut universe = TestUniverse::new();
        let task = create_task(&universe);
        assert!(universe.who_is_able_to(task).is_empty());
    }

    #[test]
    fn only_ships_with_a_tractor_beam_recycle_and_only_at_our_stations() {
        let mut universe = TestUniverse::new();
        let everyone = [TRANSPORTER, MINER, HARVESTER, BUILDER, FIGHTER, TUG];
        let task = |wreck, station| RequestedTask::RecycleWreck {
            target: wreck,
            station,
        };
        let (wreck, station) = (universe.wreck, universe.other_station);
        assert!(universe.who_of(everyone, task(wreck, station)).is_empty());
        let missing = task(PersistentWreckId::next(), universe.station);
        assert!(universe.who_of(everyone, missing).is_empty());
        let missing = task(wreck, PersistentStationId::next());
        assert!(universe.who_of(everyone, missing).is_empty());
        let possible = task(wreck, universe.station);
        assert_eq!(vec![TUG], universe.who_of(everyone, possible));
    }

    #[test]
    fn only_armed_ships_attack_and_only_their_enemies() {
        let mut universe = TestUniverse::new();
        let attack = RequestedTask::Attack {
            target: universe.other_ship.into(),
        };
        let everyone = [TRANSPORTER, MINER, HARVESTER, BUILDER, FIGHTER];
        assert!(universe.who_of(everyone, attack.clone()).is_empty());

        let other_ship = find_by_name(&mut universe.app, "Other Ship");
        let enemy = get::<Owner>(&universe.app, other_ship).faction_id;
        let mut wars = universe.app.world_mut().resource_mut::<Wars>();
        wars.start(universe.owner, enemy);
        assert_eq!(vec![FIGHTER], universe.who_of(everyone, attack));

        let other_station = find_by_name(&mut universe.app, "Other Station");
        let faction_id = enemy;
        let mut other_station = universe.app.world_mut().entity_mut(other_station);
        other_station.insert(Owner { faction_id });
        let station = RequestedTask::Attack {
            target: universe.other_station.into(),
        };
        assert_eq!(vec![FIGHTER], universe.who_of(everyone, station));
        let our_station = RequestedTask::Attack {
            target: universe.station.into(),
        };
        assert!(universe.who_of([FIGHTER], our_station).is_empty());
        // There's nothing to fire at
        let sector = RequestedTask::Attack {
            target: PersistentEntityId::Sector(LEFT_SECTOR),
        };
        assert!(universe.who_of([FIGHTER], sector).is_empty());

        let missing = RequestedTask::Attack {
            target: PersistentShipId::next().into(),
        };
        assert!(universe.who_of([FIGHTER], missing).is_empty());
        let friend = RequestedTask::Attack {
            target: universe.transporter.into(),
        };
        assert!(universe.who_of([FIGHTER], friend).is_empty());
    }

    #[test]
    fn nobody_supplies_the_generator_or_the_gates_of_someone_else() {
        let mut universe = TestUniverse::new();
        let world = universe.app.world();
        let generator_entity = world.resource::<GeneratorIdMap>().get_entity(&LEFT_SECTOR);
        let sector = world.resource::<SectorIdMap>().get_entity(&LEFT_SECTOR);
        let entities = [
            Entity::from(*generator_entity.unwrap()),
            Entity::from(*sector.unwrap()),
        ];
        let faction_id = PersistentFactionId::next();
        for entity in entities {
            let world = universe.app.world_mut();
            world.entity_mut(entity).insert(Owner { faction_id });
        }

        let task = exchange(generator(LEFT_SECTOR), Sell(ENERGY_CELLS, 1));
        assert!(universe.who_is_able_to(task).is_empty());
        let task = exchange(universe.closed_gates[0], Sell(IRON, 1));
        assert!(universe.who_is_able_to(task).is_empty());
    }

    #[test]
    fn nobody_delivers_anything_to_an_open_gate() {
        let mut universe = TestUniverse::new();
        let gate = universe.closed_gates[0];
        let entity = *universe
            .app
            .world()
            .resource::<GateIdMap>()
            .get_entity(&gate)
            .unwrap();
        give(&mut universe.app, entity.into(), IRON, 10);
        universe.app.world_mut().write_message(IssuedPlayerCommand {
            faction: universe.owner,
            command: PlayerCommand::OpenGate { gate },
        });
        universe.app.update();

        let task = exchange(gate, Sell(IRON, 1));
        assert!(universe.who_is_able_to(task).is_empty());
        let task = RequestedTask::MoveToSector {
            sector: ISOLATED_SECTOR,
        };
        assert_eq!(EVERYONE.to_vec(), universe.who_is_able_to(task));
    }
}
