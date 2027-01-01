use crate::components::ship_task::ShipTask;
use crate::types::ship_tasks::{
    Attack, AwaitingSignal, Construct, DockAtEntity, DropCargo, ExchangeWares, Follow, HarvestGas,
    MineAsteroid, MoveToEntity, MoveToPosition, MoveToSector, RecycleWreck, Repair, RequestAccess,
    TransferItems, TugWreck, Undock, UseGate,
};
use bevy::prelude::{EntityCommands, EntityRef};
use economy::ExchangeWareData;

/// Enum to differentiate between the different ship tasks.
///
/// If you implement logic for this, consider using a macro with [impl_all_task_kinds] in case every case does the same thing.
#[derive(Clone)]
pub enum TaskKind {
    Attack {
        data: Attack,
    },
    /// Indicates that our ship is waiting for an external entity (e.g. a station or the player) to signal the ship to continue with its next task.
    AwaitingSignal {
        data: AwaitingSignal,
    },
    Construct {
        data: Construct,
    },
    /// The ship will tell the provided entity that it wants to access it.
    /// Depending on how busy the target is, it will either tell us to go straight ahead and proceed with the next task or enter the ship into a queue, causing this task to be replaced by [TaskKind::AwaitingSignal].
    RequestAccess {
        data: RequestAccess,
    },
    DockAtEntity {
        data: DockAtEntity,
    },
    Undock {
        data: Undock,
    },
    /// Only possible at stations, and only while the ship is docked there.
    ExchangeWares {
        data: ExchangeWares,
    },
    /// The same for everything that isn't a station. Being close to each other is enough.
    TransferItems {
        data: TransferItems,
    },
    /// Only possible at shipyards, and only while the ship is docked there.
    Repair {
        data: Repair,
    },
    DropCargo {
        data: DropCargo,
    },
    /// Only the last step of it, the wreck needs to be attached to the ship.
    RecycleWreck {
        data: RecycleWreck,
    },
    TugWreck {
        data: TugWreck,
    },
    /// Unlike all the others, this never ends on its own. Ships stop following as soon as there's something else to do.
    Follow {
        data: Follow,
    },
    MoveToEntity {
        data: MoveToEntity,
    },
    MoveToPosition {
        data: MoveToPosition,
    },
    MoveToSector {
        data: MoveToSector,
    },
    UseGate {
        data: UseGate,
    },
    MineAsteroid {
        data: MineAsteroid,
    },
    HarvestGas {
        data: HarvestGas,
    },
}

/// Pass another macro in here with ($(($variant:ident, $snake_case_variant:ident)),*) => {...}
/// and it will populate the arguments with values for every [TaskKind]
///
/// see <https://lukaswirth.dev/tlborm/decl-macros/patterns/callbacks.html> to clarify the magic behind this
#[macro_export]
macro_rules! impl_all_task_kinds {
    ($callback:ident) => {
        $callback! {
            (Attack, attack),
            (AwaitingSignal, awaiting_signal),
            (Construct, construct),
            (DockAtEntity, dock_at_entity),
            (DropCargo, drop_cargo),
            (ExchangeWares, exchange_wares),
            (Follow, follow),
            (HarvestGas, harvest_gas),
            (MineAsteroid, mine_asteroid),
            (MoveToEntity, move_to_entity),
            (MoveToPosition, move_to_position),
            (MoveToSector, move_to_sector),
            (RecycleWreck, recycle_wreck),
            (Repair, repair),
            (RequestAccess, request_access),
            (TransferItems, transfer_items),
            (TugWreck, tug_wreck),
            (Undock, undock),
            (UseGate, use_gate)
        }
    };
}

pub use impl_all_task_kinds;

impl TaskKind {
    /// What the ship is going to have more or less of once it's done with this. All of it has already been reserved.
    pub fn planned_exchange(&self) -> Option<ExchangeWareData> {
        match self {
            TaskKind::ExchangeWares { data } => Some(data.exchange_data),
            TaskKind::TransferItems { data } => Some(data.exchange_data),
            TaskKind::DropCargo { data } => Some(ExchangeWareData::Sell(data.item_id, data.amount)),
            _ => None,
        }
    }
}

macro_rules! impl_from_task_data {
    ($(($variant:ident, $snake_case_variant:ident)),*) => {
        $(
            impl From<$variant> for TaskKind {
                fn from(data: $variant) -> Self {
                    Self::$variant { data }
                }
            }
        )*
    };
}

impl_all_task_kinds!(impl_from_task_data);

macro_rules! impl_task_component_access {
    ($(($variant:ident, $snake_case_variant:ident)),*) => {
        impl TaskKind {
            /// The name of the task, only meant to be read by developers.
            pub fn name(&self) -> &'static str {
                match self {
                    $(TaskKind::$variant { .. } => stringify!($variant)),*
                }
            }

            /// Adds the matching [ShipTask] component.
            pub fn add_task_to_entity(&self, entity_commands: &mut EntityCommands) {
                match self {
                    $(TaskKind::$variant { data } => {
                        entity_commands.insert(ShipTask::<$variant>::new(data.clone()));
                    }),*
                }
            }

            /// Removes the matching [ShipTask] component.
            pub fn remove_task_from_entity(&self, entity_commands: &mut EntityCommands) {
                match self {
                    $(TaskKind::$variant { .. } => {
                        entity_commands.remove::<ShipTask<$variant>>();
                    }),*
                }
            }

            /// The task which is currently being executed by this entity, including all progress that has been made so far.
            pub fn from_active_task_of(entity: EntityRef) -> Option<Self> {
                $(
                    if let Some(task) = entity.get::<ShipTask<$variant>>() {
                        return Some(Self::$variant { data: (**task).clone() });
                    }
                )*
                None
            }
        }
    };
}

impl_all_task_kinds!(impl_task_component_access);
