//! The window in which players decide which modules a station consists of.

mod building_table;
mod draft;
mod module_table;
mod overview;

use crate::icon_editor::{IconEditor, IconKind, IconStyle, draw_station_icon};
use crate::icons::UiIcons;
pub use crate::station_window::building_table::format_duration;
use crate::station_window::draft::{Draft, PlanContext};
use bevy::app::{App, Plugin};
use bevy::color::Color;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{
    Commands, Entity, IntoScheduleConfigs, MessageReader, Name, OnEnter, OnExit, Query, Res,
    ResMut, Resource, State, in_state, not,
};
use bevy_egui::egui::{self, Align, Align2, Color32, Layout, RichText, Ui};
use bevy_egui::{EguiContexts, EguiPrimaryContextPass};
use common::components::celestials::Planet;
use common::components::production_facility::ProductionFacility;
use common::components::shipyard::Shipyard;
use common::components::{
    Climate, ConstructionSite, Faction, InSector, LocalPlayerFaction, OnPlanet, Owner,
    PlanetSurface, Station, StationExtensions, StationIcon, Workforce,
};
use common::constants::{BevyResult, NEUTRAL_COLOR};
use common::events::StationWasPlacedEvent;
use common::producers::{LocalConditions, LocalConditionsQuery};
use common::sector_upgrades::SectorUpgrades;
use common::states::ApplicationState;
use common::stock_planner::StockPlanner;
use common::types::entity_id_map::{FactionIdMap, SectorIdMap, StationIdMap};
use common::types::entity_wrappers::{CelestialEntity, SectorEntity};
use common::types::module_counts::ModuleCounts;
use common::types::module_plan::{ModuleChanges, ModulePlan};
use common::types::persistent_entity_id::PersistentStationId;
use game_data::{ConstructableModules, GameData, ItemId};
use player_commands::{ModuleRequirements, PlayerCommand, PlayerCommandWriter, SentCommand};
use player_input::{ConstructionMode, ConstructionSiteTarget, PlacedStation};

/// The one next to the name of a station. It's twice as large as it would be on the map.
const ICON_SIZE: f32 = 64.0;
/// Wide enough for the table.
const MAX_SIZE: egui::Vec2 = egui::vec2(790.0, 640.0);
/// There should be some space left around the window.
pub const MAX_PART_OF_SCREEN: f32 = 0.9;
pub const FOOTER_HEIGHT: f32 = 44.0;
pub const FOOTER_BUTTON_SIZE: egui::Vec2 = egui::vec2(90.0, 26.0);
/// Between the hint for new stations and the top of the screen.
const HINT_DISTANCE: f32 = 40.0;

pub const WARNING_COLOR: Color32 = Color32::ORANGE;

/// There's going to be more of it.
pub const INCREASE_COLOR: Color32 = Color32::from_rgb(0x7c, 0xc4, 0xff);
/// There's going to be less of it, or the station needs it.
pub const DECREASE_COLOR: Color32 = Color32::from_rgb(0xff, 0xb0, 0x4d);

/// Provides a window for our stations. It opens on its own as soon as there's a new one.
pub struct StationWindowPlugin;
impl Plugin for StationWindowPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<StationWindow>()
            .add_systems(OnExit(ApplicationState::InGame), reset)
            // There can only be one new station at a time
            .add_systems(OnEnter(ConstructionMode::On), close)
            .add_systems(OnEnter(ConstructionMode::EvilGate), close)
            .add_systems(
                EguiPrimaryContextPass,
                (
                    open_new_stations,
                    find_new_stations,
                    draw_placement_hint.run_if(not(in_state(ConstructionMode::Off))),
                    draw_station_window,
                    // Everything that has been closed or applied during this frame
                    send_changes,
                )
                    .chain()
                    .run_if(in_state(ApplicationState::InGame)),
            );
    }
}

/// Which station the player is working on right now, and what they want to change.
#[derive(Resource, Default)]
pub struct StationWindow {
    opened: Option<OpenedStation>,
    /// Everything that was sent, but hasn't been executed yet. Until then, it should look as if it has already happened.
    sent: Vec<SentChange>,
    /// Everything that can't be sent yet, because the station it's meant for doesn't exist until the next tick.
    waiting: Vec<(Target, StationChange)>,
}

