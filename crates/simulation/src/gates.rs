//! Gates are closed until somebody has delivered enough goods, and decides to open them.

use crate::generators::GeneratorSystems;
use bevy::app::{App, Plugin};
use bevy::ecs::entity::EntityHashSet;
use bevy::prelude::{
    Commands, Entity, FixedUpdate, IntoScheduleConfigs, MessageReader, MessageWriter, Query, With,
};
use common::commands::{OpenGateCommand, SupplyGateCommand};
use common::components::{ClosedGate, DockingBay, Gate};
use common::events::GateWasOpenedEvent;
use common::system_sets::SimulationSystems;
use economy::{BuyOrders, Inventory};

pub struct GatePlugin;
impl Plugin for GatePlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<SupplyGateCommand>()
            .add_message::<OpenGateCommand>()
            .add_message::<GateWasOpenedEvent>()
            .add_systems(
                FixedUpdate,
                (change_suppliers, open_gates)
                    .chain()
                    .before(GeneratorSystems)
                    .in_set(SimulationSystems::Production),
            );
    }
}

fn change_suppliers(
    mut messages: MessageReader<SupplyGateCommand>,
    mut closed_gates: Query<&mut ClosedGate>,
) {
    for message in messages.read() {
        let Ok(mut gate) = closed_gates.get_mut(message.gate.into()) else {
            continue;
        };
        if message.is_enabled {
            gate.suppliers.insert(message.faction);
        } else {
            gate.suppliers.remove(&message.faction);
        }
    }
}

/// There's nothing left to dock at afterwards. Ships notice that on their own, no matter which side they are on.
fn open_gates(
    mut commands: Commands,
    mut messages: MessageReader<OpenGateCommand>,
    closed_gates: Query<&Gate, With<ClosedGate>>,
    mut events: MessageWriter<GateWasOpenedEvent>,
) {
    let mut already_opened = EntityHashSet::default();
    for message in messages.read() {
        let entity = Entity::from(message.gate);
        let Ok(gate) = closed_gates.get(entity) else {
            continue;
        };
        if already_opened.contains(&entity) {
            continue;
        }

        for entity in [entity, gate.exit().into()] {
            already_opened.insert(entity);
            commands
                .entity(entity)
                .remove::<(ClosedGate, Inventory, BuyOrders, DockingBay)>();
        }
        events.write(GateWasOpenedEvent {
            gate: message.gate,
            faction: message.faction,
        });
    }
}
