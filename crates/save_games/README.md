# save_games
Turns a running universe into save data and back again, and takes care of files without having to pause the game.
What that data looks like is defined in `persistence`.

## Saving
1. `snapshot` copies everything that needs to be persisted into a `UniverseSaveData`. This happens in between two ticks, so it's always consistent.
2. A background task writes the snapshot into a file whilst the simulation keeps on running (`save_files`).

`SavedUntil` knows when that has happened for the last time, so that players can be asked before they lose something. There's nothing to save within the main menu, but it's possible to load something from there. `find_latest_save` knows which file that should be.

## Loading
1. A background task reads the file, and then hands it over to `load_universe`. That one replaces the current universe, no matter where the data comes from.
2. `loading` spawns sectors, gates, stations and ships, one after another. Every frame only spawns as much as its `LoadingBudget` allows, so that the loading screen keeps moving. The result must never depend on it. `cargo run -- --slow-loading` sets a `MinStepDuration`, to have a closer look at the loading screen.
3. Once all of them exist, `loading/references` restores everything that connects them to each other, such as tasks, docked ships and planned trades.

New universes are loaded in exactly the same way, their save data just comes from `new_game`. Everything gets despawned as soon as players leave a universe, no matter whether they're going to load another one or return to the main menu.

## Adding something new
If you add new state to the simulation, ask yourself: Can it be derived from the state that's already part of the save data?
- If so, restore it within `loading`.
- Otherwise, add it to the save data (`persistence`), the `snapshot` and `loading`, and increase the `SAVE_FILE_VERSION`. Both directions for the tasks of ships are in `tasks`.

Either way, the `round_trip` test should notice in case something goes missing.
