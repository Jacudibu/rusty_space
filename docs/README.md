# What's this Game going to be?

Rusty Space is an economy-heavy RTS and a sandbox at the same time. It plays the role of the user interface of a space colony: There are just icons and lines on your screen, but somewhere out there, real ships are doing whatever you've told them to.

Your colony wants to grow and prosper. Every sector you claim costs something for as long as you own it, so the bigger you get, the more you need. And sooner or later, somebody else is going to need the same things.

The main inspiration is X4, or rather its map screen.

## How far are we?
Some things in these docs are already part of the game, others are going to be, and a lot of them would just be nice to have. These marks tell which is which:

| Mark | Meaning |
|---|---|
| ✅ **Implemented** | It's part of the game, and works as described. |
| 🛠️ **Planned** | It's decided, and we want to work on it soon. |
| 💡 **Idea** | Nothing is decided yet. It might change completely, or never happen at all. |

- A mark at the top of a page counts for the entire page, and a mark below a heading for that section. Whatever has its own mark in there is an exception.
- Open questions and comparisons with other games don't have any marks.
- Whoever implements something changes its mark in the same pull request.

## Goal
🛠️ **Planned**

Grow and prosper. Nobody wins, it just goes on. [Running costs](design/running_costs.md) make that a challenge, and lead to conflict.

## Start
🛠️ **Planned**

The rules are always the same. What kind of game it's going to be only depends on the spawn settings of the universe:

