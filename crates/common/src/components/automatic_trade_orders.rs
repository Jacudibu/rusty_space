use bevy::prelude::Component;

/// Marker for stations whose trade orders are derived from the modules they consist of.
/// They are re-evaluated for every [StationModulesChangedEvent](crate::events::StationModulesChangedEvent).
#[derive(Component)]
pub struct AutomaticTradeOrders;
