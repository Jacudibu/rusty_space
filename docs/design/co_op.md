# Co-op
🛠️ **Planned** ([#25](https://github.com/Jacudibu/rusty_space/issues/25))

Friends build up a colony together. That's what gets built next. How all of them end up with the same universe is explained in [networking](../technical/networking.md).

## Joining a Game
One player hosts the game, and the others join. That's possible at any time, even if the game has already been running for hours: They download the entire universe from the host, and everything is paused until they are done. Whoever loses their connection gets back in the same way.

💡 **Ideas**
- Any game can be hosted, no matter whether it's a new one or comes from a save file.
- Everybody needs the same version of the game, and the same files in `assets/data`. If something is different, they are told right away, instead of ending up in another universe later on.

## Factions
Friends are able to share a faction, or to have one each.

💡 **Idea:** The first version only has shared ones. Everybody is able to command everything, and if two of them want something else from the same ship, the last command counts. Separate factions need a [start](../README.md#start) for each of them first, and rules for what they are allowed to do at the stations of somebody else.

## Playing Together
💡 **Ideas**
- Everybody is able to pause the game, and the others see who did it.
- There's a list with the names of everyone who's playing. A chat, or a way to point at something on the map, could follow later.
- Everybody is able to save the game, since the entire universe is on their own computer anyway. Only the host is able to load another one.
- If the host leaves, the game is over for everyone else as well. But whoever has saved it is able to host it the next time.

## Open Questions
- How do friends find the host? An IP address is the simplest way, but over the internet, it only works if the host opens a port or everybody uses a VPN. An invite code or Steam would be more convenient.
- Can players from different factions [fight each other](factions.md#open-questions)?
