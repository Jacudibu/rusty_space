//! Ships of two factions which are at war with each other.

use bevy::math::Vec2;
use bevy::prelude::{App, Entity, With};
use common::commands::TaskInsertionMode;
use common::components::task_kind::TaskKind;
use common::components::{
    CargoCrate, Guns, Health, IsDocked, Owner, Rotation, Ship, Station, Wreck,
};
use common::session_data::{ShipConfigId, Wars};
use common::simulation_time::SimulationTime;
use common::types::entity_wrappers::TypedEntity;
use common::types::local_hex_position::LocalHexPosition;
use common::types::persistent_entity_id::PersistentFactionId;
use common::types::ship_tasks::Attack;
use game_data::AMMUNITION_ITEM_ID;
use persistence::data::ShipBehaviorSaveData;
use persistence::data::ShipBehaviorSaveData::{Guard, HoldPosition};
use rstest::rstest;
use ship_ai::{CancelTaskCommand, ShipAiPlugin};
use simulation::plugin::SimulationPlugin;
use std::f32::consts::FRAC_PI_2;
use test_utils::helpers::*;
use test_utils::test_app::{TestApp, add_ship_template};

const FIGHTER: &[&str] = &["fighter", "kinetic_gun", "kinetic_gun", "shield_generator"];
const FRIGATE: &[&str] = &[
    "frigate",
    "beam",
    "kinetic_gun",
    "kinetic_gun",
    "shield_generator",
    "armor_plating",
];
const DESTROYER: &[&str] = &[
    "destroyer",
    "missile_launcher",
    "missile_launcher",
    "beam",
    "beam",
    "kinetic_gun",
    "kinetic_gun",
    "shield_generator",
    "shield_generator",
    "armor_plating",
    "armor_plating",
];
/// A single gun that fires forward, and nothing else.
const PEA_SHOOTER: &[&str] = &["fighter", "pea_shooter"];
const KINETIC: &[&str] = &["fighter", "kinetic_gun"];
const BEAM: &[&str] = &["fighter", "beam"];
const UNARMED: &[&str] = &["fighter"];

/// How far both sides are away from each other, unless something else matters more. That's out of range for everyone.
const DISTANCE: f32 = 1_200.0;

struct War {
    universe: TestApp,
    factions: [PersistentFactionId; 2],
}

impl War {
    fn new() -> Self {
        let mut universe = TestApp::default().with_one_tick_per_update();
        universe.add_plugins((SimulationPlugin, ShipAiPlugin));
        universe.sectors.add(LEFT_SECTOR);
        universe.sectors.add(RIGHT_SECTOR);
        let gates = &mut universe.gate_pairs;
        gates.add(left(0.0, 500.0), right(0.0, 500.0));
        Self {
            universe,
            factions: [(); 2].map(|_| PersistentFactionId::next()),
        }
    }

    /// Those of the first faction are on the left, and all of them face each other. They are called "Us 0" and "Them 0".
    fn with(
        mut self,
        faction: usize,
        amount: usize,
        ship: &'static [&str],
        behavior: ShipBehaviorSaveData,
        distance: f32,
    ) -> Self {
        let side = [-1.0, 1.0][faction];
        for i in 0..amount {
            let y = (i as f32 - (amount - 1) as f32 / 2.0) * 20.0;
            let name = format!("{} {i}", ["Us", "Them"][faction]);
            let position = left(side * distance / 2.0, y);
            self.add(&name, faction, ship, behavior, position, side * FRAC_PI_2);
        }
        self
    }

    fn add(
        &mut self,
        name: &str,
        faction: usize,
        ship: &'static [&str],
        behavior: ShipBehaviorSaveData,
        position: LocalHexPosition,
        rotation: f32,
    ) {
        let owner = self.factions[faction];
        let id = ShipConfigId::from_name(&ship.join(" "));
        let ammunition = match ship[0] {
            "destroyer" => 2_400,
            "frigate" => 300,
            _ => 100,
        };
        let ships = &mut self.universe.ships;
        let new_ship = ships.add(id, position, rotation, name, behavior, owner);
        new_ship.inventory.items = vec![(AMMUNITION_ITEM_ID, ammunition)];
        self.universe = std::mem::take(&mut self.universe)
            .with_setup(move |app| add_ship_template(app, id, owner, ship, ammunition));
    }

