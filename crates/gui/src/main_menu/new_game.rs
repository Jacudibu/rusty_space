use crate::icons::UiIcons;
use crate::main_menu::map_preview::MapPreviewParams;
use crate::multiplayer_menu::WARNING_COLOR;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{FromWorld, MessageWriter, Res, ResMut, Resource, World};
use bevy_egui::egui::{Button, Grid, Response, ScrollArea, Slider, TextEdit, Ui, Vec2, vec2};
use common::types::map_settings::{
    ClusterSettings, MapSettings, OreSettings, Percentage, SectorShares,
};
use game_data::{AsteroidManifest, ItemId, ItemManifest};
use map_generation::GateDistance;
use new_game::{
    InvalidExchangeString, MAX_SHIPS_PER_KIND, MAX_STATION_SIZE, MapPreset, NewGameSettings,
    StartNewGameCommand, choose_seed, export_settings, import_settings,
};
use std::ops::RangeInclusive;

const SETTINGS_WIDTH: f32 = 570.0;
const MIN_PREVIEW_SIZE: Vec2 = vec2(200.0, 200.0);
/// More than enough to get an idea of the map, while still being reasonably fast to draw.
const MAX_PREVIEW_SIZE: Vec2 = vec2(1000.0, 1000.0);

/// All of these fit into a number, no matter which digits they consist of.
const MAX_SEED_LENGTH: usize = 19;

/// What the next game is going to look like. Players find it the way they've left it, except for the seed.
#[derive(Resource)]
pub struct NewGameDraft {
    settings: NewGameSettings,
    /// Whatever the player has typed in so far.
    seed: String,
    /// Whatever the player has pasted, but only if it's not possible to use it.
    exchange_string: String,
    last_import: Option<Result<(), InvalidExchangeString>>,
    is_preview_visible: bool,
    last_changed_share: Option<ChangedShare>,
}

/// All kinds of sectors, in the same order as their sliders. Together, they are always 100 %.
type Shares = [u32; 3];

/// The kind of sector that has been changed last, and all of them as they've been before that.
struct ChangedShare {
    kind: usize,
    before: Shares,
}

impl FromWorld for NewGameDraft {
    fn from_world(world: &mut World) -> Self {
        let mut settings = NewGameSettings::default();
        settings.map = MapPreset::Standard.settings(world.resource());
        Self {
            settings,
            seed: String::new(),
            exchange_string: String::new(),
            last_import: None,
            is_preview_visible: false,
            last_changed_share: None,
        }
    }
}

