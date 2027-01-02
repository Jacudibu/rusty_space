use crate::overview::ClustersOnMap;
use crate::production_rates::{ProductionRates, speed_of_station};
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Entity, Name, Query, Res, Vec2};
use common::components::production_facility::ProductionFacility;
use common::components::shipyard::Shipyard;
use common::components::{
    Generator, InSector, LocalPlayerFaction, OnPlanet, Owner, Sector, Station, StationExtensions,
    Workforce,
};
use common::energy_demand::EnergyDemand;
use common::producers::LocalConditionsQuery;
use common::sector_upgrades::SectorUpgrades;
use common::types::module_counts::ModuleCounts;
use common::workforce_demand::WorkforceDemand;
use economy::{BuyOrders, SellOrders, TradeOrder};
use game_data::{ENERGY_CELL_ITEM_ID, GameData, ItemId};
use std::collections::BTreeMap;
use std::iter::Sum;

/// Smaller amounts than that are nothing but rounding errors.
const MIN_RATE: f32 = 0.05;

/// What happens with a single item. Rates are per minute, as long as nobody has to wait for anything.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct Flow {
    pub made: f32,
    /// By modules, or by a generator.
    pub used: f32,
    pub used_by_workers: f32,
    /// What's in stock right now, and not promised to anyone yet.
    pub for_sale: u32,
    /// What should be delivered as soon as possible, and isn't on its way yet.
    pub wanted: u32,
}

impl Flow {
    pub fn used_by_all(&self) -> f32 {
        self.used + self.used_by_workers
    }

    /// Exactly 0 if it's next to nothing.
    pub fn balance(&self) -> f32 {
        let balance = self.made - self.used_by_all();
        if balance.abs() < MIN_RATE {
            0.0
        } else {
            balance
        }
    }

    pub fn is_missing(&self) -> bool {
        self.balance() < 0.0 || (self.made == 0.0 && self.wanted > 0)
    }

    /// Whether somebody is still going to wait for it after everything has been sold.
    pub fn has_unmet_demand(&self) -> bool {
        self.wanted > self.for_sale
    }

    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

impl Sum for Flow {
    fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
        iter.fold(Self::default(), |a, b| Self {
            made: a.made + b.made,
            used: a.used + b.used,
            used_by_workers: a.used_by_workers + b.used_by_workers,
            for_sale: a.for_sale.saturating_add(b.for_sale),
            wanted: a.wanted.saturating_add(b.wanted),
        })
    }
}

/// A station, a colony or a generator of the player.
pub struct Building {
    /// What gets selected with a click. That's the planet of a colony.
    pub entity: Entity,
    pub name: String,
    pub is_generator: bool,
    pub sector: Entity,
    flows: BTreeMap<ItemId, Flow>,
}

impl Building {
    /// None if it has nothing to do with this item.
    pub fn flow(&self, item: &ItemId) -> Option<&Flow> {
        self.flows.get(item).filter(|x| !x.is_empty())
    }

    pub fn items(&self) -> impl Iterator<Item = ItemId> {
        let flows = self.flows.iter().filter(|(_, x)| !x.is_empty());
        flows.map(|(item, _)| *item)
    }

    fn flow_mut(&mut self, item: ItemId) -> &mut Flow {
        self.flows.entry(item).or_default()
    }

    fn add_orders(&mut self, buys: Option<&BuyOrders>, sells: Option<&SellOrders>) {
        for (item, order) in buys.iter().flat_map(|x| x.orders()) {
            self.flow_mut(*item).wanted += order.amount;
        }
        for (item, order) in sells.iter().flat_map(|x| x.orders()) {
            self.flow_mut(*item).for_sale += order.amount;
        }
    }
}

/// A sector in which the player has at least one building.
pub struct OurSector {
    pub entity: Entity,
    pub name: String,
    pub cluster: String,
    pub position: Vec2,
}

/// Everything the player owns that makes or needs something.
#[derive(Default)]
pub struct OurEconomy {
    /// Sorted by name.
    pub buildings: Vec<Building>,
    /// Sorted by name.
    pub sectors: Vec<OurSector>,
}

/// Figures out what [OurEconomy] looks like right now.
#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
pub struct EconomyQuery<'w, 's> {
    data: GameData<'w>,
    workforce_demand: WorkforceDemand<'w>,
    energy_demand: EnergyDemand<'w, 's>,
    upgrades: SectorUpgrades<'w, 's>,
    faction: Res<'w, LocalPlayerFaction>,
    clusters: Res<'w, ClustersOnMap>,
    stations: Query<
        'w,
        's,
        (
            Entity,
            &'static Name,
            &'static Station,
            &'static Owner,
            &'static InSector<Station>,
            &'static StationExtensions,
            Option<&'static ProductionFacility>,
            Option<&'static Shipyard>,
            &'static Workforce,
            LocalConditionsQuery,
            Option<&'static OnPlanet>,
        ),
    >,
    generators: Query<
        'w,
        's,
        (
            Entity,
            &'static Generator,
            &'static Owner,
            &'static InSector<Generator>,
        ),
    >,
    /// Construction sites have their own ones.
    orders: Query<'w, 's, (Option<&'static BuyOrders>, Option<&'static SellOrders>)>,
    sectors: Query<'w, 's, (&'static Name, &'static Sector)>,
}

