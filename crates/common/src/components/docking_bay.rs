use crate::commands::SendSignalCommand;
use crate::components::DockingCapacity;
use crate::components::interaction_queue::InteractionQueueResult;
use crate::types::entity_wrappers::ShipEntity;
use bevy::platform::collections::HashSet;
use bevy::prelude::{Component, MessageWriter};
use std::collections::VecDeque;

/// An entity with a [DockingBay] allows ships to dock at it.
///
/// # Remarks
/// Ships may have [DockingBay]s, but make sure that they only accept smaller ships
/// ...unless you want to create a black hole of sorts.
/// TODO: Ships docked in ships which are docked cause some weirdness when undocking.
#[derive(Component)]
pub struct DockingBay {
    /// A queue for docking.
    dock_queue: VecDeque<ShipEntity>,
    /// A queue for undocking. Undocking has a higher priority than docking in order to make room.
    undock_queue: VecDeque<ShipEntity>,
    /// Only this many ships may dock/undock at once
    pub simultaneous_inbound_and_outbound_capacity: u32,
    /// What the [upgrades](crate::sector_upgrades::SectorUpgrades) of the sector add to that, in percent.
    bonus: u32,
    /// How many ships may be docked at once.
    pub capacity: u32,
    /// All ships which currently hold a slot to dock.
    inbound_ships: HashSet<ShipEntity>,
    /// All ships which currently hold a slot to undock.
    outbound_ships: HashSet<ShipEntity>,
    /// The ships which are currently docked here.
    docked: HashSet<ShipEntity>,
}

impl DockingBay {
    pub fn new(capacity: u32, simultaneous_inbound_and_outbound_capacity: u32) -> Self {
        Self {
            capacity,
            simultaneous_inbound_and_outbound_capacity,
            bonus: 0,
            dock_queue: Default::default(),
            undock_queue: Default::default(),
            inbound_ships: Default::default(),
            outbound_ships: Default::default(),
            docked: Default::default(),
        }
    }

    /// The ships which are currently docked here.
    #[inline]
    pub fn docked(&self) -> &HashSet<ShipEntity> {
        &self.docked
    }

    /// The ships which are waiting to dock, starting with the next one.
    pub fn dock_queue(&self) -> impl Iterator<Item = &ShipEntity> {
        self.dock_queue.iter()
    }

    /// The ships which are waiting to undock, starting with the next one.
    pub fn undock_queue(&self) -> impl Iterator<Item = &ShipEntity> {
        self.undock_queue.iter()
    }

    /// All ships which currently hold a slot to dock.
    pub fn inbound_ships(&self) -> &HashSet<ShipEntity> {
        &self.inbound_ships
    }

    /// All ships which currently hold a slot to undock.
    pub fn outbound_ships(&self) -> &HashSet<ShipEntity> {
        &self.outbound_ships
    }

    /// Restores the state of all ships which don't already count as docked. Only meant to be used when loading a saved universe.
    pub fn restore_queues(
        &mut self,
        dock_queue: impl IntoIterator<Item = ShipEntity>,
        undock_queue: impl IntoIterator<Item = ShipEntity>,
        inbound_ships: impl IntoIterator<Item = ShipEntity>,
        outbound_ships: impl IntoIterator<Item = ShipEntity>,
    ) {
        self.dock_queue = dock_queue.into_iter().collect();
        self.undock_queue = undock_queue.into_iter().collect();
        self.inbound_ships = inbound_ships.into_iter().collect();
        self.outbound_ships = outbound_ships.into_iter().collect();
    }

    /// Adds a ship that has already been docked. Only meant to be used when loading a saved universe.
    pub fn restore_docked_ship(&mut self, ship: ShipEntity) {
        self.docked.insert(ship);
    }

    #[inline]
    pub fn can_support_more_inbound_or_outbound_ships(&self) -> bool {
        self.slots() > (self.inbound_ships.len() + self.outbound_ships.len()) as u32
    }

    /// How many ships may dock or undock at once, including what's added by upgrades.
    pub fn slots(&self) -> u32 {
        self.simultaneous_inbound_and_outbound_capacity * (100 + self.bonus) / 100
    }

    /// In percent. If there's more room now, this lets waiting ships know. Everyone who already has a slot gets to keep it.
    pub fn set_bonus(&mut self, bonus: u32, event_writer: &mut MessageWriter<SendSignalCommand>) {
        self.bonus = bonus;
        self.notify_next_ships_in_queue(event_writer);
    }

    pub fn bonus(&self) -> u32 {
        self.bonus
    }

    /// Inbound ships have already been promised a spot, so these need to be counted as well.
    pub fn has_capacity_for_more_ships(&self) -> bool {
        self.capacity > (self.docked.len() + self.inbound_ships.len()) as u32
    }

    /// Attempts to start docking.
    pub fn try_dock(&mut self, requester: ShipEntity) -> InteractionQueueResult {
        if self.can_support_more_inbound_or_outbound_ships() && self.has_capacity_for_more_ships() {
            self.inbound_ships.insert(requester);
            InteractionQueueResult::ProceedImmediately
        } else {
            self.dock_queue.push_back(requester);
            InteractionQueueResult::EnteredQueuePleaseAddAwaitingSignalToQueue
        }
    }

    /// Attempts to start undocking.
    pub fn try_undock(&mut self, requester: ShipEntity) -> InteractionQueueResult {
        if self.can_support_more_inbound_or_outbound_ships() {
            self.outbound_ships.insert(requester);
            InteractionQueueResult::ProceedImmediately
        } else {
            self.undock_queue.push_back(requester);
            InteractionQueueResult::EnteredQueuePleaseAddAwaitingSignalToQueue
        }
    }

