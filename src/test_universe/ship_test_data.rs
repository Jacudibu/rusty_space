use crate::settings::Settings;
use crate::test_universe::coordinates::CENTER;
use bevy::prelude::Vec2;
use common::session_data::StartingTemplates;
use common::types::local_hex_position::LocalHexPosition;
use common::types::persistent_entity_id::PersistentFactionId;
use game_data::{CRYSTAL_ORE_ITEM_ID, HYDROGEN_ITEM_ID, IRON_ORE_ITEM_ID};
use persistence::data::{
    AutoMineStateSaveData, SaveDataCollection, ShipBehaviorSaveData, ShipSaveData,
};
use universe_builder::ship_builder::ShipBuilder;

pub fn create_test_data(
    player_faction: PersistentFactionId,
    settings: &Settings,
) -> SaveDataCollection<ShipSaveData> {
    let templates = StartingTemplates::of(player_faction);
    let mut builder = ShipBuilder::default();

    let rotation_factor = (std::f32::consts::PI * 2.0) / settings.trade_ships as f32;
    for i in 0..settings.trade_ships {
        builder.add(
            templates.transporter,
            LocalHexPosition::new(CENTER, Vec2::ZERO),
            rotation_factor * (i as f32),
            format!("Trade Ship {i}"),
            ShipBehaviorSaveData::AutoTrade,
            player_faction,
        );
    }

    let rotation_factor = (std::f32::consts::PI * 2.0) / settings.mining_ships as f32;
    for i in 0..settings.mining_ships {
        builder.add(
            templates.miner,
            LocalHexPosition::new(CENTER, Vec2::ZERO),
            rotation_factor * (i as f32),
            format!("Iron Mining Ship {i}"),
            ShipBehaviorSaveData::AutoMine {
                mined_ore: IRON_ORE_ITEM_ID,
                state: AutoMineStateSaveData::Mining,
            },
            player_faction,
        );
        builder.add(
            templates.miner,
            LocalHexPosition::new(CENTER, Vec2::ZERO),
            rotation_factor * (i as f32),
            format!("Crystal Mining Ship {i}"),
            ShipBehaviorSaveData::AutoMine {
                mined_ore: CRYSTAL_ORE_ITEM_ID,
                state: AutoMineStateSaveData::Mining,
            },
            player_faction,
        );
    }

    let rotation_factor = (std::f32::consts::PI * 2.0) / settings.harvesting_ships as f32;
    for i in 0..settings.harvesting_ships {
        builder.add(
            templates.harvester,
            LocalHexPosition::new(CENTER, Vec2::ZERO),
            rotation_factor * (i as f32),
            format!("Harvesting Ship {i}"),
            ShipBehaviorSaveData::AutoHarvest {
                harvested_gas: HYDROGEN_ITEM_ID,
                state: AutoMineStateSaveData::Mining,
            },
            player_faction,
        );
    }

    let rotation_factor = (std::f32::consts::PI * 2.0) / settings.construction_ships as f32;
    for i in 0..settings.construction_ships {
        builder.add(
            templates.builder,
            LocalHexPosition::new(CENTER, Vec2::ZERO),
            rotation_factor * (i as f32),
            format!("Construction Ship {i}"),
            ShipBehaviorSaveData::AutoConstruct,
            player_faction,
        );
    }

    builder.build()
}
