//! Skips the main menu if somebody already knows what they want.

use crate::settings::{Settings, UniverseKind};
use crate::{test_colonies, test_universe, test_war};
use bevy::app::{App, Plugin};
use bevy::prelude::{Startup, World};
use new_game::{NewGameSettings, choose_seed, create_random_universe};
use save_games::load_universe;

pub struct FirstUniversePlugin;
impl Plugin for FirstUniversePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, start_first_universe);
    }
}

fn start_first_universe(world: &mut World) {
    let settings = world.resource::<Settings>().clone();
    let universe = match settings.first_universe {
        // It's up to the player to choose one
        None => return,
        Some(UniverseKind::Random { seed }) => {
            let settings = NewGameSettings {
                seed: seed.unwrap_or_else(choose_seed),
                ..Default::default()
            };
            create_random_universe(world, &settings)
        }
        Some(UniverseKind::Test) => test_universe::create(world, &settings),
        Some(UniverseKind::TestWar) => test_war::create(world, &settings),
        Some(UniverseKind::TestColonies) => test_colonies::create(world, &settings),
    };
    load_universe(world, universe);
}