struct OpenedStation {
    target: Target,
    changes: Changes,
    icon_editor: IconEditor,
    /// Empty stations are gone as soon as the player closes the window without adding anything to them.
    is_empty: bool,
}

#[derive(Clone, PartialEq)]
enum Target {
    /// The player has just chosen a position for it, so there's nothing else to know about it yet.
    New(PlacedStation),
    Station(PersistentStationId),
}

#[derive(Default)]
struct Changes {
    modules: Draft,
    /// None if it stays the same.
    icon: Option<StationIcon>,
    /// Whatever the player has typed so far, which might be nothing at all.
    name: Option<String>,
}

impl Changes {
    /// None if it stays the same.
    fn new_name(&self, current: &str) -> Option<&str> {
        let name = self.name.as_ref()?.trim();
        Some(name).filter(|x| !x.is_empty() && *x != current)
    }
}

struct SentChange {
    command: SentCommand,
    station: PersistentStationId,
    change: StationChange,
}

enum StationChange {
    Modules(ModuleChanges),
    Icon(StationIcon),
    Name(String),
    Remove,
}

impl StationChange {
    fn command(&self, station: PersistentStationId) -> PlayerCommand {
        match self {
            Self::Modules(changes) => PlayerCommand::ChangeModules {
                station,
                changes: changes.clone(),
            },
            Self::Icon(icon) => PlayerCommand::ChangeStationIcon {
                station,
                icon: icon.clone(),
            },
            Self::Name(name) => PlayerCommand::RenameStation {
                station,
                name: name.clone(),
            },
            Self::Remove => PlayerCommand::RemoveEmptyStation { station },
        }
    }
}

impl StationWindow {
    pub fn toggle(&mut self, station: PersistentStationId) {
        let is_open = self.is_open(station);
        self.close();
        if !is_open {
            self.open(Target::Station(station));
        }
    }

    pub fn is_open(&self, station: PersistentStationId) -> bool {
        let opened = self.opened.as_ref();
        opened.is_some_and(|x| x.target == Target::Station(station))
    }

    /// It's on top of everything else, so this is the first thing that should be closed.
    pub fn is_icon_editor_open(&self) -> bool {
        self.opened.as_ref().is_some_and(|x| x.icon_editor.is_open)
    }

    fn open(&mut self, target: Target) {
        self.close();
        self.opened = Some(OpenedStation {
            is_empty: matches!(target, Target::New(_)),
            target,
            changes: Changes::default(),
            icon_editor: IconEditor::default(),
        });
    }

    /// Whatever hasn't been applied yet is lost.
    fn close(&mut self) {
        if let Some(opened) = self.opened.take()
            && opened.is_empty
        {
            self.waiting.push((opened.target, StationChange::Remove));
        }
    }
}

/// Other universes have other stations.
fn reset(mut commands: Commands) {
    commands.insert_resource(StationWindow::default());
}

fn close(mut window: ResMut<StationWindow>) {
    window.close();
}

fn open_new_stations(
    mut window: ResMut<StationWindow>,
    mut placed_stations: MessageReader<PlacedStation>,
) {
    for station in placed_stations.read() {
        window.open(Target::New(station.clone()));
    }
}

/// Stations don't have any id until they've been placed.
fn find_new_stations(
    mut window: ResMut<StationWindow>,
    mut placed_events: MessageReader<StationWasPlacedEvent>,
    player_commands: PlayerCommandWriter,
) {
    let placed: Vec<_> = placed_events
        .read()
        .filter(|x| x.faction == player_commands.faction())
        .collect();
    // Something might have gone wrong, for example if somebody else was faster
    let update = |target: &mut Target| {
        let Target::New(new) = target else {
            return true;
        };
        if let Some(event) = placed.iter().find(|x| x.position == new.position) {
            *target = Target::Station(event.station);
            return true;
        }
        player_commands.is_pending(new.command)
    };

    let window = &mut *window;
    window.waiting.retain_mut(|(target, _)| update(target));
    window.opened.take_if(|opened| !update(&mut opened.target));
}

fn send_changes(mut window: ResMut<StationWindow>, mut player_commands: PlayerCommandWriter) {
    let window = &mut *window;
    window
        .sent
        .retain(|x| player_commands.is_pending(x.command));
    for (target, change) in std::mem::take(&mut window.waiting) {
        match target {
            Target::New(_) => window.waiting.push((target, change)),
            Target::Station(station) => window.sent.push(SentChange {
                command: player_commands.send(change.command(station)),
                station,
                change,
            }),
        }
    }
}

