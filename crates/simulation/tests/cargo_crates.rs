//! Whatever has been dropped stays in space until somebody picks it up.

mod helpers;

use bevy::prelude::{App, Entity, With};
use common::components::{CargoCrate, SectorContents};
use common::constants;
use common::events::CargoWasDroppedEvent;
use common::types::entity_id_map::CargoCrateIdMap;
use common::types::entity_wrappers::TypedEntity;
use common::types::sector_position::SectorPosition;
use common::types::ship_tasks::TransferItems;
use economy::{ExchangeWareData, Inventory, SellOrders, TradeOrder};
use game_data::{IRON_ORE_ITEM_ID as IRON, ItemId, SILICA_ITEM_ID as SILICA};
use helpers::*;
use persistence::data::ShipBehaviorSaveData;
use rstest::rstest;

fn create_app() -> App {
    let mut universe = create_test_app();
    universe.sectors.add(LEFT_SECTOR);
    universe.sectors.add(RIGHT_SECTOR);
    for (i, x) in [-50.0, 50.0].into_iter().enumerate() {
        universe.add_ship(
            common::session_data::ship_configs::MOCK_TRANSPORT_SHIP_CONFIG_ID,
            left(x, 0.0),
            &format!("Ship {i}"),
            ShipBehaviorSaveData::HoldPosition,
        );
    }
    universe.build()
}

fn drop_in(app: &mut App, sector: hexx::Hex, x: f32, items: &[(ItemId, u32)]) {
    let sector = find_sector(app, sector);
    app.world_mut().write_message(CargoWasDroppedEvent {
        position: SectorPosition::new(sector.into(), bevy::prelude::Vec2::new(x, 0.0)),
        items: items.to_vec(),
    });
}

/// Where they are and how much iron is inside, from left to right.
fn crates(app: &mut App) -> Vec<(f32, u32)> {
    let world = app.world_mut();
    let mut crates = world.query_filtered::<(&SectorPosition, &Inventory), With<CargoCrate>>();
    let mut crates: Vec<_> = (crates.iter(world))
        .map(|(x, y)| (x.local_position.x, y.available_right_now(&IRON)))
        .collect();
    crates.sort_by(|a, b| a.0.total_cmp(&b.0));
    crates
}

/// Dropping something every now and then shouldn't fill the entire sector with crates.
#[rstest]
fn cargo_ends_up_in_the_closest_crate(#[values(true, false)] is_same_tick: bool) {
    const CLOSE: f32 = constants::CARGO_CRATE_MERGE_DISTANCE - 1.0;
    let mut app = create_app();
    for (x, amount) in [(0.0, 1), (40.0, 2), (-CLOSE, 4), (25.0, 8), (100.0, 16)] {
        drop_in(&mut app, LEFT_SECTOR, x, &[(IRON, amount)]);
        if !is_same_tick {
            app.update();
        }
    }
    // It's the same position, but in another sector
    drop_in(&mut app, RIGHT_SECTOR, 0.0, &[(IRON, 32)]);
    app.update();

    let mut expected = vec![(0.0, 5), (0.0, 32), (40.0, 10), (100.0, 16)];
    let mut actual = crates(&mut app);
    actual.sort_by(|a, b| a.partial_cmp(b).unwrap());
    expected.sort_by(|a, b| a.partial_cmp(b).unwrap());
    assert_eq!(expected, actual);
}

#[test]
fn everything_inside_is_for_free() {
    let mut app = create_app();
    drop_in(&mut app, LEFT_SECTOR, 0.0, &[(IRON, 3)]);
    app.update();
    drop_in(&mut app, LEFT_SECTOR, 0.0, &[(IRON, 2), (SILICA, 1)]);
    app.update();

    let cargo_crate = single::<CargoCrate>(&mut app);
    let orders = get::<SellOrders>(&app, cargo_crate).orders();
    for (item, amount) in [(IRON, 5), (SILICA, 1)] {
        assert_eq!((amount, 0), (orders[&item].amount, orders[&item].price));
    }
}

fn transfer(app: &mut App, ship: Entity, cargo_crate: Entity, data: ExchangeWareData) {
    let target = TypedEntity::CargoCrate(cargo_crate.into());
    let task = TransferItems::new(target, data);
    command(app, ship, task, common::commands::TaskInsertionMode::Append);
    app.update();
}

#[test]
fn crates_disappear_once_they_are_empty() {
    let mut app = create_app();
    let [ship, other_ship] = ["Ship 0", "Ship 1"].map(|x| find_by_name(&mut app, x));
    give(&mut app, other_ship, SILICA, 1);
    drop_in(&mut app, LEFT_SECTOR, 0.0, &[(IRON, 5)]);
    app.update();
    let cargo_crate = single::<CargoCrate>(&mut app);

    transfer(&mut app, ship, cargo_crate, ExchangeWareData::Buy(IRON, 3));
    run_until(&mut app, 1000, "the first part to be gone", |app| {
        stored(app, ship, IRON) == 3
    });
    assert_eq!(vec![(0.0, 2)], crates(&mut app));

    // Somebody is about to put something inside, so it needs to wait for them
    transfer(&mut app, ship, cargo_crate, ExchangeWareData::Buy(IRON, 2));
    run_until(&mut app, 1000, "the ship to be next to it", |app| {
        get::<common::components::task_queue::TaskQueue>(app, ship)
            .kinds()
            .count()
            == 1
    });
    transfer(
        &mut app,
        other_ship,
        cargo_crate,
        ExchangeWareData::Sell(SILICA, 1),
    );
    run_until(&mut app, 1000, "all of the iron to be gone", |app| {
        stored(app, ship, IRON) == 5
    });
    assert_eq!(0, stored(&app, cargo_crate, IRON));
    run_until(&mut app, 1000, "the silica to arrive", |app| {
        is_idle(app, other_ship)
    });
    assert_eq!(1, stored(&app, cargo_crate, SILICA));

    transfer(
        &mut app,
        ship,
        cargo_crate,
        ExchangeWareData::Buy(SILICA, 1),
    );
    run_until(&mut app, 1000, "everything to be gone", |app| {
        is_idle(app, ship)
    });
    assert_eq!(1, stored(&app, ship, SILICA));
    run_ticks(&mut app, 2);
    assert!(app.world().get_entity(cargo_crate).is_err());
    let ids = app.world().resource::<CargoCrateIdMap>();
    assert!(ids.get_id(&cargo_crate.into()).is_none());
    let sector = find_sector(&mut app, LEFT_SECTOR);
    let contents = app.world().get::<SectorContents<CargoCrate>>(sector);
    assert!(contents.is_none_or(|x| x.iter().next().is_none()));
}
