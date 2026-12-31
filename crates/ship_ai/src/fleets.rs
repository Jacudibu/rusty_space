//! Fleets receive orders as a whole, so somebody has to translate that into tasks for every single one of their ships.
//!
//! The slowest ship leads its fleet. Whoever isn't with the others has to get to it first, for example because the ship is
//! new, or because it had to get repairs.

use crate::retreats::Havens;
use crate::roles::ChangeRoleCommand;
use crate::task_cancellation::cancel_all_tasks;
use crate::utility::target_search::{Presence, TargetSearch, Targets};
use bevy::ecs::query::QueryData;
use bevy::ecs::system::SystemParam;
use bevy::math::{Vec2, ops};
use bevy::prelude::{Commands, Entity, MessageWriter, ParamSet, Query, Res, ResMut, With, Without};
use common::commands::{InsertTaskIntoQueueCommand, TaskInsertionMode};
use common::components::ship_behavior::ShipBehavior;
use common::components::ship_velocity::ShipVelocity;
use common::components::task_kind::TaskKind;
use common::components::task_queue::TaskQueue;
use common::components::{Engine, Guns, IsDocked, Owner, Retreat, Sector, Ship};
use common::constants;
use common::events::task_events::AllTaskCancelledMessageWriters;
use common::session_data::{Fleet, FleetId, FleetOrder, Fleets, Wars};
use common::simulation_time::{SimulationTime, SimulationTimestamp};
use common::types::entity_id_map::AllEntityIdMaps;
use common::types::entity_wrappers::{SectorEntity, ShipEntity, TypedEntity};
use common::types::map_layout::MapLayout;
use common::types::persistent_entity_id::ComponentWithPersistentId;
use common::types::sector_position::SectorPosition;
use common::types::ship_behaviors::FleetBehavior;
use common::types::ship_role::ShipRole;
use common::types::ship_tasks::{Attack, Follow, MoveToPosition};
use economy::Inventory;
use game_data::AMMUNITION_ITEM_ID;
use std::collections::BTreeMap;
use std::f32::consts::PI;

/// The space between two ships, unless there are so many of them that they have to get closer to each other.
const SPACING: f32 = 24.0;
const MAX_RADIUS: f32 = 0.6 * constants::SECTOR_INCIRCLE_RADIUS;
/// Ships don't have to return to their exact position if they are close enough.
const TOLERANCE: f32 = 64.0;

#[derive(QueryData)]
#[query_data(mutable)]
pub(crate) struct Member {
    entity: Entity,
    ship: &'static Ship,
    behavior: &'static mut ShipBehavior<FleetBehavior>,
    queue: &'static mut TaskQueue,
    position: &'static SectorPosition,
    engine: &'static Engine,
    guns: Option<&'static Guns>,
    inventory: &'static Inventory,
    retreat: Option<&'static Retreat>,
}

impl MemberItem<'_, '_> {
    fn sector(&self) -> SectorEntity {
        self.position.sector
    }

    fn is_retreating(&self) -> bool {
        self.retreat.is_some()
    }

    /// Whether a fleet that's getting supplies has to wait for this ship. It doesn't for those which only just started to exist.
    fn is_awaited(&self) -> bool {
        match self.retreat {
            Some(retreat) => retreat.is_complete_resupply,
            None => !self.behavior.is_with_fleet && !self.behavior.is_replacement,
        }
    }

    fn is_idle(&self) -> bool {
        self.queue.active_task().is_none()
    }

    fn is_able_to_fire(&self) -> bool {
        let ammunition = self.inventory.available_right_now(&AMMUNITION_ITEM_ID);
        (self.guns).is_some_and(|x| x.usable_with(ammunition).next().is_some())
    }

    fn followed_ship(&self) -> Option<ShipEntity> {
        match self.queue.kinds().last() {
            Some(TaskKind::Follow { data }) => Some(data.target),
            _ => None,
        }
    }
}

/// Where everyone in a fleet should be.
struct Formation {
    center: SectorPosition,
    spacing: f32,
    radius: f32,
}

impl Formation {
    fn new(center: SectorPosition, ships: usize) -> Self {
        let rings = (ships.max(1) as f32).sqrt();
        let spacing = SPACING.min(MAX_RADIUS / rings);
        Self {
            center,
            spacing,
            radius: spacing * rings,
        }
    }