/// Everything there is to know about modules, no matter which station they belong to.
#[derive(SystemParam)]
struct WindowContext<'w, 's> {
    game_data: GameData<'w>,
    modules: ConstructableModules<'w>,
    stock_planner: StockPlanner<'w>,
    requirements: ModuleRequirements<'w, 's>,
    upgrades: SectorUpgrades<'w, 's>,
    icons: Res<'w, UiIcons>,
    faction: Res<'w, LocalPlayerFaction>,
    faction_ids: Res<'w, FactionIdMap>,
    factions: Query<'w, 's, &'static Faction>,
}

impl WindowContext<'_, '_> {
    /// What the icon of a station with these modules is based on. Players only ever change their own stations.
    fn icon_style(&self, plan: &ModulePlan, surface: Option<PlanetSurface>) -> IconStyle<'_> {
        let faction = self.faction_ids.get_entity(&self.faction.faction_id);
        let faction = faction.and_then(|x| self.factions.get(x.into()).ok());
        let color = faction.map_or(NEUTRAL_COLOR, |x| x.faction_color);
        IconStyle {
            icons: &self.icons,
            background: match surface {
                Some(surface) => self.icons.planet.with_color(color_of(surface)),
                None => self.icons.station.with_color(color),
            },
            kind: IconKind::Station {
                is_planet: surface.is_some(),
                automatic_image: self.stock_planner.choose_icon(plan.amounts().into_keys()),
            },
        }
    }
}

/// The most common color of a planet with this surface.
fn color_of(surface: PlanetSurface) -> Color {
    match surface.climate() {
        Climate::Molten => Color::srgb_u8(0x8a, 0x3e, 0x30),
        Climate::Hot => Color::srgb_u8(0xc9, 0x8f, 0x58),
        Climate::Temperate => Color::srgb_u8(0x36, 0x81, 0xb4),
        Climate::Cold => Color::srgb_u8(0x8f, 0xb8, 0xd4),
    }
}

/// All stations that belong to the player.
#[derive(SystemParam)]
struct Stations<'w, 's> {
    #[allow(clippy::type_complexity)]
    stations: Query<
        'w,
        's,
        (
            &'static Name,
            &'static Station,
            &'static Owner,
            &'static InSector<Station>,
            &'static StationIcon,
            &'static StationExtensions,
            Option<&'static ProductionFacility>,
            Option<&'static Shipyard>,
            &'static Workforce,
            LocalConditionsQuery,
            Option<&'static OnPlanet>,
        ),
    >,
    planets: Query<'w, 's, (&'static Planet, &'static PlanetSurface)>,
    construction_sites: Query<'w, 's, &'static ConstructionSite>,
    station_ids: Res<'w, StationIdMap>,
    sector_ids: Res<'w, SectorIdMap>,
    faction: Res<'w, LocalPlayerFaction>,
}

/// What a station looks like without the changes the player is still thinking about.
struct CurrentState<'a> {
    name: String,
    icon: StationIcon,
    plan: ModulePlan,
    /// How much of the repairs is done, from 0 to 1. None if there's nothing to repair.
    repairs: Option<f32>,
    sector: SectorEntity,
    /// None if it doesn't exist yet.
    workforce: Option<&'a Workforce>,
    /// Nobody knows as long as it doesn't exist yet.
    conditions: LocalConditions,
    /// None if it's in space.
    planet: Option<CurrentPlanet<'a>>,
}

/// The one a colony belongs to.
struct CurrentPlanet<'a> {
    entity: CelestialEntity,
    ores: &'a [ItemId],
    surface: PlanetSurface,
}

impl CurrentState<'_> {
    fn surface(&self) -> Option<PlanetSurface> {
        self.planet.as_ref().map(|x| x.surface)
    }
}

impl Stations<'_, '_> {
    /// None if it isn't there anymore. Somebody else might also have claimed the sector.
    fn get(&self, target: &Target, sent: &[SentChange]) -> Option<CurrentState<'_>> {
        let id = match target {
            Target::New(new) => {
                return Some(CurrentState {
                    name: new.name.clone(),
                    icon: StationIcon::default(),
                    plan: ModulePlan::default(),
                    repairs: None,
                    sector: *self.sector_ids.get_entity(&new.position.sector)?,
                    workforce: None,
                    conditions: LocalConditions::default(),
                    planet: None,
                });
            }
            Target::Station(id) => id,
        };

