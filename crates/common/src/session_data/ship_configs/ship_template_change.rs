use crate::session_data::ship_configs::ship_design::{ShipDesign, ShipDesignError};
use crate::session_data::ship_configs::ship_template::ShipTemplate;
use crate::session_data::{
    ShipConfigId, ShipConfiguration, ShipConfigurationManifest, ShipTemplateId,
};
use crate::types::persistent_entity_id::{NextPersistentIds, PersistentFactionId};
use game_data::{ShipHullManifest, ShipModuleManifest};
use serde::{Deserialize, Serialize};
use std::fmt::{Display, Formatter};

/// A single modification of the templates of a faction.
///
/// None of these affect ships which already exist, or which are already under construction.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum ShipTemplateChange {
    Create(ShipDesign),
    /// Orders always use the latest version, no matter when they were placed.
    Update {
        template: ShipTemplateId,
        design: ShipDesign,
    },
    /// Nobody can order it anymore, but whatever is already ordered will still be built.
    Delete(ShipTemplateId),
}

/// Tells why a [ShipTemplateChange] isn't possible.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum ShipTemplateError {
    DoesNotExist(ShipTemplateId),
    BelongsToSomeoneElse,
    InvalidDesign(ShipDesignError),
}

impl Display for ShipTemplateError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::DoesNotExist(id) => write!(f, "There's no ship template like {id:?}"),
            Self::BelongsToSomeoneElse => write!(f, "The ship template belongs to someone else"),
            Self::InvalidDesign(error) => write!(f, "{error}"),
        }
    }
}

impl From<ShipDesignError> for ShipTemplateError {
    fn from(error: ShipDesignError) -> Self {
        Self::InvalidDesign(error)
    }
}

impl ShipTemplateChange {
    /// What the template is supposed to look like from now on.
    pub fn design(&self) -> Option<&ShipDesign> {
        match self {
            Self::Create(design) | Self::Update { design, .. } => Some(design),
            Self::Delete(_) => None,
        }
    }

    /// None of the templates change if this fails.
    ///
    /// # Returns
    /// The id of the new version, if there is one.
    pub fn apply(
        &self,
        faction: PersistentFactionId,
        templates: &mut ShipConfigurationManifest,
        ship_hulls: &ShipHullManifest,
        ship_modules: &ShipModuleManifest,
        next_ids: &mut NextPersistentIds,
    ) -> Result<Option<ShipConfigId>, ShipTemplateError> {
        match self {
            Self::Create(design) => {
                let id = ShipConfigId::initial_version_of(next_ids.ship_template());
                let version = ShipConfiguration::new(id, design.clone(), ship_hulls, ship_modules)?;
                templates.insert(id.id, ShipTemplate::new(faction, version));
                Ok(Some(id))
            }
            Self::Update {
                template: template_id,
                design,
            } => {
                let template = Self::find(faction, templates, *template_id)?;
                if template.latest().design == *design {
                    return Ok(None);
                }
                let id = ShipConfigId {
                    id: *template_id,
                    version: template.next_version(),
                };
                let version = ShipConfiguration::new(id, design.clone(), ship_hulls, ship_modules)?;
                template.add_as_latest(version);
                Ok(Some(id))
            }
            Self::Delete(template) => {
                Self::find(faction, templates, *template)?.is_deleted = true;
                Ok(None)
            }
        }
    }

