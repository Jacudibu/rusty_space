use crate::selection::details::DetailsContext;
use bevy_egui::egui::Ui;
use common::components::task_kind::TaskKind;
use common::components::task_queue::TaskQueue;
use common::types::persistent_entity_id::PersistentShipId;
use economy::ExchangeWareData;
use player_commands::{CancelledTask, PlayerCommand, PlayerCommandWriter};
use ship_ai::TaskKindExt;

/// Lists everything a ship is about to do. Players may only cancel the tasks of their own ships.
pub fn draw_tasks(
    ui: &mut Ui,
    context: &DetailsContext,
    task_queue: &TaskQueue,
    our_ship: Option<PersistentShipId>,
    player_commands: &mut PlayerCommandWriter,
) {
    let mut cancelled_task = None;
    ui.heading("Tasks");

    match task_queue.active_task() {
        None => {
            ui.image(context.icons.idle);
            ui.label("Idle");
        }
        Some(active_task) => {
            let can_be_cancelled = active_task.can_task_be_cancelled_while_active();
            let active_task = (active_task, CancelledTask::Active, can_be_cancelled);
            let queued_tasks = task_queue
                .queue
                .iter()
                .enumerate()
                .map(|(index, x)| (x, CancelledTask::Queued { index }, true));

            for (task, position, can_be_cancelled) in
                std::iter::once(active_task).chain(queued_tasks)
            {
                ui.horizontal(|ui| {
                    draw_task(ui, context, task);
                    if can_be_cancelled && our_ship.is_some() && ui.button("x").clicked() {
                        cancelled_task = Some(position);
                    }
                });
            }
        }
    }

    if let (Some(ship), Some(task)) = (our_ship, cancelled_task) {
        player_commands.send(PlayerCommand::CancelTask { ship, task });
    }
}

fn draw_task(ui: &mut Ui, context: &DetailsContext, task: &TaskKind) {
    let items = &context.game_data.items;

    ui.image(context.icons.get_task_icon(task));
    ui.label(match task {
        TaskKind::UseGate { data } => {
            format!("Using gate to {}", context.name_of(data.exit_sector))
        }
        TaskKind::MoveToEntity { data } => {
            format!("Move to {}", context.name_of(data.target))
        }
        TaskKind::MoveToPosition { data } => {
            format!(
                "Move to [{:.0},{:.0}]",
                data.sector_position.local_position.x, data.sector_position.local_position.y
            )
        }
        TaskKind::MoveToSector { data } => {
            format!("Move to {}", context.name_of(data.sector))
        }
        TaskKind::DockAtEntity { data } => {
            format!("Dock at {}", context.name_of(data.target))
        }
        TaskKind::Undock { .. } => "Undock".to_string(),
        TaskKind::ExchangeWares { data } => match data.exchange_data {
            ExchangeWareData::Buy(item_id, amount) => {
                format!("Buy {amount}x{}", items.get_by_ref(&item_id).unwrap().name)
            }
            ExchangeWareData::Sell(item_id, amount) => {
                format!("Sell {amount}x{}", items.get_by_ref(&item_id).unwrap().name)
            }
        },
        TaskKind::MineAsteroid { data } => {
            format!("Mining {}", context.name_of(data.target))
        }
        TaskKind::HarvestGas { data } => {
            format!(
                "Harvesting {} from {}",
                items.get_by_ref(&data.gas).unwrap().name,
                context.name_of(data.target)
            )
        }
        TaskKind::AwaitingSignal { data } => {
            format!("Awaiting Signal from {}", context.name_of(data.from))
        }
        TaskKind::RequestAccess { data } => {
            format!("Requesting Access to {}", context.name_of(data.target))
        }
        TaskKind::Construct { data } => {
            format!("Constructing {}", context.name_of(data.target))
        }
    });
}
