use crate::icons::UiIcons;
use crate::main_menu::map_preview::{MapPreviewParams, color_of_ore};
use crate::multiplayer_menu::WARNING_COLOR;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{FromWorld, MessageWriter, Res, ResMut, Resource, World};
use bevy_egui::egui::{
    Button, Grid, Image, Response, ScrollArea, Slider, TextEdit, Ui, Vec2, vec2,
};
use common::types::map_settings::{ClusterSettings, MapSettings, Percentage, SectorShares};
use game_data::{AsteroidManifest, ItemId, ItemManifest};
use map_generation::goods_to_open_a_gate;
use new_game::{
    MAX_STATIONS_PER_KIND, MapPreset, NewGameSettings, StartNewGameCommand, choose_seed,
};
use std::ops::RangeInclusive;

const SETTINGS_WIDTH: f32 = 570.0;
const MIN_PREVIEW_SIZE: Vec2 = vec2(200.0, 200.0);
/// More than enough to get an idea of the map, while still being reasonably fast to draw.
const MAX_PREVIEW_SIZE: Vec2 = vec2(1000.0, 1000.0);

/// How much richer or poorer than usual something might be. What's normal is right in the middle.
const ORE_RANGE: RangeInclusive<u32> = 25..=400;
const GATE_COST_RANGE: RangeInclusive<u32> = 10..=1000;
/// More than enough to find out how many of them your computer is able to handle.
const MAX_SHIPS_PER_KIND: u32 = 1000;

/// All of these fit into a number, no matter which digits they consist of.
const MAX_SEED_LENGTH: usize = 19;

/// What the next game is going to look like. Players find it the way they've left it, except for the seed.
#[derive(Resource)]
pub struct NewGameDraft {
    settings: NewGameSettings,
    /// Whatever the player has typed in so far.
    seed: String,
    is_preview_visible: bool,
}

impl FromWorld for NewGameDraft {
    fn from_world(world: &mut World) -> Self {
        let mut settings = NewGameSettings::default();
        settings.map = MapPreset::Standard.settings(world.resource());
        Self {
            settings,
            seed: String::new(),
            is_preview_visible: false,
        }
    }
}

impl NewGameDraft {
    /// Whoever returns to the main menu probably wants to see something new.
    pub fn choose_another_seed(mut draft: ResMut<Self>) {
        draft.randomize_seed();
    }

    fn randomize_seed(&mut self) {
        self.settings.seed = choose_seed();
        self.seed = self.settings.seed.to_string();
    }
}

/// Players decide about their universe in here.
#[derive(SystemParam)]
pub struct NewGameMenu<'w> {
    draft: ResMut<'w, NewGameDraft>,
    preview: MapPreviewParams<'w>,
    asteroids: Res<'w, AsteroidManifest>,
    items: Res<'w, ItemManifest>,
    icons: Res<'w, UiIcons>,
    commands: MessageWriter<'w, StartNewGameCommand>,
}

