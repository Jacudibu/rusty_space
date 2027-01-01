# Rusty Space, for coding agents

An economy-focused 2D space sandbox in Rust and Bevy 0.20. Ships and stations run a simulated economy at 10 ticks per second. In multiplayer, everyone calculates the same universe on their own, so the simulation has to stay deterministic. The simulation knows nothing about graphics, and players can only change it through commands.

## Commands

- Rust 1.97.1 or newer: `rustup update stable`
- Linux packages: `pkg-config libwayland-dev libxkbcommon-dev libasound2-dev libudev-dev`, and `libxkbcommon-x11-0` to run the game on X11
- `cargo run` opens the main menu, `cargo run -- --seed 42` skips it and always starts on the same random map. `cargo run -- --test-universe` starts a small test universe, `cargo run -- --test-colonies` one huge solar system to try out colonies, `cargo run -- --test-war` two factions that fight each other, `cargo run -- --help` lists its settings
- `cargo run -p graphics --example celestials` shows all kinds of planets and stars
- `cargo run -- --host --name Anna` and `cargo run -- --join 127.0.0.1 --name Ben` try out multiplayer on the same computer
- While you are working: `cargo test -p <crate>`. The slow ones are `simulation` (economy.rs), `save_games` and the main crate. `cargo nextest run` takes about half the time, if it's installed.
- Before you are done, all of these have to pass, just like in CI:

```sh
cargo fmt --all --check
cargo clippy --workspace --no-deps --all-targets --locked -- -D warnings
cargo test --workspace --locked -- --include-ignored
```

## Where things are

Every crate has a README. Read it before you change something in there.

| Path | Content |
|---|---|
| `assets/data` | Items, recipes, modules, ships, asteroids. One file for each of them, and the name of the file is the id |
| `crates/game_data` | Loads and validates that data |
| `crates/economy` | Inventories, prices, trade orders |
| `crates/common` | Components, persistent ids, simulation time, tasks, ship templates, commands and events, order of a tick |
| `crates/navigation` | Ways between sectors (`find_path`), estimated distances (`Distances`) |
| `crates/ship_ai` | Behaviors (what does a ship want), tasks (how does it do that), trade decisions |
| `crates/simulation` | Production, construction, combat, asteroids, physics, creates new sectors when a gate opens |
| `crates/entity_spawners` | Creates ships, stations and so on |
| `crates/persistence` | Format of save files |
| `crates/save_games` | Universe to save data and back, files, loading a universe |
| `crates/universe_builder` | Creates universes in code, used by map generation, the test universe and by tests |
| `crates/map_generation` | Decides what's inside of every sector, and where its gates lead to |
| `crates/new_game` | What players may choose before a new game starts: presets for the map, ships and stations. Creates that universe |
| `crates/player_commands` | `PlayerCommand`: everything a player can do to the universe |
| `crates/multiplayer` | Host and clients: who calculates which tick with which commands, connecting them, sending the universe, checksums |
| `crates/player_input` | Camera, selection, who gets to react to a click, waypoints on the map, placing stations |
| `crates/graphics` | Sprites, SVG files, planets and stars (shaders), colors, gizmos, interpolation. Only reads the simulation |
| `crates/gui` | All windows, the main menu, the menu for right clicks, icons, saving and loading with a key |
| `crates/test_utils` | `TestApp` and helpers for tests |
| `src` | Puts everything together, command line, test universe |
| `assets/sprites` | SVG files, see the README in there |

`docs` describes what the game is going to be, start with `docs/README.md`. The marks in there tell what's implemented, what's planned, and what's just an idea. If they disagree with the code, the code is right. Whoever implements something changes its mark in the same pull request.

## Rules of the simulation

1. Everything that changes the universe runs in `FixedUpdate`, inside one of the `SimulationSystems` sets (`common/src/system_sets.rs`). Physics run in `FixedPostUpdate`. `Update` is only for input, drawing and loading.
2. Use `SimulationTime` to remember when something is going to happen. `Time` is only meant for the length of the current tick, for example to move something. Never use the system clock. If something moves on a fixed path, calculate where it is from the `SimulationTime`, like `ConstantOrbit` does. Adding a tiny step in every tick loses precision.
3. The same save has to lead to the same universe on every machine (`docs/technical/networking.md`):
   - Whenever the order has an effect, sort by something that's part of the save, usually the persistent id. Never by `Entity`, and never rely on the order of a query or a hash map.
   - In `par_iter_mut`, only change the entity itself. Collect everything else with `ParallelTaskResults`.
   - New ids come from the `NextPersistentIds` resource. The static `next()` functions are only for building a new universe.
   - Use `bevy::math::ops` for functions like `sin` or `powf`. The ones of `f32` depend on the operating system, and clippy rejects them.
   - Random numbers come from `UniverseSeed`, with a new variant of `RandomNumbersFor` for every new purpose. It uses `ChaCha8Rng`, because `StdRng` may return different numbers after an update. Don't use hashes such as `reflect_hash` for anything that has to stay the same either.
