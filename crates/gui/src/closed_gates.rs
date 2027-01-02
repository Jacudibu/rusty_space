//! Lists all gates that are still closed, so nobody has to look for them on the map.

use crate::button_bar;
use crate::icons::UiIcons;
use crate::scroll_area::draw_visible_rows_of_height;
use crate::selection::gate::{draw_open_button, draw_supply_box_of_gate, hint_about};
use crate::selection::widgets::{shorten, weak_color};
use crate::station_window::{INCREASE_COLOR, draw_close_button};
use bevy::app::{App, Plugin, Update};
use bevy::ecs::query::QueryData;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{
    ButtonInput, Commands, Entity, IntoScheduleConfigs, KeyCode, Name, OnExit, Query, Res, ResMut,
    Resource, in_state,
};
use bevy_egui::egui::{
    self, Align, Align2, CursorIcon, Label, Layout, RichText, Sense, Ui, UiBuilder, Vec2,
};
use bevy_egui::{EguiContexts, EguiPrimaryContextPass};
use common::components::{ClosedGate, Gate, UnexploredGate};
use common::constants::BevyResult;
use common::sector_ownership::SectorOwnership;
use common::states::ApplicationState;
use common::types::persistent_entity_id::ComponentWithPersistentId;
use economy::Inventory;
use game_data::{GameData, ItemId};
use map_generation::CurrentMap;
use player_commands::PlayerCommandWriter;
use player_input::Selection;

const TOGGLE_KEY: KeyCode = KeyCode::KeyQ;
const SIZE: Vec2 = egui::vec2(400.0, 690.0);
/// Its name, the goods, and everything players are able to do about it.
const LINES: f32 = 3.0;
const LINE_HEIGHT: f32 = 22.0;
/// Above the first and below the last line of a gate.
const ROW_PADDING: f32 = 6.0;
const ROW_HEIGHT: f32 = LINES * LINE_HEIGHT + 2.0 * ROW_PADDING;
/// Next to the list.
const SCROLL_BAR: f32 = 12.0;

pub struct ClosedGatePlugin;
impl Plugin for ClosedGatePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ClosedGateWindow>()
            .add_systems(OnExit(ApplicationState::InGame), reset)
            .add_systems(Update, toggle.run_if(in_state(ApplicationState::InGame)))
            .add_systems(
                EguiPrimaryContextPass,
                draw_window.run_if(in_state(ApplicationState::InGame)),
            );
    }
}

#[derive(Resource, Default)]
pub struct ClosedGateWindow {
    pub is_open: bool,
}

/// Other universes have other gates.
fn reset(mut commands: Commands) {
    commands.insert_resource(ClosedGateWindow::default());
}

fn toggle(keys: Res<ButtonInput<KeyCode>>, mut window: ResMut<ClosedGateWindow>) {
    if keys.just_pressed(TOGGLE_KEY) {
        window.is_open = !window.is_open;
    }
}

#[derive(QueryData)]
struct ClosedGateComponents {
    entity: Entity,
    name: &'static Name,
    gate: &'static Gate,
    closed_gate: &'static ClosedGate,
    inventory: &'static Inventory,
    unexplored: Option<&'static UnexploredGate>,
}

/// A gate, and what the player is able to do about it.
struct Row<'w, 's> {
    gate: ClosedGateComponentsItem<'w, 's>,
    is_ready: bool,
    may_open: bool,
    price: u64,
}

/// Sectors only exist once somebody has discovered them, and the same goes for their gates.
#[derive(SystemParam)]
struct ClosedGates<'w, 's> {
    gates: Query<'w, 's, ClosedGateComponents>,
    ownership: SectorOwnership<'w, 's>,
    data: GameData<'w>,
    map: CurrentMap<'w>,
    icons: Res<'w, UiIcons>,
}

impl ClosedGates<'_, '_> {
    /// The ones that are ready come first, followed by the cheapest ones. Nothing else changes the order, so that no gate
    /// moves away from the mouse after a click on its box.
    fn rows(&self, player_commands: &PlayerCommandWriter) -> Vec<Row<'_, '_>> {
        let faction = player_commands.faction();
        let rows = self.gates.iter().map(|gate| {
            let goods = gate.closed_gate.required_goods.iter();
            let price = |item: &ItemId| u64::from(self.data.items[item].price.max);
            Row {
                is_ready: gate.closed_gate.is_ready(gate.inventory),
                may_open: self.ownership.may_open(faction, gate.entity.into()),
                price: goods.map(|(x, amount)| price(x) * u64::from(*amount)).sum(),
                gate,
            }
        });
        let mut rows: Vec<_> = rows.collect();
        rows.sort_by_cached_key(|x| {
            let name = x.gate.name.to_string();
            (!x.may_open, !x.is_ready, x.price, name, x.gate.gate.id())
        });
        rows
    }

