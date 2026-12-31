//! Ships look after themselves if there's a good reason for it: whoever is damaged flies to a shipyard, whoever runs out of
//! ammunition gets more of it, and whoever isn't supposed to fight hides inside the closest station until it's safe.
//!
//! All of that is done with regular tasks, so players see what their ships are up to. Any other order ends the retreat.

use crate::task_cancellation::cancel_all_tasks;
use crate::utility::assignments::Assignments;
use crate::utility::danger::DangerSearch;
use crate::utility::shipyards::Shipyards;
use crate::utility::task_filters::ShipIsIdleFilter;
use crate::utility::trade_plan::STOP_COST;
use bevy::ecs::query::QueryData;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Commands, Entity, Has, Message, MessageReader, MessageWriter, Query, Res};
use common::commands::{InsertTaskIntoQueueCommand, TaskInsertionMode};
use common::components::ship_behavior::ShipBehavior;
use common::components::task_kind::TaskKind;
use common::components::task_queue::TaskQueue;
use common::components::{DockingBay, Guns, Health, IsDocked, Owner, Retreat, Ship, Station};
use common::constants;
use common::events::task_events::AllTaskCancelledMessageWriters;
use common::events::{ShipIsInTroubleEvent, Trouble};
use common::session_data::ship_configs::ShipConfigurationComputedStats;
use common::session_data::{FleetId, FleetSupplies, Fleets, ShipConfigurationManifest};
use common::simulation_time::SimulationTime;
use common::types::entity_wrappers::{SectorEntity, ShipEntity, StationEntity, TypedEntity};
use common::types::persistent_entity_id::{ComponentWithPersistentId, PersistentFactionId};
use common::types::sector_position::SectorPosition;
use common::types::ship_behaviors::FleetBehavior;
use common::types::ship_role::CurrentShipRole;
use common::types::ship_tasks::{
    DockAtEntity, ExchangeWares, MoveToEntity, MoveToPosition, Repair,
};
use economy::{ExchangeWareData, Inventory};
use game_data::{AMMUNITION_ITEM_ID, ItemManifest};
use navigation::Distances;

/// Whoever is waiting at a station doesn't have to move unless it's further away than that. Stations might be in an orbit.
const WAITING_DISTANCE: f32 = 2.0 * constants::DOCKING_DISTANCE_TO_STATION;

const RESTOCK_BELOW: u32 = constants::RESTOCK_BELOW_AMMUNITION_PERCENTAGE;
const EVERYTHING: u32 = 100;

/// All ships of a fleet get repairs and ammunition right now, no matter what its [FleetSupplies] have to say about it.
#[derive(Message, Clone, Debug)]
pub struct ResupplyFleetCommand {
    pub fleet: FleetId,
}

#[derive(QueryData)]
struct ShipCondition {
    entity: Entity,
    ship: &'static Ship,
    owner: &'static Owner,
    position: &'static SectorPosition,
    health: &'static Health,
    inventory: &'static Inventory,
    guns: Option<&'static Guns>,
    role: CurrentShipRole,
    docked: Option<&'static IsDocked>,
}

impl ShipConditionItem<'_, '_> {
    /// Everyone else is a civilian, even if there's a gun attached to the ship.
    fn is_warship(&self) -> bool {
        self.guns.is_some() && !self.role.is_working()
    }

    fn ammunition(&self) -> u32 {
        self.inventory.available_right_now(&AMMUNITION_ITEM_ID)
    }

    fn is_able_to_fire(&self) -> bool {
        let ammunition = self.ammunition();
        (self.guns).is_some_and(|x| x.usable_with(ammunition).next().is_some())
    }

    fn is_close_to(&self, position: &SectorPosition) -> bool {
        let delta = position.local_position - self.position.local_position;
        position.sector == self.position.sector && delta.length() <= WAITING_DISTANCE
    }
}

/// Knows where ships of a faction are safe, and where they get repairs and ammunition.
#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
pub(crate) struct Havens<'w, 's> {
    ships: Query<'w, 's, ShipCondition>,
    stations: Query<
        'w,
        's,
        (
            Entity,
            &'static Station,
            &'static Owner,
            &'static SectorPosition,
            &'static Inventory,
            &'static DockingBay,
        ),
    >,
    shipyards: Shipyards<'w, 's>,
    fleets: Res<'w, Fleets>,
    items: Res<'w, ItemManifest>,
    configurations: Res<'w, ShipConfigurationManifest>,
    distances: Distances<'w, 's>,
}

