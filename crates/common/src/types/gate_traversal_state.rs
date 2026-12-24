use bevy::math::Vec2;

/// Gate Traversal is split up into different states
/// Ranging from "Getting sucked into it" to "traversing along the connection at full speed"
#[derive(Clone, Debug, Default)]
pub enum GateTraversalState {
    /// The task hasn't been started yet.
    #[default]
    JustCreated,

    /// The ship is still speeding up.
    BlendingIntoMotion {
        /// Where the ship has entered the gate, relative to the sector it's going to.
        origin: Vec2,
    },

    /// The ship is zooming along the line at full speed.
    TraversingLine,
}
