use bevy::log::error;
use bevy::prelude::{MessageReader, Query};
use common::commands::ChangeStationIconCommand;
use common::components::StationIcon;

pub(crate) fn change_station_icons(
    mut messages: MessageReader<ChangeStationIconCommand>,
    mut stations: Query<&mut StationIcon>,
) {
    for message in messages.read() {
        match stations.get_mut(message.station.into()) {
            Ok(mut icon) => *icon = message.icon.clone(),
            Err(_) => error!("{:?} doesn't have any icon!", message.station),
        }
    }
}