4. An `Entity` is only valid in this process. Whatever is saved or sent uses persistent ids (`PersistentShipId` and so on). Whoever spawns or despawns something also updates its id map (`ShipIdMap` and so on). Tasks have a `TaskId`. The same goes for modules in a build order (`QueuedModuleId`) and orders at a shipyard (`ShipOrderId`). Never refer to any of them by its position in the queue, because it might have moved before a command arrives. Ships refer to the version of the template they were built with (`ShipConfigId`), which must never change. Everything that's meant for new ships uses the latest version (`ShipTemplateId`).
5. `SectorPosition` is the real position of everything: a sector, and the position relative to its center. `Rotation` is the direction it's facing. Don't calculate with global positions. To compare positions in different sectors, use `SectorPosition::relative_to`. Ships are stopped at the border of their sector (`docs/design/map.md`), and gates are the only way to get to another one. Targets still have to be inside of the sector (`MapLayout::is_within_sector`). In debug builds, there's a warning if a ship gets stopped on its way to a target.
6. `InSector<Ship>` only exists to find out who is inside a sector, Bevy keeps `SectorContents<Ship>` up to date. The same goes for stations, gates, asteroids and celestials. Whoever changes the sector of something has to change both components. Right now, gates are the only ones who do that.
7. A ship isn't in any sector while it is inside a gate, so `InSector` is missing. Its `SectorPosition` is already relative to the sector it's going to.
8. `SimulationTransform` and `Transform` are only for drawing. They belong to `graphics`, use global coordinates, and lag behind on purpose.
9. Simulation crates must not depend on `graphics`, `gui`, `player_input`, `multiplayer` or `bevy_egui`.

## Commands and events

- `...Command`: somebody wants something. `...Event`: something has happened. This is about the meaning, not about the mechanism in Bevy.
- Input and UI only change the universe with `PlayerCommandWriter`. In multiplayer, it sends them to the host first, so it takes a couple of ticks until something happens. The UI uses `PendingCommands` to look as if it already had. A new action is a new variant of `PlayerCommand`. `execution.rs` checks who owns the target and whether everything inside the command exists, and both checks need a test. A command from another player must never be able to cause a panic.
- Commands are executed in the order in which they were sent.

## Economy

- An inventory keeps track of what's there (`current`), what's promised to buyers (`planned_selling`) and what's on its way (`planned_incoming`).
- Every trade is reserved for both partners when it's planned, and has to be completed or cancelled for both of them.
- Production doesn't reserve anything. It takes what isn't promised to somebody else. Shipyards work in the same way, but they keep scarce materials for the first ship in their queue.
- After changing the inventory of a station, send `InventoryForProductionChangedEvent`, or its production may never start again.
- After changing the modules of a station, send `StationModulesChangedEvent`.
- Ships compare targets by profit per travel time (`Income`), and take into account who is already on the way (`Assignments`).
- Stations with `AutomaticTradeOrders` derive their orders from their modules, and from what their workers want. Orders that were set by hand must not be overwritten.

## Adding a ship task

1. Struct in `common/src/types/ship_tasks.rs`, variant in `common/src/components/task_kind.rs`
2. `TaskLifecycle` in `ship_ai/src/tasks/`. If the task can be requested with a command, `check` and `create_tasks` are needed too, nothing reminds you of them. `check` makes sure that the ship has the right equipment, and the UI relies on it to know what to offer. If the target might end up in another sector, return `TaskResult::NeedsNewPlan` when it does.
3. If players may ask for it, add it to `RequestedTask` in `player_commands`, and to the context menu in `gui`
4. Follow the compiler: save data in `persistence`, both conversions in `save_games/src/tasks.rs`, gizmo and task icon in `graphics`, text and icon in `gui`
5. `add_all_event_writers_for_tests` in `test_utils`
6. Add it to `save_games/tests/round_trip.rs`, and increase `SAVE_FILE_VERSION`
7. Tests: the normal case, a ship without the right equipment, cancelled while active, cancelled in the queue, target destroyed, not enough goods or space

`on_cancelled` has to return everything the task has reserved, for both partners.

## Adding graphics

Spawn the entity without a sprite. A system in `graphics` looks for `Added<YourComponent>` and attaches it. One unit in an SVG file is one unit in a sector, and sprites always need a `custom_size`. All images are loaded by `SpriteHandles::load`, which makes sure that none of them is missing.

## Changing what's saved

1. Can it be calculated from something else? Then don't save it.
2. `persistence/src/data/v1.rs`, `save_games/src/snapshot.rs`, `save_games/src/loading`
3. Increase `SAVE_FILE_VERSION`. There are no migrations, old files are rejected.
4. Extend `round_trip.rs`

## Tests

- Start with `TestApp` and the helpers in `test_utils::helpers`: `find_by_name`, `command`, `give`, `run_ticks`, `run_until`, `stored`, `is_idle`, `task_id`.
- `with_one_tick_per_update()` makes one `app.update()` one tick.
- Systems run one after another in a `TestApp`, because that's faster. `with_threads()` runs them at the same time like the game does. Use it for everything that checks whether the simulation is deterministic, otherwise a wrong order of systems goes unnoticed.
- `copies_of_a_universe_stay_the_same` in `round_trip.rs` finds differences between two copies of a save. Add new features to its universes.
- Test what a player would notice, not which function was called. `crates/gui/tests/gui` reads the text inside of windows and clicks on buttons, `crates/graphics/tests/graphics.rs` checks sprites and lines. Neither of them needs a screen.
- Values from data files can be wrong. Return an error that names the file and the id, don't `unwrap`.
- Old save files don't have to work until the game data has settled.

## Don't

- Don't add build profiles to `Cargo.toml`.
- Don't put rules into the UI. It may hide a button, but the check belongs where the command is executed.
- Don't implement something from `docs` that's only marked as an idea, says TODO or has open questions. Ask first.
