use bevy::prelude::Entity;
use common::components::task_kind::TaskKind;
use common::types::entity_id_map::AllEntityIdMaps;
use common::types::entity_wrappers::{SectorEntity, TypedEntity};
use common::types::gate_traversal_state::GateTraversalState;
use common::types::map_layout::MapLayout;
use common::types::persistent_entity_id::PersistentEntityId;
use common::types::sector_position::SectorPosition;
use common::types::ship_tasks::*;
use economy::ExchangeWareData;
use hexx::Hex;
use persistence::data::{
    ExchangeWareSaveData, GateTraversalSaveData, RequestAccessGoalSaveData, TaskSaveData,
};

/// Turns the task back into something that can be executed by a ship.
///
/// Targets which don't exist (anymore) are replaced by something no query is able to find, just like all the other entities
/// which have been destroyed whilst someone was still referencing them.
pub fn create_task(task: TaskSaveData, ids: &AllEntityIdMaps, map_layout: &MapLayout) -> TaskKind {
    match task {
        TaskSaveData::AwaitingSignal { from, goal } => AwaitingSignal {
            from: find_target(ids, from),
            goal: create_goal(goal),
        }
        .into(),
        TaskSaveData::Construct { target } => Construct {
            target: unwrap_or_destroyed(target.and_then(|x| ids.construction_sites.get_entity(&x)))
                .into(),
        }
        .into(),
        TaskSaveData::DockAtEntity { target } => DockAtEntity {
            target: find_target(ids, target),
        }
        .into(),
        TaskSaveData::ExchangeWares {
            target,
            data,
            finishes_at,
        } => ExchangeWares {
            finishes_at,
            target: find_target(ids, target),
            exchange_data: match data {
                ExchangeWareSaveData::Buy(item, amount) => ExchangeWareData::Buy(item, amount),
                ExchangeWareSaveData::Sell(item, amount) => ExchangeWareData::Sell(item, amount),
            },
        }
        .into(),
        TaskSaveData::HarvestGas {
            target,
            gas,
            next_update,
        } => HarvestGas {
            target: unwrap_or_destroyed(target.and_then(|x| ids.celestials.get_entity(&x))).into(),
            gas,
            next_update,
        }
        .into(),
        TaskSaveData::MineAsteroid {
            target,
            next_update,
        } => MineAsteroid {
            target: unwrap_or_destroyed(target.and_then(|x| ids.asteroids.get_entity(&x))).into(),
            next_update,
        }
        .into(),
        TaskSaveData::MoveToEntity {
            target,
            stop_at_target,
            desired_distance_to_target,
        } => MoveToEntity {
            target: find_target(ids, target),
            stop_at_target,
            desired_distance_to_target,
        }
        .into(),
        TaskSaveData::MoveToPosition { position } => {
            let sector_center = map_layout.hex_layout.hex_to_world_pos(position.sector);
            MoveToPosition {
                sector_position: SectorPosition {
                    sector: find_sector(ids, &position.sector),
                    local_position: position.local_position,
                },
                global_position: sector_center + position.local_position,
            }
            .into()
        }
        TaskSaveData::MoveToSector { sector } => MoveToSector {
            sector: find_sector(ids, &sector),
        }
        .into(),
        TaskSaveData::RequestAccess { target, goal } => RequestAccess {
            target: find_target(ids, target),
            goal: create_goal(goal),
        }
        .into(),
        TaskSaveData::Undock {
            from,
            start_position,
        } => Undock {
            from: find_target(ids, from),
            start_position,
        }
        .into(),
        TaskSaveData::UseGate {
            enter_gate,
            exit_sector,
            progress,
            traversal_state,
        } => UseGate {
            progress,
            traversal_state: match traversal_state {
                GateTraversalSaveData::JustCreated => GateTraversalState::JustCreated,
                GateTraversalSaveData::BlendingIntoMotion { origin } => {
                    GateTraversalState::BlendingIntoMotion { origin }
                }
                GateTraversalSaveData::TraversingLine => GateTraversalState::TraversingLine,
            },
            enter_gate: unwrap_or_destroyed(enter_gate.and_then(|x| ids.gates.get_entity(&x)))
                .into(),
            exit_sector: find_sector(ids, &exit_sector),
        }
        .into(),
    }
}

fn create_goal(goal: RequestAccessGoalSaveData) -> RequestAccessGoal {
    match goal {
        RequestAccessGoalSaveData::Docking => RequestAccessGoal::Docking,
        RequestAccessGoalSaveData::Undocking => RequestAccessGoal::Undocking,
        RequestAccessGoalSaveData::PlanetOrbit => RequestAccessGoal::PlanetOrbit,
    }
}

fn find_target(ids: &AllEntityIdMaps, id: Option<PersistentEntityId>) -> TypedEntity {
    id.and_then(|x| ids.get_entity(&x))
        .unwrap_or(TypedEntity::AnyWithInventory(Entity::PLACEHOLDER))
}

fn find_sector(ids: &AllEntityIdMaps, coordinate: &Hex) -> SectorEntity {
    unwrap_or_destroyed(ids.sectors.get_entity(coordinate)).into()
}

fn unwrap_or_destroyed(entity: Option<impl Into<Entity>>) -> Entity {
    entity.map_or(Entity::PLACEHOLDER, Into::into)
}