impl Havens<'_, '_> {
    /// The closest station of the same faction. If lots of ships are on their way to one of them, others are preferred.
    fn closest(
        &mut self,
        faction: PersistentFactionId,
        position: SectorPosition,
        visitors: &Assignments,
        is_suitable: impl Fn(StationEntity, SectorEntity, &Inventory, &Shipyards) -> bool,
    ) -> Option<StationEntity> {
        let stations = self.stations.iter();
        let ours = stations.filter(|(_, _, owner, ..)| owner.faction_id == faction);
        ours.filter(|(entity, _, _, position, inventory, _)| {
            let entity = StationEntity::from(*entity);
            is_suitable(entity, position.sector, inventory, &self.shipyards)
        })
        .filter_map(|(entity, station, _, station_position, _, bay)| {
            let distance = self.distances.between(position, *station_position)?;
            let rounds = visitors.get(entity) / bay.capacity.max(1);
            let cost = u64::from(distance + STOP_COST) * u64::from(rounds + 1);
            Some(((cost, station.id()), entity))
        })
        .min_by_key(|(key, _)| *key)
        .map(|(_, entity)| entity.into())
    }

    fn closest_station(
        &mut self,
        faction: PersistentFactionId,
        position: SectorPosition,
    ) -> Option<StationEntity> {
        self.closest(faction, position, &Assignments::default(), |_, _, _, _| {
            true
        })
    }

    fn stats_of(&self, ship: Entity) -> Option<ShipConfigurationComputedStats> {
        let ship = self.ships.get(ship).ok()?.ship;
        let configuration = self.configurations.get_by_id(&ship.config_id())?;
        Some(configuration.computed_stats.clone())
    }

    /// How much ammunition the ship is supposed to have on board.
    fn usual_ammunition(&self, ship: Entity) -> u32 {
        let ship = self.ships.get(ship).ok();
        let configuration = ship.and_then(|x| self.configurations.get_by_id(&x.ship.config_id()));
        configuration.map_or(0, |x| x.design.ammunition)
    }

    /// Returns None if the ship is fine, or if nobody has enough materials.
    fn find_repairs(&mut self, ship: Entity, visitors: &Assignments) -> Option<StationEntity> {
        let condition = self.ships.get(ship).ok()?;
        let (faction, position) = (condition.owner.faction_id, *condition.position);
        let missing = condition.health.missing_hull();
        let minimum = worth_the_trip(missing, condition.health.max_hull())?;
        let stats = self.stats_of(ship)?;
        self.closest(
            faction,
            position,
            visitors,
            |entity, _, inventory, shipyards| {
                let available = |item| inventory.available_right_now(&item);
                shipyards.can_repair(faction, entity)
                    && stats.affordable_repairs(missing, available) >= minimum
            },
        )
    }

    /// Returns None if the ship has more than this percentage of its usual ammunition, or if nobody has any.
    /// Also tells how much the ship should get.
    fn find_ammunition(&mut self, ship: Entity, percentage: u32) -> Option<(StationEntity, u32)> {
        let condition = self.ships.get(ship).ok()?;
        let (faction, position) = (condition.owner.faction_id, *condition.position);
        let ammunition = condition.ammunition();
        let usual = self.usual_ammunition(ship);
        let limit = u64::from(usual) * u64::from(percentage);
        if u64::from(ammunition) * 100 >= limit {
            return None;
        }
        let space = (condition.inventory).remaining_space_for(&AMMUNITION_ITEM_ID, &self.items);
        let missing = (usual - ammunition).min(space);
        let minimum = worth_the_trip(missing, usual)?;
        let nobody = Assignments::default();
        let station = self.closest(faction, position, &nobody, |_, _, inventory, _| {
            inventory.available_right_now(&AMMUNITION_ITEM_ID) >= minimum
        })?;
        Some((station, missing))
    }

