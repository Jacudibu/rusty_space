//! Every cluster has a name, and everything inside is named after it: the sector "Vega A" is in the cluster "Vega", and
//! "Vega A-II" is the second planet in there.

use crate::MapGenerator;
use common::types::universe_seed::RandomNumbersFor;
use hexx::Hex;
use rand::prelude::SliceRandom;

impl MapGenerator<'_> {
    /// Also works for sectors that don't exist yet. Two sectors never have the same name.
    pub fn name_of(&self, sector: Hex) -> String {
        let Some((cluster, index)) = self.clusters.place_in_cluster(sector) else {
            // Nothing leads there, except for gates in the universe of an older version
            return format!("[{},{}]", sector.x, sector.y);
        };
        format!("{} {}", self.name_of_cluster(cluster), letters(index))
    }

    /// The name that everything in the same cluster starts with. None if the sector isn't part of any cluster.
    pub fn name_of_cluster_with(&self, sector: Hex) -> Option<String> {
        let (cluster, _) = self.clusters.place_in_cluster(sector)?;
        Some(self.name_of_cluster(cluster))
    }

    /// No matter which clusters are found first, each of them already has its own place in the list of all names. Those next to
    /// the start come first, so names are only used again once players are really far away from there.
    fn name_of_cluster(&self, cluster: Hex) -> String {
        let mut names: Vec<_> = self.cluster_names.as_slice().iter().collect();
        let mut rng = (self.seed).for_sector(Hex::ZERO, RandomNumbersFor::ClusterNames);
        names.shuffle(&mut rng);

        let number = number_of(cluster);
        let name = names[number % names.len()];
        match number / names.len() {
            0 => name.clone(),
            times_used => format!("{name} {}", times_used + 1),
        }
    }
}

/// Counts all hexagons, one ring around the center after another.
fn number_of(hex: Hex) -> usize {
    let ring = hex.ulength();
    if ring == 0 {
        return 0;
    }
    let ring_size = 6 * ring as usize;
    let inside = 1 + ring_size * (ring as usize - 1) / 2;
    let position = Hex::ZERO.ring(ring).position(|x| x == hex);
    inside + position.expect("Every hexagon is part of its ring")
}

/// A to Z, followed by AA, AB and so on.
fn letters(index: usize) -> String {
    let last = char::from(b'A' + (index % 26) as u8);
    match index / 26 {
        0 => last.to_string(),
        others => letters(others - 1) + &last.to_string(),
    }
}

/// The planets around a star are counted from the inside to the outside, starting with 1.
pub(crate) fn name_of_planet(sector: &str, number: usize) -> String {
    format!("{sector}-{}", roman(number))
}

fn roman(mut number: usize) -> String {
    let mut result = String::new();
    for (value, numeral) in [(10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I")] {
        while number >= value {
            result += numeral;
            number -= value;
        }
    }
    result
}

#[cfg(test)]
mod test {
    use super::*;
    use rstest::rstest;
    use std::collections::HashSet;

    #[test]
    fn every_hexagon_has_its_own_number() {
        let numbers: HashSet<_> = Hex::ZERO.range(20).map(number_of).collect();
        let expected: HashSet<_> = (0..Hex::range_count(20) as usize).collect();
        assert_eq!(expected, numbers);
    }

    /// Any change in here means that existing maps get other names.
    #[rstest]
    #[case(Hex::ZERO, 0)]
    #[case(Hex::new(1, 0), 1)]
    #[case(Hex::new(2, -1), 18)]
    #[case(Hex::new(-3, 1), 27)]
    fn numbers_always_stay_the_same(#[case] hex: Hex, #[case] expected: usize) {
        assert_eq!(expected, number_of(hex));
    }

    #[rstest]
    #[case(0, "A")]
    #[case(25, "Z")]
    #[case(26, "AA")]
    #[case(53, "BB")]
    fn sectors_have_letters(#[case] index: usize, #[case] expected: &str) {
        assert_eq!(expected, letters(index));
    }

    #[rstest]
    #[case(1, "Vega A-I")]
    #[case(4, "Vega A-IV")]
    #[case(7, "Vega A-VII")]
    #[case(9, "Vega A-IX")]
    #[case(18, "Vega A-XVIII")]
    fn planets_have_roman_numbers(#[case] number: usize, #[case] expected: &str) {
        assert_eq!(expected, name_of_planet("Vega A", number));
    }
}
