//! Guns fire at whoever is an enemy, in range, and inside of their arc. The damage is done right away.
//!
//! This doesn't depend on what the ship is doing. Its tasks only decide where it goes. Stations and colonies do the same with their
//! turrets, but only for as long as they have power.

use bevy::app::{App, FixedUpdate, Plugin};
use bevy::ecs::system::SystemParam;
use bevy::math::Vec2;
use bevy::prelude::{
    Entity, Has, IntoScheduleConfigs, MessageWriter, ParamSet, Query, Res, With, Without,
};
use bevy::utils::Parallel;
use common::commands::{DestroyShipCommand, DestroyStationCommand};
use common::components::ship_behavior::ShipBehavior;
use common::components::ship_task::ShipTask;
use common::components::{
    DamageModifiers, Guns, Health, InSector, IsDocked, Owner, Rotation, Ship, Station,
};
use common::enemy_search::EnemySearch;
use common::events::{
    InventoryForProductionChangedEvent, ShipIsInTroubleEvent, ShotWasFiredEvent, Trouble,
};
use common::sector_ownership::SectorOwnership;
use common::sector_upgrades::SectorUpgrades;
use common::session_data::ship_configs::GunStats;
use common::session_data::{Fleets, Wars};
use common::simulation_time::{CurrentSimulationTimestamp, SimulationTime};
use common::system_sets::SimulationSystems;
use common::types::entity_wrappers::{ShipEntity, TypedEntity};
use common::types::persistent_entity_id::{
    ComponentWithPersistentId, PersistentShipId, PersistentStationId,
};
use common::types::sector_position::SectorPosition;
use common::types::ship_behaviors::FleetBehavior;
use common::types::ship_tasks::Attack;
use economy::Inventory;
use game_data::{AMMUNITION_ITEM_ID, ItemManifest, UpgradeEffect};

pub struct CombatPlugin;
impl Plugin for CombatPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<ShotWasFiredEvent>();
        app.add_message::<ShipIsInTroubleEvent>();
        app.add_message::<DestroyShipCommand>();
        app.add_message::<DestroyStationCommand>();
        app.add_message::<InventoryForProductionChangedEvent>();
        app.add_systems(
            FixedUpdate,
            fire_guns
                .in_set(SimulationSystems::Combat)
                .run_if(|wars: Res<Wars>| !wars.is_empty()),
        );
    }
}

/// Ships inside a gate or a docking bay are out of reach, and aren't able to fire either.
type IsInSpace = (With<InSector<Ship>>, Without<IsDocked>);

/// Ships fire first.
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum ShooterId {
    Ship(PersistentShipId),
    Station(PersistentStationId),
}

struct Shot {
    shooter: TypedEntity,
    shooter_id: ShooterId,
    gun: usize,
    target: Entity,
}

#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
struct Combatants<'w, 's> {
    everyone: Query<
        'w,
        's,
        (
            Entity,
            &'static Ship,
            &'static Owner,
            &'static SectorPosition,
            &'static Health,
        ),
        IsInSpace,
    >,
    /// These are only attacked by ships which have been told to do so, or by guards without any better target.
    stations:
        Query<'w, 's, (&'static Owner, &'static SectorPosition), (With<Station>, With<Health>)>,
    armed: Query<
        'w,
        's,
        (
            Entity,
            &'static Ship,
            &'static Owner,
            &'static SectorPosition,
            &'static Rotation,
            &'static Guns,
            &'static Inventory,
            Option<&'static ShipTask<Attack>>,
        ),
        IsInSpace,
    >,
    armed_stations: Query<
        'w,
        's,
        (
            Entity,
            &'static Station,
            &'static Owner,
            &'static SectorPosition,
            &'static Guns,
            &'static Inventory,
        ),
    >,
    ownership: SectorOwnership<'w, 's>,
}