    /// Since the ship is going to be there anyway, it doesn't matter how much it's going to be.
    fn find_ammunition_at(&self, ship: Entity, station: StationEntity) -> Option<TaskKind> {
        let ammunition = self.ships.get(ship).ok()?.ammunition();
        let missing = self.usual_ammunition(ship).saturating_sub(ammunition);
        let (_, _, _, _, inventory, _) = self.stations.get(station.into()).ok()?;
        let available = inventory.available_right_now(&AMMUNITION_ITEM_ID);
        (missing > 0 && available > 0).then(|| buy_ammunition(station, missing))
    }

    /// Some fleets don't let anybody leave.
    fn allowed_supplies(&self, ship: Entity) -> FleetSupplies {
        let fleet = self.ships.get(ship).ok().and_then(|x| x.role.fleet());
        let fleet = fleet.and_then(|x| self.fleets.get(x));
        fleet.map(|x| x.supplies).unwrap_or_default()
    }

    /// Whether the ship should use its free time to get repairs or ammunition, and is actually going to get some.
    pub fn should_visit(&mut self, ship: Entity) -> bool {
        let allowed = self.allowed_supplies(ship);
        let condition = self.ships.get(ship);
        let is_badly_damaged = condition.is_ok_and(|x| {
            let limit = allowed.retreat_limit();
            x.health.is_badly_damaged(limit)
        });
        (is_badly_damaged && self.find_repairs(ship, &Assignments::default()).is_some())
            || (allowed.is_reloading && self.find_ammunition(ship, RESTOCK_BELOW).is_some())
    }

    /// Whether anybody has something for this ship, even if it's still able to fight without that.
    fn is_worth_a_visit(&mut self, ship: Entity) -> bool {
        self.find_repairs(ship, &Assignments::default()).is_some()
            || self.find_ammunition(ship, EVERYTHING).is_some()
    }

    /// There's no point in leaving if nobody is able to help.
    fn should_retreat(&mut self, ship: Entity, trouble: Trouble) -> bool {
        let Ok(condition) = self.ships.get(ship) else {
            return false;
        };
        let (faction, position) = (condition.owner.faction_id, *condition.position);
        let is_able_to_fire = condition.is_able_to_fire();
        let allowed = self.allowed_supplies(ship);
        match (trouble, condition.is_warship()) {
            (Trouble::UnderAttack, true) | (Trouble::OutOfAmmunition, false) => false,
            (Trouble::BadlyDamaged, _) if !allowed.is_retreating => false,
            (Trouble::OutOfAmmunition, _) if !allowed.is_reloading => false,
            // Whoever has other guns keeps on fighting if there's no ammunition anyway
            (Trouble::OutOfAmmunition, true) if is_able_to_fire => {
                self.find_ammunition(ship, RESTOCK_BELOW).is_some()
            }
            _ => self.closest_station(faction, position).is_some(),
        }
    }
}

/// How much a station has to provide at least. Returns None if there's nothing missing.
fn worth_the_trip(missing: u32, maximum: u32) -> Option<u32> {
    let share = u64::from(maximum) * u64::from(constants::WORTH_THE_TRIP_PERCENTAGE) / 100;
    (missing > 0).then(|| missing.min((share as u32).max(1)))
}

/// Makes ships drop everything if there's a good reason to do so.
pub(crate) fn start_retreats(
    mut commands: Commands,
    mut messages: MessageReader<ShipIsInTroubleEvent>,
    simulation_time: Res<SimulationTime>,
    mut havens: Havens,
    mut ships: Query<(&mut TaskQueue, Has<Retreat>)>,
    mut cancelled_writers: AllTaskCancelledMessageWriters,
) {
    for message in messages.read() {
        let ship = message.ship;
        let Ok((mut queue, is_retreating)) = ships.get_mut(ship.into()) else {
            continue;
        };
        if is_retreating || !havens.should_retreat(ship.into(), message.trouble) {
            continue;
        }
        let Some(position) = havens.distances.position_of(ship) else {
            continue;
        };
        cancel_all_tasks(&mut commands, ship, &mut queue, &mut cancelled_writers);
        let retreat = Retreat::start(position, &simulation_time);
        commands.entity(ship.into()).insert(retreat);
    }
}

