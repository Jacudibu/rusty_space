//! The window in which players design their ships.

mod draft;
mod module_list;
mod preview;
mod ship_view;
mod stats;
mod template_list;

pub use preview::ShipTemplates;

use crate::icon_editor::{IconEditor, IconKind, IconStyle};
use crate::icons::{Icon, UiIcons};
use crate::ship_templates::draft::{Draft, DraftId};
use crate::ship_templates::preview::{EditableShipTemplates, Preview};
use crate::station_window::{
    FOOTER_BUTTON_SIZE, FOOTER_HEIGHT, MAX_PART_OF_SCREEN, WARNING_COLOR, draw_close_button,
};
use bevy::app::{App, Plugin, Update};
use bevy::ecs::system::SystemParam;
use bevy::prelude::{
    ButtonInput, Commands, IntoScheduleConfigs, KeyCode, OnExit, Query, Res, ResMut, Resource,
    in_state,
};
use bevy_egui::egui::{
    self, Align, Align2, AsIdSalt, Button, Color32, Layout, Response, RichText, Ui,
};
use bevy_egui::{EguiContexts, EguiPrimaryContextPass};
use common::components::{Faction, IconOutline, LocalPlayerFaction, Owner, Ship};
use common::constants::{BevyResult, NEUTRAL_COLOR};
use common::session_data::ShipTemplateId;
use common::session_data::ship_configs::{ShipDesign, ShipTemplateChange};
use common::states::ApplicationState;
use common::types::entity_id_map::FactionIdMap;
use game_data::{GameData, ShipHullId, ShipModuleId};
use ship_ai::AvailableDefaultRoles;
use std::collections::BTreeMap;

const TOGGLE_KEY: KeyCode = KeyCode::KeyT;
/// Three columns next to each other need a lot more space than the window for stations.
const MAX_SIZE: egui::Vec2 = egui::vec2(1180.0, 760.0);
const LEFT_WIDTH: f32 = 250.0;
const RIGHT_WIDTH: f32 = 240.0;

/// Allows players to design their own ships.
pub struct ShipTemplatePlugin;
impl Plugin for ShipTemplatePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Preview>()
            .init_resource::<ShipTemplateWindow>()
            .add_systems(OnExit(ApplicationState::InGame), reset)
            .add_systems(
                Update,
                toggle_window.run_if(in_state(ApplicationState::InGame)),
            )
            .add_systems(
                EguiPrimaryContextPass,
                draw_window.run_if(in_state(ApplicationState::InGame)),
            );
    }
}

/// Whatever the player is working on is still there when the window is opened again.
#[derive(Resource, Default)]
pub struct ShipTemplateWindow {
    pub is_open: bool,
    /// Always contains the selected one. All the others are only in here if they've been changed.
    drafts: Vec<Draft>,
    selected: Option<DraftId>,
    /// New drafts need an id as well.
    next_draft: u32,
    /// The one that gets the next module the player clicks on.
    slot: usize,
    /// Whether that's also the case for all the others of the same kind and size.
    is_filling_all: bool,
    /// What was below the mouse during the last frame.
    hovered: Option<ModuleChoice>,
    icon_editor: Option<IconEditor>,
}

/// What the player would like to have in the selected slot.
#[derive(Copy, Clone, PartialEq)]
struct ModuleChoice {
    /// None if it should be empty.
    module: Option<ShipModuleId>,
    is_for_all: bool,
}

impl ShipTemplateWindow {
    /// It's on top of everything else, so this is the first thing that should be closed.
    pub fn is_icon_editor_open(&self) -> bool {
        self.is_open && self.icon_editor.is_some()
    }

    fn select(&mut self, id: DraftId) {
        self.selected = Some(id);
        self.slot = 0;
        self.hovered = None;
    }

    fn add_draft(&mut self, create: impl FnOnce(DraftId) -> Draft) {
        let id = DraftId::New(self.next_draft);
        self.next_draft += 1;
        self.drafts.push(create(id));
        self.select(id);
    }

    fn remove_draft(&mut self, id: DraftId) {
        self.drafts.retain(|x| x.id != id);
    }

