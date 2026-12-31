use crate::selection::role::name_of_default_role;
use crate::ship_stats::draw_ship_stats;
use crate::ship_templates::preview::EditableShipTemplates;
use crate::ship_templates::{DesignContext, ShipTemplateWindow};
use crate::station_window::WARNING_COLOR;
use bevy::platform::collections::HashMap;
use bevy_egui::egui::{AsIdSalt, Button, ComboBox, DragValue, Grid, TextEdit, Ui};
use common::session_data::ShipTemplateId;
use common::session_data::ship_configs::{
    ShipConfigurationComputedStats, ShipDesign, ShipDesignError, ShipTemplateChange,
};
use common::types::ship_role::{DefaultShipRole, ShipRole};
use game_data::{
    GameData, RecipeElement, SHIP_HULL_MINER_ID, ShipHullId, ShipModuleId, ShipSlot, ShipSlotKind,
};

const DEFAULT_NAME: &str = "Fancy Ship";

/// A template that hasn't been saved yet.
pub struct Draft {
    /// The one that's going to be changed. If there is none, this is a new one.
    template: Option<ShipTemplateId>,
    /// Whatever the player has typed so far, which might be nothing at all.
    entered_name: String,
    hull: ShipHullId,
    /// The modules of every hull that was picked so far, so nothing gets lost if the player only wants to have a look at
    /// another one.
    modules: HashMap<ShipHullId, Vec<Option<ShipModuleId>>>,
    ammunition: u32,
    /// Ignored if a ship like this isn't able to do that.
    picked_role: Option<DefaultShipRole>,
}

impl Default for Draft {
    fn default() -> Self {
        Self {
            template: None,
            entered_name: String::new(),
            hull: SHIP_HULL_MINER_ID,
            modules: HashMap::new(),
            ammunition: 0,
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
            modules: [(design.hull, design.modules.clone())].into(),
            ammunition: design.ammunition,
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

    /// Everything that's inside the slots of the hull, some of which might still be empty.
    fn modules(&mut self, slots: &[ShipSlot]) -> &mut Vec<Option<ShipModuleId>> {
        let modules = self.modules.entry(self.hull).or_default();
        modules.resize(slots.len(), None);
        modules
    }

    fn design(&mut self, context: &DesignContext) -> ShipDesign {
        let slots = slots_of(context, self.hull);
        let modules = self.modules(slots).clone();
        let name = self.entered_name.trim();
        ShipDesign {
            name: if name.is_empty() { DEFAULT_NAME } else { name }.to_string(),
            hull: self.hull,
            modules,
            ammunition: self.ammunition,
            role: self.picked_role.unwrap_or(ShipRole::HoldPosition.into()),
        }
    }
}

fn slots_of<'a>(context: &'a DesignContext, hull: ShipHullId) -> &'a [ShipSlot] {
    let hull = context.game_data.ship_hulls.get(&hull);
    hull.map_or(&[], |x| &x.slots)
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
        ship_modules,
        items,
        ..
    } = &context.game_data;

    ui.label("Name");
    ui.add(TextEdit::singleline(&mut draft.entered_name).hint_text(DEFAULT_NAME));
    ui.end_row();

    ui.label("Hull");
    let hulls = ship_hulls.iter().map(|(id, x)| (x.name.clone(), *id));
    draw_dropdown(ui, "hull", &mut draft.hull, sort_by_name(hulls));
    ui.end_row();

    let slots = slots_of(context, draft.hull);
    for (index, (module, slot)) in draft.modules(slots).iter_mut().zip(slots).enumerate() {
        let kind = ShipSlotKind::from(slot.kind);
        ui.label(format!("Slot {} ({kind:?} {:?})", index + 1, slot.size));
        let fitting = ship_modules.iter();
        let fitting = fitting.filter(|(_, x)| x.version_for(slot).is_some());
        let mut options = sort_by_name(fitting.map(|(id, x)| (x.name.clone(), Some(*id))));
        options.insert(0, ("Empty".to_string(), None));
        draw_dropdown(ui, ("slot", index), module, options);
        ui.end_row();
    }

    let mut design = draft.design(context);
    let stats = design.compute_stats(ship_hulls, ship_modules)?;
    let space = stats.space_for_ammunition(items);
    draft.ammunition = draft.ammunition.min(space);
    ui.label("Ammunition");
    ui.add(DragValue::new(&mut draft.ammunition).range(0..=space));
    ui.end_row();
    design.ammunition = draft.ammunition;
    let stats = design.compute_stats(ship_hulls, ship_modules)?;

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
