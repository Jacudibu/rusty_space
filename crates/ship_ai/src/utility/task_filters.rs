use bevy::ecs::query::QueryFilter;
use bevy::prelude::{Or, With, Without};
use common::components::ship_task::ShipTask;
use common::types::ship_tasks::*;
use common::{components, impl_all_task_kinds};

macro_rules! impl_task_events {
    // Bevy only supports up to 15 filters in a row, so the first five are grouped together.
    (
        ($first:ident, $snake_case_first:ident),
        ($second:ident, $snake_case_second:ident),
        ($third:ident, $snake_case_third:ident),
        ($fourth:ident, $snake_case_fourth:ident),
        ($fifth:ident, $snake_case_fifth:ident),
        $(($variant:ident, $snake_case_variant:ident)),*
    ) => {
        /// Filters out all ships which have a [ShipTask]<TaskData> component.
        #[derive(QueryFilter)]
        pub struct ShipIsIdleFilter {
            tuple: (
                With<components::Ship>,
                (
                    Without<ShipTask<$first>>,
                    Without<ShipTask<$second>>,
                    Without<ShipTask<$third>>,
                    Without<ShipTask<$fourth>>,
                    Without<ShipTask<$fifth>>,
                ),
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
                Or<(
                    Or<(
                        With<ShipTask<$first>>,
                        With<ShipTask<$second>>,
                        With<ShipTask<$third>>,
                        With<ShipTask<$fourth>>,
                        With<ShipTask<$fifth>>,
                    )>,
                    $(With<ShipTask<$variant>>,)*
                )>,
            ),
        }
    }
}

impl_all_task_kinds!(impl_task_events);
