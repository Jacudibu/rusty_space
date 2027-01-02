//! The map keeps on growing: There's nothing behind a gate until somebody opens it for the first time.

use bevy::ecs::system::SystemParam;
use bevy::prelude::{
    Commands, Entity, Has, In, Name, Query, QueryState, Res, ResMut, Without, World,
};
use common::components::{
    ClosedGate, Gate, Generator, Owner, Sector, SectorWithCelestials, UnexploredGate,
};
use common::constants::BevyResult;
use common::energy_demand::EnergyDemand;
use common::simulation_time::SimulationTime;
use common::types::entity_id_map::{
    AsteroidIdMap, CelestialIdMap, GateIdMap, GeneratorIdMap, SectorIdMap,
};
use common::types::entity_wrappers::GateEntity;
use common::types::map_layout::MapLayout;
use common::types::persistent_entity_id::{ComponentWithPersistentId, NextPersistentIds};
use common::types::sector_position::SectorPosition;
use economy::{BuyOrders, Inventory};
use entity_spawners::spawn_gates::{UnconnectedGate, connect_gates, spawn_gate};
use entity_spawners::spawn_sector::spawn_sector;
use game_data::{AsteroidManifest, ItemManifest};
use hexx::Hex;
use map_generation::{CurrentMap, MapGenerator};
use persistence::data::GateSaveData;

type OpenedGates = QueryState<&'static UnexploredGate, Without<ClosedGate>>;

/// Creates everything behind the gates that have just been opened. That's usually an entire cluster of sectors.
pub fn create_sectors_behind_opened_gates(
    world: &mut World,
    opened_gates: &mut OpenedGates,
) -> BevyResult {
    let gates = opened_gates.iter(world);
    let mut sectors: Vec<_> = gates.map(|x| x.leads_to).collect();
    sectors.sort_unstable_by_key(|x| (x.x, x.y));
    // Somebody else might have opened another way to get there at the same time
    sectors.dedup();

    // One cluster after another, because there might be a gate between two of them
    for sector in sectors {
        let new_sectors = world.run_system_cached_with(find_new_sectors, sector)?;
        for sector in &new_sectors {
            world.run_system_cached_with(create_sector, *sector)?;
            world.run_system_cached_with(prepare_generator, *sector)?;
        }
        world.run_system_cached_with(create_gates, new_sectors)?;
    }
    Ok(())
}

/// Returns everything that has to be created to get to this sector. That might be nothing at all if there was another gate
/// to the same sectors.
fn find_new_sectors(
    In(coordinate): In<Hex>,
    map: CurrentMap,
    sector_id_map: Res<SectorIdMap>,
) -> Vec<Hex> {
    let mut sectors = map.generator().sectors_behind(coordinate);
    sectors.retain(|x| sector_id_map.get_entity(x).is_none());
    sectors
}

#[allow(clippy::too_many_arguments)]
fn create_sector(
    In(coordinate): In<Hex>,
    mut commands: Commands,
    map: CurrentMap,
    map_layout: Res<MapLayout>,
    asteroid_manifest: Res<AsteroidManifest>,
    simulation_time: Res<SimulationTime>,
    mut next_ids: ResMut<NextPersistentIds>,
    mut sector_id_map: ResMut<SectorIdMap>,
    mut generator_id_map: ResMut<GeneratorIdMap>,
    mut asteroid_id_map: ResMut<AsteroidIdMap>,
    mut celestial_id_map: ResMut<CelestialIdMap>,
) {
    let now = simulation_time.now().into();
    let data = map
        .generator()
        .create_sector(coordinate, now, &mut next_ids);
    let sector = spawn_sector(
        &mut commands,
        &map_layout,
        &data,
        &mut generator_id_map,
        &mut asteroid_id_map,
        &mut celestial_id_map,
        &asteroid_manifest,
        &simulation_time,
    );
    sector_id_map.insert(coordinate, sector);
}

/// From now on, traders are able to deliver energy cells to it.
fn prepare_generator(
    In(coordinate): In<Hex>,
    sector_id_map: Res<SectorIdMap>,
    generator_id_map: Res<GeneratorIdMap>,
    mut generators: Query<(&Generator, &mut Inventory, &mut BuyOrders, Has<Owner>)>,
    demand: EnergyDemand,
) {
    if let Some(sector) = sector_id_map.get_entity(&coordinate)
        && let Some(generator) = generator_id_map.get_entity(&coordinate)
        && let Ok((generator, mut inventory, mut buy_orders, has_owner)) =
            generators.get_mut((*generator).into())
    {
        demand.update_storage(
            *sector,
            generator,
            !has_owner,
            &mut inventory,
            &mut buy_orders,
        );
    }
}

