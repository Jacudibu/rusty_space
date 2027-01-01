use bevy::prelude::{Bundle, Commands, Name};
use common::components::ship_velocity::ShipVelocity;
use common::components::task_queue::TaskQueue;
use common::components::{
    AsteroidMiner, Engine, GasHarvester, Guns, Health, InSector, Owner, Rotation, SelectableEntity,
    Ship, SimulationScale, TractorBeam,
};
use common::session_data::ShipConfiguration;
use common::simulation_time::SimulationTimestamp;
use common::types::behavior_builder::BehaviorBuilder;
use common::types::entity_id_map::ShipIdMap;
use common::types::entity_wrappers::ShipEntity;
use common::types::persistent_entity_id::{PersistentFactionId, PersistentShipId};
use common::types::sector_position::SectorPosition;
use economy::Inventory;
use game_data::AMMUNITION_ITEM_ID;

/// Bundles up all components which are strictly required for spawning a ship.
/// Due to the nature of bundles, this does not include optional components such as [GasHarvester].
#[derive(Bundle)]
struct ShipSpawnDataBundle {
    name: Name,
    owner: Owner,
    ship: Ship,
    in_sector: InSector<Ship>,
    engine: Engine,
    inventory: Inventory,
    selectable_entity: SelectableEntity,
    task_queue: TaskQueue,
    velocity: ShipVelocity,
    position: SectorPosition,
    rotation: Rotation,
    simulation_scale: SimulationScale,
    health: Health,
}

/// An empty one, with enough space for whatever this ship is supposed to carry.
pub fn create_inventory(ship_configuration: &ShipConfiguration) -> Inventory {
    Inventory::new(ship_configuration.computed_stats.cargo_space)
        .with_own_supplies(AMMUNITION_ITEM_ID, ship_configuration.design.ammunition)
}

#[allow(clippy::too_many_arguments)]
pub fn spawn_ship(
    commands: &mut Commands,
    id: PersistentShipId,
    name: String,
    position: SectorPosition,
    rotation: f32,
    velocity: ShipVelocity,
    behavior: BehaviorBuilder,
    next_idle_update: SimulationTimestamp,
    ship_id_map: &mut ShipIdMap,
    ship_configuration: &ShipConfiguration,
    inventory: Inventory,
    faction: PersistentFactionId,
) -> ShipEntity {
    let mut entity_commands = commands.spawn(ShipSpawnDataBundle {
        name: Name::new(name),
        ship: Ship::new(id, ship_configuration.id),
        in_sector: InSector::new(position.sector),
        engine: Engine::from(&ship_configuration.computed_stats.engine),
        task_queue: TaskQueue::default(),
        inventory,
        selectable_entity: SelectableEntity::Ship(ship_configuration.id),
        velocity,
        position,
        rotation: Rotation::from_radians(rotation),
        simulation_scale: SimulationScale::default(),
        health: Health::new(&ship_configuration.computed_stats),
        owner: Owner {
            faction_id: faction,
        },
    });

    if let Some(asteroid_mining_amount) = ship_configuration.computed_stats.asteroid_mining_amount {
        entity_commands.insert(AsteroidMiner {
            amount_per_second: asteroid_mining_amount,
        });
    }

    if let Some(gas_harvesting_amount) = ship_configuration.computed_stats.gas_harvesting_amount {
        entity_commands.insert(GasHarvester {
            amount_per_second: gas_harvesting_amount,
        });
    }

    if ship_configuration.computed_stats.can_tug_wrecks {
        entity_commands.insert(TractorBeam);
    }

    if let Some(guns) = Guns::new(&ship_configuration.computed_stats.guns) {
        entity_commands.insert(guns);
    }

    let entity = entity_commands.id();

    ship_id_map.insert(id, ShipEntity::from(entity));
    behavior.build_and_add_component(commands.entity(entity), next_idle_update);
    ShipEntity::from(entity)
}
