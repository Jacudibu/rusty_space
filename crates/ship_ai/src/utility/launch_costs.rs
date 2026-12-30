use bevy::ecs::system::SystemParam;
use bevy::prelude::{Entity, MessageWriter, Query, Res};
use common::components::{ConstructionSite, StationExtensions};
use common::constants::ENERGY_CELLS_PER_LAUNCH;
use common::events::InventoryForProductionChangedEvent;
use economy::Inventory;
use game_data::{ENERGY_CELL_ITEM_ID, ItemManifest};

/// Ships need a couple of energy cells to get away from a planet, which are paid by the colony they've been to.
#[derive(SystemParam)]
pub(crate) struct LaunchCosts<'w, 's> {
    stations: Query<'w, 's, (&'static StationExtensions, &'static mut Inventory)>,
    construction_sites: Query<'w, 's, &'static ConstructionSite>,
    items: Res<'w, ItemManifest>,
    inventory_update_writer: MessageWriter<'w, InventoryForProductionChangedEvent>,
}

impl LaunchCosts<'_, '_> {
    /// Takes the energy cells out of the storage. It's free if this isn't on a planet.
    ///
    /// # Returns
    /// false if there aren't enough of them. Nothing changes in that case.
    pub fn try_pay(&mut self, origin: Entity) -> bool {
        self.change_inventory(origin, |inventory, items| {
            let energy_cells = inventory.get(&ENERGY_CELL_ITEM_ID);
            let available = energy_cells.map_or(0, |x| x.available_including_reserve());
            if available < ENERGY_CELLS_PER_LAUNCH {
                return false;
            }
            inventory.remove_item(ENERGY_CELL_ITEM_ID, ENERGY_CELLS_PER_LAUNCH, items);
            true
        })
    }

    /// Reverts [Self::try_pay] for ships that changed their mind before they were able to leave.
    pub fn refund(&mut self, origin: Entity) {
        self.change_inventory(origin, |inventory, items| {
            inventory.add_item(ENERGY_CELL_ITEM_ID, ENERGY_CELLS_PER_LAUNCH, items);
            true
        });
    }

