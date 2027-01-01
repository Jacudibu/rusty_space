//! Messages about what has already happened. The names of all of them end with `Event`, no matter in which crate they are.

mod asteroid_was_fully_mined_event;
mod cargo_was_dropped_event;
mod gate_was_opened_event;
mod generator_was_supplied_event;
mod inventory_for_production_changed_event;
mod ship_became_a_wreck_event;
mod ship_is_in_trouble_event;
mod ship_was_built_event;
mod shot_was_fired_event;
mod station_modules_changed_event;
mod station_was_placed_event;
pub mod task_events;
mod wreck_was_delivered_event;

pub use asteroid_was_fully_mined_event::AsteroidWasFullyMinedEvent;
pub use cargo_was_dropped_event::CargoWasDroppedEvent;
pub use gate_was_opened_event::GateWasOpenedEvent;
pub use generator_was_supplied_event::GeneratorWasSuppliedEvent;
pub use inventory_for_production_changed_event::InventoryForProductionChangedEvent;
pub use ship_became_a_wreck_event::ShipBecameAWreckEvent;
pub use ship_is_in_trouble_event::{ShipIsInTroubleEvent, Trouble};
pub use ship_was_built_event::ShipWasBuiltEvent;
pub use shot_was_fired_event::ShotWasFiredEvent;
pub use station_modules_changed_event::StationModulesChangedEvent;
pub use station_was_placed_event::StationWasPlacedEvent;
pub use wreck_was_delivered_event::WreckWasDeliveredEvent;
