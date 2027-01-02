use crate::selection::details::DetailsContext;
use crate::selection::entity_list::{draw_ordered_entity_list, sort_entities};
use crate::selection::role::name_of_job;
use crate::selection::widgets::{Value, shorten};
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Entity, Query};
use bevy_egui::egui::{CollapsingHeader, Ui};
use common::components::ship_behavior::ShipBehavior;
use common::types::ship_behaviors::{AssignedTradeBehavior, AutoRecycleBehavior};
use common::types::trade_assignment::{SuppliedBuilding, TradeJob};
use player_input::Selection;

pub const TITLE: &str = "Assigned Ships";

/// Knows which ships only work for a single building.
#[derive(SystemParam)]
pub struct ShipAssignments<'w, 's> {
    traders: Query<'w, 's, (Entity, &'static ShipBehavior<AssignedTradeBehavior>)>,
    recyclers: Query<'w, 's, (Entity, &'static ShipBehavior<AutoRecycleBehavior>)>,
}

impl ShipAssignments<'_, '_> {
    /// Everyone who works for this building, no matter where they are right now.
    pub fn of(&self, building: SuppliedBuilding) -> AssignedShips {
        let traders = TradeJob::ALL.map(|job| {
            let ships = self.traders.iter().filter(|(_, behavior)| {
                behavior.assignment.building() == building && behavior.assignment.job() == job
            });
            (
                name_of_job(job),
                ships.map(|(ship, _)| ship).collect::<Vec<_>>(),
            )
        });
        let recyclers = self.recyclers.iter().filter(|(_, behavior)| {
            (behavior.station).is_some_and(|x| SuppliedBuilding::Station(x) == building)
        });
        let recyclers = ("Recycler", recyclers.map(|(ship, _)| ship).collect());

        let jobs = traders.into_iter().chain([recyclers]);
        AssignedShips {
            jobs: jobs.filter(|(_, ships)| !ships.is_empty()).collect(),
        }
    }
}

pub struct AssignedShips {
    /// The name of each job, and who is doing it. Jobs without any ships aren't part of it.
    jobs: Vec<(&'static str, Vec<Entity>)>,
}

impl AssignedShips {
    fn amount(&self) -> usize {
        self.jobs.iter().map(|(_, ships)| ships.len()).sum()
    }

    pub fn describe(&self) -> Value {
        match self.amount() {
            0 => Value::weak("none"),
            amount => Value::normal(shorten(amount as u32)),
        }
    }

    /// A list for each job. A click on a ship selects it.
    pub fn draw(self, ui: &mut Ui, context: &DetailsContext, selection: &mut Selection) {
        if self.jobs.is_empty() {
            ui.label("Nobody is assigned to this building");
        }
        for (job, mut ships) in self.jobs {
            ui.label(format!("{job} ({})", ships.len()));
            sort_entities(context, &mut ships);
            ui.push_id(job, |ui| {
                draw_ordered_entity_list(ui, context, &ships, selection);
            });
        }
    }

    /// For windows with a single column. There are only a few of them most of the time, so they are visible right away.
    pub fn draw_expandable(self, ui: &mut Ui, context: &DetailsContext, selection: &mut Selection) {
        CollapsingHeader::new(format!("{TITLE} ({})", self.amount()))
            .id_salt("assigned_ships")
            .default_open(true)
            .show(ui, |ui| self.draw(ui, context, selection));
    }
}
