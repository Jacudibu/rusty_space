#![allow(dead_code)] // Each test file is its own crate and doesn't necessarily need everything in here

use bevy::ecs::schedule::{ScheduleBuildSettings, ScheduleLabel};
use bevy::input::ButtonInput;
use bevy::prelude::{FixedPostUpdate, FixedPreUpdate, FixedUpdate, KeyCode, With};
use common::components::{ConstructionSite, Ship};
use economy::{BuyOrders, SellOrders};
use ship_ai::ShipAiPlugin;
use simulation::plugin::SimulationPlugin;
use test_utils::test_app::TestApp;

pub use test_utils::helpers::*;

/// An empty universe with everything that's required to run the simulation.
/// Every [App::update](bevy::prelude::App::update) will execute exactly one tick.
pub fn create_test_app() -> TestApp {
    TestApp::default()
        .with_one_tick_per_update()
        .with_setup(|app| {
            app.init_resource::<ButtonInput<KeyCode>>();
            app.add_plugins((SimulationPlugin, ShipAiPlugin));
        })
}

/// The names of all simulation systems in the order in which they are executed.
/// Systems without an explicit order are shuffled if there's a seed.
pub fn simulation_system_order(shuffle_seed: Option<u64>) -> Vec<String> {
    let schedules = [
        FixedPreUpdate.intern(),
        FixedUpdate.intern(),
        FixedPostUpdate.intern(),
    ];

    let mut app = create_test_app()
        .with_setup(move |app| {
            // Changing this has no effect on schedules which already ran.
            for label in schedules {
                app.edit_schedule(label, |schedule| {
                    schedule.set_build_settings(ScheduleBuildSettings {
                        shuffle_seed,
                        ..Default::default()
                    });
                });
            }
        })
        .build();
    run_ticks(&mut app, 1);

    schedules
        .iter()
        .flat_map(|x| app.get_schedule(*x).unwrap().systems().unwrap())
        .map(|(_, x)| x.name().to_string())
        .filter(|x| !x.starts_with("bevy_ecs::")) // Bevy's own systems don't influence the simulation
        .collect()
}

pub type IsShip = With<Ship>;
pub type IsConstructionSite = With<ConstructionSite>;
pub type IsTrading = (With<BuyOrders>, With<SellOrders>);
