# Running Costs
🛠️ **Planned**

Growing should be a challenge, and lead to conflict. That's why some things need goods for as long as they exist, and not just once in order to build them.

In X4, there's a claim module for every sector, but once that thing is built, there are no costs associated with it anymore. The main resource sink over there is an evil faction that attacks everyone. We [might need that too](factions.md#meeting-other-factions), but only later.

## Sectors
✅ **Implemented**

Factions need to claim a sector in order to build something in there. For that, they have to supply its [generator](sector_claiming.md#generators) with energy cells all the time.

It needs 10 of them per minute, and 2 more for every module that's built in the sector, instead of making stations themselves more expensive. These numbers are just a first guess, and defined in `crates/common/src/constants.rs`. That way, it's cheap to get started, but at some point, it's better to claim another sector than to put everything into a [single one](../notes.md#station-balancing).

## Population and Workforce
💡 **Idea**

Everyone who lives and works on a station needs [consumables](workforce_and_crew/overview.md#consumables).

## Maintenance
💡 **Idea**

Structures break down over time, and need to be repaired.

## Gates
✅ **Implemented:** [Opening a gate](map.md#gates) costs a lot of goods, but only once.

💡 **Idea:** Keeping gates open could cost something as well. But nobody can close them again, so what would happen if nobody pays?

## Which Goods?
✅ **Implemented:** Generators start with energy cells, which are made out of [sunlight](items_and_progression.md#t1-pure-scrap).

💡 **Ideas**
- Sunlight doesn't cost anything, so miners and refineries run out of work once everything has been built. That's going to change later on, with [generators](sector_claiming.md#generators) that need other goods as well, or with bigger modules that make them more resource hungry.
- If everything else needs different goods, each of them keeps another part of the economy busy. For example food for workers, and spare parts for maintenance.
