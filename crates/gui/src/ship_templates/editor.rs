use crate::selection::role::name_of_default_role;
use crate::ship_stats::draw_ship_stats;
use crate::ship_templates::preview::EditableShipTemplates;
use crate::ship_templates::{DesignContext, ShipTemplateWindow};
use crate::station_window::WARNING_COLOR;
use bevy_egui::egui::{AsIdSalt, Button, ComboBox, Grid, TextEdit, Ui};
use common::session_data::ShipTemplateId;
use common::session_data::ship_configs::{
    ShipConfigurationComputedStats, ShipDesign, ShipDesignError, ShipTemplateChange,
};
use common::types::ship_role::{DefaultShipRole, ShipRole};
use game_data::{GameData, RecipeElement, SHIP_HULL_MINER_ID, ShipHullId, ShipWeaponId};

const DEFAULT_NAME: &str = "Fancy Ship";

/// A template that hasn't been saved yet.
pub struct Draft {
    /// The one that's going to be changed. If there is none, this is a new one.
    template: Option<ShipTemplateId>,
    /// Whatever the player has typed so far, which might be nothing at all.
    entered_name: String,
    hull: ShipHullId,
    /// Might be more than the hull has, so nothing gets lost if the player only wants to have a look at another one.
    slots: Vec<Option<ShipWeaponId>>,
    /// Ignored if a ship like this isn't able to do that.
    picked_role: Option<DefaultShipRole>,
}

impl Default for Draft {
    fn default() -> Self {
        Self {
            template: None,
            entered_name: String::new(),
            hull: SHIP_HULL_MINER_ID,
            slots: Vec::new(),
            picked_role: None,
        }
    }
}

impl Draft {
    pub fn of(template: ShipTemplateId, design: &ShipDesign) -> Self {
        Self {
            template: Some(template),
            entered_name: design.name.clone(),
            hull: design.hull,
            slots: design.weapons.iter().copied().map(Some).collect(),
            picked_role: Some(design.role),
        }
    }

    pub fn copy_of(template: ShipTemplateId, design: &ShipDesign) -> Self {
        Self {
            template: None,
            entered_name: format!("{} (Copy)", design.name),
            ..Self::of(template, design)
        }
    }

    /// All slots of the hull, some of which might still be empty.
    fn slots(&mut self, context: &DesignContext) -> &mut [Option<ShipWeaponId>] {
        let hull = context.game_data.ship_hulls.get(&self.hull);
        let amount = hull.map_or(0, |x| x.weapon_slots as usize);
        if self.slots.len() < amount {
            self.slots.resize(amount, None);
        }
        &mut self.slots[..amount]
    }

    fn design(&mut self, context: &DesignContext) -> ShipDesign {
        let weapons = self.slots(context).iter().copied().flatten().collect();
        let name = self.entered_name.trim();
        ShipDesign {
            name: if name.is_empty() { DEFAULT_NAME } else { name }.to_string(),
            hull: self.hull,
            weapons,
            role: self.picked_role.unwrap_or(ShipRole::HoldPosition.into()),
        }
    }
}

/// Lets the player decide about every single part of a ship, and shows what it's going to be capable of.
pub fn draw_draft(
    ui: &mut Ui,
    context: &DesignContext,
    window: &mut ShipTemplateWindow,
    templates: &mut EditableShipTemplates,
) {
    let Some(draft) = &mut window.draft else {
        return;
    };

    ui.heading(match draft.template {
        Some(_) => "Change Template",
        None => "New Template",
    });
    let grid = Grid::new("ship_design").num_columns(2);
    let design = match grid.show(ui, |ui| draw_design(ui, context, draft)).inner {
        Ok((design, stats)) => {
            ui.strong("Stats");
            draw_ship_stats(ui, &stats);
            draw_required_materials(ui, context, &stats.required_materials);
            Some(design)
        }
        Err(error) => {
            ui.colored_label(WARNING_COLOR, error.to_string());
            None
        }
    };

    ui.separator();
    if draft.template.is_some() {
        ui.label("Ships that already exist won't change, but those in a queue will.");
    }
    let (is_saved, is_cancelled) = ui
        .horizontal(|ui| {
            let save = ui.add_enabled(design.is_some(), Button::new("Save"));
            let cancel = ui.button("Cancel");
            (save.clicked(), cancel.clicked())
        })
        .inner;

    if is_saved && let Some(design) = design {
        templates.change(match draft.template {
            Some(template) => ShipTemplateChange::Update { template, design },
            None => ShipTemplateChange::Create(design),
        });
    }
    if is_saved || is_cancelled {
        window.draft = None;
    }
}

