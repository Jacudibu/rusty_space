# Ship Configuration
💡 **Idea**

Ships can be assembled from a multitude of different tiles and thus be specialized to do one specific thing very well.

✅ **Implemented:** Every ship has a hull, and the tools in its weapon slots decide what it's able to do. There are only two hulls so far: a transporter without any slots, and a miner with two of them. Shipyards need the materials for the hull and all of its tools.

# Templates
✅ **Implemented**

Players design their own ships, and shipyards can then build any of these templates. T opens the window for it, just like the button next to the orders of a shipyard. It shows what a ship like that would be able to do, and which materials it needs. A template consists of:
- **Name:** All ships that are built from it have the same one.
- **Hull**
- **Equipment:** One tool for every slot of the hull, but slots may also stay empty.
- **Default role:** What new ships are going to do. It has to fit their equipment, just like any other [role](factions.md#what-can-a-faction-do). Miners and harvesters can also start with whatever is the closest to their shipyard.

There are a couple of rules:
- Every faction starts with a transporter, a miner, a harvester and a builder. There's nothing special about these four, so they can be changed or deleted like any other template.
- Templates belong to a single faction. Nobody else is able to change or order them.
- Ships don't change just because there's a better design, not even those that are already under construction. Shipyards use the new design for everything that's still waiting in their queue.
- Deleted templates can't be ordered anymore, but shipyards still build what's already in their queue.

# Ship Configuration in Other Games
## EVE Online
Limited by CPU (tf) + Capacitor (GJ)

Slots:
- High - Weapons, Drone Boosters, EWAR, Resource Harvesting
- Medium - Mostly "Active" Modules which need to be toggled on or off. Boost repairs, propulsion, defenses etc.
- Low Power - Passive Modules which just boost all kinds of ship stats. 
- Rigs - Boost certain stats with no CPU/Cap cost, instead each slot uses a shared amount of calibration points.


- Different Damage Types: EM, Kinetic, Thermal, Explosive
- Different HP Types: Shield, Armor, Hull

## X4
No Limits

Every Ship has a hardcoded number of slots for
- Front-Facing Weapons 
- Turrets
- Shields
- Engines
- Thrusters
- Software (bad idea)
- Crew (bad idea)


- Different HP Types: Shields, Hull

which can be filled more or (for borons) less freely with modules. There's a dozen different weapon categories, but they all seem to deal the same kind of damage (with some exceptions that feel fairly unbalanced) and only vary in range, spread, fire rate and damage per hit


# --> We have
💡 **Idea**

Damage Types: 
- Energy (Lasers. High Energy, Low CPU. Strong against Shields.)
- Impact (Bullets, Medium Energy, Medium CPU. Strong against Hulls. How deep do we want to go into ammo?)
- Explosive (Missiles, Low Energy, High CPU. Strong against both, but requires the correct missile types. Less damage to fast moving targets.)

Health Types: Shield + Armor, maybe Hull?

## Hull 
Defines general specs of the ships and limits what can be done with it by only providing a certain number of slots for turrets / engines.

Specs:
- Power & CPU Capacity
- HP & Shield
- Maneuverability (The bigger the harder)
- High Power Slots (For weapons and some strong, passive boosts)
- Utility Slots (Mix of EVE Medium and Low power utilities)
- Shield Config (Slider: Capacity <--> Recharge. Or let the player pick between three variants)
- Engine Config (Triangle Slider: Turning <--> Acceleration <--> Max Speed. Or let the player pick between multiple variants. Combined X4 Engine + Thruster.)
- Mod Slots (Optional Late Game stuff. Basically EVE Rigging slots but with a fancier name)


Triangle Slider for engine config
```
Distance to center for A + B + C must be <= 1.0.
There's no benefit to being < 1.0, so maybe don't allow that either.

        Accelleration
            /.\
           // \\
          /.___.\
         /_______\
Max Speed         Turning
```

## Slots

### Weapon Slots
#### Mining Laser
✅ **Implemented**

Only ships equipped with mining lasers can mine asteroids. Those are too weak to deal any significant damage to properly armored or shielded ships, but perfect for cutting defenseless rocks floating through space.

#### Gas Collector
✅ **Implemented**

Functioning like a vacuum cleaner, only ships equipped with a gas collector can harvest from gas giants.

#### Construction Tool
✅ **Implemented**

Only ships equipped with a construction tool can help to build stations.

#### TODO: Actual Weapons
Pew Pew! ([#29](https://github.com/Jacudibu/rusty_space/issues/29))

### Hull Modifications Slots
#### Cargo Bays
Increases the amount of cargo this ship can carry at the cost of maneuverability.
- Differentiate between "General Cargo Bays" and "Specialized Cargo Bays" for Ore or Gas. Specialized ones can only hold certain items, but a lot more of them, whereas general ones can hold pretty much everything. 

#### Shield Generator
Increases available shield capacity at the cost of energy.

#### Hull Plating
Increases available armor, at the cost of maneuverability.

#### Engine Link
Increases Turning Angles at the cost of CPU.

#### Engine Boost
Increases Speed and Acceleration at the cost of Energy.

#### Turret Mounts
Increases the arc at which a ship can attack its targets, at the cost of CPU and max range.

#### Drone Bay
Increases the amount of drones this ship can launch. Costs Power and CPU.



# In-Game Configurator
💡 **Idea**

✅ **Implemented:** A small window with a dropdown for every part of the ship, see [templates](#templates).

- Ship Icon can be freely set (and combined with small icons) by the player
- Ships can be upgraded to different configurations.

I'm envisioning a fancy editor window split into three panels
- Left Side: Configuration. 
- Upper Right Side: Ship with gizmos depicting its firing arc and range.
- Lower Right Side: Fancy graphs depicting all the ship stats.
