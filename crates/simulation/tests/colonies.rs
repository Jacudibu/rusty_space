//! Settling on planets.

mod helpers;

use bevy::prelude::{App, Entity, Vec2, With};
use common::commands::TaskInsertionMode;
use common::components::celestials::{Celestial, Planet};
use common::components::{
    ConstructionSite, ConstructionSiteStatus, DockingBay, FoundingDeadline, HasColony, IsDocked,
    OnPlanet, SelectableEntity, Ship, Station, StationExtensions,
};
use common::constants::{COLONY_FOUNDING_TIMEOUT, TICKS_PER_SECOND};
use common::session_data::ship_configs::{
    MOCK_CONSTRUCTION_SHIP_CONFIG_ID, MOCK_TRANSPORT_SHIP_CONFIG_ID,
};
use common::simulation_time::SimulationTimestamp;
use common::types::celestial_mass::{CelestialMass, SolarMass};
use common::types::entity_id_map::{ConstructionSiteIdMap, StationIdMap};
use common::types::entity_wrappers::{ConstructionSiteEntity, StationEntity};
use common::types::persistent_entity_id::{ComponentWithPersistentId, PersistentFactionId};
use common::types::ship_tasks::{Construct, ExchangeWares, TransferItems};
use economy::{BuyOrders, ExchangeWareData, Inventory, TradeOrder};
use game_data::{IRON_ORE_ITEM_ID, ItemId, SPACEPORT_ID};
use helpers::*;
use persistence::data::{CelestialKindSaveData, ShipBehaviorSaveData};
use player_commands::{IssuedPlayerCommand, PlayerCommand, RequestedTask};
use rstest::rstest;
use universe_builder::celestial_builder::SectorCelestialBuilder;

const TIMEOUT: usize = COLONY_FOUNDING_TIMEOUT as usize / 1000 * TICKS_PER_SECOND as usize;
const SUPERALLOY: ItemId = ItemId::from_name("superalloy_item");

/// There's a planet that's still free, a construction ship and a transporter.
struct TestUniverse {
    app: App,
    faction: PersistentFactionId,
    planet: Entity,
}

impl TestUniverse {
    fn new() -> Self {
        let mut universe = create_test_app();
        let faction = PersistentFactionId::next();
        let star = SectorCelestialBuilder::new(CelestialKindSaveData::Star, Vec2::ZERO);
        let ores = vec![IRON_ORE_ITEM_ID];
        let planet = CelestialKindSaveData::Terrestrial { ores };
        universe
            .sectors
            .add(LEFT_SECTOR)
            .with_owner(faction)
            // Nobody delivers any new ones
            .with_energy_cells(1_000)
            .with_celestial(
                star.with_mass(CelestialMass::SolarMass(SolarMass::from_solar_mass(1, 0))),
            )
            .with_celestial(SectorCelestialBuilder::new(planet, Vec2::new(0.0, 200.0)));
        for (config, name) in [
            (MOCK_CONSTRUCTION_SHIP_CONFIG_ID, "Builder"),
            (MOCK_TRANSPORT_SHIP_CONFIG_ID, "Transporter"),
        ] {
            let behavior = ShipBehaviorSaveData::HoldPosition;
            let position = left(0.0, 100.0);
            universe
                .ships
                .add(config, position, 0.0, name, behavior, faction);
        }

        let mut app = universe.build();
        let planet = single::<Planet>(&mut app);
        Self {
            app,
            faction,
            planet,
        }
    }

    fn found_colony(&mut self) {
        let planet = get::<Celestial>(&self.app, self.planet).id;
        self.app.world_mut().write_message(IssuedPlayerCommand {
            faction: self.faction,
            command: PlayerCommand::FoundColony { planet },
        });
        run_ticks(&mut self.app, 1);
    }

    fn colony(&self) -> Option<Entity> {
        let colony = self.app.world().get::<HasColony>(self.planet);
        colony.map(|x| x.colony().into())
    }

