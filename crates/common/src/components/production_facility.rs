use crate::simulation_time::SimulationTimestamp;
use bevy::platform::collections::HashMap;
use bevy::prelude::Component;
use game_data::{ProductionModuleData, ProductionModuleId, RecipeId};
use std::cmp::Ordering;
use std::collections::BinaryHeap;

/// Component used for item production/processing facilities.
#[derive(Component)]
pub struct ProductionFacility {
    /// The modules which have been built inside this component, each managing their own production queues.
    pub modules: HashMap<ProductionModuleId, ProductionModule>,
}

/// Represents all production modules with a specific [ProductionModuleId] inside a [ProductionFacility].
pub struct ProductionModule {
    /// The amount of modules available
    pub amount: u32,

    /// A list of recipes which have been queued up
    /// [ProductionQueueElement] which are set to repeat will be immediately queued up again once they get popped.
    pub queued_recipes: Vec<ProductionQueueElement>,

    /// A priority queue containing the recipes which are currently being processed.
    pub running_recipes: BinaryHeap<RunningProductionQueueElement>,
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
#[derive(Eq, PartialEq)]
pub struct RunningProductionQueueElement {
    /// The [RecipeId] of the queued production run.
    pub recipe: RecipeId,

    /// A [SimulationTimestamp] for when this run is finished.
    pub finished_at: SimulationTimestamp,
}

impl PartialOrd<Self> for RunningProductionQueueElement {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for RunningProductionQueueElement {
    fn cmp(&self, other: &Self) -> Ordering {
        // Inverted ordering so heap.max is our min element
        other.finished_at.cmp(&self.finished_at)
    }
}
