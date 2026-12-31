//! Fleets that miss some ships get them from the reserve, or from other fleets that have more than they need.
//!
//! Nobody waits for anyone else, so all of them fly to their new fleet on their own. Whatever is still missing after that has
//! to be built by shipyards.

use crate::task_cancellation::cancel_all_tasks;
use bevy::platform::collections::HashSet;
use bevy::prelude::{Commands, Entity, Has, Query, Res};
use common::components::ship_behavior::ShipBehavior;
use common::components::shipyard::Shipyard;
use common::components::task_kind::TaskKind;
use common::components::task_queue::TaskQueue;
use common::components::{Owner, Retreat, Ship};
use common::constants::TICKS_PER_SECOND;
use common::events::task_events::AllTaskCancelledMessageWriters;
use common::session_data::{FleetId, FleetRequests, FleetStrengths, Fleets, ShipTemplateId};
use common::simulation_time::SimulationTime;
use common::types::behavior_builder::BehaviorBuilder;
use common::types::persistent_entity_id::{
    ComponentWithPersistentId, PersistentFactionId, PersistentShipId,
};
use common::types::ship_behaviors::FleetBehavior;
use common::types::ship_role::{CurrentShipRole, ShipRole};
use navigation::Distances;
use std::collections::BTreeMap;

/// Shipyards start new ships once per second. This happens one tick earlier, so nobody builds what's already there.
pub(crate) fn is_time_to_update(simulation_time: Res<SimulationTime>) -> bool {
    (simulation_time.tick() + 1).is_multiple_of(TICKS_PER_SECOND as u32)
}

/// Whoever is still on their way turns around as soon as their fleet doesn't request any ships anymore.
/// They don't have to return to anywhere, but they are available for everyone else.
#[allow(clippy::type_complexity)]
pub(crate) fn turn_around(
    mut commands: Commands,
    fleets: Res<Fleets>,
    simulation_time: Res<SimulationTime>,
    mut ships: Query<(
        Entity,
        &Ship,
        &ShipBehavior<FleetBehavior>,
        &mut TaskQueue,
        Has<Retreat>,
    )>,
    mut cancelled_writers: AllTaskCancelledMessageWriters,
) {
    let mut replacements: Vec<_> = ships
        .iter_mut()
        .filter(|(_, _, behavior, ..)| {
            let is_requested = || {
                let fleet = fleets.get(behavior.fleet);
                fleet.is_some_and(|x| x.supplies.is_requesting_ships)
            };
            behavior.is_replacement && !behavior.is_with_fleet && !is_requested()
        })
        .collect();
    replacements.sort_unstable_by_key(|x| x.1.id());

    let next_tick = simulation_time.now().add_milliseconds(1);
    for (entity, _, _, mut queue, is_retreating) in replacements {
        if !is_retreating {
            let ship = entity.into();
            cancel_all_tasks(&mut commands, ship, &mut queue, &mut cancelled_writers);
        }
        BehaviorBuilder::FleetReserve
            .build_and_replace_component(commands.entity(entity), next_tick);
    }
}

