//! Remembers how much is going on in every sector, so that fights are visible even if ships and shots are not.

use bevy::app::{App, Plugin, Update};
use bevy::math::{Vec2, ops};
use bevy::platform::collections::HashMap;
use bevy::prelude::{
    IntoScheduleConfigs, MessageReader, OnExit, Res, ResMut, Resource, Time, in_state,
};
use common::events::ShotWasFiredEvent;
use common::states::ApplicationState;
use common::types::entity_wrappers::SectorEntity;

/// How long a shot has an effect, in seconds. Most guns have fired again by then.
const DURATION: f32 = 3.0;
/// Anything below that isn't worth mentioning anymore. That's less than the weakest gun.
const MINIMUM: f32 = 1.0;
/// The damage of all recent shots. Small fights are between two ships, and large ones between thousands of them.
const SMALL_FIGHT: f32 = 50.0;
const LARGE_FIGHT: f32 = 200_000.0;

pub struct FightPlugin;
impl Plugin for FightPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<ShotWasFiredEvent>();
        app.init_resource::<Fights>();
        app.add_systems(
            Update,
            watch_fights.run_if(in_state(ApplicationState::InGame)),
        );
        app.add_systems(
            OnExit(ApplicationState::InGame),
            |mut fights: ResMut<Fights>| fights.recent_damage.clear(),
        );
    }
}

#[derive(Resource, Default)]
pub struct Fights {
    /// Only contains sectors with a fight.
    recent_damage: HashMap<SectorEntity, f32>,
}

impl Fights {
    /// From 0.0 (nobody is fighting) to 1.0. Every time there are ten times as many ships, it gets higher by the same amount.
    pub fn strength(&self, sector: SectorEntity) -> f32 {
        /// Even the smallest fight should be noticeable.
        const SMALLEST: f32 = 0.2;
        let Some(damage) = self.recent_damage.get(&sector) else {
            return 0.0;
        };
        // Ends slowly instead of all at once
        let smallest = SMALLEST * (damage / SMALL_FIGHT).min(1.0);
        let size = ops::ln(damage.max(SMALL_FIGHT) / SMALL_FIGHT);
        let size = size / ops::ln(LARGE_FIGHT / SMALL_FIGHT);
        smallest + (1.0 - SMALLEST) * size.min(1.0)
    }
}

fn watch_fights(
    mut shots: MessageReader<ShotWasFiredEvent>,
    mut fights: ResMut<Fights>,
    time: Res<Time>,
) {
    if fights.recent_damage.is_empty() && shots.is_empty() {
        return;
    }
    let remaining = ops::exp(-time.delta_secs() / DURATION);
    fights.recent_damage.retain(|_, damage| {
        *damage *= remaining;
        *damage > MINIMUM
    });
    for shot in shots.read() {
        *fights.recent_damage.entry(shot.hit_at.sector).or_default() += shot.damage as f32;
    }
}

/// Where something that's shaking is right now, from -1.0 to 1.0 on both axes.
/// Several waves with different speeds never seem to repeat themselves. The seed makes sure that not everything moves in sync.
pub fn shake(seconds: f32, seed: f32) -> Vec2 {
    let wave = |speed: f32, offset: f32| ops::sin(seconds * speed + seed * 1.7 + offset);
    Vec2::new(
        0.6 * wave(47.0, 0.0) + 0.4 * wave(71.0, 1.3),
        0.6 * wave(53.0, 2.1) + 0.4 * wave(67.0, 0.4),
    )
}

#[cfg(test)]
mod test {
    use super::*;
    use bevy::prelude::Entity;

    #[test]
    fn large_fights_are_stronger_but_have_a_limit() {
        let sector = SectorEntity::from(Entity::PLACEHOLDER);
        let strength = |damage: f32| {
            let recent_damage = [(sector, damage)].into();
            Fights { recent_damage }.strength(sector)
        };
        assert_eq!(0.0, Fights::default().strength(sector));
        let strengths = [5.0, 50.0, 5_000.0, 200_000.0].map(strength);
        assert!(strengths.is_sorted_by(|a, b| a < b), "{strengths:?}");
        assert_eq!(1.0, strengths[3]);
        assert_eq!(1.0, strength(1e9));
    }

    #[test]
    fn nothing_shakes_too_far() {
        for i in 0..1000 {
            let offset = shake(i as f32 * 0.016, 3.0);
            assert!(offset.abs().max_element() <= 1.0);
        }
    }
}
