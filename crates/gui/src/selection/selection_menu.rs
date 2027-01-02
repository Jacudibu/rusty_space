use crate::scroll_area::draw_visible_rows;
use crate::selection::details::DetailsContext;
use crate::selection::entity_list::{draw_clickable_row, draw_entity_row, sort_entities};
use bevy::prelude::{Entity, ResMut, Vec2};
use bevy_egui::EguiContexts;
use bevy_egui::egui::{
    Id, LayerId, Popup, PopupCloseBehavior, PopupKind, Pos2, Rect, RectAlign, ScrollArea, Ui, pos2,
    vec2,
};
use common::components::SelectableEntity;
use common::constants::BevyResult;
use player_input::{SelectedShips, Selection, SelectionMenu};
use std::ops::Range;

/// Keeps the mouse outside of the menu, otherwise double clicks would end up in there.
const DISTANCE_TO_MOUSE: f32 = 10.0;
/// Grows if a row needs more than that.
const WIDTH: f32 = 300.0;
const MAX_HEIGHT: f32 = 300.0;

/// Lets the player choose what to select, or what to give orders for, if there was more than one thing below the mouse.
pub fn draw_selection_menu(
    mut egui: EguiContexts,
    context: DetailsContext,
    mut menu: ResMut<SelectionMenu>,
    mut selection: Selection,
    ships: SelectedShips,
) -> BevyResult {
    let Some(opened) = menu.opened() else {
        return Ok(());
    };
    let egui = egui.ctx_mut()?;
    let Vec2 { x, y } = opened.screen_position;
    let mouse = Rect::from_center_size(pos2(x, y), vec2(1.0, 1.0));
    let mut entities = opened.entities.clone();
    sort_entities(&context, &mut entities);

    let is_anyone_listening = !ships.is_empty() || selection.fleet().is_some();

    let popup = Popup::new(
        // Nothing gets carried over from the previous menu
        Id::new(("selection menu", menu.id())),
        egui.clone(),
        mouse,
        LayerId::background(),
    )
    .kind(PopupKind::Menu)
    .align(RectAlign::RIGHT_START)
    .align_alternatives(&[
        RectAlign::LEFT_START,
        RectAlign::RIGHT_END,
        RectAlign::LEFT_END,
    ])
    .gap(DISTANCE_TO_MOUSE)
    .width(WIDTH)
    .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
    .show(|ui| draw_content(ui, &context, &entities, is_anyone_listening));
    let Some(popup) = popup else {
        return Ok(());
    };

    if popup.response.should_close() {
        menu.close();
    }
    match popup.inner {
        Some(Choice::Select(range)) => {
            selection.replace_with_all(entities[range].iter().copied());
            menu.close();
        }
        Some(Choice::GiveOrdersFor(index, mouse)) => {
            menu.give_orders_for(entities[index], Vec2::new(mouse.x, mouse.y));
        }
        None => {}
    }
    Ok(())
}

enum Choice {
    Select(Range<usize>),
    /// Also contains where the player has clicked.
    GiveOrdersFor(usize, Pos2),
}

enum Row {
    /// Everything of the same kind.
    Group(&'static str, Range<usize>),
    Entity(usize),
}

/// Returns what the player has picked, if anything.
fn draw_content(
    ui: &mut Ui,
    context: &DetailsContext,
    entities: &[Entity],
    is_anyone_listening: bool,
) -> Option<Choice> {
    let mut choice = None;
    if ui
        .button(format!("Select All ({})", entities.len()))
        .clicked()
    {
        choice = Some(Choice::Select(0..entities.len()));
    }

    let rows = create_rows(context, entities);
    let list_id = ui.id();
    // There's always space for that on one side of the mouse
    let max_height = MAX_HEIGHT.min(ui.ctx().content_rect().height() / 2.0);
    ScrollArea::vertical()
        .max_height(max_height)
        .min_scrolled_height(max_height)
        .show(ui, |ui| {
            draw_visible_rows(ui, rows.len(), |ui, index| match &rows[index] {
                Row::Group(name, range) => {
                    let id = list_id.with(*name);
                    let text = format!("{name} ({})", range.len());
                    let row = draw_clickable_row(ui, id, |ui| {
                        ui.strong(text);
                    });
                    if row.clicked() {
                        choice = Some(Choice::Select(range.clone()));
                    }
                }
                Row::Entity(index) => {
                    let entity = entities[*index];
                    let Some(row) = draw_entity_row(ui, list_id, context, entity) else {
                        return;
                    };
                    if row.clicked() {
                        choice = Some(Choice::Select(*index..index + 1));
                    }
                    if row.secondary_clicked()
                        && let Some(mouse) = row.interact_pointer_pos()
                    {
                        choice = Some(Choice::GiveOrdersFor(*index, mouse));
                    }
                }
            });
        });
    if is_anyone_listening {
        ui.separator();
        ui.label("Right click to give orders");
    }
    choice
}

/// The entities have to be sorted already.
fn create_rows(context: &DetailsContext, entities: &[Entity]) -> Vec<Row> {
    let name_of = |x: &Entity| {
        let kind = context.list_order.get(*x).ok();
        kind.map_or("Unknown", |(kind, _)| name_of_group(kind))
    };
    let mut rows = Vec::new();
    let mut start = 0;
    for group in entities.chunk_by(|a, b| name_of(a) == name_of(b)) {
        let range = start..start + group.len();
        start = range.end;
        rows.push(Row::Group(name_of(&group[0]), range.clone()));
        rows.extend(range.map(Row::Entity));
    }
    rows
}

fn name_of_group(kind: &SelectableEntity) -> &'static str {
    match kind {
        SelectableEntity::Station => "Stations",
        SelectableEntity::Celestial => "Planets",
        SelectableEntity::Star => "Stars",
        SelectableEntity::Gate => "Gates",
        SelectableEntity::EvilGate => "Evil Gates",
        SelectableEntity::Generator => "Generators",
        SelectableEntity::Ship(_) => "Ships",
        SelectableEntity::Asteroid(_) => "Asteroids",
        SelectableEntity::CargoCrate => "Cargo Crates",
        SelectableEntity::Wreck(_) => "Wrecks",
    }
}
