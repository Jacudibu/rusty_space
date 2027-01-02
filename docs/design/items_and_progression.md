# Items and Progression
Everything players build consists of goods, and the best ones need the longest production chains. The basis for those are the chains of [X4](market_analysis/x4.md), but slightly more complex, and a bit less fantastic. [Prosperous Universe](market_analysis/prosperous_universe.md) helped with the latter, but its many consumables would be too much for us.

✅ **Implemented:** T0, T1 and T2 station modules, and all goods in the tables below. T2 modules already make everything T3 modules are going to be made of, and the most expensive [gates](map.md#gates) need it as well. Fusion cores don't have any use yet.

## Tiers of Station Modules
✅ **Implemented:** T0, T1 and T2

🛠️ **Planned:** T3

Every tier needs more kinds of raw resources than the one before, so there's always a reason to expand:

| Tier | Made of | New raw resources |
|---|---|---|
| **T0: Makeshift** | Iron Ore, Crystal Ore | |
| **T1: Standard** | Steel Beams, Panels, Machine Parts | Copper Ore, Hydrogen, Methane |
| **T2: Advanced** | Superalloys, Composites, Control Units | Sunlight, Cobalt Ore |
| **T3: Experimental** | Smart Plating, Superconductors, Batteries | Helium, Rare Earths, Lithium |

- **T0** is the most basic one. It's made out of raw materials and very inefficient, so it should be replaced soon. But a few miners are enough to get started. The docking modules we have today are a good example.
- **T1** are the regular modules. They're made out of basic building materials, which consist of processed raw resources.
- **T2** is advanced stuff, made out of building materials that need two or three production chains.
- **T3** is for the endgame, complex and hard to acquire. Nobody gets there without a [colony on a planet](raw_resources/terrestrial_planets.md), because there's no lithium anywhere else.

Modules of one tier are able to make everything that's needed to build the next one. Whatever a T0 module makes can also be made by better versions of it. The names of the tiers aren't final.

Better modules get more out of the same ingredients, and they are faster:

| Compared to T0 | T1 | T2 |
|---|---|---|
| **Production** | Twice as fast, and 50 % more out of the same ingredients. Needs energy cells | Four times as fast, and twice as much out of the same ingredients. Needs energy cells |
| **Storage** | Twice as much space | Four times as much space |
| **Docking Bays** | Twice as many ships at once | Four times as many ships at once |
| **[Defenses](warfare.md#defenses)** | The first ones, there are none in T0 | More turrets, and larger ones |
| **Shipyards** | Twice as fast. Ships still need the same materials | Four times as fast. Ships still need the same materials |

A station can have modules of several tiers. If there aren't enough ingredients for all of them, the most advanced ones go first. New ships are always built in the fastest module that's idle right now. All modules need the same amount of energy from their [generator](sector_claiming.md#generators), no matter which tier they are. Only [defense modules](warfare.md#defenses) need a lot less.

Defense modules are also the only ones that need goods from their own tier, because weapon parts aren't made in T0 modules.

There's no way to turn a module into a better one. Stations build the new one next to it, and the old one can be torn down [as soon as that's done](stations.md#station-window).

### Tearing Down Modules
✅ **Implemented**

That happens right away, and nobody has to be there for it. It also works without any power.

- Everything the module was made of is lost.
- Idle modules go first. If all of them are busy, whatever was started last is cancelled, and turns back into its ingredients. Unfinished ships go back to the front of the queue. Once the last shipyard module is gone, so are all of its orders.
- Goods are never lost, not even if there isn't enough space for them anymore. They stay until another module needs them, or until players tell their ships to take them somewhere else.
- Docked ships aren't affected, and may leave whenever they want.
- The last storage module and the last docking bay have to stay. Otherwise, nobody would get to the goods and ships inside.

💡 **Idea:** Tear down entire stations.

## Goods
✅ **Implemented**

These are 44 goods, plus sunlight. Names and recipes may still change, and the amounts are completely open. Some of the things they are used for don't exist yet. Prices and balance come last, once all of this exists.

There's no need for energy cells in T0 modules. Most of the better ones can't work without them. That's also the case for better versions of T0 modules, except for solar panels. The same goes for buildings on [planets](raw_resources/terrestrial_planets.md#power).

### Raw Resources
| Raw resource | Where it comes from | Used for |
|---|---|---|
| Sunlight ✅ | Stars | Energy Cells |
| Iron Ore ✅ | Asteroids, Planets | Refined Metals, T0 modules |
| Crystal Ore ✅ | Asteroids, Planets | Silica, T0 modules |
| Copper Ore ✅ | Asteroids, Planets | Copper Wire |
| Ice ✅ | Asteroids, Planets | Water, Ammonia |
| Cobalt Ore ✅ | Asteroids (uncommon) | Superalloys, Batteries |
| Rare Earths ✅ | Asteroids (rare) | Superconductors |
| Lithium ✅ | Planets (hot, sometimes molten) | Batteries, Fusion Cores |
| Oil ✅ | Planets (hot) | Polymers, Energy Cells |
| Hydrogen ✅ | Gas Giants | Polymers, Wafers, Fusion Cores, Generator upgrades |
| Methane ✅ | Gas Giants | Graphite, Polymers, Ammunition |
| Helium ✅ | Gas Giants (uncommon) | Coolant, Carbon Nanotubes |

✅ **Implemented:** Nobody owns these, every ship with the right tool is able to get them. There's a page for each kind of source: [asteroids](raw_resources/asteroids.md), [gas giants](raw_resources/gas_giants.md), [planets](raw_resources/terrestrial_planets.md).

✅ **Implemented:** Some [planets](raw_resources/terrestrial_planets.md#buildings) have other ways to make a couple of goods. That's how hydrogen can be made out of water, and polymers out of oil or crops. Others get more out of the same ingredients than any station.

### Sunlight
✅ **Implemented**

How much sunlight there is depends on the distance to the star, and on how bright that star is. It makes solar panels on stations and solar power plants on planets faster or slower. A planet like Earth gets 100 %. The closest orbits around bright stars get a lot more, and cold planets only a fraction of that. So it's worth it to think about where to put solar panels, and to bring energy cells to everything far away. Players see how much there is while they're looking for a place for a new station, and in the details of planets and stations.

Reality is too extreme for that: with the stars and orbits we have, it would be anything from less than 1 % up to 16,000 %. So the differences are smaller, and always stay between 1 % and 800 %. In reality, it's `(mass of the star ^ 3.5) * (240 / distance)²`. The game raises that to the power of 0.7 if it's below 1, and 0.4 if it's above. These numbers still need some balancing, but this is what they look like on the three orbits of a regular sector:

| Mass of the star, compared to the sun | Inner orbit | Middle orbit | Outer orbit |
|---|---|---|---|
| 0.2 | 5 % | 2 % | 1 % |
| 0.6 | 68 % | 26 % | 15 % |
| 1 | 163 % | 89 % | 51 % |
| 2 | 431 % | 248 % | 179 % |
| 3 | 760 % | 437 % | 316 % |

Solar power is almost useless around the dimmest stars, no matter how close it is, so everything over there depends on energy cells from somewhere else.

Very bright stars are [rare](map.md#stars), which makes their sectors more valuable: another kind of regional scarcity, besides ores and planets. The star of the first system is always about as bright as the sun, and the planet players [start on](raw_resources/terrestrial_planets.md#starting-on-a-planet) gets close to 100 %, so that everyone has a fair start.

### Made in T0 Modules
| Good | Made of | Used for |
|---|---|---|
| Energy Cells ✅ | Sunlight | Generators, and most goods that are made in T1 and T2 modules |
| Refined Metals ✅ | Iron Ore | Steel Beams, Machine Parts, Superalloys, Smart Plating, Ammunition, S and M ships, Gates |
| Silica ✅ | Crystal Ore | Panels, Wafers, Lab Supplies |
| Copper Wire ✅ | Copper Ore | Machine Parts, Circuits, Superconductors |
| Water ✅ | Ice | Crops, Meals, Lab Supplies, Hydrogen (on planets) |
| Graphite ✅ | Methane | Steel Beams, Graphene, Batteries |
| Polymers ✅ | Methane, Hydrogen | Panels, Composites, Tools, Gadgets |
| Steel Beams ✅ | Refined Metals, Graphite | Weapon Parts, T1 modules, Generator upgrades, Gates |
| Panels ✅ | Silica, Polymers | T1 modules, Gates |
| Machine Parts ✅ | Refined Metals, Copper Wire | Control Units, Engine Parts, Tools, T1 modules, Generator upgrades, Gates |
| Wafers ✅ | Silica, Hydrogen | Circuits, S and M ships, Gates |
| Crops ✅ | Water | Meals, Polymers (on planets) |
| Meals ✅ | Crops, Water | Workers |

✅ **Implemented:** Energy cells come from solar panels, a station module that doesn't need any goods, but can only be built in sectors with a star. All [generators](sector_claiming.md#generators) need them.

✅ **Implemented:** Planets with oceans have [pumps](raw_resources/terrestrial_planets.md#buildings) for water, which don't need any ice. 🛠️ **Planned:** But they can't replace it. Ice in space contains a bit of ammonia, which is a great coolant. The [ISS](https://ntrs.nasa.gov/citations/20110023292) uses it as well.

✅ **Implemented:** Colonies on planets make energy cells in [power plants](raw_resources/terrestrial_planets.md#power). So all energy comes from solar systems, and everyone else depends on deliveries.

💡 **Idea** for the future: A reactor turns rare earths into energy cells. It would work without a star, so that empty sectors get a purpose as well.

### Made in T1 Modules
| Good | Made of | Used for |
|---|---|---|
| Ammonia ✅ | Ice, Energy Cells | Coolant |
| Coolant ✅ | Ammonia, Helium, Energy Cells | Superconductors, Shield Emitters, Generator upgrades |
| Graphene ✅ | Graphite, Energy Cells | Composites, Carbon Nanotubes |
| Superalloys ✅ | Refined Metals, Cobalt Ore, Energy Cells | Engine Parts, T2 modules, Gates |
| Circuits ✅ | Wafers, Copper Wire, Energy Cells | Control Units, Advanced Circuits, Shield Emitters, Weapon Parts, Gadgets, L ships, Generator upgrades |
| Composites ✅ | Graphene, Polymers, Energy Cells | T2 modules, L ships, Gates |
| Control Units ✅ | Circuits, Machine Parts, Energy Cells | T2 modules, Generator upgrades, Gates |
| Engine Parts ✅ | Machine Parts, Superalloys, Energy Cells | Ship modules, Defense modules, L and XL ships, Generator upgrades |
| Shield Emitters ✅ | Circuits, Coolant, Energy Cells | Ship modules, L and XL ships, Generator upgrades |
| Weapon Parts ✅ | Steel Beams, Circuits, Energy Cells | Ship modules, L and XL ships, Generator upgrades |
| Ammunition ✅ | Refined Metals, Methane | Combat |
| Tools ✅ | Machine Parts, Polymers | Workers, Generator upgrades |
| Lab Supplies ✅ | Silica, Water | Workers, Generator upgrades |
| Gadgets ✅ | Circuits, Polymers, Energy Cells | Workers |

### Made in T2 Modules
These need weightlessness, so nobody can make them [on a planet](raw_resources/terrestrial_planets.md#buildings).

| Good | Made of | Used for |
|---|---|---|
| Carbon Nanotubes ✅ | Graphene, Helium, Energy Cells | Advanced Circuits, Smart Plating |
| Advanced Circuits ✅ | Circuits, Carbon Nanotubes, Energy Cells | Smart Plating, XL ships |
| Smart Plating ✅ | Advanced Circuits, Refined Metals, Carbon Nanotubes, Energy Cells | T3 modules, XL ships, Gates |
| Superconductors ✅ | Rare Earths, Copper Wire, Coolant, Energy Cells | Fusion Cores, T3 modules, Generator upgrades, Gates |
| Batteries ✅ | Lithium, Cobalt Ore, Graphite, Energy Cells | T3 modules, Generator upgrades, Gates |
| Fusion Cores ✅ | Superconductors, Lithium, Hydrogen, Energy Cells | XL ships, Generator upgrades |

## Production Chains
✅ **Implemented**

[![Production chains of all goods, from raw resources to smart plating](production_chains.svg)](production_chains.svg?raw=true)

**[Click here](production_chains.svg?raw=true), or on the picture, to open the interactive version.** Hover over a good to see everything it's made of, or over one of the buttons at the top to see what it takes to build modules or ships of that tier. A click keeps it selected.

## Ships
✅ **Implemented**

Hulls and modules of ships don't have any tiers of their own. Everybody can design all of them right from the start, but larger hulls and better modules need better goods, see [ship configuration](ship_configuration.md#whats-available).

## Research
💡 **Idea**

At first, everything is available right from the start. Later on, some kind of research should keep players from being overwhelmed with things they aren't able to build yet ([#30](https://github.com/Jacudibu/rusty_space/issues/30)).

## Open Questions
- Combat only has a single kind of ammunition for now. Is that enough once there are [different weapons](warfare.md#weapon-types)?
