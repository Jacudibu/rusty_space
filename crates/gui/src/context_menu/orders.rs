use crate::icons::{Icon, UiIcons};
use bevy::ecs::query::QueryData;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Entity, Has, Name, Query, Res, With};
use bevy_egui::egui::Ui;
use common::components::celestials::{Celestial, GasGiant};
use common::components::{
    Asteroid, CargoCrate, ClosedGate, ConstructionSite, DockingBay, Gate, GateExit, Generator,
    HasColony, InSector, LocalPlayerFaction, Owner, Sector, SelectableEntity, Ship, Station, Wreck,
};
use common::sector_ownership::SectorOwnership;
use common::session_data::{FleetOrder, ShipConfigurationManifest, Wars};
use common::types::entity_id_map::SectorIdMap;
use common::types::entity_wrappers::{
    CargoCrateEntity, GateEntity, GeneratorEntity, SectorEntity, ShipEntity, StationEntity,
    WreckEntity,
};
use common::types::local_hex_position::LocalHexPosition;
use common::types::persistent_entity_id::{
    ComponentWithPersistentId, PersistentEntityId, PersistentShipId,
};
use common::types::sector_position::SectorPosition;
use common::types::trade_assignment::SuppliedBuilding;
use game_data::{ItemManifest, ShipModuleId};
use player_commands::RequestedTask;
use player_input::{AssignableBuildings, OpenedContextMenu};

/// Looks like a shield.
const SHIELD_GENERATOR: ShipModuleId = ShipModuleId::from_name("shield_generator");

/// Something ships could do with whatever the player has clicked on.
pub struct Order {
    pub icon: Icon,
    pub name: String,
    pub task: RequestedTask,
}

impl Order {
    fn new(icon: Icon, name: impl Into<String>, task: RequestedTask) -> Self {
        Self {
            icon,
            name: name.into(),
            task,
        }
    }
}

/// Same as [Order], but for an entire fleet.
pub struct FleetChoice {
    pub icon: Icon,
    pub name: &'static str,
    pub description: &'static str,
    pub order: FleetOrder,
}

#[derive(QueryData)]
pub struct TargetComponents {
    entity: Entity,
    name: &'static Name,
    selectable: &'static SelectableEntity,
    owner: Option<&'static Owner>,
    asteroid: Option<&'static Asteroid>,
    cargo_crate: Option<&'static CargoCrate>,
    wreck: Option<&'static Wreck>,
    celestial: Option<&'static Celestial>,
    gas_giant: Option<&'static GasGiant>,
    gate: Option<&'static Gate>,
    gate_exit: Option<&'static GateExit>,
    is_closed: Has<ClosedGate>,
    ship: Option<&'static Ship>,
    station: Option<&'static Station>,
    colony: Option<&'static HasColony>,
    generator: Option<&'static InSector<Generator>>,
}

/// Knows everything about whatever the player has clicked on.
#[derive(SystemParam)]
pub struct Targets<'w, 's> {
    faction: Res<'w, LocalPlayerFaction>,
    icons: Res<'w, UiIcons>,
    items: Res<'w, ItemManifest>,
    ship_configurations: Res<'w, ShipConfigurationManifest>,
    targets: Query<'w, 's, TargetComponents>,
    stations: Query<'w, 's, (&'static Station, &'static Owner)>,
    construction_sites: Query<'w, 's, &'static ConstructionSite>,
    docking_bays: Query<'w, 's, (), With<DockingBay>>,
    positions: Query<'w, 's, &'static SectorPosition>,
    sectors: Query<'w, 's, (&'static Sector, &'static Name)>,
    sector_ids: Res<'w, SectorIdMap>,
    ownership: SectorOwnership<'w, 's>,
    wars: Res<'w, Wars>,
    assignable_buildings: AssignableBuildings<'w, 's>,
}

impl Targets<'_, '_> {
    /// Returns None if that's just empty space.
    fn get(&self, menu: &OpenedContextMenu) -> Option<TargetComponentsItem<'_, '_>> {
        self.targets.get(menu.target?).ok()
    }

    fn icon(&self, target: &TargetComponentsItem) -> Icon {
        let configurations = &self.ship_configurations;
        self.icons.get_selectable(target.selectable, configurations)
    }

    fn sector(&self, sector: SectorEntity) -> Option<(&Sector, &Name)> {
        self.sectors.get(sector.into()).ok()
    }

    /// Players might have aimed for something else.
    pub fn draw_name(&self, ui: &mut Ui, menu: &OpenedContextMenu) {
        if let Some(target) = self.get(menu) {
            ui.horizontal(|ui| {
                ui.add(self.icon(&target));
                ui.strong(target.name.as_str());
            });
            return;
        }

        let position = menu.position.as_ref();
        let sector = position.and_then(|x| self.sector_ids.get_entity(&x.sector));
        match sector.and_then(|x| self.sector(*x)) {
            Some((_, name)) => ui.strong(format!("Sector {name}")),
            // They're still within reach from outside of their sector
            None => ui.strong("Waypoint"),
        };
    }

