use bevy_egui::egui::Ui;
use common::session_data::ship_configs::ShipConfigurationComputedStats;

/// Describes what a ship is capable of.
pub fn draw_ship_stats(ui: &mut Ui, stats: &ShipConfigurationComputedStats) {
    let engine = &stats.engine;
    ui.label(format!("Inventory Size: {}", stats.cargo_space.everything));
    if stats.cargo_space.ore > 0 {
        ui.label(format!("Space for Ore: {}", stats.cargo_space.ore));
    }
    if stats.cargo_space.gas > 0 {
        ui.label(format!("Space for Gas: {}", stats.cargo_space.gas));
    }
    ui.label(format!("Maximum Hull: {}", stats.hull_points));
    if stats.shield > 0 {
        ui.label(format!("Maximum Shield: {}", stats.shield));
    }
    ui.label(format!("Weight: {}", stats.weight));
    ui.label(format!(
        "Engine: Fw{:.0}|Acc{:.1}|Rot{:.1}|RotAcc{:.1}",
        engine.max_speed,
        engine.acceleration,
        engine.max_angular_speed,
        engine.angular_acceleration,
    ));

    if let Some(ore_miner) = stats.asteroid_mining_amount {
        ui.label(format!("Ore Mining Strength: {ore_miner}"));
    }
    if let Some(gas_harvester) = stats.gas_harvesting_amount {
        ui.label(format!("Gas Harvesting Strength: {gas_harvester}"));
    }
    if let Some(build_power) = stats.build_power {
        ui.label(format!("Build Power: {build_power}"));
    }
    if stats.can_tug_wrecks {
        ui.label("Tractor Beam");
    }
}
