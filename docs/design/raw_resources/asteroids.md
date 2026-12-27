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

## Stations
✅ **Implemented**

Nobody is able to build stations in a sector with asteroids, not even its owner. The ancient [generators](../sector_claiming.md#generators) are safe from them, but nothing we build is impact proof. So it's still possible to claim such a sector, and ships don't have to worry about it either. While planning a station, players see that before they claim anything, and so does everyone who has a look at the generator.

That leaves empty sectors and solar systems to build something. The ore always has to be moved to another sector before anyone is able to refine it. Later on, [upgrades](../sector_claiming.md#upgrades) for its generator make up for that with a higher density of asteroids.

💡 **Idea:** Expensive protective plating could make it possible after all.

## Types
Scientifically, Asteroids can be classified into 3 overarching Types: C, M and S. Would be fun if we could have all
three of them to some degree. So far, there's iron ore, crystal ore and copper ore, and only half as many fields with cobalt ore.

🛠️ **Planned:** Ice is just as common as the first three, and rare earths are hard to find. What they are used for is part of the [goods](../items_and_progression.md#goods). Everything below is a collection of further ideas.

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
