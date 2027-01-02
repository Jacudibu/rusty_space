//! What the stations of the player make, use, sell and want, added up for a sector, a cluster, or the entire universe.

mod flows;
mod view;

use crate::button_bar;
use crate::fleets::FleetWindow;
use crate::icons::UiIcons;
use crate::station_window::draw_close_button;
use crate::supply_and_demand::flows::{EconomyQuery, OurEconomy};
use bevy::app::{App, Plugin, Update};
use bevy::platform::collections::HashSet;
use bevy::prelude::{
    ButtonInput, Commands, DetectChanges, Entity, IntoScheduleConfigs, KeyCode, Local, OnExit, Res,
    ResMut, Resource, Single, Transform, With, in_state,
};
use bevy_egui::egui::{self, Align, Align2, ComboBox, Layout, Ui, Vec2};
use bevy_egui::{EguiContexts, EguiPrimaryContextPass};
use common::constants::BevyResult;
use common::simulation_time::SimulationTime;
use common::states::ApplicationState;
use game_data::{GameData, ItemId};
use player_input::{MainCamera, Selection};

const TOGGLE_KEY: KeyCode = KeyCode::KeyE;
const SIZE: Vec2 = egui::vec2(view::WIDTH, 690.0);

pub struct SupplyAndDemandPlugin;
impl Plugin for SupplyAndDemandPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SupplyAndDemandWindow>()
            .add_systems(OnExit(ApplicationState::InGame), reset)
            .add_systems(
                Update,
                (toggle, show_only_one_window)
                    .chain()
                    .run_if(in_state(ApplicationState::InGame)),
            )
            .add_systems(
                EguiPrimaryContextPass,
                draw_window.run_if(in_state(ApplicationState::InGame)),
            );
    }
}

#[derive(Resource, Default)]
pub struct SupplyAndDemandWindow {
    pub is_open: bool,
    /// None as long as the window is closed.
    economy: Option<OurEconomy>,
    scope: Scope,
    sector: Option<Entity>,
    /// Clusters don't have anything but a name.
    cluster: String,
    /// Shows the first one if there's nothing like that.
    item: Option<ItemId>,
    /// Sectors which don't look like they would without any clicks. Inside a cluster, they are closed, and everywhere else,
    /// they are open.
    toggled: HashSet<Entity>,
}

/// Which buildings are part of it.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
enum Scope {
    #[default]
    Sector,
    Cluster,
    Universe,
}

impl SupplyAndDemandWindow {
    fn show(&mut self, scope: Scope) {
        self.scope = scope;
        self.toggled.clear();
    }

    /// The cluster always is the one around the sector, so players may zoom out and back in.
    fn show_sector(&mut self, sector: Entity) {
        let economy = self.economy.as_ref();
        let found = economy.and_then(|x| x.sectors.iter().find(|x| x.entity == sector));
        if let Some(found) = found {
            self.cluster = found.cluster.clone();
            self.sector = Some(sector);
            self.toggled.clear();
        }
    }

    fn show_cluster(&mut self, cluster: &str) {
        let economy = self.economy.as_ref();
        let found = economy.and_then(|x| x.sectors.iter().find(|x| x.cluster == cluster));
        if let Some(sector) = found.map(|x| x.entity) {
            self.show_sector(sector);
        }
    }
}

/// Other universes have other stations.
fn reset(mut commands: Commands) {
    commands.insert_resource(SupplyAndDemandWindow::default());
}

fn toggle(keys: Res<ButtonInput<KeyCode>>, mut window: ResMut<SupplyAndDemandWindow>) {
    if keys.just_pressed(TOGGLE_KEY) {
        window.is_open = !window.is_open;
    }
}

/// The list of all fleets is at the same side of the screen, so the one that was opened first has to go.
fn show_only_one_window(
    mut window: ResMut<SupplyAndDemandWindow>,
    mut fleets: ResMut<FleetWindow>,
    mut was_open: Local<bool>,
) {
    if window.is_open && fleets.is_open {
        if *was_open {
            window.is_open = false;
        } else {
            fleets.is_open = false;
        }
    }
    *was_open = window.is_open;
}

