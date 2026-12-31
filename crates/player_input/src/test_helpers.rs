//! A small universe in which players are able to click on everything.

use crate::entity_selection::mouse_cursor::SectorsOnMap;
use crate::{EntityIsSelected, MouseCursor, PlayerInputPlugin, Selection, WaypointHandles};
use bevy::asset::{AssetApp, AssetPlugin};
use bevy::ecs::system::RunSystemOnce;
use bevy::gizmos::GizmoAsset;
use bevy::input::mouse::MouseButtonInput;
use bevy::input::{ButtonState, InputPlugin};
use bevy::prelude::{
    App, AppExtStates, Entity, GlobalTransform, InheritedVisibility, Messages, MouseButton, Mut,
    NextState, Vec2,
};
use bevy::state::state::FreelyMutableState;
use common::components::task_kind::TaskKind;
use common::components::task_queue::TaskQueue;
use common::components::{LocalPlayerFaction, Sector, Ship};
use common::session_data::ship_configs::MOCK_TRANSPORT_SHIP_CONFIG_ID;
use common::session_data::{FleetId, Fleets};
use common::simulation_time::SimulationTimestamp;
use common::states::MouseCursorOverUiState;
use common::types::behavior_builder::BehaviorBuilder;
use common::types::map_layout::MapLayout;
use common::types::persistent_entity_id::{
    ComponentWithPersistentId, NextPersistentIds, PersistentFactionId, PersistentShipId,
};
use common::types::sector_size::SectorSize;
use common::types::ship_role::ShipRole;
use hexx::Hex;
use persistence::data::ShipBehaviorSaveData;
use player_commands::{IssuedPlayerCommand, PlayerCommand, PlayerCommandsPlugin};
use ship_ai::ShipAiPlugin;
use simulation::plugin::SimulationPlugin;
use test_utils::test_app::TestApp;

pub use test_utils::helpers::*;

pub const LEFT: MouseButton = MouseButton::Left;
pub const RIGHT: MouseButton = MouseButton::Right;
/// There's no way to get there.
pub const ISOLATED_SECTOR: Hex = Hex::new(0, 5);
/// Covers all hexagons around it, at least in part.
pub const LARGE_SECTOR: Hex = Hex::new(-5, 0);
pub const NOWHERE: Hex = Hex::new(20, 20);

/// Two of our ships and one of somebody else are inside the left sector, which is connected to the right one.
/// Everything is selected.
pub struct Universe {
    pub app: App,
    pub ships: [Entity; 2],
    pub other_ship: Entity,
}

impl Universe {
    pub fn new() -> Self {
        let faction_id = PersistentFactionId::next();
        let mut universe = TestApp::default()
            .with_one_tick_per_update()
            .with_setup(move |app| {
                app.add_plugins((AssetPlugin::default(), InputPlugin));
                app.init_asset::<GizmoAsset>();
                app.add_plugins((SimulationPlugin, ShipAiPlugin, PlayerCommandsPlugin));
                app.add_plugins(PlayerInputPlugin);
                app.insert_state(MouseCursorOverUiState::NotOverUI);
                app.insert_resource(LocalPlayerFaction { faction_id });
            });
        for sector in [LEFT_SECTOR, RIGHT_SECTOR, ISOLATED_SECTOR] {
            universe.sectors.add(sector);
        }
        (universe.sectors.add(LARGE_SECTOR)).with_size(SectorSize::LARGEST);
        universe
            .gate_pairs
            .add(left(400.0, 0.0), right(-400.0, 0.0));
        universe
            .stations
            .add(left(0.0, 300.0), "Station", faction_id)
            .with_basic_modules();
        universe.stations.add(
            left(0.0, -300.0),
            "Other Station",
            PersistentFactionId::next(),
        );
        for (name, owner) in [
            ("Ship 0", faction_id),
            ("Ship 1", faction_id),
            ("Other Ship", PersistentFactionId::next()),
        ] {
            universe.ships.add(
                MOCK_TRANSPORT_SHIP_CONFIG_ID,
                left(0.0, 0.0),
                0.0,
                name,
                ShipBehaviorSaveData::HoldPosition,
                owner,
            );
        }

        let mut app = universe.build();
        let ships = ["Ship 0", "Ship 1"].map(|x| find_by_name(&mut app, x));
        let other_ship = find_by_name(&mut app, "Other Ship");
        let mut universe = Self {
            app,
            ships,
            other_ship,
        };
        for ship in [ships[0], ships[1], other_ship] {
            universe.select(ship);
        }
        universe
    }

    /// The first ship is on its way to these positions within its sector.
    pub fn with_waypoints<const N: usize>(waypoints: [Vec2; N]) -> Self {
        let mut universe = Self::new();
        for x in waypoints {
            universe.add_waypoint(universe.ships[0], x);
        }
        universe.app.update();
        universe
    }

    pub fn add_waypoint(&mut self, ship: Entity, position: Vec2) {
        let task = move_to(sector_of(&self.app, ship), position);
        enqueue(&mut self.app, ship, [task.into()]);
    }

