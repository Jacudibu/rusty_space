use crate::retreats::Havens;
use crate::utility::idle_ships::IdleShips;
use crate::utility::target_search::TargetSearch;
use bevy::prelude::{Commands, MessageWriter, Query, Res};
use common::commands::{InsertTaskIntoQueueCommand, TaskInsertionMode};
use common::components::{Guns, Owner, Retreat};
use common::simulation_time::SimulationTime;
use common::types::ship_behaviors::GuardBehavior;
use common::types::ship_tasks::Attack;
use economy::Inventory;
use game_data::AMMUNITION_ITEM_ID;

/// Ships only attack whoever is in the same sector. Flying somewhere else is up to their owner, unless they need repairs or
/// ammunition and there's nobody to fight.
pub fn handle_idle_ships(
    mut commands: Commands,
    mut ships: IdleShips<GuardBehavior>,
    guards: Query<(&Owner, &Guns, &Inventory)>,
    target_search: TargetSearch,
    mut havens: Havens,
    simulation_time: Res<SimulationTime>,
    mut task_writer: MessageWriter<InsertTaskIntoQueueCommand>,
) {
    let ships = ships.take_due();
    if ships.is_empty() {
        return;
    }

    let targets = (!target_search.is_peaceful()).then(|| target_search.collect());
    for ship in ships {
        let Ok((owner, guns, inventory)) = guards.get(ship.entity) else {
            continue;
        };
        let ammunition = inventory.available_right_now(&AMMUNITION_ITEM_ID);
        let guns: Vec<_> = guns.usable_with(ammunition).collect();
        let targets = targets.as_ref().filter(|_| !guns.is_empty());
        let target = targets.and_then(|x| x.best_target(owner.faction_id, ship.position, &guns));
        let Some(target) = target else {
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
