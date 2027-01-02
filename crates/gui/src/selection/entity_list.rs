use crate::scroll_area::draw_visible_rows;
use crate::selection::details::DetailsContext;
use bevy::ecs::query::QueryData;
use bevy::prelude::{Entity, Name};
use bevy_egui::egui::{CursorIcon, Id, Response, Sense, Ui};
use common::components::SelectableEntity;
use common::components::ship_velocity::ShipVelocity;
use common::components::task_kind::TaskKind;
use common::components::task_queue::TaskQueue;
use common::types::persistent_entity_id::{ComponentWithPersistentId, PersistentShipId};
use economy::{BuyOrders, Inventory, TradeOrder};
use game_data::ENERGY_CELL_ITEM_ID;
use player_input::Selection;

/// Everything that fits into a single row.
#[derive(QueryData)]
pub struct SummaryComponents {
    pub entity: Entity,
    pub selectable: &'static SelectableEntity,
    pub name: &'static Name,
    task_queue: Option<&'static TaskQueue>,
    inventory: Option<&'static Inventory>,
    buy_orders: Option<&'static BuyOrders>,
    pub ship_velocity: Option<&'static ShipVelocity>,
}

/// Lists all of them, no matter how many there are. A click on a row selects whatever is in there.
pub fn draw_entity_list(
    ui: &mut Ui,
    context: &DetailsContext,
    mut entities: Vec<Entity>,
    selection: &mut Selection,
) {
    sort_entities(context, &mut entities);
    draw_ordered_entity_list(ui, context, &entities, selection);
}

/// Starts with everything that doesn't move. The entities of each kind are always next to each other.
pub fn sort_entities(context: &DetailsContext, entities: &mut [Entity]) {
    // Queries and hash sets may change their order at any time, for example because a ship has docked somewhere.
    // Nobody would be able to click on anything if the rows did the same.
    entities.sort_by_cached_key(|x| (sort_key(context, *x), *x));
}

/// Same as [draw_entity_list], for everything that already has an order, such as a queue.
pub fn draw_ordered_entity_list(
    ui: &mut Ui,
    context: &DetailsContext,
    entities: &[Entity],
    selection: &mut Selection,
) {
    // The same ship might also be part of another list, for example if it's docked and waiting to leave
    let list_id = ui.id();
    draw_visible_rows(ui, entities.len(), |ui, index| {
        let entity = entities[index];
        let row = draw_entity_row(ui, list_id, context, entity);
        if row.is_some_and(|x| x.clicked()) {
            selection.replace_with(entity);
        }
    });
}

/// Returns None if it's gone already, as there's nothing to click on.
pub fn draw_entity_row(
    ui: &mut Ui,
    list_id: Id,
    context: &DetailsContext,
    entity: Entity,
) -> Option<Response> {
    let Ok(summary) = context.summaries.get(entity) else {
        ui.label(context.name_of(entity));
        return None;
    };
    // Rows move while the player is scrolling, or if there's a new one above them.
    // The click should still end up at the entity which was below the mouse when the button was pressed.
    Some(draw_clickable_row(ui, list_id.with(entity), |ui| {
        draw_summary(ui, context, &summary);
    }))
}

/// It doesn't matter where inside of the row the player clicks.
pub fn draw_clickable_row(ui: &mut Ui, id: Id, draw_content: impl FnOnce(&mut Ui)) -> Response {
    let row = ui.interact(ui.max_rect(), id, Sense::click());
    if row.hovered() {
        let visuals = &ui.visuals().widgets.hovered;
        ui.painter()
            .rect_filled(row.rect, visuals.corner_radius, visuals.weak_bg_fill);
    }
    // Being able to mark the text would get in the way of clicking on it
    ui.style_mut().interaction.selectable_labels = false;
    draw_content(ui);
    row.on_hover_cursor(CursorIcon::PointingHand)
}

/// Everything is in the same order as in the bar at the bottom. The oldest ships come first.
fn sort_key(context: &DetailsContext, entity: Entity) -> Option<(u8, Option<PersistentShipId>)> {
    let (kind, ship) = context.list_order.get(entity).ok()?;
    let kind = match kind {
        SelectableEntity::Station => 0,
        SelectableEntity::Celestial => 1,
        SelectableEntity::Star => 2,
        SelectableEntity::Gate => 3,
        SelectableEntity::Generator => 4,
        SelectableEntity::Ship(_) => 5,
        SelectableEntity::Asteroid(_) => 6,
        SelectableEntity::Wreck(_) => 7,
        SelectableEntity::CargoCrate => 8,
        SelectableEntity::EvilGate => 9,
    };
    Some((kind, ship.map(|x| x.id())))
}

/// Describes the entity within a single line.
pub fn draw_summary(ui: &mut Ui, context: &DetailsContext, item: &SummaryComponentsItem) {
    (context.icons).draw_selectable(ui, item.selectable, context.ship_templates.get());
    ui.label(format!("{} ({})", item.name, item.entity));

    if let Some(task_queue) = item.task_queue
        && let Some(task) = task_queue.active_task()
    {
        ui.add(context.icon_of(&task.kind));
        if let TaskKind::MoveToEntity { .. } = task.kind
            && let Some(next_task) = task_queue.queue.front()
        {
            ui.add(context.icon_of(&next_task.kind));
        }
    }

    // Crates and wrecks never run out of space
    if let Some(inventory) = item.inventory
        && !matches!(
            item.selectable,
            SelectableEntity::CargoCrate | SelectableEntity::Wreck(_)
        )
    {
        // Every good of a generator has its own limit, and this is the one that matters
        let energy_cells = (item.buy_orders)
            .filter(|_| *item.selectable == SelectableEntity::Generator)
            .and_then(|x| x.orders().get(&ENERGY_CELL_ITEM_ID));
        let ratio = match energy_cells {
            Some(order) => {
                let stored = inventory.get(&ENERGY_CELL_ITEM_ID);
                let stored = stored.map_or(0, |x| x.current);
                (stored as f32 / order.buy_up_to.max(1) as f32).min(1.0)
            }
            None => inventory.ratio(),
        };
        ui.label(format!("{:.0}%", ratio * 100.0));
    }

    if let Some(velocity) = item.ship_velocity {
        ui.label(format!("{:.0}u/s", velocity.forward));
    }
}
