use crate::detours::{Detour, PlannedTask};
use crate::task_cancellation::cancel_all_tasks;
use crate::task_lifecycle::warn_about_error;
use crate::task_plan::TaskPlanner;
use crate::task_requirements::ShipEquipment;
use crate::tasks::apply_next_task;
use bevy::ecs::entity::EntityHashMap;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Commands, Entity, Message, MessageReader, Query, Res, ResMut, Vec2, warn};
use common::components::celestials::{Celestial, GasGiant};
use common::components::task_queue::TaskQueue;
use common::components::{MineableOres, Sector, Ship};
use common::events::ShipWasBuiltEvent;
use common::events::task_events::{AllTaskCancelledMessageWriters, AllTaskStartedMessageWriters};
use common::session_data::ShipConfigurationManifest;
use common::session_data::ship_configs::ShipConfigurationComputedStats;
use common::simulation_time::{SimulationTime, SimulationTimestamp};
use common::types::behavior_builder::BehaviorBuilder;
use common::types::entity_wrappers::ShipEntity;
use common::types::persistent_entity_id::NextPersistentIds;
use common::types::sector_position::SectorPosition;
use common::types::ship_role::{CurrentShipRole, DefaultShipRole, ShipRole};
use game_data::ItemId;
use navigation::Distances;
use std::collections::BTreeSet;

/// The ship should do something else on its own from now on. Ignored if that doesn't make any sense, see [AvailableRoles].
#[derive(Message)]
pub struct ChangeRoleCommand {
    /// The affected entity.
    pub entity: ShipEntity,
    pub role: ShipRole,
    /// Whether the ship should drop everything it's doing.
    /// If not, it's going to finish whatever is already inside its [TaskQueue] first.
    /// Following somebody can't be finished, so that always ends.
    pub cancel_tasks: bool,
}

/// Knows which roles make sense for a ship.
#[derive(SystemParam)]
pub struct AvailableRoles<'w, 's> {
    equipment: ShipEquipment<'w, 's>,
    resources: AvailableResources<'w, 's>,
}

impl AvailableRoles<'_, '_> {
    /// Whether the ship is equipped for this. Whoever is able to trade or recycle can also do that for a single building,
    /// and whoever is able to fight can be a part of a fleet.
    fn includes(&self, ship: ShipEntity, role: ShipRole) -> bool {
        let role = match role {
            ShipRole::AssignedTrade(_) => ShipRole::Trade,
            ShipRole::Fleet(_) => ShipRole::Guard,
            ShipRole::Recycle { .. } => ShipRole::Recycle { station: None },
            role => role,
        };
        self.of(ship).contains(&role)
    }

    /// Everything this ship is equipped for, as long as its ore or gas can be found somewhere in this universe.
    /// The role [ShipRole::Recycle] is only listed without a station.
    /// Doesn't list [ShipRole::AssignedTrade], which is possible for everyone who is able to trade,
    /// and [ShipRole::Fleet], which is possible for everyone who is able to guard something.
    pub fn of(&self, ship: ShipEntity) -> Vec<ShipRole> {
        self.resources.find_roles(
            self.equipment.can_construct(ship),
            self.equipment.can_mine_asteroids(ship),
            self.equipment.can_harvest_gas(ship),
            self.equipment.can_tug_wrecks(ship),
            self.equipment.can_fight(ship),
        )
    }
}

/// Knows which roles make sense for ships that don't exist yet.
#[derive(SystemParam)]
pub struct AvailableDefaultRoles<'w, 's> {
    resources: AvailableResources<'w, 's>,
}

impl AvailableDefaultRoles<'_, '_> {
    /// Same as [AvailableRoles::of]. There's always at least one, and the first one is what the ship is good at.
    pub fn of(&self, stats: &ShipConfigurationComputedStats) -> Vec<DefaultShipRole> {
        let can_mine_asteroids = stats.asteroid_mining_amount.is_some();
        let can_harvest_gas = stats.gas_harvesting_amount.is_some();

        let can_fight = !stats.guns.is_empty();

        let mut roles = Vec::new();
        if can_mine_asteroids {
            roles.push(DefaultShipRole::MineClosestOre);
        }
        if can_harvest_gas {
            roles.push(DefaultShipRole::HarvestClosestGas);
        }
        let can_construct = stats.build_power.is_some();
        let fixed_roles = self.resources.find_roles(
            can_construct,
            can_mine_asteroids,
            can_harvest_gas,
            stats.can_tug_wrecks,
            can_fight,
        );
        roles.extend(fixed_roles.into_iter().map(DefaultShipRole::from));
        roles
    }
}