/// Everyone who's missing something leaves right away, as long as there's a station that's able to help.
/// The others wait for them, see [Fleet::is_resupplying](common::session_data::Fleet::is_resupplying).
#[allow(clippy::type_complexity)]
pub(crate) fn resupply_fleets(
    mut commands: Commands,
    mut messages: MessageReader<ResupplyFleetCommand>,
    simulation_time: Res<SimulationTime>,
    mut havens: Havens,
    mut ships: Query<(
        Entity,
        &Ship,
        &ShipBehavior<FleetBehavior>,
        &mut TaskQueue,
        Option<&mut Retreat>,
    )>,
    mut cancelled_writers: AllTaskCancelledMessageWriters,
) {
    let fleets: Vec<_> = messages.read().map(|x| x.fleet).collect();
    let ships = ships.iter_mut();
    let mut ships: Vec<_> = ships.filter(|x| fleets.contains(&x.2.fleet)).collect();
    ships.sort_unstable_by_key(|x| x.1.id());
    for (ship, _, _, mut queue, retreat) in ships {
        if let Some(mut retreat) = retreat {
            retreat.is_complete_resupply = true;
            continue;
        }
        let Some(position) = havens.distances.position_of(ShipEntity::from(ship)) else {
            continue;
        };
        if havens.is_worth_a_visit(ship) {
            cancel_all_tasks(
                &mut commands,
                ship.into(),
                &mut queue,
                &mut cancelled_writers,
            );
            commands.entity(ship).insert(Retreat {
                is_complete_resupply: true,
                ..Retreat::start(position, &simulation_time)
            });
        }
    }
}

/// Decides what comes next for everyone who's done with the previous part of their retreat.
pub(crate) fn handle_idle_ships(
    mut commands: Commands,
    simulation_time: Res<SimulationTime>,
    mut retreating: Query<(Entity, &Ship, &mut Retreat), ShipIsIdleFilter>,
    mut havens: Havens,
    task_queues: Query<(Entity, &TaskQueue)>,
    danger: DangerSearch,
    mut task_writer: MessageWriter<InsertTaskIntoQueueCommand>,
) {
    let now = simulation_time.now();
    let ships = retreating.iter_mut();
    let mut ships: Vec<_> = ships
        .filter(|(_, _, x)| now.has_passed(x.next_update))
        .collect();
    if ships.is_empty() {
        return;
    }
    // The first ones get the best places, so the order has to be the same on every machine
    ships.sort_unstable_by_key(|(_, ship, _)| ship.id());

    let danger = danger.find();
    let mut visitors = Assignments::from_tasks(task_queues, |_, task| match task {
        TaskKind::Repair { data } => Some((data.target.into(), 1)),
        _ => None,
    });
    let next_update = now.add_seconds(constants::SECONDS_BETWEEN_SHIP_BEHAVIOR_IDLE_UPDATES);

    for (ship, _, mut retreat) in ships {
        let plan = Plan::new(ship, &retreat, &mut havens, &mut visitors, |x, sector| {
            danger.threatens(x, sector)
        });
        retreat.next_update = next_update;
        // Nobody has to wait for a ship that's just hoping for better times
        retreat.is_complete_resupply &= plan.gets_supplies;
        if plan.is_done {
            commands.entity(ship).remove::<Retreat>();
        }
        for task in plan.tasks {
            task_writer.write(InsertTaskIntoQueueCommand {
                entity: ship,
                task,
                insertion_mode: TaskInsertionMode::Append,
            });
        }
    }
}

/// What a ship does next. If there are no tasks, it stays where it is.
struct Plan {
    tasks: Vec<TaskKind>,
    /// Whether that's the end of the retreat, even though there might still be a way back.
    is_done: bool,
    /// Whether there's a station that's able to help.
    gets_supplies: bool,
}

impl Plan {
    const WAIT: Self = Self {
        tasks: Vec::new(),
        is_done: false,
        gets_supplies: false,
    };