    pub fn select(&mut self, ship: Entity) {
        let mut ship = self.app.world_mut().entity_mut(ship);
        ship.insert(EntityIsSelected {});
    }

    pub fn deselect(&mut self, ship: Entity) {
        let mut ship = self.app.world_mut().entity_mut(ship);
        ship.remove::<EntityIsSelected>();
    }

    pub fn is_selected(&self, ship: Entity) -> bool {
        self.app.world().get::<EntityIsSelected>(ship).is_some()
    }

    /// The ships don't check whether they are able to fight.
    pub fn create_fleet<const N: usize>(&mut self, ships: [Entity; N]) -> FleetId {
        let world = self.app.world_mut();
        let owner = world.resource::<LocalPlayerFaction>().faction_id;
        let fleet = world.resource_scope(|world, mut fleets: Mut<Fleets>| {
            let mut next_ids = world.resource_mut::<NextPersistentIds>();
            fleets.create(owner, "Fleet".to_string(), &mut next_ids)
        });
        for ship in ships {
            let mut commands = world.commands();
            BehaviorBuilder::from(ShipRole::Fleet(fleet))
                .build_and_replace_component(commands.entity(ship), SimulationTimestamp::MIN);
        }
        world.flush();
        fleet
    }

    pub fn select_fleet(&mut self, fleet: FleetId) {
        let world = self.app.world_mut();
        let select = move |mut selection: Selection| selection.replace_with_fleet(fleet);
        world.run_system_once(select).unwrap();
        self.app.update();
    }

    /// Makes it possible to click on something. Usually that's up to the graphics.
    pub fn show(&mut self, entity: Entity, position: Vec2, z_layer: f32) {
        let center = self.center_of(sector_of(&self.app, entity));
        self.app.world_mut().entity_mut(entity).insert((
            GlobalTransform::from_translation((center + position).extend(z_layer)),
            InheritedVisibility::VISIBLE,
        ));
    }

    /// Everything is a bit easier to understand if the position on the screen is the same as the one within the sector.
    pub fn point_at(&mut self, sector: Hex, position: Vec2) {
        let world = self.app.world_mut();
        let layout = world.resource::<MapLayout>();
        let world_space = layout.to_global_position(sector.into()) + position;
        let sector_space = world
            .run_system_once(move |sectors: SectorsOnMap| sectors.at(world_space))
            .unwrap();
        self.app.insert_resource(MouseCursor {
            screen_space: Some(position),
            world_space: Some(world_space),
            sector_space,
        });
        self.app.update();
    }

    pub fn set_button(&mut self, button: MouseButton, state: ButtonState) {
        self.app.world_mut().write_message(MouseButtonInput {
            button,
            state,
            window: Entity::PLACEHOLDER,
        });
        self.app.update();
    }

    pub fn press(&mut self, button: MouseButton) {
        self.set_button(button, ButtonState::Pressed);
    }

    /// It takes one more tick until the simulation knows about it.
    pub fn release(&mut self, button: MouseButton) {
        self.set_button(button, ButtonState::Released);
    }

    pub fn click(&mut self, button: MouseButton) {
        self.press(button);
        self.release(button);
        self.app.update();
    }

    /// The waypoints inside the queue of the ship, relative to the center of the left sector.
    pub fn waypoints(&self, ship: Entity) -> Vec<Vec2> {
        let tasks = get::<TaskQueue>(&self.app, ship).kinds();
        let positions = tasks.filter_map(|x| match x {
            TaskKind::MoveToPosition { data } => Some(data.sector_position),
            _ => None,
        });
        positions
            .map(|x| self.center_of(x.sector.into()) + x.local_position)
            .collect()
    }

    /// Removes everything that belongs to the handle at this position.
    pub fn remove_waypoints(&mut self, position: Vec2) {
        let mut handles = self.app.world_mut().resource_mut::<WaypointHandles>();
        let waypoints = handles.below(position).unwrap().clone();
        handles.remove(waypoints);
        self.app.update();
    }

    pub fn id_of(&self, ship: Entity) -> PersistentShipId {
        get::<Ship>(&self.app, ship).id()
    }

    pub fn center_of(&self, sector: Entity) -> Vec2 {
        get::<Sector>(&self.app, sector).world_pos
    }

    pub fn handles(&self) -> Vec<Vec2> {
        let handles = self.app.world().resource::<WaypointHandles>();
        handles.iter().map(|x| x.position).collect()
    }

    pub fn set_state(&mut self, state: impl FreelyMutableState) {
        let mut next_state = self.app.world_mut().resource_mut::<NextState<_>>();
        next_state.set(state);
        self.app.update();
    }

    /// Everything the player has told the simulation since the last time somebody asked.
    pub fn commands(&mut self) -> Vec<PlayerCommand> {
        let world = self.app.world_mut();
        let mut messages = world.resource_mut::<Messages<IssuedPlayerCommand>>();
        messages.drain().map(|x| x.command).collect()
    }
}
