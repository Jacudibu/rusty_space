use crate::icons::UiIcons;
use crate::selection::details::DetailsContext;
use crate::selection::generator;
use crate::selection::generator_upgrades::{
    describe_costs, describe_effect, describe_place, describe_stacking,
};
use crate::selection::widgets::weak_color;
use crate::station_window::{WARNING_COLOR, draw_close_button};
use bevy::prelude::{ButtonInput, KeyCode, Query, Res, ResMut, Resource, With};
use bevy_egui::egui::{
    self, Align, Align2, Button, ComboBox, Layout, RichText, ScrollArea, Sense, Ui, UiBuilder, vec2,
};
use bevy_egui::{EguiContexts, egui::Widget};
use common::commands::GeneratorUpgradeChange;
use common::components::{
    Generator, GeneratorUpgrades, InSector, InstalledUpgrade, Owner, UpgradeState,
};
use common::constants::{BevyResult, MAX_GENERATOR_UPGRADES};
use common::types::entity_wrappers::SectorEntity;
use common::upgrade_rules::UpgradeError;
use game_data::{GeneratorUpgradeId, ItemId, UpgradeEffect, UpgradePlace};
use hexx::Hex;
use player_commands::{PlayerCommand, PlayerCommandWriter, SentCommand};
use player_input::EntityIsSelected;

const MAX_SIZE: egui::Vec2 = vec2(720.0, 500.0);
const MAX_PART_OF_SCREEN: f32 = 0.9;
const LIST_WIDTH: f32 = 400.0;
const ROW_HEIGHT: f32 = 26.0;
const ICON_SIZE: f32 = 16.0;
const LARGE_ICON_SIZE: f32 = 36.0;

/// A list of everything that could be added to the selected generator, and whatever the player has just changed about it.
#[derive(Resource, Default)]
pub struct UpgradeWindow {
    opened: Option<OpenedList>,
    /// Until these have been executed, it should look as if that has already happened.
    sent: Vec<(SentCommand, Hex, GeneratorUpgradeChange)>,
    /// Whether the stations in this sector should really face the asteroids.
    asking: Option<Hex>,
}

#[derive(Copy, Clone)]
struct OpenedList {
    sector: Hex,
    selected: GeneratorUpgradeId,
    ore: Option<ItemId>,
}

impl UpgradeWindow {
    pub fn is_open(&self) -> bool {
        self.opened.is_some()
    }

    /// Starts with the first upgrade that can be added.
    pub fn toggle(
        &mut self,
        context: &DetailsContext,
        sector: SectorEntity,
        coordinate: Hex,
        installed: &GeneratorUpgrades,
    ) {
        if self.opened.take().is_some_and(|x| x.sector == coordinate) {
            return;
        }
        let groups = group_upgrades(context, sector);
        let mut upgrades = groups.iter().flat_map(|(_, x)| x);
        let rules = &context.upgrade_rules;
        let possible = upgrades.find(|x| rules.check(sector, installed, x).is_ok());
        let Some(selected) = possible.or_else(|| groups.first()?.1.first()) else {
            return;
        };
        self.opened = Some(OpenedList {
            sector: coordinate,
            selected: *selected,
            ore: None,
        });
    }

    pub fn add(
        &mut self,
        sector: Hex,
        upgrade: GeneratorUpgradeId,
        ore: Option<ItemId>,
        player_commands: &mut PlayerCommandWriter,
    ) {
        let change = GeneratorUpgradeChange::Add { upgrade, ore };
        self.send(sector, change, player_commands);
    }

    pub fn remove(
        &mut self,
        sector: Hex,
        upgrade: GeneratorUpgradeId,
        player_commands: &mut PlayerCommandWriter,
    ) {
        self.asking = None;
        let change = GeneratorUpgradeChange::Remove { upgrade };
        self.send(sector, change, player_commands);
    }

    fn send(
        &mut self,
        sector: Hex,
        change: GeneratorUpgradeChange,
        player_commands: &mut PlayerCommandWriter,
    ) {
        (self.sent).retain(|(x, _, _)| player_commands.is_pending(*x));
        let command = PlayerCommand::ChangeGeneratorUpgrades { sector, change };
        let command = player_commands.send(command);
        self.sent.push((command, sector, change));
    }

