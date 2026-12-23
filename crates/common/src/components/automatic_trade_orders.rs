use bevy::prelude::Component;

/// Marker for stations whose trade orders are derived from the modules they consist of.
/// They are re-evaluated for every [StationModulesChangedMessage](crate::events::StationModulesChangedMessage).
#[derive(Component)]
pub struct AutomaticTradeOrders;