    /// All of them are part of a spiral, just like the seeds of a sunflower. That way, there's the same amount of space
    /// around everyone.
    fn position_of(&self, index: usize) -> Vec2 {
        let golden_angle = PI * (3.0 - 5.0_f32.sqrt());
        let angle = golden_angle * index as f32;
        let direction = Vec2::new(ops::cos(angle), ops::sin(angle));
        self.center.local_position + direction * self.spacing * (index as f32).sqrt()
    }

    fn includes(&self, position: &SectorPosition) -> bool {
        let delta = position.local_position - self.center.local_position;
        position.sector == self.center.sector && delta.length() <= self.radius + TOLERANCE
    }
}

/// The current order, with everything that's necessary to follow it.
enum Goal {
    Wait,
    Move(Formation),
    Fight(Formation),
    Attack(Prey),
    Escort(ShipEntity, SectorPosition),
}

/// Somebody the entire fleet is after.
struct Prey {
    target: TypedEntity,
    /// Nobody is able to reach it for as long as it's inside of a station.
    is_docked: bool,
    /// For everyone who isn't able to attack it right now.
    formation: Formation,
}

impl Goal {
    /// Who may be attacked right now. The others only fire at whoever is in range.
    fn enemies_in(&self, sector: SectorEntity) -> Enemies {
        match self {
            Self::Wait => Enemies::Everyone,
            Self::Fight(formation) if formation.center.sector == sector => Enemies::Everyone,
            // There's nothing better to do until the target comes out again
            Self::Attack(x) if x.is_docked && x.formation.center.sector == sector => {
                Enemies::Everyone
            }
            Self::Escort(_, position) if position.sector == sector => Enemies::Ships,
            _ => Enemies::Nobody,
        }
    }
}

#[derive(Copy, Clone, PartialEq)]
enum Enemies {
    Everyone,
    Ships,
    Nobody,
}

/// What a ship does unless it needs supplies first.
struct Wish {
    ship: Entity,
    position: SectorPosition,
    task: Option<TaskKind>,
}

#[derive(SystemParam)]
pub(crate) struct Places<'w, 's> {
    ids: AllEntityIdMaps<'w>,
    wars: Res<'w, Wars>,
    owners: Query<'w, 's, &'static Owner>,
    docked: Query<'w, 's, (), With<IsDocked>>,
    positions: Query<'w, 's, &'static SectorPosition>,
    sectors: Query<'w, 's, &'static Sector>,
    map_layout: Res<'w, MapLayout>,
}

impl Places<'_, '_> {
    /// Returns None if the order doesn't make any sense anymore.
    fn find_goal(&self, fleet: &Fleet, ships: usize) -> Option<Goal> {
        let Some(order) = fleet.order() else {
            return Some(Goal::Wait);
        };
        if let FleetOrder::Escort(ship) = order {
            let ship = *self.ids.ships.get_entity(ship)?;
            let position = *self.positions.get(ship.into()).ok()?;
            return Some(Goal::Escort(ship, position));
        }
        if let FleetOrder::Attack(target) = order {
            let target = self.ids.get_entity(target)?;
            let owner = self.owners.get(target.into()).ok()?;
            // They might have made peace in the meantime
            if !self.wars.are_enemies(fleet.owner, owner.faction_id) {
                return None;
            }
            let position = *self.positions.get(target.into()).ok()?;
            return Some(Goal::Attack(Prey {
                target,
                is_docked: self.docked.contains(target.into()),
                formation: Formation::new(position, ships),
            }));
        }
        let position = order.position()?;
        let center = SectorPosition {
            sector: *self.ids.sectors.get_entity(&position.sector)?,
            local_position: position.local_position,
        };
        let formation = Formation::new(center, ships);
        Some(match order {
            FleetOrder::Move(_) => Goal::Move(formation),
            _ => Goal::Fight(formation),
        })
    }

    /// Whoever would end up outside of the sector goes to the center of the fleet instead.
    fn find_place(&self, formation: &Formation, index: usize) -> SectorPosition {
        let local_position = formation.position_of(index);
        let sector = self.sectors.get(formation.center.sector.into());
        let is_inside = sector.is_ok_and(|x| {
            let layout = &self.map_layout;
            layout.is_within_sector(x.size, local_position)
        });
        match is_inside {
            true => SectorPosition::new(formation.center.sector, local_position),
            false => formation.center,
        }
    }
}