    /// Templates might have changed since the last frame, or somebody else has deleted them.
    fn update_drafts(&mut self, templates: &[(ShipTemplateId, ShipDesign)]) {
        let find = |id| templates.iter().find(|(x, _)| *x == id).map(|(_, x)| x);
        let selected = self.selected;
        self.drafts.retain_mut(|draft| match draft.id {
            DraftId::New(_) => true,
            DraftId::Template(id) => find(id).is_some_and(|design| {
                draft.update_base(design);
                draft.is_changed() || selected == Some(draft.id)
            }),
        });

        let is_there = |id| match id {
            DraftId::Template(id) => find(id).is_some(),
            DraftId::New(_) => self.drafts.iter().any(|x| x.id == id),
        };
        if !self.selected.is_some_and(is_there) {
            let first = templates.first().map(|(id, _)| DraftId::Template(*id));
            self.selected = None;
            if let Some(id) = first.or(self.drafts.first().map(|x| x.id)) {
                self.select(id);
            }
        }
        if let Some(DraftId::Template(id)) = self.selected
            && !self.drafts.iter().any(|x| x.id == DraftId::Template(id))
            && let Some(design) = find(id)
        {
            self.drafts.push(Draft::of(id, design));
        }
    }
}

/// Knows everything about ships that don't exist yet.
#[derive(SystemParam)]
struct DesignContext<'w, 's> {
    game_data: GameData<'w>,
    available_roles: AvailableDefaultRoles<'w, 's>,
    icons: Res<'w, UiIcons>,
    faction: Res<'w, LocalPlayerFaction>,
    faction_ids: Res<'w, FactionIdMap>,
    factions: Query<'w, 's, &'static Faction>,
    ships: Query<'w, 's, (&'static Ship, &'static Owner)>,
}

impl DesignContext<'_, '_> {
    /// What the hull looks like in the color of the player.
    fn hull_icon(&self, hull: ShipHullId) -> Icon {
        let faction = self.faction_ids.get_entity(&self.faction.faction_id);
        let faction = faction.and_then(|x| self.factions.get(x.into()).ok());
        let color = faction.map_or(NEUTRAL_COLOR, |x| x.faction_color);
        self.icons.ship_hulls[&hull].with_color(color)
    }

    /// How many ships the player has of each template, no matter which version of it.
    fn count_ships(&self) -> BTreeMap<ShipTemplateId, u32> {
        let mut result = BTreeMap::new();
        for (ship, owner) in &self.ships {
            if self.faction.owns(owner) {
                *result.entry(ship.config_id().id).or_default() += 1;
            }
        }
        result
    }
}

/// Other universes have other templates.
fn reset(mut commands: Commands) {
    commands.insert_resource(Preview::default());
    commands.insert_resource(ShipTemplateWindow::default());
}

fn toggle_window(keys: Res<ButtonInput<KeyCode>>, mut window: ResMut<ShipTemplateWindow>) {
    if keys.just_pressed(TOGGLE_KEY) {
        window.is_open = !window.is_open;
    }
}

fn draw_window(
    mut egui: EguiContexts,
    mut window: ResMut<ShipTemplateWindow>,
    mut templates: EditableShipTemplates,
    context: DesignContext,
) -> BevyResult {
    if !window.is_open {
        return Ok(());
    }
    let window = &mut *window;
    let designs = templates.available().into_iter();
    let designs: Vec<_> = designs
        .map(|(id, x)| (id, x.latest().design.clone()))
        .collect();
    window.update_drafts(&designs);

    let egui = egui.ctx_mut()?;
    // It never changes its size, otherwise the buttons would move away while somebody clicks on them
    let size = (egui.content_rect().size() * MAX_PART_OF_SCREEN).min(MAX_SIZE);
    egui::Window::new("Ship Templates")
        .anchor(Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .fixed_size(size)
        .title_bar(false)
        .show(egui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Ship Templates");
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    if draw_close_button(ui) {
                        window.is_open = false;
                    }
                });
            });
            ui.separator();
            let height = ui.available_height() - FOOTER_HEIGHT;
            ui.horizontal_top(|ui| {
                ui.set_height(height);
                draw_column(ui, LEFT_WIDTH, |ui| {
                    template_list::draw(ui, &context, window, &designs, &mut templates);
                });
                ui.separator();
                let center = ui.available_width() - RIGHT_WIDTH - 30.0;
                draw_column(ui, center, |ui| draw_ship(ui, &context, window));
                ui.separator();
                draw_column(ui, RIGHT_WIDTH, |ui| stats::draw(ui, &context, window));
            });
            ui.separator();
            draw_footer(ui, &context, window, &mut templates);
        });
    draw_icon_editor(egui, &context, window);
    Ok(())
}

fn draw_column(ui: &mut Ui, width: f32, add_contents: impl FnOnce(&mut Ui)) {
    ui.vertical(|ui| {
        ui.set_width(width);
        add_contents(ui);
    });
}

