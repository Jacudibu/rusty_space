use crate::station_planner::{draw_build_order_editor, draw_expected_result};
use bevy::app::App;
use bevy::camera::visibility::RenderLayers;
use bevy::ecs::query::QueryData;
use bevy::ecs::system::SystemParam;
use bevy::input::InputSystems;
use bevy::platform::collections::{HashMap, HashSet};
use bevy::prelude::{
    AppExtStates, AssetId, AssetServer, ButtonInput, Camera, Camera2d, Commands, Entity, Image,
    IntoScheduleConfigs, KeyCode, MessageReader, MessageWriter, Name, NextState, Plugin, PreUpdate,
    Query, Res, ResMut, Resource, Startup, With, on_message,
};
use bevy_egui::egui::load::SizedTexture;
use bevy_egui::egui::{Align2, Shadow, Ui};
use bevy_egui::input::egui_wants_any_keyboard_input;
use bevy_egui::{
    EguiContexts, EguiGlobalSettings, EguiPrimaryContextPass, EguiStartupSet, EguiTextureHandle,
    PrimaryEguiContext, egui,
};
use common::components::interaction_queue::InteractionQueue;
use common::components::production_facility::ProductionFacility;
use common::components::ship_velocity::ShipVelocity;
use common::components::shipyard::Shipyard;
use common::components::task_kind::TaskKind;
use common::components::task_queue::TaskQueue;
use common::components::{
    Asteroid, ConstructionSite, ConstructionSiteStatus, DockingBay, Gate, InSector,
    LocalPlayerFaction, Owner, SelectableEntity, Ship, Station, StationExtensions,
};
use common::constants::BevyResult;
use common::events::{ChangeBuildOrderMessage, DestroyShipMessage};
use common::session_data::ship_configs::ShipConfigurationAddedEvent;
use common::session_data::{
    SessionData, ShipConfigId, ShipConfiguration, ShipConfigurationManifest,
};
use common::simulation_time::SimulationTime;
use common::states::MouseCursorOverUiState;
use common::stock_planner::StockPlanner;
use common::types::sprite_handles::SpriteHandles;
use economy::ExchangeWareData;
use economy::{BuyOrders, Inventory, SellOrders, TradeOrder};
use game_data::{
    AsteroidDataId, AsteroidManifest, ConstructableModules, GameData, IRON_ASTEROID_ID,
};
use player_input::{EntityIsSelected, MouseCursor};
use ship_ai::{
    TaskCancellationWhileActiveRequest, TaskCancellationWhileInQueueRequest, TaskKindExt,
};

pub struct GUIPlugin;
impl Plugin for GUIPlugin {
    fn build(&self, app: &mut App) {
        app.init_state::<MouseCursorOverUiState>()
            .insert_resource(GuiDataCache {
                ships_configs: Default::default(),
            })
            .add_systems(
                Startup,
                (
                    spawn_egui_camera,
                    initialize
                        .after(EguiStartupSet::InitContexts)
                        .after(crate::initialize_data),
                )
                    .chain(),
            )
            .add_systems(PreUpdate, detect_mouse_cursor_over_ui)
            .add_systems(
                PreUpdate,
                ignore_shortcuts_while_typing
                    .after(InputSystems)
                    .run_if(egui_wants_any_keyboard_input),
            )
            // .add_observer(configure_egui)
            .add_systems(
                EguiPrimaryContextPass,
                (
                    draw_sector_info,
                    list_selection_icons_and_counts,
                    list_selection_details,
                    on_ship_configuration_added.run_if(on_message::<ShipConfigurationAddedEvent>),
                ),
            );
    }
}

struct SelectableCount {
    pub asteroids: HashMap<AsteroidDataId, u32>,
    pub gates: u32,
    pub stations: u32,
    pub ships: HashMap<ShipConfigId, u32>,
    pub planets: u32,
    pub stars: u32,
}

impl SelectableCount {
    // TODO: manifest argument results should just be cached somewhere
    pub fn new(asteroid_manifest: &AsteroidManifest, gui_data: &GuiDataCache) -> Self {
        Self {
            asteroids: asteroid_manifest.iter().map(|(id, _)| (*id, 0)).collect(),
            gates: 0,
            ships: gui_data.ships_configs.iter().map(|id| (*id, 0)).collect(),
            stations: 0,
            planets: 0,
            stars: 0,
        }
    }

