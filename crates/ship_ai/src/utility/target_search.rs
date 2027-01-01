use crate::utility::enemy_stations::{EnemyStations, StationsBySector};
use bevy::ecs::entity::EntityHashMap;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Entity, Query, Res, With, Without};
use common::components::{Health, InSector, IsDocked, Owner, Ship};
use common::enemy_search::EnemySearch;
use common::session_data::Wars;
use common::session_data::ship_configs::GunStats;
use common::simulation_time::SimulationTime;
use common::types::entity_wrappers::{SectorEntity, TypedEntity};
use common::types::persistent_entity_id::{ComponentWithPersistentId, PersistentFactionId};
use common::types::sector_position::SectorPosition;
use std::collections::BTreeSet;

/// Finds somebody to attack inside of the same sector.
#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
pub(crate) struct TargetSearch<'w, 's> {
    ships: Query<
        'w,
        's,
        (
            Entity,
            &'static Ship,
            &'static Owner,
            &'static SectorPosition,
            &'static Health,
        ),
        (With<InSector<Ship>>, Without<IsDocked>),
    >,
    stations: EnemyStations<'w, 's>,
    wars: Res<'w, Wars>,
    simulation_time: Res<'w, SimulationTime>,
}

impl TargetSearch<'_, '_> {
    pub fn is_peaceful(&self) -> bool {
        self.wars.is_empty()
    }

    /// Looks at every ship there is, so this shouldn't be called unless somebody is looking for a target.
    pub fn collect(&self) -> Targets<'_> {
        let ships = self.ships.iter();
        let ships = ships.map(|(entity, ship, owner, position, health)| {
            (entity.into(), ship.id(), owner.faction_id, position, health)
        });
        Targets {
            ships: EnemySearch::new(ships, std::iter::empty(), self.simulation_time.now()),
            stations: self.stations.collect(),
            wars: &self.wars,
        }
    }

    /// A lot faster than [Self::collect].
    pub fn find_presence(&self) -> Presence<'_> {
        let mut ships = EntityHashMap::<BTreeSet<_>>::default();
        let mut stations = ships.clone();
        if !self.is_peaceful() {
            for (_, _, owner, position, _) in &self.ships {
                let factions = ships.entry(position.sector.into()).or_default();
                factions.insert(owner.faction_id);
            }
            for (owner, sector) in self.stations.owners() {
                let factions = stations.entry(sector.into()).or_default();
                factions.insert(owner);
            }
        }
        Presence {
            ships,
            stations,
            wars: &self.wars,
        }
    }
}

/// Only valid for a single tick.
pub(crate) struct Targets<'a> {
    ships: EnemySearch,
    stations: StationsBySector,
    wars: &'a Wars,
}

impl Targets<'_> {
    pub fn best_ship(
        &self,
        faction: PersistentFactionId,
        position: &SectorPosition,
        guns: &[&GunStats],
    ) -> Option<TypedEntity> {
        let ship = self.ships.best_target(faction, position, guns, self.wars);
        ship.map(TypedEntity::Ship)
    }

    /// Stations have to wait until there aren't any other ships left.
    pub fn best_target(
        &self,
        faction: PersistentFactionId,
        position: &SectorPosition,
        guns: &[&GunStats],
    ) -> Option<TypedEntity> {
        self.best_ship(faction, position, guns).or_else(|| {
            let station = self.stations.closest(faction, position, self.wars);
            station.map(TypedEntity::Station)
        })
    }
}

/// Knows which factions are in which sector. Only valid for a single tick.
pub(crate) struct Presence<'a> {
    ships: EntityHashMap<BTreeSet<PersistentFactionId>>,
    stations: EntityHashMap<BTreeSet<PersistentFactionId>>,
    wars: &'a Wars,
}

impl Presence<'_> {
    pub fn has_enemy_ships(&self, faction: PersistentFactionId, sector: SectorEntity) -> bool {
        self.has_enemies(&self.ships, faction, sector)
    }

    pub fn has_enemy_stations(&self, faction: PersistentFactionId, sector: SectorEntity) -> bool {
        self.has_enemies(&self.stations, faction, sector)
    }

    fn has_enemies(
        &self,
        factions: &EntityHashMap<BTreeSet<PersistentFactionId>>,
        faction: PersistentFactionId,
        sector: SectorEntity,
    ) -> bool {
        let factions = factions.get(&Entity::from(sector)).into_iter();
        let mut factions = factions.flatten();
        factions.any(|x| self.wars.are_enemies(faction, *x))
    }
}