    pub fn ask_before_removing(&mut self, sector: Hex) {
        self.asking = Some(sector);
    }

    pub fn is_asking(&self, sector: Hex) -> bool {
        self.asking == Some(sector)
    }

    pub fn stop_asking(&mut self) {
        self.asking = None;
    }

    /// The way it's about to be.
    pub fn with_pending_changes(
        &self,
        sector: Hex,
        upgrades: &GeneratorUpgrades,
        player_commands: &PlayerCommandWriter,
    ) -> GeneratorUpgrades {
        let mut result = upgrades.clone();
        let sent = self.sent.iter();
        let pending = sent.filter(|(x, _, _)| player_commands.is_pending(*x));
        for (_, _, change) in pending.filter(|(_, x, _)| *x == sector) {
            match change {
                GeneratorUpgradeChange::Add { upgrade, ore } => result.add(*upgrade, *ore),
                GeneratorUpgradeChange::Remove { upgrade } => result.remove(upgrade),
            }
        }
        result
    }
}

/// Those which are made for this kind of sector come first, and those which don't do anything in here are at the end.
fn group_upgrades(
    context: &DetailsContext,
    sector: SectorEntity,
) -> Vec<(UpgradePlace, Vec<GeneratorUpgradeId>)> {
    let places = match context.sectors_with_asteroids.contains(sector.into()) {
        true => [
            UpgradePlace::AsteroidField,
            UpgradePlace::Everywhere,
            UpgradePlace::StarSystem,
        ],
        false => [
            UpgradePlace::StarSystem,
            UpgradePlace::Everywhere,
            UpgradePlace::AsteroidField,
        ],
    };
    let manifest = &context.upgrade_rules.upgrades;
    let group = |place| {
        let upgrades = manifest.iter().filter(|(_, x)| x.place == place);
        let mut upgrades: Vec<_> = upgrades.map(|(id, x)| (&x.name, *id)).collect();
        upgrades.sort();
        (place, upgrades.into_iter().map(|(_, id)| id).collect())
    };
    places.map(group).into()
}

/// There's no space for it inside the window of the generator itself, so this one is right next to it.
#[allow(clippy::type_complexity)]
pub fn draw_upgrade_window(
    mut egui: EguiContexts,
    keys: Res<ButtonInput<KeyCode>>,
    mut window: ResMut<UpgradeWindow>,
    context: DetailsContext,
    generators: Query<(&Generator, &InSector<Generator>, Option<&Owner>), With<EntityIsSelected>>,
    mut player_commands: PlayerCommandWriter,
) -> BevyResult {
    let Some(mut opened) = window.opened else {
        return Ok(());
    };
    window.opened = None;
    // It might have been lost to somebody else in the meantime
    let Ok((component, sector, owner)) = generators.single() else {
        return Ok(());
    };
    let sector = sector.sector();
    let coordinate = context.sectors.get(sector.into())?.coordinate;
    let is_ours = owner.is_some_and(|x| player_commands.owns(x));
    let installed = window.with_pending_changes(coordinate, &component.upgrades, &player_commands);
    let has_space = installed.amount() < MAX_GENERATOR_UPGRADES;
    if !is_ours || !has_space || opened.sector != coordinate || keys.just_pressed(KeyCode::Escape) {
        return Ok(());
    }

    let list = UpgradeList {
        context: &context,
        sector,
        installed: &installed,
    };
    let egui = egui.ctx_mut()?;
    let screen = egui.content_rect().size();
    let size = (screen * MAX_PART_OF_SCREEN).min(MAX_SIZE);
    // Right next to the generator, as long as there's enough space
    const MARGINS: f32 = 24.0;
    let left = (generator::WIDTH + MARGINS).min(screen.x - size.x - MARGINS);
    let decision = egui::Window::new("Add Upgrade")
        .anchor(Align2::LEFT_CENTER, vec2(left, 0.0))
        .fixed_size(size)
        .title_bar(false)
        .show(egui, |ui| list.draw(ui, &mut opened));
    match decision.and_then(|x| x.inner).flatten() {
        Some(Decision::Close) => return Ok(()),
        Some(Decision::Add { ore }) => {
            window.add(coordinate, opened.selected, ore, &mut player_commands);
            return Ok(());
        }
        None => {}
    }
    window.opened = Some(opened);
    Ok(())
}

