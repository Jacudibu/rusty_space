use crate::ship_templates::{DesignContext, ModuleChoice};
use bevy::platform::collections::HashMap;
use common::components::ShipIcon;
use common::session_data::ShipTemplateId;
use common::session_data::ship_configs::{
    ShipConfigurationComputedStats, ShipDesign, ShipDesignError,
};
use common::types::ship_role::{DefaultShipRole, ShipRole};
use game_data::{SHIP_HULL_MINER_ID, ShipHullId, ShipModuleId, ShipSlot, ShipSlotKind};

const DEFAULT_NAME: &str = "Fancy Ship";

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum DraftId {
    Template(ShipTemplateId),
    /// It doesn't exist until the player applies it.
    New(u32),
}

/// A template that hasn't been applied yet.
pub struct Draft {
    pub id: DraftId,
    /// What it looks like without any changes. None if it's a new one.
    base: Option<ShipDesign>,
    /// Whatever the player has typed so far, which might be nothing at all.
    pub entered_name: String,
    pub hull: ShipHullId,
    /// The modules of every hull that was picked so far, so nothing gets lost if the player only wants to have a look at
    /// another one.
    modules: HashMap<ShipHullId, Vec<Option<ShipModuleId>>>,
    pub ammunition: u32,
    /// Ignored if a ship like this isn't able to do that.
    pub picked_role: Option<DefaultShipRole>,
    pub icon: ShipIcon,
}

impl Draft {
    pub fn new(id: DraftId) -> Self {
        Self {
            id,
            base: None,
            entered_name: String::new(),
            hull: SHIP_HULL_MINER_ID,
            modules: HashMap::new(),
            ammunition: 0,
            picked_role: None,
            icon: ShipIcon::default(),
        }
    }

    pub fn of(template: ShipTemplateId, design: &ShipDesign) -> Self {
        Self {
            base: Some(design.clone()),
            ..Self::based_on(DraftId::Template(template), design)
        }
    }

    pub fn copy_of(id: DraftId, design: &ShipDesign) -> Self {
        Self {
            entered_name: format!("{} (Copy)", design.name),
            ..Self::based_on(id, design)
        }
    }

    fn based_on(id: DraftId, design: &ShipDesign) -> Self {
        Self {
            entered_name: design.name.clone(),
            hull: design.hull,
            modules: [(design.hull, design.modules.clone())].into(),
            ammunition: design.ammunition,
            picked_role: Some(design.role),
            icon: design.icon.clone(),
            ..Self::new(id)
        }
    }

    /// Somebody else might have changed the same template. The changes of the player are still more important.
    pub fn update_base(&mut self, design: &ShipDesign) {
        let DraftId::Template(template) = self.id else {
            return;
        };
        if self.base.as_ref() == Some(design) {
            return;
        }
        if self.is_changed() {
            self.base = Some(design.clone());
        } else {
            *self = Self::of(template, design);
        }
    }

    /// Always true for new ones.
    pub fn is_changed(&self) -> bool {
        let Some(base) = &self.base else {
            return true;
        };
        // It makes no difference whether an empty slot at the end is mentioned
        let used_slots = |modules: &[Option<ShipModuleId>]| {
            let last = modules.iter().rposition(|x| x.is_some());
            modules[..last.map_or(0, |x| x + 1)].to_vec()
        };
        let modules = self.modules.get(&self.hull).map_or(&[][..], |x| x);
        self.name() != base.name
            || self.hull != base.hull
            || used_slots(modules) != used_slots(&base.modules)
            || self.ammunition != base.ammunition
            || self.picked_role != Some(base.role)
            || self.icon != base.icon
    }

    /// What it's going to be called if the player doesn't type anything.
    pub fn default_name(&self) -> &str {
        self.base.as_ref().map_or(DEFAULT_NAME, |x| &x.name)
    }

    pub fn name(&self) -> &str {
        match self.entered_name.trim() {
            "" => self.default_name(),
            name => name,
        }
    }

    pub fn slots<'a>(&self, context: &'a DesignContext) -> &'a [ShipSlot] {
        let hull = context.game_data.ship_hulls.get(&self.hull);
        hull.map_or(&[], |x| &x.slots)
    }

    /// Everything that's inside the slots of the hull, some of which might still be empty.
    pub fn modules(&self, context: &DesignContext) -> Vec<Option<ShipModuleId>> {
        let modules = self.modules.get(&self.hull);
        let mut result = modules.cloned().unwrap_or_default();
        result.resize(self.slots(context).len(), None);
        result
    }

    /// What these slots would look like afterwards.
    pub fn modules_with(
        &self,
        context: &DesignContext,
        slot: usize,
        choice: ModuleChoice,
    ) -> Vec<Option<ShipModuleId>> {
        let mut result = self.modules(context);
        let slots = self.slots(context);
        let Some(selected) = slots.get(slot) else {
            return result;
        };
        for (index, module) in result.iter_mut().enumerate() {
            if index == slot || choice.is_for_all && are_the_same(&slots[index], selected) {
                *module = choice.module;
            }
        }
        result
    }

    pub fn choose(&mut self, context: &DesignContext, slot: usize, choice: ModuleChoice) {
        let modules = self.modules_with(context, slot, choice);
        self.modules.insert(self.hull, modules);
    }

    pub fn design(&self, context: &DesignContext) -> ShipDesign {
        ShipDesign {
            name: self.name().to_string(),
            hull: self.hull,
            modules: self.modules(context),
            ammunition: self.ammunition,
            role: self.picked_role.unwrap_or(ShipRole::HoldPosition.into()),
            icon: self.icon.clone(),
        }
    }

    /// The final design, and what it's capable of. The role is whatever the ship is good at if there isn't one that fits.
    pub fn resolve(
        &self,
        context: &DesignContext,
    ) -> Result<(ShipDesign, ShipConfigurationComputedStats), ShipDesignError> {
        let mut design = self.design(context);
        let stats = context.stats_of(&design)?;
        design.check_items(
            &stats,
            &context.game_data.items,
            &context.game_data.ship_modules,
        )?;
        let available_roles = context.available_roles.of(&stats);
        if !available_roles.contains(&design.role) || self.picked_role.is_none() {
            design.role = available_roles[0];
        }
        Ok((design, stats))
    }
}

impl DesignContext<'_, '_> {
    pub fn stats_of(
        &self,
        design: &ShipDesign,
    ) -> Result<ShipConfigurationComputedStats, ShipDesignError> {
        design.compute_stats(&self.game_data.ship_hulls, &self.game_data.ship_modules)
    }
}

/// Whether both of them take the same modules.
pub fn are_the_same(a: &ShipSlot, b: &ShipSlot) -> bool {
    a.size == b.size && ShipSlotKind::from(a.kind) == ShipSlotKind::from(b.kind)
}
