use crate::simulation_time::{Milliseconds, SimulationTimestamp};
use bevy::prelude::Component;
use game_data::ItemId;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

/// Everyone who works on a station. The happier they are, the faster they get things done.
///
/// How many of them there are and what they want depends on the modules of the station, see
/// [WorkforceDemand](crate::workforce_demand::WorkforceDemand).
#[derive(Component, Clone, Debug, Default, PartialEq, Eq)]
pub struct Workforce {
    /// Anything between 0 and [Self::MAX_HAPPINESS].
    pub happiness: u32,
    /// Everything the workers are using up right now, and when they are going to need more of it.
    /// If something isn't in here, they don't have any.
    pub supplied_until: BTreeMap<ItemId, SimulationTimestamp>,
    /// Everything the owner doesn't want to provide. It's neither bought nor used up.
    pub declined_supplies: BTreeSet<ItemId>,
}

impl Workforce {
    /// Happiness is measured in tenths of a percent, so it's able to change slowly without any rounding.
    pub const MAX_HAPPINESS: u32 = 1000;

    /// How long something takes with the current happiness. Completely happy workers only need half of the time.
    pub fn speed_up(&self, duration: Milliseconds) -> Milliseconds {
        let normal_speed = Milliseconds::from(Self::MAX_HAPPINESS);
        duration * normal_speed / (normal_speed + Milliseconds::from(self.happiness))
    }

    /// How fast everything is done with the current happiness, compared to unhappy workers.
    pub fn speed(&self) -> f32 {
        1.0 + self.happiness as f32 / Self::MAX_HAPPINESS as f32
    }

    /// Whether the workers have what they want right now.
    pub fn is_supplied_with(&self, item: &ItemId) -> bool {
        self.supplied_until.contains_key(item)
    }

    /// Nobody gets happy or unhappy right away.
    pub fn approach_happiness(&mut self, target: u32, max_change: u32) {
        match self.happiness.cmp(&target) {
            Ordering::Less => self.happiness = target.min(self.happiness + max_change),
            Ordering::Equal => {}
            Ordering::Greater => {
                self.happiness = target.max(self.happiness.saturating_sub(max_change));
            }
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case::unhappy(0, 30_000)]
    #[case::a_third(333, 22_505)]
    #[case::halfway(500, 20_000)]
    #[case::happy(1000, 15_000)]
    fn happy_workers_are_faster(#[case] happiness: u32, #[case] expected: Milliseconds) {
        let workforce = Workforce {
            happiness,
            ..Default::default()
        };
        assert_eq!(expected, workforce.speed_up(30_000));
        let from_speed = (30_000.0 / workforce.speed()) as Milliseconds;
        assert_eq!(expected, from_speed);
    }

    #[rstest]
    #[case::rises(100, 333, 103)]
    #[case::sinks(100, 0, 97)]
    #[case::stays(100, 100, 100)]
    #[case::does_not_rise_too_far(332, 333, 333)]
    #[case::does_not_sink_too_far(2, 0, 0)]
    fn happiness_changes_slowly(#[case] before: u32, #[case] target: u32, #[case] expected: u32) {
        let mut workforce = Workforce {
            happiness: before,
            ..Default::default()
        };
        workforce.approach_happiness(target, 3);
        assert_eq!(expected, workforce.happiness);
    }
}
