# Items and Progression
Everything players build consists of goods, and the best ones need the longest production chains. The basis for those are the chains of [X4](market_analysis/x4.md), but slightly more complex, and a bit less fantastic. [Prosperous Universe](market_analysis/prosperous_universe.md) helped with the latter, but its many consumables would be too much for us.

✅ **Implemented:** All goods with this mark in the tables below, T1 ships, and station modules that don't have any tiers yet.

## Tiers of Station Modules
🛠️ **Planned**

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

## Goods
🛠️ **Planned**

These are 42 goods, plus sunlight. Names and recipes may still change while we're building them, and the amounts are completely open. Prices and balance come last, once all of this exists.

There's no need for energy cells in T0 modules. Most of the better ones can't work without them.

### Raw Resources
| Raw resource | Where it comes from | Used for |
|---|---|---|
| Sunlight ✅ | Stars | Energy Cells |
| Iron Ore ✅ | Asteroids, Planets | Refined Metals, T0 modules |
| Crystal Ore ✅ | Asteroids, Planets | Silica, T0 modules |
| Copper Ore | Asteroids, Planets | Copper Wire |
| Ice | Asteroids, Planets | Water |
| Cobalt Ore | Asteroids (uncommon) | Superalloys, Batteries |
| Rare Earths | Asteroids (rare) | Superconductors |
| Lithium | Planets | Batteries, Fusion Cores |
| Hydrogen ✅ | Gas Giants | Polymers, Wafers, Fusion Cores |
| Methane | Gas Giants | Graphite, Polymers, Ammunition |
| Helium | Gas Giants (uncommon) | Coolant, Carbon Nanotubes |

✅ **Implemented:** Nobody owns these, every ship with the right tool is able to get them. There's a page for each kind of source: [asteroids](raw_resources/asteroids.md), [gas giants](raw_resources/gas_giants.md), [planets](raw_resources/terrestrial_planets.md).