    /// Colonies are on top of their planet, so that's what players click on.
    fn station_of(&self, target: &TargetComponentsItem) -> Option<(Entity, &Station, &Owner)> {
        let colony = target.colony.map(|x| x.colony().into());
        let entity = colony.unwrap_or(target.entity);
        let (station, owner) = self.stations.get(entity).ok()?;
        Some((entity, station, owner))
    }

    /// Returns None if this is neither a station nor a colony, or if it belongs to someone else.
    pub fn our_station(&self, menu: &OpenedContextMenu) -> Option<StationEntity> {
        let (entity, _, owner) = self.station_of(&self.get(menu)?)?;
        self.faction.owns(owner).then(|| entity.into())
    }

    /// Returns None if this isn't a ship, or if it belongs to someone else.
    pub fn our_ship(&self, menu: &OpenedContextMenu) -> Option<(ShipEntity, PersistentShipId)> {
        let target = self.get(menu)?;
        let is_ours = target.owner.is_some_and(|x| self.faction.owns(x));
        let ship = target.ship.filter(|_| is_ours)?;
        Some((target.entity.into(), ship.id()))
    }

    pub fn cargo_crate(&self, menu: &OpenedContextMenu) -> Option<CargoCrateEntity> {
        let target = self.get(menu)?;
        target.cargo_crate.map(|_| target.entity.into())
    }

    pub fn wreck(&self, menu: &OpenedContextMenu) -> Option<WreckEntity> {
        let target = self.get(menu)?;
        target.wreck.map(|_| target.entity.into())
    }