    fn build(self) -> App {
        let [a, b] = self.factions;
        let mut app = self.build_in_peace();
        app.world_mut().resource_mut::<Wars>().start(a, b);
        app
    }

    fn build_in_peace(self) -> App {
        self.universe.build()
    }
}

/// Two ships that don't move on their own, close to each other.
fn create_duel(ours: &'static [&str], theirs: &'static [&str], distance: f32) -> War {
    let war = War::new().with(0, 1, ours, HoldPosition, distance);
    war.with(1, 1, theirs, HoldPosition, distance)
}

fn us_and_them(app: &mut App) -> [Entity; 2] {
    ["Us 0", "Them 0"].map(|x| find_by_name(app, x))
}

fn survivors(app: &mut App, faction: PersistentFactionId) -> usize {
    let mut ships = app.world_mut().query_filtered::<&Owner, With<Ship>>();
    let ships = ships.iter(app.world());
    ships.filter(|x| x.faction_id == faction).count()
}

/// How much damage has been done to its shield and hull.
fn damage_to(app: &App, ship: Entity) -> u32 {
    let now = app.world().resource::<SimulationTime>().now();
    let health = get::<Health>(app, ship);
    health.max_hull() - health.hull() + health.max_shield() - health.shield(now)
}

fn attack(app: &mut App, ship: Entity, target: Entity, pursue: bool) {
    let target = match app.world().get::<Station>(target) {
        Some(_) => TypedEntity::Station(target.into()),
        None => TypedEntity::Ship(target.into()),
    };
    let task = Attack { target, pursue };
    command(app, ship, task, TaskInsertionMode::Append);
}

fn is_attacking(app: &App, ship: Entity) -> bool {
    matches!(active_task(app, ship), Some(TaskKind::Attack { .. }))
}

fn cancel_task(app: &mut App, ship: Entity, position: usize) {
    let task = task_id(app, ship, position).unwrap();
    let entity = ship.into();
    app.world_mut()
        .write_message(CancelTaskCommand { entity, task });
}

/// Both fleets need about the same amount of materials.
#[rstest]
#[case::fighters_beat_destroyers(32, FIGHTER, 2, DESTROYER)]
#[case::destroyers_beat_frigates(2, DESTROYER, 8, FRIGATE)]
#[case::frigates_beat_fighters(8, FRIGATE, 32, FIGHTER)]
fn every_hull_is_good_against_another_one(
    #[case] winners: usize,
    #[case] winner: &'static [&str],
    #[case] losers: usize,
    #[case] loser: &'static [&str],
) {
    let war = War::new().with(0, winners, winner, Guard, DISTANCE);
    let war = war.with(1, losers, loser, Guard, DISTANCE);
    let [us, them] = war.factions;
    let mut app = war.build();
    run_until(&mut app, 3_000, "the end of the fight", |app| {
        survivors(app, us) == 0 || survivors(app, them) == 0
    });
    assert!(survivors(&mut app, us) > 0);
}

#[test]
fn nobody_fires_without_a_war() {
    let war = War::new().with(0, 1, FRIGATE, Guard, 200.0);
    let mut app = war.with(1, 1, FRIGATE, Guard, 200.0).build_in_peace();
    let ships = us_and_them(&mut app);
    run_ticks(&mut app, 100);
    for ship in ships {
        assert_eq!(0, damage_to(&app, ship));
        assert!(is_idle(&app, ship));
    }
}

#[rstest]
#[case::in_front(100.0, 0.0, true)]
#[case::still_inside_of_the_arc(100.0, 15.0, true)]
#[case::next_to_it(0.0, 100.0, false)]
#[case::behind_it(-100.0, 0.0, false)]
#[case::too_far_away(2_000.0, 0.0, false)]
fn guns_only_reach_what_is_in_front_of_them(#[case] x: f32, #[case] y: f32, #[case] is_hit: bool) {
    let mut war = War::new();
    let position = left(-500.0, 0.0);
    war.add("Us 0", 0, PEA_SHOOTER, HoldPosition, position, -FRAC_PI_2);
    let position = left(-500.0 + x, y);
    war.add("Them 0", 1, UNARMED, HoldPosition, position, 0.0);
    let mut app = war.build();
    let [us, them] = us_and_them(&mut app);
    assert!(get::<Rotation>(&app, us).forward().x > 0.99);
    run_ticks(&mut app, 50);
    assert_eq!(is_hit, damage_to(&app, them) > 0);
}

