use crate::ship_templates::ShipTemplates;
use bevy::ecs::query::QueryData;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Entity, Has, Name, Query, Res};
use common::components::ship_behavior::ShipBehavior;
use common::components::{Engine, Guns, Health, LocalPlayerFaction, Owner, Retreat, Ship};
use common::session_data::{Fleet, FleetId, FleetOrder, ShipTemplateId};
use common::types::entity_id_map::{SectorIdMap, ShipIdMap};
use common::types::local_hex_position::LocalHexPosition;
use common::types::ship_behaviors::FleetBehavior;
use common::types::ship_role::CurrentShipRole;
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
    has_guns: Has<Guns>,
    is_retreating: Has<Retreat>,
}

/// Knows what's going on in our fleets.
#[derive(SystemParam)]
pub struct FleetOverview<'w, 's> {
    faction: Res<'w, LocalPlayerFaction>,
    ships: Query<'w, 's, FleetShip>,
    templates: ShipTemplates<'w>,
    sector_ids: Res<'w, SectorIdMap>,
    ship_ids: Res<'w, ShipIdMap>,
    names: Query<'w, 's, &'static Name>,
}

/// The sum of all ships in a fleet.
#[derive(Default)]
pub struct FleetSummary {
    pub ships: Vec<Entity>,
    pub hulls: BTreeMap<ShipHullId, u32>,
    /// Different versions of a template are counted together.
    pub templates: BTreeMap<ShipTemplateId, u32>,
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
    /// Fleets without any ships aren't part of this. Also returns how many warships could still join one of them.
    pub fn summarize(&self) -> (BTreeMap<FleetId, FleetSummary>, u32) {
        let templates = self.templates.get();
        let mut result = BTreeMap::<_, FleetSummary>::new();
        let mut available = 0;
        for ship in &self.ships {
            if !self.faction.owns(ship.owner) {
                continue;
            }
            let Some(behavior) = ship.behavior else {
                available += u32::from(ship.has_guns && !ship.role.is_working());
                continue;
            };

            let summary = result.entry(behavior.fleet).or_default();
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
                *summary.hulls.entry(template.design.hull).or_default() += 1;
                *summary.templates.entry(template.id.id).or_default() += 1;
                let ammunition = ship.inventory.available_right_now(&AMMUNITION_ITEM_ID);
                let max = template.design.ammunition;
                summary.ammunition += u64::from(ammunition.min(max));
                summary.max_ammunition += u64::from(max);
            }
        }
        (result, available)
    }

    pub fn describe_order(&self, fleet: &Fleet) -> String {
        match fleet.order() {
            None => "Waiting for orders".to_string(),
            Some(FleetOrder::Move(position)) => format!("Moving to {}", self.sector(position)),
            Some(FleetOrder::Clear(position)) => format!("Clearing {}", self.sector(position)),
            Some(FleetOrder::Defend(position)) => format!("Defending {}", self.sector(position)),
            Some(FleetOrder::Escort(ship)) => {
                let ship = self.ship_ids.get_entity(ship).copied();
                let ship = ship.and_then(|x| self.names.get(x.into()).ok());
                format!("Escorting {}", ship.map_or("[Destroyed]", |x| x.as_str()))
            }
        }
    }

    fn sector(&self, position: &LocalHexPosition) -> &str {
        let sector = self.sector_ids.get_entity(&position.sector).copied();
        let name = sector.and_then(|x| self.names.get(x.into()).ok());
        name.map_or("[Unknown]", |x| x.as_str())
    }
}
