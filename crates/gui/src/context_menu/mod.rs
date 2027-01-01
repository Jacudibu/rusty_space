use crate::fleets::FleetWindow;
use crate::icons::UiIcons;
use crate::selection::role::{name_of_job, remember_role};
use bevy::app::{App, Plugin};
use bevy::ecs::system::SystemParam;
use bevy::platform::collections::HashSet;
use bevy::prelude::{IntoScheduleConfigs, Local, Query, Res, ResMut, Vec2, With, in_state};
use bevy_egui::egui::containers::menu::{
    MenuConfig, MenuState, SubMenu, SubMenuButton, menu_style,
};
use bevy_egui::egui::style::StyleModifier;
use bevy_egui::egui::{
    Align, Button, Context, Id, LayerId, Layout, Popup, PopupCloseBehavior, PopupKind, Ui, pos2,
};
use bevy_egui::{EguiContexts, EguiPrimaryContextPass};
use common::commands::TaskInsertionMode;
use common::components::Ship;
use common::components::task_queue::TaskQueue;
use common::constants::BevyResult;
use common::session_data::{Fleet, FleetId, FleetOrder, Fleets};
use common::states::ApplicationState;
use common::types::entity_wrappers::WreckEntity;
use common::types::persistent_entity_id::{ComponentWithPersistentId, PersistentShipId};
use common::types::ship_role::ShipRole;
use common::types::trade_assignment::{SuppliedBuilding, TradeAssignment, TradeJob};
use exchange::draw_exchanges;
use game_data::ItemManifest;
use orders::{Order, Targets};
use player_commands::{
    PlayerCommand, PlayerCommandWriter, PossibleExchange, PossibleOrders, RequestedTask,
};
use player_input::{
    ContextMenu, InSelectedFleet, OpenedContextMenu, SelectedFleet, SelectedShips, WaypointHandles,
};
use ship_ai::CannotRecycle;

mod exchange;
mod orders;

/// Lets the player choose what the selected ships should do with whatever is below the mouse.
pub struct ContextMenuPlugin;
impl Plugin for ContextMenuPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            EguiPrimaryContextPass,
            draw_context_menu.run_if(in_state(ApplicationState::InGame)),
        );
    }
}

/// What the player has picked.
enum Choice {
    /// Everyone who isn't part of this just continues with whatever they were doing.
    GiveTasks(Vec<(Vec<PersistentShipId>, RequestedTask)>),
    /// All selected ships are going to work for this building.
    Assign(Vec<PersistentShipId>, TradeAssignment),
    RemoveWaypoints,
    /// All ships of the selected fleet are going to do this together.
    CommandFleet(FleetId, FleetOrder),
}

fn draw_context_menu(
    mut egui: EguiContexts,
    mut menu: ResMut<ContextMenu>,
    mut content: MenuContent,
    mut waypoint_handles: ResMut<WaypointHandles>,
    mut fleets: ResMut<FleetWindow>,
    mut commands: PlayerCommandWriter,
) -> BevyResult {
    let Some(opened) = menu.opened() else {
        return Ok(());
    };

    let context = egui.ctx_mut()?;
    let Vec2 { x, y } = opened.screen_position;
    let popup = Popup::new(
        // Nothing gets carried over from the previous menu
        Id::new(("context menu", menu.id())),
        context.clone(),
        pos2(x, y),
        LayerId::background(),
    )
    .kind(PopupKind::Menu)
    .layout(Layout::top_down_justified(Align::Min))
    .style(menu_style)
    .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
    .show(|ui| match content.fleet.get() {
        // Clicking on anything else would have deselected the fleet
        Some(id) => {
            let ours = fleets.fleets(&commands, &content.fleets);
            let fleet = ours.into_iter().find(|(x, _)| *x == id);
            content.draw_for_fleet(ui, opened, &fleet?)
        }
        None => content.draw(ui, opened),
    });
    let Some(popup) = popup else {
        return Ok(());
    };

    let insertion_mode = match is_urgent(context) {
        true => TaskInsertionMode::Prepend,
        false => TaskInsertionMode::Append,
    };
    let is_done = popup.inner.is_some() || popup.response.should_close();
    match popup.inner {
        Some(Choice::GiveTasks(tasks)) => {
            for (ships, task) in tasks {
                commands.send(PlayerCommand::GiveTask {
                    ships,
                    task,
                    insertion_mode,
                });
            }
        }
        Some(Choice::Assign(ships, assignment)) => {
            for ship in ships {
                let role = ShipRole::AssignedTrade(assignment);
                let command = commands.send(PlayerCommand::ChangeRole {
                    ship,
                    role,
                    cancel_tasks: false,
                });
                remember_role(context, ship, role, command);
            }
        }
        Some(Choice::RemoveWaypoints) => waypoint_handles.remove(opened.waypoints.iter().copied()),
        Some(Choice::CommandFleet(fleet, order)) => {
            let command = PlayerCommand::GiveFleetOrder {
                fleet,
                order,
                insertion_mode,
            };
            fleets.send(&mut commands, command);
        }
        None => {}
    }
    if is_done {
        menu.close();
    }
    Ok(())
}

