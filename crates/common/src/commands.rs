//! Messages about what somebody wants to happen. The names of all of them end with `Command`, no matter in which crate they are.

mod change_build_order_command;
mod change_ship_orders_command;
mod destroy_ship_command;
mod insert_task_into_queue_command;
mod open_gate_command;
mod send_signal_command;
mod supply_gate_command;
mod supply_generator_command;
mod supply_workforce_command;
mod tear_down_module_command;

pub use change_build_order_command::{BuildOrderChange, ChangeBuildOrderCommand};
pub use change_ship_orders_command::{ChangeShipOrdersCommand, ShipOrderChange};
pub use destroy_ship_command::DestroyShipCommand;
pub use insert_task_into_queue_command::{InsertTaskIntoQueueCommand, TaskInsertionMode};
pub use open_gate_command::OpenGateCommand;
pub use send_signal_command::SendSignalCommand;
pub use supply_gate_command::SupplyGateCommand;
pub use supply_generator_command::SupplyGeneratorCommand;
pub use supply_workforce_command::SupplyWorkforceCommand;
pub use tear_down_module_command::TearDownModuleCommand;