enum Decision {
    Close,
    Add { ore: Option<ItemId> },
}

struct UpgradeList<'a, 'w, 's> {
    context: &'a DetailsContext<'w, 's>,
    sector: SectorEntity,
    installed: &'a GeneratorUpgrades,
}

impl UpgradeList<'_, '_, '_> {
    fn check(&self, id: &GeneratorUpgradeId) -> Result<(), UpgradeError> {
        (self.context.upgrade_rules).check(self.sector, self.installed, id)
    }

    fn draw(&self, ui: &mut Ui, opened: &mut OpenedList) -> Option<Decision> {
        let mut decision = None;
        ui.horizontal(|ui| {
            ui.heading("Add Upgrade");
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                if draw_close_button(ui) {
                    decision = Some(Decision::Close);
                }
            });
        });
        ui.separator();

        let area = ui.available_rect_before_wrap();
        let (left, right) = area.split_left_right_at_x(area.left() + LIST_WIDTH);
        let mut column = |rect, id: &str, layout| {
            let builder = UiBuilder::new().max_rect(rect).id_salt(id).layout(layout);
            ui.new_child(builder)
        };
        let mut list = column(left, "list", Layout::top_down(Align::Min));
        ScrollArea::vertical()
            .auto_shrink(false)
            .show(&mut list, |ui| self.draw_list(ui, opened));
        let right = right.with_min_x(right.left() + 16.0);
        let mut details = column(right, "details", Layout::top_down(Align::Min));
        let added = self.draw_details(&mut details, opened);
        ui.painter().vline(
            left.right() + 8.0,
            area.y_range(),
            ui.visuals().widgets.noninteractive.bg_stroke,
        );
        ui.allocate_rect(area, Sense::hover());
        decision.or(added)
    }

    fn draw_list(&self, ui: &mut Ui, opened: &mut OpenedList) {
        for (place, upgrades) in group_upgrades(self.context, self.sector) {
            ui.add_space(4.0);
            ui.strong(describe_place(place));
            for id in upgrades {
                if self.draw_row(ui, &id, opened.selected == id).clicked() {
                    opened.selected = id;
                }
            }
        }
    }

    /// Its name, what it does or why it can't be added, and what it needs.
    fn draw_row(&self, ui: &mut Ui, id: &GeneratorUpgradeId, is_selected: bool) -> egui::Response {
        const PADDING: f32 = 6.0;
        let data = &self.context.upgrade_rules.upgrades[*id];
        let icons: &UiIcons = &self.context.icons;
        let result = self.check(id);
        let note = match (&result, self.installed.get(id)) {
            (Err(error), _) => error.to_string(),
            (Ok(()), Some(installed)) => format!("Already {} x", installed.amount),
            (Ok(()), None) => describe_effect(data, 1, None),
        };

        let size = vec2(ui.available_width() - PADDING, ROW_HEIGHT);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        response.widget_info(|| {
            let kind = egui::WidgetType::SelectableLabel;
            egui::WidgetInfo::selected(kind, ui.is_enabled(), is_selected, &data.name)
        });
        let visuals = ui.style().interact_selectable(&response, is_selected);
        if is_selected || response.hovered() {
            (ui.painter()).rect_filled(rect, visuals.corner_radius, visuals.weak_bg_fill);
        }

        let opacity = if result.is_ok() { 1.0 } else { 0.5 };
        let color = visuals.text_color().gamma_multiply(opacity);
        let inner = rect.shrink2(vec2(PADDING, 0.0));
        let font = egui::TextStyle::Body.resolve(ui.style());
        let draw_icon = |mut icon: crate::icons::Icon, x: f32| {
            icon.color = icon.color.gamma_multiply(opacity);
            icon.draw(ui.painter(), egui::pos2(x, inner.center().y), ICON_SIZE);
        };
        draw_icon(icons.generator_upgrades[id], inner.left() + ICON_SIZE / 2.0);
        for (index, goods) in data.goods.iter().rev().enumerate() {
            let distance = ICON_SIZE / 2.0 + index as f32 * (ICON_SIZE + 4.0);
            draw_icon(icons.items[&goods.item_id], inner.right() - distance);
        }
        let name = inner.left_center() + vec2(ICON_SIZE + PADDING, 0.0);
        let painter = ui.painter();
        painter.text(name, Align2::LEFT_CENTER, &data.name, font.clone(), color);
        let note_position = inner.right_center() - vec2(2.0 * (ICON_SIZE + 4.0) + PADDING, 0.0);
        let weak = color.gamma_multiply(0.8);
        painter.text(note_position, Align2::RIGHT_CENTER, note, font, weak);
        response
    }

    fn draw_details(&self, ui: &mut Ui, opened: &mut OpenedList) -> Option<Decision> {
        let context = self.context;
        let id = opened.selected;
        let data = &context.upgrade_rules.upgrades[id];
        ui.horizontal(|ui| {
            let icon = egui::Image::from(context.icons.generator_upgrades[&id]);
            icon.fit_to_exact_size(egui::Vec2::splat(LARGE_ICON_SIZE))
                .ui(ui);
            ui.vertical(|ui| {
                ui.heading(&data.name);
                ui.label(describe_effect(data, 1, None));
            });
        });
        ui.add_space(6.0);
        ui.label(&data.description);

        let error = self.check(&id).err();
        let ore = match data.effect {
            UpgradeEffect::TransmuteAsteroids => self.draw_ores(ui, opened),
            _ => None,
        };
        if let Some(text) = describe_stacking(data) {
            ui.add_space(6.0);
            ui.colored_label(weak_color(ui), text);
        }
        if data.effect == UpgradeEffect::RemoveAsteroids {
            ui.add_space(6.0);
            let text = "If it stops, asteroids come back and destroy all stations they hit.";
            ui.colored_label(WARNING_COLOR, text);
        }

        ui.add_space(6.0);
        ui.separator();
        ui.strong("Goods per minute");
        let modules = context.energy_demand.modules_in(self.sector);
        let single = InstalledUpgrade {
            id,
            amount: 1,
            ore: None,
            state: UpgradeState::default(),
        };
        let rates = context.energy_demand.goods_per_minute(&single, modules);
        for (goods, (item, rate)) in data.goods.iter().zip(rates) {
            ui.horizontal(|ui| {
                ui.add(context.icons.items[&item]);
                ui.label(&context.game_data.items[item].name);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(rate.to_string());
                });
            });
            let costs = describe_costs(goods.base, goods.increase, data.costs_increase_with);
            if let Some(costs) = costs {
                ui.horizontal(|ui| {
                    ui.add_space(ICON_SIZE + ui.spacing().item_spacing.x);
                    ui.colored_label(weak_color(ui), costs);
                });
            }
        }

        let mut decision = None;
        ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
            let button = Button::new(RichText::new("Add Upgrade").strong());
            let button = button.min_size(vec2(ui.available_width(), 30.0));
            if ui.add_enabled(error.is_none(), button).clicked() {
                decision = Some(Decision::Add { ore });
            }
            if let Some(error) = error {
                ui.colored_label(WARNING_COLOR, error.to_string());
            }
        });
        decision
    }

    /// It's always the same one for the entire sector, so there's nothing to choose once there is one.
    fn draw_ores(&self, ui: &mut Ui, opened: &mut OpenedList) -> Option<ItemId> {
        let ores = self.context.upgrade_rules.ores_of(self.sector);
        let installed = self.installed.get(&opened.selected);
        let installed = installed.and_then(|x| x.ore);
        let chosen = opened.ore.filter(|x| ores.contains(x));
        let mut ore = installed.or(chosen).or(ores.first().copied())?;

        let items = &self.context.game_data.items;
        ui.add_space(6.0);
        ui.add_enabled_ui(installed.is_none(), |ui| {
            ui.horizontal(|ui| {
                ui.label("Turn into");
                ComboBox::from_id_salt("ore")
                    .selected_text(&items[ore].name)
                    .width(ui.available_width())
                    .show_ui(ui, |ui| {
                        for x in ores {
                            ui.selectable_value(&mut ore, *x, &items[*x].name);
                        }
                    });
            });
        });
        opened.ore = Some(ore);
        Some(ore)
    }
}
