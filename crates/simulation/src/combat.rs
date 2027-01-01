//! Guns fire at whoever is an enemy, in range, and inside of their arc. The damage is done right away.
//!
//! This doesn't depend on what the ship is doing. Its tasks only decide where it goes.

use bevy::app::{App, FixedUpdate, Plugin};
use bevy::ecs::system::SystemParam;
use bevy::math::Vec2;
use bevy::prelude::{
    Entity, Has, IntoScheduleConfigs, MessageWriter, ParamSet, Query, Res, With, Without,
};
use bevy::utils::Parallel;
use common::commands::{DestroyShipCommand, DestroyStationCommand};
use common::components::ship_task::ShipTask;
use common::components::{Guns, Health, InSector, IsDocked, Owner, Rotation, Ship, Station};
use common::enemy_search::EnemySearch;
use common::events::{ShipIsInTroubleEvent, ShotWasFiredEvent, Trouble};
use common::session_data::Wars;
use common::session_data::ship_configs::GunStats;
use common::simulation_time::{CurrentSimulationTimestamp, SimulationTime};
use common::system_sets::SimulationSystems;
use common::types::entity_wrappers::TypedEntity;
use common::types::persistent_entity_id::{ComponentWithPersistentId, PersistentShipId};
use common::types::sector_position::SectorPosition;
use common::types::ship_tasks::Attack;
use economy::Inventory;
use game_data::{AMMUNITION_ITEM_ID, ItemManifest};

pub struct CombatPlugin;
impl Plugin for CombatPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<ShotWasFiredEvent>();
        app.add_message::<ShipIsInTroubleEvent>();
        app.add_message::<DestroyShipCommand>();
        app.add_message::<DestroyStationCommand>();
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

struct Shot {
    shooter: Entity,
    shooter_id: PersistentShipId,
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
    /// These are only attacked if somebody has asked for that, so nobody destroys them by accident.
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
}

/// At first, everyone picks their targets at the same time. After that, all shots are fired one after another.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn fire_guns(
    mut queries: ParamSet<(
        Combatants,
        Query<(&mut Guns, &mut Inventory)>,
        Query<(&mut Health, &SectorPosition, Has<Station>)>,
    )>,
    wars: Res<Wars>,
    simulation_time: Res<SimulationTime>,
    items: Res<ItemManifest>,
    mut shot_writer: MessageWriter<ShotWasFiredEvent>,
    mut trouble_writer: MessageWriter<ShipIsInTroubleEvent>,
    mut destroy_writer: MessageWriter<DestroyShipCommand>,
    mut destroy_station_writer: MessageWriter<DestroyStationCommand>,
) {
    let now = simulation_time.now();

    for shot in queries.p0().choose_shots(&wars, now) {
        let mut targets = queries.p2();
        let Ok((health, position, _)) = targets.get_mut(shot.target) else {
            continue;
        };
        // Somebody else was faster, so this gun picks another target during the next tick.
        if health.is_destroyed() {
            continue;
        }
        let hit_at = *position;

        let mut shooters = queries.p1();
        let Ok((mut guns, mut inventory)) = shooters.get_mut(shot.shooter) else {
            continue;
        };
        let Some(gun) = guns.get_mut(shot.gun) else {
            continue;
        };
        let stats = gun.stats.clone();
        // The other guns of this ship might have used up all of it
        if !has_ammunition(&inventory, &stats) {
            continue;
        }
        if stats.ammunition > 0 {
            inventory.remove_item(AMMUNITION_ITEM_ID, stats.ammunition, &items);
            let remaining = inventory.available_right_now(&AMMUNITION_ITEM_ID);
            if guns.are_out_of_ammunition(remaining) {
                trouble_writer.write(ShipIsInTroubleEvent {
                    ship: shot.shooter.into(),
                    trouble: Trouble::OutOfAmmunition,
                });
            }
        }
        if let Some(gun) = guns.get_mut(shot.gun) {
            gun.ready_at = now.add_milliseconds(stats.cooldown);
        }

        let mut targets = queries.p2();
        let Ok((mut health, _, is_station)) = targets.get_mut(shot.target) else {
            continue;
        };
        let was_under_attack = health.is_under_attack(now);
        let was_badly_damaged = health.is_badly_damaged();
        health.take_hit(&stats, now);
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
                (health.is_badly_damaged() && !was_badly_damaged).then_some(Trouble::BadlyDamaged),
            ];
            let troubles = troubles.into_iter().flatten();
            trouble_writer
                .write_batch(troubles.map(|trouble| ShipIsInTroubleEvent { ship, trouble }));
        }
        shot_writer.write(ShotWasFiredEvent {
            shooter: shot.shooter.into(),
            slot: stats.slot,
            kind: stats.kind,
            size: stats.size,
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
        let enemies = EnemySearch::new(everyone, now);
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
                            shooter: entity,
                            shooter_id: ship.id(),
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