/// At first, everyone picks their targets at the same time. After that, all shots are fired one after another.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn fire_guns(
    mut queries: ParamSet<(
        Combatants,
        Query<(&mut Guns, &mut Inventory)>,
        Query<(
            &mut Health,
            &SectorPosition,
            Has<Station>,
            Option<&ShipBehavior<FleetBehavior>>,
        )>,
    )>,
    wars: Res<Wars>,
    fleets: Res<Fleets>,
    simulation_time: Res<SimulationTime>,
    items: Res<ItemManifest>,
    mut shot_writer: MessageWriter<ShotWasFiredEvent>,
    mut trouble_writer: MessageWriter<ShipIsInTroubleEvent>,
    mut destroy_writer: MessageWriter<DestroyShipCommand>,
    mut destroy_station_writer: MessageWriter<DestroyStationCommand>,
    mut inventory_update_writer: MessageWriter<InventoryForProductionChangedEvent>,
    owners: Query<&Owner>,
    upgrades: SectorUpgrades,
) {
    let now = simulation_time.now();
    let mut last_supplier = None;

    for shot in queries.p0().choose_shots(&wars, now) {
        let mut targets = queries.p2();
        let Ok((health, position, ..)) = targets.get_mut(shot.target) else {
            continue;
        };
        // Somebody else was faster, so this gun picks another target during the next tick.
        if health.is_destroyed() {
            continue;
        }
        let hit_at = *position;

        let mut shooters = queries.p1();
        let Ok((mut guns, mut inventory)) = shooters.get_mut(shot.shooter.into()) else {
            continue;
        };
        let Some(gun) = guns.get_mut(shot.gun) else {
            continue;
        };
        let stats = gun.stats.clone();
        // The other guns might have used up all of it
        if !has_ammunition(&inventory, &stats) {
            continue;
        }
        if stats.ammunition > 0 {
            inventory.remove_item(AMMUNITION_ITEM_ID, stats.ammunition, &items);
            let remaining = inventory.available_right_now(&AMMUNITION_ITEM_ID);
            match shot.shooter {
                TypedEntity::Ship(ship) if guns.are_out_of_ammunition(remaining) => {
                    trouble_writer.write(ShipIsInTroubleEvent {
                        ship,
                        trouble: Trouble::OutOfAmmunition,
                    });
                }
                // All of its shots come right after another, and it's enough to buy more once
                TypedEntity::Station(station) if last_supplier != Some(station) => {
                    last_supplier = Some(station);
                    let event = InventoryForProductionChangedEvent::new(station.into());
                    inventory_update_writer.write(event);
                }
                _ => {}
            }
        }
        if let Some(gun) = guns.get_mut(shot.gun) {
            gun.ready_at = now.add_milliseconds(stats.cooldown);
        }

        let mut targets = queries.p2();
        let Ok((mut health, _, is_station, fleet)) = targets.get_mut(shot.target) else {
            continue;
        };
        let was_under_attack = health.is_under_attack(now);
        let limit = fleets.retreat_limit_of(fleet.map(|x| x.fleet));
        let was_badly_damaged = health.is_badly_damaged(limit);
        let bonus_for = |entity: Entity, effect: UpgradeEffect| {
            let owner = owners.get(entity).ok();
            owner.map_or(0, |x| {
                upgrades.bonus_for(x.faction_id, hit_at.sector, effect)
            })
        };
        let modifiers = DamageModifiers {
            bonus: bonus_for(shot.shooter.into(), UpgradeEffect::Damage),
            reduction: bonus_for(shot.target, UpgradeEffect::DamageReduction),
        };
        health.take_hit(&stats, modifiers, now);
        let ship = shot.target.into();
        if is_station {
            if health.is_destroyed() {
                destroy_station_writer.write(DestroyStationCommand {
                    station: shot.target.into(),
                });
            }
        } else if health.is_destroyed() {
            destroy_writer.write(DestroyShipCommand { ship });
        } else {
            let troubles = [
                (!was_under_attack).then_some(Trouble::UnderAttack),
                (health.is_badly_damaged(limit) && !was_badly_damaged)
                    .then_some(Trouble::BadlyDamaged),
            ];
            let troubles = troubles.into_iter().flatten();
            trouble_writer
                .write_batch(troubles.map(|trouble| ShipIsInTroubleEvent { ship, trouble }));
        }
        shot_writer.write(ShotWasFiredEvent {
            shooter: shot.shooter,
            slot: stats.slot,
            kind: stats.kind,
            size: stats.size,
            damage: stats.damage,
            hit_at,
        });
    }
}

/// Whatever has already been promised to somebody else isn't available.
fn has_ammunition(inventory: &Inventory, gun: &GunStats) -> bool {
    gun.ammunition == 0 || inventory.available_right_now(&AMMUNITION_ITEM_ID) >= gun.ammunition
}

