use bevy::math::{Rot2, Vec2, ops};
use game_data::{GunKind, Milliseconds, ShipModuleEffect, ShipModuleVersion, ShipSize};
use game_data::{ShipSlot, ShipSlotMount};

/// Everything about a single gun that never changes.
#[derive(Clone, Debug, PartialEq)]
pub struct GunStats {
    /// The index of its slot. Tells where the gun is, but that's only for the looks. Turrets of stations just count up.
    pub slot: usize,
    pub kind: GunKind,
    pub size: ShipSize,
    /// Of a single shot.
    pub damage: u32,
    pub range: u32,
    pub cooldown: Milliseconds,
    /// How much of it a single shot uses up.
    pub ammunition: u32,
    /// Turrets are able to fire in all directions, so they don't have one.
    pub arc: Option<FiringArc>,
}

/// Where a gun is able to fire at.
#[derive(Clone, Debug, PartialEq)]
pub struct FiringArc {
    /// The center of the arc, relative to where the ship is facing.
    direction: Rot2,
    /// The cosine of half of its angle. That's a lot faster to compare.
    min_cos: f32,
}

impl FiringArc {
    #[must_use]
    pub fn new(arc: f32, direction: f32) -> Self {
        Self {
            // Slots count clockwise
            direction: Rot2::degrees(-direction),
            min_cos: ops::cos((arc / 2.0).to_radians()),
        }
    }

    /// # Arguments
    /// - `forward`: Where the ship is facing.
    /// - `delta`: From the ship to the target.
    #[must_use]
    pub fn contains(&self, forward: Vec2, delta: Vec2) -> bool {
        let center = self.center(forward);
        center.dot(delta) >= self.min_cos * delta.length()
    }

    #[must_use]
    pub fn center(&self, forward: Vec2) -> Vec2 {
        self.direction * forward
    }

    /// The cosine of half of its angle.
    #[must_use]
    pub fn min_cos(&self) -> f32 {
        self.min_cos
    }
}

impl GunStats {
    /// Returns None if that's not a gun.
    pub(super) fn new(index: usize, slot: &ShipSlot, module: &ShipModuleVersion) -> Option<Self> {
        let arc = match slot.kind {
            ShipSlotMount::Weapon { arc, direction } => Some(FiringArc::new(arc, direction)),
            ShipSlotMount::Turret | ShipSlotMount::Internal => None,
        };
        Some(Self {
            slot: index,
            arc,
            ..Self::of_turret(slot.size, module)?
        })
    }

    /// Something that isn't part of a ship, so there's no slot. Returns None if that's not a gun.
    #[must_use]
    pub fn of_turret(size: ShipSize, module: &ShipModuleVersion) -> Option<Self> {
        let ShipModuleEffect::Gun {
            kind,
            damage,
            range,
            cooldown,
            ammunition,
        } = module.effect
        else {
            return None;
        };
        Some(Self {
            slot: 0,
            kind,
            size,
            damage,
            range,
            cooldown,
            ammunition,
            arc: None,
        })
    }

    /// Whether both of them would always choose the same target. Only turrets do that, no matter where they are.
    #[must_use]
    pub fn is_same_turret(&self, other: &Self) -> bool {
        *self
            == Self {
                slot: self.slot,
                ..other.clone()
            }
    }

    /// Whether the target is close enough and inside of the arc.
    #[must_use]
    pub fn reaches(&self, forward: Vec2, delta: Vec2) -> bool {
        let range = self.range as f32;
        delta.length_squared() <= range * range
            && (self.arc.as_ref()).is_none_or(|x| x.contains(forward, delta))
    }

    #[cfg(test)]
    pub(crate) fn mock(kind: GunKind, size: ShipSize, damage: u32) -> Self {
        Self {
            slot: 0,
            kind,
            size,
            damage,
            range: 100,
            cooldown: 1000,
            ammunition: 0,
            arc: None,
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case::ahead(0.0, 90.0, true)]
    #[case::too_far(0.0, 101.0, false)]
    #[case::edge(19.0, 90.0, true)]
    #[case::other_edge(-19.0, 90.0, true)]
    #[case::outside(21.0, 90.0, false)]
    #[case::behind(180.0, 90.0, false)]
    fn weapons_only_fire_forward(
        #[case] angle: f32,
        #[case] distance: f32,
        #[case] expected: bool,
    ) {
        let forward = Vec2::Y;
        let delta = Rot2::degrees(angle) * forward * distance;
        let turret = GunStats::mock(GunKind::Beam, ShipSize::S, 1);
        let weapon = GunStats {
            arc: Some(FiringArc::new(40.0, 0.0)),
            ..turret.clone()
        };
        assert_eq!(expected, weapon.reaches(forward, delta));
        assert_eq!(distance <= 100.0, turret.reaches(forward, delta));
    }

    #[test]
    fn arcs_may_point_to_the_side() {
        let arc = FiringArc::new(40.0, 90.0);
        assert!(arc.contains(Vec2::Y, Vec2::X));
        assert!(!arc.contains(Vec2::Y, Vec2::NEG_X));
    }
}
