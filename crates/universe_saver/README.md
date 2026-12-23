# universe_saver
Turns a running universe into save data, and takes care of saving and loading files without having to pause the game.

1. `snapshot` copies everything that needs to be persisted into a `UniverseSaveData`. This happens in between two ticks, so it's always consistent.
2. A background task writes the snapshot into a file whilst the simulation keeps on running.

Loading works the other way round: A background task reads the file, and then hands it over to `universe_loader`.

If you add new state to the simulation, ask yourself: Can it be derived from the state that's already part of the save data?
- If so, restore it within `universe_loader`.
- Otherwise, add it to the save data (`persistence`), the `snapshot` and the `universe_loader`, and increase the `SAVE_FILE_VERSION`.

Either way, the `round_trip` test should notice in case something goes missing.
