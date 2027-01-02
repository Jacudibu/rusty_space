use bevy::ecs::system::SystemParam;
use bevy::prelude::{Query, Res, With};
use common::components::ship_velocity::ShipVelocity;
use common::components::task_queue::TaskQueue;
use common::components::{
    CargoCrate, ClosedGate, ConstructionSite, EvilGate, Gate, Generator, Health, Rotation, Ship,
    Station, Wreck,
};
use common::types::entity_id_map::GeneratorIdMap;
use common::types::persistent_entity_id::{ComponentWithPersistentId, NextPersistentIds};
use common::types::sector_position::SectorPosition;
use economy::Inventory;
use std::hash::{Hash, Hasher};

/// Turns the universe into a single number, which is only the same for two players if their universes are as well.
///
/// It doesn't contain everything, but sooner or later, every difference affects where ships are and what they carry.
/// Everything in here has to be part of the save data, or somebody who has just loaded it gets another result.
#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
pub(crate) struct UniverseChecksum<'w, 's> {
    next_ids: Res<'w, NextPersistentIds>,
    generator_ids: Res<'w, GeneratorIdMap>,
    ships: Query<
        'w,
        's,
        (
            &'static Ship,
            &'static SectorPosition,
            &'static Rotation,
            &'static ShipVelocity,
            &'static TaskQueue,
            &'static Inventory,
            &'static Health,
        ),
    >,
    stations: Query<
        'w,
        's,
        (
            &'static Station,
            &'static Inventory,
            Option<&'static Health>,
        ),
    >,
    construction_sites: Query<'w, 's, (&'static ConstructionSite, &'static Inventory)>,
    generators: Query<
        'w,
        's,
        (
            bevy::prelude::Entity,
            &'static Generator,
            &'static Inventory,
        ),
    >,
    closed_gates: Query<'w, 's, (&'static Gate, &'static Inventory), With<ClosedGate>>,
    evil_gates: Query<'w, 's, &'static EvilGate>,
    cargo_crates: Query<'w, 's, (&'static CargoCrate, &'static Inventory)>,
    wrecks: Query<'w, 's, (&'static Wreck, &'static SectorPosition, &'static Inventory)>,
}

impl UniverseChecksum<'_, '_> {
    pub fn calculate(&self) -> u64 {
        // The order of a query is different for everyone. Adding all of them up is a lot faster than sorting them.
        let mut sum = hash(&*self.next_ids);
        let mut add = |hash: u64| sum = sum.wrapping_add(hash);

        for (ship, position, rotation, velocity, tasks, inventory, health) in &self.ships {
            let position = position.local_position.to_array().map(f32::to_bits);
            let movement =
                [rotation.as_radians(), velocity.forward, velocity.angular].map(f32::to_bits);
            let mut hasher = Fnv1a::default();
            ("ship", ship.id(), position, movement).hash(&mut hasher);
            (health.hull(), health.shield_after_last_hit()).hash(&mut hasher);
            for task in tasks.iter() {
                task.id.hash(&mut hasher);
            }
            hash_inventory(inventory).hash(&mut hasher);
            add(hasher.finish());
        }
        for (station, inventory, health) in &self.stations {
            let hull = health.map(|x| x.hull());
            add(hash(&(
                "station",
                station.id(),
                hash_inventory(inventory),
                hull,
            )));
        }
        for (site, inventory) in &self.construction_sites {
            let progress = site.build_order.iter();
            let progress: Vec<_> = progress.map(|x| (x.id, x.progress.to_bits())).collect();
            let repairs = site.repairs.as_ref().map(|x| x.progress.to_bits());
            let inventory = hash_inventory(inventory);
            let site = ("construction site", site.id, repairs, progress, inventory);
            add(hash(&site));
        }
        for (entity, generator, inventory) in &self.generators {
            let id = self.generator_ids.get_id(&entity.into());
            let lasts_until = generator.cell_lasts_until.milliseconds();
            let inventory = hash_inventory(inventory);
            let upgrades = &generator.upgrades;
            add(hash(&("generator", id, lasts_until, inventory, upgrades)));
        }
        for (gate, inventory) in &self.closed_gates {
            add(hash(&("closed gate", gate.id(), hash_inventory(inventory))));
        }
        for gate in &self.evil_gates {
            let last_spawn = gate.last_spawn.milliseconds();
            let state = (gate.settings, last_spawn, gate.raiders);
            add(hash(&("evil gate", gate.id(), state)));
        }
        for (cargo_crate, inventory) in &self.cargo_crates {
            let inventory = hash_inventory(inventory);
            add(hash(&("cargo crate", cargo_crate.id(), inventory)));
        }
        for (wreck, position, inventory) in &self.wrecks {
            let position = position.local_position.to_array().map(f32::to_bits);
            add(hash(&(
                "wreck",
                wreck.id(),
                position,
                wreck.parts(),
                hash_inventory(inventory),
            )));
        }
        sum
    }
}

fn hash_inventory(inventory: &Inventory) -> u64 {
    let items = inventory.inventory().iter();
    items
        .map(|(item, amount)| (item, amount.current))
        // Whether there's an entry for something that has been sold depends on when the universe was loaded
        .filter(|(_, amount)| *amount > 0)
        .fold(0, |sum, x| sum.wrapping_add(hash(&x)))
}

fn hash(value: &impl Hash) -> u64 {
    let mut hasher = Fnv1a::default();
    value.hash(&mut hasher);
    hasher.finish()
}

/// [FNV-1a](http://www.isthe.com/chongo/tech/comp/fnv/). Unlike the hashers of Rust and Bevy, this is guaranteed to be
/// the same everywhere.
pub(crate) struct Fnv1a(u64);

impl Default for Fnv1a {
    fn default() -> Self {
        Self(0xcbf29ce484222325)
    }
}

impl Hasher for Fnv1a {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 = (self.0 ^ u64::from(*byte)).wrapping_mul(0x100000001b3);
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;

    /// Taken from the reference implementation.
    #[test]
    fn hashes_are_the_same_everywhere() {
        let hash = |text: &str| {
            let mut hasher = Fnv1a::default();
            hasher.write(text.as_bytes());
            hasher.finish()
        };
        assert_eq!(0xcbf29ce484222325, hash(""));
        assert_eq!(0xaf63dc4c8601ec8c, hash("a"));
        assert_eq!(0x85944171f73967e8, hash("foobar"));
    }
}
