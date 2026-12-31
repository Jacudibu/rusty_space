use bevy::ecs::entity::EntityHashMap;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Entity, Query, Res, With, Without};
use common::components::{Guns, InSector, IsDocked, Owner, Ship, Station};
use common::session_data::Wars;
use common::types::entity_wrappers::SectorEntity;
use common::types::persistent_entity_id::PersistentFactionId;
use common::types::sector_position::SectorPosition;
use std::collections::BTreeSet;

/// Finds out where it's dangerous to be.
#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
pub(crate) struct DangerSearch<'w, 's> {
    armed_ships: Query<
        'w,
        's,
        (&'static Owner, &'static SectorPosition),
        (With<Guns>, With<InSector<Ship>>, Without<IsDocked>),
    >,
    armed_stations:
        Query<'w, 's, (&'static Owner, &'static SectorPosition), (With<Guns>, With<Station>)>,
    wars: Res<'w, Wars>,
}

impl DangerSearch<'_, '_> {
    /// Looks at everyone who's armed, so this shouldn't be called unless somebody has to decide where to go.
    pub fn find(&self) -> Danger {
        let mut result = Danger::default();
        if self.wars.is_empty() {
            return result;
        }
        for (owner, position) in self.armed_ships.iter().chain(&self.armed_stations) {
            let armed = result.armed.entry(position.sector.into()).or_default();
            if armed.insert(owner.faction_id) {
                let threatened = result.threatened.entry(position.sector.into());
                let enemies = self.wars.enemies_of(owner.faction_id);
                threatened.or_default().extend(enemies);
            }
        }
        result
    }
}

/// All sectors with armed ships or stations, and whose enemies they are. Only valid for a single tick.
#[derive(Default)]
pub(crate) struct Danger {
    armed: EntityHashMap<BTreeSet<PersistentFactionId>>,
    threatened: EntityHashMap<BTreeSet<PersistentFactionId>>,
}

impl Danger {
    /// Whether there's anybody in this sector who would attack ships of the faction.
    pub fn threatens(&self, faction: PersistentFactionId, sector: SectorEntity) -> bool {
        let threatened = self.threatened.get(&Entity::from(sector));
        threatened.is_some_and(|x| x.contains(&faction))
    }
}