/// Finds out what every ship has to do for its fleet.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn command_fleets(
    mut commands: Commands,
    mut params: ParamSet<((ResMut<Fleets>, Query<Member>), Havens)>,
    places: Places,
    target_search: TargetSearch,
    simulation_time: Res<SimulationTime>,
    mut task_writer: MessageWriter<InsertTaskIntoQueueCommand>,
    mut role_writer: MessageWriter<ChangeRoleCommand>,
    mut cancelled_writers: AllTaskCancelledMessageWriters,
) {
    let (mut fleets, mut ships) = params.p0();
    if ships.is_empty() {
        return;
    }
    let mut members = BTreeMap::<FleetId, Vec<_>>::new();
    for ship in &mut ships {
        let fleet = members.entry(ship.behavior.fleet).or_default();
        fleet.push(ship);
    }
    let presence = target_search.find_presence();
    let mut conductor = Conductor {
        commands: &mut commands,
        cancelled_writers: &mut cancelled_writers,
        places: &places,
        presence,
        target_search: &target_search,
        targets: None,
        // Cancelled tasks are cleaned up at the end of this tick. It's too early to make any new plans before that.
        next_tick: simulation_time.now().add_milliseconds(1),
        next_update: (simulation_time.now())
            .add_seconds(constants::SECONDS_BETWEEN_SHIP_BEHAVIOR_IDLE_UPDATES),
        attacks: Vec::new(),
        wishes: Vec::new(),
    };
    let is_due = |x: &MemberItem| {
        let now = simulation_time.now();
        x.is_idle() && now.has_passed(x.behavior.next_idle_update)
    };

    for (id, fleet) in fleets.iter_mut() {
        let Some(mut members) = members.remove(&id) else {
            continue;
        };
        members.sort_unstable_by_key(|x| x.ship.id());
        conductor.command(fleet, &mut members, is_due);
    }

    // There's nobody left who could tell them what to do
    let mut abandoned: Vec<_> = members.into_values().flatten().collect();
    abandoned.sort_unstable_by_key(|x| x.ship.id());
    for ship in abandoned {
        role_writer.write(ChangeRoleCommand {
            entity: ship.entity.into(),
            role: ShipRole::HoldPosition,
            cancel_tasks: !ship.is_retreating(),
        });
    }

    let Conductor {
        attacks, wishes, ..
    } = conductor;
    let mut insert = |entity, task| {
        task_writer.write(InsertTaskIntoQueueCommand {
            entity,
            task,
            insertion_mode: TaskInsertionMode::Append,
        });
    };
    for (ship, target) in attacks {
        let pursue = false;
        insert(ship, Attack { target, pursue }.into());
    }
    let mut havens = params.p1();
    for wish in wishes {
        if havens.should_visit(wish.ship) {
            let retreat = Retreat::start(wish.position, &simulation_time);
            commands.entity(wish.ship).insert(retreat);
        } else if let Some(task) = wish.task {
            insert(wish.ship, task);
        }
    }
}

struct Conductor<'a, 'w, 's, 'cw, 'cs, 'x> {
    commands: &'a mut Commands<'cw, 'cs>,
    cancelled_writers: &'a mut AllTaskCancelledMessageWriters<'x>,
    places: &'a Places<'w, 's>,
    presence: Presence<'a>,
    target_search: &'a TargetSearch<'w, 's>,
    /// Only collected if somebody needs them.
    targets: Option<Targets<'a>>,
    next_tick: SimulationTimestamp,
    next_update: SimulationTimestamp,
    attacks: Vec<(Entity, TypedEntity)>,
    wishes: Vec<Wish>,
}

impl Conductor<'_, '_, '_, '_, '_, '_> {
    fn stop(&mut self, ship: &mut MemberItem) {
        let entity = ship.entity.into();
        cancel_all_tasks(
            self.commands,
            entity,
            &mut ship.queue,
            self.cancelled_writers,
        );
        ship.behavior.next_idle_update = self.next_tick;
    }

