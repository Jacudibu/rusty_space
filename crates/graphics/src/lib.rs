//! Turns the simulation into something we can look at.

mod asteroid_fading;
mod construction_site_preview;
mod faction_colors;
mod gizmos;
mod highlighted_corners;
mod selection;
mod simulation_transform;
mod sprite_handles;
mod sprites;
mod svg;
pub mod z_layers;

pub use sprite_handles::{SelectableSprite, SpriteHandles};
pub use svg::SvgSettings;

use bevy::app::{App, FixedLast, Plugin, Update};
use bevy::asset::AssetApp;
use bevy::prelude::{IntoScheduleConfigs, in_state};
use common::states::SimulationState;
use std::path::PathBuf;

/// Attaches sprites to everything that's spawned by the simulation, and keeps them up to date.
/// The simulation itself doesn't know anything about them, so it runs just fine without this plugin.
///
/// The [GameData](game_data::GameData) needs to be loaded before this is added.
pub struct GraphicsPlugin {
    /// The path of the folder which contains all assets. The asset server needs to use the same one.
    pub asset_directory: PathBuf,
}

impl Plugin for GraphicsPlugin {
    fn build(&self, app: &mut App) {
        app.register_asset_loader(svg::SvgLoader);
        let sprites = SpriteHandles::load(&self.asset_directory, app.world_mut());
        app.insert_resource(sprites);

        app.add_plugins((
            construction_site_preview::ConstructionSitePreviewPlugin,
            gizmos::GizmoPlugin,
        ));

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
                    sprites::add_icons_to_stations,
                ),
                asteroid_fading::fade_in_new_asteroids,
                (
                    faction_colors::use_colors_of_owning_factions,
                    selection::highlight_selected_entities,
                    sprites::hide_docked_ships,
                    (
                        asteroid_fading::fade_asteroids_in,
                        asteroid_fading::fade_asteroids_out,
                        simulation_transform::interpolate_transforms,
                    )
                        .run_if(in_state(SimulationState::Running)),
                ),
            )
                .chain(),
        );
    }
}
