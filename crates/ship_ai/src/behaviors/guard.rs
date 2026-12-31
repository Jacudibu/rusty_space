use crate::utility::idle_ships::IdleShips;
use bevy::ecs::system::SystemParam;
use bevy::math::Vec2;
use bevy::prelude::{MessageWriter, Query, Res, With, Without};
use common::combat;
use common::commands::{InsertTaskIntoQueueCommand, TaskInsertionMode};
use common::components::{Guns, Health, InSector, IsDocked, Owner, SectorContents, Ship};
use common::session_data::Wars;
use common::simulation_time::{CurrentSimulationTimestamp, SimulationTime};
use common::types::entity_wrappers::ShipEntity;
use common::types::persistent_entity_id::ComponentWithPersistentId;
use common::types::sector_position::SectorPosition;
use common::types::ship_behaviors::GuardBehavior;
use common::types::ship_tasks::Attack;
use economy::Inventory;
use game_data::AMMUNITION_ITEM_ID;

/// Ships only attack whoever is in the same sector. Flying somewhere else is up to their owner.
pub fn handle_idle_ships(
    mut ships: IdleShips<GuardBehavior>,
    guards: Query<(&Owner, &Guns, &Inventory)>,
    enemies: Enemies,
    simulation_time: Res<SimulationTime>,
    mut task_writer: MessageWriter<InsertTaskIntoQueueCommand>,
) {
    if enemies.wars.is_empty() {
        return;
    }

    for ship in ships.take_due() {
        let Ok((owner, guns, inventory)) = guards.get(ship.entity) else {
            continue;
        };
        let target = enemies.choose_target(
            owner,
            ship.position,
            guns,
            inventory.available_right_now(&AMMUNITION_ITEM_ID),
            simulation_time.now(),
        );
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

#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
pub struct Enemies<'w, 's> {
    wars: Res<'w, Wars>,
    sectors: Query<'w, 's, &'static SectorContents<Ship>>,
    ships: Query<
        'w,
        's,
        (
            &'static Ship,
            &'static Owner,
            &'static SectorPosition,
            &'static Health,
        ),
        (With<InSector<Ship>>, Without<IsDocked>),
    >,
}

impl Enemies<'_, '_> {
    /// Returns None if there's nobody around, or if none of the guns have enough ammunition left.
    fn choose_target(
        &self,
        owner: &Owner,
        position: &SectorPosition,
        guns: &Guns,
        ammunition: u32,
        now: CurrentSimulationTimestamp,
    ) -> Option<ShipEntity> {
        let guns: Vec<_> = guns.usable_with(ammunition).collect();
        if guns.is_empty() {
            return None;
        }

        let everyone = self.sectors.get(position.sector.into()).ok()?;
        let enemies = everyone.iter().filter_map(|entity| {
            let (ship, other, target, health) = self.ships.get(entity.into()).ok()?;
            let are_enemies = self.wars.are_enemies(owner.faction_id, other.faction_id);
            are_enemies.then(|| {
                let distance = Vec2::distance(position.local_position, target.local_position);
                let rating = combat::attractiveness(guns.iter().copied(), health, distance, now);
                (entity, ship.id(), rating)
            })
        });
        enemies
            .max_by(|(_, id_a, a), (_, id_b, b)| a.total_cmp(b).then_with(|| id_b.cmp(id_a)))
            .map(|(entity, _, _)| entity)
    }
}