    fn change_inventory(
        &mut self,
        origin: Entity,
        change: impl FnOnce(&mut Inventory, &ItemManifest) -> bool,
    ) -> bool {
        // Those are on the same planet
        let site = self.construction_sites.get(origin);
        let station = site.map_or(origin, |x| x.station.into());
        let Ok((extensions, mut inventory)) = self.stations.get_mut(station) else {
            return true;
        };
        if !extensions.has_spaceport() {
            return true;
        }

        let has_changed = change(&mut inventory, &self.items);
        if has_changed {
            // They might also be for sale
            self.inventory_update_writer
                .write(InventoryForProductionChangedEvent::new(station));
        }
        has_changed
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::test_helpers::*;
    use bevy::prelude::App;
    use common::components::Station;
    use common::session_data::ship_configs::MOCK_TRANSPORT_SHIP_CONFIG_ID;
    use common::types::entity_wrappers::TypedEntity;
    use common::types::persistent_entity_id::PersistentFactionId;
    use common::types::ship_tasks::{RequestAccess, RequestAccessGoal, Undock};
    use game_data::{ConstructableModuleId, SPACEPORT_ID, STORAGE_MODULE_T0_ID};

    fn energy_cells(app: &App, station: Entity) -> u32 {
        let inventory = get::<Inventory>(app, station);
        inventory.get(&ENERGY_CELL_ITEM_ID).map_or(0, |x| x.current)
    }

    fn set_energy_cells(app: &mut App, station: Entity, amount: u32) {
        app.world_mut()
            .resource_scope(|world, items: bevy::prelude::Mut<ItemManifest>| {
                let mut inventory = world.get_mut::<Inventory>(station).unwrap();
                let current = inventory.get(&ENERGY_CELL_ITEM_ID).map_or(0, |x| x.current);
                inventory.add_item(ENERGY_CELL_ITEM_ID, amount, &items);
                inventory.remove_item(ENERGY_CELL_ITEM_ID, current, &items);
                // It's fine to use this for launches
                inventory.set_reserve(ENERGY_CELL_ITEM_ID, 1_000);
            });
    }

    fn build_spaceport(app: &mut App, station: Entity) {
        let mut station = app.world_mut().entity_mut(station);
        let mut extensions = station.get_mut::<StationExtensions>().unwrap();
        extensions.add_building(SPACEPORT_ID);
    }

    fn leave(app: &mut App, ship: Entity, from: TypedEntity) {
        let goal = RequestAccessGoal::Undocking;
        let request_access = RequestAccess { target: from, goal };
        let undock = Undock {
            from,
            start_position: None,
        };
        execute(app, ship, [request_access.into(), undock.into()]);
        app.update();
    }

    #[test]
    fn launching_from_a_planet_costs_energy_cells() {
        let (mut app, colony, [first, second]) = create_app_with_station();
        dock(&mut app, first, colony);
        dock(&mut app, second, colony);
        build_spaceport(&mut app, colony);
        set_energy_cells(&mut app, colony, ENERGY_CELLS_PER_LAUNCH + 1);

        let from = TypedEntity::Station(colony.into());
        leave(&mut app, first, from);
        assert!(is_executing::<Undock>(&app, first));
        assert_eq!(1, energy_cells(&app, colony));

        // There's not enough left for the other one
        leave(&mut app, second, from);
        app.update();
        assert!(is_executing::<RequestAccess>(&app, second));
        assert_eq!(1, energy_cells(&app, colony));

        set_energy_cells(&mut app, colony, ENERGY_CELLS_PER_LAUNCH);
        app.update();
        assert!(is_executing::<Undock>(&app, second));
        assert_eq!(0, energy_cells(&app, colony));
    }

    #[test]
    fn leaving_a_station_in_space_is_free() {
        let (mut app, station, [ship]) = create_app_with_station();
        dock(&mut app, ship, station);
        set_energy_cells(&mut app, station, 0);
        leave(&mut app, ship, TypedEntity::Station(station.into()));
        assert!(is_executing::<Undock>(&app, ship));
    }

    #[test]
    fn colonies_pay_for_their_construction_sites() {
        let mut universe = create_test_app();
        universe.sectors.add(LEFT_SECTOR);
        let storage = ConstructableModuleId::StorageModule(STORAGE_MODULE_T0_ID);
        universe
            .stations
            .add(left(0.0, 100.0), "Colony", PersistentFactionId::next())
            .with_basic_modules()
            .with_construction_site(vec![storage], 0.0);
        add_ships(&mut universe, MOCK_TRANSPORT_SHIP_CONFIG_ID, 1);
        let mut app = universe.build();
        let colony = find_by_name(&mut app, "Colony");
        let ship = find_by_name(&mut app, "Ship 0");
        let site = get::<Station>(&app, colony).construction_site.unwrap();

        build_spaceport(&mut app, colony);
        set_energy_cells(&mut app, colony, ENERGY_CELLS_PER_LAUNCH);
        leave(&mut app, ship, TypedEntity::ConstructionSite(site));
        assert_eq!(0, energy_cells(&app, colony));
    }

    #[test]
    fn ships_that_stay_get_their_energy_cells_back() {
        let (mut app, colony, [first, second]) = create_app_with_station();
        dock(&mut app, first, colony);
        dock(&mut app, second, colony);
        limit_access_to_one_ship(&mut app, colony);
        build_spaceport(&mut app, colony);
        set_energy_cells(&mut app, colony, 100);
        let from = TypedEntity::Station(colony.into());
        leave(&mut app, first, from);
        leave(&mut app, second, from);
        assert_eq!(
            100 - 2 * ENERGY_CELLS_PER_LAUNCH,
            energy_cells(&app, colony)
        );

        cancel(&mut app, second);
        assert_eq!(100 - ENERGY_CELLS_PER_LAUNCH, energy_cells(&app, colony));
    }
}