- **Tiny pockets of space:** Every faction starts in its own little corner of an otherwise empty map.
- **Small fish, huge universe:** Everything has already been developed by others, and players start with a single ship and some money. That needs [AI factions](design/factions.md#ai-factions) first.

✅ **Implemented:** Every game starts on a [random map](design/map.md#random-maps), in a tiny pocket of space: a single solar system with an asteroid belt. All players have is a [colony on a planet](design/raw_resources/terrestrial_planets.md#starting-on-a-planet), one ship for mining, one for trading and one for building. Nobody else is around yet. This is how they get from there to the rest of the universe:

1. Mine the first asteroids, and bring energy cells to the [generator](design/sector_claiming.md#generators). It's on the other side of the star.
2. Build stations for refined metals and wafers.
3. Build a shipyard, and more ships.
4. Open the [gates](design/map.md#gates) of the first sector. The ones to its own cluster are a lot cheaper than all the others, but nobody knows what's behind them.
5. Expand.

Whoever doesn't want to start from almost nothing may choose more ships and some stations, and also what their map is [going to be like](design/map.md#map-settings). With stations, the generator is already running.

## What's already there?
✅ **Implemented**

- Ships that trade, mine, harvest gas and construct stations on their own, or do whatever players tell them to. Every ship has a role, and its owner gets to choose
- Stations with production, storage, docking bays and shipyards. Players can place new ones, choose [which modules](design/stations.md#station-window) they have at any time, create [icons](design/stations.md#station-icons) for them, and order ships that they've designed on their own
- [Production chains](design/items_and_progression.md) that start with raw resources, and lead to better station modules. There are three tiers of these so far
- A [workforce](design/workforce_and_crew/overview.md) in every station with production or shipyard modules. The happier they are, the faster they work
- [Random maps](design/map.md#random-maps) with asteroids, stars, planets and gas giants. They consist of small clusters, all of them connected by gates
- [Colonies](design/raw_resources/terrestrial_planets.md#colonies) on planets, with mines, farms, power plants and other buildings that don't exist in space
- Ancient [generators](design/sector_claiming.md#generators) that need energy cells all the time. Whoever delivers them owns the sector, and all the stations inside. [Upgrades](design/sector_claiming.md#upgrades) get more out of it, as long as somebody delivers their goods
- Closed [gates](design/map.md#gates) that open once somebody has delivered enough goods, and can't be closed again. The further away from the start they are, the more advanced goods they need. The map grows whenever one of them opens
- [Cargo crates](design/map.md#cargo-crates) with everything that's been dropped, or that's left of a destroyed ship. Everyone may take it
- [Wrecks](design/map.md#wrecks) of destroyed ships. Tractor beams tug them to a station that [recycles](design/stations.md#recycling) them
- [Combat](design/warfare.md#combat) between ships, with shields, ammunition and visible shots. Damaged ships retreat and get [repaired](design/warfare.md#repairs), and civilians flee. Stations and colonies can be [destroyed](design/warfare.md#buildings), but also [defend themselves](design/warfare.md#defenses). So far, there's no way to start a war with other players
- [Evil Gates](design/warfare.md#evil-gates) that send out enemies. They are only there for testing, and players have to place them on their own
- An [overview](design/artistic_vision.md#overview) of the whole map for everyone who zooms out far enough
- A window for [supply and demand](design/stations.md#supply-and-demand), which adds up what all stations inside a sector, a cluster or the universe make and need
- A list of all closed [gates](design/map.md#list-of-closed-gates), to compare and supply them without having to look for each of them on the map
- A main menu to start a new game, to continue the latest one, or to join somebody else
- Saving and loading
- Playing together with friends, a first version of [co-op](design/co_op.md)

## What's next?
🛠️ **Planned.** The economy comes first, the order of everything else isn't decided yet:

- The rest of the [economy](design/items_and_progression.md) with 44 goods, and one more tier of station modules
- [Warfare](design/warfare.md), ships and [fleets](design/warfare.md#fleets) are already able to fight. Fleets also replace their losses. Up next are refits
- More for [co-op](design/co_op.md). Friends are already able to join each other
- [AI factions](design/factions.md#ai-factions) that use the same commands as players

💡 **Idea:** Do it in this order. A building game works without any opponents, and an AI needs everything players are able to do anyway. The very first version could even go without money and combat: open a gate, claim the sector behind it, keep its generator running, and use whatever is in there to open the next one.

## Open Questions
Please ask before implementing something that depends on one of these. Most pages have a couple more of them.

- What gets built after the economy?
- What does a trading partner pay with if there's no [money](design/currency_favor.md)?
- What can be [automated](design/factions.md#automation), and what's always up to the player?
- Who is this game for? The page about our [target audience](design/target_audience.md) is still empty.

## Pages

### The Game
- [Factions](design/factions.md): What players and AI factions can do, automation, and what happens if they meet
- [Co-op](design/co_op.md): Playing together with friends
- [Map](design/map.md): Sectors, gates, and the lore behind them
- [Claiming Sectors](design/sector_claiming.md)
- [Running Costs](design/running_costs.md)
- [Money and Favor](design/currency_favor.md)
- [Items and Progression](design/items_and_progression.md): All goods and what they are made of, from flying scrap to fancy modules
- Raw Resources: [Asteroids](design/raw_resources/asteroids.md), [Gas Giants](design/raw_resources/gas_giants.md), [Planets](design/raw_resources/terrestrial_planets.md)
- [Stations](design/stations.md): Choosing their modules, and what they look like on the map
- [Ship Configuration](design/ship_configuration.md): Hulls, slots, modules, and the editor for them
- [Warfare](design/warfare.md): Weapons, fleets, ammunition, repairs, and how to take over a sector
- [Workforce and Crews](design/workforce_and_crew/overview.md), [Races](design/workforce_and_crew/races.md)
- [Artistic Vision](design/artistic_vision.md): What all of this looks like
- [Target Audience](design/target_audience.md)
- [Notes](notes.md): Everything that doesn't have its own page yet

### Behind the Scenes
- [Tasks](design/task_system.md): How ships know what to do
- [Inventories](inventory_requirements.md)
- [Networking](technical/networking.md): Multiplayer, and why the same save always has to lead to the same universe
- [Asset Structure](technical/asset_structure.md): Where items, recipes and mods live

### Other Games
What we like about them, and what we'd like to do differently: [X4](design/market_analysis/x4.md), [EVE Online](design/market_analysis/eve_online.md), [AI War](design/market_analysis/ai_war.md), [Starsector](design/market_analysis/starsector.md), [Prosperous Universe](design/market_analysis/prosperous_universe.md), [Mindustry](design/market_analysis/mindustry.md)
