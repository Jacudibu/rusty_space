# player_commands
Everything a player can do to the universe is a `PlayerCommand`. No matter whether it's caused by the mouse, the keyboard or the UI, they are all sent through the `PlayerCommandWriter`.

Behaviors of ships and everything else that's part of the simulation doesn't need any of this.

#### What happens to a command
1. `PlayerCommandWriter` adds the faction of the local player and sends it as an `IssuedPlayerCommand`. If we've joined somebody else's game, it ends up in the `CommandOutbox` instead: `multiplayer` sends it to the host, and brings it back once it's time to execute it.
2. At the start of the next tick, `SimulationSystems::PlayerCommands` (common) checks whether the command makes sense: the faction has to own whatever it's giving commands to, and everything that's mentioned has to exist. Otherwise the command is ignored and there's a warning in the log.
3. Commands are then translated into the messages the simulation is using internally, which will be processed within the very same tick. Ship templates are an exception: They are changed right away, so the very next command is already able to order a new one.

Ships check on their own whether they are able to do something (`TaskLifecycle::check` in `ship_ai`), so behaviors can't get around it either. If a command is meant for many ships, those that can't do it continue with whatever they were doing.

Everyone may fly wherever they want, but goods can only be exchanged with stations, construction sites and ships of the same faction. Cargo crates are there for everybody, and so is the cargo inside of wrecks. So are dormant generators, but only to deliver something.

New stations can only be placed in sectors of the same faction. They are empty at first, and `StationWasPlacedEvent` (common) tells everyone who wants to continue with that which id they've got. `ConstructionSitePositions` checks that together with everything else that might be in the way, and `ModuleRequirements` knows which modules only work close to a star. Players change all the modules of a station at once, and `ModulePlan` (common) knows what's going to happen because of that. If any of it isn't possible, nothing changes at all.

Evil gates are the exception to all of these rules: they are only there for testing, so everyone may change them and launch an invasion, and they can only be placed in sectors that don't belong to anybody (`evil_gates`).

There are no ticks whilst the game is paused, so commands have to wait until it continues. `SetPaused` is the only exception.

#### Until it happens
In multiplayer, it takes a couple of ticks until a command has been to the host and back, and it takes even longer if the game is paused. Nobody expects that from a list or a dropdown menu, so the UI should look as if it has already happened. `PlayerCommandWriter::send` returns a `SentCommand`, and `PendingCommands` knows for how long it hasn't been executed yet. That's how long the UI should display what's going to change, on top of what's really there.

#### What to offer
`PossibleOrders` tells which ships would do something before anyone sends the command, and which goods they could load, unload or drop somewhere. It uses the same rules, so the UI doesn't need any of its own.

If multiple ships are supposed to exchange goods, the amount counts for all of them together. `PossibleExchange::split` fills or empties one ship after another, starting with the largest one.

#### Why they are special
Commands only use persistent ids and can be serialized, so they mean the same thing on every machine. Since the same commands always lead to the same universe, sending them to everyone else is all that's necessary for [multiplayer](../multiplayer/README.md). They could also be written into a file in order to watch a replay.

#### Adding new commands
1. Add a variant to `PlayerCommand`
2. Fix the compile error inside `execute_commands`. Don't forget to check the owner, and whether everything else inside the command makes sense. It might come from somebody with different data files, or from somebody who wants to crash your game.
3. Add it to the tests in `execution.rs`, which make sure that nobody else is able to use it on your property

#### Adding new tasks
`RequestedTask` lists what players can tell their ships to do. It isn't the same as `TaskKind`, since nobody should be able to ask for the steps in between, such as `UseGate`.
1. Add a variant to `RequestedTask`, but only if it's something a player would ask for
2. Fix the compile error inside `TaskResolver`, which turns persistent ids into entities
3. Add it to the tests in `requested_task.rs`, both with ships that are able to do this and with something that doesn't make sense. They also make sure that `PossibleOrders` is right about that
4. Add it to the context menu (`orders` in `gui`)