#[derive(SystemParam)]
struct GateSpawner<'w, 's> {
    commands: Commands<'w, 's>,
    sectors: Query<
        'w,
        's,
        (
            &'static Sector,
            &'static Name,
            Option<&'static SectorWithCelestials>,
        ),
    >,
    sector_id_map: Res<'w, SectorIdMap>,
    gate_id_map: ResMut<'w, GateIdMap>,
    items: Res<'w, ItemManifest>,
    simulation_time: Res<'w, SimulationTime>,
}

impl GateSpawner<'_, '_> {
    /// It might not exist yet, but we already know what it's going to be called.
    fn name_of(&self, sector: Hex, map: &MapGenerator) -> String {
        let entity = self.sector_id_map.get_entity(&sector);
        let existing = entity.and_then(|x| self.sectors.get((*x).into()).ok());
        existing.map_or_else(|| map.name_of(sector), |(_, name, _)| name.to_string())
    }

    /// Returns None if one of the gates is inside a sector that doesn't exist.
    fn at(&self, entity: GateEntity, position: &SectorPosition) -> Option<UnconnectedGate> {
        let (sector, _, celestials) = self.sectors.get(position.sector.into()).ok()?;
        Some(UnconnectedGate {
            entity,
            local_position: position.local_position,
            sector_center: sector.world_pos,
            is_orbiting: celestials.is_some(),
        })
    }

    fn spawn(&mut self, data: &GateSaveData, leads_to: &str) -> Option<UnconnectedGate> {
        let position = &data.position;
        let sector = *self.sector_id_map.get_entity(&position.sector)?;
        let (_, name, celestials) = self.sectors.get(sector.into()).ok()?;
        let entity = spawn_gate(
            &mut self.commands,
            &mut self.gate_id_map,
            &self.items,
            data,
            [name.as_str(), leads_to],
            sector,
            celestials.map(|x| &x.center_mass),
            &self.simulation_time,
        );
        self.at(
            entity,
            &SectorPosition::new(sector, position.local_position),
        )
    }
}

/// All gates between the new sectors are open. Everyone else who already has a gate that leads to one of them gets another one
/// in return. The remaining ones lead to sectors which don't exist yet.
#[allow(clippy::type_complexity)]
fn create_gates(
    In(new_sectors): In<Vec<Hex>>,
    map: CurrentMap,
    mut next_ids: ResMut<NextPersistentIds>,
    unexplored_gates: Query<(
        Entity,
        &Gate,
        &UnexploredGate,
        &SectorPosition,
        Has<ClosedGate>,
    )>,
    mut gates: GateSpawner,
) {
    let map = map.generator();
    let mut waiting_gates: Vec<_> = unexplored_gates
        .iter()
        .filter(|(_, _, gate, _, _)| new_sectors.contains(&gate.leads_to))
        .collect();
    waiting_gates.sort_unstable_by_key(|(_, gate, ..)| gate.id());

    for (entity, _, UnexploredGate { leads_to, .. }, position, is_closed) in waiting_gates {
        let Some(neighbor) = gates.sector_id_map.get_id(&position.sector).copied() else {
            continue;
        };
        let other_side = map.gate(*leads_to, neighbor);
        let other_side = if is_closed {
            other_side.build(&mut next_ids, map.goods_to_open(*leads_to, neighbor))
        } else {
            other_side.open(&mut next_ids)
        };
        let neighbor = gates.name_of(neighbor, &map);
        if let Some(from) = gates.at(entity.into(), position)
            && let Some(to) = gates.spawn(&other_side, &neighbor)
        {
            connect_gates(&mut gates.commands, &from, &to);
        }
    }

    for (i, sector) in new_sectors.iter().enumerate() {
        let sector_name = gates.name_of(*sector, &map);
        for gate in map.gates_of(*sector) {
            let leads_to = gate.leads_to;
            let leads_to_name = gates.name_of(leads_to, &map);
            let goods = map.goods_to_open(*sector, leads_to);
            if new_sectors[..i].contains(&leads_to) {
                let other_side = map.gate(leads_to, *sector).open(&mut next_ids);
                if let Some(from) = gates.spawn(&gate.open(&mut next_ids), &leads_to_name)
                    && let Some(to) = gates.spawn(&other_side, &sector_name)
                {
                    connect_gates(&mut gates.commands, &from, &to);
                }
            // Older universes might be missing a gate on the other side, there's no way to connect those
            } else if gates.sector_id_map.get_entity(&leads_to).is_none()
                && let Some(gate) = gates.spawn(&gate.build(&mut next_ids, goods), &leads_to_name)
            {
                let mut commands = gates.commands.entity(gate.entity.into());
                commands.insert(UnexploredGate {
                    leads_to,
                    leads_to_name,
                    leads_to_position: map.position_of(leads_to),
                });
            }
        }
    }
}
