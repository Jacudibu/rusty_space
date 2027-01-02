# Factions
Players control an entire faction, not just a single ship. In [co-op](co_op.md), they can either share one or have one each.

## What can a Faction do?
Everything players do to the universe is a [`PlayerCommand`](../../crates/player_commands/README.md).

✅ **Implemented**
- **Command ships:** A right click opens a menu with everything the selected ships are able to do there: move to that position, follow another ship, mine, harvest gas, dock, exchange goods, drop cargo, help at a construction site, or travel to the next sector. If only some of them are able to do it, the others continue with whatever they were doing. Goods can only be exchanged with stations, construction sites and ships of the same faction, but [cargo crates](map.md#cargo-crates) are there for everyone. Ships have to dock at stations and colonies for that, even if it's about materials for the next building of a colony. Everywhere else, it's enough to be close by.
- **Choose what to select:** A click selects the station or planet below the mouse, or whatever is in front if there is none. If there was more than one thing below the mouse, a small menu also lists everything else, starting with stations. Players can select a single thing, everything of the same kind, or all of it. Clicking anywhere else closes the menu. Right clicks open it as well, and a right click on one of the entries opens the menu for commands.
- **Plan their way:** Waypoints can be dragged around on the map, or removed through the same menu.
- **Cancel tasks**, **drop all cargo** and **destroy ships** in the window of the ship.
- **[Claim sectors](sector_claiming.md#generators):** Every generator has a box in its window that decides whether traders deliver energy cells to it. The menu for right clicks also sends ships there by hand, as long as they have some on board. Whoever powers a dormant generator owns the sector.
- **[Open gates](map.md#gates):** Closed gates list the goods they need in their window, together with a box that decides whether traders deliver them. The menu for right clicks sends ships there by hand. Once everything is there, a button opens the gate.
- **Build stations:** V lets players choose a position on the map, which is only possible in our own sectors. After that, a window opens to decide which [modules](stations.md#station-window) the new station consists of. The same window changes the modules of existing stations.
- **Give ships a job:** The window of a ship has a dropdown with every role it's equipped for: trading, mining, harvesting, constructing, recycling, guarding a sector, or just waiting for orders. If the ship still has something to do, its owner decides whether it should finish that first.
- **Assign ships to a building:** Some roles only trade for a single one. Players choose it from a list in the window of the ship, click on it on the map with "Pick station", or assign all selected ships at once with the menu for right clicks. Stations and generators list all ships that are assigned to them. If the building is destroyed or gets another owner, its ships wait for new orders.
  - **Suppliers** ([#145](https://github.com/Jacudibu/rusty_space/issues/145)) buy whatever a station, a colony or a [generator](sector_claiming.md#generators) needs. That includes the materials for new modules.
  - **Sellers** ([#146](https://github.com/Jacudibu/rusty_space/issues/146)) sell whatever a station has to offer.
  - **Station Traders** ([#147](https://github.com/Jacudibu/rusty_space/issues/147)) do both.
  - Trades with a profit always come first. Every Supplier and Station Trader has a box that decides what happens if there aren't any: either they deliver whatever is needed anyway, or they wait. It's ticked by default. Nobody sells anything without a profit.
- **Recyclers** look for [wrecks](map.md#wrecks) on their own, and tug them close to a station with a [recycling module](stations.md#recycling). It's always the one that's the closest to the wreck, unless they are assigned to a station. They need a [tractor beam](ship_configuration.md#tools), and stay away from sectors with enemies.
- **[Design ships](ship_configuration.md#templates):** T opens a window where players choose the hull and the equipment of their own ships, and the role that new ones start with. Every faction already has a few of them at the start.
- **Order ships** in the window of a station with a shipyard, by choosing one of these designs. It lists the required materials, and what's missing. Everything that isn't under construction yet waits in a queue, where orders can be moved forward or removed. If materials are scarce, they are kept for the first ship in the queue, and the ones behind it may only use what's left.
- **[Command fleets](warfare.md#fleets):** Put ships into fleets, and send them to clear or defend a sector, or to escort a ship. G opens a list of all fleets. Players also decide [what they consist of](warfare.md#fleet-plans), and shipyards replace everyone who's missing.

💡 **Idea**
- **Keybindings for commands:** The menu always opens, even if there's only a single thing to choose from. Later on, keybindings could be faster.
- **Decide what a station buys and sells** ([#33](https://github.com/Jacudibu/rusty_space/issues/33)): For now, that only depends on its modules.
- **Fly in formation** ([#37](https://github.com/Jacudibu/rusty_space/issues/37))

## AI Factions
🛠️ **Planned** ([#32](https://github.com/Jacudibu/rusty_space/issues/32))

AI factions are able to do pretty much everything players can do, and vice versa. Under the hood, it's the same functionality, and both of them use the same commands. The only difference is whether an AI made a decision, or somebody clicked on something.

✅ **Implemented:** Commands already know which faction they belong to, and nobody is able to command the ships and stations of somebody else. What's missing is an AI that sends them.

💡 **Idea:** They are on equal terms with players, and not as all-powerful as in [AI War](market_analysis/ai_war.md).

## Automation
🛠️ **Planned**

It's super important that players can automate things to some degree, otherwise they'd get tedious quickly.

✅ **Implemented:** Ships look for the next trade, asteroid, gas giant or construction site on their own. Stations figure out what they have to buy, and what they can sell.

💡 **Ideas**
- Stations order the ships they need on their own.
- The AI of a faction is made out of many small pieces, and players can switch on whichever ones they like. As the game is the [user interface of a colony](artistic_vision.md#the-user-interface-of-a-colony), these could be programs that get installed on it.

## Meeting other Factions
💡 **Idea**

- When a [gate](map.md#gates) opens, another faction might suddenly show up. That could either be a crisis that players have to overcome, or a new trading partner.
- Factions want to keep hostile units outside their sectors. Some might already get angry if somebody claims a sector right next to them (see [sector ownership](map.md#sector-ownership)).
- [Favor](currency_favor.md) is a way to measure how much factions like each other.
- We might need an evil faction later on, one that just attacks everybody. In X, it's the main resource sink. We already have two candidates: [space bugs](../notes.md#station-balancing) and an [AI with its own zerg swarm](workforce_and_crew/races.md#ai-zerg). The latter could be an interface like ours that lost its colony, but still tries to grow and prosper. Until then, there are [Evil Gates](warfare.md#evil-gates) for testing.

## Open Questions
- What can be automated, and what's always up to the player?
- What do AI factions want, besides expanding and building ships?
- Factions are able to [lose all of their sectors](sector_claiming.md#generators). Are they wiped out after that, including those of players?
- Can players from different factions fight each other?