    fn command(
        &mut self,
        fleet: &mut Fleet,
        members: &mut [MemberItem],
        is_due: impl Fn(&MemberItem) -> bool,
    ) {
        let is_order_new = fleet.take_new_order();
        for ship in members.iter_mut() {
            if ship.is_retreating() {
                ship.behavior.is_with_fleet = false;
            } else if is_order_new {
                self.stop(ship);
            }
        }
        let Some(leader) = choose_leader(members) else {
            // All of them are on their way to a station
            return;
        };
        self.gather(members, leader);

        let is_present = |x: &&MemberItem| x.behavior.is_with_fleet;
        let amount = members.iter().filter(is_present).count();
        if fleet.is_resupplying() && !members.iter().any(MemberItem::is_awaited) {
            fleet.finish_resupply();
        }
        let goal = match fleet.is_resupplying() {
            true => Goal::Wait,
            false => loop {
                match self.places.find_goal(fleet, amount) {
                    Some(goal) => break goal,
                    None => fleet.finish_order(),
                }
            },
        };

        let present = members.iter_mut().filter(|x| x.behavior.is_with_fleet);
        for (index, ship) in present.enumerate() {
            if self.should_interrupt(fleet, &goal, ship) {
                self.stop(ship);
            }
            if is_due(ship) {
                ship.behavior.next_idle_update = self.next_update;
                self.choose_task(fleet, &goal, ship, index);
            }
        }
        for ship in members.iter_mut() {
            if !ship.behavior.is_with_fleet && !ship.is_retreating() && is_due(ship) {
                ship.behavior.next_idle_update = self.next_update;
                self.wishes.push(Wish {
                    ship: ship.entity,
                    position: *ship.position,
                    task: Some(Follow { target: leader.0 }.into()),
                });
            }
        }
        self.finish_order(fleet, &goal, members);
    }

    /// Whoever is in the same sector as the leader is with the fleet. Everybody else has to follow it.
    fn gather(&mut self, members: &mut [MemberItem], (leader, sector): (ShipEntity, SectorEntity)) {
        let everyone: Vec<_> = members.iter().map(|x| ShipEntity::from(x.entity)).collect();
        for ship in members {
            if ship.is_retreating() || ship.behavior.is_with_fleet {
                continue;
            }
            let has_arrived = ship.sector() == sector;
            ship.behavior.is_with_fleet = has_arrived;
            ship.behavior.is_replacement &= !has_arrived;
            // They might also follow somebody else because they were told to
            let followed = ship.followed_ship().filter(|x| everyone.contains(x));
            if followed.is_some_and(|x| has_arrived || x != leader) {
                self.stop(ship);
            }
        }
    }

    fn has_enemies(&self, fleet: &Fleet, goal: &Goal, sector: SectorEntity) -> bool {
        let enemies = goal.enemies_in(sector);
        let has_ships = || self.presence.has_enemy_ships(fleet.owner, sector);
        let has_stations = || self.presence.has_enemy_stations(fleet.owner, sector);
        match enemies {
            Enemies::Everyone => has_ships() || has_stations(),
            Enemies::Ships => has_ships(),
            Enemies::Nobody => false,
        }
    }

    /// There's something more important than whatever the ship is doing for its fleet right now.
    /// Tasks that were given to a single ship should be left alone.
    fn should_interrupt(&self, fleet: &Fleet, goal: &Goal, ship: &MemberItem) -> bool {
        let is_able_to_attack =
            || ship.is_able_to_fire() && self.has_enemies(fleet, goal, ship.sector());
        match (goal, ship.queue.active_task().map(|x| &x.kind)) {
            (Goal::Fight(formation), Some(TaskKind::MoveToPosition { data })) => {
                formation.includes(&data.sector_position) && is_able_to_attack()
            }
            (Goal::Attack(prey), Some(TaskKind::MoveToPosition { data })) => {
                let is_waiting = prey.formation.includes(&data.sector_position);
                let is_reachable = !prey.is_docked && ship.is_able_to_fire();
                is_waiting && (is_reachable || is_able_to_attack())
            }
            (Goal::Escort(escorted, _), Some(TaskKind::Follow { data })) => {
                data.target == *escorted && is_able_to_attack()
            }
            (Goal::Escort(_, position), Some(TaskKind::Attack { data })) => {
                !data.pursue && position.sector != ship.sector()
            }
            _ => false,
        }
    }

    fn choose_task(&mut self, fleet: &Fleet, goal: &Goal, ship: &MemberItem, index: usize) {
        if self.has_enemies(fleet, goal, ship.sector())
            && let Some(target) = self.find_target(fleet, goal, ship)
        {
            self.attacks.push((ship.entity, target));
            return;
        }
        let task = match goal {
            Goal::Wait => None,
            Goal::Attack(prey) if !prey.is_docked && ship.is_able_to_fire() => {
                let (target, pursue) = (prey.target, true);
                Some(Attack { target, pursue }.into())
            }
            Goal::Move(formation)
            | Goal::Fight(formation)
            | Goal::Attack(Prey { formation, .. }) => {
                let is_there = formation.includes(ship.position);
                (!is_there).then(|| {
                    let sector_position = self.places.find_place(formation, index);
                    MoveToPosition { sector_position }.into()
                })
            }
            Goal::Escort(target, _) => {
                let is_escorted = *target == ShipEntity::from(ship.entity);
                (!is_escorted).then(|| Follow { target: *target }.into())
            }
        };
        self.wishes.push(Wish {
            ship: ship.entity,
            position: *ship.position,
            task,
        });
    }

