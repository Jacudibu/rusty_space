# player_input
Everything through which the player interacts with the game world using mouse and keyboard:

- `camera`: Controls the in-game camera.
- `entity_selection`: Handles selecting entities with the mouse cursor. Selected entities have a component attached to them, `graphics` uses that to highlight them.
- `pausing`: Pauses the game.
- `ship_commands`: Handles user interaction to command ships around manually.

None of this changes the simulation directly, that's only possible through the commands inside `player_commands`.

