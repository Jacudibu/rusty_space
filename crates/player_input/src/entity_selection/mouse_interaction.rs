use crate::entity_selection::CLICK_TIME;
use bevy::math::Vec2;
use bevy::prelude::{Entity, Resource};
use std::time::Duration;

/// How far the mouse has to move until the player wants to select an area, in logical pixels.
/// Hardly anyone is able to keep their hands completely still during a click.
const MINIMUM_DRAG_DISTANCE: f32 = 3.0;

#[derive(Resource)]
pub(crate) struct MouseInteraction {
    pub(crate) origin: Vec2,
    pub(crate) current: Vec2,
    pub(crate) start: Duration,
    /// Everything that was below the mouse in the beginning. Empty if the player doesn't need to choose one of them.
    pub(crate) below: Vec<Entity>,
    total_travel: f32,
    is_drag: bool,
}

impl MouseInteraction {
    pub(crate) fn new(position: Vec2, start: Duration, below: Vec<Entity>) -> Self {
        Self {
            origin: position,
            current: position,
            start,
            below,
            total_travel: 0.0,
            is_drag: false,
        }
    }

    /// The position is in world space, so moving the camera counts as well.
    pub(crate) fn update(&mut self, new_pos: Vec2, pixel_size: f32) {
        self.total_travel += self.current.distance(new_pos);
        self.current = new_pos;
        // Zooming out doesn't turn it back into a click
        self.is_drag |= self.total_travel > MINIMUM_DRAG_DISTANCE * pixel_size;
    }

    pub(crate) fn counts_as_click(&self, current_time: Duration) -> bool {
        (current_time - self.start).as_millis() < CLICK_TIME
    }

    pub(crate) fn counts_as_drag(&self) -> bool {
        self.is_drag
    }
}

#[derive(Resource)]
pub(crate) struct LastMouseInteraction {
    pub(crate) counts_as_click: bool,
    pub(crate) click_end: Duration,
}

impl LastMouseInteraction {
    pub(crate) fn from(value: &MouseInteraction, click_end: Duration) -> Self {
        Self {
            counts_as_click: value.counts_as_click(click_end),
            click_end,
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use rstest::rstest;

    /// Otherwise, nobody would be able to click on anything after zooming out.
    #[rstest]
    #[case::normal(1.0)]
    #[case::zoomed_out(10.0)]
    #[case::zoomed_in(0.1)]
    fn drags_depend_on_the_distance_on_the_screen(#[case] pixel_size: f32) {
        let mut interaction = MouseInteraction::new(Vec2::ZERO, Duration::ZERO, Vec::new());
        interaction.update(Vec2::X * 2.0 * pixel_size, pixel_size);
        assert!(!interaction.counts_as_drag());
        interaction.update(Vec2::X * 4.0 * pixel_size, pixel_size);
        assert!(interaction.counts_as_drag());
        // It doesn't matter what happens after that
        interaction.update(Vec2::X * 4.0 * pixel_size, pixel_size * 10.0);
        assert!(interaction.counts_as_drag());
    }
}