    /// Adds the ship to this docking bay and frees up the interaction slot.
    /// Also notifies the next waiting entities within the queue, if there are any.
    pub fn finish_docking(
        &mut self,
        ship: ShipEntity,
        event_writer: &mut MessageWriter<SendSignalCommand>,
    ) {
        self.inbound_ships.remove(&ship);
        self.docked.insert(ship);
        self.notify_next_ships_in_queue(event_writer);
    }

    /// Removes this ship from the list of docked ships.
    pub fn start_undocking(&mut self, entity: ShipEntity) {
        self.docked.remove(&entity);
    }

    /// Makes room for the next ship after a docked one has been destroyed.
    pub fn remove_docked_ship(
        &mut self,
        ship: ShipEntity,
        event_writer: &mut MessageWriter<SendSignalCommand>,
    ) {
        self.docked.remove(&ship);
        self.notify_next_ships_in_queue(event_writer);
    }

    /// Frees up the interaction slot, then notifies the next waiting entities within the queue, if there are any.
    pub fn finish_undocking(
        &mut self,
        ship: ShipEntity,
        event_writer: &mut MessageWriter<SendSignalCommand>,
    ) {
        self.outbound_ships.remove(&ship);
        self.notify_next_ships_in_queue(event_writer);
    }

    /// Makes the ship leave all queues and frees up its interaction slot, if it has already received one.
    ///
    /// Needs to be called whenever a ship which requested access changes its mind.
    pub fn cancel_access(
        &mut self,
        ship: ShipEntity,
        event_writer: &mut MessageWriter<SendSignalCommand>,
    ) {
        self.dock_queue.retain(|x| x != &ship);
        self.undock_queue.retain(|x| x != &ship);
        self.inbound_ships.remove(&ship);
        self.outbound_ships.remove(&ship);
        self.notify_next_ships_in_queue(event_writer);
    }

    /// Changes how many ships are able to use this at once, and lets waiting ships know in case there's more room for them now.
    pub fn set_capacity(
        &mut self,
        capacity: DockingCapacity,
        event_writer: &mut MessageWriter<SendSignalCommand>,
    ) {
        self.capacity = capacity.ships;
        self.simultaneous_inbound_and_outbound_capacity = capacity.simultaneous_interactions;
        self.notify_next_ships_in_queue(event_writer);
    }

    fn notify_next_ships_in_queue(&mut self, event_writer: &mut MessageWriter<SendSignalCommand>) {
        while self.can_support_more_inbound_or_outbound_ships() {
            let next = if let Some(next) = self.undock_queue.pop_front() {
                self.outbound_ships.insert(next);
                next
            } else if self.has_capacity_for_more_ships()
                && let Some(next) = self.dock_queue.pop_front()
            {
                self.inbound_ships.insert(next);
                next
            } else {
                return;
            };

            event_writer.write(SendSignalCommand { entity: next });
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use bevy::app::App;
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::{Entity, Messages};

    fn ship(id: u32) -> ShipEntity {
        Entity::from_raw_u32(id).unwrap().into()
    }

    /// Runs the test function and returns all ships which received a signal.
    fn run(
        mut bay: DockingBay,
        test: impl Fn(&mut DockingBay, &mut MessageWriter<SendSignalCommand>) + Send + Sync + 'static,
    ) -> Vec<ShipEntity> {
        let mut app = App::new();
        app.add_message::<SendSignalCommand>();
        app.world_mut()
            .run_system_once(move |mut writer: MessageWriter<SendSignalCommand>| {
                test(&mut bay, &mut writer)
            })
            .unwrap();

        app.world_mut()
            .resource_mut::<Messages<SendSignalCommand>>()
            .drain()
            .map(|x| x.entity)
            .collect()
    }

    #[test]
    fn one_free_slot_only_admits_one_ship() {
        let signals = run(DockingBay::new(10, 1), |bay, writer| {
            bay.docked.insert(ship(2));
            assert_eq!(
                InteractionQueueResult::ProceedImmediately,
                bay.try_dock(ship(1))
            );
            bay.try_undock(ship(2));
            bay.try_dock(ship(3));
            bay.finish_docking(ship(1), writer);
        });

        assert_eq!(vec![ship(2)], signals);
    }

    #[test]
    fn inbound_ships_count_towards_capacity() {
        let mut bay = DockingBay::new(1, 4);
        assert_eq!(
            InteractionQueueResult::ProceedImmediately,
            bay.try_dock(ship(1))
        );
        assert_eq!(
            InteractionQueueResult::EnteredQueuePleaseAddAwaitingSignalToQueue,
            bay.try_dock(ship(2))
        );
    }

    #[test]
    fn cancelling_access_hands_the_slot_to_the_next_ship() {
        let signals = run(DockingBay::new(10, 1), |bay, writer| {
            bay.try_dock(ship(1));
            bay.try_dock(ship(2));
            bay.try_dock(ship(3));
            bay.cancel_access(ship(2), writer);
            bay.cancel_access(ship(1), writer);
        });

        assert_eq!(vec![ship(3)], signals);
    }

    #[test]
    fn additional_capacity_is_used_right_away() {
        let signals = run(DockingBay::new(2, 1), |bay, writer| {
            for i in 1..=5 {
                bay.try_dock(ship(i));
            }
            bay.set_capacity(
                DockingCapacity {
                    ships: 3,
                    simultaneous_interactions: 10,
                },
                writer,
            );
        });

        assert_eq!(vec![ship(2), ship(3)], signals, "There's no room for more");
    }
}