💡 **Idea:** Hydrogen can also be made out of water and energy cells, for everyone who doesn't have a gas giant yet. Together with a T0 module for wafers, a single planet is enough to build the first ships, which matters if that's where [players start](../README.md#start).

### Made in T0 Modules
| Good | Made of | Used for |
|---|---|---|
| Energy Cells ✅ | Sunlight | Generators, and most goods that are made in T1 and T2 modules |
| Refined Metals ✅ | Iron Ore | Steel Beams, Machine Parts, Superalloys, Smart Plating, Ammunition, T1 ships, Gates |
| Silica ✅ | Crystal Ore | Panels, Wafers, Lab Supplies |
| Copper Wire | Copper Ore | Machine Parts, Circuits, Superconductors |
| Water | Ice | Crops, Meals, Lab Supplies |
| Graphite | Methane | Steel Beams, Graphene, Batteries |
| Polymers | Methane, Hydrogen | Panels, Composites, Tools, Gadgets |
| Steel Beams | Refined Metals, Graphite | Weapon Parts, T1 modules |
| Panels | Silica, Polymers | T1 modules |
| Machine Parts | Refined Metals, Copper Wire | Control Units, Engine Parts, Tools, T1 modules, Generator upgrades |
| Wafers ✅ | Silica, Hydrogen | Circuits, T1 ships, Gates |
| Crops | Water | Meals |
| Meals | Crops, Water | Workers |

✅ **Implemented:** Energy cells come from solar panels, a station module that doesn't need any goods, but can only be built in sectors with a star. All [generators](sector_claiming.md#generators) need them.

### Made in T1 Modules
| Good | Made of | Used for |
|---|---|---|
| Coolant | Helium, Energy Cells | Superconductors, Shield Emitters, Generator upgrades |
| Graphene | Graphite, Energy Cells | Composites, Carbon Nanotubes |
| Superalloys | Refined Metals, Cobalt Ore, Energy Cells | Engine Parts, T2 modules |
| Circuits | Wafers, Copper Wire, Energy Cells | Control Units, Advanced Circuits, Shield Emitters, Weapon Parts, Gadgets, T2 ships |
| Composites | Graphene, Polymers, Energy Cells | T2 modules, T2 ships |
| Control Units | Circuits, Machine Parts, Energy Cells | T2 modules |
| Engine Parts | Machine Parts, Superalloys, Energy Cells | T2 ships, T3 ships |
| Shield Emitters | Circuits, Coolant, Energy Cells | T2 ships, T3 ships |
| Weapon Parts | Steel Beams, Circuits, Energy Cells | T2 ships, T3 ships |
| Ammunition | Refined Metals, Methane | Combat |
| Tools | Machine Parts, Polymers | Workers |
| Lab Supplies | Silica, Water | Workers |
| Gadgets | Circuits, Polymers, Energy Cells | Workers |

### Made in T2 Modules
| Good | Made of | Used for |
|---|---|---|
| Carbon Nanotubes | Graphene, Helium, Energy Cells | Advanced Circuits, Smart Plating |
| Advanced Circuits | Circuits, Carbon Nanotubes, Energy Cells | Smart Plating, T3 ships |
| Smart Plating | Advanced Circuits, Refined Metals, Carbon Nanotubes, Energy Cells | T3 modules, T3 ships |
| Superconductors | Rare Earths, Copper Wire, Coolant, Energy Cells | Fusion Cores, T3 modules, Generator upgrades |
| Batteries | Lithium, Cobalt Ore, Graphite, Energy Cells | T3 modules |
| Fusion Cores | Superconductors, Lithium, Hydrogen, Energy Cells | T3 ships |

## Production Chains
🛠️ **Planned**

What it takes to build a module of each tier. The energy cells are left out, because nearly everything in T2 and T3 would be connected to them.

### T1
```mermaid
flowchart LR
    steel_beams[Steel Beams]
    refined_metals[Refined Metals]
    iron_ore[Iron Ore]
    graphite[Graphite]
    methane[Methane]
    panels[Panels]
    silica[Silica]
    crystal_ore[Crystal Ore]
    polymers[Polymers]
    hydrogen[Hydrogen]
    machine_parts[Machine Parts]
    copper_wire[Copper Wire]
    copper_ore[Copper Ore]
    refined_metals --> steel_beams
    graphite --> steel_beams
    iron_ore --> refined_metals
    methane --> graphite
    silica --> panels
    polymers --> panels
    crystal_ore --> silica
    methane --> polymers
    hydrogen --> polymers
    refined_metals --> machine_parts
    copper_wire --> machine_parts
    copper_ore --> copper_wire
    steel_beams --> t1
    panels --> t1
    machine_parts --> t1
    t1{{T1 modules}}
```

### T2
```mermaid
flowchart LR
    superalloys[Superalloys]
    refined_metals[Refined Metals]
    iron_ore[Iron Ore]
    cobalt_ore[Cobalt Ore]
    composites[Composites]
    graphene[Graphene]
    graphite[Graphite]
    methane[Methane]
    polymers[Polymers]
    hydrogen[Hydrogen]
    control_units[Control Units]
    circuits[Circuits]
    wafers[Wafers]
    silica[Silica]
    crystal_ore[Crystal Ore]
    copper_wire[Copper Wire]
    copper_ore[Copper Ore]
    machine_parts[Machine Parts]
    refined_metals --> superalloys
    cobalt_ore --> superalloys
    iron_ore --> refined_metals
    graphene --> composites
    polymers --> composites
    graphite --> graphene
    methane --> graphite
    methane --> polymers
    hydrogen --> polymers
    circuits --> control_units
    machine_parts --> control_units
    wafers --> circuits
    copper_wire --> circuits
    silica --> wafers
    hydrogen --> wafers
    crystal_ore --> silica
    copper_ore --> copper_wire
    refined_metals --> machine_parts
    copper_wire --> machine_parts
    superalloys --> t2
    composites --> t2
    control_units --> t2
    t2{{T2 modules}}
```

### T3
```mermaid
flowchart LR
    smart_plating[Smart Plating]
    advanced_circuits[Advanced Circuits]
    circuits[Circuits]
    wafers[Wafers]
    silica[Silica]
    crystal_ore[Crystal Ore]
    hydrogen[Hydrogen]
    copper_wire[Copper Wire]
    copper_ore[Copper Ore]
    nanotubes[Carbon Nanotubes]
    graphene[Graphene]
    graphite[Graphite]
    methane[Methane]
    helium[Helium]
    refined_metals[Refined Metals]
    iron_ore[Iron Ore]
    superconductors[Superconductors]
    rare_earths[Rare Earths]
    coolant[Coolant]
    batteries[Batteries]
    lithium[Lithium]
    cobalt_ore[Cobalt Ore]
    advanced_circuits --> smart_plating
    refined_metals --> smart_plating
    nanotubes --> smart_plating
    circuits --> advanced_circuits
    nanotubes --> advanced_circuits
    wafers --> circuits
    copper_wire --> circuits
    silica --> wafers
    hydrogen --> wafers
    crystal_ore --> silica
    copper_ore --> copper_wire
    graphene --> nanotubes
    helium --> nanotubes
    graphite --> graphene
    methane --> graphite
    iron_ore --> refined_metals
    rare_earths --> superconductors
    copper_wire --> superconductors
    coolant --> superconductors
    helium --> coolant
    lithium --> batteries
    cobalt_ore --> batteries
    graphite --> batteries
    smart_plating --> t3
    superconductors --> t3
    batteries --> t3
    t3{{T3 modules}}
```

## Tiers of Ships
💡 **Idea**

✅ **Implemented:** There are only T1 ships so far.

| Tier | Made of |
|---|---|
| **T1** | Refined Metals, Wafers |
| **T2** | Composites, Circuits, Engine Parts, Shield Emitters, Weapon Parts |
| **T3** | Smart Plating, Advanced Circuits, Engine Parts, Shield Emitters, Weapon Parts, Fusion Cores |

**T1 Ships** are cheap, and they perform like one would expect: A hunk of scrap, merely held together by some duct-tape. The fact that they are somewhat capable of space travel is a miracle. Don't expect them to last long in any kind of fight.

**T2 Ships** are more efficient than T1 ships in every regard, and should be able to completely replace them, unless someone goes for a play style focused entirely on quantity.

**T3 Ships** would include destroyers and carriers, as well as advanced fighters. These, alongside T2 ships equipped with T3 modules, would be considered the "gold standard" for advanced factions.

**T4 Ships... don't exist.** But there could be specialized T4 modules for T2 and T3 hulls, sacrificing quantity over quality or sprinkling some quality into the masses. Being able to produce any of them should give a faction a significant advantage in that specific field. The necessary raw resources are spread thinly across the universe, only available to one or two factions without trade.

## Research
💡 **Idea**

At first, everything is available right from the start. Later on, some kind of research should keep players from being overwhelmed with things they aren't able to build yet ([#30](https://github.com/Jacudibu/rusty_space/issues/30)).

## Open Questions
- Combat only has a single kind of ammunition for now. Is that enough once there are [different weapons](ship_configuration.md#---we-have)?
- Do [gates](map.md#gates) need more advanced goods the further away they are from the start?
