# player_commands
Everything a player can do to the universe is a `PlayerCommand`. No matter whether it's caused by the mouse, the keyboard or the UI, they are all sent through the `PlayerCommandWriter`.

Behaviors of ships and everything else that's part of the simulation doesn't need any of this.

#### What happens to a command
1. `PlayerCommandWriter` adds the faction of the local player and sends it as an `IssuedPlayerCommand`.
2. At the start of the next tick, `SimulationSystems::PlayerCommands` (common) checks whether the command makes sense: the faction has to own whatever it's giving commands to, and everything that's mentioned has to exist. Otherwise the command is ignored and there's a warning in the log.
3. Commands are then translated into the messages the simulation is using internally, which will be processed within the very same tick.

Ships check on their own whether they are able to do something (`TaskLifecycle::create_tasks` in `ship_ai`), so behaviors can't get around it either. If a command is meant for many ships, those that can't do it continue with whatever they were doing.

There are no ticks whilst the game is paused, so commands have to wait until it continues. `SetPaused` is the only exception.

#### Why they are special
Commands only use persistent ids and can be serialized, so they mean the same thing on every machine. Since the same commands always lead to the same universe, sending them to everyone else is all that's necessary for [multiplayer](../../docs/technical/networking.md). They could also be written into a file in order to watch a replay.

#### Adding new commands
1. Add a variant to `PlayerCommand`
2. Fix the compile error inside `execute_commands`. Don't forget to check the owner, and whether everything else inside the command makes sense. It might come from somebody with different data files, or from somebody who wants to crash your game.
3. Add it to the tests in `execution.rs`, which make sure that nobody else is able to use it on your property

#### Adding new tasks
`RequestedTask` lists what players can tell their ships to do. It isn't the same as `TaskKind`, since nobody should be able to ask for the steps in between, such as `UseGate`.
1. Add a variant to `RequestedTask`, but only if it's something a player would ask for
2. Fix the compile error inside `TaskResolver`, which turns persistent ids into entities
3. Add it to the tests in `requested_task.rs`, both with ships that are able to do this and with something that doesn't make sense
