# multiplayer
Lets multiple players share the same universe. What that's supposed to be like is described in [co-op](../../docs/design/co_op.md), and the reasons behind all of this in [networking](../../docs/technical/networking.md).

Everyone calculates the entire universe on their own. The only thing they need to agree on is what players do, and when that happens. That's up to the host: It decides which `PlayerCommand`s are executed in which tick, calculates that tick, and tells everyone else about it. Clients do exactly the same thing, just a bit later.

Other crates don't have to know about any of this, as long as they stick to the rules for [determinism](../../docs/technical/networking.md#determinism) and only change the universe with a `PlayerCommandWriter`.

- `connection`: Hosts, joins and leaves a game whenever there's a `MultiplayerCommand`, and exchanges packets with other computers.
- `status`: What's going on right now (`MultiplayerStatus`) and who's playing (`Players`), so that the UI is able to display it.
- `player_name`: What everyone is called (`PlayerName`).
- `version`: Makes sure that everyone uses the same rules.
- `host`: Exists while others are able to join (`Host`). Sends them the universe and every single tick, and collects their commands.
- `client`: Exists while we are playing in the universe of somebody else (`Client`). Only starts ticks for which it has already received all commands.
- `protocol`: The messages they send to each other, and what they look like as bytes.
- `checksum`: Turns the universe into a single number, in order to find out whether it's still the same one.
- `tick_limit`: Stops the time before Bevy starts a tick that isn't supposed to happen yet.

Only `connection` knows how packets get to another computer, and uses UDP for that. `Host::start` and `Client::start` prepare everything else. If players are supposed to find each other in some other way, such as through Steam, that's the only part that has to change.

#### What happens to a command
1. `PlayerCommandWriter` puts it into the `CommandOutbox` if we are a client, and we send it to the host. The host executes its own commands during its next tick, just like in single-player.
2. The host adds the faction of whoever sent it, so nobody is able to do something in the name of someone else.
3. At the start of the next tick, the host sends all of its commands to everyone, and executes them.
4. Clients execute them in the same tick and in the same order. The host also tells them how many of these are their own ones, so that the UI knows which ones are still [pending](../player_commands/README.md#until-it-happens).

Pausing works in the same way, but it happens in between two ticks. That's why it has its own message.

#### Joining
It doesn't matter whether the client is in a universe of its own or in the main menu, which is where the UI offers to join.

1. The client tells the host which version of the game it is using: the current commit, and a checksum of `assets/data`. If it's a different one, it gets an explanation and leaves. That's why these two messages must never change. Its name follows in a separate message, and the host only looks at that if the versions are the same.
2. The host doesn't start any more ticks, and sends a copy of its universe. That's the same data as in a save file, but a lot smaller.
3. The client loads it, just like a save file, and tells the host once that's done.
4. The host continues. It never has to load anything itself.

The same thing happens to everyone if the host loads a save file.

#### Staying together
- Messages don't arrive at a constant pace. Clients wait if the next tick isn't there yet, so there's always just enough in reserve for the quality of their connection. If they are too far behind, they are a bit faster until they've caught up.
- If somebody's computer is too slow for that, the host waits for them. Otherwise, it would take longer and longer until something happens after they've clicked on it.
- Once per second, the host adds a checksum. If a client gets another result, it asks for a new copy of the universe. Right before loading it, it writes both of them into `saves/out_of_sync`. They are readable save files of the same tick, so any tool that compares text shows what's different. Whenever that happens, there's a bug in the simulation.
- The host tells everyone about all [players](../../docs/design/co_op.md#players) whenever something about them has changed. This has nothing to do with the simulation, so it doesn't have to happen in a specific tick.
- If the host removes somebody, they get the same message as somebody with another version, and leave on their own. If they don't, the host ends the connection after 10 seconds. Until they've been let back in, nobody with the same `Origin` is able to join, which is their IP address, or their network in case of IPv6.
- Without a connection, clients end up in a paused game of their own, and may do with it whatever they want.

#### Tests
`tests/multiplayer` runs multiple games in the same process. `Network` connects them, and is able to delay or lose packets. If you add a new command or something else that players are able to do, use it in `everyone_ends_up_with_the_same_universe`. `connection.rs` uses real sockets, but never leaves the computer.