fn draw_design(
    ui: &mut Ui,
    context: &DesignContext,
    draft: &mut Draft,
) -> Result<(ShipDesign, ShipConfigurationComputedStats), ShipDesignError> {
    let GameData {
        ship_hulls,
        ship_weapons,
        ..
    } = &context.game_data;

    ui.label("Name");
    ui.add(TextEdit::singleline(&mut draft.entered_name).hint_text(DEFAULT_NAME));
    ui.end_row();

    ui.label("Hull");
    let hulls = ship_hulls.iter().map(|(id, x)| (x.name.clone(), *id));
    draw_dropdown(ui, "hull", &mut draft.hull, sort_by_name(hulls));
    ui.end_row();

    let weapons = ship_weapons
        .iter()
        .map(|(id, x)| (x.name.clone(), Some(*id)));
    let mut weapons = sort_by_name(weapons);
    weapons.insert(0, ("Empty".to_string(), None));
    for (index, slot) in draft.slots(context).iter_mut().enumerate() {
        ui.label(format!("Slot {}", index + 1));
        draw_dropdown(ui, ("slot", index), slot, weapons.clone());
        ui.end_row();
    }

    let mut design = draft.design(context);
    let stats = design.compute_stats(ship_hulls, ship_weapons)?;
    ui.label("Default Role");
    design.role = draw_role(ui, context, draft, &stats);
    ui.end_row();
    Ok((design, stats))
}

/// Only lists what a ship like this is able to do.
///
/// # Returns
/// The role picked by the player. If there is none, or if it doesn't fit, it's whatever the ship is good at.
fn draw_role(
    ui: &mut Ui,
    context: &DesignContext,
    draft: &mut Draft,
    stats: &ShipConfigurationComputedStats,
) -> DefaultShipRole {
    let available_roles = context.available_roles.of(stats);
    let picked_role = draft.picked_role.filter(|x| available_roles.contains(x));
    let role = picked_role.unwrap_or(available_roles[0]);

    let items = &context.game_data.items;
    let options = available_roles
        .into_iter()
        .map(|x| (name_of_default_role(items, x), x));
    let mut selected = role;
    draw_dropdown(ui, "role", &mut selected, sort_by_name(options));
    if selected != role {
        draft.picked_role = Some(selected);
    }
    selected
}

fn draw_dropdown<T: Copy + PartialEq>(
    ui: &mut Ui,
    id: impl AsIdSalt,
    selected: &mut T,
    options: Vec<(String, T)>,
) {
    let name = options.iter().find(|(_, x)| x == selected);
    let name = name.map_or("[Unknown]", |(name, _)| name.as_str());
    ComboBox::from_id_salt(id)
        .selected_text(name)
        .show_ui(ui, |ui| {
            for (name, option) in &options {
                ui.selectable_value(selected, *option, name);
            }
        });
}

fn sort_by_name<T>(options: impl Iterator<Item = (String, T)>) -> Vec<(String, T)> {
    let mut result: Vec<_> = options.collect();
    result.sort_by(|(a, _), (b, _)| a.cmp(b));
    result
}

fn draw_required_materials(ui: &mut Ui, context: &DesignContext, materials: &[RecipeElement]) {
    let items = &context.game_data.items;
    let materials = materials
        .iter()
        .map(|x| (items[x.item_id].name.clone(), x.amount));

    ui.strong("Required Materials");
    for (name, amount) in sort_by_name(materials) {
        ui.label(format!("{amount} x {name}"));
    }
}
