//! Decides whom the ships of an [EvilGate] attack. They are regular fleets, so everything else works like it does for players.

use crate::roles::ChangeRoleCommand;
use bevy::ecs::system::SystemParam;
use bevy::platform::collections::{HashMap, HashSet};
use bevy::prelude::{Entity, MessageReader, MessageWriter, Query, Res, ResMut, With, Without};
use common::commands::{LaunchInvasionCommand, TaskInsertionMode};
use common::components::ship_behavior::ShipBehavior;
use common::components::{EvilGate, Generator, InSector, IsDocked, Owner, Sector, Ship, Station};
use common::session_data::{FleetId, FleetOrder, Fleets, Wars};
use common::types::local_hex_position::LocalHexPosition;
use common::types::persistent_entity_id::{
    ComponentWithPersistentId, NextPersistentIds, PersistentFactionId, PersistentShipId,
};
use common::types::sector_position::SectorPosition;
use common::types::ship_behaviors::FleetBehavior;
use common::types::ship_role::ShipRole;
use navigation::Distances;

/// Everyone who's around forms a new fleet. It gets its orders from [direct_fleets].
#[allow(clippy::type_complexity)]
pub(crate) fn launch_invasions(
    mut messages: MessageReader<LaunchInvasionCommand>,
    gates: Query<(&Owner, &SectorPosition), With<EvilGate>>,
    ships: Query<(&Ship, &Owner, &InSector<Ship>, Entity), Without<IsDocked>>,
    mut fleets: ResMut<Fleets>,
    mut next_ids: ResMut<NextPersistentIds>,
    mut role_writer: MessageWriter<ChangeRoleCommand>,
) {
    for message in messages.read() {
        let Ok((owner, position)) = gates.get(message.gate) else {
            continue;
        };
        let mut invaders: Vec<_> = ships
            .iter()
            .filter(|(_, ship_owner, sector, _)| {
                ship_owner.faction_id == owner.faction_id && sector.sector() == position.sector
            })
            .map(|(ship, _, _, entity)| (ship.id(), entity))
            .collect();
        if invaders.is_empty() {
            continue;
        }
        invaders.sort_unstable_by_key(|(id, _)| *id);
        let name = "Evil Invasion".to_string();
        let fleet = fleets.create(owner.faction_id, name, &mut next_ids);
        for (_, ship) in invaders {
            role_writer.write(ChangeRoleCommand {
                entity: ship.into(),
                role: ShipRole::Fleet(fleet),
                cancel_tasks: true,
            });
        }
    }
}

/// Finds the closest enemies.
#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
pub(crate) struct Targets<'w, 's> {
    stations: Query<'w, 's, (&'static Owner, &'static SectorPosition), With<Station>>,
    generators: Query<'w, 's, (&'static Owner, &'static SectorPosition), With<Generator>>,
    sectors: Query<'w, 's, &'static Sector>,
    wars: Res<'w, Wars>,
    distances: Distances<'w, 's>,
}

impl Targets<'_, '_> {
    /// Returns None if there's nobody they could get to.
    fn closest(
        &mut self,
        faction: PersistentFactionId,
        from: SectorPosition,
    ) -> Option<LocalHexPosition> {
        // Nothing is able to damage a generator, so they only go to an empty sector if there's nothing else to destroy
        let is_enemy = |owner: &Owner| self.wars.are_enemies(faction, owner.faction_id);
        let collect = |x: &mut dyn Iterator<Item = (&Owner, &SectorPosition)>| -> Vec<_> {
            x.filter(|(owner, _)| is_enemy(owner))
                .map(|(_, position)| *position)
                .collect()
        };
        let stations = collect(&mut self.stations.iter());
        let generators = collect(&mut self.generators.iter());
        self.closest_of(from, stations)
            .or_else(|| self.closest_of(from, generators))
    }

    fn closest_of(
        &mut self,
        from: SectorPosition,
        positions: Vec<SectorPosition>,
    ) -> Option<LocalHexPosition> {
        let positions = positions.into_iter().filter_map(|position| {
            let distance = self.distances.between(from, position)?;
            let sector = self.sectors.get(position.sector.into()).ok()?.coordinate;
            let local_position = position.local_position;
            // These are different for every position, so it doesn't matter who comes first
            let tie_breaker = [local_position.x, local_position.y].map(f32::to_bits);
            let key = (distance, sector.x, sector.y, tie_breaker);
            Some((key, LocalHexPosition::new(sector, local_position)))
        });
        let closest = positions.min_by_key(|(key, _)| *key);
        closest.map(|(_, position)| position)
    }
}

/// Fleets that are done with their current sector continue with the next one. Without any ships, they are disbanded.
pub(crate) fn direct_fleets(
    gates: Query<&Owner, With<EvilGate>>,
    members: Query<(&Ship, &ShipBehavior<FleetBehavior>, &SectorPosition)>,
    mut fleets: ResMut<Fleets>,
    mut targets: Targets,
) {
    let evil_factions: HashSet<_> = gates.iter().map(|x| x.faction_id).collect();
    if evil_factions.is_empty() {
        return;
    }

    // Whoever has the lowest id tells where the fleet is, but new ships might still be far away from the others
    let mut representatives = HashMap::<FleetId, ((bool, PersistentShipId), SectorPosition)>::new();
    for (ship, behavior, position) in &members {
        let current = ((!behavior.is_with_fleet, ship.id()), *position);
        let first = representatives.entry(behavior.fleet).or_insert(current);
        if current.0 < first.0 {
            *first = current;
        }
    }

    let evil_fleets = fleets.iter().filter(|x| evil_factions.contains(&x.1.owner));
    let evil_fleets: Vec<_> = evil_fleets.map(|(id, _)| id).collect();
    for id in evil_fleets {
        let Some((_, position)) = representatives.get(&id) else {
            fleets.disband(id);
            continue;
        };
        let Some(fleet) = fleets.get_mut(id) else {
            continue;
        };
        let defended_sector = match fleet.order() {
            None => None,
            Some(FleetOrder::Defend(position)) => Some(position.sector),
            // They are still busy
            Some(_) => continue,
        };
        if let Some(target) = targets.closest(fleet.owner, *position)
            && defended_sector != Some(target.sector)
        {
            fleet.add_order(FleetOrder::Clear(target), TaskInsertionMode::Append);
        }
    }
}