impl NewGameMenu<'_> {
    /// Returns whether the player wants to go back.
    pub fn draw(&mut self, ui: &mut Ui, available_size: Vec2) -> bool {
        ui.horizontal_top(|ui| {
            let settings = ui.vertical(|ui| {
                ui.set_width(SETTINGS_WIDTH);
                self.draw_settings(ui, available_size.y)
            });
            if self.draft.is_preview_visible {
                ui.separator();
                let used_width = settings.response.rect.width() + 2.0 * ui.spacing().item_spacing.x;
                let size = available_size - vec2(used_width, 0.0);
                self.draw_preview(ui, size.clamp(MIN_PREVIEW_SIZE, MAX_PREVIEW_SIZE));
            }
            settings.inner
        })
        .inner
    }

    fn draw_preview(&mut self, ui: &mut Ui, size: Vec2) {
        const SPACE_FOR_TEXT: f32 = 40.0;
        let settings = &self.draft.settings;
        ui.vertical(|ui| {
            ui.set_width(size.x);
            let map_size = size - vec2(0.0, SPACE_FOR_TEXT);
            (self.preview).draw(ui, map_size, settings.seed, &settings.map);
            ui.label(
                "You start in the green sectors. The others only exist once somebody opens a gate that leads there.",
            );
        });
    }

    fn draw_settings(&mut self, ui: &mut Ui, available_height: f32) -> bool {
        // The buttons at the bottom always have to be visible, even if everything else doesn't fit
        const SPACE_FOR_BUTTONS: f32 = 60.0;
        let height = available_height - SPACE_FOR_BUTTONS;
        ScrollArea::vertical().max_height(height).show(ui, |ui| {
            ui.heading("New Game");
            ui.add_space(4.0);
            self.draw_presets(ui);
            self.draw_seed(ui);
            ui.separator();
            self.draw_map_settings(ui);
            ui.separator();
            self.draw_ores(ui);
            ui.separator();
            self.draw_starting_base(ui);
        });
        ui.separator();
        self.draw_buttons(ui)
    }

    fn draw_presets(&mut self, ui: &mut Ui) {
        let map = &mut self.draft.settings.map;
        ui.horizontal(|ui| {
            ui.label("Preset");
            for preset in MapPreset::ALL {
                let settings = preset.settings(&self.asteroids);
                let button = ui.selectable_label(settings == *map, preset.name());
                if button.on_hover_text(preset.description()).clicked() {
                    *map = settings;
                }
            }
        });
    }

    fn draw_seed(&mut self, ui: &mut Ui) {
        let draft = &mut *self.draft;
        ui.horizontal(|ui| {
            ui.label("Seed");
            let text = TextEdit::singleline(&mut draft.seed)
                .char_limit(MAX_SEED_LENGTH)
                .desired_width(160.0);
            let text = ui.add(text);
            if text
                .on_hover_text(
                    "The same number and the same settings always lead to the same map.\n\
                    Share them with a friend, or use them again.",
                )
                .changed()
            {
                draft.seed.retain(|x| x.is_ascii_digit());
                if let Ok(seed) = draft.seed.parse() {
                    draft.settings.seed = seed;
                }
            }
            if ui.button("Random").clicked() {
                draft.randomize_seed();
            }
            if draft.seed.is_empty() {
                ui.colored_label(WARNING_COLOR, "Any number is fine");
            }
        });
    }

    fn draw_map_settings(&mut self, ui: &mut Ui) {
        let NewGameSettings { seed, map, .. } = &mut self.draft.settings;
        ui.strong("Map");
        Grid::new("Map Settings").num_columns(3).show(ui, |ui| {
            let averages = self.preview.averages(*seed, map);
            draw_sector_shares(ui, &mut map.sectors);
            draw_clusters(ui, &mut map.clusters, averages.distance_between_clusters);

            draw_label(
                ui,
                "Circular connections",
                "How likely it is that two neighbors have a gate between them, even though there's already another way.\n\
                Without any, the map only consists of branches. The more there are, the more loops there will be.",
            );
            let connections = &mut map.circular_connections;
            ui.add(Slider::new(&mut connections.0.0, 0..=100).suffix(" %"));
            ui.weak(format!("{:.1} gates per sector", averages.gates_per_sector));
            ui.end_row();

            draw_label(
                ui,
                "Gate cost",
                "How many goods it takes to open a gate. That's what limits how fast you're able to expand.",
            );
            draw_percentage(ui, &mut map.gate_cost, GATE_COST_RANGE);
            let goods = goods_to_open_a_gate(map);
            let goods = goods.map(|(item, amount)| format!("{amount} {}", self.items[item].name));
            ui.weak(goods.join(", "));
            ui.end_row();
        });
    }

    fn draw_ores(&mut self, ui: &mut Ui) {
        Grid::new("Ores").num_columns(4).show(ui, |ui| {
            ui.strong("Ores");
            draw_label(
                ui,
                "Frequency",
                "How likely it is to find a field with this ore, compared to all the other ores.",
            );
            draw_label(
                ui,
                "Density",
                "How many asteroids there are in every field.",
            );
            draw_label(ui, "Richness", "How much ore there is in every asteroid.");
            ui.end_row();

            for ore in sorted_ores(&self.draft.settings.map, &self.items) {
                ui.horizontal(|ui| {
                    if let Some((id, _)) = self.asteroids.iter().find(|(_, x)| x.material == ore) {
                        let color = color_of_ore(&self.asteroids, ore);
                        ui.add(Image::new(self.icons.asteroids[id]).tint(color));
                    }
                    ui.label(&self.items[ore].name);
                });
                let settings = self.draft.settings.map.ores.entry(ore).or_default();
                for value in [
                    &mut settings.frequency,
                    &mut settings.density,
                    &mut settings.richness,
                ] {
                    draw_percentage(ui, value, ORE_RANGE);
                }
                ui.end_row();
            }
        });
    }

    /// Everything that players used to need command line arguments for.
    fn draw_starting_base(&mut self, ui: &mut Ui) {
        let base = &mut self.draft.settings.base;
        ui.columns(2, |columns| {
            let [left, right] = columns else {
                return;
            };
            left.strong("Your Ships");
            Grid::new("Ships").num_columns(2).show(left, |ui| {
                for (ship, amount) in &mut base.ships {
                    ui.label(ship.name());
                    ui.add(Slider::new(amount, 0..=MAX_SHIPS_PER_KIND).logarithmic(true));
                    ui.end_row();
                }
            });
            right.strong("Your Stations");
            Grid::new("Stations").num_columns(2).show(right, |ui| {
                for (station, amount) in &mut base.stations {
                    ui.label(station.name());
                    ui.add(Slider::new(amount, 0..=MAX_STATIONS_PER_KIND));
                    ui.end_row();
                }
            });
        });
    }

    /// Returns whether the player wants to go back.
    fn draw_buttons(&mut self, ui: &mut Ui) -> bool {
        ui.horizontal(|ui| {
            let button = |text| Button::new(text).min_size(vec2(90.0, 28.0));
            let has_seed = !self.draft.seed.is_empty();
            if ui.add_enabled(has_seed, button("Start")).clicked() {
                let settings = self.draft.settings.clone();
                self.commands.write(StartNewGameCommand(settings));
            }
            let wants_back = ui.add(button("Back (Esc)")).clicked();

            let is_visible = &mut self.draft.is_preview_visible;
            let text = if *is_visible {
                "Hide Preview"
            } else {
                "Show Preview"
            };
            if ui.add(button(text)).clicked() {
                *is_visible = !*is_visible;
            }
            wants_back
        })
        .inner
    }
}

