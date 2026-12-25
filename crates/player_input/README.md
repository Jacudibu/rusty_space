# player_input
Everything through which the player interacts with the game world using mouse and keyboard:

- `camera`: Controls the in-game camera.
- `entity_selection`: Handles selecting entities with the mouse cursor. Selected entities have a component attached to them, `graphics` uses that to highlight them.
- `construction_site_placement`: Finds a place for the next station, and builds it there. `graphics` displays a preview of that.
- `planned_station`: What that station is going to look like. The UI lets the player change it.
- `pausing`: Pauses the game.
- `ship_commands`: Handles user interaction to command ships around manually.
- `waypoints`: Every position our selected ships were told to fly to has a handle, which can be dragged around or removed with a right click. `graphics` displays them, together with the way the ships would take.

A click is only meant for one of these. Handles and windows come first, so whoever reacts to clicks on the map has to run after the `WaypointHandleSystems`, and should check `WaypointHandles::has_caught_click` and the `MouseCursorOverUiState`.

The simulation executes commands at the start of the next tick, and there are no ticks whilst the game is paused. That's why the handles remember which changes are still on their way.

None of this changes the simulation directly, that's only possible through the commands inside `player_commands`.

