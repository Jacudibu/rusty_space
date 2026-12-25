# gui
All windows of the game, drawn with [egui](https://github.com/emilk/egui).

- `selection`: Everything that's selected. `counts` is the bar at the bottom. `details` is the window on the left, and uses `station` and `tasks` for its larger sections.
- `station_planner`: Chooses the modules of new stations. `player_input` takes care of placing them.
- `build_order`: The list of modules, and what they are good for. Used by the station planner, and to expand existing stations.
- `sector_info`: The position of the mouse.
- `save_menu`: Saving and loading.
- `performance`: How many frames are drawn and how many ticks are simulated per second, and how long they take. F1 shows or hides it.
- `loading_screen`: Fills the entire window until the universe has been loaded. Shows our progress and some lore, new texts can be added at the top of that file. Its background moves with the mouse. Use `cargo run -- --slow-loading` to have enough time to look at it.
- `icons`: Turns the sprites from `graphics` into something egui understands, and loads the icons of tasks.
- `input`: Tells everyone else when the mouse is above a window, and ignores shortcuts while the player is typing.

Windows only read the state of the simulation. Buttons send a command through `player_commands`, which checks whether the player is allowed to do that.

The tests read the text inside of the windows and click on buttons, all of which works without a screen.
