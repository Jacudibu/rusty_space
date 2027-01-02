use bevy::prelude::{Entity, MessageWriter, Query};
use common::commands::SendSignalCommand;
use common::components::DockingBay;
use common::components::interaction_queue::InteractionQueue;
use common::sector_upgrades::SectorUpgrades;
use common::types::sector_position::SectorPosition;
use game_data::UpgradeEffect;

/// Docking Control makes more room at all stations and gas giants. That's compared in every tick, so there's no need to save it.
pub(crate) fn update_docking_slots(
    mut docking_bays: Query<(&mut DockingBay, &SectorPosition)>,
    mut queues: Query<(&mut InteractionQueue, &SectorPosition)>,
    upgrades: SectorUpgrades,
    mut signal_writer: MessageWriter<SendSignalCommand>,
) {
    let sectors = upgrades.sectors_with(UpgradeEffect::DockingSlots);
    let bonus_at = |position: &SectorPosition| {
        let bonus = sectors.get(&Entity::from(position.sector));
        bonus.map_or(0, |(_, bonus)| *bonus)
    };
    for (mut docking_bay, position) in &mut docking_bays {
        let bonus = bonus_at(position);
        if docking_bay.bonus() != bonus {
            docking_bay.set_bonus(bonus, &mut signal_writer);
        }
    }
    for (mut queue, position) in &mut queues {
        let bonus = bonus_at(position);
        if queue.bonus() != bonus {
            queue.set_bonus(bonus, &mut signal_writer);
        }
    }
}
