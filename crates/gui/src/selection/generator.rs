use crate::selection::details::{DetailsContext, SelectableComponentsItem};
use crate::selection::generator_upgrades::describe_effect;
use crate::selection::supply_box::draw_supply_box;
use crate::selection::upgrade_window::UpgradeWindow;
use crate::selection::widgets::{Supply, draw_empty_slot, draw_supply, draw_title};
use crate::station_window::WARNING_COLOR;
use bevy_egui::egui::{
    Align, Button, Color32, Frame, Label, Layout, Margin, RichText, Stroke, Ui, Vec2,
};
use common::components::{Generator, InstalledUpgrade, UpgradeState};
use common::constants::{
    DEFENSE_MODULES_PER_NORMAL_MODULE, ENERGY_CELLS_PER_MODULE_AND_MINUTE,
    ENERGY_CELLS_PER_SECTOR_AND_MINUTE, MAX_GENERATOR_UPGRADES,
};
use common::energy_demand::ConnectedModules;
use common::types::entity_wrappers::SectorEntity;
use economy::Inventory;
use game_data::{ENERGY_CELL_ITEM_ID, ItemId, UpgradeEffect};
use hexx::Hex;
use player_commands::{PlayerCommand, PlayerCommandWriter};
use std::collections::BTreeMap;

/// Without the margin of the window around it.
pub const WIDTH: f32 = 320.0;
const RUNNING_COLOR: Color32 = Color32::from_rgb(0x6f, 0xcf, 0x6f);

fn describe_demand(modules: ConnectedModules) -> String {
    let ConnectedModules {
        normal, defense, ..
    } = modules;
    let mut text = format!(
        "{ENERGY_CELLS_PER_SECTOR_AND_MINUTE} for the sector, and {ENERGY_CELLS_PER_MODULE_AND_MINUTE} for each of the {normal} modules inside"
    );
    if defense > 0 {
        text += &format!(
            ".\n{defense} defense modules only need as much as {} others",
            f64::from(defense) / f64::from(DEFENSE_MODULES_PER_NORMAL_MODULE)
        );
    }
    text
}

/// Tells how long the sector is going to last, and lets the player decide whether anyone should do something about it.
pub fn draw_generator(
    ui: &mut Ui,
    context: &DetailsContext,
    item: &SelectableComponentsItem,
    generator: &Generator,
    window: &mut UpgradeWindow,
    player_commands: &mut PlayerCommandWriter,
) {
    let Some((sector, coordinate)) = item.position.and_then(|x| {
        let sector = context.sectors.get(x.sector.into()).ok()?;
        Some((x.sector, sector.coordinate))
    }) else {
        return;
    };
    ui.set_width(WIDTH);
    let demand = &context.energy_demand;
    let modules = demand.modules_in(sector);
    let cells_per_minute = demand.cells_per_minute(sector);
    let upgrades = window.with_pending_changes(coordinate, &generator.upgrades, player_commands);
    // Goods for several upgrades are shared
    let mut per_minute = demand.goods_of_all(&upgrades, modules);
    per_minute.insert(ENERGY_CELL_ITEM_ID, cells_per_minute);
    let supplies = Supplies {
        context,
        inventory: item.inventory,
        per_minute,
        minutes_of_storage: demand.minutes_of_storage(&upgrades),
    };

    let has_asteroids = (context.sectors_with_asteroids).contains(sector.into());
    if item.owner.is_some() {
        let time = match supplies.stored(ENERGY_CELL_ITEM_ID) / cells_per_minute {
            0 => "less than a minute".to_string(),
            1 => "another minute".to_string(),
            minutes => format!("another {minutes} minutes"),
        };
        ui.label(format!("The sector lasts for {time}"));
    } else {
        ui.colored_label(WARNING_COLOR, "Dormant, so the sector is neutral");
        ui.label(if has_asteroids {
            "Whoever delivers energy cells claims it."
        } else {
            "Whoever delivers energy cells claims it, including all the stations."
        });
    }

    let is_deflected = upgrades.installed.iter().any(|x| {
        let upgrade = context.upgrade_rules.upgrades.get(&x.id);
        x.is_running() && upgrade.is_some_and(|x| x.effect == UpgradeEffect::RemoveAsteroids)
    });
    if has_asteroids && !is_deflected {
        ui.label("The asteroids in this sector would destroy any station.");
    }

    let description = describe_demand(modules);
    supplies.draw(ui, ENERGY_CELL_ITEM_ID, cells_per_minute, Some(description));

    // Nobody helps their competition
    if item.owner.is_none_or(|x| player_commands.owns(x)) {
        draw_supply_box(
            ui,
            item.entity,
            &generator.suppliers,
            player_commands,
            |is_enabled| PlayerCommand::SupplyGenerator {
                sector: coordinate,
                is_enabled,
            },
        );
    }

    let is_ours = item.owner.is_some_and(|x| player_commands.owns(x));
    let amount = upgrades.amount();
    if !is_ours && amount == 0 {
        return;
    }
    ui.separator();
    draw_title(ui, "Upgrades", |ui| {
        ui.label(format!("{amount} / {MAX_GENERATOR_UPGRADES}"));
    });
    for upgrade in &upgrades.installed {
        draw_upgrade(
            ui,
            &supplies,
            (sector, coordinate),
            upgrade,
            (is_ours, amount),
            window,
            player_commands,
        );
    }
    if is_ours && amount < MAX_GENERATOR_UPGRADES && draw_empty_slot(ui, "+ Add Upgrade").clicked()
    {
        window.toggle(context, sector, coordinate, &upgrades);
    }
}