    pub fn total(&self) -> u32 {
        self.stations
            + self.ships.values().sum::<u32>()
            + self.gates
            + self.asteroids.values().sum::<u32>()
            + self.stars
            + self.planets
    }

    pub fn add(mut self, selectable_entity: &SelectableEntity) -> Self {
        match selectable_entity {
            SelectableEntity::Asteroid(id) => *self.asteroids.get_mut(id).unwrap() += 1,
            SelectableEntity::Gate => self.gates += 1,
            SelectableEntity::Celestial => self.planets += 1,
            SelectableEntity::Ship(id) => *self.ships.get_mut(id).unwrap() += 1,
            SelectableEntity::Star => self.stars += 1,
            SelectableEntity::Station => self.stations += 1,
        }
        self
    }
}

#[derive(Resource)]
pub struct UiIcons {
    pub asteroids: HashMap<AsteroidDataId, SizedTexture>,
    pub gate: SizedTexture,
    pub planet: SizedTexture,
    pub ships: HashMap<ShipConfigId, SizedTexture>,
    pub star: SizedTexture,
    pub station: SizedTexture,

    pub awaiting_signal: SizedTexture,
    pub construct: SizedTexture,
    pub idle: SizedTexture,
    pub move_to: SizedTexture,
    pub buy: SizedTexture,
    pub sell: SizedTexture,
    pub dock_at: SizedTexture,
    pub undock: SizedTexture,
}

impl UiIcons {
    pub fn get_selectable(&self, selectable: &SelectableEntity) -> SizedTexture {
        match selectable {
            SelectableEntity::Asteroid(id) => self.asteroids[id],
            SelectableEntity::Gate => self.gate,
            SelectableEntity::Celestial => self.planet,
            SelectableEntity::Ship(id) => self.ships[id],
            SelectableEntity::Star => self.star,
            SelectableEntity::Station => self.station,
        }
    }

    pub fn get_task_icon(&self, task: &TaskKind) -> SizedTexture {
        match task {
            TaskKind::UseGate { .. } => self.move_to,
            TaskKind::MoveToEntity { .. } => self.move_to,
            TaskKind::MoveToPosition { .. } => self.move_to,
            TaskKind::MoveToSector { .. } => self.move_to,
            TaskKind::ExchangeWares { data } => match data.exchange_data {
                ExchangeWareData::Buy(_, _) => self.buy,
                ExchangeWareData::Sell(_, _) => self.sell,
            },
            TaskKind::MineAsteroid { .. } => *self.asteroids.get(&IRON_ASTEROID_ID).unwrap(),
            TaskKind::HarvestGas { .. } => self.planet,
            TaskKind::AwaitingSignal { .. } => self.awaiting_signal,
            TaskKind::RequestAccess { .. } => self.awaiting_signal,
            TaskKind::DockAtEntity { .. } => self.dock_at,
            TaskKind::Undock { .. } => self.undock,
            TaskKind::Construct { .. } => self.construct,
        }
    }
}

const ICON_SIZE: [f32; 2] = [16.0, 16.0];

fn spawn_egui_camera(mut commands: Commands, mut egui_global_settings: ResMut<EguiGlobalSettings>) {
    egui_global_settings.auto_create_primary_context = false;

    commands.spawn((
        PrimaryEguiContext,
        Camera2d,
        // Setting RenderLayers to none makes sure we won't render anything apart from the UI.
        RenderLayers::none(),
        Camera {
            order: 999,
            ..Default::default()
        },
    ));
}

