use crate::fleets::FleetOverview;
use crate::fleets::{FleetWindow, JoinMenu, draw_join_menu};
use crate::icons::{Icon, UiIcons};
use crate::scroll_area::create_scroll_area;
use crate::selection::entity_list::{
    SummaryComponents, draw_entity_list, draw_ordered_entity_list, draw_summary,
};
use crate::selection::our_buildings::OurBuildings;
use crate::selection::{colony, gate, generator, role, shipyard, station, tasks, workforce};
use crate::ship_stats::draw_ship_stats;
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
    Asteroid, CargoCrate, ClosedGate, ConstructionSite, DockingBay, FoundingDeadline, Gate,
    Generator, Guns, HasColony, Health, OnPlanet, Owner, PlanetSurface, PulledBy, Retreat, Sector,
    SectorWithAsteroids, SelectableEntity, Ship, Station, StationExtensions, Sunlight,
    UnexploredGate, Workforce, Wreck,
};
use common::constants::BevyResult;
use common::energy_demand::EnergyDemand;
use common::sector_ownership::SectorOwnership;
use common::session_data::{Fleets, ShipConfiguration};
use common::simulation_time::{CurrentSimulationTimestamp, SimulationTime};
use common::types::entity_id_map::FactionIdMap;
use common::types::persistent_entity_id::{
    ComponentWithPersistentId, NextPersistentIds, PersistentShipId,
};
use common::types::sector_position::SectorPosition;
use common::types::ship_role::CurrentShipRole;
use common::types::spectral_class::SpectralClass;
use common::workforce_demand::WorkforceDemand;
use economy::{BuyOrders, Inventory, SellOrders};
use game_data::{BayKind, ConstructableModules, GameData};
use map_generation::CurrentMap;
use player_commands::{FreePlanets, PendingCommands, PlayerCommand, PlayerCommandWriter};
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
    pub closed_gate: Option<&'static ClosedGate>,
    pub unexplored_gate: Option<&'static UnexploredGate>,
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
    pub construction_sites: Query<
        'w,
        's,
        (
            &'static ConstructionSite,
            Option<&'static BuyOrders>,
            Option<&'static SellOrders>,
        ),
    >,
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
    ship_templates: ResMut<'w, ShipTemplateWindow>,
    station: ResMut<'w, StationWindow>,
    building_picker: ResMut<'w, BuildingPicker>,
    fleets: ResMut<'w, FleetWindow>,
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

    egui::Window::new("Selection Details")
        .anchor(Align2::LEFT_CENTER, egui::Vec2::ZERO)
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .show(egui.ctx_mut()?, |ui| {
            let mut scroll_area = create_scroll_area(ui);
            if is_new {
                // Otherwise, it would continue wherever the player has scrolled to before
                scroll_area = scroll_area.vertical_scroll_offset(0.0);
            }
            scroll_area.show(ui, |ui| {
                // Nobody wants to click on something inside a window that keeps on changing its width
                ui.set_min_width(ui.available_width());
                if let Some(item) = &details {
                    draw_details(
                        ui,
                        &context,
                        item,
                        &mut selection,
                        &mut player_commands,
                        &mut windows,
                    );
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

fn draw_details(
    ui: &mut Ui,
    context: &DetailsContext,
    item: &SelectableComponentsItem,
    selection: &mut Selection,
    player_commands: &mut PlayerCommandWriter,
    windows: &mut OtherWindows,
) {
    let is_ours = item.owner.is_some_and(|x| player_commands.owns(x));
    let our_ship = item.ship.filter(|_| is_ours).map(|x| x.id());
    let our_station = item.station.filter(|_| is_ours).map(|x| x.id);

    if let Ok(summary) = context.summaries.get(item.entity) {
        ui.horizontal(|ui| draw_summary(ui, context, &summary));
    }
    if !item.on_planet {
        draw_sector(ui, context, item);
    }
    if let Some(celestial) = item.celestial {
        draw_celestial(ui, celestial, item.is_star, item.planet_surface);
    }
    if let Some(planet) = item.planet.filter(|x| !x.ores.is_empty()) {
        let ores = planet.ores.iter();
        let ores: Vec<_> = ores
            .map(|x| context.game_data.items[x].name.as_str())
            .collect();
        ui.label(format!("Ores: {}", ores.join(", ")));
    }
    if let Some(sunlight) = item.sunlight.filter(|_| !item.on_planet) {
        ui.label(format!("Sunlight: {sunlight}"));
    }
    if let Some(health) = item.health {
        draw_health(ui, health, context.simulation_time.now());
        if item.is_retreating {
            let is_warship = item.guns && !item.role.is_working();
            ui.label(if is_warship { "Retreating" } else { "Fleeing" });
        }
    }
    if item.ship.is_some() {
        let picker = &mut windows.building_picker;
        role::draw_role(ui, context, item, our_ship, player_commands, picker);
        if let Some(fleet) = item.role.fleet()
            && is_ours
            && ui.button("Select Fleet").clicked()
        {
            selection.replace_with_fleet(fleet);
        }
    }
    if let Some(generator) = item.generator {
        generator::draw_generator(ui, context, item, generator, player_commands);
    }
    if let Some(gate) = item.gate {
        gate::draw_gate(ui, context, item, gate, player_commands);
    }
    if let Some(station) = item.station {
        station::draw_power(ui, context, item);
        // There's nothing to decide about a colony before it has a spaceport
        let is_new_colony = item.on_planet && item.extensions.is_none_or(|x| !x.has_spaceport());
        if is_ours && !is_new_colony {
            let is_open = windows.station.is_open(station.id);
            let text = if item.on_planet {
                "Change Buildings"
            } else {
                "Change Modules"
            };
            let button = egui::Button::new(text).selected(is_open);
            if ui.add(button).clicked() {
                windows.station.toggle(station.id);
            }
        }
    }
    if let Some(interaction_queue) = item.interaction_queue {
        draw_interaction_queue(ui, context, interaction_queue, selection);
    }
    if let Some(docking_bay) = item.docking_bay {
        station::draw_docking_bay(ui, context, docking_bay, selection);
    } else if item.station.is_some() && !item.on_planet {
        ui.label("No Docking Bay");
    }
    if let Some(wreck) = item.wreck {
        draw_parts(ui, context, wreck);
    }
    // Gates have already listed everything they need
    if let Some(inventory) = item.inventory.filter(|_| item.gate.is_none()) {
        if item.is_cargo_crate {
            draw_content(ui, context, inventory);
        } else if item.wreck.is_some() {
            // Most of them don't have any cargo
            if inventory.total_used_space() > 0 {
                draw_content(ui, context, inventory);
            }
        } else {
            draw_inventory(ui, context, inventory);
        }
        if let Some(ship) = our_ship {
            draw_drop_button(ui, context, item.entity, ship, inventory, player_commands);
        }
    }
    if let Some(asteroid) = item.asteroid {
        draw_asteroid(ui, context, asteroid);
    }
    if let Some(extensions) = item.extensions {
        station::draw_extensions(ui, context, extensions);
    }
    if let Some(production) = item.production {
        station::draw_production(ui, context, production);
    }
    if let Some(workforce) = item.workforce {
        workforce::draw_workforce(ui, context, item, workforce, our_station, player_commands);
    }
    if let Some(extensions) = item.extensions
        && !extensions.recycling_modules.is_empty()
    {
        station::draw_recycling(ui, context, item.entity.into());
    }
    if item.gate.is_none() && !item.is_cargo_crate && item.wreck.is_none() {
        station::draw_orders(ui, context, item.buy_orders, item.sell_orders);
    }
    if let Some(shipyard) = item.shipyard
        && let Some(inventory) = item.inventory
    {
        shipyard::draw_shipyard(
            ui,
            context,
            shipyard,
            inventory,
            our_station,
            player_commands,
            &mut windows.ship_templates,
        );
    }
    if let Some(ship) = item.ship {
        let templates = context.ship_templates.get();
        draw_stats(ui, templates.get_by_id(&ship.config_id()).unwrap());
    }
    if let Some(station) = item.station {
        station::draw_construction_site(ui, context, station);
    }

    if let Some(task_queue) = item.task_queue {
        tasks::draw_tasks(ui, context, task_queue, our_ship, player_commands);
    }
    if let Some(ship) = our_ship {
        draw_self_destruct_button(ui, ship, player_commands);
    }

    if let Some(colony) = item.colony {
        if let Ok(colony) = context.colonies.get(colony.colony().into()) {
            colony::draw_owner(ui, context, &colony);
            draw_details(ui, context, &colony, selection, player_commands, windows);
        }
    } else if let Some(celestial) = item.celestial.filter(|_| item.planet.is_some()) {
        colony::draw_free_planet(ui, context, item.entity, celestial, player_commands);
    }
}

fn draw_sector(ui: &mut Ui, context: &DetailsContext, item: &SelectableComponentsItem) {
    // Ships inside a gate aren't there yet
    let is_using_gate = item
        .task_queue
        .and_then(|x| x.active_task())
        .is_some_and(|x| matches!(x.kind, TaskKind::UseGate { .. }));
    if let Some(position) = item.position
        && !is_using_gate
    {
        ui.label(format!("In sector {}", context.name_of(position.sector)));
    }
}

/// Everyone moves up by one row whenever a ship is done, so nobody suddenly appears somewhere else.
fn draw_interaction_queue(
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
    for (bay, name) in [(BayKind::Ore, "Ore"), (BayKind::Gas, "Gas")] {
        let (used, capacity) = inventory.usage_of(bay);
        if capacity > 0 {
            ui.label(format!("{name} only: {used}/{capacity}"));
        }
    }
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

/// Unlike with the menu for right clicks, there's no need to choose anything. It's gone right away.
fn draw_drop_button(
    ui: &mut Ui,
    context: &DetailsContext,
    entity: Entity,
    ship: PersistentShipId,
    inventory: &Inventory,
    player_commands: &mut PlayerCommandWriter,
) {
    let has_cargo = inventory.inventory().values().any(|x| x.current > 0);
    let has_space = context.able_to_jettison.contains(entity);
    let icon = context.icons.cargo_crate;
    let button = egui::Button::image_and_text(icon, "Drop All Cargo");
    let response = ui
        .add_enabled(has_cargo && has_space, button)
        .on_hover_text("Leaves everything behind right here, and cancels all tasks")
        .on_disabled_hover_text(match has_cargo {
            true => "Not possible inside a station or a gate",
            false => "There's nothing on board",
        });
    if response.clicked() {
        player_commands.send(PlayerCommand::JettisonCargo { ship });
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

fn draw_celestial(
    ui: &mut Ui,
    celestial: &Celestial,
    is_star: bool,
    planet_surface: Option<&PlanetSurface>,
) {
    ui.label(format!("Mass: {}", celestial.mass));
    if is_star {
        ui.label(format!("Class: {}", SpectralClass::new(celestial.mass)));
    }
    if let Some(surface) = planet_surface {
        ui.label(format!("Surface: {surface}"));
    }
}

fn draw_health(ui: &mut Ui, health: &Health, now: CurrentSimulationTimestamp) {
    ui.label(format!("Hull: {} / {}", health.hull(), health.max_hull()));
    if health.max_shield() > 0 {
        let shield = health.shield(now);
        ui.label(format!("Shield: {shield} / {}", health.max_shield()));
    }
}

fn draw_stats(ui: &mut Ui, configuration: &ShipConfiguration) {
    ui.heading("Stats");
    ui.label(format!(
        "Template: {} (v{})",
        configuration.design.name, configuration.id.version
    ));
    draw_ship_stats(ui, &configuration.computed_stats);
}

fn draw_self_destruct_button(
    ui: &mut Ui,
    ship: PersistentShipId,
    player_commands: &mut PlayerCommandWriter,
) {
    ui.separator();
    // The button is inside a menu, so nobody will press it by accident.
    ui.menu_button("Self-Destruct", |ui| {
        if ui.button("Destroy this ship").clicked() {
            player_commands.send(PlayerCommand::DestroyShip { ship });
        }
    });
}
