use crate::combat;
use crate::constants;
use crate::session_data::ship_configs::{GunStats, ShipConfigurationComputedStats};
use crate::simulation_time::{CurrentSimulationTimestamp, SimulationTimestamp};
use bevy::prelude::Component;
use game_data::ShipSize;

/// Everything around a shot that isn't about the gun or the target, both in percent.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct DamageModifiers {
    /// How much more damage the gun deals.
    pub bonus: u32,
    /// How much less damage the target takes.
    pub reduction: u32,
}

impl DamageModifiers {
    /// Two of them, multiplied with each other.
    fn percentages(&self) -> u64 {
        u64::from(100 + self.bonus) * u64::from(100u32.saturating_sub(self.reduction))
    }
}

/// How much damage something is still able to take. Everything with this component can be attacked.
#[derive(Component, Clone, Debug, PartialEq)]
pub struct Health {
    /// The remaining hull points. It's going to be destroyed once there are none left.
    hull: u32,
    max_hull: u32,
    /// What was left of the shield at the time of the last hit. It has probably recovered since then.
    shield: u32,
    max_shield: u32,
    last_hit: SimulationTimestamp,
    size: ShipSize,
}

impl Health {
    /// Without a scratch.
    #[must_use]
    pub fn new(stats: &ShipConfigurationComputedStats) -> Self {
        Self {
            hull: stats.hull_points,
            max_hull: stats.hull_points,
            shield: stats.shield,
            max_shield: stats.shield,
            last_hit: SimulationTimestamp::MIN,
            size: stats.size,
        }
    }

