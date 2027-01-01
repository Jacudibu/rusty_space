use bevy::input::ButtonInput;
use bevy::input::keyboard::KeyboardFocusLost;
use bevy::prelude::{
    App, IntoScheduleConfigs, KeyCode, Local, MessageReader, MouseButton, Plugin, Res, ResMut,
    Resource, Update, in_state,
};
use common::states::ApplicationState;

/// The one on the right is AltGr on many keyboards, which is used to type special characters.
const TOGGLE_KEY: KeyCode = KeyCode::AltLeft;

/// Whether there are icons next to all ships which show what they are up to.
#[derive(Resource, Default)]
pub struct ShowTaskIcons(pub bool);

/// Lets the user show and hide these icons.
pub struct TaskIconsPlugin;
impl Plugin for TaskIconsPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<KeyboardFocusLost>();
        app.init_resource::<ShowTaskIcons>();
        app.add_systems(
            Update,
            toggle_task_icons.run_if(in_state(ApplicationState::InGame)),
        );
    }
}

/// Alt is also part of shortcuts such as Alt + Tab. So this waits until it's released, and only counts if nothing else has
/// been pressed in the meantime.
fn toggle_task_icons(
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    mut focus_lost: MessageReader<KeyboardFocusLost>,
    mut is_pressed_alone: Local<bool>,
    mut show_task_icons: ResMut<ShowTaskIcons>,
) {
    if keys.just_pressed(TOGGLE_KEY) {
        *is_pressed_alone = true;
    }
    let is_anything_else_pressed = (keys.get_pressed().chain(keys.get_just_pressed()))
        .any(|x| *x != TOGGLE_KEY)
        || buttons.get_pressed().next().is_some();
    // Losing the focus releases all keys
    let is_focus_lost = focus_lost.read().count() > 0;
    if is_anything_else_pressed || is_focus_lost {
        *is_pressed_alone = false;
    }
    if keys.just_released(TOGGLE_KEY) && std::mem::take(&mut *is_pressed_alone) {
        show_task_icons.0 = !show_task_icons.0;
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use bevy::ecs::system::SystemId;
    use bevy::prelude::{Messages, World};

    struct Keyboard {
        world: World,
        system: SystemId,
    }

    impl Keyboard {
        fn new() -> Self {
            let mut world = World::new();
            world.init_resource::<ButtonInput<KeyCode>>();
            world.init_resource::<ButtonInput<MouseButton>>();
            world.init_resource::<Messages<KeyboardFocusLost>>();
            world.init_resource::<ShowTaskIcons>();
            let system = world.register_system(toggle_task_icons);
            Self { world, system }
        }

        /// Everything that happens in here is part of the same frame.
        fn frame(&mut self, change: impl FnOnce(&mut World)) -> bool {
            change(&mut self.world);
            self.world.run_system(self.system).unwrap();
            self.world.resource_mut::<ButtonInput<KeyCode>>().clear();
            self.world.resource::<ShowTaskIcons>().0
        }

        fn press(&mut self, key: KeyCode) -> bool {
            self.frame(|x| x.resource_mut::<ButtonInput<KeyCode>>().press(key))
        }

        fn release(&mut self, key: KeyCode) -> bool {
            self.frame(|x| x.resource_mut::<ButtonInput<KeyCode>>().release(key))
        }
    }

    #[test]
    fn alt_shows_and_hides_icons() {
        let mut keyboard = Keyboard::new();
        for expected in [true, false] {
            assert_eq!(!expected, keyboard.press(KeyCode::AltLeft));
            assert_eq!(expected, keyboard.release(KeyCode::AltLeft));
        }
    }

    #[test]
    fn shortcuts_with_alt_do_not_count() {
        let mut keyboard = Keyboard::new();
        keyboard.press(KeyCode::AltLeft);
        keyboard.press(KeyCode::F4);
        keyboard.release(KeyCode::F4);
        assert!(!keyboard.release(KeyCode::AltLeft));

        // Some window managers move windows like this
        keyboard.press(KeyCode::AltLeft);
        keyboard.frame(|x| {
            let mut buttons = x.resource_mut::<ButtonInput<MouseButton>>();
            buttons.press(MouseButton::Left);
        });
        keyboard.frame(|x| x.resource_mut::<ButtonInput<MouseButton>>().reset_all());
        assert!(!keyboard.release(KeyCode::AltLeft));
    }

    #[test]
    fn switching_to_another_window_does_not_count() {
        let mut keyboard = Keyboard::new();
        keyboard.press(KeyCode::AltLeft);
        let is_visible = keyboard.frame(|x| {
            x.write_message(KeyboardFocusLost);
            x.resource_mut::<ButtonInput<KeyCode>>().release_all();
        });
        assert!(!is_visible);
    }
}
