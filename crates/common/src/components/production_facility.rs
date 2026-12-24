use crate::simulation_time::SimulationTimestamp;
use bevy::prelude::Component;
use game_data::{ProductionModuleData, ProductionModuleId, RecipeId};
use std::collections::BTreeMap;

/// Component used for item production/processing facilities.
#[derive(Component)]
pub struct ProductionFacility {
    /// The modules which have been built inside this component, each managing their own production queues.
    /// Sorted, as they compete for materials and storage space.
    pub modules: BTreeMap<ProductionModuleId, ProductionModule>,
}

/// Represents all production modules with a specific [ProductionModuleId] inside a [ProductionFacility].
pub struct ProductionModule {
    /// The amount of modules available
    pub amount: u32,

    /// A list of recipes which have been queued up
    /// [ProductionQueueElement] which are set to repeat will be immediately queued up again once they get popped.
    pub queued_recipes: Vec<ProductionQueueElement>,

    /// The recipes which are currently being processed, in the order in which they were started.
    /// This includes finished runs which are still waiting for some storage space, there can't be more of them than there are modules.
    pub running_recipes: Vec<RunningProductionQueueElement>,
}

impl ProductionModule {
    /// Creates a single module that's going to keep on producing all the recipes it supports.
    pub fn new(definition: &ProductionModuleData) -> Self {
        Self {
            amount: 1,
            queued_recipes: definition
                .available_recipes
                .iter()
                .map(|recipe| ProductionQueueElement {
                    recipe: *recipe,
                    is_repeating: true,
                })
                .collect(),
            running_recipes: Default::default(),
        }
    }
}

/// Represents a single element inside a production queue.
pub struct ProductionQueueElement {
    /// The [RecipeId] of the queued production run.
    pub recipe: RecipeId,

    /// Whether this queue element should be added back into its queue once it has been started.
    pub is_repeating: bool,
}

/// Represents a single running production... run.
pub struct RunningProductionQueueElement {
    /// The [RecipeId] of the queued production run.
    pub recipe: RecipeId,

    /// A [SimulationTimestamp] for when this run is finished.
    pub finished_at: SimulationTimestamp,
}
