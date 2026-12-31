//! Guns fire at whoever is an enemy, in range, and inside of their arc. The damage is done right away.
//!
//! This doesn't depend on what the ship is doing. Its tasks only decide where it goes.

use bevy::app::{App, FixedUpdate, Plugin};
use bevy::ecs::entity::EntityHashMap;
use bevy::ecs::system::SystemParam;
use bevy::math::Vec2;
use bevy::prelude::{
    Entity, IntoScheduleConfigs, MessageWriter, ParamSet, Query, Res, With, Without,
};
use bevy::utils::Parallel;
use common::combat;
use common::commands::DestroyShipCommand;
use common::components::ship_task::ShipTask;
use common::components::{Guns, Health, InSector, IsDocked, Owner, Rotation, Ship};
use common::events::ShotWasFiredEvent;
use common::session_data::Wars;
use common::session_data::ship_configs::GunStats;
use common::simulation_time::{CurrentSimulationTimestamp, SimulationTime};
use common::system_sets::SimulationSystems;
use common::types::persistent_entity_id::{
    ComponentWithPersistentId, PersistentFactionId, PersistentShipId,
};
use common::types::sector_position::SectorPosition;
use common::types::ship_tasks::Attack;
use economy::Inventory;
use game_data::{AMMUNITION_ITEM_ID, ItemManifest};
use std::collections::BTreeMap;

pub struct CombatPlugin;
impl Plugin for CombatPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<ShotWasFiredEvent>();
        app.add_message::<DestroyShipCommand>();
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

/// Somebody who might get shot at.
struct Target {
    id: PersistentShipId,
    entity: Entity,
    position: Vec2,
    health: Health,
}

/// Everyone who is able to fight, grouped by sector and faction.
type Targets = EntityHashMap<BTreeMap<PersistentFactionId, Vec<Target>>>;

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
        Query<(&mut Health, &SectorPosition)>,
    )>,
    wars: Res<Wars>,
    simulation_time: Res<SimulationTime>,
    items: Res<ItemManifest>,
    mut shot_writer: MessageWriter<ShotWasFiredEvent>,
    mut destroy_writer: MessageWriter<DestroyShipCommand>,
) {
    let now = simulation_time.now();

    for shot in queries.p0().choose_shots(&wars, now) {
        let mut targets = queries.p2();
        let Ok((health, position)) = targets.get_mut(shot.target) else {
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
        }
        gun.ready_at = now.add_milliseconds(stats.cooldown);

        let mut targets = queries.p2();
        let Ok((mut health, _)) = targets.get_mut(shot.target) else {
            continue;
        };
        health.take_hit(&stats, now);
        if health.is_destroyed() {
            destroy_writer.write(DestroyShipCommand {
                ship: shot.target.into(),
            });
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
        let targets = self.find_targets();
        let mut shots = Parallel::<Vec<Shot>>::default();

        self.armed.par_iter().for_each(
            |(entity, ship, owner, position, rotation, guns, inventory, attack)| {
                let Some(factions) = targets.get(&Entity::from(position.sector)) else {
                    return;
                };
                let enemies = || {
                    let factions = factions.iter();
                    factions
                        .filter(|(faction, _)| wars.are_enemies(owner.faction_id, **faction))
                        .flat_map(|(_, targets)| targets)
                };
                if enemies().next().is_none() {
                    return;
                }

                let forward = rotation.forward().as_vec2();
                let main_target = attack.map(|x| Entity::from(x.target));
                for (index, gun) in guns.iter().enumerate() {
                    let gun_is_ready = now.has_passed(gun.ready_at);
                    if !gun_is_ready || !has_ammunition(inventory, &gun.stats) {
                        continue;
                    }
                    let gun = &gun.stats;
                    let in_reach = enemies().filter_map(|target| {
                        let delta = target.position - position.local_position;
                        (gun.reaches(forward, delta)).then(|| (target, delta.length()))
                    });
                    // Whoever flies the ship has aimed at somebody. Turrets decide on their own.
                    let is_main_target =
                        |x: &Target| gun.arc.is_some() && Some(x.entity) == main_target;
                    let target = in_reach
                        .map(|(target, distance)| {
                            let rating =
                                combat::attractiveness([gun], &target.health, distance, now);
                            (target, rating)
                        })
                        .max_by(|(a, rating_of_a), (b, rating_of_b)| {
                            (is_main_target(a).cmp(&is_main_target(b)))
                                .then_with(|| rating_of_a.total_cmp(rating_of_b))
                                .then_with(|| b.id.cmp(&a.id))
                        });
                    if let Some((target, _)) = target {
                        shots.borrow_local_mut().push(Shot {
                            shooter: entity,
                            shooter_id: ship.id(),
                            gun: index,
                            target: target.entity,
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

    fn find_targets(&self) -> Targets {
        let mut result = Targets::default();
        for (entity, ship, owner, position, health) in &self.everyone {
            let sector = result.entry(position.sector.into()).or_default();
            sector.entry(owner.faction_id).or_default().push(Target {
                id: ship.id(),
                entity,
                position: position.local_position,
                health: health.clone(),
            });
        }
        // Everyone in there is on the same side
        result.retain(|_, factions| factions.len() > 1);
        result
    }
}
