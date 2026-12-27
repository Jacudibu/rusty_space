use crate::orbit::create_orbit;
use bevy::prelude::{Bundle, Commands, Name, Query};
use common::components::{
    ClosedGate, DockingBay, Gate, GateConnection, InSector, MovingGateConnection, Sector,
    SectorWithCelestials, SelectableEntity, SimulationScale,
};
use common::constants;
use common::simulation_time::SimulationTime;
use common::types::entity_id_map::GateIdMap;
use common::types::entity_wrappers::GateEntity;
use common::types::sector_position::SectorPosition;
use economy::{BuyOrderData, BuyOrders, Inventory, PriceSetting, TradeOrder};
use game_data::{ItemId, ItemManifest};
use persistence::data::{ClosedGateSaveData, GatePairSaveData};
use std::collections::BTreeMap;

/// Whatever has already been delivered to a closed gate needs to be added to its [Inventory] afterwards.
#[allow(clippy::too_many_arguments)]
pub fn spawn_gate_pair(
    commands: &mut Commands,
    gate_id_map: &mut GateIdMap,
    sectors: &Query<(&Sector, Option<&SectorWithCelestials>)>,
    items: &ItemManifest,
    data: &GatePairSaveData,
    from_pos: SectorPosition,
    to_pos: SectorPosition,
    simulation_time: &SimulationTime,
) {
    let [(from_sector, from_celestial), (to_sector, to_celestial)] = sectors
        .get_many([from_pos.sector.into(), to_pos.sector.into()])
        .unwrap();

    let from_curve = GateConnection::calculate_curve(
        from_pos.local_position + from_sector.offset_from(to_sector),
        to_pos.local_position,
    );
    let to_curve = GateConnection::calculate_curve(
        to_pos.local_position + to_sector.offset_from(from_sector),
        from_pos.local_position,
    );

    // They need to know each other, so both of them have to exist first
    let from_gate = GateEntity::from(commands.spawn_empty().id());
    let to_gate = GateEntity::from(commands.spawn_empty().id());

    gate_id_map.insert(data.from_id, from_gate);
    commands.entity(from_gate.into()).insert(create_gate(
        Gate::new(data.from_id, to_gate, from_curve),
        from_pos,
        from_sector,
        to_sector,
    ));
    gate_id_map.insert(data.to_id, to_gate);
    commands.entity(to_gate.into()).insert(create_gate(
        Gate::new(data.to_id, from_gate, to_curve),
        to_pos,
        to_sector,
        from_sector,
    ));

    for (gate, position, orbit, celestial) in [
        (from_gate, from_pos, data.from_orbit, from_celestial),
        (to_gate, to_pos, data.to_orbit, to_celestial),
    ] {
        if let Some(celestial) = celestial {
            commands.entity(gate.into()).insert(create_orbit(
                orbit,
                position.local_position,
                &celestial.center_mass,
                simulation_time,
            ));
        }
    }

    if let Some(closed) = &data.closed {
        for (gate, data) in [(from_gate, &closed.from), (to_gate, &closed.to)] {
            let required_goods = closed.required_goods.iter().copied().collect();
            commands
                .entity(gate.into())
                .insert(create_closed_gate(required_goods, data, items));
        }
    }

    spawn_gate_connection(
        commands,
        from_gate,
        to_gate,
        from_celestial.is_some() || to_celestial.is_some(),
    );
}

fn spawn_gate_connection(
    commands: &mut Commands,
    from: GateEntity,
    to: GateEntity,
    has_orbital_mechanics: bool,
) {
    let mut entity_commands = commands.spawn(GateConnection { from, to });

    if has_orbital_mechanics {
        entity_commands.insert(MovingGateConnection);
    }
}

fn create_gate(gate: Gate, position: SectorPosition, from: &Sector, to: &Sector) -> impl Bundle {
    (
        Name::new(format!(
            "Gate [{},{}] -> [{},{}]",
            from.coordinate.x, from.coordinate.y, to.coordinate.x, to.coordinate.y
        )),
        gate,
        InSector::<Gate>::new(position.sector),
        SelectableEntity::Gate,
        position,
        SimulationScale::default(),
    )
}

/// Works like a construction site: It pays a good price, and only has enough space for what's required.
fn create_closed_gate(
    required_goods: BTreeMap<ItemId, u32>,
    data: &ClosedGateSaveData,
    items: &ItemManifest,
) -> impl Bundle {
    let capacity = required_goods
        .iter()
        .map(|(x, amount)| items[x].size * amount);
    let inventory = Inventory::new(capacity.sum());

    let mut buy_orders = BuyOrders::default();
    for (item, amount) in &required_goods {
        let price = PriceSetting::UntilComplete(items[item].price.max);
        let order = BuyOrderData::new(*amount, price);
        buy_orders.orders.insert(*item, order);
    }
    buy_orders.update(&inventory, items);

    (
        ClosedGate {
            required_goods,
            suppliers: data.suppliers.iter().copied().collect(),
        },
        inventory,
        buy_orders,
        DockingBay::new(
            constants::CLOSED_GATE_SHIP_CAPACITY,
            constants::SIMULTANEOUS_CLOSED_GATE_INTERACTIONS,
        ),
    )
}