/// Everything that can be found somewhere in this universe.
#[derive(SystemParam)]
struct AvailableResources<'w, 's> {
    ores: Query<'w, 's, MineableOres>,
    gas_giants: Query<'w, 's, &'static GasGiant>,
}

impl AvailableResources<'_, '_> {
    fn find_roles(
        &self,
        can_construct: bool,
        can_mine_asteroids: bool,
        can_harvest_gas: bool,
        can_tug_wrecks: bool,
        can_fight: bool,
    ) -> Vec<ShipRole> {
        let mut roles = Vec::new();

        if can_construct {
            roles.push(ShipRole::Construct);
        }
        if can_mine_asteroids {
            let mut ores = BTreeSet::new();
            for ores_in_sector in &self.ores {
                ores.extend(ores_in_sector.iter());
            }
            roles.extend((ores.into_iter()).map(|ore| ShipRole::MineAsteroids { ore }));
        }
        if can_harvest_gas {
            let gases: BTreeSet<_> = self.gas_giants.iter().flat_map(|x| &x.resources).collect();
            roles.extend(gases.iter().map(|x| ShipRole::HarvestGas { gas: **x }));
        }

        if can_tug_wrecks {
            roles.push(ShipRole::Recycle { station: None });
        }
        if can_fight {
            roles.extend([ShipRole::Guard, ShipRole::FleetReserve]);
        }
        roles.extend([ShipRole::Trade, ShipRole::HoldPosition]);
        roles
    }
}

/// Executes all [ChangeRoleCommand]s in the order in which they have been sent.
#[allow(clippy::too_many_arguments)]
pub(crate) fn change_roles(
    mut commands: Commands,
    mut messages: MessageReader<ChangeRoleCommand>,
    available_roles: AvailableRoles,
    simulation_time: Res<SimulationTime>,
    planner: TaskPlanner,
    mut ships: Query<(CurrentShipRole, &mut TaskQueue)>,
    mut next_ids: ResMut<NextPersistentIds>,
    mut started_writers: AllTaskStartedMessageWriters,
    mut cancelled_writers: AllTaskCancelledMessageWriters,
) {
    // Cancelled tasks are cleaned up at the end of this tick. It's too early to make any new plans before that.
    let next_tick = simulation_time.now().add_milliseconds(1);
    // The components don't change until we are done, but players might have changed their mind in the meantime.
    let mut new_roles = EntityHashMap::<ShipRole>::default();

    for message in messages.read() {
        let ship = message.entity;
        let Ok((current_role, mut queue)) = ships.get_mut(ship.into()) else {
            continue;
        };
        if !available_roles.includes(ship, message.role) {
            warn!("{ship} isn't equipped for this role: {:?}", message.role);
            continue;
        }

        if message.cancel_tasks {
            cancel_all_tasks(&mut commands, ship, &mut queue, &mut cancelled_writers);
        } else {
            stop_following(
                ship,
                &mut queue,
                &planner,
                &mut commands,
                &mut next_ids,
                &mut started_writers,
                &mut cancelled_writers,
            );
        }

        let previous_role = new_roles.insert(ship.into(), message.role);
        if previous_role.unwrap_or_else(|| current_role.get()) != message.role {
            BehaviorBuilder::from(message.role)
                .build_and_replace_component(commands.entity(ship.into()), next_tick);
        }
    }
}

fn stop_following(
    ship: ShipEntity,
    queue: &mut TaskQueue,
    planner: &TaskPlanner,
    commands: &mut Commands,
    next_ids: &mut NextPersistentIds,
    started_writers: &mut AllTaskStartedMessageWriters,
    cancelled_writers: &mut AllTaskCancelledMessageWriters,
) {
    let mut tasks = queue.iter().map(PlannedTask::from).collect();
    match Detour::plan_to_stop_following(planner, ship.into(), &mut tasks) {
        Ok(detours) => {
            for detour in detours {
                detour.take(ship, queue, commands, next_ids, cancelled_writers);
            }
        }
        Err(error) => warn_about_error("changing", "the role", ship, error),
    }
    if queue.active_task().is_none() {
        let mut commands = commands.entity(ship.into());
        apply_next_task(queue, ship, &mut commands, started_writers);
    }
}

