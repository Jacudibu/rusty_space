use crate::utility::idle_ships::IdleShips;
use bevy::prelude::{Entity, MessageWriter, Query, Res, With, Without};
use common::commands::{InsertTaskIntoQueueCommand, TaskInsertionMode};
use common::components::{Guns, Health, InSector, IsDocked, Owner, Ship};
use common::enemy_search::EnemySearch;
use common::session_data::Wars;
use common::simulation_time::SimulationTime;
use common::types::persistent_entity_id::ComponentWithPersistentId;
use common::types::sector_position::SectorPosition;
use common::types::ship_behaviors::GuardBehavior;
use common::types::ship_tasks::Attack;
use economy::Inventory;
use game_data::AMMUNITION_ITEM_ID;

/// Ships only attack whoever is in the same sector. Flying somewhere else is up to their owner.
#[allow(clippy::type_complexity)]
pub fn handle_idle_ships(
    mut ships: IdleShips<GuardBehavior>,
    guards: Query<(&Owner, &Guns, &Inventory)>,
    everyone: Query<
        (Entity, &Ship, &Owner, &SectorPosition, &Health),
        (With<InSector<Ship>>, Without<IsDocked>),
    >,
    wars: Res<Wars>,
    simulation_time: Res<SimulationTime>,
    mut task_writer: MessageWriter<InsertTaskIntoQueueCommand>,
) {
    if wars.is_empty() {
        return;
    }
    let ships = ships.take_due();
    if ships.is_empty() {
        return;
    }

    let everyone = everyone
        .iter()
        .map(|(entity, ship, owner, position, health)| {
            (entity.into(), ship.id(), owner.faction_id, position, health)
        });
    let enemies = EnemySearch::new(everyone, simulation_time.now());
    for ship in ships {
        let Ok((owner, guns, inventory)) = guards.get(ship.entity) else {
            continue;
        };
        let ammunition = inventory.available_right_now(&AMMUNITION_ITEM_ID);
        let guns: Vec<_> = guns.usable_with(ammunition).collect();
        if guns.is_empty() {
            continue;
        }
        let target = enemies.best_target(owner.faction_id, ship.position, &guns, &wars);
        let Some(target) = target else {
            continue;
        };
        task_writer.write(InsertTaskIntoQueueCommand {
            entity: ship.entity,
            task: Attack {
                target,
                pursue: false,
            }
            .into(),
            insertion_mode: TaskInsertionMode::Append,
        });
    }
}
