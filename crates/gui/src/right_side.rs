//! Several windows are at the right side of the screen, and there's only enough space for one of them.

use crate::closed_gates::ClosedGateWindow;
use crate::fleets::FleetWindow;
use crate::supply_and_demand::SupplyAndDemandWindow;
use bevy::app::{App, Plugin, Update};
use bevy::prelude::{IntoScheduleConfigs, Local, ResMut, in_state};
use common::states::ApplicationState;

pub struct RightSidePlugin;
impl Plugin for RightSidePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            show_only_one_window.run_if(in_state(ApplicationState::InGame)),
        );
    }
}

/// Whatever has just been opened replaces the one that was there before.
fn show_only_one_window(
    mut fleets: ResMut<FleetWindow>,
    mut supply_and_demand: ResMut<SupplyAndDemandWindow>,
    mut closed_gates: ResMut<ClosedGateWindow>,
    mut was_open: Local<[bool; 3]>,
) {
    let windows = [
        &mut fleets.is_open,
        &mut supply_and_demand.is_open,
        &mut closed_gates.is_open,
    ];
    let is_open = windows.each_ref().map(|x| **x);
    let newest = (0..is_open.len()).find(|x| is_open[*x] && !was_open[*x]);
    if let Some(newest) = newest {
        for (index, window) in windows.into_iter().enumerate() {
            *window = index == newest;
        }
    }
    *was_open = std::array::from_fn(|x| match newest {
        Some(newest) => x == newest,
        None => is_open[x],
    });
}
