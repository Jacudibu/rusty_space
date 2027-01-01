use crate::selection::details::{DetailsContext, SelectableComponentsItem};
use bevy_egui::egui::{Button, ComboBox, Context, Id, Ui};
use common::session_data::FleetId;
use common::types::persistent_entity_id::{PersistentShipId, PersistentStationId};
use common::types::ship_role::{DefaultShipRole, ShipRole};
use common::types::trade_assignment::{SuppliedBuilding, TradeAssignment, TradeJob};
use game_data::ItemManifest;
use player_commands::{PlayerCommand, PlayerCommandWriter, SentCommand};
use player_input::{BuildingJob, BuildingPicker};
use ship_ai::has_tasks_to_finish;

/// What the player has picked, but the ship doesn't know about yet.
#[derive(Copy, Clone, Default)]
struct PickedRole {
    /// The new role. Until the command has been executed, it should look as if this has already happened.
    sent: Option<(ShipRole, SentCommand)>,
    /// The new role, and when it was drawn. The player still has to decide what happens to the open tasks of the ship.
    undecided: Option<(ShipRole, u64)>,
    /// A job that still needs a building, and when it was drawn. The ship doesn't change its role before that.
    job: Option<(TradeJob, u64)>,
}

/// One of the entries inside the dropdown.
#[derive(Copy, Clone, PartialEq)]
enum RoleOption {
    Role(ShipRole),
    /// There's another dropdown for the building.
    Job(TradeJob),
}

impl From<ShipRole> for RoleOption {
    fn from(role: ShipRole) -> Self {
        match role {
            ShipRole::AssignedTrade(assignment) => Self::Job(assignment.job()),
            role => Self::Role(role),
        }
    }
}

/// What happens to the open tasks of a ship once it gets another role.
enum Decision {
    Finish,
    Drop,
    NeverMind,
}

fn id_of(ship: PersistentShipId) -> Id {
    Id::new(("picked role", ship))
}

/// Needs to be called if the role was changed somewhere else, so that the window of the ship already knows about it.
pub fn remember_role(
    context: &Context,
    ship: PersistentShipId,
    role: ShipRole,
    command: SentCommand,
) {
    let picked = PickedRole {
        sent: Some((role, command)),
        ..Default::default()
    };
    context.data_mut(|x| x.insert_temp(id_of(ship), picked));
}

/// Shows what a ship does on its own. Players may pick something else for their own ships.
pub fn draw_role(
    ui: &mut Ui,
    context: &DetailsContext,
    item: &SelectableComponentsItem,
    our_ship: Option<PersistentShipId>,
    player_commands: &mut PlayerCommandWriter,
    building_picker: &mut BuildingPicker,
) {
    let Some(ship) = our_ship else {
        let role = name_of_option(context, RoleOption::from(item.role.get()));
        ui.label(format!("Role: {role}"));
        if let ShipRole::AssignedTrade(assignment) = item.role.get() {
            let building = context.our_buildings.name_of(assignment.building());
            ui.label(format!("Building: {building}"));
        }
        if let ShipRole::Recycle { station: Some(id) } = item.role.get() {
            let station = SuppliedBuilding::Station(id);
            ui.label(format!(
                "Station: {}",
                context.our_buildings.name_of(station)
            ));
        }
        return;
    };

    let id = id_of(ship);
    let current_pass = ui.ctx().cumulative_pass_nr();
    let mut picked = ui
        .data(|x| x.get_temp::<PickedRole>(id))
        .unwrap_or_default();
    let pending = &context.pending_commands;
    picked.sent = picked
        .sent
        .filter(|(_, command)| pending.contains(*command));
    let current_role = picked
        .sent
        .map_or_else(|| item.role.get(), |(role, _)| role);

    // Both questions are gone as soon as the player looks at something else
    let mut role = picked
        .undecided
        .take()
        .filter(|(_, drawn_at)| drawn_at + 1 >= current_pass)
        .map_or(current_role, |(role, _)| role);
    let mut job = picked
        .job
        .take()
        .filter(|(_, drawn_at)| drawn_at + 1 >= current_pass)
        .map(|(job, _)| job);
    draw_dropdown(ui, context, item, &mut role, &mut job);
    match &mut role {
        ShipRole::Recycle { station } if job.is_none() => {
            draw_recycling_station(ui, context, item, station, building_picker);
        }
        _ => draw_building(ui, context, item, &mut role, &mut job, building_picker),
    }
    picked.job = job.map(|x| (x, current_pass));

    if role != current_role {
        let has_tasks = item.task_queue.is_some_and(has_tasks_to_finish);
        let decision = if has_tasks && !is_same_job(role, current_role) {
            draw_question(ui)
        } else {
            Some(Decision::Finish)
        };
        match decision {
            None => picked.undecided = Some((role, current_pass)),
            Some(Decision::NeverMind) => {}
            Some(decision) => {
                let command = player_commands.send(PlayerCommand::ChangeRole {
                    ship,
                    role,
                    cancel_tasks: matches!(decision, Decision::Drop),
                });
                picked.sent = Some((role, command));
            }
        }
    }
    ui.data_mut(|x| x.insert_temp(id, picked));
}

