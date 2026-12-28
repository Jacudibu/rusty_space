use crate::game_menu::GameMenu;
use crate::multiplayer_menu::WARNING_COLOR;
use crate::save_menu;
use bevy::app::{App, Plugin};
use bevy::prelude::{IntoScheduleConfigs, Local, Real, Res, Time, in_state};
use bevy_egui::egui::{Align2, Color32, Order, RichText, Window, vec2};
use bevy_egui::{EguiContexts, EguiPrimaryContextPass};
use common::constants::BevyResult;
use common::states::ApplicationState;
use multiplayer::{MultiplayerStatus, PlayerState, Players};
use save_games::SaveFileStatus;
use std::time::Duration;

/// How long players are able to read what has happened to their save file.
const SHOW_SAVE_STATUS_FOR: Duration = Duration::from_secs(4);

/// Everything players have to know about, no matter whether the [GameMenu] is open.
pub struct NoticePlugin;
impl Plugin for NoticePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            EguiPrimaryContextPass,
            draw_notices.run_if(in_state(ApplicationState::InGame)),
        );
    }
}

/// What we've displayed most recently, and since when.
#[derive(Default)]
struct SaveNotice {
    text: Option<String>,
    since: Duration,
}

fn draw_notices(
    mut egui: EguiContexts,
    menu: Res<GameMenu>,
    multiplayer: Res<MultiplayerStatus>,
    save_status: Res<SaveFileStatus>,
    time: Res<Time<Real>>,
    mut save_notice: Local<SaveNotice>,
) -> BevyResult {
    let mut notices: Vec<_> = why_nothing_moves(&multiplayer, menu.is_open)
        .into_iter()
        .map(|text| (text, WARNING_COLOR))
        .collect();

    let text = save_menu::describe(&save_status);
    if save_notice.text.as_deref() != text {
        save_notice.text = text.map(Into::into);
        save_notice.since = time.elapsed();
    }
    let is_new = time.elapsed().saturating_sub(save_notice.since) < SHOW_SAVE_STATUS_FOR;
    if let Some(text) = text
        && !menu.is_open
        && (is_new || save_status.is_busy())
    {
        notices.push((text.into(), Color32::LIGHT_GRAY));
    }

    if notices.is_empty() {
        return Ok(());
    }
    Window::new("Notices")
        // Right below the information about the sector
        .anchor(Align2::CENTER_TOP, vec2(0.0, 72.0))
        // Has to be readable while the menu is open
        .order(Order::Tooltip)
        // There's nothing to click on, so it shouldn't get in the way of whatever is behind it
        .interactable(false)
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .show(egui.ctx_mut()?, |ui| {
            ui.set_max_width(400.0);
            for (text, color) in notices {
                ui.label(RichText::new(text).size(16.0).color(color));
            }
        });
    Ok(())
}

/// The menu already shows how far we've got with joining somebody.
fn why_nothing_moves(status: &MultiplayerStatus, is_menu_open: bool) -> Vec<String> {
    match status {
        MultiplayerStatus::Connecting(address) if !is_menu_open => {
            vec![format!("Connecting to {address}...")]
        }
        MultiplayerStatus::Downloading { progress } if !is_menu_open => {
            let percentage = progress * 100.0;
            vec![format!("Downloading the universe ({percentage:.0}%)...")]
        }
        MultiplayerStatus::Hosting { players, .. } | MultiplayerStatus::Playing { players } => {
            let paused = players.paused_by.as_ref();
            let paused = paused.map(|name| format!("Paused by {name}"));
            paused.into_iter().chain(waiting_for(players)).collect()
        }
        MultiplayerStatus::Offline(_)
        | MultiplayerStatus::Connecting(_)
        | MultiplayerStatus::Downloading { .. } => Vec::new(),
    }
}

/// Players who are slow for the same reason share a single line.
fn waiting_for(players: &Players) -> impl Iterator<Item = String> {
    let reasons = [
        (PlayerState::Joins, "to load the map"),
        (PlayerState::FallsBehind, "to catch up"),
    ];
    reasons.into_iter().filter_map(|(state, reason)| {
        let players = players.joined.iter().filter(|x| x.state == state);
        let names: Vec<_> = players.map(|x| x.name.as_str()).collect();
        (!names.is_empty()).then(|| format!("Waiting for {} {reason}", names.join(", ")))
    })
}
