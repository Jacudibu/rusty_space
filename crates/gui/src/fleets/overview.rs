use crate::ship_templates::ShipTemplates;
use bevy::ecs::query::QueryData;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Entity, Has, Name, Query, Res};
use common::components::ship_behavior::ShipBehavior;
use common::components::shipyard::Shipyard;
use common::components::{Engine, Health, LocalPlayerFaction, Owner, Retreat, Ship};
use common::session_data::{Fleet, FleetId, FleetOrder, Fleets, ShipTemplateId};
use common::types::entity_id_map::AllEntityIdMaps;
use common::types::local_hex_position::LocalHexPosition;
use common::types::persistent_entity_id::PersistentEntityId;
use common::types::ship_behaviors::FleetBehavior;
use common::types::ship_role::{CurrentShipRole, ShipRole};
use economy::Inventory;
use game_data::{AMMUNITION_ITEM_ID, ShipHullId};
use std::collections::BTreeMap;

#[derive(QueryData)]
pub struct FleetShip {
    entity: Entity,
    ship: &'static Ship,
    owner: &'static Owner,
    behavior: Option<&'static ShipBehavior<FleetBehavior>>,
    role: CurrentShipRole,
    health: &'static Health,
    engine: &'static Engine,
    inventory: &'static Inventory,
    is_retreating: Has<Retreat>,
}

/// Knows what's going on in our fleets.
#[derive(SystemParam)]
pub struct FleetOverview<'w, 's> {
    faction: Res<'w, LocalPlayerFaction>,
    ships: Query<'w, 's, FleetShip>,
    shipyards: Query<'w, 's, (&'static Shipyard, &'static Owner)>,
    templates: ShipTemplates<'w>,
    fleets: Res<'w, Fleets>,
    ids: AllEntityIdMaps<'w>,
    names: Query<'w, 's, &'static Name>,
}

/// How many ships of a template are part of a fleet.
#[derive(Default, Copy, Clone)]
pub struct Strength {
    /// Those which are away for repairs still count.
    pub present: u32,
    /// Replacements on their way to the fleet, or under construction.
    pub coming: u32,
}

/// Everything about all of our fleets.
#[derive(Default)]
pub struct FleetSummaries {
    /// Without those that don't have any ships.
    fleets: BTreeMap<FleetId, FleetSummary>,
    reserve: BTreeMap<ShipTemplateId, u32>,
    /// How many ships of a template a fleet doesn't need.
    spare: BTreeMap<(FleetId, ShipTemplateId), u32>,
    pub shipyards: u32,
    pub supplying_shipyards: u32,
}

impl FleetSummaries {
    pub fn of(&self, fleet: FleetId) -> FleetSummary {
        self.fleets.get(&fleet).cloned().unwrap_or_default()
    }

    /// How many ships are waiting for a fleet that needs them.
    pub fn in_reserve(&self) -> u32 {
        self.reserve.values().sum()
    }

    /// Who could join this fleet without having to be built first.
    pub fn available_for(&self, fleet: FleetId, template: ShipTemplateId) -> u32 {
        let spare = self.spare.iter();
        let spare = spare.filter(|((x, y), _)| *x != fleet && *y == template);
        let reserve = self.reserve.get(&template).copied().unwrap_or(0);
        reserve + spare.map(|(_, x)| x).sum::<u32>()
    }
}

/// The sum of all ships in a fleet.
#[derive(Default, Clone)]
pub struct FleetSummary {
    pub ships: Vec<Entity>,
    pub hulls: BTreeMap<ShipHullId, u32>,
    /// Different versions of a template are counted together.
    pub templates: BTreeMap<ShipTemplateId, Strength>,
    pub under_construction: u32,
    pub catching_up: u32,
    pub retreating: u32,
    /// That's as fast as the fleet is.
    pub slowest_speed: Option<f32>,
    hull: u64,
    max_hull: u64,
    ammunition: u64,
    max_ammunition: u64,
}

impl FleetSummary {
    pub fn strength_of(&self, template: ShipTemplateId) -> Strength {
        self.templates.get(&template).copied().unwrap_or_default()
    }

    pub fn present(&self) -> u32 {
        self.templates.values().map(|x| x.present).sum()
    }

    /// How many of the wanted ships aren't there yet.
    pub fn count_missing(&self, fleet: &Fleet) -> u32 {
        let wanted = fleet.wanted_ships().iter();
        wanted
            .map(|(id, wanted)| wanted.saturating_sub(self.strength_of(*id).present))
            .sum()
    }

    /// Whether anybody is damaged or doesn't have all of their ammunition.
    pub fn needs_supplies(&self) -> bool {
        self.hull < self.max_hull || self.ammunition < self.max_ammunition
    }

    pub fn hull(&self) -> Option<u32> {
        percentage(self.hull, self.max_hull)
    }

    /// Compared to how much its templates are supposed to carry. None if nobody needs any.
    pub fn ammunition(&self) -> Option<u32> {
        percentage(self.ammunition, self.max_ammunition)
    }
}

/// Only complete if nothing is missing.
fn percentage(amount: u64, max: u64) -> Option<u32> {
    (amount * 100).checked_div(max).map(|x| x as u32)
}

