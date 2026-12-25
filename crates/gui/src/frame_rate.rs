use bevy::app::{App, Plugin};
use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::input::common_conditions::input_just_pressed;
use bevy::prelude::{IntoScheduleConfigs, KeyCode, Res, ResMut, Resource, Update};
use bevy::time::common_conditions::on_real_timer;
use bevy_egui::egui::Align2;
use bevy_egui::{EguiContexts, EguiPrimaryContextPass, egui};
use common::constants::BevyResult;
use std::time::Duration;

const TOGGLE_KEY: KeyCode = KeyCode::F1;

/// Nobody could read numbers that change during every single frame.
const UPDATE_INTERVAL: Duration = Duration::from_millis(250);

/// Displays how many frames are drawn per second, and how long they take.
///
/// All of this is measured by Bevy. It also comes with an overlay to display it,
/// but we'd have to compile its UI and the entire 3D renderer just for that.
pub struct FrameRatePlugin;
impl Plugin for FrameRatePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(FrameTimeDiagnosticsPlugin::default())
            .insert_resource(FrameRate {
                is_visible: true,
                text: String::new(),
            })
            .add_systems(
                Update,
                (
                    toggle_visibility.run_if(input_just_pressed(TOGGLE_KEY)),
                    // The frame rate also matters while the game is paused, so this can't use the default time
                    update_text.run_if(on_real_timer(UPDATE_INTERVAL)),
                ),
            )
            .add_systems(
                EguiPrimaryContextPass,
                draw_frame_rate.run_if(|frame_rate: Res<FrameRate>| {
                    frame_rate.is_visible && !frame_rate.text.is_empty()
                }),
            );
    }
}

#[derive(Resource)]
struct FrameRate {
    is_visible: bool,
    text: String,
}

fn toggle_visibility(mut frame_rate: ResMut<FrameRate>) {
    frame_rate.is_visible = !frame_rate.is_visible;
}

fn update_text(diagnostics: Res<DiagnosticsStore>, mut frame_rate: ResMut<FrameRate>) {
    // Contains the last 120 frames
    let Some(frame_times) = diagnostics.get(&FrameTimeDiagnosticsPlugin::FRAME_TIME) else {
        return;
    };
    let Some(average) = frame_times.average() else {
        return;
    };
    let slowest = frame_times.values().copied().fold(0.0, f64::max);

    // The average of `FrameTimeDiagnosticsPlugin::FPS` would be too high, as it ignores that slow frames last longer
    let frames_per_second = 1000.0 / average;
    frame_rate.text =
        format!("{frames_per_second:.0} FPS\n{average:.1} ms (slowest: {slowest:.1} ms)");
}

fn draw_frame_rate(mut context: EguiContexts, frame_rate: Res<FrameRate>) -> BevyResult {
    egui::Window::new("Frame Rate")
        .anchor(Align2::LEFT_TOP, egui::Vec2::ZERO)
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        // There's nothing to click on, so it shouldn't get in the way of whatever is behind it
        .interactable(false)
        .show(context.ctx_mut()?, |ui| {
            ui.set_width(160.0);
            ui.label(&frame_rate.text);
        });

    Ok(())
}