fn initialize(
    mut contexts: EguiContexts,
    mut commands: Commands,
    sprites: Res<SpriteHandles>,
    asset_server: Res<AssetServer>,
    asteroid_manifest: Res<AsteroidManifest>,
) -> BevyResult {
    contexts
        .ctx_mut()?
        .all_styles_mut(|style| style.visuals.window_shadow = Shadow::NONE);

    let awaiting_signal = EguiTextureHandle::Weak(
        asset_server
            .load("sprites/task_icons/awaiting_signal.png")
            .id(),
    );
    let idle = EguiTextureHandle::Weak(asset_server.load("sprites/task_icons/idle.png").id());
    let move_to = EguiTextureHandle::Weak(asset_server.load("sprites/task_icons/move_to.png").id());
    let dock_at = EguiTextureHandle::Weak(asset_server.load("sprites/task_icons/move_to.png").id()); // TODO
    let undock = EguiTextureHandle::Weak(asset_server.load("sprites/task_icons/move_to.png").id()); // TODO
    let buy = EguiTextureHandle::Weak(asset_server.load("sprites/task_icons/buy.png").id());
    let sell = EguiTextureHandle::Weak(asset_server.load("sprites/task_icons/sell.png").id());
    let construct =
        EguiTextureHandle::Weak(asset_server.load("sprites/construction_site.png").id());

    let icons = UiIcons {
        asteroids: asteroid_manifest
            .iter()
            .map(|(id, data)| (*id, create_icon(&mut contexts, data.sprite.id())))
            .collect(),
        ships: HashMap::default(),
        gate: create_icon(&mut contexts, sprites.gate.id()),
        planet: create_icon(&mut contexts, sprites.planet.id()),
        star: create_icon(&mut contexts, sprites.star.id()),
        station: create_icon(&mut contexts, sprites.station.id()),
        awaiting_signal: SizedTexture::new(contexts.add_image(awaiting_signal), ICON_SIZE),
        idle: SizedTexture::new(contexts.add_image(idle), ICON_SIZE),
        move_to: SizedTexture::new(contexts.add_image(move_to), ICON_SIZE),
        dock_at: SizedTexture::new(contexts.add_image(dock_at), ICON_SIZE),
        undock: SizedTexture::new(contexts.add_image(undock), ICON_SIZE),
        buy: SizedTexture::new(contexts.add_image(buy), ICON_SIZE),
        sell: SizedTexture::new(contexts.add_image(sell), ICON_SIZE),
        construct: SizedTexture::new(contexts.add_image(construct), ICON_SIZE),
    };

    commands.insert_resource(icons);
    Ok(())
}

fn create_icon(contexts: &mut EguiContexts, asset: AssetId<Image>) -> SizedTexture {
    SizedTexture::new(
        contexts.add_image(EguiTextureHandle::Weak(asset)),
        ICON_SIZE,
    )
}

pub fn draw_sector_info(mut context: EguiContexts, mouse_cursor: Res<MouseCursor>) -> BevyResult {
    let Some(sector_pos) = &mouse_cursor.sector_space else {
        return Ok(());
    };

    egui::Window::new("Sector Info")
        .anchor(Align2::CENTER_TOP, egui::Vec2::ZERO)
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .show(context.ctx_mut()?, |ui| {
            ui.set_width(120.0);
            ui.vertical_centered(|ui| {
                ui.label(format!(
                    "Sector {}/{}",
                    sector_pos.coordinates.x, sector_pos.coordinates.y
                ));
                ui.label(format!(
                    "[x: {:>4.0} | y: {:>4.0}]",
                    sector_pos.sector_position.local_position.x,
                    sector_pos.sector_position.local_position.y,
                ))
            });
        });

    Ok(())
}

#[derive(Resource)]
pub struct GuiDataCache {
    ships_configs: HashSet<ShipConfigId>,
}

pub fn on_ship_configuration_added(
    mut events: MessageReader<ShipConfigurationAddedEvent>,
    ship_configs: Res<ShipConfigurationManifest>,
    mut context: EguiContexts,
    mut images: ResMut<UiIcons>,
    mut gui_data: ResMut<GuiDataCache>,
) {
    for event in events.read() {
        gui_data.ships_configs.insert(event.id);
        let data = ship_configs.get_by_id(&event.id).unwrap();
        let image = create_icon(&mut context, data.sprite.id());
        images.ships.insert(event.id, image);
    }
}

