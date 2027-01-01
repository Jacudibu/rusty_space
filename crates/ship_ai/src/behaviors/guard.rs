use crate::retreats::Havens;
use crate::utility::enemy_stations::EnemyStations;
use crate::utility::idle_ships::IdleShips;
use bevy::prelude::{Commands, Entity, MessageWriter, Query, Res, With, Without};
use common::commands::{InsertTaskIntoQueueCommand, TaskInsertionMode};
use common::components::{Guns, Health, InSector, IsDocked, Owner, Retreat, Ship};
use common::enemy_search::EnemySearch;
use common::session_data::Wars;
use common::simulation_time::SimulationTime;
use common::types::entity_wrappers::TypedEntity;
use common::types::persistent_entity_id::ComponentWithPersistentId;
use common::types::sector_position::SectorPosition;
use common::types::ship_behaviors::GuardBehavior;
use common::types::ship_tasks::Attack;
use economy::Inventory;
use game_data::AMMUNITION_ITEM_ID;

/// Ships only attack whoever is in the same sector. Stations have to wait until there aren't any other ships left. Flying somewhere else is up to their owner, unless they need repairs or
/// ammunition and there's nobody to fight.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn handle_idle_ships(
    mut commands: Commands,
    mut ships: IdleShips<GuardBehavior>,
    guards: Query<(&Owner, &Guns, &Inventory)>,
    everyone: Query<
        (Entity, &Ship, &Owner, &SectorPosition, &Health),
        (With<InSector<Ship>>, Without<IsDocked>),
    >,
    stations: EnemyStations,
    mut havens: Havens,
    wars: Res<Wars>,
    simulation_time: Res<SimulationTime>,
    mut task_writer: MessageWriter<InsertTaskIntoQueueCommand>,
) {
    let ships = ships.take_due();
    if ships.is_empty() {
        return;
    }

    let everyone = everyone
        .iter()
        .map(|(entity, ship, owner, position, health)| {
            (entity.into(), ship.id(), owner.faction_id, position, health)
        });
    let enemies = EnemySearch::new(everyone, std::iter::empty(), simulation_time.now());
    let stations = stations.collect();
    for ship in ships {
        let Ok((owner, guns, inventory)) = guards.get(ship.entity) else {
            continue;
        };
        let ammunition = inventory.available_right_now(&AMMUNITION_ITEM_ID);
        let guns: Vec<_> = guns.usable_with(ammunition).collect();
        let is_able_to_fight = !guns.is_empty() && !wars.is_empty();
        let find_target = || {
            let ship_to_attack = enemies.best_target(owner.faction_id, ship.position, &guns, &wars);
            let target = ship_to_attack.map(TypedEntity::Ship);
            target.or_else(|| {
                let station = stations.closest(owner.faction_id, ship.position, &wars);
                station.map(TypedEntity::Station)
            })
        };
        let target = is_able_to_fight.then(find_target);
        let Some(target) = target.flatten() else {
            if havens.should_visit(ship.entity) {
                let retreat = Retreat::start(*ship.position, &simulation_time);
                commands.entity(ship.entity).insert(retreat);
            }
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
