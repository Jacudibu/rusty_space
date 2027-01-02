use crate::fleets::FleetOverview;
use crate::fleets::{FleetWindow, JoinMenu, draw_join_menu};
use crate::icons::{Icon, UiIcons};
use crate::scroll_area::create_scroll_area;
use crate::selection::assigned_ships::ShipAssignments;
use crate::selection::entity_list::{
    SummaryComponents, draw_entity_list, draw_ordered_entity_list, draw_summary,
};
use crate::selection::our_buildings::OurBuildings;
use crate::selection::sections::{self, View};
use crate::selection::upgrade_window::UpgradeWindow;
use crate::selection::{colony, evil_gate, gate, generator, station};
use crate::ship_templates::{ShipTemplateWindow, ShipTemplates};
use crate::station_window::StationWindow;
use bevy::ecs::query::QueryData;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Entity, Has, Local, Name, Query, Res, ResMut, With};
use bevy_egui::egui::{Align2, Ui};
use bevy_egui::{EguiContexts, egui};
use common::components::celestials::{Celestial, Planet, Star};
use common::components::interaction_queue::InteractionQueue;
use common::components::production_facility::ProductionFacility;
use common::components::shipyard::Shipyard;
use common::components::task_kind::TaskKind;
use common::components::task_queue::TaskQueue;
use common::components::{
    Asteroid, CargoCrate, ClosedGate, ConstructionSite, DockingBay, EvilGate, FoundingDeadline,
    Gate, Generator, Guns, HasColony, Health, InSector, OnPlanet, Owner, PlanetSurface, PulledBy,
    Retreat, Sector, SectorContents, SectorWithAsteroids, SelectableEntity, Ship, Station,
    StationExtensions, Sunlight, UnexploredGate, Workforce, Wreck,
};
use common::constants::BevyResult;
use common::energy_demand::EnergyDemand;
use common::producers::LocalConditionsQuery;
use common::sector_ownership::SectorOwnership;
use common::session_data::Fleets;
use common::simulation_time::SimulationTime;
use common::types::entity_id_map::FactionIdMap;
use common::types::persistent_entity_id::NextPersistentIds;
use common::types::sector_position::SectorPosition;
use common::types::ship_role::CurrentShipRole;
use common::types::spectral_class::SpectralClass;
use common::types::trade_assignment::SuppliedBuilding;
use common::upgrade_rules::UpgradeRules;
use common::workforce_demand::WorkforceDemand;
use economy::{BuyOrders, Inventory, SellOrders};
use game_data::{ConstructableModules, GameData};
use map_generation::CurrentMap;
use player_commands::{FreePlanets, PendingCommands, PlayerCommandWriter};
use player_input::{BuildingPicker, EntityIsSelected, Selection};
use ship_ai::{AvailableRoles, IsAbleToJettison};

#[derive(QueryData)]
pub struct SelectableComponents {
    pub entity: Entity,
    pub ship: Option<&'static Ship>,
    pub health: Option<&'static Health>,
    pub role: CurrentShipRole,
    pub guns: Has<Guns>,
    pub is_retreating: Has<Retreat>,
    pub inventory: Option<&'static Inventory>,
    pub asteroid: Option<&'static Asteroid>,
    pub celestial: Option<&'static Celestial>,
    pub is_star: Has<Star>,
    pub planet: Option<&'static Planet>,
    pub planet_surface: Option<&'static PlanetSurface>,
    pub sunlight: Option<&'static Sunlight>,
    pub conditions: LocalConditionsQuery,
    pub task_queue: Option<&'static TaskQueue>,
    pub buy_orders: Option<&'static BuyOrders>,
    pub sell_orders: Option<&'static SellOrders>,
    pub station: Option<&'static Station>,
    pub on_planet: Has<OnPlanet>,
    pub colony: Option<&'static HasColony>,
    pub extensions: Option<&'static StationExtensions>,
    pub owner: Option<&'static Owner>,
    pub production: Option<&'static ProductionFacility>,
    pub shipyard: Option<&'static Shipyard>,
    pub workforce: Option<&'static Workforce>,
    pub position: Option<&'static SectorPosition>,
    pub interaction_queue: Option<&'static InteractionQueue>,
    pub docking_bay: Option<&'static DockingBay>,
    pub generator: Option<&'static Generator>,
    pub is_cargo_crate: Has<CargoCrate>,
    pub wreck: Option<&'static Wreck>,
    pub gate: Option<&'static Gate>,
    pub evil_gate: Option<&'static EvilGate>,
    pub closed_gate: Option<&'static ClosedGate>,
    pub unexplored_gate: Option<&'static UnexploredGate>,
}