pub fn list_selection_icons_and_counts(
    mut context: EguiContexts,
    images: Res<UiIcons>,
    selected: Query<&SelectableEntity, With<EntityIsSelected>>,
    asteroid_manifest: Res<AsteroidManifest>,
    gui_data: Res<GuiDataCache>,
) -> BevyResult {
    let counts = selected.iter().fold(
        SelectableCount::new(&asteroid_manifest, &gui_data),
        |acc, x| acc.add(x),
    );

    if counts.total() == 0 {
        return Ok(());
    }

    egui::Window::new("Selection Icons and Counts")
        .anchor(Align2::CENTER_BOTTOM, egui::Vec2::ZERO)
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .show(context.ctx_mut()?, |ui| {
            ui.horizontal(|ui| {
                if counts.stations > 0 {
                    ui.image(images.station);
                    ui.label(format!("x {}", counts.stations));
                }
                if counts.planets > 0 {
                    ui.image(images.planet);
                    ui.label(format!("x {}", counts.planets));
                }
                if counts.stars > 0 {
                    ui.image(images.star);
                    ui.label(format!("x {}", counts.stars));
                }
                if counts.gates > 0 {
                    ui.image(images.gate);
                    ui.label(format!("x {}", counts.gates));
                }
                for (id, count) in &counts.ships {
                    if count == &0 {
                        continue;
                    }

                    ui.image(images.ships[id]);
                    ui.label(format!("x {}", count));
                }
                for (id, count) in &counts.asteroids {
                    if count == &0 {
                        continue;
                    }

                    ui.image(images.asteroids[id]);
                    ui.label(format!("x {}", count));
                }
            });
        });

    Ok(())
}

#[derive(QueryData)]
struct SelectableComponents {
    entity: Entity,
    selectable: &'static SelectableEntity,
    name: &'static Name,
    ship: Option<&'static Ship>,
    inventory: Option<&'static Inventory>,
    asteroid: Option<&'static Asteroid>,
    ship_velocity: Option<&'static ShipVelocity>,
    task_queue: Option<&'static TaskQueue>,
    buy_orders: Option<&'static BuyOrders>,
    sell_orders: Option<&'static SellOrders>,
    station: Option<&'static Station>,
    extensions: Option<&'static StationExtensions>,
    owner: Option<&'static Owner>,
    production: Option<&'static ProductionFacility>,
    shipyard: Option<&'static Shipyard>,
    gate: Option<&'static Gate>,
    in_sector: Option<&'static InSector>,
    interaction_queue: Option<&'static InteractionQueue>,
    docking_bay: Option<&'static DockingBay>,
}

