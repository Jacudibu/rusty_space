use crate::utility::idle_ships::IdleShips;
use bevy::prelude::{MessageWriter, Query};
use common::components::{ConstructionSite, InSector, Sector};
use common::events::task_events::{InsertTaskIntoQueueCommand, TaskInsertionMode};
use common::types::entity_wrappers::ConstructionSiteEntity;
use common::types::ship_behaviors::AutoConstructBehavior;
use common::types::ship_tasks::Construct;
use std::ops::Not;

pub fn handle_idle_ships(
    mut ships: IdleShips<AutoConstructBehavior>,
    all_sectors: Query<&Sector>,
    all_construction_sites: Query<&ConstructionSite>,
    mut event_writer: MessageWriter<InsertTaskIntoQueueCommand<Construct>>,
) {
    for ship in ships.take_due() {
        let Some(build_site) = find_nearby_sector_with_build_site(
            &all_sectors,
            &all_construction_sites,
            ship.in_sector,
        ) else {
            continue;
        };

        event_writer.write(InsertTaskIntoQueueCommand {
            task_data: Construct { target: build_site },
            entity: ship.entity,
            insertion_mode: TaskInsertionMode::Append,
        });
    }
}

#[must_use]
fn find_nearby_sector_with_build_site(
    all_sectors: &Query<&Sector>,
    all_construction_sites: &Query<&ConstructionSite>,
    in_sector: &InSector,
) -> Option<ConstructionSiteEntity> {
    let nearby_sectors_with_build_sites =
        pathfinding::surrounding_sector_search::surrounding_sector_search(
            all_sectors,
            in_sector.sector,
            0,
            u8::MAX, // TODO: Should be limited
            all_sectors,
            |x| x.construction_sites.is_empty().not(),
        );

    let target_sector = nearby_sectors_with_build_sites.first()?;
    all_sectors
        .get(target_sector.sector.into())
        .ok()?
        .construction_sites
        .iter()
        .copied()
        .min_by_key(|x| all_construction_sites.get((*x).into()).map(|x| x.id).ok())
}