    fn site(&self) -> Entity {
        let station = get::<Station>(&self.app, self.colony().unwrap());
        station.construction_site.unwrap().into()
    }

    fn deadline(&self) -> SimulationTimestamp {
        let deadline = get::<FoundingDeadline>(&self.app, self.site());
        deadline.construction.unwrap()
    }

    /// Delivers a part of everything that's still missing.
    fn deliver(&mut self, percentage: u32) {
        let site = self.site();
        let orders = get::<BuyOrders>(&self.app, site).orders().iter();
        let missing: Vec<_> = orders.map(|(item, x)| (*item, x.amount)).collect();
        for (item, amount) in missing {
            give(&mut self.app, site, item, amount * percentage / 100);
        }
    }

    fn send_builder(&mut self) {
        let builder = find_by_name(&mut self.app, "Builder");
        let target = self.site().into();
        let task = Construct { target };
        command(&mut self.app, builder, task, TaskInsertionMode::Append);
    }

    fn assert_is_free(&mut self) {
        assert_eq!(None, self.colony());
        let app = &mut self.app;
        assert_eq!(0, count::<With<Station>>(app));
        assert_eq!(0, count::<IsConstructionSite>(app));
        assert_eq!(
            0,
            app.world().resource::<StationIdMap>().id_to_entity().len()
        );
        let sites = app.world().resource::<ConstructionSiteIdMap>();
        assert_eq!(0, sites.id_to_entity().len());
    }
}

#[test]
fn colonies_start_with_a_spaceport() {
    let mut universe = TestUniverse::new();
    universe.found_colony();
    let colony = universe.colony().unwrap();
    assert_eq!(
        Entity::from(get::<OnPlanet>(&universe.app, colony).planet()),
        universe.planet
    );
    // Players click on the planet instead
    assert!(
        universe
            .app
            .world()
            .get::<SelectableEntity>(colony)
            .is_none()
    );
    assert!(universe.app.world().get::<DockingBay>(colony).is_none());

    universe.deliver(100);
    universe.send_builder();
    run_until(
        &mut universe.app,
        5000,
        "the spaceport to be built",
        |app| get::<Station>(app, colony).construction_site.is_none(),
    );
    run_ticks(&mut universe.app, 1);

    let extensions = get::<StationExtensions>(&universe.app, colony);
    assert_eq!(Some(&1), extensions.buildings.get(&SPACEPORT_ID));
    assert!(get::<DockingBay>(&universe.app, colony).capacity > 0);
    let capacity = get::<Inventory>(&universe.app, colony).capacity();
    assert!(capacity > 0);

    // There's no hurry anymore, and it's still exactly where the planet is
    run_ticks(&mut universe.app, TIMEOUT + 10);
    assert_eq!(Some(colony), universe.colony());
    let planet = position_of(&universe.app, universe.planet);
    assert_eq!(planet, position_of(&universe.app, colony));

    // Ships are able to land there
    let transporter = find_by_name(&mut universe.app, "Transporter");
    give(&mut universe.app, transporter, IRON_ORE_ITEM_ID, 5);
    let colony = StationEntity::from(colony);
    let task = ExchangeWares::new(colony.into(), ExchangeWareData::Sell(IRON_ORE_ITEM_ID, 5));
    command(
        &mut universe.app,
        transporter,
        task,
        TaskInsertionMode::Append,
    );
    run_until(&mut universe.app, 2000, "the ore to be delivered", |app| {
        stored(app, colony.into(), IRON_ORE_ITEM_ID) == 5
    });
}

/// Otherwise, it would be possible to reserve planets forever.
#[rstest]
#[case::nothing(0)]
#[case::some_materials(10)]
#[case::all_materials(100)]
fn planets_are_free_again_if_nobody_builds_anything(#[case] delivered: u32) {
    let mut universe = TestUniverse::new();
    universe.found_colony();
    run_ticks(&mut universe.app, TIMEOUT - 20);
    universe.deliver(delivered);
    run_ticks(&mut universe.app, 10);
    assert!(universe.colony().is_some());
    run_ticks(&mut universe.app, 20);
    universe.assert_is_free();

    // Everyone gets another chance
    universe.found_colony();
    assert!(universe.colony().is_some());
}