    /// Only the owner may change a template.
    fn find(
        faction: PersistentFactionId,
        templates: &mut ShipConfigurationManifest,
        id: ShipTemplateId,
    ) -> Result<&mut ShipTemplate, ShipTemplateError> {
        match templates.get_template_mut(&id) {
            Some(template) if template.owner != faction => {
                Err(ShipTemplateError::BelongsToSomeoneElse)
            }
            Some(template) if !template.is_deleted => Ok(template),
            _ => Err(ShipTemplateError::DoesNotExist(id)),
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::session_data::StartingTemplates;
    use crate::types::ship_role::{DefaultShipRole, ShipRole};
    use bevy::prelude::World;
    use game_data::{
        CARGO_BAY_ID, GAS_COLLECTOR_ID, GameData, ORE_BAY_ID, ORE_MINING_LASER_ID as LASER,
        SHIP_HULL_MINER_ID, SHIP_HULL_TRANSPORT_ID, ShipHullId, ShipModuleId,
    };
    use rstest::rstest;
    use std::path::Path;

    const GAME_DATA_DIRECTORY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/data");

    /// Everything that's required to change templates, but without any kind of universe around it.
    struct TestUniverse {
        world: World,
        templates: ShipConfigurationManifest,
        next_ids: NextPersistentIds,
        faction: PersistentFactionId,
    }

    impl TestUniverse {
        /// Contains nothing but the starting templates of a single faction.
        fn new() -> Self {
            let mut world = World::new();
            GameData::load(Path::new(GAME_DATA_DIRECTORY), &mut world).unwrap();
            let mut result = Self {
                templates: ShipConfigurationManifest::default(),
                next_ids: NextPersistentIds::default(),
                faction: PersistentFactionId::next(),
                world,
            };
            result.add_starting_templates(result.faction);
            result
        }

        fn add_starting_templates(&mut self, faction: PersistentFactionId) {
            let (hulls, modules) = (self.world.resource(), self.world.resource());
            self.templates
                .add_starting_templates(faction, hulls, modules);
        }

        fn apply(
            &mut self,
            faction: PersistentFactionId,
            change: ShipTemplateChange,
        ) -> Result<Option<ShipConfigId>, ShipTemplateError> {
            change.apply(
                faction,
                &mut self.templates,
                self.world.resource(),
                self.world.resource(),
                &mut self.next_ids,
            )
        }

        fn create(&mut self, design: ShipDesign) -> ShipConfigId {
            let result = self.apply(self.faction, ShipTemplateChange::Create(design));
            result.unwrap().unwrap()
        }

        fn names(&self, faction: PersistentFactionId) -> Vec<&str> {
            let templates = self.templates.available_to(faction).into_iter();
            templates
                .map(|(_, x)| x.latest().design.name.as_str())
                .collect()
        }
    }

    const STARTING_TEMPLATES: [&str; 4] = ["Builder", "Harvester", "Miner", "Transport"];

    fn design(name: &str, weapons: &[ShipModuleId]) -> ShipDesign {
        ShipDesign {
            name: name.into(),
            hull: SHIP_HULL_MINER_ID,
            modules: weapons.iter().copied().map(Some).collect(),
            ammunition: 0,
            role: DefaultShipRole::MineClosestOre,
            icon: Default::default(),
        }
    }

    #[test]
    fn templates_belong_to_whoever_created_them() {
        let mut universe = TestUniverse::new();
        let someone_else = PersistentFactionId::next();
        // Names don't have to be unique
        for name in ["Digger", "Digger", "Another Digger"] {
            universe.create(design(name, &[LASER]));
        }

        let mut expected = vec!["Another Digger", "Builder", "Digger", "Digger"];
        expected.extend(["Harvester", "Miner", "Transport"]);
        assert_eq!(expected, universe.names(universe.faction));
        assert!(universe.names(someone_else).is_empty());
    }

    #[test]
    fn starting_templates_are_the_same_as_any_other() {
        let mut universe = TestUniverse::new();
        let someone_else = PersistentFactionId::next();
        universe.add_starting_templates(someone_else);

        let StartingTemplates { builder, miner, .. } = StartingTemplates::of(universe.faction);
        let update = ShipTemplateChange::Update {
            template: miner.id,
            design: design("Better Miner", &[LASER; 2]),
        };
        for change in [update, ShipTemplateChange::Delete(builder.id)] {
            universe.apply(universe.faction, change).unwrap();
        }
        let expected = ["Better Miner", "Harvester", "Transport"];
        assert_eq!(expected, *universe.names(universe.faction));
        assert_eq!(STARTING_TEMPLATES, *universe.names(someone_else));
    }

    #[test]
    fn existing_ships_keep_their_design() {
        let mut universe = TestUniverse::new();
        let old = universe.create(design("Digger", &[LASER]));
        let new_design = ShipDesign {
            role: ShipRole::HoldPosition.into(),
            ..design("Collector", &[GAS_COLLECTOR_ID; 2])
        };
        let change = ShipTemplateChange::Update {
            template: old.id,
            design: new_design.clone(),
        };
        let new = universe.apply(universe.faction, change.clone());
        let new = new.unwrap().unwrap();
        assert_eq!(old.id, new.id);
        assert_ne!(old.version, new.version);

        let find = |id| universe.templates.get_by_id(&id).unwrap();
        assert_eq!(design("Digger", &[LASER]), find(old).design);
        assert_eq!(Some(10), find(old).computed_stats.asteroid_mining_amount);
        assert_eq!(new_design, find(new).design);
        assert_eq!(None, find(new).computed_stats.asteroid_mining_amount);
        assert_eq!(Some(20), find(new).computed_stats.gas_harvesting_amount);
        let latest = universe.templates.get_latest(&old.id).unwrap();
        assert_eq!(new, latest.id);

        // There's no need for another version if it's still the same
        assert_eq!(Ok(None), universe.apply(universe.faction, change));
    }

    #[test]
    fn deleted_templates_are_only_available_to_existing_ships() {
        let mut universe = TestUniverse::new();
        let id = universe.create(design("Digger", &[LASER]));
        let delete = ShipTemplateChange::Delete(id.id);
        assert_eq!(Ok(None), universe.apply(universe.faction, delete.clone()));
        assert_eq!(STARTING_TEMPLATES, *universe.names(universe.faction));
        assert!(universe.templates.get_by_id(&id).is_some());

        let update = ShipTemplateChange::Update {
            template: id.id,
            design: design("Digger", &[]),
        };
        for change in [delete, update] {
            let expected = Err(ShipTemplateError::DoesNotExist(id.id));
            assert_eq!(expected, universe.apply(universe.faction, change));
        }
    }

    #[test]
    fn nobody_can_change_the_templates_of_others() {
        let mut universe = TestUniverse::new();
        let id = universe.create(design("Digger", &[LASER]));
        let update = ShipTemplateChange::Update {
            template: id.id,
            design: design("Scrap", &[]),
        };
        let someone_else = PersistentFactionId::next();
        for change in [update, ShipTemplateChange::Delete(id.id)] {
            let expected = Err(ShipTemplateError::BelongsToSomeoneElse);
            assert_eq!(expected, universe.apply(someone_else, change));
        }
        let template = universe.templates.get_template(&id.id).unwrap();
        assert_eq!(id, template.latest().id);
        assert!(!template.is_deleted);
    }

    const UNKNOWN_HULL: ShipHullId = ShipHullId::from_name("unknown");
    const UNKNOWN_MODULE: ShipModuleId = ShipModuleId::from_name("unknown");

    #[rstest]
    #[case::no_name(design("", &[]), ShipDesignError::NoName)]
    #[case::invisible_name(design("  ", &[]), ShipDesignError::NoName)]
    #[case::too_many_weapons(design("A", &[LASER; 3]), ShipDesignError::WrongSlot(LASER))]
    #[case::bay_outside(design("A", &[ORE_BAY_ID]), ShipDesignError::WrongSlot(ORE_BAY_ID))]
    #[case::not_enough_slots(
        ShipDesign { hull: SHIP_HULL_TRANSPORT_ID, ..design("A", &[CARGO_BAY_ID; 3]) },
        ShipDesignError::NotEnoughSlots
    )]
    #[case::unknown_hull(
        ShipDesign { hull: UNKNOWN_HULL, ..design("A", &[]) },
        ShipDesignError::UnknownHull(UNKNOWN_HULL)
    )]
    #[case::unknown_module(
        design("A", &[LASER, UNKNOWN_MODULE]),
        ShipDesignError::UnknownModule(UNKNOWN_MODULE)
    )]
    fn impossible_designs_are_rejected(
        #[case] impossible: ShipDesign,
        #[case] error: ShipDesignError,
    ) {
        let mut universe = TestUniverse::new();
        let id = universe.create(design("Digger", &[LASER]));
        let update = ShipTemplateChange::Update {
            template: id.id,
            design: impossible.clone(),
        };
        for change in [update, ShipTemplateChange::Create(impossible)] {
            let expected = Err(ShipTemplateError::InvalidDesign(error));
            assert_eq!(expected, universe.apply(universe.faction, change));
        }
        assert_eq!(5, universe.templates.available_to(universe.faction).len());
        assert_eq!(id, universe.templates.get_latest(&id.id).unwrap().id);
    }
}
