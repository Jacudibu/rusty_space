//! Gates are closed until somebody has delivered enough goods, and decides to open them.

use crate::generators::GeneratorSystems;
use crate::map_growth::create_sectors_behind_opened_gates;
use bevy::app::{App, Plugin};
use bevy::ecs::entity::EntityHashSet;
use bevy::prelude::{
    Commands, Entity, FixedUpdate, IntoScheduleConfigs, MessageReader, MessageWriter, Query, Vec2,
    With, on_message,
};
use common::commands::{OpenGateCommand, SupplyGateCommand};
use common::components::{ClosedGate, GateExit};
use common::constants;
use common::events::{CargoWasDroppedEvent, GateWasOpenedEvent};
use common::system_sets::SimulationSystems;
use common::types::sector_position::SectorPosition;
use economy::{BuyOrders, Inventory};

pub struct GatePlugin;
impl Plugin for GatePlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<SupplyGateCommand>()
            .add_message::<OpenGateCommand>()
            .add_message::<GateWasOpenedEvent>()
            .add_message::<CargoWasDroppedEvent>()
            .add_systems(
                FixedUpdate,
                (
                    change_suppliers,
                    open_gates,
                    create_sectors_behind_opened_gates.run_if(on_message::<GateWasOpenedEvent>),
                )
                    .chain()
                    .before(GeneratorSystems)
                    .in_set(SimulationSystems::Production),
            );
    }
}

pub(crate) fn change_suppliers(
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

/// Only one of both sides needs its goods for that. Whatever is already inside the other one ends up in space.
///
/// There's nothing left to deliver afterwards. Ships notice that on their own, no matter which side they are on.
fn open_gates(
    mut commands: Commands,
    mut messages: MessageReader<OpenGateCommand>,
    closed_gates: Query<Option<&GateExit>, With<ClosedGate>>,
    contents: Query<(&Inventory, &SectorPosition), With<ClosedGate>>,
    mut events: MessageWriter<GateWasOpenedEvent>,
    mut drop_writer: MessageWriter<CargoWasDroppedEvent>,
) {
    let mut already_opened = EntityHashSet::default();
    for message in messages.read() {
        let entity = Entity::from(message.gate);
        let Ok(exit) = closed_gates.get(entity) else {
            continue;
        };
        if already_opened.contains(&entity) {
            continue;
        }

        let other_side = exit.map(|x| x.gate().into());
        if let Some((inventory, position)) = other_side.and_then(|x| contents.get(x).ok()) {
            let items = inventory.inventory().iter();
            let items = items.map(|(item, x)| (*item, x.current));
            let items: Vec<_> = items.filter(|(_, amount)| *amount > 0).collect();
            if !items.is_empty() {
                let position = position_next_to_gate(position);
                drop_writer.write(CargoWasDroppedEvent { position, items });
            }
        }

        for entity in [Some(entity), other_side].into_iter().flatten() {
            already_opened.insert(entity);
            commands
                .entity(entity)
                .remove::<(ClosedGate, Inventory, BuyOrders)>();
        }
        events.write(GateWasOpenedEvent {
            gate: message.gate,
            faction: message.faction,
        });
    }
}

/// Nobody would see anything below the gate. The center of the sector is always the safe direction, no matter how close
/// the gate is to the border.
fn position_next_to_gate(gate: &SectorPosition) -> SectorPosition {
    let to_center = -gate.local_position.normalize_or(Vec2::Y);
    let offset = to_center * constants::DISTANCE_TO_LEFTOVERS_OF_GATE;
    SectorPosition::new(gate.sector, gate.local_position + offset)
}
