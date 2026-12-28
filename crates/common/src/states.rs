use bevy::prelude::{Res, State, States, SubStates};

#[derive(Debug, Clone, Copy, Default, Eq, PartialEq, Hash, States)]
pub enum MouseCursorOverUiState {
    #[default]
    NotOverUI,
    OverUI,
}

#[derive(Debug, Clone, Copy, Default, Eq, PartialEq, Hash, States)]
pub enum ApplicationState {
    /// There is no universe.
    #[default]
    Menu,
    LoadingUniverse,
    InGame,
}

impl ApplicationState {
    /// Run condition for everything that also works without a universe, but mustn't interfere while there's one loading.
    pub fn is_not_loading(state: Res<State<Self>>) -> bool {
        state.get() != &Self::LoadingUniverse
    }
}

#[derive(Debug, Clone, Copy, Default, Eq, PartialEq, Hash, SubStates)]
#[source(ApplicationState = ApplicationState::InGame)]
pub enum SimulationState {
    #[default]
    Running,
    Paused,
}

#[derive(Debug, Clone, Copy, Default, Eq, PartialEq, Hash, SubStates)]
#[source(ApplicationState = ApplicationState::Menu)]
pub enum MenuState {
    #[default]
    MainMenu,
    /// Decides about the next universe.
    NewGame,
    /// Looks for somebody else's universe.
    JoinGame,
}
