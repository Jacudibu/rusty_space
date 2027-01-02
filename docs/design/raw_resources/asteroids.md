# Asteroids
💡 **Idea**

## Behavior
✅ **Implemented**

*For the sake of simplicity, every asteroid only contains one specific ore, but sectors might have multiple types of
asteroid inside them. Asteroids float through the sector, spawning at one edge and moving slowly to the other, at which
point they despawn and respawn after a set interval. Fully mining an asteroid will also make it despawn, although it
will respawn at the same time and position it would have done if it wasn't harvested. If its way would only touch a corner of
the sector, it respawns closer to the center, so there's enough time to mine it. This means the total amount of
asteroids / minerals available per sector is limited, which should become noticeable during the late-mid game, where sectors might be immediately cleared of any asteroids starting to float through them.*

## Asteroid Belts
✅ **Implemented**

Some solar systems have an asteroid belt (every third one, unless the [map settings](../map.md#map-settings) say something else): a full ring of asteroids around the star, in between two of the [orbits](../map.md#orbits). They stay there until somebody mines them, and never respawn. That makes a belt a great source of ore at first, but it's gone at some point. Just like in every other sector with asteroids, there are always at least two different kinds of them.

The closer an asteroid is to the star, the faster it moves, so there's never a gap that stays in the same place. That's why nobody is able to build stations in a belt until its very last asteroid is mined. They also have to keep the same distance to its innermost and outermost asteroid as to everything else. After that, there's space for new orbits. The existing orbits next to a belt are always far enough away, so building something over there is possible right from the start.

The further away a belt is from its star, the wider it is: usually 20 to 55 % of that distance. That's inspired by the main belt between Mars and Jupiter, which goes from about 2.2 to 3.2 astronomical units (almost 40 %). Belts around other stars vary a lot, and many of them are even wider. The widest belts are three times as wide as the narrowest ones. They take the place of more than one orbit, so they only fit into larger sectors, and the ones in normal sectors are always narrow. The number of asteroids depends on the area of a belt, so wide ones have a lot more of them. It's also a bit random, and depends on the [map settings](../map.md#map-settings).

There's no belt in the smallest sectors, because they only have two orbits, and a belt has to be in between two of the remaining ones. The star system players start in is always large enough, and always has one with iron, crystals and copper.

💡 **Idea:** All [gates](../map.md#gates) of the first star system are closed at first, even the ones that lead to its own cluster. Opening them could be a part of a tutorial.

## Stations
✅ **Implemented**

Nobody is able to build stations in an asteroid field, not even the owner of the sector. In a solar system, that only counts for the orbit of its [asteroid belt](#asteroid-belts). The ancient [generators](../sector_claiming.md#generators) are safe from them, but nothing we build is impact proof. So it's still possible to claim such a sector, and ships don't have to worry about it either. While planning a station, players see that before they claim anything, and so does everyone who has a look at the generator.

That leaves empty sectors and solar systems to build something. The ore always has to be moved to another sector before anyone is able to refine it. ✅ **Implemented:** [Upgrades](../sector_claiming.md#upgrades) for its generator make up for that with more ore in every asteroid, or get rid of them, so that there's space for stations after all.

💡 **Idea:** Expensive protective plating could make it possible after all.

## Types
Scientifically, Asteroids can be classified into 3 overarching Types: C, M and S. Would be fun if we could have all
three of them to some degree. So far, there's iron ore, crystal ore, copper ore and ice, and only half as many fields with cobalt ore. But one of those is always [close to the start](../map.md#random-maps). Rare earths are even harder to find, with a quarter of the usual amount.

What all of them are used for is part of the [goods](../items_and_progression.md#goods). Everything below is a collection of further ideas.

## C-Type Asteroids (Cabonaceous)

### Water / Ice:
- **Life Support Systems:** Self-explanatory for water-based lifeforms.
- **Hydroponic Farming:** A highly reliable source of food.
- **Electrolysis:** Reliable source of Hydrogen and Oxygen.
- **Terraforming:** Essential for transforming arid planets into habitable environments.
- **Fusion Power:** Used as a source of deuterium, providing a virtually limitless energy supply.
- **Cryogenic Stasis:** Useful for long-duration space travel.

### Organic Compounds:
- **Pharmaceuticals:** Drugs to sustain rough working environments and fight disease.
- **Bioprinting:** Printing synthetic organs and biological tissues for medical use and enhancement.
- **Nanoengineering:** Creating self-repairing materials and smart fabrics with embedded organic nanotechnology.

## M-Type Asteroids (Metallic)

### Platinum-Group Metals (PGMS – Platinum, Palladium, Rhodium & Friends):
- **Catalysts:** Generally used in production processes involving chemical reactions.
- **High-Efficiency fuel cells:** Used to produce engine parts and improve energy cell production.
- **Advanced Electronics:** Used to coat electrodes and to manufacture optical fibres and LCDs.
- **Antimatter Containment:** Used as a highly potent energy source.
  
### Gold
- **Advanced electronics:** Very nice conductive properties.
- **Energy Shields:** Protect against cosmic radiation and physical attacks.
- **Luxury Items:** Could be used to attract workforce or make said workforce happy.

### Cobalt
- **Superalloy Armor:** Starships and exosuits which provide superior protection and durability.
- **High-Capacity Batteries:** Could boost energy cell production.

## S-Type Asteroids (Silicaceous)

### Silicon
- **Solar Panels:** Passive energy production, yay!
- **Chip Manufacturing:** Wafers would be used in pretty much any kind of "smart" device.
- **Quantum Computing:** Building ultra-fast quantum computers that revolutionize data processing and AI.
- **Holographic Displays:** Useful for communication, entertainment and training.

### Nickel / Iron
- **Structural Components:** Spaceship & Station Hulls
- **Tools:** Nuts and bolts.
- **Space Elevators:** Main ingredient to allow easy transport of materials and people to and from planetary surfaces.
- **Megastructures:** Main ingredient for colossal space habitats, orbital rings, and Dyson spheres.

## Other
### Rare Earth Elements (REEs):
- **Advanced Electronics:** Yet another potential critical ingredient for those.
- **Graviton Manipulation:** Enabling artificial gravity in habitats and advanced propulsion systems.
- **Stealth Technology:** Rendering objects invisible or undetectable by bending light in specific ways.

### Regolith:
- **Radiation Shielding:** Thick walls around habitats to protect inhabitants from cosmic and solar radiation.
- Could also be a waste product when processing or compressing raw asteroid ore.
