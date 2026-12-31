use crate::scroll_area::draw_visible_rows;
use crate::selection::details::DetailsContext;
use bevy::ecs::query::QueryData;
use bevy::prelude::{Entity, Name};
use bevy_egui::egui::{CursorIcon, Sense, Ui};
use common::components::SelectableEntity;
use common::components::ship_velocity::ShipVelocity;
use common::components::task_kind::TaskKind;
use common::components::task_queue::TaskQueue;
use common::types::persistent_entity_id::{ComponentWithPersistentId, PersistentShipId};
use economy::Inventory;
use player_input::Selection;

/// Everything that fits into a single row.
#[derive(QueryData)]
pub struct SummaryComponents {
    entity: Entity,
    selectable: &'static SelectableEntity,
    name: &'static Name,
    task_queue: Option<&'static TaskQueue>,
    inventory: Option<&'static Inventory>,
    ship_velocity: Option<&'static ShipVelocity>,
}

/// Lists all of them, no matter how many there are. A click on a row selects whatever is in there.
pub fn draw_entity_list(
    ui: &mut Ui,
    context: &DetailsContext,
    mut entities: Vec<Entity>,
    selection: &mut Selection,
) {
    // Queries and hash sets may change their order at any time, for example because a ship has docked somewhere.
    // Nobody would be able to click on anything if the rows did the same.
    entities.sort_by_cached_key(|x| (sort_key(context, *x), *x));
    draw_ordered_entity_list(ui, context, &entities, selection);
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
        let Ok(summary) = context.summaries.get(entity) else {
            ui.label(context.name_of(entity));
            return;
        };

        // Rows move while the player is scrolling, or if there's a new one above them.
        // The click should still end up at the entity which was below the mouse when the button was pressed.
        let row = ui.interact(ui.max_rect(), list_id.with(entity), Sense::click());
        if row.hovered() {
            let visuals = &ui.visuals().widgets.hovered;
            ui.painter()
                .rect_filled(row.rect, visuals.corner_radius, visuals.weak_bg_fill);
        }
        // Being able to mark the text would get in the way of clicking on it
        ui.style_mut().interaction.selectable_labels = false;
        draw_summary(ui, context, &summary);

        if row.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            selection.replace_with(entity);
        }
    });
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
        SelectableEntity::CargoCrate => 7,
    };
    Some((kind, ship.map(|x| x.id())))
}

/// Describes the entity within a single line.
pub fn draw_summary(ui: &mut Ui, context: &DetailsContext, item: &SummaryComponentsItem) {
    let icon = (context.icons).get_selectable(item.selectable, context.ship_templates.get());
    ui.add(icon);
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

    // Crates never run out of space
    if let Some(inventory) = item.inventory
        && !matches!(item.selectable, SelectableEntity::CargoCrate)
    {
        ui.label(format!("{:.0}%", inventory.ratio() * 100.0));
    }

    if let Some(velocity) = item.ship_velocity {
        ui.label(format!("{:.0}u/s", velocity.forward));
    }
}
