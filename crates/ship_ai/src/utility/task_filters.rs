use bevy::ecs::query::QueryFilter;
use bevy::prelude::{Or, With, Without};
use common::components::ship_task::ShipTask;
use common::types::ship_tasks::*;
use common::{components, impl_all_task_kinds};

macro_rules! impl_task_events {
    ($(($variant:ident, $snake_case_variant:ident)),*) => {
        /// Filters out all ships which have a [ShipTask]<TaskData> component.
        #[derive(QueryFilter)]
        pub struct ShipIsIdleFilter {
            tuple: (
                With<components::Ship>,
                ($(
                    Without<ShipTask<$variant>>,
                )*),
            ),
        }

        /// The opposite of [ShipIsIdleFilter]. Both can be used within the same system, even if one of the queries is mutable.
        #[derive(QueryFilter)]
        pub struct ShipIsBusyFilter {
            tuple: (
                With<components::Ship>,
                Or<($(
                    With<ShipTask<$variant>>,
                )*)>,
            ),
        }
    }
}

impl_all_task_kinds!(impl_task_events);