impl EconomyQuery<'_, '_> {
    pub fn collect(&self) -> OurEconomy {
        let mut buildings: Vec<_> = self.stations().chain(self.generators()).collect();
        buildings.sort_by(|a, b| (&a.name, a.entity).cmp(&(&b.name, b.entity)));

        let mut sectors: Vec<_> = buildings.iter().map(|x| x.sector).collect();
        sectors.sort_unstable();
        sectors.dedup();
        let sectors = sectors.into_iter().filter_map(|entity| {
            let (name, sector) = self.sectors.get(entity).ok()?;
            let cluster = self.clusters.names.get(&entity);
            Some(OurSector {
                entity,
                name: name.to_string(),
                cluster: cluster.cloned().unwrap_or_else(|| name.to_string()),
                position: sector.world_pos,
            })
        });
        let mut sectors: Vec<_> = sectors.collect();
        sectors.sort_by(|a, b| a.name.cmp(&b.name));
        OurEconomy { buildings, sectors }
    }

    fn stations(&self) -> impl Iterator<Item = Building> {
        let stations = self.stations.iter();
        let ours = stations.filter(|(_, _, _, owner, ..)| self.faction.owns(owner));
        ours.map(
            |(
                entity,
                name,
                station,
                _,
                sector,
                extensions,
                production,
                shipyard,
                workforce,
                conditions,
                on_planet,
            )| {
                let mut result = Building {
                    entity: on_planet.map_or(entity, |x| x.planet().into()),
                    name: name.to_string(),
                    is_generator: false,
                    sector: sector.sector().into(),
                    flows: BTreeMap::new(),
                };
                let rates = ProductionRates::new(
                    &self.data,
                    &self.workforce_demand.producers,
                    conditions.get(),
                    speed_of_station(&self.upgrades, sector.sector(), Some(workforce)),
                    ModuleCounts::new(extensions, production, shipyard).iter(),
                );
                for (item, amount) in rates.iter_made() {
                    result.flow_mut(item).made += amount;
                }
                for (item, amount) in rates.iter_used() {
                    result.flow_mut(item).used += amount;
                }
                let workers = self.workforce_demand.workers_of(production, shipyard);
                for supply in workers.supplies() {
                    if !workforce.declined_supplies.contains(&supply.item) {
                        let flow = result.flow_mut(supply.item);
                        flow.used_by_workers += supply.units_per_minute() as f32;
                    }
                }

                let construction_site = station.construction_site.map(Entity::from);
                for entity in [Some(entity), construction_site].into_iter().flatten() {
                    if let Ok((buys, sells)) = self.orders.get(entity) {
                        result.add_orders(buys, sells);
                    }
                }
                result
            },
        )
    }

    fn generators(&self) -> impl Iterator<Item = Building> {
        let generators = self.generators.iter();
        let ours = generators.filter(|(_, _, owner, _)| self.faction.owns(owner));
        ours.map(|(entity, generator, _, sector)| {
            let sector = sector.sector();
            let mut result = Building {
                entity,
                name: "Generator".to_string(),
                is_generator: true,
                sector: sector.into(),
                flows: BTreeMap::new(),
            };
            let modules = self.energy_demand.modules_in(sector);
            let cells = self.energy_demand.cells_per_minute(sector);
            result.flow_mut(ENERGY_CELL_ITEM_ID).used += cells as f32;
            let goods = (self.energy_demand).goods_of_all(&generator.upgrades, modules);
            for (item, amount) in goods {
                result.flow_mut(item).used += amount as f32;
            }
            if let Ok((buys, sells)) = self.orders.get(entity) {
                result.add_orders(buys, sells);
            }
            result
        })
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case::enough(10.0, 5.0, 0, 0, false)]
    #[case::exactly_enough(10.0, 10.0, 0, 50, false)]
    #[case::rounding_error(10.0, 10.001, 0, 0, false)]
    #[case::too_little(10.0, 11.0, 500, 0, true)]
    #[case::nobody_makes_it(0.0, 0.0, 0, 50, true)]
    #[case::leftovers(0.0, 0.0, 50, 0, false)]
    fn goods_are_missing_if_more_of_them_should_be_made(
        #[case] made: f32,
        #[case] used: f32,
        #[case] for_sale: u32,
        #[case] wanted: u32,
        #[case] expected: bool,
    ) {
        let flow = Flow {
            made,
            used,
            used_by_workers: 0.0,
            for_sale,
            wanted,
        };
        assert_eq!(expected, flow.is_missing());
    }
}
