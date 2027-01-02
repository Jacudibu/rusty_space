//! Messages about what somebody wants to happen. The names of all of them end with `Command`, no matter in which crate they are.

mod change_generator_upgrades_command;
mod change_modules_command;
mod change_ship_orders_command;
mod change_station_icon_command;
mod destroy_ship_command;
mod destroy_station_command;
mod insert_task_into_queue_command;
mod jettison_cargo_command;
mod launch_invasion_command;
mod open_gate_command;
mod remove_empty_station_command;
mod rename_station_command;
mod send_signal_command;
mod supply_fleets_command;
mod supply_gate_command;
mod supply_generator_command;
mod supply_workforce_command;
mod tear_down_module_command;

pub use change_generator_upgrades_command::{
    ChangeGeneratorUpgradesCommand, GeneratorUpgradeChange,
};
pub use change_modules_command::ChangeModulesCommand;
pub use change_ship_orders_command::{ChangeShipOrdersCommand, ShipOrderChange};
pub use change_station_icon_command::ChangeStationIconCommand;
pub use destroy_ship_command::DestroyShipCommand;
pub use destroy_station_command::DestroyStationCommand;
pub use insert_task_into_queue_command::{InsertTaskIntoQueueCommand, TaskInsertionMode};
pub use jettison_cargo_command::JettisonCargoCommand;
pub use launch_invasion_command::LaunchInvasionCommand;
pub use open_gate_command::OpenGateCommand;
pub use remove_empty_station_command::RemoveEmptyStationCommand;
pub use rename_station_command::RenameStationCommand;
pub use send_signal_command::SendSignalCommand;
pub use supply_fleets_command::SupplyFleetsCommand;
pub use supply_gate_command::SupplyGateCommand;
pub use supply_generator_command::SupplyGeneratorCommand;
pub use supply_workforce_command::SupplyWorkforceCommand;
pub use tear_down_module_command::TearDownModuleCommand;
