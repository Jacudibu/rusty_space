# gui
All windows of the game, drawn with [egui](https://github.com/emilk/egui).

- `selection`: Everything that's selected. `counts` is right above the `button_bar`. `details` is the window on the left. For ships, stations and colonies, `sections` draws it with two columns: The left one is an overview (including `role` and `workforce`), and a click on one of its buttons decides what's in the right one (`assigned_ships`, `goods`, `shipyard`, `station`, `tasks`). Everything that gets selected starts with its first section again. All the others have a single column (`gate`, `generator`). `widgets` are the buttons, bars and tables in there. `our_buildings` knows which buildings a ship can be assigned to, and `building_picker` changes the mouse while players are looking for one of them on the map. `entity_list` lists everything that's selected, docked somewhere or waiting in a queue, and a click on one of its rows selects it. `selection_menu` uses the same rows for everything that was below the mouse, in case there was more than one thing.
- `button_bar`: The buttons at the bottom, for everything players would otherwise only find by pressing the right key. New shortcuts that open a window should get a button as well.
- `context_menu`: Everything the selected ships, or the selected fleet, are able to do with whatever the player has right-clicked on. `orders` knows what makes sense for each kind of target, and `exchange` lists the goods that could be loaded or unloaded. `player_input` takes care of opening and closing it.
- `fleets`: Everything about entire fleets. `list` has all of them, `selected_fleet` is the window on the left, and `join_menu` lets many ships join at once. `editor` decides which ships it should have. `overview` adds up all ships of a fleet.
- `ship_templates`: Players design their ships in here. Nothing gets sent until they apply it.
  - `draft`: What the player wants to change. There can be several of them, one for each template.
  - `template_list`: Everything they are able to order, and below that everything about the selected one that isn't a module.
  - `ship_view`: The large picture with all slots and firing ranges.
  - `module_list`: What fits into the selected slot.
  - `stats`: What the ship is capable of, and what the module below the mouse would change.
  - `preview`: What all templates are going to look like once everything has been executed.
- `icon_editor`: What a station looks like on the map, or which images are on top of a ship. `IconOutline` (common) decides how far icons can be moved.
- `ship_stats`: What a ship is capable of. Used by `selection`.
- `station_window`: Players decide in here which modules a station consists of, no matter if it's a new or an existing one. `player_input` takes care of placing the new ones, and opens the window right after that. The station doesn't exist until the next tick, so everything that has been decided before that waits for `StationWasPlacedEvent`.
  - `draft`: What the player wants to change, and what the station is going to look like afterwards. Nothing gets sent until they apply it. Never call these rules on your own, `ModulePlan` (common) knows all of them.
  - `module_table`: One row for each kind of module, and one column for each tier.
  - `overview`: Everything below that table. What's sold and bought, the build order, and what it takes to build all of it.
- `production_rates`: How much some modules produce and use up per minute. Used by `station_window` and `supply_and_demand`, so both of them always show the same numbers.
- `supply_and_demand`: What everything we own makes, uses, sells and wants. Only calculated while it's open, and once per tick.
  - `flows`: Collects these numbers for each building.
  - `view`: Adds them up for a sector, a cluster or the universe, and draws them.
- `dev_tools`: A menu in the top right corner for everything that only exists to try something out.
- `closed_gates`: Lists all gates that are still closed. Supplying and opening them works with the same buttons as in `selection/gate`.
- `right_side`: Fleets, supply and demand, and closed gates are all at the right side of the screen. Only the one that was opened last stays open.
- `overview`: The summaries of sectors and clusters when the camera is far away. They are behind all windows, and don't react to the mouse.
- `sector_info`: The position of the mouse, and who owns that sector.
- `main_menu`: The first thing players see, and everything they are able to do without a universe. Continues the latest save, no matter what its file is called.
  - `new_game`: Lets players change the settings of their next universe, and remembers them until the game is closed. What these are good for is described in the crate `new_game`.
  - `map_preview`: What the map is going to look like with these settings. Shows as many sectors as there's space for, and can't be moved.
- `game_menu`: Everything that isn't about the universe itself. Escape opens and closes it, unless there's an open `context_menu` or `selection_menu`, or something else that gets closed by it. Whoever wants to leave gets asked first if they'd lose more than a couple of seconds. Also opens on its own if we've lost the connection to somebody else's game, as it's the place to find out why.
- `save_menu`: The part of it for saving and loading. Only the host is able to load something in multiplayer.
- `multiplayer_menu`: The part of both menus for playing with friends. The game menu hosts the current game, the main menu joins somebody else's. Shows a list of all players, and the host is able to remove them in there. The name of the player is stored in `saves/player_name.txt`.
- `notices`: What players have to know about even if the menu is closed. That's mostly why the game stands still, for example because of somebody who's still joining, and whether their game has been saved.
- `performance`: How many frames are drawn and how many ticks are simulated per second, and how long they take. F1 shows or hides it.
- `loading_screen`: Fills the entire window until the universe has been loaded. Shows our progress and some lore, new texts can be added at the top of that file. Use `cargo run -- --slow-loading` to have enough time to look at it.
- `background`: What's behind the main menu and the loading screen. Moves with the mouse.
- `scroll_area`: Windows scroll as soon as they are higher than the screen. Use `draw_visible_rows` (or `draw_visible_rows_of_height`, if they have more than one line) for everything that might get long. It only draws the rows that are visible right now, so there's no need for pages.
- `icons`: Turns the images from `graphics` into something egui understands, and gives them the color of whatever they stand for.
- `input`: Tells everyone else when the mouse is above a window, and ignores shortcuts while the player is typing.

Windows only read the state of the simulation. Buttons send a command through `player_commands`, which checks whether the player is allowed to do that. `PossibleOrders` tells in advance what ships are going to do, so there's no need to repeat any rules in here.

It takes a while until a command is executed if the game is paused, or if it has to get to the host and back first. Nobody would expect that from a queue or a list. So for as long as a command is [pending](../player_commands/README.md#until-it-happens), `shipyard`, `role`, `fleets`, `station_window`, `ship_templates` and everything inside `supply_box` show what they are going to look like. The rules for that are the same ones as in the simulation (`ShipOrderChange::apply`, `ModulePlan::apply` and `ShipTemplateChange::apply` in `common`).

The tests read the text inside of the windows and click on buttons, all of which works without a screen.