/// Shipyards don't know what their ships are good for, so this is where new ships find their purpose.
/// Whoever designed them has already decided what that's supposed to be.
#[allow(clippy::too_many_arguments)]
pub(crate) fn choose_roles_of_new_ships(
    mut commands: Commands,
    mut events: MessageReader<ShipWasBuiltEvent>,
    ships: Query<&Ship>,
    ship_configurations: Res<ShipConfigurationManifest>,
    available_roles: AvailableRoles,
    ores: Query<(Entity, &Sector, MineableOres)>,
    gas_giants: Query<(Entity, &Celestial, &GasGiant)>,
    mut distances: Distances,
) {
    for ShipWasBuiltEvent { ship } in events.read() {
        let Some(position) = distances.position_of(*ship) else {
            continue;
        };

        let configuration = ships
            .get((*ship).into())
            .ok()
            .and_then(|x| ship_configurations.get_by_id(&x.config_id()));
        let role = configuration.and_then(|x| match x.design.role {
            DefaultShipRole::MineClosestOre => find_closest_ore(position, &ores, &mut distances)
                .map(|ore| ShipRole::MineAsteroids { ore }),
            DefaultShipRole::HarvestClosestGas => {
                find_closest_gas(position, &gas_giants, &mut distances)
                    .map(|gas| ShipRole::HarvestGas { gas })
            }
            DefaultShipRole::Fixed(role) => Some(role),
        });

        // If there's nothing to do for them, it's up to their owner.
        let role = role
            .filter(|x| available_roles.of(*ship).contains(x))
            .unwrap_or(ShipRole::HoldPosition);
        BehaviorBuilder::from(role)
            .build_and_replace_component(commands.entity((*ship).into()), SimulationTimestamp::MIN);
    }
}

fn find_closest_ore(
    position: SectorPosition,
    ores: &Query<(Entity, &Sector, MineableOres)>,
    distances: &mut Distances,
) -> Option<ItemId> {
    ores.iter()
        .filter_map(|(entity, sector, ores)| {
            let ore = ores.iter().next()?;
            let center = SectorPosition::new(entity.into(), Vec2::ZERO);
            let distance = distances.between(position, center)?;
            Some(((distance, sector.coordinate.x, sector.coordinate.y), ore))
        })
        .min_by_key(|(key, _)| *key)
        .map(|(_, ore)| ore)
}