impl Combatants<'_, '_> {
    /// Returns them in the same order on every machine, because it decides who gets to destroy a ship.
    fn choose_shots(&self, wars: &Wars, now: CurrentSimulationTimestamp) -> Vec<Shot> {
        let everyone = self.everyone.iter();
        let everyone = everyone.map(|(entity, ship, owner, position, health)| {
            (entity.into(), ship.id(), owner.faction_id, position, health)
        });
        let armed_stations = self.armed_stations.iter();
        let armed_stations = armed_stations.map(|x| (x.2.faction_id, x.3.sector));
        let enemies = EnemySearch::new(everyone, armed_stations, now);
        let mut shots = Parallel::<Vec<Shot>>::default();

        self.armed.par_iter().for_each(
            |(entity, ship, owner, position, rotation, guns, inventory, attack)| {
                let has_enemies = enemies.has_enemies(owner.faction_id, position.sector, wars);
                if !has_enemies && attack.is_none() {
                    return;
                }
                let forward = rotation.forward().as_vec2();
                // Whoever flies the ship has aimed at somebody. Turrets decide on their own.
                let main_target = attack
                    .map(|x| x.target)
                    .and_then(|x| Some((x, self.way_to_enemy(owner, position, x, wars)?)));
                for (index, gun) in guns.iter().enumerate() {
                    let gun_is_ready = now.has_passed(gun.ready_at);
                    if !gun_is_ready || !has_ammunition(inventory, &gun.stats) {
                        continue;
                    }
                    let gun = &gun.stats;
                    let main_target = main_target
                        .filter(|(_, delta)| gun.reaches(forward, *delta))
                        .map(|(target, _)| target);
                    let best_target = || {
                        let faction = owner.faction_id;
                        let target =
                            enemies.best_target_in_reach(faction, position, forward, gun, wars);
                        target.map(TypedEntity::Ship)
                    };
                    let target = if gun.arc.is_some() {
                        main_target.or_else(best_target)
                    } else {
                        // Nobody else would fire at a station, but ships are more dangerous
                        let is_station = |x: &TypedEntity| matches!(x, TypedEntity::Station(_));
                        best_target().or(main_target.filter(is_station))
                    };
                    if let Some(target) = target {
                        shots.borrow_local_mut().push(Shot {
                            shooter: TypedEntity::Ship(entity.into()),
                            shooter_id: ShooterId::Ship(ship.id()),
                            gun: index,
                            target: target.into(),
                        });
                    }
                }
            },
        );

        self.armed_stations.par_iter().for_each(
            |(entity, station, owner, position, guns, inventory)| {
                let faction = owner.faction_id;
                let has_enemies = enemies.has_enemies(faction, position.sector, wars);
                if !has_enemies || !self.ownership.has_power(entity.into()) {
                    return;
                }
                // Most of them are the same, and right next to each other. So all of them have the same target.
                let mut previous: Option<(&GunStats, Option<ShipEntity>)> = None;
                for (index, gun) in guns.iter().enumerate() {
                    let gun_is_ready = now.has_passed(gun.ready_at);
                    if !gun_is_ready || !has_ammunition(inventory, &gun.stats) {
                        continue;
                    }
                    let gun = &gun.stats;
                    let target = match previous {
                        Some((other, target)) if other.is_same_turret(gun) => target,
                        // It doesn't matter where they are facing
                        _ => enemies.best_target_in_reach(faction, position, Vec2::Y, gun, wars),
                    };
                    previous = Some((gun, target));
                    if let Some(target) = target {
                        shots.borrow_local_mut().push(Shot {
                            shooter: TypedEntity::Station(entity.into()),
                            shooter_id: ShooterId::Station(station.id),
                            gun: index,
                            target: target.into(),
                        });
                    }
                }
            },
        );

        let mut result = Vec::new();
        shots.drain_into(&mut result);
        result.sort_unstable_by_key(|x| (x.shooter_id, x.gun));
        result
    }

    /// Returns None unless it's possible to fire at them, as long as they are close enough.
    fn way_to_enemy(
        &self,
        owner: &Owner,
        position: &SectorPosition,
        target: TypedEntity,
        wars: &Wars,
    ) -> Option<Vec2> {
        let ship = self.everyone.get(target.into());
        let ship = ship.map(|(_, _, owner, position, _)| (owner, position));
        let (other, target) = ship.or_else(|_| self.stations.get(target.into())).ok()?;
        let is_possible = target.sector == position.sector
            && wars.are_enemies(owner.faction_id, other.faction_id);
        is_possible.then(|| target.local_position - position.local_position)
    }
}