impl NewGameDraft {
    /// Whoever returns to the main menu probably wants to see something new.
    pub fn choose_another_seed(mut draft: ResMut<Self>) {
        draft.last_import = None;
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
                "You start in the green sector. Green gates are always open, all the others need some goods first.",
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
            self.draw_exchange_string(ui);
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

    /// Players share their settings with these. They use whatever is in there as soon as it's complete.
    fn draw_exchange_string(&mut self, ui: &mut Ui) {
        let draft = &mut *self.draft;
        ui.horizontal(|ui| {
            draw_label(
                ui,
                "Exchange string",
                "Contains everything in here: the seed, all settings of the map, and your ships and stations.",
            );
            if ui
                .button("Copy")
                .on_hover_text("Copies it, so you're able to paste it somewhere else.")
                .clicked()
            {
                let text = export_settings(&draft.settings);
                ui.ctx().copy_text(text);
            }
            let text = TextEdit::singleline(&mut draft.exchange_string)
                .hint_text("Paste another one here")
                .desired_width(160.0);
            if ui.add(text).changed() {
                let is_empty = draft.exchange_string.trim().is_empty();
                let import =
                    (!is_empty).then(|| import_settings(&draft.exchange_string, &self.asteroids));
                draft.last_import = import.map(|result| {
                    result.map(|settings| {
                        draft.seed = settings.seed.to_string();
                        draft.settings = settings;
                        draft.last_changed_share = None;
                        draft.exchange_string.clear();
                    })
                });
            }
            match draft.last_import {
                Some(Ok(())) => {
                    ui.weak("Imported");
                }
                Some(Err(error)) => {
                    ui.colored_label(WARNING_COLOR, error.to_string());
                }
                None => {}
            }
        });
    }

    fn draw_map_settings(&mut self, ui: &mut Ui) {
        let draft = &mut *self.draft;
        let NewGameSettings { seed, map, .. } = &mut draft.settings;
        ui.strong("Map");
        Grid::new("Map Settings").num_columns(3).show(ui, |ui| {
            let average_gates = self.preview.average_gates(*seed, map);
            draw_sector_shares(ui, &mut map.sectors, &mut draft.last_changed_share);

            draw_label(
                ui,
                "Asteroid belts",
                "How many star systems have a ring of asteroids around their star.\n\
                There isn't enough space for one in the smallest sectors. You always start next to one.",
            );
            let frequency = &mut map.belt_frequency;
            ui.add(Slider::new(&mut frequency.0.0, 0..=100).suffix(" %"));
            ui.weak("of star systems");
            ui.end_row();

            draw_clusters(ui, &mut map.clusters);

            draw_label(
                ui,
                "Gate frequency",
                "A lower frequency means more linear connections and dead ends.\n\
                A higher frequency means more possible paths from one sector to another.\n\
                There's always a way to everywhere, even with 0 %.",
            );
            let frequency = &mut map.gate_frequency;
            ui.add(Slider::new(&mut frequency.0.0, 0..=100).suffix(" %"));
            ui.weak(format!("{average_gates:.1} gates per sector"));
            ui.end_row();

            draw_label(
                ui,
                "Gate cost",
                "How many goods it takes to open a gate. That's what limits how fast you're able to expand.\n\
                The further away from the start, the more advanced they are.",
            );
            draw_percentage(ui, &mut map.gate_cost, MapSettings::GATE_COSTS);
            let goods = |distance: &GateDistance| {
                let goods = distance.goods(map).into_iter();
                let goods = goods.map(|(item, x)| format!("{x} {}", self.items[item].name));
                goods.collect::<Vec<_>>().join(", ")
            };
            let all = GateDistance::ALL.iter();
            let all = all.map(|x| format!("{}: {}", name_of_distance(*x), goods(x)));
            ui.weak(format!("{} at first", goods(&GateDistance::FirstSector)))
                .on_hover_text(all.collect::<Vec<_>>().join("\n"));
            ui.end_row();
        });
    }

    fn draw_ores(&mut self, ui: &mut Ui) {
        Grid::new("Ores").num_columns(4).show(ui, |ui| {
            ui.strong("Ores");
            draw_label(
                ui,
                "Frequency",
                "How likely it is to find a field or a belt with this ore.\n\
                Some ores are harder to find than others, even with 100 %.",
            );
            draw_label(
                ui,
                "Density",
                "How many asteroids there are in every field and belt.",
            );
            draw_label(ui, "Richness", "How much ore there is in every asteroid.");
            ui.end_row();

            for ore in sorted_ores(&self.draft.settings.map, &self.items) {
                ui.horizontal(|ui| {
                    if let Some((id, _)) = self.asteroids.iter().find(|(_, x)| x.material == ore) {
                        ui.add(self.icons.asteroids[id]);
                    }
                    ui.label(&self.items[ore].name);
                });
                let settings = self.draft.settings.map.ores.entry(ore).or_default();
                for value in [
                    &mut settings.frequency,
                    &mut settings.density,
                    &mut settings.richness,
                ] {
                    draw_percentage(ui, value, OreSettings::RANGE);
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
            right.strong("Size of Your Stations");
            Grid::new("Stations").num_columns(2).show(right, |ui| {
                for (station, size) in &mut base.stations {
                    draw_label(ui, station.name(), &station.description());
                    ui.add(Slider::new(size, 0..=MAX_STATION_SIZE));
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

/// Changing one of them also changes the other two.
fn draw_sector_shares(
    ui: &mut Ui,
    sectors: &mut SectorShares,
    last_change: &mut Option<ChangedShare>,
) {
    let mut shares = [sectors.asteroid_fields, sectors.star_systems, sectors.empty];
    for (kind, (name, description)) in [
        (
            "Asteroid fields",
            "That's where all kinds of ore come from.",
        ),
        (
            "Star systems",
            "The largest sector of every cluster always is a star system, and this adds more of them.\n\
            Solar panels only work next to a star, and gas giants are the only source of hydrogen.",
        ),
        (
            "Empty sectors",
            "Nothing but space. There's a lot of room for stations.",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        draw_label(ui, name, description);
        let mut share = shares[kind];
        ui.add(Slider::new(&mut share, 0..=100).suffix(" %"));
        ui.weak(if kind == 1 {
            "on top of one per cluster"
        } else {
            "of all other sectors"
        });
        ui.end_row();

        if share != shares[kind] {
            // The others should return to where they were if somebody moves the same slider too far and then back again
            let same_slider = last_change.take().filter(|x| {
                x.kind == kind && change_share(x.before, kind, shares[kind]) == shares
            });
            let before = same_slider.map_or(shares, |x| x.before);
            shares = change_share(before, kind, share);
            *last_change = Some(ChangedShare { kind, before });
        }
    }
    [sectors.asteroid_fields, sectors.star_systems, sectors.empty] = shares;
}

/// The other two change by the same amount in the other direction, so that they still add up to 100 %. If one of them can't
/// go any lower, the last one takes the rest.
fn change_share(before: Shares, kind: usize, share: u32) -> Shares {
    let [first, second] = [1, 2].map(|x| (kind + x) % 3);
    let remaining = 100 - share.min(100);
    let change = i64::from(share) - i64::from(before[kind]);
    let first_share = i64::from(before[first]) - change / 2;

    let mut result = before;
    result[kind] = 100 - remaining;
    result[first] = first_share.clamp(0, remaining.into()) as u32;
    result[second] = remaining - result[first];
    result
}

/// Moving one of them past the other one takes that one along.
fn draw_clusters(ui: &mut Ui, clusters: &mut ClusterSettings) {
    let ClusterSettings { min_size, max_size } = clusters;
    draw_label(
        ui,
        "Minimum cluster size",
        "How many sectors are right next to each other. Every cluster has a random size in between the minimum and the maximum.\n\
        There's no way to get to the empty space in between, but it makes it easier to recognize where you are.",
    );
    if ui
        .add(Slider::new(min_size, ClusterSettings::SIZES))
        .changed()
    {
        *max_size = (*max_size).max(*min_size);
    }
    ui.end_row();

    draw_label(
        ui,
        "Maximum cluster size",
        "None of the clusters have more sectors than that. The larger they are, the more there is to find behind a single closed gate.",
    );
    if ui
        .add(Slider::new(max_size, ClusterSettings::SIZES))
        .changed()
    {
        *min_size = (*min_size).min(*max_size);
    }
    ui.weak(if min_size == max_size {
        format!("Always {max_size} sectors")
    } else {
        format!("{min_size} to {max_size} sectors")
    });
    ui.end_row();
}

/// How many clusters players have to get to first.
fn name_of_distance(distance: GateDistance) -> String {
    let (close, far) = (GateDistance::MAX_CLOSE, GateDistance::MAX_FAR);
    match distance {
        GateDistance::FirstSector => "In the first sector".into(),
        GateDistance::Close => format!("Up to {close} clusters away"),
        GateDistance::Far => format!("{} to {far} clusters away", close + 1),
        GateDistance::VeryFar => "Everywhere else".into(),
    }
}

fn draw_label(ui: &mut Ui, name: &str, description: &str) -> Response {
    ui.label(name).on_hover_text(description)
}

fn draw_percentage(ui: &mut Ui, value: &mut Percentage, range: RangeInclusive<u32>) {
    // This way, twice as much always takes the same distance
    let slider = Slider::new(&mut value.0, range).logarithmic(true);
    ui.add(slider.suffix(" %"));
}

#[cfg(test)]
mod test {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case::nothing_changes([45, 40, 15], 1, 40, [45, 40, 15])]
    #[case::raise([45, 40, 15], 1, 60, [35, 60, 5])]
    #[case::lower([45, 40, 15], 0, 25, [25, 50, 25])]
    #[case::one_reaches_zero([45, 40, 15], 1, 80, [20, 80, 0])]
    #[case::other_one_reaches_zero([15, 40, 45], 1, 80, [0, 80, 20])]
    #[case::one_already_is_at_zero([60, 40, 0], 1, 50, [50, 50, 0])]
    #[case::everything([45, 40, 15], 2, 100, [0, 0, 100])]
    #[case::back_from_everything([0, 0, 100], 2, 40, [30, 30, 40])]
    #[case::nothing([45, 40, 15], 2, 0, [52, 48, 0])]
    #[case::does_not_add_up([1, 2, 3], 0, 10, [10, 0, 90])]
    fn other_kinds_of_sectors_make_space(
        #[case] before: Shares,
        #[case] kind: usize,
        #[case] share: u32,
        #[case] expected: Shares,
    ) {
        assert_eq!(expected, change_share(before, kind, share));
    }

    #[test]
    fn kinds_of_sectors_always_add_up() {
        for before in [[45, 40, 15], [100, 0, 0], [33, 33, 34], [0, 99, 1]] {
            for kind in 0..3 {
                for share in 0..=100 {
                    let after = change_share(before, kind, share);
                    assert_eq!(share, after[kind]);
                    assert_eq!(100, after.iter().sum::<u32>());

                    // It's not always possible to split the change into two equal parts
                    let changes = [1, 2].map(|i| {
                        let other = (kind + i) % 3;
                        after[other] as i32 - before[other] as i32
                    });
                    let is_at_the_end = [1, 2].iter().any(|i| after[(kind + i) % 3] == 0);
                    assert!(is_at_the_end || changes[0].abs_diff(changes[1]) <= 1);
                }
            }
        }
    }
}
