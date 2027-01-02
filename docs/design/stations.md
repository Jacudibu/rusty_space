# Stations
Stations are hexagons with a flat side at the bottom. They consist of [modules](items_and_progression.md#tiers-of-station-modules), and it's up to their owner which ones.

## Overview
✅ **Implemented**

A click on a station shows the most important things at a glance: its hull, how much storage is in use, who's docked, how happy the [workers](workforce_and_crew/overview.md) are going to be, and whether anything is idle or missing. A click on one of these opens the details next to it. It always starts with the goods, with a single row for everything that's in stock, bought or sold. Ships and colonies work the same way.

## Station Window
✅ **Implemented**

There's a single window to put together new stations and to change existing ones.

A new station starts on the map: players choose its position first, and an empty station shows up over there right away. If there's something to orbit around, it immediately starts to move. Then the window opens to decide about everything else. Whoever presses Discard or closes the window without adding any modules gets rid of the empty station again.

- **Modules:** A table with one row for everything a station could make, plus storage, docking bays, shipyards, [recycling](#recycling) and [defenses](warfare.md#defenses). Every tier has its own column with a − and a +, and Ctrl changes five modules at once. Storage and docking bays are always at the bottom. Everything else can be added as an empty row, which stays there until players remove it or press Apply. Each row also tells how much it makes per minute, now and once everything is built.
- **Balance:** Everything the station is going to sell and buy per minute, without the bonus from [happy workers](workforce_and_crew/overview.md). If the station could make something on its own instead of buying it, there's a button for that.
- **Build order:** One entry for each new module. If players add another one of the same type, it's a separate entry at the end, so there may be something else in between. They move them up and down to choose what gets built first, and Ctrl moves them all the way to the top or the bottom. That also works for the module that's under construction right now: it keeps its progress, and continues once it's its turn again. An x removes a single entry. If that's already under construction, everything it has used so far is lost.
- **Materials** for all of that, and how many energy cells the [generator](sector_claiming.md#generators) is going to need.

At the top, there's the name of the station, how many modules it has, and how many are queued. A click on the name allows to change it.

Nothing happens until players press Apply, and then all changes are requested at once.

A − and a + in the same row belong together: The old modules keep on working until all the new ones in that row are done, and are torn down after that. That's how stations get better modules without a break in between. If there's only a −, the module is [torn down](items_and_progression.md#tearing-down-modules) right away.

💡 **Idea:** Blueprints. Players decide what a station should sell, and get a list of all the modules it takes. Several stations may share the same blueprint, and all of them can be updated at once.

## Recycling
✅ **Implemented** ([#158](https://github.com/Jacudibu/rusty_space/issues/158))

Recycling modules take [wrecks](map.md#wrecks) apart, one after another. Each module extracts a few items at a time. That needs a lot of energy cells, and the sector needs to have [power](sector_claiming.md#generators). There are no workers involved.

Each module has its own tractor beam, which pulls in a single wreck and holds it right next to the station until there's nothing left of it. All the others stay outside until it's their turn, because stations have no storage for wrecks. The range is three times as wide as the station, and shown as a circle as soon as players select it. It doesn't matter if a ship has dropped the wreck or if it was destroyed right there, whatever is the closest goes first. The beams need power as well.

Parts stay inside the wreck until they've been extracted. So if the station is destroyed, or loses its module or its power, the rest of the wreck stays where it is, and anyone may take it somewhere else.

| Module | Extracts | Uses |
|---|---|---|
| T1 | 20 items every 10 seconds | 20 energy cells each time |
| T2 | 30 items every 5 seconds | 20 energy cells each time |

Between 10 % and 30 % of the materials a ship was made of can be recovered, [depending on the wreck](map.md#wrecks), plus all the cargo that's still inside. Ammunition isn't a part of the ship. The station sells everything it has no other use for. If there isn't enough space, the module waits until there is.

## Station Icons
✅ **Implemented**

By default, stations show whatever they are selling. Players can also create their own icon in a popup on top of the station window:

- **Main icon:** Any good, a simple sign such as an arrow, a star or a number, any ship module, or one of a couple of other things, such as a ship, a shipyard or a cargo crate. It can be moved, but always has the same size.
- **Sub-icons:** Up to six smaller ones on top of it. They can be all the same things. Players move them with the mouse, and change their size by dragging one of the corners. Whoever drags one of them far out of the station gets rid of it.

Icons always stay inside the outline of the station. Just like the modules, a new icon has to wait for Apply.

🛠️ **Planned:** The same for [ships](artistic_vision.md#custom-ship-icons).
