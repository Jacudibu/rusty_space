# new_game
Creates the universe players have asked for. The rules are described in the docs: [the start](../../docs/README.md#start), and [random maps](../../docs/design/map.md#random-maps).

- `settings`: Everything players are able to decide before a game starts (`NewGameSettings`): a seed, what the map looks like (`MapSettings` in `common`), and which ships and stations are already there.
- `exchange_string`: Turns all `NewGameSettings` into a short text and back, so that players can share them.
- `presets`: Good combinations of settings for the map.
- `starting_base`: The kinds of ships and stations players may start with, where to put them, and the colony on their planet.
- `session`: Everything that isn't part of the map: factions, players and ship templates. The test universe uses it as well.

`gui` lets players change the settings, and sends a `StartNewGameCommand` once they are done. That's all it takes to get from the main menu into a new game. The result is save data, so `save_games` loads it just like any other universe.

## Adding something new
- Another kind of ship or station only needs a variant in `starting_base`, and an amount in the `Default` of `StartingBase`. The menu gets another slider on its own. Both are a part of the exchange string, so add it at the end of the enum and increase its `VERSION`.
- New ores show up in the menu as soon as they are part of the [data files](../../assets/data/README.md).
- Other settings for the map belong into `MapSettings`. `map_generation` uses them, not only for the start but also for every sector that's created later on. That's why they are a part of the save file, so don't forget to increase `SAVE_FILE_VERSION`. They are also a part of the exchange string, so its `VERSION` needs to change as well.
- `tests/new_universe.rs` makes sure that there's enough space for all stations with any map, and that nobody starts without the things they need. `tests/playthrough.rs` plays the game from there until the first gate is open.