/// Ships fight for a while before they need any new ammunition.
#[test]
fn guns_need_ammunition() {
    let mut app = create_duel(FIGHTER, FRIGATE, 100.0).build();
    let [us, them] = us_and_them(&mut app);
    // Nothing should happen to them until they have used up everything
    app.world_mut().entity_mut(them).remove::<Guns>();
    run_ticks(&mut app, 50);
    let left = stored(&app, us, AMMUNITION_ITEM_ID);
    assert!((1..100).contains(&left), "{left}");

    run_until(&mut app, 2_000, "the last shot", |app| {
        stored(app, us, AMMUNITION_ITEM_ID) == 0
    });
    let hull = get::<Health>(&app, them).hull();
    run_ticks(&mut app, 50);
    assert_eq!(hull, get::<Health>(&app, them).hull());

    // Turning around and getting closer would be pointless now
    attack(&mut app, us, them, true);
    run_ticks(&mut app, 3);
    assert!(is_idle(&app, us));
}

#[test]
fn beams_work_without_ammunition() {
    let mut app = create_duel(BEAM, UNARMED, 100.0).build();
    let [us, them] = us_and_them(&mut app);
    run_ticks(&mut app, 50);
    assert!(damage_to(&app, them) > 0);
    assert_eq!(100, stored(&app, us, AMMUNITION_ITEM_ID));
}

#[test]
fn pea_shooters_are_far_worse_than_real_guns() {
    let [bad, good] = [PEA_SHOOTER, KINETIC].map(|ship| {
        let mut app = create_duel(ship, UNARMED, 100.0).build();
        let [_, them] = us_and_them(&mut app);
        run_ticks(&mut app, 50);
        damage_to(&app, them)
    });
    assert!(bad > 0 && bad * 5 <= good, "{bad} is too close to {good}");
}

#[test]
fn docked_ships_are_safe() {
    let mut app = create_duel(PEA_SHOOTER, PEA_SHOOTER, 100.0).build();
    let [us, them] = us_and_them(&mut app);
    // It only matters that it's somewhere else
    let dock = IsDocked::new(TypedEntity::Ship(us.into()));
    app.world_mut().entity_mut(them).insert(dock);
    attack(&mut app, us, them, true);
    run_ticks(&mut app, 50);
    assert_eq!([0, 0], [us, them].map(|x| damage_to(&app, x)));
    assert!(is_idle(&app, us));
}

#[test]
fn destroyed_ships_leave_something_behind() {
    let mut app = create_duel(KINETIC, UNARMED, 100.0).build();
    let [us, _] = us_and_them(&mut app);
    run_until(&mut app, 1_000, "the end of the fight", |app| {
        count::<With<Ship>>(app) == 1
    });
    assert!(app.world().get_entity(us).is_ok());
    run_ticks(&mut app, 2);
    // Which one depends on the id of the ship, and that's a different one whenever other tests run at the same time
    let crates = count::<With<CargoCrate>>(&mut app);
    let wrecks = count::<With<Wreck>>(&mut app);
    assert_eq!(1, crates + wrecks);
}

/// It's the closest one, and the only one that could shoot back. But the other one is what the player has asked for.
#[test]
fn forward_guns_fire_at_the_target_of_the_ship() {
    let mut war = War::new().with(0, 1, KINETIC, HoldPosition, 200.0);
    war.add("Close", 1, UNARMED, HoldPosition, left(-50.0, 0.0), 0.0);
    war.add("Far", 1, UNARMED, HoldPosition, left(20.0, 0.0), 0.0);
    let mut app = war.build();
    let [us, close, far] = ["Us 0", "Close", "Far"].map(|x| find_by_name(&mut app, x));
    attack(&mut app, us, far, false);
    run_until(&mut app, 200, "a hit", |app| damage_to(app, far) > 0);
    let damage = damage_to(&app, close);
    run_ticks(&mut app, 30);
    assert_eq!(damage, damage_to(&app, close));
}

