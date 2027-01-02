# Warfare
🛠️ **Planned** ([#152](https://github.com/Jacudibu/rusty_space/issues/152))

Blowing things up is fun, and a permanent reason to [produce something](running_costs.md#war). Factions can grow endlessly, so everything on this page has to work with hundreds of ships on each side.

Players are commanders. They design ships, send fleets, and keep them supplied. They tell hundreds of ships to clear out a sector, and don't have to aim or dodge with a single one of them.

✅ **Implemented:** Ships are able to [fight](#combat) each other and to destroy [stations and colonies](#buildings), but only between factions that are at war. Players are still at peace with each other. Right now, the only enemies are the ones that come out of [Evil Gates](#evil-gates), and those in a [universe for testing](#first-test).

# Combat
✅ **Implemented** ([#29](https://github.com/Jacudibu/rusty_space/issues/29))

There are no projectiles in the simulation. A weapon that's ready to fire needs a target within its range and [firing arc](ship_configuration.md#slots), and the damage happens right away. The [visible shots](https://github.com/Jacudibu/rusty_space/issues/160) are only there for the looks.

- Every gun picks its own target, no matter what the ship is doing. Only [weapons](ship_configuration.md#slots) prefer the one the ship wants to attack, because that's where it's pointing.
- All guns that are ready fire within the same tick, one after another. If somebody else has already destroyed the target, the gun keeps its shot for the next one.
- Ships that are docked or inside a gate can't be hit, and don't fire either.
- Destroyed ships leave some of their cargo behind in a [cargo crate](map.md#cargo-crates). 30 % of them leave a [wreck](map.md#wrecks) instead, which is the only way to get some of their parts back.

## Health
- **Shield:** Takes all damage first. It recharges on its own once the ship hasn't been hit for 10 seconds, and is back at full strength 20 seconds later. Ships without a [shield generator](ship_configuration.md#internal-modules) don't have one.
- **Hull:** Doesn't recover on its own, and has to be [repaired](#repairs). Once it's gone, so is the ship.

Armor isn't a third layer. It's a module that adds hull points, and weight.

Damaged ships have a small bar for each of them above their hull, unless they are docked. So do damaged stations and colonies.

## Weapon Types

| Type | Strong against | Weak against | Range | Ammunition |
|---|---|---|---|---|
| **Beam** | Shields | Hull | Medium | None |
| **Kinetic** | Hull | Shields | Short | Some |
| **Explosive** | Large, slow ships and stations | Small, fast ships | Long | A lot |

"Strong" means 150 % of the damage, and "weak" 50 %.

Small ships also take less damage from large weapons, so the main guns of a destroyer are wasted on fighters: a target that's one size smaller than the weapon only takes 40 % of the damage, and one that's two sizes smaller 16 %.

All of these are fixed multipliers. Nothing ever misses by chance: with hundreds of ships it averages out anyway, and this way it's cheaper to simulate and easier to explain.

Together with the [hulls](ship_configuration.md#hulls), that makes mixed fleets worth it: Fighters beat destroyers, destroyers beat frigates, and frigates beat fighters. That's the case for fleets that cost about the same, which is 16 fighters for every 4 frigates or a single destroyer. There's a test for that, so it still works after somebody has changed the numbers.

# Supplies
## Ammunition
Ammunition is a regular good in the cargo hold of a ship, and all weapons share a single kind of it. That's one of the reasons why every hull has some space for cargo.

- ✅ **Implemented:** The [template](ship_configuration.md#templates) decides how much of it a ship should carry. New ships already have it on board, so shipyards need it on top of the materials.
- ✅ **Implemented:** Ships that guard a sector get more at a station of their own faction. They go there once they've got less than half of what their template says and nobody is left to fight, or right away if [nothing is left at all](#what-ships-decide-on-their-own).
- ✅ **Implemented:** Without ammunition, kinetic and explosive weapons go silent. Beams keep on firing.

🛠️ **Planned**, but only for later: Supply ships. Transporters that belong to a fleet, and hand out ammunition without a station. That's what makes long sieges far away from home possible.

## Repairs
- ✅ **Implemented:** **Ships** are repaired at the shipyards of their own faction, as long as these have [power](sector_claiming.md#generators). It's always cheaper and faster than building a new one, so retreating is worth it: Getting a ship with a single hull point back into shape costs half of its materials and half of the time, and less if it isn't damaged as much. If the shipyard doesn't have enough materials, it repairs as much as it can.
  - Materials are used as soon as the repairs begin, so they can't be cancelled anymore after that.
  - Ships leave the docking bay once they are done, so it's the turn of the next one.
  - A shipyard can repair as many ships as fit into its docking bays, and still builds new ones at the same time.
- ✅ **Implemented:** **Stations** are repaired by builders, through a [construction site](stations.md). Shipyards don't repair stations, not even their own.
  - Damaged stations ask for that on their own, once nobody has fired at them for 10 seconds.
  - Just like with ships, a full repair costs half of the materials and half of the time it takes to build all of its modules, and less if it isn't damaged as much.
  - Repairs come before new modules. Hull points return bit by bit, so half-finished repairs already help.
  - If there's more damage in the meantime, it's repaired right after that.
  - [Colonies](raw_resources/terrestrial_planets.md#colonies) repair themselves, just like they build everything else. Buildings that are already destroyed don't come back.

There are no repair tools for ships in the field, at least for now.

# Orders for single Ships
✅ **Implemented**

- **Attack Target**, or **Bombard Planet:** A right click on an enemy, no matter if it's a ship, a station or a colony. Ships follow their target wherever it goes, until nothing is left of it, it docks somewhere, it gets a new owner who isn't an enemy, or they run out of ammunition.
- **Repair:** A right click on an own shipyard. The ship docks there and gets [repaired](#repairs).
- **Guard Sector:** A [role](factions.md#what-can-a-faction-do) for everyone who's armed. They attack all enemy ships inside their sector, then all enemy [stations](#buildings), and stay in there, no matter who flees. If there's nobody, they wait where they are, or get [ammunition](#ammunition) and [repairs](#repairs) if they need any.

# Fleets
✅ **Implemented:** A fleet has a name and any number of ships, and receives orders as a whole. Players add ships to it, and take them out again. It's as fast as its slowest ship, so everybody arrives at the same time.

G opens a list of all fleets. A click selects one of them, and its window shows what it's doing and how it's holding up. All warships that are selected join a new fleet right away.

| Order | What the fleet does |
|---|---|
| **Move** | Flies somewhere, and ignores everyone on the way |
| **Attack** | Goes after a single ship, station or colony until there's nothing left of it. If a ship hides inside a station, the fleet attacks everything around it, including the station |
| **Clear a sector** | Destroys everything hostile in there, including all stations. After that, it defends the sector, unless there's another order |
| **Defend a sector** | Waits in there, and attacks everyone hostile who comes in |
| **Escort** | Follows a ship, and attacks all enemy ships close to it |

- **Orders** are a right click on the map, just like those of a single ship. Without one, a fleet waits where it is, and attacks everyone hostile in its sector.
- **Queue:** A new order comes after all the others, and Ctrl puts it first, just like for a single ship. The window of the fleet lists all of them, and each one can be cancelled. Defending and escorting never end on their own, so they stop as soon as something else comes after them.
- **Everyone else** has to catch up first: ships that have just joined, or that come back from a shipyard. They fly there one by one, so players have to secure their supply lines.
- **Supplies:** Players decide for every fleet whether its ships may leave to reload, and whether they may retreat. That's for fleets which are stuck behind enemy lines, where nobody would survive the way back. They also decide how much is left of a ship's hull when it retreats, from 10 to 90 %.
- **Resupply and Repair All Ships** is a button for the break between two fights. Everyone who's damaged or has used any ammunition flies to the closest station that's able to help, even if the fleet usually doesn't allow that. The others stay where they are. Once everyone is back, the fleet continues with its orders. Nobody waits for a ship if no station is able to help it.
- Fleets without any ships stay around until players disband them. If they do, all of its ships wait for orders.

🛠️ **Planned**, but only for later: [Formations](https://github.com/Jacudibu/rusty_space/issues/37)

## Fleet Plans
✅ **Implemented:** Players decide what a fleet should consist of, for example 40 Swarm Fighters, 10 Patrol Frigates and 2 Siege Destroyers. Losses are replaced without anybody having to think about it.

The button "Edit Fleet" is in the window of the selected fleet, and not in the list, so nobody hits it by accident. The editor compares the speed, hull, shield and damage of all these ships. It also shows what it takes to replace everyone who's missing.

Missing ships come from three places, in this order:

1. **Fleet Reserve** is a role for armed ships. They wait where they are until a fleet needs them, and it can be the default role of a [template](ship_configuration.md#templates). Everyone else who's idle never joins a fleet on their own.
2. **Spare ships** of other fleets. If players lower the numbers, nobody leaves right away. They stay and fight until another fleet needs them. Fleets without a plan don't have any spare ships.
3. **Shipyards** build the rest. Each of them has a checkbox for that, which is on by default. The orders of players always come first, and their materials aren't touched.

- The fleet that misses the largest share of its ships gets the next one, and it's the same for the templates within a fleet. While something is missing for the most urgent ship, its materials are kept, and others may use what's left.
- Replacements fly to the front one by one, so players have to secure their supply lines.
- Every fleet has a checkbox whether it requests any ships. If players turn it off, all replacements that are still on their way join the reserve instead.
- Ships for a fleet that's gone by the time they are finished also join the reserve.

## What Ships decide on their own
- ✅ **Implemented:** **Targets:** Whatever their weapons are good against. Close ones come first.
- ✅ **Implemented:** **Distance:** They stay at the range of their weapons, so ships with missiles hang back while kinetic ones get close. All weapons that point forward should be in range. Turrets only matter if there are none.
- ✅ **Implemented:** **Retreat:** With less than 30 % of their hull (their [fleet](#fleets) may have another limit), or without any ammunition, they fly to a shipyard or station of their faction. After that, they return to where they came from, or to their [fleet](#fleets).
  - That's the case for all armed ships in a fleet, and for those that guard a sector or hold their position, even while they attack somebody.
  - Without ammunition, ships with beams only leave if a station actually has some. They can still fight.
  - If nobody has the materials to repair them, they wait at their closest station. If there's no station at all, they keep on fighting.
  - Ships only decide to retreat once, in the moment it gets that bad. Whatever players tell them to do after that matters more, even if it's their end.
- ✅ **Implemented:** **Civilians:** Everyone else flees to the closest station of their faction once somebody starts to shoot at them, preferably to a sector without enemies. They stay docked until nobody armed is left in that sector, get repairs if that's possible, and continue with their work.
- ✅ **Implemented:** **Dangerous sectors:** Traders, miners, harvesters and builders don't look for work in sectors with armed enemies.
- They also don't fly through these sectors if there's another way.

🛠️ **Planned**, but only for later: All of these are just the defaults. [Standing orders](https://github.com/Jacudibu/rusty_space/issues/159) are going to change them for a faction, a template or a single ship.

# Buildings
- **Generators and gates** can't be damaged. They're ancient, and nobody knows how they work.
- ✅ **Implemented:** **Stations** have hull points, and can be destroyed.
  - Every station has 20,000 hull points, and gets another 20,000 for every module, because all of them take equally long to build. That's a lot, so it takes a fleet to destroy one of them. There's no shield, and all weapons treat them like the largest ships.
  - Ships that guard a sector, and fleets that aren't on their way somewhere, attack stations and colonies on their own, but only once no enemy ship is left. Everyone else has to be told to do so. Either way, turrets still prefer enemy ships nearby.
  - Docked ships survive, and are free to go. Everything that's under construction is lost.
  - Some of their goods and materials are left behind, just like with [ships](map.md#cargo-crates).
- ✅ **Implemented:** **Repairs:** See [above](#repairs).
- ✅ **Implemented:** **[Colonies](raw_resources/terrestrial_planets.md#colonies)** can be bombarded, with a right click on their planet. That works like attacking a station, except that they lose their buildings one after another.
  - Every building adds hull points, depending on how long it takes to build: 12,000 to 18,000, or 40,000 for a spaceport.
  - Which building is hit is random, but spaceports are always the last ones. Attackers can't aim at anything in particular.
  - Once the last spaceport is gone, so is the colony. The planet is free again, and anyone can settle there. Nothing is left behind, because there's no space for a crate on a planet.
  - Colonies that are still waiting for their first spaceport only have 20,000 hull points.

So there are two ways to get rid of a neighbor:
- **Raid:** Clear their sector. It's fast, but nothing is left to capture.
- **Siege:** Defend their sector, so no energy cells get in. Once the [generator](sector_claiming.md#generators) is empty, whoever powers it gets the sector and all of its stations.

## Defenses
✅ **Implemented:** Stations and colonies defend themselves with the [weapons](#weapon-types) of ships, which are mounted on turrets. Range, damage and ammunition are the same as on a ship.

There's one module for each weapon: Beam, Kinetic and Missile Defense. All of them have turrets of several sizes, so they are able to deal with small ships as well as large ones.

| Turrets | S | M | L |
|---|---|---|---|
| **T1 module** | 6 | 3 | |
| **T2 module** | 8 | 4 | 2 |
| **Building on a planet** | 6 | 4 | 1 |

- **Targets:** They fire at every enemy ship within range, and prefer the same ones as the turrets of ships.
- **Costs:** As much as the same weapons for a ship, and a bit more for everything around them.
- **Energy:** Five defense modules need as much from the [generator](sector_claiming.md#generators) as a single one of the others. Buildings don't need any.
- **Power:** Turrets only fire for as long as their faction powers the generator, even those on planets. So starving the generator is a way to get past them.
- **Ammunition:** Stations and colonies buy it on their own. Those that only have beams don't need any.
- Nobody works in there, so there's no need for food or tools.

# Evil Gates
✅ **Implemented**, but only meant for development. That's not how enemies are supposed to show up in the end.

Evil Gates give players somebody to fight against. "Dev tools" in the top right corner has a button to place them, but only in sectors that don't belong to anybody. Like stations, they need some distance to everything else, and orbit around the star if there is one. Neither asteroids nor the ones who claim the sector later on bother them.

All of them belong to the Evil Faction, which shows up together with the first gate and is at war with everybody. A new ship comes out every 30 seconds, full of ammunition: fighters most of the time, sometimes a bomber or a frigate, and a destroyer once in a while. Nothing can damage the gate, and it can't be removed either.

Everyone may change these in the details of a gate. That only affects new ships:

- **Interval:** One second to one hour. The next ship also follows the new one.
- **Defend their sector:** They guard the sector of their gate, and never leave it.
- **Attack player sectors:** They join the raiders of their gate. These attack the closest station of their enemies, and continue with the next one once the sector is cleared. Without any stations, they visit sectors that belong to somebody.
- **Launch invasion:** All evil ships in this sector leave at once, as a single fleet, and attack in the same way. It doesn't matter which gate they came from, or what they've been doing.

# First Test
✅ **Implemented:** `cargo run -- --test-war` starts with 200 ships on each side in a single large sector, split into a fast and a slow fleet. `--test-war 1000` makes them larger. Behind it, each of them has a smaller sector with three shipyards that are full of materials and ammunition, but don't get any new ones, and with a colony that can be bombarded. All of them have defenses. The shipyards [replace](#fleet-plans) lost ships until they run out of materials.

🛠️ **Planned:** These smaller sectors should produce lots of resources very fast, and supply the fleets with new ships and ammunition. The factions are at war from the beginning, and don't need an [AI](factions.md#ai-factions) for that. It shows whether combat, supplies and repairs work, and how many ships the simulation can handle.

Real threats come after that: swarms that attack everybody, factions of friends in [co-op](co_op.md#factions), and [AI factions](factions.md#ai-factions). All of them are wanted.

# Open Questions
- How do wars start and end? By default, everybody is at peace, and nothing inside the game changes that yet.
- A single kind of ammunition is enough for now. Does it stay that way?
