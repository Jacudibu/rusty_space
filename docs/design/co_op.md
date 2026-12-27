# Co-op
🛠️ **Planned** ([#25](https://github.com/Jacudibu/rusty_space/issues/25))

Friends build up a colony together. That's what gets built next. How all of them end up with the same universe is explained in [networking](../technical/networking.md).

## Joining a Game
✅ **Implemented**

One player hosts the game, and the others join. That's possible at any time, even if the game has already been running for hours: They download the entire universe from the host, and everything stands still until they are done. Whoever loses their connection gets back in the same way.

- Hosting happens in the game menu (Escape), as it's always about the current game. Joining happens in the main menu. `--host` and `--join` do the same thing right away when starting the game.
- Any game can be hosted, no matter whether it's a new one or comes from a save file.
- Friends join with the IP address of the host. Over the internet, that only works if the host opens a port in their router (UDP 24550), or if everybody uses a VPN.
- Everybody needs the same version of the game, and the same files in `assets/data`. If something is different, they are told right away, instead of ending up in another universe later on.
- There's no password. Everyone who knows the address and has the same version is able to join, and the host is able to [remove](#players) them again.

## Players
✅ **Implemented**

The game menu shows a list of all players:
- Their **names**. Everyone types in what they'd like to be called before they host or join a game, and doesn't have to do that again the next time. If two of them have the same name, one of them gets a number.
- Their **latency**, which is how long it takes until there's an answer from the host. That includes the time both computers need for their current frame.
- Whether they are still joining, or too slow.

If the game stands still, everybody always sees the reason, even while the menu is closed: who has **paused** it, or who everyone is **waiting** for, because they are still loading the map or have to catch up.

The host is able to **remove** somebody from the game, for example if nobody wants to wait for them anymore. They keep the universe as a paused game of their own, and aren't able to join again until the host lets them back in, or hosts a new game. Without accounts, they are recognized by their IP address. Friends who live together and share the same one can't join either during that time, but whoever is already playing isn't affected.

## Factions
Friends are able to share a faction, or to have one each.

Right now, everybody belongs to the faction of the host. All of them are able to command everything, and if two of them want something else from the same ship, the last command counts.

💡 **Idea:** Separate factions need a [start](../README.md#start) for each of them first, and rules for what they are allowed to do at the stations of somebody else.

## Playing Together
How it works right now, which might still change:
- Everybody is able to pause the game.
- Everybody is able to save the game, since the entire universe is on their own computer anyway. Only the host is able to load another one, and everyone else follows.
- If somebody's computer is too slow, everyone waits for it.
- If the host leaves, no matter whether that's to the main menu or because they've closed the game, everyone else keeps the universe as a paused game of their own. They may continue alone, save it, or host it themselves.

💡 **Idea:** Add a chat, or a way to point at something on the map.

## Open Questions
- How do friends find the host over the internet, without having to open a port? An invite code or Steam would be more convenient than an IP address.
- Can players from different factions [fight each other](factions.md#open-questions)?
