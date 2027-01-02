use crate::commands::SendSignalCommand;
use crate::types::entity_wrappers::ShipEntity;
use bevy::prelude::{Component, MessageWriter};
use std::collections::VecDeque;

/// An entity with an [InteractionQueue] only allow a set amount of other entities to interact with it at once.
/// Once that limit is reached, they'll be queued up and notified for their turn.  
#[derive(Component)]
pub struct InteractionQueue {
    maximum_simultaneous_interactions: u32,
    /// What the [upgrades](crate::sector_upgrades::SectorUpgrades) of the sector add to that, in percent.
    bonus: u32,
    /// Everyone whose turn it is right now, starting with whoever has been here for the longest time.
    interacting_ships: Vec<ShipEntity>,
    waiting_queue: VecDeque<ShipEntity>,
}

#[derive(Debug, Eq, PartialEq)]
pub enum InteractionQueueResult {
    ProceedImmediately,
    EnteredQueuePleaseAddAwaitingSignalToQueue,
}

impl InteractionQueue {
    pub fn new(maximum_simultaneous_interactions: u32) -> Self {
        Self {
            maximum_simultaneous_interactions,
            bonus: 0,
            interacting_ships: Default::default(),
            waiting_queue: Default::default(),
        }
    }

    /// Includes what's added by upgrades.
    pub fn maximum_interactions(&self) -> u32 {
        self.maximum_simultaneous_interactions * (100 + self.bonus) / 100
    }

    pub fn bonus(&self) -> u32 {
        self.bonus
    }

    /// In percent. If there's more room now, this lets waiting ships know. Everyone whose turn it is gets to finish.
    pub fn set_bonus(&mut self, bonus: u32, event_writer: &mut MessageWriter<SendSignalCommand>) {
        self.bonus = bonus;
        self.notify_next_ships(event_writer);
    }

    fn notify_next_ships(&mut self, event_writer: &mut MessageWriter<SendSignalCommand>) {
        while self.has_capacity_for_more_ships()
            && let Some(next) = self.waiting_queue.pop_front()
        {
            self.interacting_ships.push(next);
            event_writer.write(SendSignalCommand { entity: next });
        }
    }

    pub fn currently_interacting(&self) -> u32 {
        self.interacting_ships.len() as u32
    }

    /// The ships whose turn it is right now, starting with whoever has been here for the longest time.
    pub fn interacting_ships(&self) -> impl Iterator<Item = &ShipEntity> {
        self.interacting_ships.iter()
    }

    /// The ships which are waiting for their turn, starting with the next one.
    pub fn waiting_queue(&self) -> impl Iterator<Item = &ShipEntity> {
        self.waiting_queue.iter()
    }

    /// Only meant to be used when loading a saved universe.
    pub fn restore(
        &mut self,
        interacting_ships: impl IntoIterator<Item = ShipEntity>,
        waiting_queue: impl IntoIterator<Item = ShipEntity>,
    ) {
        self.interacting_ships = interacting_ships.into_iter().collect();
        self.waiting_queue = waiting_queue.into_iter().collect();
    }

    /// Attempts to start an interaction.
    ///
    /// # Returns
    /// - **Ok** - The entity may interact immediately.
    /// - **Err** - We are currently at capacity, the entity has been added to the queue and will receive a signal once it may proceed.
    pub fn try_start_interaction(&mut self, requester: ShipEntity) -> InteractionQueueResult {
        if self.has_capacity_for_more_ships() {
            self.interacting_ships.push(requester);
            InteractionQueueResult::ProceedImmediately
        } else {
            self.waiting_queue.push_back(requester);
            InteractionQueueResult::EnteredQueuePleaseAddAwaitingSignalToQueue
        }
    }

    /// Frees up the spot of this ship, then notifies the next waiting entity within the queue, if there are any.
    ///
    /// Needs to be called whenever something stops interacting with the respective object!
    pub fn finish_interaction(
        &mut self,
        ship: ShipEntity,
        event_writer: &mut MessageWriter<SendSignalCommand>,
    ) {
        let position = self.interacting_ships.iter().position(|x| x == &ship);
        debug_assert!(
            position.is_some(),
            "Finished an interaction which was never started!"
        );
        if let Some(position) = position {
            self.interacting_ships.remove(position);
        }

        self.notify_next_ships(event_writer);
    }

    /// Makes the entity leave the queue, or frees up its spot if it has already received the signal to proceed.
    ///
    /// Needs to be called whenever an [AwaitingSignal] task gets cancelled.
    pub fn cancel_access(
        &mut self,
        entity: ShipEntity,
        event_writer: &mut MessageWriter<SendSignalCommand>,
    ) {
        if let Some(position) = self.waiting_queue.iter().position(|x| x == &entity) {
            self.waiting_queue.remove(position);
        } else {
            self.finish_interaction(entity, event_writer);
        }
    }

