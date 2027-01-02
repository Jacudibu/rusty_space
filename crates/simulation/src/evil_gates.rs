//! Ships that come out of an [EvilGate]. Where they attack is up to `ship_ai`.

use crate::gates;
use bevy::app::{App, Plugin};
use bevy::ecs::system::SystemParam;
use bevy::math::{Vec2, ops};
use bevy::prelude::{
    Commands, Entity, FixedUpdate, IntoScheduleConfigs, MessageWriter, Query, Res, ResMut,
};
use common::commands::{InsertTaskIntoQueueCommand, TaskInsertionMode};
use common::components::ship_velocity::ShipVelocity;
use common::components::{EvilGate, EvilGateBehavior, Owner, Sector};
use common::session_data::ship_configs::EvilShip;
use common::session_data::{Fleets, ShipConfigurationManifest};
use common::simulation_time::{SimulationTime, SimulationTimestamp};
use common::system_sets::SimulationSystems;
use common::types::behavior_builder::BehaviorBuilder;
use common::types::entity_id_map::ShipIdMap;
use common::types::map_layout::MapLayout;
use common::types::persistent_entity_id::{ComponentWithPersistentId, NextPersistentIds};
use common::types::sector_position::SectorPosition;
use common::types::ship_tasks::MoveToPosition;
use common::types::universe_seed::{RandomNumbersFor, UniverseSeed};
use entity_spawners::spawn_ship::{create_inventory, spawn_ship};
use game_data::{AMMUNITION_ITEM_ID, ItemManifest};
use rand::{Rng, RngExt};
use std::f32::consts::TAU;
use std::ops::RangeInclusive;

/// How far away from the gate new ships wait. Otherwise, all of them would be at the same place.
const WAITING_DISTANCE: RangeInclusive<f32> = 50.0..=250.0;

pub struct EvilGatePlugin;
impl Plugin for EvilGatePlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<InsertTaskIntoQueueCommand>().add_systems(
            FixedUpdate,
            spawn_ships
                .before(gates::change_suppliers)
                .in_set(SimulationSystems::Production),
        );
    }
}

#[derive(SystemParam)]
struct ShipSpawner<'w, 's> {
    commands: Commands<'w, 's>,
    configurations: Res<'w, ShipConfigurationManifest>,
    items: Res<'w, ItemManifest>,
    ship_ids: ResMut<'w, ShipIdMap>,
    next_ids: ResMut<'w, NextPersistentIds>,
    seed: Res<'w, UniverseSeed>,
    sectors: Query<'w, 's, &'static Sector>,
    map_layout: Res<'w, MapLayout>,
}

fn spawn_ships(
    mut gates: Query<(&mut EvilGate, &Owner, &SectorPosition)>,
    simulation_time: Res<SimulationTime>,
    mut fleets: ResMut<Fleets>,
    mut spawner: ShipSpawner,
    mut task_writer: MessageWriter<InsertTaskIntoQueueCommand>,
) {
    let now = simulation_time.now();
    let gates = gates.iter_mut();
    let mut gates: Vec<_> = gates
        .filter(|(gate, ..)| now.has_passed(gate.next_spawn()))
        .collect();
    gates.sort_unstable_by_key(|(gate, ..)| gate.id());

    for (mut gate, owner, position) in gates {
        gate.last_spawn = now.into();
        let behavior = match gate.settings.behavior {
            EvilGateBehavior::Defend => BehaviorBuilder::Guard,
            EvilGateBehavior::Attack => {
                let existing = gate.raiders.filter(|x| fleets.get(*x).is_some());
                let fleet = existing.unwrap_or_else(|| {
                    let name = "Evil Raiders".to_string();
                    fleets.create(owner.faction_id, name, &mut spawner.next_ids)
                });
                gate.raiders = Some(fleet);
                BehaviorBuilder::Fleet {
                    fleet,
                    is_with_fleet: false,
                    is_replacement: false,
                }
            }
        };
        if let Some((ship, destination)) = spawner.spawn(owner, *position, behavior) {
            task_writer.write(InsertTaskIntoQueueCommand {
                entity: ship,
                task: MoveToPosition {
                    sector_position: destination,
                }
                .into(),
                insertion_mode: TaskInsertionMode::Append,
            });
        }
    }
}

impl ShipSpawner<'_, '_> {
    /// Also returns where the ship should wait.
    fn spawn(
        &mut self,
        owner: &Owner,
        position: SectorPosition,
        behavior: BehaviorBuilder,
    ) -> Option<(Entity, SectorPosition)> {
        let id = self.next_ids.ship();
        let mut rng = self.seed.for_ship(id, RandomNumbersFor::EvilShips);
        let config = EvilShip::choose(&mut rng).config_id(owner.faction_id);
        let configuration = self.configurations.get_by_id(&config)?;
        let destination = self.choose_waiting_position(position, &mut rng);

        let mut inventory = create_inventory(configuration);
        let ammunition = configuration.design.ammunition;
        if ammunition > 0 {
            inventory.add_item(AMMUNITION_ITEM_ID, ammunition, &self.items);
        }
        // Ships without any rotation fly upwards
        let direction = destination.local_position - position.local_position;
        let ship = spawn_ship(
            &mut self.commands,
            id,
            configuration.design.name.clone(),
            position,
            -ops::atan2(direction.x, direction.y),
            ShipVelocity::default(),
            behavior,
            SimulationTimestamp::MIN,
            &mut self.ship_ids,
            configuration,
            inventory,
            owner.faction_id,
        );
        Some((ship.into(), destination))
    }

    fn choose_waiting_position(&self, gate: SectorPosition, rng: &mut impl Rng) -> SectorPosition {
        let angle = rng.random_range(0.0..TAU);
        let distance = rng.random_range(WAITING_DISTANCE);
        let offset = Vec2::new(ops::cos(angle), ops::sin(angle)) * distance;
        let size = self.sectors.get(gate.sector.into()).map(|x| x.size);
        // The gate might be close to the border, but there's always enough space on the opposite side of it
        let candidates = [offset, -offset, Vec2::ZERO].map(|x| gate.local_position + x);
        let is_inside =
            |x: &Vec2| size.is_ok_and(|size| self.map_layout.is_within_sector(size, *x));
        let position = candidates.into_iter().find(is_inside);
        SectorPosition::new(gate.sector, position.unwrap_or(gate.local_position))
    }
}
