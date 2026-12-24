use bevy::math::Vec2;
use bevy::prelude::{Bundle, Commands, Name, Query, Rot2};
use common::components::ship_velocity::ShipVelocity;
use common::components::task_queue::TaskQueue;
use common::components::{
    AsteroidMiner, Engine, GasHarvester, InSector, Owner, Sector, SelectableEntity, Ship,
};
use common::session_data::ShipConfiguration;
use common::simulation_time::SimulationTimestamp;
use common::simulation_transform::SimulationScale;
use common::simulation_transform::SimulationTransform;
use common::types::behavior_builder::BehaviorBuilder;
use common::types::entity_id_map::ShipIdMap;
use common::types::entity_wrappers::{SectorEntity, ShipEntity};
use common::types::persistent_entity_id::{PersistentFactionId, PersistentShipId};
use economy::Inventory;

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
    simulation_transform: SimulationTransform,
    simulation_scale: SimulationScale,
}

#[allow(clippy::too_many_arguments)]
pub fn spawn_ship(
    commands: &mut Commands,
    id: PersistentShipId,
    name: String,
    sector_query: &Query<&Sector>,
    sector: SectorEntity,
    position: Vec2,
    rotation: f32,
    velocity: ShipVelocity,
    behavior: BehaviorBuilder,
    next_idle_update: SimulationTimestamp,
    ship_id_map: &mut ShipIdMap,
    ship_configuration: &ShipConfiguration,
    faction: PersistentFactionId,
) -> ShipEntity {
    let sector_center = sector_query.get(sector.into()).unwrap().world_pos;
    let simulation_transform =
        SimulationTransform::new(sector_center + position, Rot2::radians(rotation));

    let mut entity_commands = commands.spawn(ShipSpawnDataBundle {
        name: Name::new(name),
        ship: Ship::new(id, ship_configuration.id),
        in_sector: InSector::new(sector),
        engine: Engine::from(&ship_configuration.computed_stats.engine),
        task_queue: TaskQueue::default(),
        inventory: Inventory::new(ship_configuration.computed_stats.inventory_size),
        selectable_entity: SelectableEntity::Ship(ship_configuration.id),
        velocity,
        simulation_transform,
        simulation_scale: SimulationScale::default(),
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

    let entity = entity_commands.id();

    ship_id_map.insert(id, ShipEntity::from(entity));
    behavior.build_and_add_component(commands.entity(entity), next_idle_update);
    ShipEntity::from(entity)
}