    fn new(
        ship: Entity,
        retreat: &Retreat,
        havens: &mut Havens,
        visitors: &mut Assignments,
        is_dangerous: impl Fn(PersistentFactionId, SectorEntity) -> bool,
    ) -> Self {
        let Ok(condition) = havens.ships.get(ship) else {
            return Self::WAIT;
        };
        let (faction, position) = (condition.owner.faction_id, *condition.position);
        let (is_warship, is_docked) = (condition.is_warship(), condition.docked.is_some());
        // They know where to go on their own. Fleets might be somewhere else by now.
        let has_other_plans = condition.role.is_working() || condition.role.fleet().is_some();
        let limit = havens.allowed_supplies(ship).retreat_limit();
        let is_able_to_fight =
            condition.is_able_to_fire() && !condition.health.is_badly_damaged(limit);
        // Whoever is part of a fleet might have to wait for the others, but there's not enough space for that in here
        let fleet = condition.role.fleet();
        let occupied_station = condition.docked.filter(|_| fleet.is_some()).map(|x| x.at);
        let is_back = !is_docked && condition.is_close_to(&retreat.from);
        let is_dangerous = |sector| is_dangerous(faction, sector);

        if !is_warship && is_dangerous(position.sector) {
            return match is_docked {
                true => Self::WAIT,
                false => Self::hide(havens, faction, position, is_dangerous),
            };
        }
        if let Some(target) = havens.find_repairs(ship, visitors) {
            visitors.add(target, 1);
            let repair = Repair::new(target).into();
            let ammunition = havens.find_ammunition_at(ship, target);
            return Self::resupply(ammunition.into_iter().chain([repair]));
        }
        let restock_below = match retreat.is_complete_resupply {
            true => EVERYTHING,
            false => RESTOCK_BELOW,
        };
        if let Some((target, amount)) = havens.find_ammunition(ship, restock_below) {
            return Self::resupply([buy_ammunition(target, amount)]);
        }
        if is_warship
            && !is_able_to_fight
            && let Some(station) = havens.closest_station(faction, position)
        {
            return Self::wait_at(station, ship, havens);
        }
        if has_other_plans || is_back {
            let leave = occupied_station.map(|x| wait_next_to(x).into());
            return Self {
                tasks: leave.into_iter().collect(),
                is_done: true,
                ..Self::WAIT
            };
        }
        if !is_warship && is_dangerous(retreat.from.sector) {
            return Self::WAIT;
        }
        let way_back = MoveToPosition {
            sector_position: retreat.from,
        };
        Self {
            tasks: vec![way_back.into()],
            is_done: true,
            ..Self::WAIT
        }
    }

    fn go_on(tasks: impl IntoIterator<Item = TaskKind>) -> Self {
        Self {
            tasks: tasks.into_iter().collect(),
            ..Self::WAIT
        }
    }

    fn resupply(tasks: impl IntoIterator<Item = TaskKind>) -> Self {
        Self {
            gets_supplies: true,
            ..Self::go_on(tasks)
        }
    }

    /// If possible, not in a sector that's just as bad as this one.
    fn hide(
        havens: &mut Havens,
        faction: PersistentFactionId,
        position: SectorPosition,
        is_dangerous: impl Fn(SectorEntity) -> bool,
    ) -> Self {
        let nobody = Assignments::default();
        let station = havens
            .closest(faction, position, &nobody, |_, sector, _, _| {
                sector == position.sector || !is_dangerous(sector)
            })
            .or_else(|| havens.closest_station(faction, position));
        match station {
            Some(station) => {
                let target = station.into();
                Self::go_on([DockAtEntity { target }.into()])
            }
            None => Self {
                is_done: true,
                ..Self::WAIT
            },
        }
    }

    /// Stays outside, otherwise nobody else would be able to dock.
    fn wait_at(station: StationEntity, ship: Entity, havens: &Havens) -> Self {
        let is_there = havens.ships.get(ship).is_ok_and(|x| {
            let position = havens.distances.position_of(station);
            x.docked.is_none() && position.is_some_and(|position| x.is_close_to(&position))
        });
        if is_there {
            return Self::WAIT;
        }
        Self::go_on([wait_next_to(station.into()).into()])
    }
}

fn wait_next_to(station: TypedEntity) -> MoveToEntity {
    MoveToEntity {
        target: station,
        stop_at_target: true,
        desired_distance_to_target: constants::DOCKING_DISTANCE_TO_STATION,
    }
}

fn buy_ammunition(station: StationEntity, amount: u32) -> TaskKind {
    let data = ExchangeWareData::Buy(AMMUNITION_ITEM_ID, amount);
    ExchangeWares::new(station.into(), data).into()
}
