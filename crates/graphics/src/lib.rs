//! Turns the simulation into something we can look at.

mod asteroid_fading;
mod broken_images;
mod celestials;
mod construction_site_preview;
mod faction_colors;
mod gizmos;
mod highlighted_corners;
mod overview;
mod planet_names;
mod selection;
mod ship_icons;
mod simulation_transform;
mod sprite_handles;
mod sprites;
mod station_icons;
mod svg;
mod task_icons;
mod upgrade_icons;
pub mod z_layers;

pub use broken_images::BrokenImages;
pub use celestials::{CelestialPlugin, PlanetMaterial, StarMaterial, color_of_star};
pub use gizmos::color_of_gun;
pub use overview::{DotMaterial, ShipDots};
pub use sprite_handles::{SelectableSprite, SpriteHandles, TaskIcons};

use bevy::app::{App, FixedLast, Plugin, Update};
use bevy::prelude::{IntoScheduleConfigs, in_state};
use common::events::StationModulesChangedEvent;
use common::states::SimulationState;
pub use task_icons::{DisplayedTask, TaskIconSprite, TaskSymbol};
pub use upgrade_icons::UpgradeIconSprite;

/// Attaches sprites to everything that's spawned by the simulation, and keeps them up to date.
/// The simulation itself doesn't know anything about them, so it runs just fine without this plugin.
///
/// Requires [SpriteHandles], which have to be [loaded](SpriteHandles::load) on startup.
pub struct GraphicsPlugin;

impl Plugin for GraphicsPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            construction_site_preview::ConstructionSitePreviewPlugin,
            gizmos::GizmoPlugin,
            celestials::CelestialPlugin,
            overview::OverviewPlugin,
        ));

        app.add_message::<StationModulesChangedEvent>();
        app.add_systems(
            FixedLast,
            simulation_transform::update_simulation_transforms
                .run_if(in_state(SimulationState::Running)),
        );
        app.add_systems(
            Update,
            (
                (
                    sprites::add_sprites_to_selectable_entities,
                    sprites::add_sprites_to_construction_sites,
                    sprites::add_transforms_to_colonies,
                    station_icons::remove_icons_of_destroyed_colonies,
                    station_icons::update_station_icons,
                    ship_icons::add_icons_to_ships,
                    planet_names::add_names_to_planets,
                ),
                asteroid_fading::fade_in_new_asteroids,
                (
                    (
                        faction_colors::use_neutral_color_without_owner,
                        faction_colors::use_colors_of_owning_factions,
                    )
                        .chain(),
                    selection::highlight_selected_entities,
                    planet_names::keep_names_readable,
                    planet_names::update_names_of_planets,
                    sprites::hide_docked_ships,
                    sprites::light_up_opened_gates,
                    (
                        asteroid_fading::fade_asteroids_in,
                        asteroid_fading::fade_asteroids_out,
                        simulation_transform::interpolate_transforms,
                    )
                        .run_if(in_state(SimulationState::Running)),
                ),
                // Ships have already been turned to where they are facing in this frame
                (task_icons::update_task_icons, task_icons::place_task_icons).chain(),
                upgrade_icons::update_upgrade_icons,
            )
                .chain(),
        );
    }
}
