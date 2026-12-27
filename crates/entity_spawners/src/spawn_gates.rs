use crate::orbit::create_orbit;
use bevy::prelude::{Bundle, Commands, Name, Vec2};
use common::components::{
    ClosedGate, DockingBay, Gate, GateConnection, GateExit, InSector, MovingGateConnection,
    SelectableEntity, SimulationScale, UnexploredGate,
};
use common::constants;
use common::simulation_time::SimulationTime;
use common::types::celestial_mass::CelestialMass;
use common::types::entity_id_map::GateIdMap;
use common::types::entity_wrappers::{GateEntity, SectorEntity};
use common::types::sector_position::SectorPosition;
use economy::{BuyOrderData, BuyOrders, Inventory, PriceSetting, TradeOrder};
use game_data::ItemManifest;
use hexx::Hex;
use persistence::data::{ClosedGateSaveData, GateSaveData};

/// Creates a gate without anything on the other side, so it needs to be [connected](connect_gates) afterwards.
///
/// Whatever has already been delivered to a closed gate needs to be added to its [Inventory] as well.
#[allow(clippy::too_many_arguments)]
pub fn spawn_gate(
    commands: &mut Commands,
    gate_id_map: &mut GateIdMap,
    items: &ItemManifest,
    data: &GateSaveData,
    leads_to: Hex,
    sector: SectorEntity,
    center_mass: Option<&CelestialMass>,
    simulation_time: &SimulationTime,
) -> GateEntity {
    let from = data.position.sector;
    let local_position = data.position.local_position;
    let mut entity_commands = commands.spawn((
        Name::new(format!(
            "Gate [{},{}] -> [{},{}]",
            from.x, from.y, leads_to.x, leads_to.y
        )),
        Gate::new(data.id),
        InSector::<Gate>::new(sector),
        SelectableEntity::Gate,
        SectorPosition::new(sector, local_position),
        SimulationScale::default(),
    ));

    if let Some(center_mass) = center_mass {
        let orbit = create_orbit(data.orbit, local_position, center_mass, simulation_time);
        entity_commands.insert(orbit);
    }
    if let Some(closed) = &data.closed {
        entity_commands.insert(create_closed_gate(closed, items));
    }

    let gate = GateEntity::from(entity_commands.id());
    gate_id_map.insert(data.id, gate);
    gate
}

/// A gate that has just been spawned, or one that has only been [unexplored](UnexploredGate) until now.
pub struct UnconnectedGate {
    pub entity: GateEntity,
    pub local_position: Vec2,
    /// The global position of its sector.
    pub sector_center: Vec2,
    pub is_orbiting: bool,
}

impl UnconnectedGate {
    /// Creates the way from this gate to the other one.
    fn create_exit(&self, exit: &UnconnectedGate) -> GateExit {
        let start = self.local_position + self.sector_center - exit.sector_center;
        let curve = GateConnection::calculate_curve(start, exit.local_position);
        GateExit::new(exit.entity, curve)
    }
}

/// From now on, ships that enter one of these gates leave through the other one. They still need to be open for that.
pub fn connect_gates(commands: &mut Commands, from: &UnconnectedGate, to: &UnconnectedGate) {
    for (gate, exit) in [(from, to), (to, from)] {
        commands
            .entity(gate.entity.into())
            .remove::<UnexploredGate>()
            .insert(gate.create_exit(exit));
    }

    let mut connection = commands.spawn(GateConnection {
        from: from.entity,
        to: to.entity,
    });
    if from.is_orbiting || to.is_orbiting {
        connection.insert(MovingGateConnection);
    }
}

/// Works like a construction site: It pays a good price, and only has enough space for what's required.
fn create_closed_gate(data: &ClosedGateSaveData, items: &ItemManifest) -> impl Bundle {
    let required_goods = data.required_goods.iter();
    let capacity = (required_goods.clone()).map(|(x, amount)| items[x].size * amount);
    let inventory = Inventory::new(capacity.sum());

    let mut buy_orders = BuyOrders::default();
    for (item, amount) in required_goods.clone() {
        let price = PriceSetting::UntilComplete(items[item].price.max);
        let order = BuyOrderData::new(*amount, price);
        buy_orders.orders.insert(*item, order);
    }
    buy_orders.update(&inventory, items);

    (
        ClosedGate {
            required_goods: required_goods.copied().collect(),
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