fn find_closest_gas(
    position: SectorPosition,
    gas_giants: &Query<(Entity, &Celestial, &GasGiant)>,
    distances: &mut Distances,
) -> Option<ItemId> {
    gas_giants
        .iter()
        .filter_map(|(entity, celestial, gas_giant)| {
            let gas = gas_giant.resources.first()?;
            let distance = distances.between(position, distances.position_of(entity)?)?;
            Some(((distance, celestial.id), *gas))
        })
        .min_by_key(|(key, _)| *key)
        .map(|(_, gas)| gas)
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::test_helpers::*;
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::App;
    use common::commands::TaskInsertionMode;
    use common::components::IsDocked;
    use common::components::ship_behavior::ShipBehavior;
    use common::session_data::ShipConfigId;
    use common::session_data::ship_configs::{
        MOCK_CONSTRUCTION_SHIP_CONFIG_ID, MOCK_HARVESTING_SHIP_CONFIG_ID,
        MOCK_MINING_SHIP_CONFIG_ID, MOCK_TRANSPORT_SHIP_CONFIG_ID,
    };
    use common::types::auto_mine_state::AutoMineState;
    use common::types::entity_wrappers::TypedEntity;
    use common::types::persistent_entity_id::PersistentFactionId;
    use common::types::ship_behaviors::AutoMineBehavior;
    use common::types::ship_tasks::{DockAtEntity, ExchangeWares, Follow};
    use economy::ExchangeWareData;
    use game_data::{
        CRYSTAL_ORE_ITEM_ID as CRYSTAL, HYDROGEN_ITEM_ID as HYDROGEN, IRON_ORE_ITEM_ID as IRON,
    };
    use persistence::data::CelestialKindSaveData;
    use rstest::rstest;
    use test_utils::test_app::FIGHTER_SHIP_CONFIG_ID;
    use universe_builder::celestial_builder::SectorCelestialBuilder;

    const MINE_IRON: ShipRole = ShipRole::MineAsteroids { ore: IRON };
    const HARVEST_HYDROGEN: ShipRole = ShipRole::HarvestGas { gas: HYDROGEN };

    /// There's some iron, a gas giant, and a station that sells more iron.
    fn create_app(config: ShipConfigId) -> (App, Entity, Entity) {
        let mut universe = create_test_app();
        let gas_giant = CelestialKindSaveData::GasGiant {
            resources: vec![HYDROGEN],
        };
        let gas_giant = SectorCelestialBuilder::new(gas_giant, Vec2::new(0.0, -300.0));
        universe
            .sectors
            .add(LEFT_SECTOR)
            .with_asteroids(stationary_iron_asteroid(100, Vec2::new(200.0, 0.0)))
            .with_celestial(gas_giant);
        universe
            .stations
            .add(left(0.0, 100.0), "Station", PersistentFactionId::next())
            .with_basic_modules()
            .with_sells(vec![IRON]);
        add_ships(&mut universe, config, 1);

        let mut app = universe.build();
        let [ship] = find_ships(&mut app);
        let station = find_by_name(&mut app, "Station");
        (app, ship, station)
    }

    fn send(app: &mut App, ship: Entity, role: ShipRole, cancel_tasks: bool) {
        app.world_mut().write_message(ChangeRoleCommand {
            entity: ship.into(),
            role,
            cancel_tasks,
        });
    }

    fn change_role(app: &mut App, ship: Entity, role: ShipRole, cancel_tasks: bool) {
        send(app, ship, role, cancel_tasks);
        app.update();
    }

    #[rstest]
    #[case::transporter(MOCK_TRANSPORT_SHIP_CONFIG_ID, None)]
    #[case::miner(MOCK_MINING_SHIP_CONFIG_ID, Some(MINE_IRON))]
    #[case::harvester(MOCK_HARVESTING_SHIP_CONFIG_ID, Some(HARVEST_HYDROGEN))]
    #[case::builder(MOCK_CONSTRUCTION_SHIP_CONFIG_ID, Some(ShipRole::Construct))]
    #[case::fighter(FIGHTER_SHIP_CONFIG_ID, Some(ShipRole::Guard))]
    fn ships_only_accept_roles_they_are_equipped_for(
        #[case] config: ShipConfigId,
        #[case] special_role: Option<ShipRole>,
    ) {
        let (mut app, ship, _) = create_app(config);
        let world = app.world_mut();
        let available_roles = world
            .run_system_once(move |x: AvailableRoles| x.of(ship.into()))
            .unwrap();
        let default_roles = [ShipRole::Trade, ShipRole::HoldPosition];
        let fleet_reserve =
            (special_role == Some(ShipRole::Guard)).then_some(ShipRole::FleetReserve);
        let special_roles = special_role.into_iter().chain(fleet_reserve);
        let expected: Vec<_> = special_roles.chain(default_roles).collect();
        assert_eq!(expected, available_roles);

        for role in [
            ShipRole::Trade,
            MINE_IRON,
            // There isn't any crystal in this universe
            ShipRole::MineAsteroids { ore: CRYSTAL },
            HARVEST_HYDROGEN,
            ShipRole::HarvestGas { gas: IRON },
            ShipRole::Construct,
            ShipRole::FleetReserve,
            ShipRole::HoldPosition,
        ] {
            change_role(&mut app, ship, role, false);
            let is_available = available_roles.contains(&role);
            assert_eq!(is_available, role == role_of(&app, ship), "{role:?}");
        }
    }

    #[test]
    fn ships_do_not_continue_with_their_previous_role() {
        let (mut app, ship, _) = create_app(MOCK_MINING_SHIP_CONFIG_ID);
        change_role(&mut app, ship, MINE_IRON, false);
        run_ticks(&mut app, 1);
        assert_eq!(vec!["MineAsteroid"], mining_tasks(&app, ship));

        change_role(&mut app, ship, ShipRole::HoldPosition, true);
        run_ticks(&mut app, 100);
        assert!(is_idle(&app, ship));
    }

    /// The names of all tasks except for the way there.
    fn mining_tasks(app: &App, ship: Entity) -> Vec<&'static str> {
        let mut tasks = planned_tasks(app, ship);
        tasks.retain(|x| *x != "MoveToEntity");
        tasks
    }

    #[test]
    fn ships_may_finish_what_they_are_doing_first() {
        let (mut app, ship, _) = create_app(MOCK_MINING_SHIP_CONFIG_ID);
        let task = move_to(sector_of(&app, ship), Vec2::new(-100.0, 0.0));
        let target = task.sector_position;
        plan(&mut app, ship, task);

        change_role(&mut app, ship, MINE_IRON, false);
        run_ticks(&mut app, 10);
        assert_eq!(vec!["MoveToPosition"], planned_tasks(&app, ship));

        run_until(&mut app, 1000, "the ship to start mining", |app| {
            mining_tasks(app, ship) == ["MineAsteroid"]
        });
        assert!(distance(&app, ship, target) < 20.0);
    }

    #[test]
    fn ships_may_drop_what_they_are_doing() {
        let (mut app, ship, station) = create_app(MOCK_MINING_SHIP_CONFIG_ID);
        let target = TypedEntity::Station(station.into());
        let buy = ExchangeWares::new(target, ExchangeWareData::Buy(IRON, 1));
        plan(&mut app, ship, buy);
        assert_eq!(2, total_planned(&mut app, IRON));

        change_role(&mut app, ship, MINE_IRON, true);
        assert!(is_idle(&app, ship));
        assert_eq!(0, total_planned(&mut app, IRON));

        app.update();
        assert_eq!(vec!["MineAsteroid"], mining_tasks(&app, ship));
    }

    #[test]
    fn ships_finish_what_they_can_not_drop() {
        let (mut app, ship, station) = create_app(MOCK_MINING_SHIP_CONFIG_ID);
        let target = TypedEntity::Station(station.into());
        execute(&mut app, ship, [DockAtEntity { target }.into(), wait(ship)]);

        change_role(&mut app, ship, MINE_IRON, true);
        assert_eq!(vec!["DockAtEntity"], planned_tasks(&app, ship));
        run_until(&mut app, 1000, "the ship to dock", |app| {
            app.world().get::<IsDocked>(ship).is_some()
        });
        run_until(&mut app, 1000, "the ship to start mining", |app| {
            mining_tasks(app, ship).contains(&"MineAsteroid")
        });
    }

    /// That's never going to end on its own, so there's no point in waiting for it.
    #[rstest]
    #[case::follow_only(TaskInsertionMode::Append, false)]
    #[case::follow_last(TaskInsertionMode::Append, true)]
    #[case::follow_first(TaskInsertionMode::Prepend, true)]
    fn ships_stop_following_once_they_get_a_new_role(
        #[case] mode: TaskInsertionMode,
        #[case] has_other_task: bool,
    ) {
        let (mut app, ship, _) = create_app(MOCK_MINING_SHIP_CONFIG_ID);
        let sector = sector_of(&app, ship);
        let mut expected = Vec::new();
        if has_other_task {
            expected = plan(&mut app, ship, move_to(sector, Vec2::new(-100.0, 0.0)));
        }
        let position = position_of(&app, ship);
        let leader = app.world_mut().spawn(position).id();
        let follow = Follow {
            target: leader.into(),
        };
        command(&mut app, ship, follow, mode);
        app.update();
        assert_eq!(expected.len() + 1, planned_tasks(&app, ship).len());

        change_role(&mut app, ship, MINE_IRON, false);
        assert_eq!(expected, planned_tasks(&app, ship));
        assert!(!is_executing::<Follow>(&app, ship));
        run_until(&mut app, 1000, "the ship to start mining", |app| {
            mining_tasks(app, ship) == ["MineAsteroid"]
        });
    }

    /// Everything that happened during a break is executed within a single tick.
    #[rstest]
    #[case::there_and_back(&[MINE_IRON, ShipRole::HoldPosition])]
    #[case::another_one(&[MINE_IRON, ShipRole::HoldPosition, ShipRole::Trade])]
    #[case::twice(&[MINE_IRON, MINE_IRON])]
    fn only_the_last_role_counts(#[case] roles: &[ShipRole]) {
        let (mut app, ship, _) = create_app(MOCK_MINING_SHIP_CONFIG_ID);
        for role in roles {
            send(&mut app, ship, *role, false);
        }
        app.update();
        assert_eq!(*roles.last().unwrap(), role_of(&app, ship));
    }

    #[test]
    fn choosing_the_same_role_again_does_not_change_anything() {
        let (mut app, ship, _) = create_app(MOCK_MINING_SHIP_CONFIG_ID);
        change_role(&mut app, ship, MINE_IRON, false);
        let mut ship_entity = app.world_mut().entity_mut(ship);
        let mut behavior = ship_entity
            .get_mut::<ShipBehavior<AutoMineBehavior>>()
            .unwrap();
        behavior.state = AutoMineState::Trading;
        behavior.next_idle_update = SimulationTimestamp::MAX;

        change_role(&mut app, ship, MINE_IRON, false);
        let behavior = get::<ShipBehavior<AutoMineBehavior>>(&app, ship);
        assert_eq!(AutoMineState::Trading, behavior.state);
    }

    #[test]
    fn destroyed_ships_do_not_need_a_role() {
        let (mut app, ship, _) = create_app(MOCK_MINING_SHIP_CONFIG_ID);
        app.world_mut().despawn(ship);
        change_role(&mut app, ship, MINE_IRON, true);
        assert!(app.world().get_entity(ship).is_err());
    }
}
