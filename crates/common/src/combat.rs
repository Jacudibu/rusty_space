//! The rules for who hurts whom, and how much. Nothing in here ever misses or depends on chance.
//!
//! All percentages are integers, so everybody ends up with exactly the same result.

use crate::session_data::ship_configs::GunStats;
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

/// How much of its damage gets through to a target like that, in percent.
#[must_use]
pub fn effectiveness(gun: &GunStats, target: ShipSize, has_shield: bool) -> u32 {
    let of_layer = if has_shield {
        effectiveness_against_shield(gun.kind)
    } else {
        effectiveness_against_hull(gun.kind)
    };
    of_layer * effectiveness_against_size(gun.kind, gun.size, target) / 100
}

/// How fast these guns would hurt a target like that. Only meant for comparisons.
#[must_use]
pub fn damage_of<'a>(
    guns: impl IntoIterator<Item = &'a GunStats>,
    target: ShipSize,
    has_shield: bool,
) -> f32 {
    let damage = guns.into_iter().map(|gun| {
        let damage = u64::from(gun.damage) * u64::from(effectiveness(gun, target, has_shield));
        damage * 1000 / gun.cooldown.max(1)
    });
    damage.sum::<u64>() as f32
}

/// How much somebody would like to fire at a target. The highest value wins: That's whoever takes a lot of [damage](damage_of),
/// as long as somebody else isn't a lot closer. See `enemy_search` for the fastest way to find them.
#[must_use]
pub fn attractiveness(damage: f32, distance: f32) -> f32 {
    /// Without this, anyone who's right next to the ship would always be the best target.
    const MINIMUM_DISTANCE: f32 = 100.0;

    damage / (distance + MINIMUM_DISTANCE)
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