impl FleetOverview<'_, '_> {
    pub fn summarize(&self) -> FleetSummaries {
        let templates = self.templates.get();
        let mut result = FleetSummaries::default();
        for ship in &self.ships {
            if !self.faction.owns(ship.owner) {
                continue;
            }
            let Some(behavior) = ship.behavior else {
                if ship.role.get() == ShipRole::FleetReserve {
                    let template = ship.ship.config_id().id;
                    *result.reserve.entry(template).or_default() += 1;
                }
                continue;
            };

            let summary = result.fleets.entry(behavior.fleet).or_default();
            summary.ships.push(ship.entity);
            if ship.is_retreating {
                summary.retreating += 1;
            } else if !behavior.is_with_fleet {
                summary.catching_up += 1;
            }
            let speed = ship.engine.max_speed;
            summary.slowest_speed = Some(summary.slowest_speed.map_or(speed, |x| x.min(speed)));
            summary.hull += u64::from(ship.health.hull());
            summary.max_hull += u64::from(ship.health.max_hull());
            if let Some(template) = templates.get_by_id(&ship.ship.config_id()) {
                if !behavior.is_replacement {
                    *summary.hulls.entry(template.design.hull).or_default() += 1;
                }
                let strength = summary.templates.entry(template.id.id).or_default();
                match behavior.is_replacement {
                    true => strength.coming += 1,
                    false => strength.present += 1,
                }
                let ammunition = ship.inventory.available_right_now(&AMMUNITION_ITEM_ID);
                let max = template.design.ammunition;
                summary.ammunition += u64::from(ammunition.min(max));
                summary.max_ammunition += u64::from(max);
            }
        }
        for (shipyard, owner) in &self.shipyards {
            if !self.faction.owns(owner) {
                continue;
            }
            result.shipyards += 1;
            result.supplying_shipyards += u32::from(shipyard.is_supplying_fleets);
            for (fleet, template) in shipyard.ships_for_fleets() {
                let summary = result.fleets.entry(fleet).or_default();
                summary.under_construction += 1;
                summary.templates.entry(template).or_default().coming += 1;
            }
        }
        for (id, summary) in &result.fleets {
            let Some(fleet) = self.fleets.get(*id) else {
                continue;
            };
            for (template, strength) in &summary.templates {
                let spare = fleet.count_spare(*template, strength.present);
                if spare > 0 {
                    result.spare.insert((*id, *template), spare);
                }
            }
        }
        result
    }

    /// What shipyards are supposed to build for our fleets.
    pub fn requested_ships(&self) -> Vec<(ShipTemplateId, &Fleet, u32)> {
        let summaries = self.summarize();
        let fleets = self.fleets.of(self.faction.faction_id);
        fleets
            .filter(|(_, fleet)| fleet.supplies.is_requesting_ships)
            .flat_map(|(id, fleet)| {
                let summary = summaries.of(id);
                fleet.wanted_ships().iter().map(move |(template, wanted)| {
                    let strength = summary.strength_of(*template);
                    let missing = wanted.saturating_sub(strength.present + strength.coming);
                    (*template, fleet, missing)
                })
            })
            .filter(|(_, _, missing)| *missing > 0)
            .collect()
    }

    /// Nobody knows what the fleets of others are called.
    pub fn name_of(&self, fleet: FleetId) -> Option<&str> {
        let fleet = self.fleets.get(fleet);
        let ours = fleet.filter(|x| x.owner == self.faction.faction_id);
        ours.map(|x| x.name.as_str())
    }

    /// What the fleet is doing right now.
    pub fn describe_activity(&self, fleet: &Fleet) -> String {
        if fleet.is_resupplying() {
            return "Waiting for repairs and ammunition".to_string();
        }
        match fleet.order() {
            None => "Waiting for orders".to_string(),
            Some(FleetOrder::Move(position)) => format!("Moving to {}", self.sector(position)),
            Some(FleetOrder::Attack(target)) => format!("Attacking {}", self.target(target)),
            Some(FleetOrder::Clear(position)) => format!("Clearing {}", self.sector(position)),
            Some(FleetOrder::Defend(position)) => format!("Defending {}", self.sector(position)),
            Some(FleetOrder::Escort(ship)) => format!("Escorting {}", self.target(&(*ship).into())),
        }
    }

    /// Something the fleet is going to do later.
    pub fn name_of_order(&self, order: &FleetOrder) -> String {
        match order {
            FleetOrder::Move(position) => format!("Move to {}", self.sector(position)),
            FleetOrder::Attack(target) => format!("Attack {}", self.target(target)),
            FleetOrder::Clear(position) => format!("Clear {}", self.sector(position)),
            FleetOrder::Defend(position) => format!("Defend {}", self.sector(position)),
            FleetOrder::Escort(ship) => format!("Escort {}", self.target(&(*ship).into())),
        }
    }

    /// The order of a fleet stays the same until its ships have noticed that there's nothing left of the target.
    fn target(&self, id: &PersistentEntityId) -> &str {
        let entity = self.ids.get_entity(id);
        let name = entity.and_then(|x| self.names.get(x.into()).ok());
        name.map_or("[Destroyed]", |x| x.as_str())
    }

    fn sector(&self, position: &LocalHexPosition) -> &str {
        let sector = self.ids.sectors.get_entity(&position.sector).copied();
        let name = sector.and_then(|x| self.names.get(x.into()).ok());
        name.map_or("[Unknown]", |x| x.as_str())
    }
}