/// Everything that's inside the generator, and how fast it's going to be gone.
struct Supplies<'a, 'w, 's> {
    context: &'a DetailsContext<'w, 's>,
    inventory: Option<&'a Inventory>,
    per_minute: BTreeMap<ItemId, u32>,
    minutes_of_storage: u32,
}

impl Supplies<'_, '_, '_> {
    fn stored(&self, item: ItemId) -> u32 {
        let amount = self.inventory.and_then(|x| x.get(&item));
        amount.map_or(0, |x| x.current)
    }

    fn draw(&self, ui: &mut Ui, item: ItemId, rate: u32, description: Option<String>) {
        let per_minute = self.per_minute.get(&item).copied().unwrap_or(rate).max(1);
        let stored = self.stored(item);
        let storage = per_minute * self.minutes_of_storage;
        let time = match stored / per_minute {
            0 if stored == 0 => "empty".to_string(),
            0 => "< 1 min".to_string(),
            minutes => format!("{minutes} min"),
        };
        let response = draw_supply(
            ui,
            Supply {
                icon: self.context.icons.items[&item],
                name: &self.context.game_data.items[item].name,
                rate,
                time: &time,
                is_empty: stored == 0,
                progress: stored as f32 / storage.max(1) as f32,
            },
        );

        response.on_hover_ui(|ui| {
            let incoming = self.inventory.and_then(|x| x.get(&item));
            let incoming = incoming.map_or(0, |x| x.planned_incoming);
            let mut text = format!("{stored} / {storage} stored");
            if incoming > 0 {
                text += &format!(", {incoming} more on their way");
            }
            ui.label(text);
            if let Some(description) = description {
                ui.label(description);
            }
        });
    }
}

