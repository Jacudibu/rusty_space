# gui
All windows of the game, drawn with [egui](https://github.com/emilk/egui).

- `selection`: Everything that's selected. `counts` is the bar at the bottom. `details` is the window on the left, and uses `gate`, `generator`, `role`, `shipyard`, `station` and `tasks` for its larger sections.
- `context_menu`: Everything the selected ships are able to do with whatever the player has right-clicked on. `orders` knows what makes sense for each kind of target, and `exchange` lists the goods that could be loaded or unloaded. `player_input` takes care of opening and closing it.
- `ship_templates`: Players design their ships in here. `list` shows everything they are able to order, and `editor` changes one of these templates. `preview` knows what they are going to look like once everything has been executed.
- `ship_stats`: What a ship is capable of. Used by `selection` and `ship_templates`.
- `station_planner`: Chooses the modules of new stations. `player_input` takes care of placing them.
- `build_order`: The list of modules, and what they are good for. Used by the station planner, and to expand existing stations.
- `sector_info`: The position of the mouse, and who owns that sector.
- `game_menu`: Everything that isn't about the universe itself. Escape opens and closes it, unless there's an open `context_menu`. Also opens on its own if we've lost the connection to somebody else's game, as it's the place to find out why.
- `save_menu`: The part of it for saving and loading. Only the host is able to load something in multiplayer.
- `multiplayer_menu`: The part of it for playing with friends. Hosts, joins and leaves a game, and shows a list of all players. The host is able to remove them in there. The name of the player is stored in `saves/player_name.txt`.
- `notices`: What players have to know about even if the menu is closed. That's mostly why the game stands still, for example because of somebody who's still joining, and whether their game has been saved.
- `performance`: How many frames are drawn and how many ticks are simulated per second, and how long they take. F1 shows or hides it.
- `loading_screen`: Fills the entire window until the universe has been loaded. Shows our progress and some lore, new texts can be added at the top of that file. Its background moves with the mouse. Use `cargo run -- --slow-loading` to have enough time to look at it.
- `icons`: Turns the images from `graphics` into something egui understands.
- `input`: Tells everyone else when the mouse is above a window, and ignores shortcuts while the player is typing.

Windows only read the state of the simulation. Buttons send a command through `player_commands`, which checks whether the player is allowed to do that. `PossibleOrders` tells in advance what ships are going to do, so there's no need to repeat any rules in here.

It takes a while until a command is executed if the game is paused, or if it has to get to the host and back first. Nobody would expect that from a queue or a list. So for as long as a command is [pending](../player_commands/README.md#until-it-happens), `shipyard`, `role` and `ship_templates` show what they are going to look like. The rules for that are the same ones as in the simulation (`ShipOrderChange::apply` and `ShipTemplateChange::apply` in `common`).

The tests read the text inside of the windows and click on buttons, all of which works without a screen.