/// Construction sites buy everything on their own, so they have nothing in common with the goods of their station.
#[derive(QueryData)]
pub struct ConstructionSiteComponents {
    pub site: &'static ConstructionSite,
    pub inventory: Option<&'static Inventory>,
    pub buy_orders: Option<&'static BuyOrders>,
    pub sell_orders: Option<&'static SellOrders>,
}

/// Everything that's required to describe an entity, no matter what it is.
#[derive(SystemParam)]
pub struct DetailsContext<'w, 's> {
    pub game_data: GameData<'w>,
    pub ship_templates: ShipTemplates<'w>,
    pub simulation_time: Res<'w, SimulationTime>,
    pub next_ids: Res<'w, NextPersistentIds>,
    pub pending_commands: Res<'w, PendingCommands>,
    pub icons: Res<'w, UiIcons>,
    pub constructable_modules: ConstructableModules<'w>,
    pub available_roles: AvailableRoles<'w, 's>,
    pub fleets: Res<'w, Fleets>,
    pub fleet_overview: FleetOverview<'w, 's>,
    pub our_buildings: OurBuildings<'w, 's>,
    pub ship_assignments: ShipAssignments<'w, 's>,
    pub construction_sites: Query<'w, 's, ConstructionSiteComponents>,
    /// Players select the planet, so these are part of its details.
    pub colonies: Query<'w, 's, SelectableComponents, With<OnPlanet>>,
    /// Only those which are still waiting for their spaceport.
    pub new_colonies: Query<'w, 's, (&'static ConstructionSite, &'static FoundingDeadline)>,
    pub free_planets: FreePlanets<'w, 's>,
    pub faction_ids: Res<'w, FactionIdMap>,
    pub energy_demand: EnergyDemand<'w, 's>,
    pub workforce_demand: WorkforceDemand<'w>,
    pub ownership: SectorOwnership<'w, 's>,
    pub sectors: Query<'w, 's, &'static Sector>,
    pub sectors_with_asteroids: Query<'w, 's, (), With<SectorWithAsteroids>>,
    pub upgrade_rules: UpgradeRules<'w, 's>,
    pub stations_in_sectors: Query<'w, 's, &'static SectorContents<Station>>,
    pub ships_in_sectors: Query<'w, 's, (&'static Owner, &'static InSector<Ship>)>,
    pub map: CurrentMap<'w>,
    pub wrecks: Query<
        'w,
        's,
        (
            &'static Wreck,
            &'static SectorPosition,
            Option<&'static PulledBy>,
        ),
    >,
    pub positions: Query<'w, 's, &'static SectorPosition>,
    pub able_to_jettison: Query<'w, 's, (), IsAbleToJettison>,
    pub summaries: Query<'w, 's, SummaryComponents>,
    pub list_order: Query<'w, 's, (&'static SelectableEntity, Option<&'static Ship>)>,
    names: Query<'w, 's, &'static Name>,
    selectable_entities: Query<'w, 's, &'static SelectableEntity>,
}

impl DetailsContext<'_, '_> {
    /// The entity might have been destroyed already even though something is still referencing it.
    pub fn name_of(&self, entity: impl Into<Entity>) -> &str {
        self.names
            .get(entity.into())
            .map_or("[Destroyed]", |name| name.as_str())
    }

    pub fn icon_of(&self, task: &TaskKind) -> Icon {
        if let TaskKind::MineAsteroid { data } = task
            && let Ok(asteroid) = self.selectable_entities.get(data.target.into())
        {
            let ship_templates = self.ship_templates.get();
            return self.icons.get_selectable(asteroid, ship_templates);
        }
        self.icons.get_task_icon(task)
    }
}

/// These can be opened from here, or started in case of the picker.
#[derive(SystemParam)]
pub struct OtherWindows<'w> {
    pub ship_templates: ResMut<'w, ShipTemplateWindow>,
    pub station: ResMut<'w, StationWindow>,
    pub building_picker: ResMut<'w, BuildingPicker>,
    fleets: ResMut<'w, FleetWindow>,
    upgrades: ResMut<'w, UpgradeWindow>,
}

/// What the window is showing right now.
#[derive(Copy, Clone, PartialEq)]
pub enum Content {
    Details(Entity),
    List,
}

