use crate::task_creation::TaskCreator;
use crate::task_lifecycle::warn_about_error;
use bevy::prelude::{Entity, Query, With, Without};
use common::commands::{InsertTaskIntoQueueCommand, TaskInsertionMode};
use common::components::task_queue::TaskQueue;
use common::components::{DockingBay, Gate, IsDocked, Ship};
use common::constants;
use common::types::persistent_entity_id::ComponentWithPersistentId;
use common::types::ship_tasks::MoveToEntity;

/// Nobody is able to find ships that are docked at an open gate, so everyone without anything else to do has to leave.
/// The others are about to do that anyway.
pub fn leave_opened_gates(
    ships: Query<(Entity, &Ship, &IsDocked)>,
    opened_gates: Query<(), (With<Gate>, Without<DockingBay>)>,
    mut task_creator: TaskCreator,
) {
    let mut docked_ships: Vec<_> = ships
        .iter()
        .filter(|(_, _, docked)| opened_gates.contains(docked.at.into()))
        .collect();
    docked_ships.sort_unstable_by_key(|(_, ship, _)| ship.id());

    let is_idle = |queue: &TaskQueue| queue.iter().next().is_none();
    for (entity, _, docked) in docked_ships {
        if !task_creator.task_queue(entity).is_some_and(is_idle) {
            continue;
        }

        let command = InsertTaskIntoQueueCommand {
            entity,
            task: MoveToEntity {
                target: docked.at,
                stop_at_target: true,
                desired_distance_to_target: constants::DOCKING_DISTANCE_TO_STATION,
            }
            .into(),
            insertion_mode: TaskInsertionMode::Append,
        };
        if let Err(error) = task_creator.execute(&command) {
            warn_about_error("creating", "MoveToEntity", entity, error);
        }
    }
}
