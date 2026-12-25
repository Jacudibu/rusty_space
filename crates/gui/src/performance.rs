use bevy::app::{App, Plugin};
use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::input::common_conditions::input_just_pressed;
use bevy::platform::time::Instant;
use bevy::prelude::{
    FixedFirst, FixedLast, IntoScheduleConfigs, KeyCode, OnExit, Real, Res, ResMut, Resource,
    State, Time, Update, in_state,
};
use bevy::time::common_conditions::on_real_timer;
use bevy_egui::egui::ecolor::Hsva;
use bevy_egui::egui::{Align2, Area, Color32, RichText, TextWrapMode, lerp, remap_clamp, vec2};
use bevy_egui::{EguiContexts, EguiPrimaryContextPass};
use common::constants::{BevyResult, TICKS_PER_SECOND};
use common::states::SimulationState;
use std::collections::VecDeque;
use std::time::Duration;

const TOGGLE_KEY: KeyCode = KeyCode::F1;

/// Nobody could read numbers that change during every single frame.
const UPDATE_INTERVAL: Duration = Duration::from_millis(250);

/// How many ticks are used to calculate averages. That's five seconds, unless the simulation can't keep up.
const REMEMBERED_TICKS: usize = 50;
/// Anything below that isn't enough to tell how fast the simulation is.
const REQUIRED_TICKS: usize = 10;

const RED: Color32 = Color32::from_rgb(255, 60, 60);
const YELLOW: Color32 = Color32::from_rgb(255, 200, 0);
/// Also used for a frame rate of 60 and more.
const GREEN: Color32 = Color32::from_rgb(0, 218, 0);

/// How long a tick may take before the simulation slows down.
const TICK_BUDGET: Duration = Duration::from_millis((1000.0 / TICKS_PER_SECOND) as u64);

/// Displays how fast the game and its simulation are.
///
/// Frames are measured by Bevy. It also comes with an overlay to display them,
/// but we'd have to compile its UI and the entire 3D renderer just for that.
pub struct PerformancePlugin;
impl Plugin for PerformancePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(FrameTimeDiagnosticsPlugin::default())
            .insert_resource(PerformanceDisplay {
                is_visible: true,
                lines: Vec::new(),
            })
            .init_resource::<RecentTicks>()
            .add_systems(
                FixedFirst,
                RecentTicks::start_tick.run_if(in_state(SimulationState::Running)),
            )
            .add_systems(
                FixedLast,
                RecentTicks::finish_tick.run_if(in_state(SimulationState::Running)),
            )
            .add_systems(OnExit(SimulationState::Running), RecentTicks::clear)
            .add_systems(
                Update,
                (
                    toggle_visibility.run_if(input_just_pressed(TOGGLE_KEY)),
                    // The frame rate also matters while the game is paused, so this can't use the default time
                    update_lines.run_if(on_real_timer(UPDATE_INTERVAL)),
                ),
            )
            .add_systems(
                EguiPrimaryContextPass,
                draw_performance.run_if(|display: Res<PerformanceDisplay>| display.is_visible),
            );
    }
}

#[derive(Resource)]
struct PerformanceDisplay {
    is_visible: bool,
    lines: Vec<(String, Color32)>,
}

/// The simulation runs at its own speed, so the frame rate doesn't tell us anything about it.
#[derive(Resource, Default)]
struct RecentTicks {
    started_at: Option<Instant>,
    ticks: VecDeque<Tick>,
}

struct Tick {
    finished_at: Duration,
    duration: Duration,
}

impl RecentTicks {
    fn start_tick(mut recent_ticks: ResMut<Self>) {
        recent_ticks.started_at = Some(Instant::now());
    }

    fn finish_tick(mut recent_ticks: ResMut<Self>, time: Res<Time<Real>>) {
        let Some(started_at) = recent_ticks.started_at.take() else {
            return;
        };
        recent_ticks.add(Tick {
            finished_at: time.elapsed(),
            duration: started_at.elapsed(),
        });
    }

    /// We'd count breaks as slow ticks otherwise.
    fn clear(mut recent_ticks: ResMut<Self>) {
        *recent_ticks = Self::default();
    }

    fn add(&mut self, tick: Tick) {
        if self.ticks.len() == REMEMBERED_TICKS {
            self.ticks.pop_front();
        }
        self.ticks.push_back(tick);
    }

    fn describe(&self) -> Option<(String, Color32)> {
        if self.ticks.len() < REQUIRED_TICKS {
            return None;
        }
        let time = self.ticks.back()?.finished_at - self.ticks.front()?.finished_at;
        let per_second = (self.ticks.len() - 1) as f64 / time.as_secs_f64();

        let durations = self.ticks.iter().map(|x| x.duration);
        let slowest = durations.clone().max()?;
        let average = durations.sum::<Duration>() / self.ticks.len() as u32;

        let color = if per_second.round() < TICKS_PER_SECOND {
            RED
        } else if slowest > TICK_BUDGET {
            YELLOW
        } else {
            GREEN
        };
        Some((describe("Sim", per_second, average, slowest), color))
    }
}