fn draw_ship(ui: &mut Ui, context: &DesignContext, window: &mut ShipTemplateWindow) {
    let Some(draft) = window
        .drafts
        .iter_mut()
        .find(|x| Some(x.id) == window.selected)
    else {
        ui.weak("There aren't any templates.");
        return;
    };
    let slots = draft.slots(context);
    window.slot = window.slot.min(slots.len().saturating_sub(1));
    ship_view::draw(ui, context, draft, &mut window.slot, window.hovered);
    ui.separator();
    module_list::draw(
        ui,
        context,
        draft,
        window.slot,
        &mut window.is_filling_all,
        &mut window.hovered,
    );
}

/// Something the player is able to click on. It's as wide as possible.
fn draw_row(
    ui: &mut Ui,
    id: impl AsIdSalt,
    is_selected: bool,
    add_contents: impl FnOnce(&mut Ui),
) -> Response {
    let builder = egui::UiBuilder::new()
        .id_salt(id)
        .sense(egui::Sense::click());
    let row = ui.scope_builder(builder, |ui| {
        let visuals = ui.visuals();
        let color = if is_selected {
            visuals.selection.bg_fill
        } else if ui.response().hovered() {
            visuals.widgets.hovered.weak_bg_fill
        } else {
            Color32::TRANSPARENT
        };
        egui::Frame::new()
            .fill(color)
            .corner_radius(visuals.widgets.inactive.corner_radius)
            .inner_margin(egui::Margin::symmetric(6, 2))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                // Being able to mark the text would get in the way of clicking on it
                ui.style_mut().interaction.selectable_labels = false;
                if is_selected {
                    ui.visuals_mut().override_text_color = Some(Color32::WHITE);
                }
                add_contents(ui);
            });
    });
    row.response
}

fn draw_footer(
    ui: &mut Ui,
    context: &DesignContext,
    window: &mut ShipTemplateWindow,
    templates: &mut EditableShipTemplates,
) {
    let Some(draft) = window
        .drafts
        .iter_mut()
        .find(|x| Some(x.id) == window.selected)
    else {
        return;
    };
    let id = draft.id;
    let is_changed = draft.is_changed();
    let design = draft.resolve(context);
    ui.horizontal(|ui| {
        let button = |text: RichText| Button::new(text).min_size(FOOTER_BUTTON_SIZE);
        let can_be_applied = is_changed && design.is_ok();
        let apply = button(RichText::new("Apply").strong());
        let is_applied = ui.add_enabled(can_be_applied, apply).clicked();
        let is_discarded = ui
            .add_enabled(is_changed, button("Discard".into()))
            .clicked();
        match &design {
            Err(error) => {
                ui.colored_label(WARNING_COLOR, error.to_string());
            }
            Ok((design, stats)) => {
                if let Some(warning) = stats::find_problem(context, design, stats) {
                    ui.colored_label(WARNING_COLOR, warning);
                } else if is_changed && matches!(id, DraftId::Template(_)) {
                    ui.weak("Ships that already exist won't change, but those in a queue will.");
                }
            }
        }

        if is_applied && let Ok((design, _)) = design {
            let change = match id {
                DraftId::Template(template) => ShipTemplateChange::Update { template, design },
                DraftId::New(_) => ShipTemplateChange::Create(design),
            };
            // Otherwise it stays, so nothing gets lost
            if let Some(template) = templates.change(change) {
                window.remove_draft(id);
                window.selected = Some(DraftId::Template(template));
            }
        } else if is_discarded {
            window.remove_draft(id);
        }
    });
}

/// It's on top of the actual window, so nobody has to search for a way back.
fn draw_icon_editor(
    egui: &egui::Context,
    context: &DesignContext,
    window: &mut ShipTemplateWindow,
) {
    let draft = window.drafts.iter_mut();
    let draft = { draft }.find(|x| Some(x.id) == window.selected);
    let (Some(editor), Some(draft)) = (&mut window.icon_editor, draft) else {
        window.icon_editor = None;
        return;
    };
    let style = IconStyle {
        icons: &context.icons,
        background: context.hull_icon(draft.hull),
        kind: IconKind::Ship,
    };
    let items = &context.game_data.items;
    let ship_modules = &context.game_data.ship_modules;
    let popup = egui::Modal::new(egui::Id::new("Ship Icon")).show(egui, |ui| {
        editor.draw_for_ship(ui, style, items, ship_modules, &mut draft.icon)
    });
    if popup.inner || popup.should_close() {
        window.icon_editor = None;
    }
}

fn open_icon_editor(window: &mut ShipTemplateWindow) {
    window.icon_editor = Some(IconEditor::new(IconOutline::Ship));
}
