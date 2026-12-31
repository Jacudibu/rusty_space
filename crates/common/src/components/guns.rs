use crate::session_data::ship_configs::GunStats;
use crate::simulation_time::SimulationTimestamp;
use bevy::prelude::Component;
use std::collections::BTreeMap;

/// Everything a ship or station is able to shoot with. Nobody has this without any guns.
#[derive(Component, Clone, Debug)]
pub struct Guns {
    guns: Vec<Gun>,
}

#[derive(Clone, Debug)]
pub struct Gun {
    pub stats: GunStats,
    pub ready_at: SimulationTimestamp,
}

impl Guns {
    /// Returns None if there aren't any.
    #[must_use]
    pub fn new(stats: &[GunStats]) -> Option<Self> {
        let guns = stats.iter().map(|stats| Gun {
            stats: stats.clone(),
            ready_at: SimulationTimestamp::MIN,
        });
        let guns: Vec<_> = guns.collect();
        (!guns.is_empty()).then_some(Self { guns })
    }

    /// Only meant for loading a universe.
    #[must_use]
    pub fn with_cooldowns(mut self, ready_at: &[SimulationTimestamp]) -> Self {
        for (gun, ready_at) in self.guns.iter_mut().zip(ready_at) {
            gun.ready_at = *ready_at;
        }
        self
    }

    /// Only meant for stations: Every gun that was already there before still has to cool down, no matter where it is now.
    #[must_use]
    pub fn with_cooldowns_of(mut self, previous: &Self) -> Self {
        let mut cooldowns = BTreeMap::<_, Vec<_>>::new();
        for gun in previous.guns.iter().rev() {
            let kind = (gun.stats.kind, gun.stats.size);
            cooldowns.entry(kind).or_default().push(gun.ready_at);
        }
        for gun in &mut self.guns {
            let cooldowns = cooldowns.get_mut(&(gun.stats.kind, gun.stats.size));
            if let Some(ready_at) = cooldowns.and_then(Vec::pop) {
                gun.ready_at = ready_at;
            }
        }
        self
    }

    /// How far away the ship should stay from its target, so that everything that fires forward is in range.
    /// Turrets are weaker, so they only count if there's nothing else. Guns without enough ammunition don't count at all.
    ///
    /// Returns None if none of them is able to fire anymore.
    #[must_use]
    pub fn combat_distance(&self, ammunition: u32) -> Option<f32> {
        /// Targets usually move, so it shouldn't be right at the limit.
        const SHARE_OF_RANGE: f32 = 0.8;

        let shortest = |is_turret: bool| {
            let guns = self.usable_with(ammunition);
            let guns = guns.filter(|x| x.arc.is_none() == is_turret);
            guns.map(|x| x.range).min()
        };
        let range = shortest(false).or_else(|| shortest(true))?;
        Some(range as f32 * SHARE_OF_RANGE)
    }

    /// Everything that's able to fire with this much ammunition on board.
    pub fn usable_with(&self, ammunition: u32) -> impl Iterator<Item = &GunStats> {
        let guns = self.guns.iter().map(|x| &x.stats);
        guns.filter(move |x| x.ammunition <= ammunition)
    }

    /// Whether there are guns that need ammunition, but not enough of it for any of them.
    #[must_use]
    pub fn are_out_of_ammunition(&self, ammunition: u32) -> bool {
        let mut needs = self.guns.iter().map(|x| x.stats.ammunition);
        let least = needs.by_ref().filter(|x| *x > 0).min();
        least.is_some_and(|x| ammunition < x)
    }

    #[must_use]
    pub fn need_ammunition(&self) -> bool {
        self.guns.iter().any(|x| x.stats.ammunition > 0)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Gun> {
        self.guns.iter()
    }

    pub fn get_mut(&mut self, index: usize) -> Option<&mut Gun> {
        self.guns.get_mut(index)
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::session_data::ship_configs::FiringArc;
    use game_data::{GunKind, ShipSize};
    use rstest::rstest;

    fn gun(range: u32, ammunition: u32, is_turret: bool) -> GunStats {
        GunStats {
            range,
            ammunition,
            arc: (!is_turret).then(|| FiringArc::new(40.0, 0.0)),
            ..GunStats::mock(GunKind::Beam, ShipSize::S, 1)
        }
    }

    #[rstest]
    #[case::shortest_weapon(100, Some(400.0))]
    #[case::not_enough_for_the_shortest_weapon(5, Some(800.0))]
    #[case::only_turrets(1, Some(80.0))]
    fn only_guns_with_ammunition_count(#[case] ammunition: u32, #[case] expected: Option<f32>) {
        let guns = [gun(1000, 5, false), gun(500, 10, false), gun(100, 0, true)];
        let guns = Guns::new(&guns).unwrap();
        assert_eq!(expected, guns.combat_distance(ammunition));
    }

    #[test]
    fn beams_never_run_out_of_ammunition() {
        let [beam, kinetic, missile] = [0, 2, 10].map(|x| gun(100, x, false));
        let is_out = |guns: &[&GunStats], ammunition| {
            let guns: Vec<_> = guns.iter().copied().cloned().collect();
            Guns::new(&guns).unwrap().are_out_of_ammunition(ammunition)
        };
        assert!(!is_out(&[&beam], 0));
        assert!(is_out(&[&beam, &kinetic], 1));
        assert!(!is_out(&[&kinetic, &missile], 2));
        assert!(is_out(&[&kinetic, &missile], 1));
    }

    #[test]
    fn new_turrets_do_not_reset_the_others() {
        let ready_at = [1, 2, 3].map(SimulationTimestamp::from);
        let mock = |kind, size| GunStats::mock(kind, size, 1);
        let beam = mock(GunKind::Beam, ShipSize::S);
        let missile = mock(GunKind::Explosive, ShipSize::M);
        let old = Guns::new(&[beam.clone(), beam.clone(), missile.clone()]).unwrap();
        let old = old.with_cooldowns(&ready_at);

        let large = mock(GunKind::Beam, ShipSize::L);
        let new = [&beam, &beam, &beam, &large, &missile].map(Clone::clone);
        let new = Guns::new(&new).unwrap().with_cooldowns_of(&old);
        let new: Vec<_> = new.iter().map(|x| x.ready_at).collect();
        let never = SimulationTimestamp::MIN;
        let [a, b, c] = ready_at;
        assert_eq!(vec![a, b, never, never, c], new);
    }

    #[test]
    fn ships_without_guns_do_not_fight() {
        assert!(Guns::new(&[]).is_none());
        let guns = Guns::new(&[gun(100, 5, false)]).unwrap();
        assert_eq!(None, guns.combat_distance(4));
    }
}