#[allow(clippy::too_many_arguments)]
fn list_selection_details(
    game_data: GameData,
    session_data: SessionData,
    mut context: EguiContexts,
    simulation_time: Res<SimulationTime>,
    images: Res<UiIcons>,
    gui_data: Res<GuiDataCache>,
    selected: Query<SelectableComponents, With<EntityIsSelected>>,
    buy_orders: Query<&BuyOrders>,
    sell_orders: Query<&SellOrders>,
    construction_sites: Query<&ConstructionSite>,
    constructable_modules: ConstructableModules,
    names: Query<&Name>,
    mut cancellation_writers: TaskCancellationWriters,
    mut build_order_params: BuildOrderParams,
    mut destroy_ship_writer: MessageWriter<DestroyShipMessage>,
) -> BevyResult {
    let counts = selected.iter().fold(
        SelectableCount::new(&game_data.asteroids, &gui_data),
        |acc, x| acc.add(x.selectable),
    );

    if counts.total() == 0 {
        return Ok(());
    }

    if counts.total() == 1 {
        let now = simulation_time.now();
        egui::Window::new("Selection Details")
            .anchor(Align2::LEFT_CENTER, egui::Vec2::ZERO)
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .show(context.ctx_mut()?, |ui| {
                create_scroll_area(ui).show(ui, |ui| {
                    let item = selected.single().unwrap();
                    draw_summary_row(&images, ui, &item);

                    if let Some(in_sector) = item.in_sector {
                        ui.label(format!("In sector {}", get_name(&names, in_sector.sector)));
                    }

                    if let Some(interaction_queue) = item.interaction_queue {
                        ui.label(format!(
                            "Interaction Queue at {}/{}",
                            interaction_queue.currently_interacting(),
                            interaction_queue.maximum_interactions()
                        ));
                    }

                    if let Some(docking_bay) = item.docking_bay {
                        egui::CollapsingHeader::new(format!(
                            "Docking Bay ({}/{})",
                            docking_bay.docked().len(),
                            docking_bay.capacity
                        ))
                        .default_open(true)
                        .id_salt("docking_bay")
                        .show(ui, |ui| {
                            ui.label(format!(
                                "{}/{} slots in use, {} waiting",
                                docking_bay.inbound_ships().len()
                                    + docking_bay.outbound_ships().len(),
                                docking_bay.simultaneous_inbound_and_outbound_capacity,
                                docking_bay.dock_queue().count()
                                    + docking_bay.undock_queue().count(),
                            ));
                            for x in docking_bay.docked().iter() {
                                ui.label(get_name(&names, x));
                            }
                        });
                    }

                    if item.station.is_some() && item.docking_bay.is_none() {
                        ui.label("No Docking Bay");
                    }

                    if let Some(inventory) = item.inventory {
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
                                let item = game_data.items.get_by_ref(item_id).unwrap();
                                let limit = amount
                                    .storage_limit
                                    .map_or(String::new(), |x| format!(" [{x} max]"));
                                ui.label(format!(
                                    "{} x {} (+{}, -{}){limit}",
                                    item.name,
                                    amount.current,
                                    amount.planned_incoming,
                                    amount.planned_selling,
                                ));
                            }
                        }
                    }

                    if let Some(asteroid) = item.asteroid {
                        ui.label(format!(
                            "Material: {}",
                            game_data
                                .items
                                .get_by_ref(&asteroid.ore_item_id)
                                .unwrap()
                                .name
                        ));

                        ui.label(format!("Amount: {}", asteroid.ore_remaining,));
                    }

                    if let Some(extensions) = item.extensions
                        && !(extensions.storage_modules.is_empty()
                            && extensions.docking_modules.is_empty())
                    {
                        ui.heading("Extensions");
                        for (amount, module) in
                            extensions.installed_storage_modules(&constructable_modules)
                        {
                            ui.label(format!("  {amount}x {}", module.name));
                        }
                        for (amount, module) in
                            extensions.installed_docking_modules(&constructable_modules)
                        {
                            ui.label(format!("  {amount}x {}", module.name));
                        }
                    }

                    if let Some(production) = item.production {
                        ui.heading("Production");
                        for (id, module) in &production.modules {
                            let definition = game_data.production_modules.get_by_ref(id).unwrap();
                            ui.label(format!("  {}x {}", module.amount, definition.name));
                            for running in &module.running_recipes {
                                let recipe =
                                    game_data.item_recipes.get_by_ref(&running.recipe).unwrap();
                                if now.has_passed(running.finished_at) {
                                    ui.label(format!(
                                        "    -> {} is waiting for storage space",
                                        recipe.name
                                    ));
                                } else {
                                    ui.label(format!(
                                        "    -> {} in {}",
                                        recipe.name,
                                        now.remaining_time(running.finished_at).as_secs() + 1
                                    ));
                                }
                            }
                            for queued in &module.queued_recipes {
                                let recipe =
                                    game_data.item_recipes.get_by_ref(&queued.recipe).unwrap();
                                ui.label(format!(
                                    "    {} (Queued{})",
                                    recipe.name,
                                    if queued.is_repeating { " [R]" } else { "" }
                                ));
                            }
                        }
                    }

                    if let Some(buy_orders) = item.buy_orders {
                        list_buy_orders(&game_data, ui, buy_orders);
                    }
                    if let Some(sell_orders) = item.sell_orders {
                        list_sell_orders(&game_data, ui, sell_orders);
                    }

                    if let Some(shipyard) = item.shipyard {
                        ui.heading("Ship Construction");
                        for (id, module) in &shipyard.modules {
                            let definition = game_data.shipyard_modules.get_by_ref(id).unwrap();
                            ui.label(format!("{}x {}", module.amount, definition.name));

                            for order in &module.active {
                                let definition = session_data
                                    .ship_configurations
                                    .get_by_id(&order.ship_config)
                                    .unwrap();

                                ui.label(format!(
                                    "  - {} | {}",
                                    definition.name,
                                    now.remaining_time(order.finished_at).as_secs() + 1
                                ));
                            }
                        }
                        if !shipyard.queue.is_empty() {
                            ui.label(format!("Queue: {} Ships", shipyard.queue.len()));
                        }
                    }

                    if let Some(ship) = item.ship {
                        draw_ship_config_stats(
                            ui,
                            session_data
                                .ship_configurations
                                .get_by_id(&ship.config_id())
                                .unwrap(),
                        )
                    }

                    if let Some(station) = item.station
                        && let Some(construction_site_entity) = station.construction_site
                        && let Ok(construction_site) =
                            construction_sites.get(construction_site_entity.into())
                        && let Some(constructable) = construction_site
                            .build_order
                            .first()
                            .and_then(|x| constructable_modules.get(x))
                    {
                        let required_build_power = constructable.required_build_power;
                        let current_build = construction_site.current_build_progress;

                        ui.horizontal(|ui| {
                            ui.image(images.construct);
                            egui::CollapsingHeader::new(format!(
                                "Construction Site ({current_build:.0} / {required_build_power})"
                            ))
                            .default_open(true)
                            .id_salt("construction_site")
                            .show(ui, |ui| {
                                match &construction_site.status {
                                    ConstructionSiteStatus::Ok => {}
                                    ConstructionSiteStatus::MissingMaterials(missing_materials) => {
                                        ui.label("Missing ingredients:");
                                        for x in missing_materials {
                                            ui.label(format!(
                                                "- {}",
                                                game_data.items.get_by_ref(x).unwrap().name
                                            ));
                                        }
                                    }
                                    ConstructionSiteStatus::MissingBuilders => {
                                        ui.label("No builders!");
                                    }
                                }

                                if let Ok(buy_orders) =
                                    buy_orders.get(construction_site_entity.into())
                                {
                                    list_buy_orders(&game_data, ui, buy_orders);
                                }
                                if let Ok(sell_orders) =
                                    sell_orders.get(construction_site_entity.into())
                                {
                                    list_sell_orders(&game_data, ui, sell_orders);
                                }
                            });
                        });
                    }

                    build_order_params.draw(ui, &item, &construction_sites, &constructable_modules);
                    let is_ours = build_order_params.is_ours(&item);

                    if let Some(task_queue) = item.task_queue {
                        ui.heading("Tasks");

                        match task_queue.active_task() {
                            None => {
                                ui.image(images.idle);
                                ui.label("Idle");
                            }
                            Some(task) => {
                                print_task_list_element(
                                    &game_data,
                                    &images,
                                    &names,
                                    ui,
                                    task,
                                    item.entity,
                                    is_ours,
                                    TaskListElementKind::ActiveTask,
                                    &mut cancellation_writers,
                                );
                                for (index, task) in task_queue.queue.iter().enumerate() {
                                    print_task_list_element(
                                        &game_data,
                                        &images,
                                        &names,
                                        ui,
                                        task,
                                        item.entity,
                                        is_ours,
                                        TaskListElementKind::QueueElement { index },
                                        &mut cancellation_writers,
                                    );
                                }
                            }
                        }
                    }

                    if item.ship.is_some() && is_ours {
                        ui.separator();
                        // The button is inside a menu, so nobody will press it by accident.
                        ui.menu_button("Self-Destruct", |ui| {
                            if ui.button("Destroy this ship and its cargo").clicked() {
                                destroy_ship_writer.write(DestroyShipMessage {
                                    ship: item.entity.into(),
                                });
                            }
                        });
                    }
                });
            });

        return Ok(());
    }

    egui::Window::new("Selection Details")
        .anchor(Align2::LEFT_CENTER, egui::Vec2::ZERO)
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .vscroll(true)
        .show(context.ctx_mut()?, |ui| {
            for item in selected.iter() {
                draw_summary_row(&images, ui, &item);
            }
        });

    Ok(())
}