/// Whether ships should do this right away, instead of finishing everything else first.
fn is_urgent(context: &Context) -> bool {
    context.input(|x| x.modifiers.ctrl)
}

#[derive(SystemParam)]
struct MenuContent<'w, 's> {
    ships: SelectedShips<'w, 's>,
    fleet: Res<'w, SelectedFleet>,
    fleets: Res<'w, Fleets>,
    ships_in_fleet: Query<'w, 's, &'static Ship, With<InSelectedFleet>>,
    targets: Targets<'w, 's>,
    possible_orders: PossibleOrders<'w, 's>,
    icons: Res<'w, UiIcons>,
    items: Res<'w, ItemManifest>,
    /// The mouse easily ends up somewhere else whilst moving a slider. True until it's back.
    is_mouse_astray: Local<'s, bool>,
}

impl MenuContent<'_, '_> {
    fn draw(&mut self, ui: &mut Ui, menu: &OpenedContextMenu) -> Option<Choice> {
        let ships: Vec<_> = self.ships.iter().map(|(_, ship, _)| ship.id()).collect();
        let mut choice = None;

        self.targets.draw_name(ui, menu);
        ui.separator();
        if let Some(order) = self.targets.move_there(menu) {
            let is_drawn = self.draw_order(ui, order, &ships, &mut choice);
            if !is_drawn {
                // Nobody has to wonder why there's nothing to choose from
                ui.label("There's no way to get there");
            }
        }
        for order in self.targets.other_orders(menu) {
            self.draw_order(ui, order, &ships, &mut choice);
        }
        if let Some(station) = self.targets.our_station(menu) {
            let exchanges = self.possible_orders.exchanges(station, &ships);
            let names = ("Exchange Goods", "Nothing to load or unload");
            self.draw_exchanges(ui, names, &exchanges, ships.len(), &mut choice);
        }
        if let Some((ship, id)) = self.targets.our_ship(menu)
            && ships.iter().any(|x| *x != id)
        {
            let exchanges = self.possible_orders.transfers(ship, &ships);
            let names = ("Exchange Goods", "Nothing to load or unload");
            self.draw_exchanges(ui, names, &exchanges, ships.len(), &mut choice);
        }
        if let Some(cargo_crate) = self.targets.cargo_crate(menu) {
            let exchanges = self.possible_orders.transfers(cargo_crate, &ships);
            let names = ("Exchange Goods", "No space left, and nothing to unload");
            self.draw_exchanges(ui, names, &exchanges, ships.len(), &mut choice);
        }
        if let Some(wreck) = self.targets.wreck(menu) {
            self.draw_recycling(ui, wreck, &ships, &mut choice);
            let exchanges = self.possible_orders.transfers(wreck, &ships);
            // Most of them don't have any cargo
            if !exchanges.is_empty() {
                let names = ("Take Cargo", "Nothing left");
                self.draw_exchanges(ui, names, &exchanges, ships.len(), &mut choice);
            }
        }
        if let Some(position) = self.targets.empty_space(menu) {
            let drops = self.possible_orders.drops(position, &ships);
            // Most clicks are only about where to go
            if !drops.is_empty() {
                let names = ("Drop Cargo", "Nothing on board");
                self.draw_exchanges(ui, names, &drops, ships.len(), &mut choice);
            }
        }
        if let Some((generator, is_dormant)) = self.targets.generator(menu) {
            let supplies = self.possible_orders.supplies(generator, &ships);
            let names = match is_dormant {
                true => ("Claim Sector", "Ships need to have energy cells on board"),
                false => ("Supply Generator", "No energy cells, or no space for them"),
            };
            self.draw_exchanges(ui, names, &supplies, ships.len(), &mut choice);
        }
        if let Some(gate) = self.targets.closed_gate(menu) {
            let supplies = self.possible_orders.supplies(gate, &ships);
            let names = ("Deliver Goods", "Nothing on board that's still needed");
            self.draw_exchanges(ui, names, &supplies, ships.len(), &mut choice);
        }

        if let Some(building) = self.targets.building(menu) {
            self.draw_assignments(ui, building, &ships, &mut choice);
        }

        if !menu.waypoints.is_empty() {
            let affected_ships: HashSet<_> = menu.waypoints.iter().map(|x| x.ship).collect();
            let text = with_count("Remove Waypoint", affected_ships.len(), ships.len());
            ui.separator();
            let button = Button::image_and_text(self.icons.cancel, text);
            if ui.add(button).clicked() {
                choice = Some(Choice::RemoveWaypoints);
            }
        }

        let has_tasks = |queue: &TaskQueue| queue.iter().next().is_some();
        if self.ships.iter().any(|(_, _, queue)| has_tasks(queue)) {
            ui.separator();
            if is_urgent(ui.ctx()) {
                ui.strong("This will be done first");
            } else {
                ui.label("Hold Ctrl to do this first");
            }
        }
        choice
    }