/// Displays everything there is to know about a single entity, or a list if there's more than one.
#[allow(clippy::too_many_arguments)]
pub fn draw_selection_details(
    mut egui: EguiContexts,
    context: DetailsContext,
    selected: Query<SelectableComponents, With<EntityIsSelected>>,
    mut last_content: Local<Option<Content>>,
    mut view: Local<View>,
    mut selection: Selection,
    mut player_commands: PlayerCommandWriter,
    mut windows: OtherWindows,
    join_menu: JoinMenu,
) -> BevyResult {
    if selected.is_empty() {
        *last_content = None;
        return Ok(());
    }

    let details = selected.single().ok();
    let content = (details.as_ref()).map_or(Content::List, |x| Content::Details(x.entity));
    let is_new = last_content.replace(content) != Some(content);
    if is_new {
        *view = View::default();
    }

    let egui = egui.ctx_mut()?;
    if let Some(item) = &details {
        // Players select the planet, but it's the colony that has all the interesting things
        let colony = item.colony;
        let colony = colony.and_then(|x| context.colonies.get(x.colony().into()).ok());
        let (owner, planet) = match &colony {
            Some(colony) => (colony, Some(item)),
            None => (item, None),
        };
        if owner.ship.is_some() || owner.station.is_some() {
            sections::draw_window(
                egui,
                &context,
                owner,
                planet,
                &mut view,
                &mut selection,
                &mut player_commands,
                &mut windows,
            );
            return Ok(());
        }
    }

    egui::Window::new("Selection Details")
        .anchor(Align2::LEFT_CENTER, egui::Vec2::ZERO)
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .show(egui, |ui| {
            let mut scroll_area = create_scroll_area(ui);
            if is_new {
                // Otherwise, it would continue wherever the player has scrolled to before
                scroll_area = scroll_area.vertical_scroll_offset(0.0);
            }
            scroll_area.show(ui, |ui| {
                // Nobody wants to click on something inside a window that keeps on changing its width
                ui.set_min_width(ui.available_width());
                if let Some(item) = &details {
                    let upgrades = &mut windows.upgrades;
                    let commands = &mut player_commands;
                    draw_details(ui, &context, item, &mut selection, upgrades, commands);
                } else {
                    let entities: Vec<_> = selection.iter().collect();
                    let fleets = &mut windows.fleets;
                    draw_join_menu(ui, &join_menu, &entities, fleets, &mut player_commands);
                    draw_entity_list(ui, &context, entities, &mut selection);
                }
            });
        });

    Ok(())
}

/// Ships, stations and colonies have [several sections](sections), but there's not that much to know about anything else.
fn draw_details(
    ui: &mut Ui,
    context: &DetailsContext,
    item: &SelectableComponentsItem,
    selection: &mut Selection,
    upgrade_window: &mut UpgradeWindow,
    player_commands: &mut PlayerCommandWriter,
) {
    if let Ok(summary) = context.summaries.get(item.entity) {
        ui.horizontal(|ui| draw_summary(ui, context, &summary));
    }
    if let Some(sector) = sector_of(context, item) {
        ui.label(format!("In sector {sector}"));
    }
    draw_celestial(ui, context, item);
    if let Some(sunlight) = item.sunlight {
        ui.label(format!("Sunlight: {sunlight}"));
    }
    if let Some(generator) = item.generator {
        generator::draw_generator(
            ui,
            context,
            item,
            generator,
            upgrade_window,
            player_commands,
        );
        let sector = (item.position).and_then(|x| context.sectors.get(x.sector.into()).ok());
        if let Some(sector) = sector {
            let building = SuppliedBuilding::Generator(sector.coordinate);
            let ships = context.ship_assignments.of(building);
            ships.draw_expandable(ui, context, selection);
        }
    }
    if let Some(gate) = item.gate {
        gate::draw_gate(ui, context, item, gate, player_commands);
    }
    if let Some(evil_gate) = item.evil_gate {
        evil_gate::draw_evil_gate(ui, context, item, evil_gate, player_commands);
    }
    if let Some(interaction_queue) = item.interaction_queue {
        draw_interaction_queue(ui, context, interaction_queue, selection);
    }
    if let Some(wreck) = item.wreck {
        draw_parts(ui, context, wreck);
    }
    // Gates and generators have already listed everything they need
    let has_own_list = item.gate.is_some() || item.generator.is_some();
    if let Some(inventory) = item.inventory.filter(|_| !has_own_list) {
        if item.is_cargo_crate {
            draw_content(ui, context, inventory);
        } else if item.wreck.is_some() {
            // Most of them don't have any cargo
            if inventory.total_used_space() > 0 {
                draw_content(ui, context, inventory);
            }
        } else {
            draw_inventory(ui, context, inventory);
            station::draw_orders(ui, context, item.buy_orders, item.sell_orders);
        }
    }
    if let Some(asteroid) = item.asteroid {
        draw_asteroid(ui, context, asteroid);
    }
    if let Some(celestial) = item.celestial.filter(|_| item.planet.is_some()) {
        colony::draw_free_planet(ui, context, item.entity, celestial, player_commands);
    }
}

