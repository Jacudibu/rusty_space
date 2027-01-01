# Ship Configuration
✅ **Implemented**, but weapons and shields don't do anything yet ([#161](https://github.com/Jacudibu/rusty_space/issues/161))

A ship is a [hull](#hulls) with slots, and whatever players put into them. That's what decides what it's able to do, and what it's good at in a [war](warfare.md).

Shipyards need the materials for the hull and all of its modules. They only keep those in stock that are part of a [template](#templates) of their owner, or of a ship that's still inside their queue.

Slots are the only limit. There's no budget for power or CPU, but one of them could still be added later if designs turn out to be too similar. Until then, there shouldn't be any modules that are just better than others: they need clear strengths and weaknesses, or a high price or weight.

# Hulls
Every hull has slots, hull points, some space for cargo, and a weight. The speed of a hull is the one it has without any modules, and everything that's added to it makes the ship slower.

| Hull | Size | Weapons | Turrets | Internal | Good at |
|---|---|---|---|---|---|
| Miner | S | 2 × S | | 2 × S | Working. Its own hold is small, so it depends on its [bays](#cargo-bays) |
| Transporter | S | | | 2 × S | Trading |
| Large Transporter | M | | 1 × S | 3 × M | Trading a lot |
| Fighter | S | 2 × S | | 1 × S | Cheap and fast, attacks in swarms |
| Frigate | M | 1 × M | 2 × S | 2 × M | Hunting fighters, escorting traders |
| Destroyer | L | 2 × L | 4 × M | 4 × L | Sieges and large ships, but it's slow |

💡 **Idea:** The precise numbers and sizes of these slots, and the turret of the large transporter. They're a starting point to try things out.

🛠️ **Planned**, but only for later: Carriers and other XL ships, and larger hulls for miners and builders.

## What's available
Neither hulls nor modules have tiers. Everything can be designed right from the start, but only be built once there are enough of the right goods. So better production chains automatically lead to better ships:

| Size | Made of goods from |
|---|---|
| **S, M** | [T0 modules](items_and_progression.md#made-in-t0-modules), such as refined metals and wafers |
| **L** | [T1 modules](items_and_progression.md#made-in-t1-modules), such as composites and circuits |
| **XL** | [T2 modules](items_and_progression.md#made-in-t2-modules), such as smart plating and fusion cores |

It's the same for modules. There are only a few simple ones at first, like the [pea shooter](#weapons-and-turrets), and more of them as the variety of goods grows.

# Slots
There are three kinds of slots:
- **Weapon:** Fires forward in a narrow arc, and hits harder than a turret. Tools also go in here.
- **Turret:** Fires in all directions, but isn't as strong.
- **Internal:** Everything that makes the ship itself better.

Every slot has a size, and only takes modules of exactly that size. The same module can be used more than once, and the effects are added up. Slots may also stay empty.

All modules have a weight, so armor and large guns make a ship slower. Twice the weight halves how fast it accelerates and turns, but its top speed only drops by about 30 % (that's the square root). Cargo doesn't count, at least for now.

## Weapons and Turrets
✅ **Implemented:** They can be designed and built. 🛠️ **Planned:** Shooting at someone.

Beams, kinetic and explosive weapons, see [weapon types](warfare.md#weapon-types). All of them need weapon parts.

The **pea shooter** is the only exception, for everyone who isn't able to make these yet. It's a kinetic weapon made of nothing but scrap, with a shorter range and only a fraction of the damage. It's good enough to scare away another pea shooter, and stands no chance against the real thing. There's only a small one, so larger slots stay empty until there are weapon parts.

## Tools
- **Mining Laser:** Only ships equipped with one can mine asteroids. They are too weak to hurt anyone, but perfect for cutting defenseless rocks floating through space.
- **Gas Collector:** Works like a vacuum cleaner. Only ships equipped with one can harvest from gas giants.
- **Construction Tool:** Only ships equipped with one can help to build stations.
- 🛠️ **Planned:** **Tractor Beam:** Useless in combat, but it can pull [wrecks](https://github.com/Jacudibu/rusty_space/issues/158) to a station that recycles them.

## Internal Modules

| Module | Effect | Downside |
|---|---|---|
| **Shield Generator** | Adds a shield. There is none without it | Needs advanced goods |
| **Armor Plating** | More hull points | Very heavy |
| **Engine Booster** | Higher speed and acceleration | Needs advanced goods |
| **Thrusters** | Turns faster | Needs advanced goods |
| **[Cargo Bays](#cargo-bays)** | More space for cargo | A bit of weight |

### Cargo Bays
- **Cargo Bay:** Takes everything.
- **Ore Bay:** Only takes ore, but a lot more of it. Ore needs a lot of space, but nobody has to be careful with it.
- **Gas Tank:** Only takes gas, but a lot more of it.

Ore and gas always go into their own bays first. The rest ends up in the hold, as long as there's space.

That's the difference between a miner and a transporter. The hull of a miner only has a small hold for some ammunition, and its bays decide whether it works with ore or gas. It isn't of any use as a trader. Transporters have a large hold for everything, including ore. With ore bays, they carry more of it than anyone else.

## Materials
💡 **Idea**

| Module | Made of |
|---|---|
| Pea shooter, armor plating | Refined Metals, Steel Beams |
| Kinetic weapons | Weapon Parts, Steel Beams |
| All kinds of cargo bays | Refined Metals. Larger ones than S also need Panels |
| Mining Laser, Construction Tool | Refined Metals |
| Gas Collector | Silica |
| Beam weapons | Weapon Parts, Circuits |
| Explosive weapons | Weapon Parts, Control Units |
| Shield Generator | Shield Emitters, Circuits |
| Engine Booster, Thrusters | Engine Parts, Superalloys |

Weapon parts, engine parts and shield emitters are made in [T1 modules](items_and_progression.md#made-in-t1-modules).

# Data Files
Hulls are in `ship_hulls`, inside of [`assets/data`](../../assets/data/README.md). Every hull has a list of its slots, instead of just their number:

```ron
// ship_hull_frigate.ron
(
    name: "Frigate",
    sprite: "sprites/ships/ship_frigate.svg",
    ship_size: M,
    slots: [
        (kind: Weapon(arc: 40), size: M, position: (12, 6)),
        (kind: Turret, size: S, position: (6.5, 19.5)),
        (kind: Turret, size: S, position: (17.5, 19.5)),
        (kind: Internal, size: M, position: (12, 12)),
        (kind: Internal, size: M, position: (12, 17.5)),
    ],
    // ...and everything else, such as hull points, weight and speed
)
```

- **Position:** The same coordinates as inside the SVG file of the hull: `(0, 0)` is the upper left corner, and the nose points upwards. Whoever draws a hull is able to look them up in their graphics program.
- **Arc:** How many degrees a weapon covers. It points forward, unless there's a `direction: 90`, which would be a gun on the right side. Nothing needs that yet.
- **Only for the looks:** Positions are used by the editor, and later on for [visible shots](https://github.com/Jacudibu/rusty_space/issues/160). The simulation measures ranges and arcs from the center of the ship. That's a lot cheaper with hundreds of them, and nobody would notice the difference.
- **Order:** Templates remember which module is in the first slot, which one in the second, and so on. So new slots belong at the end of the list.
- The game refuses to start if a slot is outside of the image, or if two of them overlap.

Modules have one file each, with separate values for every size they exist in:

```ron
// pea_shooter.ron
(
    name: "Pea Shooter",
    icon: "sprites/ship_modules/pea_shooter.svg",
    fits: [Weapon, Turret],
    effect: Gun(type: Kinetic),
    sizes: {
        S: (
            damage: 3, range: 200, cooldown: 1000, ammunition: 1, weight: 4,
            required_materials: [
                (item: "refined_metals_item", amount: 20),
                (item: "steel_beam_item", amount: 10),
            ],
        ),
    },
)
```

A module that's missing a size just doesn't show up for slots like that. All numbers in here are placeholders. What else is needed for each size depends on the effect:

| Effect | Values |
|---|---|
| `Gun(type: Beam)`, `Kinetic` or `Explosive` | `damage` and `ammunition` of a single shot, `range`, and the `cooldown` between two shots |
| `Bay(takes: Everything)`, `Ore` or `Gas` | `capacity` |
| `MineAsteroids`, `HarvestGas` | `strength`: The amount per second |
| `Construct` | `strength`: The build power |
| `Shield`, `Armor` | `strength`: Additional shield or hull points |
| `Engine`, `Thrusters` | `strength`: Percentage by which the ship gets faster, or turns faster |

# Templates
✅ **Implemented**

Players design their own ships, and shipyards can then build any of these templates. T opens the [editor](#ship-editor), just like the button next to the orders of a shipyard. A template consists of:
- **Name:** All ships that are built from it have the same one.
- **Hull**
- **Modules:** One for every slot of the hull, but slots may also stay empty.
- **Ammunition:** How much of it new ships already have on board. It has to fit into the regular hold. Traders never sell it, not even those that trade with ammunition. 🛠️ **Planned:** Ships also get this much whenever they [restock](warfare.md#ammunition).
- **Icon:** Up to six small images on top of the hull, to tell apart different ships that share the same one. It works like the editor for [stations](stations.md#station-icons), but without a main icon. They are part of the hull, so they also turn around with the ship.
- **Default role:** What new ships are going to do. It has to fit their equipment, just like any other [role](factions.md#what-can-a-faction-do). Miners and harvesters can also start with whatever is the closest to their shipyard.

There are a couple of rules:
- Every faction starts with a transporter, a miner, a harvester and a builder. There's nothing special about these four, so they can be changed or deleted like any other template.
- Templates belong to a single faction. Nobody else is able to change or order them.
- Ships don't change just because there's a better design, not even those that are already under construction. Shipyards use the new design for everything that's still waiting in their queue.
- Deleted templates can't be ordered anymore, but shipyards still build what's already in their queue.

## Refits
🛠️ **Planned**, but only after the first version of the [editor](#ship-editor)

Ships know which version of a template they were built with. If there's a newer one, players can order a refit for a ship or for an entire [fleet](warfare.md#fleets):

- The ship flies to a shipyard, which needs the materials for all the modules that are new. There's nothing back for the old ones.
- Ships are refitted one after another, so that a large fleet doesn't overload the supply network, and most of it stays ready to fight.
- It never happens on its own.
- If the new version has another hull, a refit isn't possible. That needs a new ship.


# Ship Editor
✅ **Implemented**

- **Left:** All templates, and how many ships there are of each. Below them, everything about the selected one: name, hull, default role, ammunition, and a button for the icon editor.
- **Center:** A large picture of the ship, with every slot in the place where it sits on the hull. Weapon slots point forward, turrets are round, and internal slots are squares. A click on one of them lists everything that fits below the picture, a right click empties it. Firing arcs and ranges are drawn around the ship, with one color per weapon type. Ranges can be compared with each other, but the ship itself is drawn a lot larger than it would be. Ctrl+click fills all slots of the same kind and size at once, and so does the checkbox above the list.
- **Right:** All stats: damage for each weapon type, shield, hull points, speed, cargo, and materials. While the mouse is above a module, they show what's going to change, in green or red. 🛠️ **Planned:** Damage against shields and hull, as soon as weapons do any.
- **Bottom:** Apply and Discard. Nothing changes before that, just like in the [window for stations](stations.md#station-window). Unlike in there, players may work on several templates at once. Those with changes have a star behind their name, and they are still there after closing the window. There's also a warning if something is most likely a mistake, for example guns without ammunition.

# Later
💡 **Idea**

- **Drone Bay:** Ships that launch smaller ones
- **Shield tuning:** A slider between capacity and recharge
- **Engine tuning:** A slider with three corners: turning, acceleration and maximum speed
- **Mods:** Slots for optional late game stuff. Basically EVE rigging slots, but with a fancier name
- **Specialized modules:** Very expensive ones that sacrifice quantity for quality. The raw resources for them are spread thinly across the universe, only available to one or two factions without trade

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
