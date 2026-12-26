use crate::selection::details::{DetailsContext, SelectableComponentsItem};
use bevy_egui::egui::{ComboBox, Id, Ui};
use common::types::persistent_entity_id::PersistentShipId;
use common::types::ship_role::{DefaultShipRole, ShipRole};
use game_data::ItemManifest;
use player_commands::{PlayerCommand, PlayerCommandWriter};
use ship_ai::has_tasks_to_finish;

/// What the player has picked, but the ship doesn't know about yet.
#[derive(Copy, Clone, Default)]
struct PickedRole {
    /// The new role, and the tick in which the command was sent. It's executed during the next one, which won't be
    /// anytime soon if the game is paused. Until then, it should look as if this has already happened.
    sent: Option<(ShipRole, u32)>,
    /// The new role, and when it was drawn. The player still has to decide what happens to the open tasks of the ship.
    undecided: Option<(ShipRole, u64)>,
}

/// What happens to the open tasks of a ship once it gets another role.
enum Decision {
    Finish,
    Drop,
    NeverMind,
}

/// Shows what a ship does on its own. Players may pick something else for their own ships.
pub fn draw_role(
    ui: &mut Ui,
    context: &DetailsContext,
    item: &SelectableComponentsItem,
    our_ship: Option<PersistentShipId>,
    player_commands: &mut PlayerCommandWriter,
) {
    let Some(ship) = our_ship else {
        let role = name_of_role(&context.game_data.items, item.role.get());
        ui.label(format!("Role: {role}"));
        return;
    };

    let id = Id::new(("picked role", ship));
    let tick = context.simulation_time.tick();
    let current_pass = ui.ctx().cumulative_pass_nr();
    let mut picked = ui
        .data(|x| x.get_temp::<PickedRole>(id))
        .unwrap_or_default();
    picked.sent = picked.sent.filter(|(_, sent_at)| *sent_at == tick);
    let current_role = picked
        .sent
        .map_or_else(|| item.role.get(), |(role, _)| role);

    // The question is gone as soon as the player looks at something else
    let mut role = picked
        .undecided
        .take()
        .filter(|(_, drawn_at)| drawn_at + 1 >= current_pass)
        .map_or(current_role, |(role, _)| role);
    draw_dropdown(ui, context, item, &mut role);

    if role != current_role {
        let decision = if item.task_queue.is_some_and(has_tasks_to_finish) {
            draw_question(ui)
        } else {
            Some(Decision::Finish)
        };
        match decision {
            None => picked.undecided = Some((role, current_pass)),
            Some(Decision::NeverMind) => {}
            Some(decision) => {
                picked.sent = Some((role, tick));
                player_commands.send(PlayerCommand::ChangeRole {
                    ship,
                    role,
                    cancel_tasks: matches!(decision, Decision::Drop),
                });
            }
        }
    }
    ui.data_mut(|x| x.insert_temp(id, picked));
}

/// Lists everything that makes sense for this ship.
fn draw_dropdown(
    ui: &mut Ui,
    context: &DetailsContext,
    item: &SelectableComponentsItem,
    role: &mut ShipRole,
) {
    let items = &context.game_data.items;
    ui.horizontal(|ui| {
        ui.label("Role:");
        ComboBox::from_id_salt("role")
            .selected_text(name_of_role(items, *role))
            .show_ui(ui, |ui| {
                let mut options: Vec<_> = context
                    .available_roles
                    .of(item.entity.into())
                    .into_iter()
                    .map(|x| (name_of_role(items, x), x))
                    .collect();
                options.sort_by(|(a, _), (b, _)| a.cmp(b));
                for (name, option) in options {
                    ui.selectable_value(role, option, name);
                }
            });
    });
}

fn draw_question(ui: &mut Ui) -> Option<Decision> {
    let mut decision = None;
    ui.label("There are still open tasks:");
    ui.horizontal(|ui| {
        for (text, option) in [
            ("Finish them first", Decision::Finish),
            ("Drop them", Decision::Drop),
            ("Never mind", Decision::NeverMind),
        ] {
            if ui.button(text).clicked() {
                decision = Some(option);
            }
        }
    });
    decision
}

pub fn name_of_default_role(items: &ItemManifest, role: DefaultShipRole) -> String {
    match role {
        DefaultShipRole::MineClosestOre => "Mine Closest Ore".to_string(),
        DefaultShipRole::HarvestClosestGas => "Harvest Closest Gas".to_string(),
        DefaultShipRole::Fixed(role) => name_of_role(items, role),
    }
}

fn name_of_role(items: &ItemManifest, role: ShipRole) -> String {
    match role {
        ShipRole::Trade => "Trade".to_string(),
        ShipRole::MineAsteroids { ore } => format!("Mine {}", items[ore].name),
        ShipRole::HarvestGas { gas } => format!("Harvest {}", items[gas].name),
        ShipRole::Construct => "Construct".to_string(),
        ShipRole::HoldPosition => "Hold Position".to_string(),
    }
}
