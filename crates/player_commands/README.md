# player_commands
Everything a player can do to the universe is a `PlayerCommand`. No matter whether it's caused by the mouse, the keyboard or the UI, they are all sent through the `PlayerCommandWriter`.

Behaviors of ships and everything else that's part of the simulation doesn't need any of this.

#### What happens to a command
1. `PlayerCommandWriter` adds the faction of the local player and sends it as a `PlayerCommandMessage`.
2. At the start of the next tick, `SimulationSystems::PlayerCommands` (common) checks whether the faction is allowed to do this. If it isn't, the command is ignored and there's a warning in the log.
3. Commands are then translated into the messages the simulation is using internally, which will be processed within the very same tick.

There are no ticks whilst the game is paused, so commands have to wait until it continues. `SetPaused` is the only exception.

#### Why they are special
Commands only use persistent ids and can be serialized, so they mean the same thing on every machine. Since the same commands always lead to the same universe, sending them to everyone else is all that's necessary for [multiplayer](../../docs/technical/networking.md). They could also be written into a file in order to watch a replay.

#### Adding new commands
1. Add a variant to `PlayerCommand`
2. Fix the compile error inside `execute_commands`. Don't forget to check the owner!
3. Add it to the tests in `execution.rs`, which make sure that nobody else is able to use it on your property