fn sorted_ores(map: &MapSettings, items: &ItemManifest) -> Vec<ItemId> {
    let mut result: Vec<_> = map.ores.keys().copied().collect();
    result.sort_by(|a, b| items[*a].name.cmp(&items[*b].name));
    result
}

/// They are compared to each other, so the sliders alone don't tell how many there are going to be.
fn draw_sector_shares(ui: &mut Ui, shares: &mut SectorShares) {
    let total = shares.asteroid_fields + shares.star_systems + shares.empty;
    for (name, description, share) in [
        (
            "Asteroid fields",
            "That's where all kinds of ore come from.",
            &mut shares.asteroid_fields,
        ),
        (
            "Star systems",
            "Solar panels only work next to a star, and gas giants are the only source of hydrogen.",
            &mut shares.star_systems,
        ),
        (
            "Empty sectors",
            "Nothing but space. There's a lot of room for stations.",
            &mut shares.empty,
        ),
    ] {
        draw_label(ui, name, description);
        ui.add(Slider::new(share, 0..=100).show_value(false));
        let percentage = (*share * 100).checked_div(total);
        match percentage {
            Some(percentage) => ui.weak(format!("{percentage} % of all sectors")),
            None => ui.weak("Everything is empty without any of them"),
        };
        ui.end_row();
    }
}

fn draw_clusters(ui: &mut Ui, clusters: &mut ClusterSettings, average_distance: f32) {
    draw_label(
        ui,
        "Cluster size",
        "How many sectors are right next to each other, on average.",
    );
    ui.add(Slider::new(&mut clusters.size, ClusterSettings::SIZES));
    // The minimum is never larger than the average
    *clusters = clusters.clamped();
    ui.weak(match (clusters.min_size, clusters.max_size()) {
        (_, 1) => "All sectors are on their own".to_string(),
        (min, max) if min == max => format!("Always {max} sectors"),
        (min, max) => format!("{min} to {max} sectors"),
    });
    ui.end_row();

    draw_label(
        ui,
        "Minimum cluster size",
        "None of the clusters have fewer sectors than that. The average stays the same, so the largest ones also get smaller.",
    );
    let sizes = *ClusterSettings::SIZES.start()..=clusters.size;
    ui.add(Slider::new(&mut clusters.min_size, sizes));
    if clusters.min_size == 1 && clusters.size > 1 {
        ui.weak("Some sectors are on their own");
    }
    ui.end_row();

    draw_label(
        ui,
        "Cluster distance",
        "How far the clusters are pulled apart. Nothing else changes, all of them still look the same.\n\
        There's no way to get to the empty space in between, but it makes it easier to recognize where you are.",
    );
    ui.add(Slider::new(
        &mut clusters.distance,
        ClusterSettings::DISTANCES,
    ));
    ui.weak(format!("About {average_distance:.1} sectors wide"));
    ui.end_row();
}

fn draw_label(ui: &mut Ui, name: &str, description: &str) -> Response {
    ui.label(name).on_hover_text(description)
}

fn draw_percentage(ui: &mut Ui, value: &mut Percentage, range: RangeInclusive<u32>) {
    // This way, half as much is as far away from the middle as twice as much
    let slider = Slider::new(&mut value.0, range).logarithmic(true);
    ui.add(slider.suffix(" %"));
}