/// A ship that could join another fleet.
struct Candidate {
    entity: Entity,
    id: PersistentShipId,
    owner: PersistentFactionId,
    template: ShipTemplateId,
    /// Returns None if it's part of the reserve.
    fleet: Option<FleetId>,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn assign_replacements(
    mut commands: Commands,
    fleets: Res<Fleets>,
    simulation_time: Res<SimulationTime>,
    mut ships: Query<(
        Entity,
        &Ship,
        &Owner,
        CurrentShipRole,
        &mut TaskQueue,
        Has<Retreat>,
    )>,
    members: Query<(Entity, &Ship, &ShipBehavior<FleetBehavior>)>,
    shipyards: Query<&Shipyard>,
    mut distances: Distances,
    mut cancelled_writers: AllTaskCancelledMessageWriters,
) {
    if fleets.is_empty() {
        return;
    }
    let mut strengths = FleetStrengths::default();
    // Whoever has the lowest id tells where the fleet is
    let mut representatives = BTreeMap::<FleetId, (PersistentShipId, Entity)>::new();
    for (entity, ship, behavior) in &members {
        strengths.add(behavior.fleet, ship.config_id().id);
        if behavior.is_with_fleet {
            let current = (ship.id(), entity);
            let first = representatives.entry(behavior.fleet).or_insert(current);
            *first = current.min(*first);
        }
    }
    // Nobody has to replace whoever is already being replaced
    let mut requested = strengths;
    let mut spare_ships = BTreeMap::<(FleetId, ShipTemplateId), u32>::new();
    for (id, fleet) in fleets.iter() {
        for template in requested.templates_of(id) {
            let spare = fleet.count_spare(template, requested.count(id, template));
            spare_ships.insert((id, template), spare);
        }
    }
    for (fleet, template) in shipyards.iter().flat_map(|x| x.ships_for_fleets()) {
        requested.add(fleet, template);
    }
    let mut requests = FleetRequests::new(&fleets, &requested);
    if requests.is_empty() {
        return;
    }

    let mut candidates: Vec<_> = ships
        .iter()
        .filter_map(|(entity, ship, owner, role, queue, is_retreating)| {
            let is_fighting = matches!(
                queue.active_task().map(|x| &x.kind),
                Some(TaskKind::Attack { .. })
            );
            if is_retreating || is_fighting {
                return None;
            }
            let template = ship.config_id().id;
            let fleet = match role.get() {
                ShipRole::FleetReserve => None,
                ShipRole::Fleet(fleet) if spare_ships.get(&(fleet, template))? > &0 => Some(fleet),
                _ => return None,
            };
            Some(Candidate {
                entity,
                id: ship.id(),
                owner: owner.faction_id,
                template,
                fleet,
            })
        })
        .collect();
    candidates.sort_unstable_by_key(|x| x.id);

    let mut unavailable = HashSet::new();
    let mut taken = HashSet::new();
    let mut choices = BTreeMap::<_, Vec<usize>>::new();
    let next_tick = simulation_time.now().add_milliseconds(1);
    while let Some((fleet, template)) =
        requests.next(|_, fleet, template| !unavailable.contains(&(fleet, template)))
    {
        let choices = choices.entry((fleet, template)).or_insert_with(|| {
            let owner = fleets.get(fleet).map(|x| x.owner);
            let destination = representatives.get(&fleet);
            let destination = destination.and_then(|(_, x)| distances.position_of(*x));
            let choices = (candidates.iter().enumerate())
                .filter(|(_, x)| Some(x.owner) == owner && x.template == template);
            let mut choices: Vec<_> = choices
                .filter_map(|(index, x)| {
                    let distance = match destination {
                        Some(to) => distances.between(distances.position_of(x.entity)?, to)?,
                        None => 0,
                    };
                    Some((distance, index))
                })
                .collect();
            // The closest one has to be at the end
            choices.sort_unstable_by(|a, b| b.cmp(a));
            choices.into_iter().map(|x| x.1).collect()
        });

        let is_available = |x: &usize| {
            let previous_fleet = candidates[*x].fleet;
            let is_spare =
                previous_fleet.is_none_or(|x| spare_ships.get(&(x, template)) > Some(&0));
            !taken.contains(x) && is_spare
        };
        let choice = std::iter::from_fn(|| choices.pop()).find(is_available);
        let Some(index) = choice else {
            unavailable.insert((fleet, template));
            continue;
        };
        taken.insert(index);
        requests.fulfill(fleet, template);

        let ship = &candidates[index];
        if let Some(spare) = (ship.fleet).and_then(|x| spare_ships.get_mut(&(x, template))) {
            *spare -= 1;
        }
        if let Ok((_, _, _, _, mut queue, _)) = ships.get_mut(ship.entity) {
            let ship = ship.entity.into();
            cancel_all_tasks(&mut commands, ship, &mut queue, &mut cancelled_writers);
        }
        let behavior = BehaviorBuilder::Fleet {
            fleet,
            is_with_fleet: false,
            is_replacement: true,
        };
        behavior.build_and_replace_component(commands.entity(ship.entity), next_tick);
    }
}
