use game_data::{GeneratorUpgradeData, UpgradeCostFactor, UpgradeEffect, UpgradePlace};

/// Only the number, for example "+25 %" or "2 x". Empty if there's nothing to increase.
fn describe_bonus(effect: UpgradeEffect, bonus: u32) -> String {
    match effect {
        UpgradeEffect::OreInAsteroids
        | UpgradeEffect::ProductionSpeed
        | UpgradeEffect::Damage
        | UpgradeEffect::ShipSpeed => format!("+{bonus} %"),
        UpgradeEffect::DamageReduction => format!("-{bonus} %"),
        UpgradeEffect::TransmuteAsteroids => format!("{bonus} %"),
        UpgradeEffect::PlanetBuildPower
        | UpgradeEffect::GeneratorStorage
        | UpgradeEffect::DockingSlots => {
            format!("{} x", f64::from(100 + bonus) / 100.0)
        }
        UpgradeEffect::RemoveAsteroids | UpgradeEffect::StopOrbits => String::new(),
    }
}

/// What that many of them do together. Asteroids turn into the given ore, if it has already been chosen.
pub fn describe_effect(upgrade: &GeneratorUpgradeData, amount: u32, ore: Option<&str>) -> String {
    let bonus = describe_bonus(upgrade.effect, upgrade.bonus(amount));
    match upgrade.effect {
        UpgradeEffect::RemoveAsteroids => "No more asteroids".to_string(),
        UpgradeEffect::OreInAsteroids => format!("{bonus} ore"),
        UpgradeEffect::TransmuteAsteroids => match ore {
            Some(ore) => format!("{bonus} of others become {ore}"),
            None => format!("{bonus} of other ores change"),
        },
        UpgradeEffect::StopOrbits => "Nothing orbits anymore".to_string(),
        UpgradeEffect::PlanetBuildPower => format!("{bonus} build power"),
        UpgradeEffect::ProductionSpeed => format!("{bonus} production"),
        UpgradeEffect::GeneratorStorage => format!("{bonus} generator storage"),
        UpgradeEffect::DamageReduction => format!("{bonus} damage taken"),
        UpgradeEffect::Damage => format!("{bonus} damage dealt"),
        UpgradeEffect::ShipSpeed => format!("{bonus} speed"),
        UpgradeEffect::DockingSlots => format!("{bonus} docking slots"),
    }
}

/// What players get for adding the same one more than once. None if that isn't possible.
pub fn describe_stacking(upgrade: &GeneratorUpgradeData) -> Option<String> {
    let times = match upgrade.max_amount() {
        0 | 1 => return None,
        2 => "twice".to_string(),
        3 => "three times".to_string(),
        more => format!("{more} times"),
    };
    let bonuses = upgrade.bonuses.iter();
    let bonuses: Vec<_> = bonuses
        .map(|x| describe_bonus(upgrade.effect, *x))
        .collect();
    Some(format!("Up to {times}: {}", bonuses.join(", ")))
}

pub fn describe_place(place: UpgradePlace) -> &'static str {
    match place {
        UpgradePlace::AsteroidField => "Asteroids",
        UpgradePlace::StarSystem => "Star and Planets",
        UpgradePlace::Everywhere => "Everywhere",
    }
}

/// How an amount of goods is calculated, given in hundredths. None if it's always the same.
pub fn describe_costs(base: u32, increase: u32, factor: UpgradeCostFactor) -> Option<String> {
    if increase == 0 {
        return None;
    }
    let factor = match factor {
        UpgradeCostFactor::StationModules => "station module",
        UpgradeCostFactor::PlanetBuildings => "planetary building",
        UpgradeCostFactor::StationModulesAndPlanetBuildings => "module or building",
    };
    let [base, increase] = [base, increase].map(|x| f64::from(x) / 100.0);
    Some(format!("{base} + {increase} per {factor}"))
}

#[cfg(test)]
mod test {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case::fixed(400, 0, UpgradeCostFactor::StationModules, None)]
    #[case::planets(
        100,
        10,
        UpgradeCostFactor::PlanetBuildings,
        Some("1 + 0.1 per planetary building")
    )]
    #[case::stations(
        500,
        20,
        UpgradeCostFactor::StationModules,
        Some("5 + 0.2 per station module")
    )]
    #[case::both(
        200,
        50,
        UpgradeCostFactor::StationModulesAndPlanetBuildings,
        Some("2 + 0.5 per module or building")
    )]
    fn costs(
        #[case] base: u32,
        #[case] increase: u32,
        #[case] factor: UpgradeCostFactor,
        #[case] expected: Option<&str>,
    ) {
        assert_eq!(expected, describe_costs(base, increase, factor).as_deref());
    }
}
