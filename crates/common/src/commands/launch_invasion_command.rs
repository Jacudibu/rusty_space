use bevy::prelude::{Entity, Message};

/// Every ship inside the sector of this [EvilGate](crate::components::EvilGate) that has the same owner leaves right away to
/// attack somebody, no matter which gate it came from.
#[derive(Message)]
pub struct LaunchInvasionCommand {
    pub gate: Entity,
}
