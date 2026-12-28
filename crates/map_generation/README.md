# map_generation
Decides what every sector contains, and where its gates lead to. The rules are described in the [docs](../../docs/design/map.md#random-maps).

The entire map already depends on the `UniverseSeed`, so nothing in here needs to know which sectors exist by now. That's why it doesn't matter in which order gates are opened, and why the UI is able to give a hint about what's behind them.

- `gates`: Which neighbors are connected, and where their gates are.
- `sectors`: What kind of sector it is, and everything inside except for gates.
- `star_systems`: Stars, planets, and the orbits all of them share.
- `resources`: Chooses between everything that's part of the [data files](../../assets/data/README.md).
- `start`: The sectors that already exist when a new game starts.

`MapGenerator` is the way to use all of it. The result is save data, just like everything from `universe_builder`. `simulation` spawns a new sector as soon as its gate opens, and `src/random_universe.rs` adds ships and stations to the first ones.

## Changing something
- Every purpose has its own variant of `RandomNumbersFor`. Changing the planets doesn't affect any gates that way.
- Whatever changes the result for a seed also changes what's behind the closed gates of existing saves. That isn't a problem: Every gate that already exists still gets a counterpart. In multiplayer, everyone needs the same version anyway.
- `seeds_always_lead_to_the_same_map` fails whenever that happens. If you did it on purpose, update the map in there. If it was an update of a dependency, players with different versions would end up in different universes.
- `tests/lots_of_maps.rs` checks the rules with hundreds of different seeds.
