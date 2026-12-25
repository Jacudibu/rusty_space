# player_input
Everything through which the player interacts with the game world using mouse and keyboard:

- `camera`: Controls the in-game camera.
- `entity_selection`: Handles selecting entities with the mouse cursor. Selected entities have a component attached to them, `graphics` uses that to highlight them.
- `construction_site_placement`: Finds a place for the next station, and builds it there. `graphics` displays a preview of that.
- `planned_station`: What that station is going to look like. The UI lets the player change it.
- `pausing`: Pauses the game.
- `ship_commands`: Handles user interaction to command ships around manually.

None of this changes the simulation directly, that's only possible through the commands inside `player_commands`.