    /// Fleets only care about the big picture.
    fn draw_for_fleet(
        &mut self,
        ui: &mut Ui,
        menu: &OpenedContextMenu,
        (id, fleet): &(FleetId, Fleet),
    ) -> Option<Choice> {
        let mut choice = None;
        self.targets.draw_name(ui, menu);
        ui.separator();
        let mut orders = Vec::new();
        if let Some(position) = &menu.position {
            let ships: Vec<_> = self.ships_in_fleet.iter().map(|x| x.id()).collect();
            let task = RequestedTask::MoveToPosition {
                position: position.clone(),
            };
            let is_reachable = ships.is_empty()
                || !self
                    .possible_orders
                    .who_is_able_to(&task, &ships)
                    .is_empty();
            if is_reachable {
                orders.extend(self.targets.attack(menu));
                orders.extend(self.targets.fleet_orders(position));
            } else {
                ui.label("There's no way to get there");
            }
        }
        orders.extend(self.targets.escort(menu));
        for order in orders {
            let button = ui
                .add(Button::image_and_text(order.icon, order.name))
                .on_hover_text(order.description);
            if button.clicked() {
                choice = Some(Choice::CommandFleet(*id, order.order));
            }
        }
        if !fleet.orders().is_empty() || fleet.is_resupplying() {
            let is_replaced = !fleet.is_resupplying()
                && fleet.orders().len() == 1
                && fleet.order().is_some_and(FleetOrder::is_endless);
            ui.separator();
            if is_urgent(ui.ctx()) {
                ui.strong("This will be done first");
            } else if is_replaced {
                // It would never be done with the current one
                ui.label("Hold Ctrl to return to the current order after that");
            } else {
                ui.label("Hold Ctrl to do this first");
            }
        }
        choice
    }

    /// Skips everything none of the ships is able to do.
    ///
    /// # Returns
    /// Whether there was something to draw.
    fn draw_order(
        &mut self,
        ui: &mut Ui,
        order: Order,
        ships: &[PersistentShipId],
        choice: &mut Option<Choice>,
    ) -> bool {
        let able_ships = self.possible_orders.who_is_able_to(&order.task, ships);
        if able_ships.is_empty() {
            return false;
        }
        let text = with_count(&order.name, able_ships.len(), ships.len());
        if ui.add(Button::image_and_text(order.icon, text)).clicked() {
            *choice = Some(Choice::GiveTasks(vec![(able_ships, order.task)]));
        }
        true
    }

