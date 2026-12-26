# Co-op
🛠️ **Planned** ([#25](https://github.com/Jacudibu/rusty_space/issues/25))

Friends build up a colony together. That's what gets built next. How all of them end up with the same universe is explained in [networking](../technical/networking.md).

## Joining a Game
✅ **Implemented**

One player hosts the game, and the others join. That's possible at any time, even if the game has already been running for hours: They download the entire universe from the host, and everything stands still until they are done. Whoever loses their connection gets back in the same way.

- Both can be done below the buttons for saving and loading, or with `--host` and `--join` when starting the game.
- Any game can be hosted, no matter whether it's a new one or comes from a save file.
- Friends join with the IP address of the host. Over the internet, that only works if the host opens a port in their router (UDP 24550), or if everybody uses a VPN.
- Everybody needs the same version of the game, and the same files in `assets/data`. If something is different, they are told right away, instead of ending up in another universe later on.
- There's no password. Everyone who knows the address and has the same version is able to join.

## Factions
Friends are able to share a faction, or to have one each.

Right now, everybody belongs to the faction of the host. All of them are able to command everything, and if two of them want something else from the same ship, the last command counts.

💡 **Idea:** Separate factions need a [start](../README.md#start) for each of them first, and rules for what they are allowed to do at the stations of somebody else.

## Playing Together
How it works right now, which might still change:
- Everybody is able to pause the game.
- Everybody is able to save the game, since the entire universe is on their own computer anyway. Only the host is able to load another one, and everyone else follows.
- If somebody's computer is too slow, everyone waits for it. The others see how many of them they are waiting for.
- If the host leaves, everyone else keeps the universe as a paused game of their own. They may continue alone, save it, or host it themselves.

💡 **Ideas**
- There's a list with the names of everyone who's playing, and everybody sees who has paused the game. A chat, or a way to point at something on the map, could follow later.

## Open Questions
- How do friends find the host over the internet, without having to open a port? An invite code or Steam would be more convenient than an IP address.
- What happens if everyone has to wait for the same person all the time? The host could be able to remove them from the game.
- Can players from different factions [fight each other](factions.md#open-questions)?
