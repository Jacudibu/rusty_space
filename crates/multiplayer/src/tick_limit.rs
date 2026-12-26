use bevy::prelude::{Fixed, Time, Virtual};
use std::time::Duration;

/// Makes sure that not more than this many ticks are simulated during the current frame. Time stands still after that.
///
/// Has to be called right before Bevy decides how many ticks it's going to run
/// ([BeforeFixedMainLoop](bevy::app::RunFixedMainLoopSystems::BeforeFixedMainLoop)).
pub(crate) fn limit_ticks(ticks: u32, virtual_time: &mut Time<Virtual>, fixed_time: &Time<Fixed>) {
    // Ships should get as far as they are able to without another tick, or they'd jump back as soon as we have to wait
    let limit = fixed_time.timestep() * (ticks + 1) - Duration::from_nanos(1);
    if fixed_time.overstep() + virtual_time.delta() > limit {
        // That's how much time has passed since the last frame, and all that Bevy cares about
        virtual_time.advance_by(limit.saturating_sub(fixed_time.overstep()));
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use bevy::app::FixedUpdate;
    use bevy::app::{RunFixedMainLoop, RunFixedMainLoopSystems};
    use bevy::prelude::App;
    use bevy::prelude::{IntoScheduleConfigs, Res, ResMut, Resource};
    use bevy::time::{TimePlugin, TimeUpdateStrategy};
    use rstest::rstest;

    #[derive(Resource, Default)]
    struct Ticks(u32);

    #[derive(Resource)]
    struct Limit(u32);

    #[rstest]
    #[case::high_frame_rate(7)]
    #[case::as_many_frames_as_ticks(100)]
    #[case::low_frame_rate(240)]
    fn ticks_are_limited(#[case] milliseconds_per_frame: u64) {
        let mut app = App::new();
        app.add_plugins(TimePlugin)
            .insert_resource(Time::<Fixed>::from_seconds(0.1))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                milliseconds_per_frame,
            )))
            .init_resource::<Ticks>()
            .insert_resource(Limit(0))
            .add_systems(FixedUpdate, |mut ticks: ResMut<Ticks>| ticks.0 += 1)
            .add_systems(
                RunFixedMainLoop,
                (|limit: Res<Limit>, mut virtual_time: ResMut<_>, fixed_time: Res<_>| {
                    limit_ticks(limit.0, &mut virtual_time, &fixed_time)
                })
                .in_set(RunFixedMainLoopSystems::BeforeFixedMainLoop),
            );

        let mut run = |limit: u32, frames: usize| {
            app.insert_resource(Limit(limit));
            let before = app.world().resource::<Ticks>().0;
            for _ in 0..frames {
                app.update();
            }
            let fixed_time = app.world().resource::<Time<Fixed>>();
            (
                app.world().resource::<Ticks>().0 - before,
                fixed_time.overstep_fraction(),
            )
        };
        assert_eq!((0, 1.0), run(0, 1000));
        // It's already waiting for that
        assert_eq!(1, run(1, 1).0);
        assert_eq!((0, 1.0), run(0, 1000));

        let ticks = run(10, 1000).0;
        let expected = milliseconds_per_frame as u32 * 10;
        assert!(
            ticks.abs_diff(expected) <= 1,
            "{ticks} instead of {expected}"
        );
    }
}