/// Everything that's needed to change the build order of our own stations.
#[derive(SystemParam)]
struct BuildOrderParams<'w> {
    player_faction: Res<'w, LocalPlayerFaction>,
    stock_planner: StockPlanner<'w>,
    writer: MessageWriter<'w, ChangeBuildOrderMessage>,
}

impl BuildOrderParams<'_> {
    fn is_ours(&self, item: &SelectableComponentsItem) -> bool {
        item.owner.is_some_and(|x| self.player_faction.owns(x))
    }

    fn draw(
        &mut self,
        ui: &mut Ui,
        item: &SelectableComponentsItem,
        construction_sites: &Query<&ConstructionSite>,
        modules: &ConstructableModules,
    ) {
        let Some(station) = item.station.filter(|_| self.is_ours(item)) else {
            return;
        };

        let construction_site = station
            .construction_site
            .and_then(|x| construction_sites.get(x.into()).ok());
        let build_order = construction_site.map_or(&[][..], |x| &x.build_order);
        let modules_in_progress = construction_site.map_or(0, |x| x.modules_in_progress());

        egui::CollapsingHeader::new("Expand Station")
            .id_salt("build_order")
            .show(ui, |ui| {
                if let Some(change) =
                    draw_build_order_editor(ui, modules, build_order, modules_in_progress)
                {
                    self.writer.write(ChangeBuildOrderMessage {
                        station: item.entity.into(),
                        change,
                    });
                }
                if !build_order.is_empty()
                    && let Some(extensions) = item.extensions
                {
                    draw_expected_result(
                        ui,
                        &self.stock_planner,
                        modules,
                        item.production,
                        item.shipyard,
                        extensions,
                        build_order,
                    );
                }
            });
    }
}

