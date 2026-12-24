use crate::task_creation::TaskCreationParams;
use crate::task_lifecycle::TaskLifecycle;
use crate::task_plan::TaskPlan;
use bevy::prelude::{Query, Vec2};
use common::components::task_kind::TaskKind;
use common::constants::BevyResult;
use common::impl_all_task_kinds;
use common::simulation_transform::SimulationTransform;
use common::types::ship_tasks::*;

/// Useful extension methods to operate non-generically on [TaskKind]
pub trait TaskKindExt {
    fn can_task_be_cancelled_while_active(&self) -> bool;
    /// See [TaskLifecycle::target_position]
    fn task_target_position(&self, all_transforms: &Query<&SimulationTransform>) -> Option<Vec2>;
}

/// [TaskKindExt] methods which aren't getting exported
pub(crate) trait TaskKindExtInternal {
    /// See [TaskLifecycle::create_tasks]
    fn create_tasks(&self, plan: &mut TaskPlan, params: &mut TaskCreationParams) -> BevyResult;
    /// See [TaskLifecycle::create_tasks_to_resume]
    fn create_tasks_to_resume(&self) -> Vec<TaskKind>;
}

/// Implements [TaskKindExt] and [TaskKindExtInternal] for all possible [TaskKind] values.
macro_rules! impl_traits {
    ($(($variant:ident, $snake_case_variant:ident)), *) => {
        impl TaskKindExt for TaskKind {
            fn can_task_be_cancelled_while_active(&self) -> bool {
                match self {
                    $(TaskKind::$variant { .. } => $variant::CAN_BE_CANCELLED_WHILE_ACTIVE),*
                }
            }

            fn task_target_position(&self, all_transforms: &Query<&SimulationTransform>) -> Option<Vec2> {
                match self {
                    $(TaskKind::$variant { data } => data.target_position(all_transforms)),*
                }
            }
        }

        impl TaskKindExtInternal for TaskKind {
            fn create_tasks(&self, plan: &mut TaskPlan, params: &mut TaskCreationParams) -> BevyResult {
                match self {
                    $(TaskKind::$variant { data } => {
                        TaskLifecycle::create_tasks(data.clone(), plan, params)
                    }),*
                }
            }

            fn create_tasks_to_resume(&self) -> Vec<TaskKind> {
                match self {
                    $(TaskKind::$variant { data } => {
                        TaskLifecycle::create_tasks_to_resume(data.clone())
                    }),*
                }
            }
        }
    };
}

impl_all_task_kinds!(impl_traits);