        let entity = Entity::from(*self.station_ids.get_entity(id)?);
        let (
            name,
            station,
            owner,
            sector,
            icon,
            extensions,
            production,
            shipyard,
            workforce,
            conditions,
            on_planet,
        ) = self.stations.get(entity).ok()?;
        if !self.faction.owns(owner) {
            return None;
        }
        let construction_site = station.construction_site;
        let construction_site =
            construction_site.and_then(|x| self.construction_sites.get(x.into()).ok());
        let mut result = CurrentState {
            name: name.to_string(),
            icon: icon.clone(),
            plan: ModulePlan::new(
                ModuleCounts::new(extensions, production, shipyard),
                construction_site,
            ),
            repairs: construction_site
                .and_then(|x| x.repairs.as_ref())
                .map(|x| x.progress / x.required_build_power as f32),
            sector: sector.sector(),
            workforce: Some(workforce),
            conditions: conditions.get(),
            planet: on_planet.and_then(|x| {
                let entity = x.planet();
                let (planet, surface) = self.planets.get(entity.into()).ok()?;
                Some(CurrentPlanet {
                    entity,
                    ores: &planet.ores,
                    surface: *surface,
                })
            }),
        };
        for sent in sent.iter().filter(|x| x.station == *id) {
            match &sent.change {
                StationChange::Modules(changes) => draft::apply(&mut result.plan, changes),
                StationChange::Icon(icon) => result.icon = icon.clone(),
                StationChange::Name(name) => result.name = name.clone(),
                StationChange::Remove => return None,
            }
        }
        Some(result)
    }
}

/// Whoever chooses a position needs to see the map, so there's nothing but a hint.
fn draw_placement_hint(
    mut egui: EguiContexts,
    target: Option<Res<ConstructionSiteTarget>>,
    mode: Res<State<ConstructionMode>>,
) -> BevyResult {
    let title = match mode.get() {
        ConstructionMode::EvilGate => "New Evil Gate",
        _ => "New Station",
    };
    egui::Window::new(title)
        .anchor(Align2::CENTER_TOP, egui::vec2(0.0, HINT_DISTANCE))
        .title_bar(false)
        .resizable(false)
        .show(egui.ctx_mut()?, |ui| {
            ui.vertical_centered(|ui| {
                ui.heading(title);
                ui.label("Click on the map to place it, press V to cancel.");
                // It's always there, otherwise the window would change its size all the time
                let target = target.as_ref().filter(|x| x.sector_pos.is_some());
                let sunlight = target.and_then(|x| x.sunlight);
                ui.label(sunlight.map_or_else(String::new, |x| format!("Sunlight: {x}")));
                let problem = target.and_then(|x| x.problem());
                ui.colored_label(
                    WARNING_COLOR,
                    problem.map(|x| x.to_string()).unwrap_or_default(),
                );
            });
        });
    Ok(())
}