#[derive(SystemParam)]
struct TaskCancellationWriters<'w> {
    active_task: MessageWriter<'w, TaskCancellationWhileActiveRequest>,
    queued_task: MessageWriter<'w, TaskCancellationWhileInQueueRequest>,
}

/// The entity might have been destroyed already even though something is still referencing it.
fn get_name<'a>(names: &'a Query<&Name>, entity: impl Into<Entity>) -> &'a str {
    names
        .get(entity.into())
        .map_or("[Destroyed]", |name| name.as_str())
}

enum TaskListElementKind {
    ActiveTask,
    QueueElement { index: usize },
}

#[allow(clippy::too_many_arguments)]
fn print_task_list_element(
    game_data: &GameData,
    images: &Res<UiIcons>,
    names: &Query<&Name>,
    ui: &mut Ui,
    task: &TaskKind,
    entity: Entity,
    is_ours: bool,
    task_list_element_kind: TaskListElementKind,
    cancellation_writers: &mut TaskCancellationWriters,
) {
    ui.horizontal(|ui| {
        ui.image(images.get_task_icon(task));
        ui.label(match task {
            TaskKind::UseGate { data } => {
                format!("Using gate to {}", get_name(names, data.exit_sector))
            }
            TaskKind::MoveToEntity { data } => {
                format!("Move to {}", get_name(names, data.target))
            }
            TaskKind::MoveToPosition { data } => {
                format!(
                    "Move to [{:.0},{:.0}]",
                    data.sector_position.local_position.x, data.sector_position.local_position.y
                )
            }
            TaskKind::MoveToSector { data } => {
                format!("Move to {}", get_name(names, data.sector))
            }
            TaskKind::DockAtEntity { data } => {
                format!("Dock at {}", get_name(names, data.target))
            }
            TaskKind::Undock { .. } => "Undock".to_string(),
            TaskKind::ExchangeWares { data } => match data.exchange_data {
                ExchangeWareData::Buy(item_id, amount) => {
                    format!(
                        "Buy {amount}x{}",
                        game_data.items.get_by_ref(&item_id).unwrap().name
                    )
                }
                ExchangeWareData::Sell(item_id, amount) => {
                    format!(
                        "Sell {amount}x{}",
                        game_data.items.get_by_ref(&item_id).unwrap().name
                    )
                }
            },
            TaskKind::MineAsteroid { data } => {
                format!("Mining {}", get_name(names, data.target))
            }
            TaskKind::HarvestGas { data } => {
                format!(
                    "Harvesting {} from {}",
                    game_data.items.get_by_ref(&data.gas).unwrap().name,
                    get_name(names, data.target)
                )
            }
            TaskKind::AwaitingSignal { data } => {
                format!("Awaiting Signal from {}", get_name(names, data.from))
            }
            TaskKind::RequestAccess { data } => {
                format!("Requesting Access to {}", get_name(names, data.target))
            }
            TaskKind::Construct { data } => {
                format!("Constructing {}", get_name(names, data.target))
            }
        });

        if !is_ours {
            return;
        }

        match task_list_element_kind {
            TaskListElementKind::ActiveTask => {
                if task.can_task_be_cancelled_while_active() && ui.button("x").clicked() {
                    cancellation_writers
                        .active_task
                        .write(TaskCancellationWhileActiveRequest {
                            entity: entity.into(),
                        });
                }
            }
            TaskListElementKind::QueueElement { index } => {
                if ui.button("x").clicked() {
                    cancellation_writers
                        .queued_task
                        .write(TaskCancellationWhileInQueueRequest {
                            entity: entity.into(),
                            task_position_in_queue: index,
                        });
                }
            }
        }
    });
}