/// None if it's somewhere in between.
pub fn sector_of<'a>(
    context: &'a DetailsContext,
    item: &SelectableComponentsItem,
) -> Option<&'a str> {
    // Ships inside a gate aren't there yet
    let is_using_gate = item
        .task_queue
        .and_then(|x| x.active_task())
        .is_some_and(|x| matches!(x.kind, TaskKind::UseGate { .. }));
    let position = item.position.filter(|_| !is_using_gate)?;
    Some(context.name_of(position.sector))
}

/// Everyone moves up by one row whenever a ship is done, so nobody suddenly appears somewhere else.
pub fn draw_interaction_queue(
    ui: &mut Ui,
    context: &DetailsContext,
    queue: &InteractionQueue,
    selection: &mut Selection,
) {
    let interacting: Vec<_> = queue.interacting_ships().map(Entity::from).collect();
    let waiting: Vec<_> = queue.waiting_queue().map(Entity::from).collect();
    let mut title = format!(
        "Interaction Queue ({}/{}",
        interacting.len(),
        queue.maximum_interactions()
    );
    if !waiting.is_empty() {
        title += &format!(", {} waiting", waiting.len());
    }
    title += ")";

    egui::CollapsingHeader::new(title)
        .id_salt("interaction_queue")
        .show(ui, |ui| {
            if interacting.is_empty() && waiting.is_empty() {
                ui.label("Empty");
            }
            draw_ordered_entity_list(ui, context, &interacting, selection);
            if !waiting.is_empty() {
                ui.label("Waiting for their turn:");
                ui.push_id("waiting", |ui| {
                    draw_ordered_entity_list(ui, context, &waiting, selection)
                });
            }
        });
}

fn draw_inventory(ui: &mut Ui, context: &DetailsContext, inventory: &Inventory) {
    ui.heading("Inventory");
    ui.label(format!(
        "{}/{} used",
        inventory.total_used_space(),
        inventory.capacity()
    ));
    let inventory = inventory.inventory();
    if inventory.is_empty() {
        ui.label("Empty");
    } else {
        for (item_id, amount) in inventory {
            let item = context.game_data.items.get(item_id).unwrap();
            let limit = amount
                .storage_limit
                .map_or(String::new(), |x| format!(" [{x} max]"));
            ui.label(format!(
                "{} x {} (+{}, -{}){limit}",
                item.name, amount.current, amount.planned_incoming, amount.planned_selling,
            ));
        }
    }
}

/// What a recycling module would get out of it.
fn draw_parts(ui: &mut Ui, context: &DetailsContext, wreck: &Wreck) {
    ui.heading("Parts");
    ui.label("Ships with a tractor beam can haul it to a recycling station");
    let templates = context.ship_templates.get();
    if let Some(configuration) = templates.get_by_id(&wreck.config_id()) {
        ui.label(format!("Weight: {}", configuration.computed_stats.weight));
    }
    for (item, amount) in wreck.parts() {
        ui.horizontal(|ui| {
            ui.add(context.icons.items[item]);
            ui.label(format!("{amount}x {}", context.game_data.items[*item].name));
        });
    }
}

/// There's nothing else to know about a cargo crate. It has enough space for everything, and wants nothing in return.
fn draw_content(ui: &mut Ui, context: &DetailsContext, inventory: &Inventory) {
    ui.heading("Content");
    for (item, amount) in inventory.inventory() {
        if amount.current == 0 {
            continue;
        }
        ui.horizontal(|ui| {
            ui.add(context.icons.items[item]);
            let name = &context.game_data.items[item].name;
            let reserved = match amount.planned_selling {
                0 => String::new(),
                amount => format!(" ({amount} reserved)"),
            };
            ui.label(format!("{name} x {}{reserved}", amount.current));
        });
    }
}

fn draw_asteroid(ui: &mut Ui, context: &DetailsContext, asteroid: &Asteroid) {
    ui.label(format!(
        "Material: {}",
        context
            .game_data
            .items
            .get(&asteroid.ore_item_id)
            .unwrap()
            .name
    ));

    ui.label(format!("Amount: {}", asteroid.ore_remaining));
}

/// Doesn't do anything if it's neither a star nor a planet.
pub fn draw_celestial(ui: &mut Ui, context: &DetailsContext, item: &SelectableComponentsItem) {
    if let Some(celestial) = item.celestial {
        ui.label(format!("Mass: {}", celestial.mass));
        if item.is_star {
            ui.label(format!("Class: {}", SpectralClass::new(celestial.mass)));
        }
    }
    if let Some(surface) = item.planet_surface {
        ui.label(format!("Surface: {surface}"));
    }
    if let Some(planet) = item.planet.filter(|x| !x.ores.is_empty()) {
        let items = &context.game_data.items;
        let ores: Vec<_> = planet.ores.iter().map(|x| items[x].name.as_str()).collect();
        ui.label(format!("Ores: {}", ores.join(", ")));
    }
}