fn draw_upgrade(
    ui: &mut Ui,
    supplies: &Supplies,
    (sector, coordinate): (SectorEntity, Hex),
    upgrade: &InstalledUpgrade,
    (is_ours, total_amount): (bool, u32),
    window: &mut UpgradeWindow,
    player_commands: &mut PlayerCommandWriter,
) {
    let context = supplies.context;
    let Some(data) = context.upgrade_rules.upgrades.get(&upgrade.id) else {
        return;
    };
    let edge = match upgrade.is_running() {
        true => ui.visuals().widgets.noninteractive.bg_stroke,
        false => Stroke::new(1.0, WARNING_COLOR),
    };
    let frame = Frame::new()
        .fill(ui.visuals().faint_bg_color)
        .stroke(edge)
        .corner_radius(4.0)
        .inner_margin(Margin::same(7));
    let stations = context.stations_in_sectors.get(sector.into());
    let stations = stations.map_or(0, |x| x.iter().count());
    let is_deflector = data.effect == UpgradeEffect::RemoveAsteroids;
    frame.show(ui, |ui| {
        ui.push_id(upgrade.id, |ui| {
            draw_title_of_upgrade(ui, context, upgrade, |ui| {
                if !is_ours {
                    if data.max_amount() > 1 {
                        ui.label(format!("{} x", upgrade.amount));
                    }
                    return;
                }
                let button = |text: &str| Button::new(text).min_size(Vec2::splat(20.0));
                let is_removed = if data.max_amount() > 1 {
                    let can_add =
                        total_amount < MAX_GENERATOR_UPGRADES && upgrade.amount < data.max_amount();
                    let add = ui.add_enabled(can_add, button("+"));
                    if add.on_hover_text("Add another one").clicked() {
                        window.add(coordinate, upgrade.id, upgrade.ore, player_commands);
                    }
                    ui.label(upgrade.amount.to_string());
                    let remove = ui.add(button("-"));
                    remove.on_hover_text("Remove one").clicked()
                } else {
                    ui.add(button("x")).on_hover_text("Remove").clicked()
                };
                if is_removed {
                    if is_deflector && upgrade.is_running() && stations > 0 {
                        window.ask_before_removing(coordinate);
                    } else {
                        window.remove(coordinate, upgrade.id, player_commands);
                    }
                }
            });

            let ore = upgrade.ore.and_then(|x| context.game_data.items.get(&x));
            let effect = describe_effect(data, upgrade.amount, ore.map(|x| x.name.as_str()));
            let (status, color) = match upgrade.state {
                UpgradeState::WaitingForGoods => ("Waiting for goods", WARNING_COLOR),
                UpgradeState::Running => ("Running", RUNNING_COLOR),
                UpgradeState::Stopped => ("Stopped", WARNING_COLOR),
            };
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.colored_label(color, status);
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        // Some of them are too long to fit into the same line
                        ui.add(Label::new(effect).truncate());
                    });
                });
            });

            let modules = context.energy_demand.modules_in(sector);
            let goods = context.energy_demand.goods_per_minute(upgrade, modules);
            for (item, rate) in goods {
                supplies.draw(ui, item, rate, None);
            }

            if is_deflector && !upgrade.is_running() && stations > 0 {
                let text = "Asteroids are coming back, and destroy all stations they hit!";
                ui.colored_label(WARNING_COLOR, text);
            }
            if is_deflector && window.is_asking(coordinate) {
                ui.separator();
                let text = match stations {
                    1 => "Asteroids are going to destroy the station in this sector.".to_string(),
                    _ => format!(
                        "Asteroids are going to destroy all {stations} stations in this sector."
                    ),
                };
                ui.colored_label(WARNING_COLOR, text);
                ui.horizontal(|ui| {
                    if ui.button("Remove Anyway").clicked() {
                        window.remove(coordinate, upgrade.id, player_commands);
                    }
                    if ui.button("Keep It").clicked() {
                        window.stop_asking();
                    }
                });
            }
        });
    });
}

fn draw_title_of_upgrade(
    ui: &mut Ui,
    context: &DetailsContext,
    upgrade: &InstalledUpgrade,
    draw_buttons: impl FnOnce(&mut Ui),
) {
    let data = &context.upgrade_rules.upgrades[upgrade.id];
    ui.horizontal(|ui| {
        ui.add(context.icons.generator_upgrades[&upgrade.id]);
        let name = ui.label(RichText::new(&data.name).strong());
        name.on_hover_text(&data.description);
        let layout = Layout::right_to_left(Align::Center);
        ui.with_layout(layout, draw_buttons);
    });
}