fn list_sell_orders(game_data: &GameData, ui: &mut Ui, sell_orders: &SellOrders) {
    if sell_orders.is_empty() {
        return;
    }

    ui.heading("Sell Orders");
    for (item_id, data) in sell_orders.orders() {
        ui.label(format!(
            "Selling {}x{} for {}C",
            data.amount,
            game_data.items.get_by_ref(item_id).unwrap().name,
            data.price
        ));
    }
}

fn list_buy_orders(game_data: &GameData, ui: &mut Ui, buy_orders: &BuyOrders) {
    if buy_orders.is_empty() {
        return;
    }

    ui.heading("Buy Orders");
    for (item_id, data) in buy_orders.orders() {
        ui.label(format!(
            "Buying {}x{} for {}C",
            data.amount,
            game_data.items.get_by_ref(item_id).unwrap().name,
            data.price
        ));
    }
}

fn draw_summary_row(images: &UiIcons, ui: &mut Ui, item: &SelectableComponentsItem) {
    ui.horizontal(|ui| {
        ui.image(images.get_selectable(item.selectable));
        ui.label(format!("{} ({})", item.name, item.entity));

        if let Some(task_queue) = item.task_queue
            && let Some(task) = task_queue.active_task()
        {
            ui.image(images.get_task_icon(task));
            if let TaskKind::MoveToEntity { .. } = task
                && let Some(next_task) = task_queue.queue.front()
            {
                ui.image(images.get_task_icon(next_task));
            }
        }

        if let Some(inventory) = item.inventory {
            ui.label(format!("{:.0}%", inventory.ratio() * 100.0));
        }

        if let Some(velocity) = item.ship_velocity {
            ui.label(format!("{:.0}u/s", velocity.forward));
        }
    });
}

fn draw_ship_config_stats(ui: &mut Ui, config: &ShipConfiguration) {
    ui.heading("Stats");
    ui.label(format!(
        "Ship Config: {} (v{})",
        config.name, config.id.version
    ));
    ui.label(format!(
        "Inventory Size: {}",
        config.computed_stats.inventory_size
    ));
    ui.label(format!(
        "Engine: Fw{}|Acc{}|Rot{}|RotAcc{}",
        config.computed_stats.engine.max_speed,
        config.computed_stats.engine.acceleration,
        config.computed_stats.engine.max_angular_speed,
        config.computed_stats.engine.angular_acceleration,
    ));

    if let Some(ore_miner) = config.computed_stats.asteroid_mining_amount {
        ui.label(format!("Ore Mining Strength: {}", ore_miner));
    }
    if let Some(gas_harvester) = config.computed_stats.gas_harvesting_amount {
        ui.label(format!("Gas Harvesting Strength: {}", gas_harvester));
    }
}

/// Creates a scroll area that's only as big as its content, until that doesn't fit on the screen anymore.
pub fn create_scroll_area(ui: &Ui) -> egui::ScrollArea {
    const WINDOW_BORDER: f32 = 20.0;
    let height = ui.ctx().content_rect().height() - WINDOW_BORDER;
    egui::ScrollArea::vertical()
        .max_height(height)
        .min_scrolled_height(height) // Would be limited to the default size of the window otherwise
}

/// Text fields shouldn't trigger any shortcuts. Egui has its own input handling, so it isn't affected by this.
fn ignore_shortcuts_while_typing(mut keys: ResMut<ButtonInput<KeyCode>>) {
    keys.reset_all();
}

pub fn detect_mouse_cursor_over_ui(
    mut egui: EguiContexts,
    mut next_state: ResMut<NextState<MouseCursorOverUiState>>,
) -> BevyResult {
    next_state.set_if_different(if egui.ctx_mut()?.is_pointer_over_egui() {
        MouseCursorOverUiState::OverUI
    } else {
        MouseCursorOverUiState::NotOverUI
    });

    Ok(())
}
