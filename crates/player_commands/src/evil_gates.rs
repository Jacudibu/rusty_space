//! Everything players can do to an [EvilGate]. They belong to somebody else, but that doesn't matter during development.

use crate::command::{IssuedPlayerCommand, PlayerCommand};
use crate::construction_site_position::{
    ConstructionSitePositionError, ConstructionSitePositions, Obstacle,
};
use crate::execution::{PlayerCommandError, warn_about_ignored_command};
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Commands, Entity, MessageReader, MessageWriter, Name, Query, Res, ResMut};
use common::commands::LaunchInvasionCommand;
use common::components::{
    EvilGate, EvilGateSettings, Faction, Owner, SectorWithCelestials, SelectableEntity,
};
use common::constants;
use common::session_data::{ShipConfigurationManifest, Wars};
use common::simulation_time::SimulationTime;
use common::types::entity_id_map::{EvilGateIdMap, FactionIdMap, SectorIdMap};
use common::types::local_hex_position::LocalHexPosition;
use common::types::persistent_entity_id::{
    NextPersistentIds, PersistentEvilGateId, PersistentFactionId,
};
use entity_spawners::spawn_evil_gate::spawn_evil_gate;
use game_data::{ShipHullManifest, ShipModuleManifest};
use persistence::data::EvilGateSaveData;

/// Finds the faction that owns all evil gates, or creates it if this is the first one.
#[derive(SystemParam)]
pub(crate) struct EvilFaction<'w, 's> {
    gates: Query<'w, 's, (&'static EvilGate, &'static Owner)>,
    faction_ids: ResMut<'w, FactionIdMap>,
    wars: ResMut<'w, Wars>,
    ship_templates: ResMut<'w, ShipConfigurationManifest>,
    ship_hulls: Res<'w, ShipHullManifest>,
    ship_modules: Res<'w, ShipModuleManifest>,
}