    /// It only takes a single ship to get it to a station, so this one doesn't count them.
    fn draw_recycling(
        &mut self,
        ui: &mut Ui,
        wreck: WreckEntity,
        ships: &[PersistentShipId],
        choice: &mut Option<Choice>,
    ) {
        let button = Button::image_and_text(self.icons.tug, "Haul to Recycling Station");
        match self.possible_orders.recycle(wreck, ships) {
            Ok((ship, task)) => {
                if ui.add(button).clicked() {
                    *choice = Some(Choice::GiveTasks(vec![(vec![ship], task)]));
                }
            }
            // That's most of them
            Err(CannotRecycle::NoTractorBeam) => {}
            Err(error) => {
                let reason = match error {
                    CannotRecycle::NoStation => {
                        "None of our stations within reach has a recycling module and enough power"
                    }
                    CannotRecycle::AlreadyThere => {
                        "It's already close enough to one of our recycling stations"
                    }
                    _ => "It's out of reach, or already on its way to a station",
                };
                ui.add_enabled(false, button).on_disabled_hover_text(reason);
            }
        }
    }

    /// Lists every job in which ships only trade for this building.
    fn draw_assignments(
        &self,
        ui: &mut Ui,
        building: SuppliedBuilding,
        ships: &[PersistentShipId],
        choice: &mut Option<Choice>,
    ) {
        let button = Button::image_and_text(self.icons.assign, "Assign Ships")
            .right_text(SubMenuButton::RIGHT_ARROW);
        SubMenuButton::from_button(button).ui(ui, |ui| {
            for job in TradeJob::ALL {
                if let Some(assignment) = job.assign_to(building)
                    && ui.button(name_of_job(job)).clicked()
                {
                    *choice = Some(Choice::Assign(ships.to_vec(), assignment));
                }
            }
        });
    }

    /// The second name is displayed in case there's nothing to exchange.
    fn draw_exchanges(
        &mut self,
        ui: &mut Ui,
        (name, name_if_empty): (&str, &str),
        exchanges: &[PossibleExchange],
        ships: usize,
        choice: &mut Option<Choice>,
    ) {
        let able_ships: HashSet<_> = exchanges.iter().flat_map(|x| x.ships()).collect();
        let text = match able_ships.len() {
            0 => name.to_string(),
            count => with_count(name, count, ships),
        };
        let button = Button::image_and_text(self.icons.exchange, text)
            .right_text(SubMenuButton::RIGHT_ARROW);
        let config = MenuConfig::new()
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            // Menus remove everything that makes it possible to recognize a button, unless all of them are below each other
            .style(StyleModifier::default());
        let (button, submenu) = SubMenuButton::from_button(button)
            .config(config)
            .ui(ui, |ui| {
                if exchanges.is_empty() {
                    ui.label(name_if_empty);
                }
                draw_exchanges(ui, &self.icons, &self.items, exchanges, ships)
            });

        let Some(submenu) = submenu else {
            *self.is_mouse_astray = false;
            return;
        };

        let is_moving_slider = ui.ctx().dragged_id().is_some();
        let is_back = submenu.response.contains_pointer();
        *self.is_mouse_astray = is_moving_slider || (*self.is_mouse_astray && !is_back);
        if *self.is_mouse_astray {
            // Pointing at one of the other entries would close the submenu otherwise
            MenuState::from_ui(ui, |state, _| {
                state.open_item = Some(SubMenu::id_from_widget_id(button.id));
            });
        }
        if let Some(tasks) = submenu.inner {
            let tasks = tasks.into_iter().map(|(ship, task)| (vec![ship], task));
            *choice = Some(Choice::GiveTasks(tasks.collect()));
        }
    }
}

/// Adds how many of the ships are going to do this, unless that's all of them.
fn with_count(name: &str, count: usize, ships: usize) -> String {
    match count == ships {
        true => name.to_string(),
        false => format!("{name} ({count} of {ships} ships)"),
    }
}
