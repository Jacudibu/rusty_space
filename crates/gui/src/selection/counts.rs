use crate::button_bar;
use crate::icons::UiIcons;
use bevy::platform::collections::HashMap;
use bevy::prelude::{Query, Res, With};
use bevy_egui::egui::Align2;
use bevy_egui::{EguiContexts, egui};
use common::components::SelectableEntity;
use common::constants::BevyResult;
use common::session_data::ShipConfigurationManifest;
use game_data::{AsteroidDataId, AsteroidManifest, ShipHullId};
use player_input::EntityIsSelected;

struct SelectableCount {
    pub asteroids: HashMap<AsteroidDataId, u32>,
    pub cargo_crates: u32,
    pub evil_gates: u32,
    pub gates: u32,
    pub generators: u32,
    pub stations: u32,
    /// Ships that look the same are counted together, even if somebody has changed their design in the meantime.
    pub ships: HashMap<ShipHullId, u32>,
    pub planets: u32,
    pub stars: u32,
    /// Counted like the ships they used to be.
    pub wrecks: HashMap<ShipHullId, u32>,
}

impl SelectableCount {
    // TODO: manifest argument results should just be cached somewhere
    pub fn new(asteroid_manifest: &AsteroidManifest, icons: &UiIcons) -> Self {
        Self {
            asteroids: asteroid_manifest.iter().map(|(id, _)| (*id, 0)).collect(),
            cargo_crates: 0,
            evil_gates: 0,
            gates: 0,
            generators: 0,
            ships: icons.ship_hulls.keys().map(|id| (*id, 0)).collect(),
            stations: 0,
            planets: 0,
            stars: 0,
            wrecks: icons.wrecks.keys().map(|id| (*id, 0)).collect(),
        }
    }

    pub fn total(&self) -> u32 {
        self.stations
            + self.ships.values().sum::<u32>()
            + self.gates
            + self.evil_gates
            + self.generators
            + self.asteroids.values().sum::<u32>()
            + self.stars
            + self.planets
            + self.cargo_crates
            + self.wrecks.values().sum::<u32>()
    }

    pub fn add(
        mut self,
        selectable_entity: &SelectableEntity,
        ship_configurations: &ShipConfigurationManifest,
    ) -> Self {
        match selectable_entity {
            SelectableEntity::Asteroid(id) => *self.asteroids.get_mut(id).unwrap() += 1,
            SelectableEntity::CargoCrate => self.cargo_crates += 1,
            SelectableEntity::EvilGate => self.evil_gates += 1,
            SelectableEntity::Gate => self.gates += 1,
            SelectableEntity::Generator => self.generators += 1,
            SelectableEntity::Celestial => self.planets += 1,
            SelectableEntity::Ship(id) => {
                let hull = ship_configurations.get_by_id(id).unwrap().design.hull;
                *self.ships.get_mut(&hull).unwrap() += 1;
            }
            SelectableEntity::Star => self.stars += 1,
            SelectableEntity::Station => self.stations += 1,
            SelectableEntity::Wreck(id) => {
                let hull = ship_configurations.get_by_id(id).unwrap().design.hull;
                *self.wrecks.get_mut(&hull).unwrap() += 1;
            }
        }
        self
    }
}

/// Displays how many entities of every kind are selected.
pub fn draw_selection_counts(
    mut context: EguiContexts,
    images: Res<UiIcons>,
    selected: Query<&SelectableEntity, With<EntityIsSelected>>,
    asteroid_manifest: Res<AsteroidManifest>,
    ship_configurations: Res<ShipConfigurationManifest>,
) -> BevyResult {
    let counts = selected.iter().fold(
        SelectableCount::new(&asteroid_manifest, &images),
        |acc, x| acc.add(x, &ship_configurations),
    );

    if counts.total() == 0 {
        return Ok(());
    }

    let context = context.ctx_mut()?;
    let distance_to_bottom = button_bar::height(context);
    egui::Window::new("Selection Icons and Counts")
        .anchor(Align2::CENTER_BOTTOM, egui::vec2(0.0, -distance_to_bottom))
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .show(context, |ui| {
            ui.horizontal(|ui| {
                if counts.stations > 0 {
                    ui.add(images.station);
                    ui.label(format!("x {}", counts.stations));
                }
                if counts.planets > 0 {
                    ui.add(images.planet);
                    ui.label(format!("x {}", counts.planets));
                }
                if counts.stars > 0 {
                    ui.add(images.star);
                    ui.label(format!("x {}", counts.stars));
                }
                if counts.gates > 0 {
                    ui.add(images.gate);
                    ui.label(format!("x {}", counts.gates));
                }
                if counts.generators > 0 {
                    ui.add(images.generator);
                    ui.label(format!("x {}", counts.generators));
                }
                for (id, count) in &counts.ships {
                    if count == &0 {
                        continue;
                    }

                    ui.add(images.ship_hulls[id]);
                    ui.label(format!("x {}", count));
                }
                for (id, count) in &counts.asteroids {
                    if count == &0 {
                        continue;
                    }

                    ui.add(images.asteroids[id]);
                    ui.label(format!("x {}", count));
                }
                for (id, count) in counts.wrecks.iter().filter(|(_, count)| **count > 0) {
                    ui.add(images.wrecks[id]);
                    ui.label(format!("x {count}"));
                }
                if counts.cargo_crates > 0 {
                    ui.add(images.cargo_crate);
                    ui.label(format!("x {}", counts.cargo_crates));
                }
                if counts.evil_gates > 0 {
                    ui.add(images.evil_gate);
                    ui.label(format!("x {}", counts.evil_gates));
                }
            });
        });

    Ok(())
}
