use crate::selection::details::DetailsContext;
use bevy_egui::egui::{Align, Color32, Context, Label, Layout, TextStyle, Ui};
use common::components::task_kind::TaskKind;
use common::components::task_queue::TaskQueue;
use common::types::persistent_entity_id::PersistentShipId;
use economy::ExchangeWareData;
use player_commands::{PlayerCommand, PlayerCommandWriter};
use ship_ai::TaskKindExt;

/// How much space is needed to read all of them.
pub fn width_of_tasks(egui: &Context, context: &DetailsContext, task_queue: &TaskQueue) -> f32 {
    /// The icon at the left, the button at the right, and some space in between.
    const ICON_AND_BUTTON: f32 = 56.0;
    let font = TextStyle::Body.resolve(&egui.global_style());
    let widths = task_queue.iter().map(|task| {
        let text = describe_task(context, &task.kind);
        egui.fonts_mut(|fonts| fonts.layout_no_wrap(text, font.clone(), Color32::WHITE))
            .size()
            .x
    });
    widths.fold(0.0, f32::max).ceil() + ICON_AND_BUTTON
}

/// Lists everything a ship is about to do. Players may only cancel the tasks of their own ships.
pub fn draw_tasks(
    ui: &mut Ui,
    context: &DetailsContext,
    task_queue: &TaskQueue,
    our_ship: Option<PersistentShipId>,
    player_commands: &mut PlayerCommandWriter,
) {
    let mut cancelled_task = None;
    if task_queue.active_task().is_none() {
        ui.horizontal(|ui| {
            ui.add(context.icons.idle);
            ui.label("Idle");
        });
    }

    for (index, task) in task_queue.iter().enumerate() {
        let is_active = index == 0;
        let can_be_cancelled = !is_active || task.kind.can_task_be_cancelled_while_active();

        ui.horizontal(|ui| {
            // All buttons are at the same place, no matter how long the text is
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if can_be_cancelled && our_ship.is_some() && ui.button("x").clicked() {
                    cancelled_task = Some(task.id);
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    draw_task(ui, context, &task.kind);
                });
            });
        });
    }

    if let (Some(ship), Some(task)) = (our_ship, cancelled_task) {
        player_commands.send(PlayerCommand::CancelTask { ship, task });
    }
}

fn draw_task(ui: &mut Ui, context: &DetailsContext, task: &TaskKind) {
    ui.add(context.icon_of(task));
    ui.add(Label::new(describe_task(context, task)).truncate());
}

fn describe_task(context: &DetailsContext, task: &TaskKind) -> String {
    let items = &context.game_data.items;
    match task {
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
        TaskKind::Attack { data } => {
            format!("Attacking {}", context.name_of(data.target))
        }
        TaskKind::Follow { data } => {
            format!("Following {}", context.name_of(data.target))
        }
        TaskKind::ExchangeWares { data } => match data.exchange_data {
            ExchangeWareData::Buy(item_id, amount) => {
                format!("Buy {amount}x{}", items.get(&item_id).unwrap().name)
            }
            ExchangeWareData::Sell(item_id, amount) => {
                format!("Sell {amount}x{}", items.get(&item_id).unwrap().name)
            }
        },
        TaskKind::TransferItems { data } => {
            let target = context.name_of(data.target);
            match data.exchange_data {
                ExchangeWareData::Buy(item_id, amount) => {
                    format!("Load {amount}x{} from {target}", items[item_id].name)
                }
                ExchangeWareData::Sell(item_id, amount) => {
                    format!("Unload {amount}x{} at {target}", items[item_id].name)
                }
            }
        }
        TaskKind::DropCargo { data } => {
            format!("Drop {}x{}", data.amount, items[data.item_id].name)
        }
        TaskKind::MineAsteroid { data } => {
            format!("Mining {}", context.name_of(data.target))
        }
        TaskKind::HarvestGas { data } => {
            format!(
                "Harvesting {} from {}",
                items.get(&data.gas).unwrap().name,
                context.name_of(data.target)
            )
        }
        TaskKind::AwaitingSignal { data } => {
            format!("Awaiting Signal from {}", context.name_of(data.from))
        }
        TaskKind::RequestAccess { data } => {
            format!("Requesting Access to {}", context.name_of(data.target))
        }
        TaskKind::Repair { data } => {
            format!("Repairs at {}", context.name_of(data.target))
        }
        TaskKind::TugWreck { .. } => "Attaching a wreck".to_string(),
        TaskKind::RecycleWreck { data } => {
            format!("Haul wreck to {}", context.name_of(data.station))
        }
        TaskKind::Construct { data } => {
            format!("Constructing {}", context.name_of(data.target))
        }
    }
}