    fn has_capacity_for_more_ships(&self) -> bool {
        self.currently_interacting() < self.maximum_interactions()
    }
}

#[cfg(test)]
mod test {
    use crate::commands::SendSignalCommand;
    use crate::components::interaction_queue::{InteractionQueue, InteractionQueueResult};
    use bevy::app::App;
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::{Component, Entity, MessageWriter, Messages};

    use crate::types::entity_wrappers::TypedEntityWrapper;

    // TODO: That's a duplicate from test_utils due to circular dependency shenanigans.
    //       Might need to move structs with logic somewhere else or move the logic elsewhere
    fn mock_entity_id<T: Component>(id: u32) -> TypedEntityWrapper<T> {
        Entity::from_raw_u32(id).unwrap().into()
    }

    #[test]
    fn interacting_below_capacity() {
        let mut queue = InteractionQueue::new(2);
        assert_eq!(
            InteractionQueueResult::ProceedImmediately,
            queue.try_start_interaction(mock_entity_id(1))
        );

        assert_eq!(1, queue.currently_interacting())
    }

    #[test]
    fn interacting_at_and_above_capacity() {
        let mut queue = InteractionQueue::new(2);
        queue.try_start_interaction(mock_entity_id(1));
        queue.try_start_interaction(mock_entity_id(2));

        assert_eq!(
            InteractionQueueResult::EnteredQueuePleaseAddAwaitingSignalToQueue,
            queue.try_start_interaction(mock_entity_id(3))
        );
        assert_eq!(
            InteractionQueueResult::EnteredQueuePleaseAddAwaitingSignalToQueue,
            queue.try_start_interaction(mock_entity_id(4))
        );

        assert_eq!(2, queue.currently_interacting());
        assert_eq!(2, queue.waiting_queue.len());
        assert_eq!(mock_entity_id(3), queue.waiting_queue[0]);
        assert_eq!(mock_entity_id(4), queue.waiting_queue[1]);
    }

    #[test]
    fn interacting_above_capacity_same_frame() {
        let mut queue = InteractionQueue::new(2);
        queue.try_start_interaction(mock_entity_id(1));
        queue.try_start_interaction(mock_entity_id(2));

        let first = mock_entity_id(1);
        let second = mock_entity_id(2);
        let third = mock_entity_id(3);

        assert_eq!(
            InteractionQueueResult::EnteredQueuePleaseAddAwaitingSignalToQueue,
            queue.try_start_interaction(first)
        );
        assert_eq!(
            InteractionQueueResult::EnteredQueuePleaseAddAwaitingSignalToQueue,
            queue.try_start_interaction(second)
        );
        assert_eq!(
            InteractionQueueResult::EnteredQueuePleaseAddAwaitingSignalToQueue,
            queue.try_start_interaction(third)
        );

        assert_eq!(2, queue.currently_interacting());
        assert_eq!(3, queue.waiting_queue.len());

        assert_eq!(first, queue.waiting_queue[0]);
        assert_eq!(second, queue.waiting_queue[1]);
        assert_eq!(third, queue.waiting_queue[2]);
    }

    #[test]
    fn everyone_moves_up_once_a_ship_is_done() {
        let ships = [1, 2, 3, 4, 5].map(mock_entity_id);
        let mut queue = InteractionQueue::new(2);
        for ship in ships {
            queue.try_start_interaction(ship);
        }

        let mut app = App::new();
        app.add_message::<SendSignalCommand>();
        app.world_mut()
            .run_system_once(move |mut writer: MessageWriter<SendSignalCommand>| {
                queue.finish_interaction(ships[0], &mut writer);
                assert_eq!(ships[1..3], queue.interacting_ships);
                assert_eq!(ships[3..], *queue.waiting_queue.make_contiguous());

                // It's still waiting, so there's no spot for anyone else
                queue.cancel_access(ships[3], &mut writer);
                assert_eq!(ships[1..3], queue.interacting_ships);
                assert_eq!(ships[4..], *queue.waiting_queue.make_contiguous());

                // It has already received its signal, but doesn't know about it yet
                queue.cancel_access(ships[2], &mut writer);
                assert_eq!([ships[1], ships[4]], *queue.interacting_ships);
                assert!(queue.waiting_queue.is_empty());
            })
            .unwrap();

        let signals: Vec<_> = app
            .world_mut()
            .resource_mut::<Messages<SendSignalCommand>>()
            .drain()
            .map(|x| x.entity)
            .collect();
        assert_eq!(vec![ships[2], ships[4]], signals);
    }
}