fn draw_station_window(
    mut egui: EguiContexts,
    mut window: ResMut<StationWindow>,
    context: WindowContext,
    stations: Stations,
) -> BevyResult {
    let window = &mut *window;
    let Some(opened) = &mut window.opened else {
        return Ok(());
    };
    let Some(current) = stations.get(&opened.target, &window.sent) else {
        window.opened = None;
        return Ok(());
    };
    opened.is_empty = current.plan.amounts().is_empty();
    let plan_context = PlanContext {
        context: &context,
        base: &current.plan,
        repairs: current.repairs,
        is_new: opened.is_empty,
        sector: current.sector,
        planet: current.planet.as_ref().map(|x| x.entity),
        conditions: current.conditions,
        workforce: current.workforce,
    };

    let egui = egui.ctx_mut()?;
    // It never changes its size, otherwise the buttons would move away while somebody clicks on them
    let screen = egui.content_rect().size();
    let size = (screen * MAX_PART_OF_SCREEN).min(MAX_SIZE);
    let decision = egui::Window::new("Station")
        .anchor(Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .fixed_size(size)
        .title_bar(false)
        .show(egui, |ui| {
            let is_closed = draw_header(ui, &plan_context, &current, opened);
            ui.separator();
            let height = ui.available_height() - FOOTER_HEIGHT;
            egui::ScrollArea::vertical()
                .max_height(height)
                .min_scrolled_height(height)
                .auto_shrink(false)
                .show(ui, |ui| {
                    let draft = &mut opened.changes.modules;
                    if current.planet.is_some() {
                        building_table::draw_buildings(ui, &plan_context, draft);
                    } else {
                        module_table::draw_modules(ui, &plan_context, draft);
                    }
                    ui.separator();
                    overview::draw_overview(ui, &plan_context, draft);
                });
            ui.separator();
            let decision = draw_footer(ui, &plan_context, &current, opened);
            decision.or(is_closed.then_some(Decision::Close))
        });
    draw_icon_editor(egui, &plan_context, &current, opened);

    match decision.and_then(|x| x.inner).flatten() {
        Some(Decision::Apply) => {
            let changes = std::mem::take(&mut opened.changes);
            let modules = changes.modules.changes(&plan_context);
            let is_unchanged = changes.modules.amount_of_changes(&plan_context) == 0;
            let name = changes.new_name(&current.name).map(|x| x.to_string());
            let changes = [
                name.map(StationChange::Name),
                changes.icon.map(StationChange::Icon),
                (!is_unchanged).then_some(StationChange::Modules(modules)),
            ];
            let changes = changes.into_iter().flatten();
            let target = &opened.target;
            window
                .waiting
                .extend(changes.map(|change| (target.clone(), change)));
            if opened.is_empty {
                // There's something in there now, so it isn't removed
                window.opened = None;
            }
        }
        Some(Decision::Discard) if !opened.is_empty => opened.changes = Changes::default(),
        Some(Decision::Discard | Decision::Close) => window.close(),
        None => {}
    }
    Ok(())
}

/// What the player wants to do with their changes.
enum Decision {
    Apply,
    Discard,
    Close,
}

/// Returns whether the player wants to close the window.
fn draw_header(
    ui: &mut Ui,
    context: &PlanContext,
    current: &CurrentState,
    opened: &mut OpenedStation,
) -> bool {
    let plan = opened.changes.modules.plan(context);
    let icon = opened.changes.icon.as_ref().unwrap_or(&current.icon);
    ui.horizontal(|ui| {
        draw_station_icon(
            ui,
            context.context.icon_style(&plan, current.surface()),
            icon,
            ICON_SIZE,
        );
        ui.vertical(|ui| {
            // Both rows and the space in between are as high as the icon
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if context.is_new {
                    let name = &mut opened.changes.name;
                    let name = name.get_or_insert_with(|| current.name.clone());
                    ui.heading("New Station");
                    ui.add(egui::TextEdit::singleline(name).hint_text(&current.name));
                } else {
                    draw_name(ui, &current.name, &mut opened.changes.name);
                    ui.weak(describe_amounts(context, &plan));
                }
            });
            ui.horizontal(|ui| {
                if ui.button("Change Icon").clicked() {
                    opened.icon_editor.is_open = true;
                }
                if let Some(planet) = &current.planet {
                    ui.weak(planet.surface.to_string());
                }
                if let Some(sunlight) = context.conditions.sunlight {
                    ui.weak(format!("{sunlight} sunlight"))
                        .on_hover_text("That's how fast solar panels are over here");
                }
                if current.planet.is_some() {
                    building_table::draw_energy_balance(ui, context, &plan);
                }
                for ore in current.planet.iter().flat_map(|x| x.ores) {
                    if let Some(icon) = context.context.icons.items.get(ore) {
                        let name = &context.context.game_data.items[ore].name;
                        ui.add(*icon).on_hover_text(name);
                    }
                }
            });
        });
        ui.with_layout(Layout::right_to_left(Align::Min), draw_close_button)
            .inner
    })
    .inner
}

/// Looks like any other heading until somebody clicks on it.
fn draw_name(ui: &mut Ui, current: &str, changed: &mut Option<String>) {
    let mut name = changed.clone().unwrap_or_else(|| current.to_string());
    let text = egui::TextEdit::singleline(&mut name)
        .hint_text(current)
        .font(egui::TextStyle::Heading)
        .text_color(ui.visuals().text_color())
        .frame(egui::Frame::NONE)
        .clip_text(false)
        .desired_width(0.0);
    let response = ui.add(text).on_hover_text("Click to rename");
    if response.changed() {
        *changed = Some(name);
    }
    if response.lost_focus() {
        // An empty one wouldn't be possible anyway
        changed.take_if(|x| x.trim().is_empty() || x.trim() == current);
    }
}