impl EvilFaction<'_, '_> {
    fn find_or_create(
        &mut self,
        commands: &mut Commands,
        next_ids: &mut NextPersistentIds,
    ) -> PersistentFactionId {
        if let Some((_, owner)) = self.gates.iter().next() {
            return owner.faction_id;
        }
        let faction_id = next_ids.faction();
        for other in self.faction_ids.id_to_entity().keys() {
            self.wars.start(faction_id, *other);
        }
        let faction = Faction {
            faction_id,
            players: Vec::new(),
            faction_color: constants::colors::EVIL_COLOR,
        };
        let entity = commands.spawn((Name::new("Evil Faction"), faction)).id();
        self.faction_ids.insert(faction_id, entity.into());
        (self.ship_templates).add_evil_ships(faction_id, &self.ship_hulls, &self.ship_modules);
        faction_id
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn place_evil_gates(
    mut commands: Commands,
    mut messages: MessageReader<IssuedPlayerCommand>,
    positions: ConstructionSitePositions,
    sector_ids: Res<SectorIdMap>,
    sectors_with_celestials: Query<&SectorWithCelestials>,
    mut evil_gate_ids: ResMut<EvilGateIdMap>,
    mut evil_faction: EvilFaction,
    mut next_ids: ResMut<NextPersistentIds>,
    simulation_time: Res<SimulationTime>,
) {
    // Neither the gates nor their faction can be found before this system is done
    let mut new_gates = Vec::<LocalHexPosition>::new();
    let mut owner = None;

    for message in messages.read() {
        let PlayerCommand::PlaceEvilGate { position } = &message.command else {
            continue;
        };
        let conflicts: Vec<_> = (new_gates.iter())
            .filter(|x| x.sector == position.sector)
            .map(|x| Obstacle::new(x.local_position, &SelectableEntity::EvilGate))
            .filter(|x| x.is_too_close_to(position.local_position))
            .collect();
        let result = match positions.validate_evil_gate(position) {
            Ok(()) if !conflicts.is_empty() => {
                Err(ConstructionSitePositionError::TooCloseTo(conflicts))
            }
            result => result,
        };
        if let Err(error) = result {
            warn_about_ignored_command(message, PlayerCommandError::InvalidPosition(error));
            continue;
        }

        new_gates.push(position.clone());
        let owner =
            *owner.get_or_insert_with(|| evil_faction.find_or_create(&mut commands, &mut next_ids));
        let data = EvilGateSaveData {
            id: next_ids.evil_gate(),
            owner,
            position: position.clone(),
            orbit: None,
            settings: EvilGateSettings::default(),
            last_spawn: simulation_time.now().into(),
            raiders: None,
        };
        let position = position.to_sector_position(&sector_ids);
        let celestials = sectors_with_celestials.get(position.sector.into()).ok();
        spawn_evil_gate(
            &mut commands,
            &mut evil_gate_ids,
            &data,
            position,
            celestials.map(|x| &x.center_mass),
            &simulation_time,
        );
    }
}

pub(crate) fn change_evil_gates(
    mut messages: MessageReader<IssuedPlayerCommand>,
    evil_gate_ids: Res<EvilGateIdMap>,
    mut gates: Query<&mut EvilGate>,
    mut invasions: MessageWriter<LaunchInvasionCommand>,
) {
    let find = |id: PersistentEvilGateId| {
        let gate = evil_gate_ids.get_entity(&id).copied().map(Entity::from);
        gate.ok_or(PlayerCommandError::EvilGateDoesNotExist(id))
    };
    for message in messages.read() {
        let result = match &message.command {
            PlayerCommand::ChangeEvilGate { gate, settings } => find(*gate).and_then(|gate| {
                if !settings.is_valid() {
                    let interval = settings.spawn_interval;
                    return Err(PlayerCommandError::InvalidSpawnInterval(interval));
                }
                if let Ok(mut gate) = gates.get_mut(gate) {
                    gate.settings = *settings;
                }
                Ok(())
            }),
            PlayerCommand::LaunchInvasion { gate } => find(*gate).map(|gate| {
                invasions.write(LaunchInvasionCommand { gate });
            }),
            _ => Ok(()),
        };
        if let Err(error) = result {
            warn_about_ignored_command(message, error);
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::PlayerCommandsPlugin;
    use bevy::prelude::{App, Color, Vec2, With};
    use common::components::{ConstantOrbit, EvilGateBehavior, Generator};
    use common::types::persistent_entity_id::ComponentWithPersistentId;
    use hexx::Hex;
    use persistence::data::CelestialKindSaveData;
    use rstest::rstest;
    use ship_ai::ShipAiPlugin;
    use simulation::plugin::SimulationPlugin;
    use test_utils::helpers::*;
    use test_utils::test_app::TestApp;
    use universe_builder::celestial_builder::SectorCelestialBuilder;

    /// There's a star in its center.
    const STAR_SECTOR: Hex = Hex::new(0, 2);

    /// The player owns the left sector, the other ones are neutral.
    fn create_app() -> (App, PersistentFactionId) {
        let player = PersistentFactionId::next();
        let mut app = TestApp::default().with_one_tick_per_update();
        app.add_plugins((PlayerCommandsPlugin, ShipAiPlugin, SimulationPlugin));
        app.sectors
            .add(LEFT_SECTOR)
            .with_owner(player)
            .with_energy_cells(100);
        app.sectors
            .add(RIGHT_SECTOR)
            .with_generator_at(Vec2::new(-300.0, 0.0));
        app.sectors
            .add(STAR_SECTOR)
            .with_generator_at(Vec2::new(-300.0, 0.0))
            .with_celestial(SectorCelestialBuilder::new(
                CelestialKindSaveData::Star,
                Vec2::ZERO,
            ));
        let mut app = app.build();
        let faction = app.world_mut().spawn(Faction {
            faction_id: player,
            players: Vec::new(),
            faction_color: Color::WHITE,
        });
        let faction = faction.id().into();
        let mut ids = app.world_mut().resource_mut::<FactionIdMap>();
        ids.insert(player, faction);
        (app, player)
    }

    fn send(
        app: &mut App,
        faction: PersistentFactionId,
        commands: impl IntoIterator<Item = PlayerCommand>,
    ) {
        for command in commands {
            let message = IssuedPlayerCommand { faction, command };
            app.world_mut().write_message(message);
        }
        run_ticks(app, 2);
    }

    fn place(position: LocalHexPosition) -> PlayerCommand {
        PlayerCommand::PlaceEvilGate { position }
    }

    #[test]
    fn evil_gates_are_at_war_with_everybody_else() {
        let (mut app, player) = create_app();
        let positions = [right(0.0, 0.0), right(200.0, 0.0)];
        send(&mut app, player, positions.map(place));
        send(&mut app, player, [place(right(0.0, 200.0))]);

        let world = app.world_mut();
        let mut gates = world.query_filtered::<&Owner, With<EvilGate>>();
        let owners: Vec<_> = gates.iter(world).map(|x| x.faction_id).collect();
        assert_eq!([owners[0]; 3], owners[..]);
        assert!(world.resource::<Wars>().are_enemies(player, owners[0]));
        assert_eq!(2, count::<With<Faction>>(&mut app));
    }

    #[rstest]
    #[case::sector_of_a_player(left(200.0, 0.0))]
    #[case::next_to_the_generator(right(-290.0, 0.0))]
    #[case::outside(right(5000.0, 0.0))]
    #[case::not_a_number(right(f32::NAN, 0.0))]
    #[case::unknown_sector(LocalHexPosition::new(Hex::new(50, 50), Vec2::ZERO))]
    fn evil_gates_need_a_free_place_in_a_neutral_sector(#[case] position: LocalHexPosition) {
        let (mut app, player) = create_app();
        send(&mut app, player, [place(position)]);
        assert_eq!(0, count::<With<EvilGate>>(&mut app));
        assert!(app.world().resource::<Wars>().is_empty());
    }

    #[test]
    fn evil_gates_need_space_between_each_other() {
        let (mut app, player) = create_app();
        send(&mut app, player, [0.0, 10.0].map(|x| place(right(x, 0.0))));
        send(&mut app, player, [place(right(0.0, 10.0))]);
        assert_eq!(1, count::<With<EvilGate>>(&mut app));
    }

    #[test]
    fn evil_gates_orbit_around_stars() {
        let (mut app, player) = create_app();
        let position = LocalHexPosition::new(STAR_SECTOR, Vec2::new(200.0, 0.0));
        send(&mut app, player, [place(position)]);
        let gate = single::<EvilGate>(&mut app);
        let generators = count::<(With<Generator>, With<ConstantOrbit>)>(&mut app);
        assert_eq!(1, generators);
        assert_eq!(200.0, get::<ConstantOrbit>(&app, gate).radius());
    }

    #[test]
    fn settings_can_be_changed_unless_they_are_invalid() {
        let (mut app, player) = create_app();
        send(&mut app, player, [place(right(0.0, 0.0))]);
        let entity = single::<EvilGate>(&mut app);
        let gate = get::<EvilGate>(&app, entity).id();

        let settings = EvilGateSettings {
            spawn_interval: 5,
            behavior: EvilGateBehavior::Attack,
        };
        let changes = [5, 0, u32::MAX].map(|spawn_interval| PlayerCommand::ChangeEvilGate {
            gate,
            settings: EvilGateSettings {
                spawn_interval,
                ..settings
            },
        });
        send(&mut app, player, changes);
        assert_eq!(settings, get::<EvilGate>(&app, entity).settings);
    }

    #[test]
    fn commands_for_unknown_gates_are_ignored() {
        let (mut app, player) = create_app();
        let gate = PersistentEvilGateId::next();
        let settings = EvilGateSettings::default();
        let change = PlayerCommand::ChangeEvilGate { gate, settings };
        send(
            &mut app,
            player,
            [change, PlayerCommand::LaunchInvasion { gate }],
        );
    }
}