#[allow(clippy::too_many_arguments)]
fn draw_window(
    mut egui: EguiContexts,
    mut window: ResMut<SupplyAndDemandWindow>,
    query: EconomyQuery,
    data: GameData,
    icons: Res<UiIcons>,
    simulation_time: Res<SimulationTime>,
    camera: Single<&Transform, With<MainCamera>>,
    mut selection: Selection,
) -> BevyResult {
    if !window.is_open {
        if window.economy.is_some() {
            window.economy = None;
        }
        return Ok(());
    }
    let window = &mut *window;
    let was_closed = window.economy.is_none();
    // Nothing happens in between two ticks
    if was_closed || simulation_time.is_changed() {
        window.economy = Some(query.collect());
    }
    let sectors = window.economy.iter().flat_map(|x| &x.sectors);
    let is_still_there = (sectors.clone()).any(|x| Some(x.entity) == window.sector);
    if was_closed || !is_still_there {
        let center = camera.translation.truncate();
        let distance = |x: &flows::OurSector| x.position.distance_squared(center);
        let closest = sectors.min_by(|a, b| distance(a).total_cmp(&distance(b)));
        match closest.map(|x| x.entity) {
            Some(sector) => window.show_sector(sector),
            None => window.sector = None,
        }
    }

    let egui = egui.ctx_mut()?;
    let screen = egui.content_rect().size();
    // It's centered, so there needs to be the same amount of space above it as for the buttons below
    let max_height = screen.y - 2.0 * (button_bar::height(egui) + 8.0);
    egui::Window::new("Supply and Demand")
        .anchor(Align2::RIGHT_CENTER, Vec2::ZERO)
        .fixed_size(egui::vec2(SIZE.x, SIZE.y.min(max_height)))
        .title_bar(false)
        .show(egui, |ui| {
            draw_header(ui, window);
            ui.separator();
            if window.sector.is_none() {
                ui.weak("You don't have any stations yet.");
                ui.allocate_space(ui.available_size());
                return;
            }
            let economy = window.economy.take().unwrap_or_default();
            view::draw(ui, window, &economy, &data, &icons, &mut selection);
            window.economy = Some(economy);
        });
    Ok(())
}

fn draw_header(ui: &mut Ui, window: &mut SupplyAndDemandWindow) {
    ui.horizontal(|ui| {
        ui.heading("Supply and Demand");
        ui.add_space(8.0);
        for (scope, name) in [
            (Scope::Sector, "Sector"),
            (Scope::Cluster, "Cluster"),
            (Scope::Universe, "Universe"),
        ] {
            let button = egui::Button::new(name).selected(window.scope == scope);
            if ui.add(button).clicked() {
                window.show(scope);
            }
        }
        draw_choice(ui, window);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if draw_close_button(ui) {
                window.is_open = false;
            }
        });
    });
}

/// Which sector or cluster it's about. There's only one universe.
fn draw_choice(ui: &mut Ui, window: &mut SupplyAndDemandWindow) {
    let Some(economy) = &window.economy else {
        return;
    };
    let current = economy
        .sectors
        .iter()
        .find(|x| Some(x.entity) == window.sector);
    let Some(current) = current else {
        return;
    };
    let box_with = |name: &str| ComboBox::from_id_salt("where").selected_text(name.to_string());
    match window.scope {
        Scope::Sector => {
            let mut chosen = None;
            box_with(&current.name).show_ui(ui, |ui| {
                for sector in &economy.sectors {
                    let is_current = sector.entity == current.entity;
                    if ui.selectable_label(is_current, &sector.name).clicked() {
                        chosen = Some(sector.entity);
                    }
                }
            });
            if let Some(sector) = chosen {
                window.show_sector(sector);
            }
        }
        Scope::Cluster => {
            let mut clusters: Vec<_> = economy.sectors.iter().map(|x| &x.cluster).collect();
            clusters.sort();
            clusters.dedup();
            let mut chosen = None;
            box_with(&current.cluster).show_ui(ui, |ui| {
                for cluster in clusters {
                    let is_current = *cluster == current.cluster;
                    if ui.selectable_label(is_current, cluster).clicked() && !is_current {
                        chosen = Some(cluster.clone());
                    }
                }
            });
            if let Some(cluster) = chosen {
                window.show_cluster(&cluster);
            }
        }
        Scope::Universe => {}
    }
}
