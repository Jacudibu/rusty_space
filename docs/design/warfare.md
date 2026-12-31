# Warfare
🛠️ **Planned** ([#152](https://github.com/Jacudibu/rusty_space/issues/152))

Blowing things up is fun, and a permanent reason to [produce something](running_costs.md#war). Factions can grow endlessly, so everything on this page has to work with hundreds of ships on each side.

Players are commanders. They design ships, send fleets, and keep them supplied. They tell hundreds of ships to clear out a sector, and don't have to aim or dodge with a single one of them.

# Combat
🛠️ **Planned** ([#29](https://github.com/Jacudibu/rusty_space/issues/29))

There are no projectiles in the simulation. A weapon that's ready to fire needs a target within its range and [firing arc](ship_configuration.md#slots), and the damage happens right away. Visible shots could be added [later](https://github.com/Jacudibu/rusty_space/issues/160), but only for the looks.

## Health
- **Shield:** Takes all damage first. It recharges on its own once the ship hasn't been hit for a while. Ships without a [shield generator](ship_configuration.md#internal-modules) don't have one.
- **Hull:** Doesn't recover on its own, and has to be [repaired](#repairs). Once it's gone, so is the ship.

Armor isn't a third layer. It's a module that adds hull points, and weight.

## Weapon Types

| Type | Strong against | Weak against | Range | Ammunition |
|---|---|---|---|---|
| **Beam** | Shields | Hull | Medium | None |
| **Kinetic** | Hull | Shields | Short | Some |
| **Explosive** | Large, slow ships and stations | Small, fast ships | Long | A lot |

Small ships also take less damage from large weapons, so the main guns of a destroyer are wasted on fighters.

All of these are fixed multipliers. Nothing ever misses by chance: with hundreds of ships it averages out anyway, and this way it's cheaper to simulate and easier to explain.

Together with the [hulls](ship_configuration.md#hulls), that makes mixed fleets worth it: Fighters beat destroyers, destroyers beat frigates, and frigates beat fighters.

# Supplies
## Ammunition
Ammunition is a regular good in the cargo hold of a ship, and all weapons share a single kind of it. That's one of the reasons why every hull has some space for cargo.

- ✅ **Implemented:** The [template](ship_configuration.md#templates) decides how much of it a ship should carry. New ships already have it on board, so shipyards need it on top of the materials.
- Once a ship runs low, it gets more at a station of its own faction.
- Without ammunition, kinetic and explosive weapons go silent. Beams keep on firing.

🛠️ **Planned**, but only for later: Supply ships. Transporters that belong to a fleet, and hand out ammunition without a station. That's what makes long sieges far away from home possible.

## Repairs
- **Ships** are repaired at shipyards, which needs materials. It's always cheaper and faster than building a new one, so retreating is worth it.
- **Stations** are repaired by builders, through a construction site. Shipyards don't repair stations, not even their own.

There are no repair tools for ships in the field, at least for now.

# Fleets
A fleet has a name and any number of ships, and receives orders as a whole. Players add ships to it, and take them out again. It's as fast as its slowest ship, so everybody arrives at the same time.

| Order | What the fleet does |
|---|---|
| **Move** | Flies somewhere |
| **Clear a sector** | Destroys everything hostile in there, including all stations |
| **Defend a sector** | Waits in there, and attacks everyone hostile who comes in |
| **Escort** | Follows a ship, and attacks whoever threatens it |

🛠️ **Planned**, but only for later: [Formations](https://github.com/Jacudibu/rusty_space/issues/37)

## Fleet Plans
💡 **Idea** for later

Players decide what a fleet should consist of, for example 40 Swarm Fighters, 10 Patrol Frigates and 2 Siege Destroyers. Whatever is missing gets ordered at a shipyard automatically, and joins the fleet once it's done. That way, losses are replaced without anybody having to think about it.

It's up to the fleet which ships it needs, so [templates](ship_configuration.md#templates) don't know anything about fleets. New warships that nobody has requested just wait for orders.

- Which shipyard builds the ships? The closest one, or the one with the shortest queue?
- Do replacements fly to the front one by one, or do they gather somewhere safe first?

## What Ships decide on their own
- **Targets:** Whatever their weapons are good against. Close ones come first.
- **Distance:** They stay at the range of their weapons, so ships with missiles hang back while kinetic ones get close.
- **Retreat:** With less than 30 % of their hull, or without any ammunition, they fly to a shipyard or station of their faction, and return to their fleet after that.
- **Civilians:** Traders, miners and builders flee to the closest friendly station once somebody attacks them, and avoid sectors with enemies.

🛠️ **Planned**, but only for later: All of these are just the defaults. [Standing orders](https://github.com/Jacudibu/rusty_space/issues/159) are going to change them for a faction, a template or a single ship.

# Buildings
- **Generators and gates** can't be damaged. They're ancient, and nobody knows how they work.
- **Stations** have hull points, and can be destroyed. Some of their goods and materials are left behind, just like with ships.
- **[Colonies](raw_resources/terrestrial_planets.md#colonies)** are safe for now.

So there are two ways to get rid of a neighbor:
- **Raid:** Clear their sector. It's fast, but nothing is left to capture.
- **Siege:** Defend their sector, so no energy cells get in. Once the [generator](sector_claiming.md#generators) is empty, whoever powers it gets the sector and all of its stations.

🛠️ **Planned**, once ships are able to fight: Stations build their own [turrets](https://github.com/Jacudibu/rusty_space/issues/153). They could be the same ones as those of ships.

# First Test
An example for developers: One large sector in the middle, where the ships of two factions clash. Behind it, each of them has a smaller sector that produces lots of resources very fast, and supplies its fleet with new ships and ammunition. They're at war from the beginning, and don't need an [AI](factions.md#ai-factions) for that. It shows whether combat, supplies and repairs work, and how many ships the simulation can handle.

Real threats come after that: swarms that attack everybody, factions of friends in [co-op](co_op.md#factions), and [AI factions](factions.md#ai-factions). All of them are wanted.

# Open Questions
- How do wars start and end? The first test only has two factions that are always at war.
- What happens to a fleet if all of its ships are gone?
- A single kind of ammunition is enough for now. Does it stay that way?