#[test]
fn guards_attack_enemies_inside_their_sector() {
    let mut war = War::new().with(0, 1, FIGHTER, Guard, DISTANCE);
    war.add("Elsewhere", 1, UNARMED, HoldPosition, right(0.0, 0.0), 0.0);
    let position = left(-DISTANCE / 2.0 - 50.0, 0.0);
    war.add("Friend", 0, UNARMED, HoldPosition, position, 0.0);
    let mut app = war.with(1, 1, UNARMED, HoldPosition, DISTANCE).build();
    let [us, them] = us_and_them(&mut app);
    run_until(&mut app, 100, "an attack", |app| is_attacking(app, us));
    run_until(&mut app, 2_000, "a hit", |app| damage_to(app, them) > 0);
    run_until(&mut app, 2_000, "the end of the fight", |app| {
        app.world().get_entity(them).is_err()
    });

    // Nobody left, and the other sector is none of their business
    run_ticks(&mut app, 50);
    assert!(is_idle(&app, us));
    assert_eq!(find_sector(&mut app, LEFT_SECTOR), sector_of(&app, us));
    for name in ["Elsewhere", "Friend"] {
        let ship = find_by_name(&mut app, name);
        assert_eq!(0, damage_to(&app, ship));
    }
}

#[test]
fn unarmed_ships_do_not_attack_anyone() {
    let mut app = create_duel(UNARMED, UNARMED, 100.0).build();
    let [us, them] = us_and_them(&mut app);
    attack(&mut app, us, them, true);
    run_ticks(&mut app, 3);
    assert!(is_idle(&app, us));
}

#[test]
fn nobody_attacks_ships_they_are_not_at_war_with() {
    let mut app = create_duel(FIGHTER, UNARMED, 100.0).build_in_peace();
    let [us, them] = us_and_them(&mut app);
    attack(&mut app, us, them, true);
    run_ticks(&mut app, 3);
    assert!(is_idle(&app, us));
}

#[test]
fn attacks_can_be_cancelled() {
    let war = War::new().with(0, 1, FIGHTER, HoldPosition, DISTANCE);
    let mut app = war.with(1, 2, UNARMED, HoldPosition, DISTANCE).build();
    let [us, first] = us_and_them(&mut app);
    let second = find_by_name(&mut app, "Them 1");
    for target in [first, second] {
        attack(&mut app, us, target, true);
    }
    run_ticks(&mut app, 10);
    assert!(is_attacking(&app, us));
    assert!(task_id(&app, us, 1).is_some());

    cancel_task(&mut app, us, 1);
    run_ticks(&mut app, 2);
    assert!(is_attacking(&app, us));
    assert_eq!(None, task_id(&app, us, 1));

    cancel_task(&mut app, us, 0);
    run_ticks(&mut app, 2);
    assert!(is_idle(&app, us));
    let position = position_of(&app, us);
    run_ticks(&mut app, 100);
    // They need a moment until they've stopped
    assert!(distance(&app, us, position) < 100.0);
    assert_eq!(0, damage_to(&app, first));
}

#[test]
fn ships_continue_once_their_target_is_destroyed() {
    let war = War::new().with(0, 1, FIGHTER, HoldPosition, 200.0);
    let mut app = war.with(1, 2, UNARMED, HoldPosition, 200.0).build();
    let [us, first] = us_and_them(&mut app);
    let second = find_by_name(&mut app, "Them 1");
    for target in [first, second] {
        attack(&mut app, us, target, true);
    }
    run_until(&mut app, 3_000, "the end of the fight", |app| {
        count::<With<Ship>>(app) == 1
    });
    run_ticks(&mut app, 2);
    assert!(is_idle(&app, us));
}

/// Only the orders of players are worth it to leave the sector.
#[rstest]
#[case::order(true)]
#[case::own_decision(false)]
fn some_ships_pursue_their_target(#[case] pursue: bool) {
    let war = War::new().with(0, 1, FIGHTER, HoldPosition, DISTANCE);
    let mut app = war.with(1, 1, UNARMED, HoldPosition, DISTANCE).build();
    let [us, them] = us_and_them(&mut app);
    attack(&mut app, us, them, pursue);
    run_ticks(&mut app, 2);
    let right_sector = find_sector(&mut app, RIGHT_SECTOR);
    let escape = move_to(right_sector, Vec2::ZERO);
    command(&mut app, them, escape, TaskInsertionMode::Append);
    run_until(&mut app, 3_000, "the escape", |app| {
        sector_of(app, them) == right_sector
    });
    run_ticks(&mut app, 5);
    assert_eq!(pursue, !is_idle(&app, us));
    if pursue {
        run_until(&mut app, 3_000, "the end of the fight", |app| {
            count::<With<Ship>>(app) == 1
        });
        assert_eq!(right_sector, sector_of(&app, us));
    }
}