fn toggle_visibility(mut display: ResMut<PerformanceDisplay>) {
    display.is_visible = !display.is_visible;
}

fn update_lines(
    diagnostics: Res<DiagnosticsStore>,
    recent_ticks: Res<RecentTicks>,
    simulation_state: Option<Res<State<SimulationState>>>,
    mut display: ResMut<PerformanceDisplay>,
) {
    display.lines.clear();
    display.lines.extend(describe_frames(&diagnostics));

    // There's no simulation while loading
    if let Some(state) = simulation_state {
        display.lines.push(match state.get() {
            SimulationState::Running => recent_ticks
                .describe()
                .unwrap_or_else(|| ("Sim: ...".into(), Color32::GRAY)),
            SimulationState::Paused => ("Sim: paused".into(), Color32::GRAY),
        });
    }
}

fn describe_frames(diagnostics: &DiagnosticsStore) -> Option<(String, Color32)> {
    // Contains the last 120 frames
    let frame_times = diagnostics.get(&FrameTimeDiagnosticsPlugin::FRAME_TIME)?;
    let average = frame_times.average()?;
    let slowest = frame_times.values().copied().fold(0.0, f64::max);
    let [average, slowest] = [average, slowest].map(|x| Duration::from_secs_f64(x / 1000.0));

    // The average of `FrameTimeDiagnosticsPlugin::FPS` would be too high, as it ignores that slow frames last longer
    let per_second = 1.0 / average.as_secs_f64();
    Some((
        describe("FPS", per_second, average, slowest),
        frame_rate_color(per_second as f32),
    ))
}

fn describe(name: &str, per_second: f64, average: Duration, slowest: Duration) -> String {
    let average = average.as_secs_f64() * 1000.0;
    let slowest = slowest.as_micros().div_ceil(1000);
    format!("{name}: {per_second:.0} (~{average:.1}ms, {slowest}ms max)")
}

/// Goes from dark red over yellow to green.
fn frame_rate_color(frames_per_second: f32) -> Color32 {
    let progress = remap_clamp(frames_per_second, 20.0..=60.0, 0.0..=1.0);
    let hue = lerp(0.0..=1.0 / 3.0, progress);
    // Even darker colors would be hard to read in front of our dark background
    let brightness = lerp(0.5..=0.7, progress);
    Hsva::new(hue, 1.0, brightness, 1.0).into()
}

fn draw_performance(mut context: EguiContexts, display: Res<PerformanceDisplay>) -> BevyResult {
    Area::new("Performance".into())
        .anchor(Align2::LEFT_TOP, vec2(4.0, 2.0))
        // There's nothing to click on, so it shouldn't get in the way of whatever is behind it
        .interactable(false)
        .show(context.ctx_mut()?, |ui| {
            ui.style_mut().wrap_mode = Some(TextWrapMode::Extend);
            ui.spacing_mut().item_spacing.y = 0.0;
            for (text, color) in &display.lines {
                ui.label(RichText::new(text).monospace().size(11.0).color(*color));
            }
        });

    Ok(())
}

#[cfg(test)]
mod test {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case::unplayable(5.0, [188, 0, 0])]
    #[case::slow(20.0, [188, 0, 0])]
    #[case::in_between(40.0, [203, 203, 0])]
    #[case::smooth(60.0, [0, 218, 0])]
    #[case::very_smooth(144.0, [0, 218, 0])]
    fn frame_rate_has_a_color(#[case] frames_per_second: f32, #[case] expected: [u8; 3]) {
        let color = frame_rate_color(frames_per_second).to_array();
        assert_eq!(expected, color[..3]);
    }

    fn recent_ticks(milliseconds_between_ticks: u64, durations: &[u64]) -> RecentTicks {
        let mut result = RecentTicks::default();
        for (i, duration) in durations.iter().enumerate() {
            result.add(Tick {
                finished_at: Duration::from_millis(i as u64 * milliseconds_between_ticks),
                duration: Duration::from_millis(*duration),
            });
        }
        result
    }

    #[rstest]
    #[case::fast(100, 100, "Sim: 10 (~3.0ms, 100ms max)", GREEN)]
    #[case::slow_tick(100, 200, "Sim: 10 (~5.0ms, 200ms max)", YELLOW)]
    #[case::too_slow(125, 200, "Sim: 8 (~5.0ms, 200ms max)", RED)]
    fn simulation_has_a_color(
        #[case] milliseconds_between_ticks: u64,
        #[case] slowest: u64,
        #[case] text: &str,
        #[case] color: Color32,
    ) {
        // The first one is too old to matter
        let mut durations = vec![5000];
        durations.extend([1; REMEMBERED_TICKS - 1]);
        durations.push(slowest);
        let ticks = recent_ticks(milliseconds_between_ticks, &durations);
        assert_eq!(Some((text.to_string(), color)), ticks.describe());
    }

    #[test]
    fn simulation_speed_is_unknown_in_the_beginning() {
        let describe = |ticks| recent_ticks(100, &vec![1; ticks]).describe();
        assert_eq!(None, describe(0));
        assert_eq!(None, describe(REQUIRED_TICKS - 1));
        assert!(describe(REQUIRED_TICKS).is_some());
    }
}
