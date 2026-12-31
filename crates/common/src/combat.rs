//! The rules for who hurts whom, and how much. Nothing in here ever misses or depends on chance.
//!
//! All percentages are integers, so everybody ends up with exactly the same result.

use crate::components::Health;
use crate::session_data::ship_configs::GunStats;
use crate::simulation_time::CurrentSimulationTimestamp;
use game_data::{GunKind, ShipSize};

/// How much damage of this kind gets through, in percent.
#[must_use]
pub fn effectiveness_against_shield(gun: GunKind) -> u32 {
    match gun {
        GunKind::Beam => 150,
        GunKind::Kinetic => 50,
        GunKind::Explosive => 100,
    }
}

/// Same as [effectiveness_against_shield], but once there's no shield left.
#[must_use]
pub fn effectiveness_against_hull(gun: GunKind) -> u32 {
    match gun {
        GunKind::Beam => 50,
        GunKind::Kinetic => 150,
        GunKind::Explosive => 100,
    }
}

/// Small ships are hard to hit with large guns, and even harder with missiles. In percent, on top of the ones above.
#[must_use]
pub fn effectiveness_against_size(gun: GunKind, gun_size: ShipSize, target: ShipSize) -> u32 {
    let steps = (gun_size as u32).saturating_sub(target as u32);
    let of_gun = 100 * 2_u32.pow(steps) / 5_u32.pow(steps);
    let of_missiles = match (gun, target) {
        (GunKind::Explosive, ShipSize::S) => 50,
        (GunKind::Explosive, ShipSize::M) => 100,
        (GunKind::Explosive, ShipSize::L | ShipSize::XL) => 150,
        _ => 100,
    };
    of_gun * of_missiles / 100
}

/// How much these guns would like to fire at a target. The highest value wins: That's whoever takes a lot of damage from them,
/// as long as somebody else isn't a lot closer.
#[must_use]
pub fn attractiveness<'a>(
    guns: impl IntoIterator<Item = &'a GunStats>,
    target: &Health,
    distance: f32,
    now: CurrentSimulationTimestamp,
) -> f32 {
    /// Without this, anyone who's right next to the ship would always be the best target.
    const MINIMUM_DISTANCE: f32 = 100.0;

    let damage = guns.into_iter().map(|gun| {
        let damage = u64::from(gun.damage) * u64::from(target.vulnerability_to(gun, now));
        damage * 1000 / gun.cooldown.max(1)
    });
    damage.sum::<u64>() as f32 / (distance + MINIMUM_DISTANCE)
}

#[cfg(test)]
mod test {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case::same_size(GunKind::Kinetic, ShipSize::M, ShipSize::M, 100)]
    #[case::larger_target(GunKind::Kinetic, ShipSize::S, ShipSize::L, 100)]
    #[case::smaller_target(GunKind::Beam, ShipSize::M, ShipSize::S, 40)]
    #[case::tiny_target(GunKind::Beam, ShipSize::L, ShipSize::S, 16)]
    #[case::missile_against_fighter(GunKind::Explosive, ShipSize::S, ShipSize::S, 50)]
    #[case::missile_against_destroyer(GunKind::Explosive, ShipSize::S, ShipSize::L, 150)]
    #[case::large_missile_against_fighter(GunKind::Explosive, ShipSize::L, ShipSize::S, 8)]
    fn the_size_of_the_target_matters(
        #[case] gun: GunKind,
        #[case] gun_size: ShipSize,
        #[case] target: ShipSize,
        #[case] expected: u32,
    ) {
        let result = effectiveness_against_size(gun, gun_size, target);
        assert_eq!(expected, result);
    }
}