    /// Returns None if there's something else.
    pub fn empty_space<'a>(&self, menu: &'a OpenedContextMenu) -> Option<&'a LocalHexPosition> {
        let position = menu.position.as_ref();
        position.filter(|_| self.get(menu).is_none())
    }

    /// Returns None if this isn't a generator, or if it belongs to someone else.
    /// Also tells whether it's dormant.
    pub fn generator(&self, menu: &OpenedContextMenu) -> Option<(GeneratorEntity, bool)> {
        let target = self.get(menu)?;
        let belongs_to_someone_else = target.owner.is_some_and(|x| !self.faction.owns(x));
        (target.generator.is_some() && !belongs_to_someone_else)
            .then(|| (target.entity.into(), target.owner.is_none()))
    }

    /// Returns None if ships can't be assigned to this, see [TradeAssignment](common::types::trade_assignment::TradeAssignment).
    pub fn building(&self, menu: &OpenedContextMenu) -> Option<SuppliedBuilding> {
        self.assignable_buildings.get(menu.target?)
    }

    /// Returns None if this isn't a closed gate, or if we aren't allowed to open it.
    pub fn closed_gate(&self, menu: &OpenedContextMenu) -> Option<GateEntity> {
        let gate = self.get(menu)?.entity.into();
        let may_open = self.ownership.may_open(self.faction.faction_id, gate);
        may_open.then_some(gate)
    }

    /// The most obvious thing to do. Only missing if it isn't possible for anyone to be there.
    pub fn move_there(&self, menu: &OpenedContextMenu) -> Option<Order> {
        let task = match self.get(menu) {
            Some(target) => RequestedTask::MoveToEntity {
                target: self.id_of(&target)?,
            },
            None => RequestedTask::MoveToPosition {
                position: menu.position.clone()?,
            },
        };
        Some(Order::new(self.icons.move_to, "Move There", task))
    }

    /// Everything a fleet could do at this position.
    pub fn fleet_orders(&self, position: &LocalHexPosition) -> [FleetChoice; 3] {
        [
            FleetChoice {
                icon: self.icons.move_to,
                name: "Move There",
                description: "Doesn't attack anyone on the way, and waits there for new orders",
                order: FleetOrder::Move(position.clone()),
            },
            FleetChoice {
                icon: self.icons.attack,
                name: "Clear Sector",
                description: "Destroys everything hostile, including stations. Defends the sector after that, unless there's another order",
                order: FleetOrder::Clear(position.clone()),
            },
            FleetChoice {
                icon: self.icons.ship_modules[&SHIELD_GENERATOR],
                name: "Defend Sector",
                description: "Stays at this position, and attacks everything hostile inside the sector",
                order: FleetOrder::Defend(position.clone()),
            },
        ]
    }

    /// Returns None if there's nothing hostile.
    pub fn attack(&self, menu: &OpenedContextMenu) -> Option<FleetChoice> {
        let target = self.get(menu)?;
        let (name, id, owner) = if let Some(ship) = target.ship {
            ("Attack Target", ship.id().into(), target.owner?)
        } else {
            let (_, station, owner) = self.station_of(&target)?;
            let name = match target.station {
                Some(_) => "Attack Target",
                None => "Bombard Planet",
            };
            (name, station.id.into(), owner)
        };
        self.is_enemy(owner).then_some(FleetChoice {
            icon: self.icons.attack,
            name,
            description: "Everyone goes after this target, and doesn't stop until it's destroyed",
            order: FleetOrder::Attack(id),
        })
    }

    fn is_enemy(&self, owner: &Owner) -> bool {
        self.wars
            .are_enemies(self.faction.faction_id, owner.faction_id)
    }

    /// Returns None if there's nobody who could be escorted.
    pub fn escort(&self, menu: &OpenedContextMenu) -> Option<FleetChoice> {
        let target = self.get(menu)?;
        let ship = target
            .ship
            .filter(|_| !target.owner.is_some_and(|x| self.is_enemy(x)))?;
        Some(FleetChoice {
            icon: self.icons.follow,
            name: "Escort Ship",
            description: "Follows this ship, and attacks all enemy ships close to it",
            order: FleetOrder::Escort(ship.id()),
        })
    }

    fn id_of(&self, target: &TargetComponentsItem) -> Option<PersistentEntityId> {
        let asteroid = target.asteroid.map(|x| x.id().into());
        let cargo_crate = target.cargo_crate.map(|x| x.id().into());
        let celestial = target.celestial.map(|x| x.id.into());
        let gate = target.gate.map(|x| x.id().into());
        let generator = target
            .generator
            .and_then(|x| self.sector(x.sector()))
            .map(|(sector, _)| PersistentEntityId::Generator(sector.coordinate));
        let ship = target.ship.map(|x| x.id().into());
        let station = target.station.map(|x| x.id.into());
        let wreck = target.wreck.map(|x| x.id().into());
        asteroid
            .or(cargo_crate)
            .or(celestial)
            .or(gate)
            .or(generator)
            .or(ship)
            .or(station)
            .or(wreck)
    }

    /// Everything else that makes sense in here. Our ships might not be able to do that, though.
    pub fn other_orders(&self, menu: &OpenedContextMenu) -> Vec<Order> {
        let Some(target) = self.get(menu) else {
            return Vec::new();
        };

        let icons = &self.icons;
        let mut orders = Vec::new();
        if let Some(ship) = target.ship {
            // Only offered for enemies, everyone else gets ignored by our ships
            let task = RequestedTask::Attack {
                target: ship.id().into(),
            };
            orders.push(Order::new(icons.attack, "Attack Target", task));
            let task = RequestedTask::Follow { target: ship.id() };
            orders.push(Order::new(icons.follow, "Follow Target", task));
        }
        if let Some(asteroid) = target.asteroid {
            let task = RequestedTask::MineAsteroid {
                target: asteroid.id(),
            };
            orders.push(Order::new(self.icon(&target), "Mine Asteroid", task));
        }
        if let (Some(celestial), Some(gas_giant)) = (target.celestial, target.gas_giant) {
            for gas in gas_giant.resources.iter().copied() {
                let name = format!("Harvest {}", self.items[gas].name);
                let task = RequestedTask::HarvestGas {
                    target: celestial.id,
                    gas,
                };
                orders.push(Order::new(icons.items[&gas], name, task));
            }
        }
        if let Some(exit) = target.gate_exit
            && !target.is_closed
            && let Ok(exit) = self.positions.get(exit.gate().into())
            && let Some((sector, name)) = self.sector(exit.sector)
        {
            let task = RequestedTask::MoveToSector {
                sector: sector.coordinate,
            };
            orders.push(Order::new(icons.gate, format!("Travel to {name}"), task));
        }
        if let Some((entity, station, _)) = self.station_of(&target) {
            let name = match target.station {
                Some(_) => "Attack Target",
                None => "Bombard Planet",
            };
            let task = RequestedTask::Attack {
                target: station.id.into(),
            };
            orders.push(Order::new(icons.attack, name, task));

            // There's nowhere to land before the first spaceport is finished
            if self.docking_bays.contains(entity) || target.station.is_some() {
                let task = RequestedTask::DockAtEntity {
                    target: station.id.into(),
                };
                orders.push(Order::new(icons.dock_at, "Dock", task));
            }

            // Only offered if there's a shipyard, and if any of our ships are damaged
            let task = RequestedTask::Repair { target: station.id };
            orders.push(Order::new(icons.repair, "Repair", task));

            let construction_site = station.construction_site;
            let construction_site =
                construction_site.and_then(|x| self.construction_sites.get(x.into()).ok());
            if let Some(construction_site) = construction_site.filter(|x| x.needs_ships()) {
                let task = RequestedTask::Construct {
                    target: construction_site.id,
                };
                orders.push(Order::new(icons.construct, "Construct", task));
            }
        }
        orders
    }
}