/// The ship keeps on doing the same thing, so there's no reason to drop anything.
fn is_same_job(a: ShipRole, b: ShipRole) -> bool {
    match (a, b) {
        (ShipRole::AssignedTrade(a), ShipRole::AssignedTrade(b)) => {
            a.job() == b.job() && a.building() == b.building()
        }
        (ShipRole::Recycle { .. }, ShipRole::Recycle { .. }) => true,
        _ => a == b,
    }
}

/// Lists everything that makes sense for this ship. If the new job works for the same building, it's just a new role.
fn draw_dropdown(
    ui: &mut Ui,
    context: &DetailsContext,
    item: &SelectableComponentsItem,
    role: &mut ShipRole,
    job: &mut Option<TradeJob>,
) {
    let previous = match *role {
        _ if let Some(job) = *job => RoleOption::Job(job),
        // There's another dropdown for the station
        ShipRole::Recycle { .. } => RoleOption::Role(ShipRole::Recycle { station: None }),
        role => RoleOption::from(role),
    };
    let mut selected = previous;
    ui.horizontal(|ui| {
        ui.label("Role:");
        ComboBox::from_id_salt("role")
            .selected_text(name_of_option(context, previous))
            .show_ui(ui, |ui| {
                let roles = context.available_roles.of(item.entity.into());
                let jobs = roles.contains(&ShipRole::Trade).then_some(TradeJob::ALL);
                // Ships need guns for both of these
                let can_fight = roles.contains(&ShipRole::Guard);
                let owner = item.owner.filter(|_| can_fight).map(|x| x.faction_id);
                let fleets = owner.into_iter().flat_map(|x| context.fleets.of(x));
                let fleets: Vec<_> = fleets.map(|(id, _)| ShipRole::Fleet(id)).collect();
                let mut options: Vec<_> = (roles.into_iter().chain(fleets))
                    .map(RoleOption::Role)
                    .chain(jobs.into_iter().flatten().map(RoleOption::Job))
                    .map(|x| (name_of_option(context, x), x))
                    .collect();
                options.sort_by(|(a, _), (b, _)| a.cmp(b));
                for (name, option) in options {
                    ui.selectable_value(&mut selected, option, name);
                }
            });
    });
    if selected == previous {
        return;
    }

    *job = None;
    match selected {
        RoleOption::Role(selected) => *role = selected,
        RoleOption::Job(selected) => match assign_to_same_building(*role, selected) {
            Some(assignment) => *role = ShipRole::AssignedTrade(assignment),
            None => *job = Some(selected),
        },
    }
}

fn assign_to_same_building(role: ShipRole, job: TradeJob) -> Option<TradeAssignment> {
    match role {
        ShipRole::AssignedTrade(assignment) => assignment.change_to(job, assignment.building()),
        _ => None,
    }
}

/// Some jobs are all about a single building, and the player gets to choose which one.
fn draw_building(
    ui: &mut Ui,
    context: &DetailsContext,
    item: &SelectableComponentsItem,
    role: &mut ShipRole,
    new_job: &mut Option<TradeJob>,
    picker: &mut BuildingPicker,
) {
    let assignment = match role {
        ShipRole::AssignedTrade(assignment) if new_job.is_none() => Some(*assignment),
        _ => None,
    };
    let Some(job) = new_job.or(assignment.map(|x| x.job())) else {
        if picker.is_active_for(item.entity) {
            picker.cancel();
        }
        return;
    };
    if picker.is_active_for(item.entity) && picker.job() != Some(job.into()) {
        // The player has changed their mind about the job, but they still need a building
        picker.start(item.entity, job);
    }

    let previous = assignment.map(|x| x.building());
    let mut selected = picker.take_picked(item.entity).or(previous);
    let name = previous.map_or("Choose one".to_string(), |x| {
        context.our_buildings.name_of(x)
    });
    ui.horizontal(|ui| {
        ui.label("Building:");
        ComboBox::from_id_salt("building")
            .selected_text(name)
            .show_ui(ui, |ui| {
                let buildings = context.our_buildings.for_job(job);
                if buildings.is_empty() {
                    ui.label("There aren't any");
                }
                for (name, building) in buildings {
                    ui.selectable_value(&mut selected, Some(building), name);
                }
            });
        let hint = match job {
            TradeJob::Supplier => "Click on a station or generator on the map",
            TradeJob::Seller | TradeJob::StationTrader => "Click on a station on the map",
        };
        draw_picker_button(ui, item, job.into(), hint, picker);
    });
    let mut assignment = match selected.filter(|_| selected != previous) {
        Some(building) => match assignment {
            Some(assignment) => assignment.change_to(job, building),
            None => job.assign_to(building),
        },
        None => assignment,
    };
    if let Some(at_any_price) = assignment.as_mut().and_then(|x| x.at_any_price()) {
        ui.checkbox(at_any_price, "Deliver without profit")
            .on_hover_text(
                "Trades with a profit always come first. If there aren't any, the ship either delivers whatever is needed anyway, or waits.",
            );
    }
    if let Some(assignment) = assignment {
        *role = ShipRole::AssignedTrade(assignment);
        *new_job = None;
    }
}

