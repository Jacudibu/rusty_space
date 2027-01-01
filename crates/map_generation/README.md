# map_generation
Decides what every sector contains, and where its gates lead to. The rules are described in the [docs](../../docs/design/map.md#random-maps).

The entire map already depends on the `UniverseSeed` and on what players have chosen for this universe (`MapSettings`), so nothing in here needs to know which sectors exist by now. That's why it doesn't matter in which order gates are opened, and why the UI is able to give a hint about what's behind them, or a preview of the entire map before the game even starts.

- `clusters`: Where there are sectors at all, how large they are, and which of them are connected. Clusters have a grid of their own, and every one of them only depends on its neighbors. That's why nobody has to know the entire map. The sectors inside of a cluster don't have a grid, see `MapPosition`.
- `gates`: Where the gates inside of a sector are.
- `gate_costs`: Which goods it takes to open them, depending on their distance to the start.
- `names`: What clusters, sectors and planets are called. Every cluster has its own place in the list of names, so nobody has to remember which ones are already in use.
- `sectors`: What kind of sector it is, and everything inside except for gates. The largest one of every cluster always has a star. For all the others, that depends on their size compared to the sectors around it (`Clusters::compare_size`), which works for all settings: No matter how common large sectors are, it doesn't change how many of the others have a star.
- `star_systems`: Stars, planets, and the orbits all of them share. Gates come last and use the space that's left, so that more of them never change anything else.
- `free_positions`: Where there's enough space for a station when a new game starts.
- `resources`: Chooses between everything that's part of the [data files](../../assets/data/README.md).
- `start`: The only sector that already exists when a new game starts, and the planet players start on.

`MapGenerator` is the way to use all of it. Systems get it from `CurrentMap` for the universe we are in, or from `MapResources` for any other seed and settings. The result is save data, just like everything from `universe_builder`. `simulation` spawns everything behind a gate (`MapGenerator::sectors_behind`, usually an entire cluster) as soon as it opens, `new_game` adds ships and stations to the first sector, and `gui` uses `MapGenerator::summary_of` for the preview.

## Changing something
- Every purpose has its own variant of `RandomNumbersFor`. Changing the planets doesn't affect any gates that way.
- Whatever changes the result for a seed also changes what's behind the closed gates of existing saves. That isn't a problem: Every gate that already exists still gets a counterpart. But if the clusters are somewhere else after that, some of these gates lead to a place where there shouldn't be anything. That sector won't have any other gates, and it might overlap with another one. So increase `SAVE_FILE_VERSION` in that case. In multiplayer, everyone needs the same version anyway.
- `seeds_always_lead_to_the_same_map` fails whenever that happens. If you did it on purpose, update the map in there. If it was an update of a dependency, players with different versions would end up in different universes.
- The settings are part of the save file, but there's no need to change anything for a new ore: It just uses the default until somebody wants something else.
- `tests/lots_of_maps.rs` checks the rules with hundreds of different seeds.
