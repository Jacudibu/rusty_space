# Running Costs
🛠️ **Planned**

Growing should be a challenge, and lead to conflict. That's why some things need goods for as long as they exist, and not just once in order to build them.

In X4, there's a claim module for every sector, but once that thing is built, there are no costs associated with it anymore. The main resource sink over there is an evil faction that attacks everyone. We [might need that too](factions.md#meeting-other-factions), but only later.

## Sectors
✅ **Implemented**

Factions need to claim a sector in order to build something in there. For that, they have to supply its [generator](sector_claiming.md#generators) with energy cells all the time.

It needs 10 of them per minute, and 2 more for every module that's built in the sector (or for five [defense modules](warfare.md#defenses)), instead of making stations themselves more expensive. These numbers are just a first guess, and defined in `crates/common/src/constants.rs`. That way, it's cheap to get started, but at some point, it's better to claim another sector than to put everything into a [single one](../notes.md#station-balancing).

🛠️ **Planned**, but only for later: Owners can also [upgrade](sector_claiming.md#upgrades) their generators. That's optional, and needs better goods all the time.

## Workforce
✅ **Implemented**

Everyone who works in a production or shipyard module wants [consumables](workforce_and_crew/overview.md#consumables): food, tools or lab supplies, and gadgets. They work without them, but with all three of them, they are twice as fast. Every module needs one of each per minute.

## War
✅ **Implemented** for ships, 🛠️ **planned** for stations, see [warfare](warfare.md)

Ships and stations that blow up have to be replaced, damaged ones have to be repaired, and weapons need ammunition. As soon as there's a way to start a war, that's going to be one of the main reasons to produce something.

## No Maintenance
Structures don't break down over time. Having to repair something everywhere is just annoying. Generators do the same job, but in a single place for every sector.

## Gates
✅ **Implemented:** [Opening a gate](map.md#gates) costs a lot of goods, but only once.

💡 **Idea:** Keeping gates open could cost something as well. But nobody can close them again, so what would happen if nobody pays?

## Which Goods?
✅ **Implemented:** Generators start with energy cells, which are made out of [sunlight](items_and_progression.md#made-in-t0-modules).

🛠️ **Planned:** Sunlight doesn't cost anything, so miners and refineries run out of work once everything has been built. [Upgrades](sector_claiming.md#upgrades) for generators are going to change that, because they need other goods for as long as they run.

Everything else needs different goods, so each of them keeps another part of the economy busy:

- ✅ **Implemented:** Food, tools, lab supplies and gadgets for the workforce.
- 🛠️ **Planned:** Ammunition for war.