/// These lists get long, and players usually know where it is.
fn draw_picker_button(
    ui: &mut Ui,
    item: &SelectableComponentsItem,
    job: BuildingJob,
    hint: &str,
    picker: &mut BuildingPicker,
) {
    let is_picking = picker.is_active_for(item.entity);
    let button = Button::new("Pick station").selected(is_picking);
    if ui.add(button).on_hover_text(hint).clicked() {
        match is_picking {
            true => picker.cancel(),
            false => picker.start(item.entity, job),
        }
    }
}

/// Recyclers don't need a station, but there might be one that has to get all of the wrecks.
fn draw_recycling_station(
    ui: &mut Ui,
    context: &DetailsContext,
    item: &SelectableComponentsItem,
    station: &mut Option<PersistentStationId>,
    picker: &mut BuildingPicker,
) {
    const CLOSEST: &str = "Closest to the wreck";
    if picker.is_active_for(item.entity) && picker.job() != Some(BuildingJob::Recycle) {
        // The ship was supposed to do something else
        picker.cancel();
    }
    if let Some(SuppliedBuilding::Station(picked)) = picker.take_picked(item.entity) {
        *station = Some(picked);
    }
    let buildings = &context.our_buildings;
    let name = station.map_or(CLOSEST.to_string(), |x| {
        buildings.name_of(SuppliedBuilding::Station(x))
    });
    ui.horizontal(|ui| {
        ui.label("Station:");
        ComboBox::from_id_salt("recycling station")
            .selected_text(name)
            .show_ui(ui, |ui| {
                ui.selectable_value(station, None, CLOSEST);
                for (name, id) in buildings.with_recycling_modules() {
                    ui.selectable_value(station, Some(id), name);
                }
            });
        let hint = "Click on a station with a recycling module on the map";
        draw_picker_button(ui, item, BuildingJob::Recycle, hint, picker);
    });
}

fn name_of_option(context: &DetailsContext, option: RoleOption) -> String {
    let items = &context.game_data.items;
    match option {
        RoleOption::Role(ShipRole::Fleet(fleet)) => name_of_fleet(context, fleet),
        RoleOption::Role(role) => name_of_role(items, role),
        RoleOption::Job(job) => name_of_job(job).to_string(),
    }
}

/// It has been disbanded if it doesn't exist, but its ships don't know about that yet.
fn name_of_fleet(context: &DetailsContext, fleet: FleetId) -> String {
    match context.fleets.get(fleet) {
        Some(fleet) => format!("Fleet: {}", fleet.name),
        None => "Hold Position".to_string(),
    }
}

pub fn name_of_job(job: TradeJob) -> &'static str {
    match job {
        TradeJob::Supplier => "Supplier",
        TradeJob::Seller => "Seller",
        TradeJob::StationTrader => "Station Trader",
    }
}

fn draw_question(ui: &mut Ui) -> Option<Decision> {
    let mut decision = None;
    ui.label("There are still open tasks:");
    ui.horizontal(|ui| {
        for (text, option) in [
            ("Finish them first", Decision::Finish),
            ("Drop them", Decision::Drop),
            ("Never mind", Decision::NeverMind),
        ] {
            if ui.button(text).clicked() {
                decision = Some(option);
            }
        }
    });
    decision
}

pub fn name_of_default_role(items: &ItemManifest, role: DefaultShipRole) -> String {
    match role {
        DefaultShipRole::MineClosestOre => "Mine Closest Ore".to_string(),
        DefaultShipRole::HarvestClosestGas => "Harvest Closest Gas".to_string(),
        DefaultShipRole::Fixed(role) => name_of_role(items, role),
    }
}

fn name_of_role(items: &ItemManifest, role: ShipRole) -> String {
    match role {
        ShipRole::Trade => "Trade".to_string(),
        ShipRole::AssignedTrade(assignment) => name_of_job(assignment.job()).to_string(),
        ShipRole::MineAsteroids { ore } => format!("Mine {}", items[ore].name),
        ShipRole::HarvestGas { gas } => format!("Harvest {}", items[gas].name),
        ShipRole::Construct => "Construct".to_string(),
        ShipRole::Recycle { .. } => "Recycler".to_string(),
        // Templates can't have one, so this is never the full story
        ShipRole::Fleet(_) => "Fleet".to_string(),
        ShipRole::FleetReserve => "Fleet Reserve".to_string(),
        ShipRole::Guard => "Guard Sector".to_string(),
        ShipRole::HoldPosition => "Hold Position".to_string(),
    }
}