#[test]
fn building_something_starts_the_deadline_again() {
    let mut universe = TestUniverse::new();
    universe.found_colony();
    let start = universe.deadline();
    run_ticks(&mut universe.app, 100);
    assert_eq!(start, universe.deadline());

    universe.deliver(50);
    universe.send_builder();
    let site = universe.site();
    run_until(&mut universe.app, 2500, "materials to run out", |app| {
        let site = get::<ConstructionSite>(app, site);
        matches!(site.status, ConstructionSiteStatus::MissingMaterials(_))
    });
    let latest = universe.deadline();
    assert!(latest > start);

    run_ticks(&mut universe.app, 100);
    assert_eq!(latest, universe.deadline());
    universe.deliver(100);
    run_ticks(&mut universe.app, 10);
    assert!(universe.deadline() > latest);
}

/// There's nowhere to land yet.
#[test]
fn the_first_spaceport_is_supplied_from_orbit() {
    let mut universe = TestUniverse::new();
    universe.found_colony();
    let site = universe.site();
    let app = &mut universe.app;
    let ship = find_by_name(app, "Transporter");
    give(app, ship, SUPERALLOY, 5);
    let issued_command = IssuedPlayerCommand {
        faction: universe.faction,
        command: PlayerCommand::GiveTask {
            ships: vec![get::<Ship>(app, ship).id()],
            task: RequestedTask::ExchangeWares {
                target: get::<ConstructionSite>(app, site).id.into(),
                data: ExchangeWareData::Sell(SUPERALLOY, 5),
            },
            insertion_mode: TaskInsertionMode::Append,
        },
    };
    app.world_mut().write_message(issued_command);
    run_until(app, 2000, "the materials to be delivered", |app| {
        assert!(app.world().get::<IsDocked>(ship).is_none());
        stored(app, site, SUPERALLOY) == 5
    });
}

#[test]
fn ships_keep_their_cargo_if_the_construction_site_disappears() {
    let mut universe = TestUniverse::new();
    universe.found_colony();
    let site = ConstructionSiteEntity::from(universe.site());
    universe.send_builder();
    let transporter = find_by_name(&mut universe.app, "Transporter");
    run_ticks(&mut universe.app, TIMEOUT - 20);

    give(&mut universe.app, transporter, SUPERALLOY, 5);
    let task = TransferItems::new(site.into(), ExchangeWareData::Sell(SUPERALLOY, 5));
    command(
        &mut universe.app,
        transporter,
        task,
        TaskInsertionMode::Append,
    );
    run_ticks(&mut universe.app, 30);
    universe.assert_is_free();

    let builder = find_by_name(&mut universe.app, "Builder");
    run_until(&mut universe.app, 1000, "the ships to notice", |app| {
        is_idle(app, transporter) && is_idle(app, builder)
    });
    assert_eq!(5, stored(&universe.app, transporter, SUPERALLOY));
    assert_eq!(
        0,
        get::<Inventory>(&universe.app, transporter)
            .get(&SUPERALLOY)
            .unwrap()
            .planned_selling
    );
    assert!(universe.app.world().get::<IsDocked>(transporter).is_none());
}

#[test]
fn only_one_faction_can_settle_on_a_planet() {
    let mut universe = TestUniverse::new();
    let planet = get::<Celestial>(&universe.app, universe.planet).id;
    let messages = [universe.faction; 2].map(|faction| IssuedPlayerCommand {
        faction,
        command: PlayerCommand::FoundColony { planet },
    });
    universe.app.world_mut().write_message_batch(messages);
    run_ticks(&mut universe.app, 1);
    assert_eq!(1, count::<With<Station>>(&mut universe.app));

    universe.found_colony();
    assert_eq!(1, count::<With<Station>>(&mut universe.app));
}