    fn draw_row(
        &self,
        ui: &mut Ui,
        row: &Row,
        selection: &mut Selection,
        player_commands: &mut PlayerCommandWriter,
    ) {
        let gate = &row.gate;
        let is_selected = selection.iter().any(|x| x == gate.entity);
        let response = ui.interact(ui.max_rect(), ui.id().with(gate.entity), Sense::click());
        let visuals = ui.visuals();
        let radius = visuals.widgets.hovered.corner_radius;
        let color = if is_selected {
            Some(visuals.selection.bg_fill)
        } else {
            (response.hovered()).then_some(visuals.widgets.hovered.weak_bg_fill)
        };
        if let Some(color) = color {
            ui.painter().rect_filled(response.rect, radius, color);
        }
        let line = visuals.widgets.noninteractive.bg_stroke;
        let bottom = response.rect.bottom() + 1.0;
        ui.painter().hline(response.rect.x_range(), bottom, line);
        // Being able to mark the text would get in the way of clicking on it
        ui.style_mut().interaction.selectable_labels = false;
        if is_selected {
            let color = ui.visuals().strong_text_color();
            ui.visuals_mut().override_text_color = Some(color);
        }

        let inner = response.rect.shrink2(egui::vec2(8.0, ROW_PADDING));
        let mut draw_line = |index: u8, draw: &mut dyn FnMut(&mut Ui)| {
            let top = inner.top() + f32::from(index) * LINE_HEIGHT;
            let rect = inner.with_min_y(top).with_max_y(top + LINE_HEIGHT);
            let builder = UiBuilder::new().id_salt(index).max_rect(rect);
            let layout = Layout::left_to_right(Align::Center);
            draw(&mut ui.new_child(builder.layout(layout)));
        };
        draw_line(0, &mut |ui| self.draw_name(ui, gate));
        draw_line(1, &mut |ui| self.draw_goods(ui, gate));
        draw_line(2, &mut |ui| {
            if !row.may_open {
                ui.colored_label(weak_color(ui), "Only the owner of this sector may open it");
                return;
            }
            draw_supply_box_of_gate(
                ui,
                gate.entity,
                gate.gate,
                gate.closed_gate,
                player_commands,
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                draw_open_button(ui, gate.entity, gate.gate, row.is_ready, player_commands);
            });
        });
        if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            selection.replace_with(gate.entity);
        }
    }

    /// There's also a hint about the other side.
    fn draw_name(&self, ui: &mut Ui, gate: &ClosedGateComponentsItem) {
        let hint = match gate.unexplored {
            Some(x) => hint_about(self.map.generator().kind_of(x.leads_to)),
            None => "Already explored",
        };
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.colored_label(weak_color(ui), hint);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(Label::new(RichText::new(gate.name.as_str()).strong()).truncate());
            });
        });
    }

    fn draw_goods(&self, ui: &mut Ui, gate: &ClosedGateComponentsItem) {
        /// Gates on a generated map never need more than that.
        const MIN_COLUMNS: usize = 3;
        let goods = &gate.closed_gate.required_goods;
        let width = ui.available_width() / goods.len().max(MIN_COLUMNS) as f32;
        ui.spacing_mut().item_spacing.x = 0.0;
        for (item, required) in goods {
            let (delivered, incoming) =
                (gate.inventory.get(item)).map_or((0, 0), |x| (x.current, x.planned_incoming));
            let size = egui::vec2(width, LINE_HEIGHT);
            let layout = Layout::left_to_right(Align::Center);
            let response = ui.allocate_ui_with_layout(size, layout, |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.add(self.icons.items[item]);
                let text = format!("{}/{}", shorten(delivered), shorten(*required));
                match delivered >= *required {
                    true => ui.colored_label(INCREASE_COLOR, text),
                    false => ui.label(text),
                };
                if incoming > 0 {
                    ui.colored_label(weak_color(ui), format!("+{}", shorten(incoming)));
                }
            });
            let name = &self.data.items[item].name;
            response.response.on_hover_text(match incoming {
                0 => format!("{delivered}/{required} {name}"),
                _ => format!("{delivered}/{required} {name}\n{incoming} on their way"),
            });
        }
    }
}

fn draw_window(
    mut egui: EguiContexts,
    mut window: ResMut<ClosedGateWindow>,
    gates: ClosedGates,
    mut selection: Selection,
    mut player_commands: PlayerCommandWriter,
) -> BevyResult {
    if !window.is_open {
        return Ok(());
    }
    let rows = gates.rows(&player_commands);
    let egui = egui.ctx_mut()?;
    // It's centered, so there needs to be the same amount of space above it as for the buttons below
    let max_height = egui.content_rect().height() - 2.0 * (button_bar::height(egui) + 8.0);
    egui::Window::new("Closed Gates")
        .anchor(Align2::RIGHT_CENTER, Vec2::ZERO)
        .fixed_size(egui::vec2(SIZE.x, SIZE.y.min(max_height)))
        .title_bar(false)
        .show(egui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Closed Gates");
                ui.add_space(8.0);
                ui.colored_label(weak_color(ui), rows.len().to_string());
                let ready = rows.iter().filter(|x| x.is_ready && x.may_open).count();
                if ready > 0 {
                    ui.add_space(8.0);
                    ui.colored_label(INCREASE_COLOR, format!("{ready} ready to open"));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if draw_close_button(ui) {
                        window.is_open = false;
                    }
                });
            });
            ui.separator();
            if rows.is_empty() {
                ui.weak("All gates you've discovered are open.");
            }
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| {
                    ui.set_width(SIZE.x - SCROLL_BAR);
                    draw_visible_rows_of_height(ui, ROW_HEIGHT, rows.len(), |ui, index| {
                        let row = &rows[index];
                        gates.draw_row(ui, row, &mut selection, &mut player_commands);
                    });
                });
        });
    Ok(())
}