/// The one in the upper right corner.
pub fn draw_close_button(ui: &mut Ui) -> bool {
    let text = RichText::new("❌").size(14.0);
    let button = egui::Button::new(text).min_size(egui::Vec2::splat(24.0));
    ui.add(button).on_hover_text("Close").clicked()
}

fn draw_footer(
    ui: &mut Ui,
    context: &PlanContext,
    current: &CurrentState,
    opened: &OpenedStation,
) -> Option<Decision> {
    let changes = &opened.changes;
    let amount_of_modules = changes.modules.amount_of_changes(context);
    let is_renamed = changes.new_name(&current.name).is_some();
    let amount = amount_of_modules + usize::from(changes.icon.is_some()) + usize::from(is_renamed);
    let text = match amount {
        _ if context.is_new => "Apply".to_string(),
        0 => "Apply".to_string(),
        1 => "Apply 1 change".to_string(),
        _ => format!("Apply {amount} changes"),
    };
    let can_be_applied = if context.is_new {
        !changes.modules.plan(context).amounts().is_empty()
    } else {
        amount > 0
    };
    ui.horizontal(|ui| {
        let mut decision = None;
        let button = |text: RichText| egui::Button::new(text).min_size(FOOTER_BUTTON_SIZE);
        let apply = ui.add_enabled(can_be_applied, button(RichText::new(text).strong()));
        if apply.clicked() {
            decision = Some(Decision::Apply);
        }
        let can_be_discarded = context.is_new || amount > 0;
        let discard = ui.add_enabled(can_be_discarded, button("Discard".into()));
        if discard.clicked() {
            decision = Some(Decision::Discard);
        }
        if context.is_new {
            ui.weak(if can_be_applied {
                "Discard removes the station from the map again."
            } else {
                "Add at least one module. Discard removes the station from the map again."
            });
        }
        decision
    })
    .inner
}

/// It's on top of the actual window, so nobody has to search for a way back.
fn draw_icon_editor(
    egui: &egui::Context,
    context: &PlanContext,
    current: &CurrentState,
    opened: &mut OpenedStation,
) {
    if !opened.icon_editor.is_open {
        return;
    }
    let icon = opened.changes.icon.take();
    let mut icon = icon.unwrap_or_else(|| current.icon.clone());
    let style = context
        .context
        .icon_style(&opened.changes.modules.plan(context), current.surface());
    let items = &context.context.game_data.items;
    let ship_modules = &context.context.game_data.ship_modules;
    let popup = egui::Modal::new(egui::Id::new("Station Icon")).show(egui, |ui| {
        let editor = &mut opened.icon_editor;
        editor.draw(ui, style, items, ship_modules, &mut icon)
    });
    if popup.inner || popup.should_close() {
        opened.icon_editor = IconEditor::default();
    }
    opened.changes.icon = Some(icon).filter(|x| *x != current.icon);
}

fn describe_amounts(context: &PlanContext, plan: &ModulePlan) -> String {
    let name = if context.planet.is_some() {
        "buildings"
    } else {
        "modules"
    };
    let now = context.base.amount_built();
    match plan.build_order().len() {
        0 => format!("{now} {name}"),
        queued => format!("{now} {name} now, {queued} {name} queued"),
    }
}

/// The color of something that's going to change. None if it isn't.
fn change_color(before: f32, after: f32) -> Option<Color32> {
    if after > before {
        Some(INCREASE_COLOR)
    } else if after < before {
        Some(DECREASE_COLOR)
    } else {
        None
    }
}

/// Large ones are hard to read without any separators, and nobody cares about more than one decimal.
pub fn format_number(number: f32) -> String {
    let tenths = (number * 10.0).round() as u64;
    let digits = (tenths / 10).to_string();
    let mut result = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            result.push(',');
        }
        result.push(digit);
    }
    match tenths % 10 {
        0 => result,
        decimal => format!("{result}.{decimal}"),
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case(0.0, "0")]
    #[case(7.5, "7.5")]
    #[case(59.99, "60")]
    #[case(999.0, "999")]
    #[case(50_000.0, "50,000")]
    #[case(1_234_567.0, "1,234,567")]
    fn numbers_are_easy_to_read(#[case] number: f32, #[case] expected: &str) {
        assert_eq!(expected, format_number(number));
    }
}