    /// These don't have a shield, and are as easy to hit as the largest ships.
    #[must_use]
    pub fn of_station(hull_points: u32) -> Self {
        Self {
            hull: hull_points,
            max_hull: hull_points,
            shield: 0,
            max_shield: 0,
            last_hit: SimulationTimestamp::MIN,
            size: ShipSize::XL,
        }
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn mock(hull: u32, shield: u32, size: ShipSize) -> Self {
        Self {
            hull,
            max_hull: hull,
            shield,
            max_shield: shield,
            last_hit: SimulationTimestamp::MIN,
            size,
        }
    }

    /// Only meant for loading a universe. Otherwise, use [Self::take_hit].
    #[must_use]
    pub fn with_damage(mut self, hull: u32, shield: u32, last_hit: SimulationTimestamp) -> Self {
        self.hull = hull.min(self.max_hull);
        self.shield = shield.min(self.max_shield);
        self.last_hit = last_hit;
        self
    }

    #[must_use]
    pub fn hull(&self) -> u32 {
        self.hull
    }

    #[must_use]
    pub fn max_hull(&self) -> u32 {
        self.max_hull
    }

    #[must_use]
    pub fn max_shield(&self) -> u32 {
        self.max_shield
    }

    #[must_use]
    pub fn last_hit(&self) -> SimulationTimestamp {
        self.last_hit
    }

    /// See the field with the same name. Usually, [Self::shield] is the one to ask for.
    #[must_use]
    pub fn shield_after_last_hit(&self) -> u32 {
        self.shield
    }

    #[must_use]
    pub fn is_destroyed(&self) -> bool {
        self.hull == 0
    }

    /// How many hull points it takes until it's as good as new.
    #[must_use]
    pub fn missing_hull(&self) -> u32 {
        self.max_hull - self.hull
    }

    /// Ships in this state retreat. The limit is a percentage of the hull, and may depend on their fleet.
    #[must_use]
    pub fn is_badly_damaged(&self, limit: u32) -> bool {
        let limit = u64::from(self.max_hull) * u64::from(limit);
        u64::from(self.hull) * 100 < limit
    }

    /// Whether it has been hit within the last couple of seconds.
    #[must_use]
    pub fn is_under_attack(&self, now: CurrentSimulationTimestamp) -> bool {
        let is_over = self.last_hit.milliseconds() + constants::SHIELD_RECHARGE_DELAY <= now.get();
        self.last_hit != SimulationTimestamp::MIN && !is_over
    }

    /// The damage stays the same, no matter whether something has been added or taken away. That's never enough to destroy it.
    pub fn change_max_hull(&mut self, max_hull: u32) {
        if self.is_destroyed() {
            return;
        }
        self.hull = max_hull.saturating_sub(self.missing_hull()).max(1);
        self.max_hull = max_hull.max(1);
    }

    /// Shipyards do that for ships, and builders for stations.
    pub fn repair(&mut self, hull_points: u32) {
        self.hull = self.hull.saturating_add(hull_points).min(self.max_hull);
    }

    /// What's left of the shield right now. It recharges once there hasn't been a hit for a while.
    #[must_use]
    pub fn shield(&self, now: CurrentSimulationTimestamp) -> u32 {
        let missing = self.max_shield - self.shield;
        if missing == 0 {
            return self.shield;
        }
        let since_last_hit = now.get().saturating_sub(self.last_hit.milliseconds());
        let recharging_for = since_last_hit.saturating_sub(constants::SHIELD_RECHARGE_DELAY);
        let recharged =
            u64::from(self.max_shield) * recharging_for / constants::SHIELD_RECHARGE_DURATION;
        self.shield + recharged.min(missing.into()) as u32
    }

    #[must_use]
    pub fn size(&self) -> ShipSize {
        self.size
    }

    /// The shield goes first. If a shot breaks it, what's left of the shot damages the hull.
    pub fn take_hit(
        &mut self,
        gun: &GunStats,
        modifiers: DamageModifiers,
        now: CurrentSimulationTimestamp,
    ) {
        let size = combat::effectiveness_against_size(gun.kind, gun.size, self.size);
        // All percentages at once, so nothing gets rounded before the end
        let damage = u64::from(gun.damage) * u64::from(size) * modifiers.percentages();
        let against_shield = u64::from(combat::effectiveness_against_shield(gun.kind));
        let against_hull = u64::from(combat::effectiveness_against_hull(gun.kind));
        const PERCENTAGES: u64 = 100 * 100 * 100 * 100;

        let shield = u64::from(self.shield(now));
        let absorbed = (damage * against_shield / PERCENTAGES).min(shield);
        let used_up = (absorbed * PERCENTAGES).div_ceil(against_shield);
        let is_broken = absorbed == shield;
        let remaining = if is_broken {
            damage.saturating_sub(used_up)
        } else {
            0
        };
        let hull_damage = remaining * against_hull / PERCENTAGES;

        self.shield = (shield - absorbed) as u32;
        self.hull = u64::from(self.hull).saturating_sub(hull_damage) as u32;
        self.last_hit = now.add_milliseconds(0);
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::simulation_time::SimulationTime;
    use game_data::GunKind;
    use rstest::rstest;
    use std::time::Duration;

    fn time(milliseconds: u64) -> SimulationTime {
        SimulationTime::restore(Duration::from_millis(milliseconds), 0)
    }

    #[rstest]
    #[case::beam_shield(GunKind::Beam, 1000, ShipSize::M, (1000, 850))]
    #[case::beam_hull(GunKind::Beam, 0, ShipSize::M, (950, 0))]
    #[case::kinetic_shield(GunKind::Kinetic, 1000, ShipSize::M, (1000, 950))]
    #[case::kinetic_hull(GunKind::Kinetic, 0, ShipSize::M, (850, 0))]
    #[case::explosive_large(GunKind::Explosive, 0, ShipSize::L, (850, 0))]
    #[case::small_target(GunKind::Kinetic, 0, ShipSize::S, (940, 0))]
    // Half of the shot is enough for the shield, the other half does half its damage
    #[case::breaks_shield(GunKind::Beam, 75, ShipSize::M, (975, 0))]
    fn damage_depends_on_the_gun(
        #[case] kind: GunKind,
        #[case] shield: u32,
        #[case] size: ShipSize,
        #[case] expected: (u32, u32),
    ) {
        let gun = GunStats::mock(kind, ShipSize::M, 100);
        let mut target = Health::mock(1000, shield, size);
        target.take_hit(&gun, DamageModifiers::default(), time(0).now());
        assert_eq!(expected, (target.hull(), target.shield(time(0).now())));
    }

    #[test]
    fn shields_recharge_after_a_while() {
        let gun = GunStats::mock(GunKind::Explosive, ShipSize::M, 1000);
        let mut target = Health::mock(1000, 1000, ShipSize::M);
        let hit_at = 5_000;
        target.take_hit(&gun, DamageModifiers::default(), time(hit_at).now());

        let start = hit_at + constants::SHIELD_RECHARGE_DELAY;
        let duration = constants::SHIELD_RECHARGE_DURATION;
        for (at, expected) in [
            (hit_at, 0),
            (start, 0),
            (start + duration / 2, 500),
            (start + duration, 1000),
            (start + duration * 100, 1000),
        ] {
            assert_eq!(expected, target.shield(time(at).now()));
        }
        assert_eq!(1000, target.hull());

        // The next hit continues from there
        target.take_hit(
            &GunStats::mock(GunKind::Explosive, ShipSize::M, 100),
            DamageModifiers::default(),
            time(start + duration / 2).now(),
        );
        assert_eq!(400, target.shield_after_last_hit());
    }

    #[rstest]
    #[case::larger(150, 110)]
    #[case::smaller(80, 40)]
    #[case::smaller_than_the_damage(30, 1)]
    fn damage_does_not_depend_on_the_size_of_the_station(
        #[case] max_hull: u32,
        #[case] expected: u32,
    ) {
        let health = Health::of_station(100);
        let mut health = health.with_damage(60, 0, SimulationTimestamp::from(1));
        health.change_max_hull(max_hull);
        assert_eq!((expected, max_hull), (health.hull(), health.max_hull()));

        // Whoever is already gone stays that way
        let gun = GunStats::mock(GunKind::Explosive, ShipSize::M, u32::MAX);
        health.take_hit(&gun, DamageModifiers::default(), time(0).now());
        health.change_max_hull(1_000);
        assert!(health.is_destroyed());
    }

    #[rstest]
    #[case::none(0, 0, 900)]
    #[case::stronger(20, 0, 880)]
    #[case::protected(0, 35, 935)]
    #[case::both(50, 50, 925)]
    #[case::invincible(50, 100, 1_000)]
    fn modifiers_are_multiplied(#[case] bonus: u32, #[case] reduction: u32, #[case] hull: u32) {
        let gun = GunStats::mock(GunKind::Explosive, ShipSize::M, 100);
        let mut target = Health::mock(1_000, 0, ShipSize::M);
        target.take_hit(&gun, DamageModifiers { bonus, reduction }, time(0).now());
        assert_eq!(hull, target.hull());
    }

    #[test]
    fn nobody_has_less_than_nothing() {
        let mut target = Health::mock(10, 10, ShipSize::M);
        let gun = GunStats::mock(GunKind::Explosive, ShipSize::M, u32::MAX);
        target.take_hit(&gun, DamageModifiers::default(), time(0).now());
        assert!(target.is_destroyed());
        assert_eq!(0, target.shield(time(0).now()));
    }
}