    fn find_target(
        &mut self,
        fleet: &Fleet,
        goal: &Goal,
        ship: &MemberItem,
    ) -> Option<TypedEntity> {
        let ammunition = ship.inventory.available_right_now(&AMMUNITION_ITEM_ID);
        let guns: Vec<_> = ship.guns?.usable_with(ammunition).collect();
        if guns.is_empty() {
            return None;
        }
        let targets = (self.targets).get_or_insert_with(|| self.target_search.collect());
        match goal.enemies_in(ship.sector()) {
            Enemies::Everyone => targets.best_target(fleet.owner, ship.position, &guns),
            Enemies::Ships => targets.best_ship(fleet.owner, ship.position, &guns),
            Enemies::Nobody => None,
        }
    }

    fn finish_order(&self, fleet: &mut Fleet, goal: &Goal, members: &[MemberItem]) {
        let mut present = members.iter().filter(|x| x.behavior.is_with_fleet);
        match (goal, fleet.order()) {
            (Goal::Move(formation), _) => {
                if present.all(|x| x.is_idle() && formation.includes(x.position)) {
                    fleet.finish_order();
                }
            }
            (Goal::Fight(formation), Some(FleetOrder::Clear(_))) => {
                let sector = formation.center.sector;
                if present.any(|x| x.sector() == sector) && !self.has_enemies(fleet, goal, sector) {
                    fleet.finish_order();
                }
            }
            _ => {}
        }
    }
}

/// The slowest one who's already there. If there's nobody, all others gather around one of them.
fn choose_leader(members: &mut [MemberItem]) -> Option<(ShipEntity, SectorEntity)> {
    let available = members.iter_mut().filter(|x| !x.is_retreating());
    let leader = available.min_by(|a, b| {
        let is_missing = |x: &MemberItem| !x.behavior.is_with_fleet;
        let order = is_missing(a).cmp(&is_missing(b));
        let order = order.then_with(|| a.engine.max_speed.total_cmp(&b.engine.max_speed));
        order.then_with(|| a.ship.id().cmp(&b.ship.id()))
    })?;
    leader.behavior.is_with_fleet = true;
    leader.behavior.is_replacement = false;
    Some((leader.entity.into(), leader.sector()))
}

/// Everybody should arrive at the same time, so nobody is faster than the slowest ship.
///
/// The limits aren't part of save files. That's why they have to be there before anybody moves.
#[allow(clippy::type_complexity)]
pub(crate) fn limit_speed(
    mut ships: Query<(
        &Engine,
        &TaskQueue,
        &ShipBehavior<FleetBehavior>,
        &mut ShipVelocity,
    )>,
    mut others: Query<&mut ShipVelocity, (With<Ship>, Without<ShipBehavior<FleetBehavior>>)>,
) {
    let mut limits = BTreeMap::<FleetId, f32>::new();
    for (engine, _, behavior, _) in &ships {
        if behavior.is_with_fleet {
            let limit = limits.entry(behavior.fleet).or_insert(engine.max_speed);
            *limit = limit.min(engine.max_speed);
        }
    }
    for (_, queue, behavior, mut velocity) in &mut ships {
        let is_travelling = match queue.kinds().last() {
            Some(TaskKind::MoveToPosition { .. }) => true,
            // Everyone is on their own once they are in the same sector as the target
            Some(TaskKind::Attack { data }) => {
                let active = queue.active_task().map(|x| &x.kind);
                data.pursue && !matches!(active, Some(TaskKind::Attack { .. }))
            }
            _ => false,
        };
        velocity.speed_limit = (behavior.is_with_fleet && is_travelling)
            .then(|| limits.get(&behavior.fleet).copied())
            .flatten();
    }
    for mut velocity in &mut others {
        if velocity.speed_limit.is_some() {
            velocity.speed_limit = None;
        }
    }
}
