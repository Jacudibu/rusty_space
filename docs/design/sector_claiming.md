Sectors are neutral by default. But that's boring! So how do we claim them and what do we get in return?

# Generators
✅ **Implemented** ([#31](https://github.com/Jacudibu/rusty_space/issues/31))

Every sector has a generator. Nobody has to build them: They're remnants of an ancient civilization that nobody understands, and they stay dormant until somebody supplies them with energy cells.

- **Claiming:** Whoever powers a dormant generator owns the sector. Factions have to do that before they can build in there, and nobody else is able to run stations in it. Sectors with [asteroids](raw_resources/asteroids.md#stations) can be claimed as well, but nobody is able to build anything in there.
- **Running costs:** Generators need energy cells all the time, and even more of them for every module that's built in their sector (see [running costs](running_costs.md#sectors)). Nobody is able to get them out again.
- **Supplies:** Every generator has its own storage, which lasts for about ten minutes when it's full. Ships don't have to dock there, it's enough to be close by. Traders keep it filled, for now with regular buy orders, just like those of a station. They pay the same prices as everybody else: The emptier a generator is, the more it pays. If traders only care about the closest ones, players can [assign a Supplier](factions.md#what-can-a-faction-do) to the others. Players can turn that on and off with a box on every generator, which is ticked for all sectors they own. Neutral sectors start with an empty box, and ticking it makes their traders claim that sector. Ships can also be sent there by hand or assigned to it, no matter what the box says.
- **Losing a sector:** As soon as the storage is empty, the sector becomes neutral, so it's clearly visible why all of its stations stop working. Nothing gets produced or built in there anymore, but ships are still able to dock, undock, and exchange goods with these stations.
- **Winning it back:** Until somebody else claims the sector, the stations still belong to their owner, and nobody else is able to take any goods out of them. So there's some time to evacuate everything. By default, the box of the generator stays ticked as well, so traders try to win the sector back on their own.
- **Taking over:** If somebody else is faster and powers the generator first, they also get all the stations in its sector. Ships that are still in the queue of a shipyard are cancelled, because their designs belong to the previous owner.
- **First sector:** It works just like any other, so it's possible to lose everything. It's a good idea to always keep some energy cells in stock: Ships are still able to take them out of a station that has stopped working, and bring them to the generator by hand.

To take a sector away from somebody else, just keep [blowing up its supplies](warfare.md#buildings) for long enough. With a large fleet, even a small fish is able to do that. Sectors without a star are the easiest targets: They can't make any [energy cells](items_and_progression.md#made-in-t0-modules) on their own, so they always depend on deliveries.

💡 **Ideas**
- Some generators could have to be repaired first.
- [Planets](raw_resources/terrestrial_planets.md#owners) could be an exception, so that players can build something on them without a generator.
- Once there's combat, stations could blow up if nobody powers their generator for too long. That turns every siege into a race.
- Factions can build things around their generators, such as storage for a longer siege, or something that makes them need less.
- In a universe that's already developed, a couple of sectors stay neutral, so that newcomers have a place to settle down.

## Upgrades
✅ **Implemented** ([#125](https://github.com/Jacudibu/rusty_space/issues/125))

Owners can add up to three upgrades to every generator, in order to get more out of its sector. They have to decide what a sector is good at, because there's no space for everything.

- **Costs:** Every upgrade needs its own goods for as long as it runs, on top of the energy cells. They fit what it does, and stronger upgrades need better ones. Just like with energy cells, most upgrades need more of them for every module in the sector.
- **Always optional:** As soon as one of its goods runs out, an upgrade stops working until there's more. All the others keep on running, unless they need the same good. Energy cells alone are still enough to own a sector, no matter which one it is.
- **Storage:** Generators always have enough space to run for ten minutes, for energy cells and for all goods of their upgrades. Every good has its own limit, so none of them takes up the space of another one.
- **Supplies:** The box for traders counts for these goods as well. Nobody is able to get them out again, not even by removing the upgrade.
- **New owners:** Upgrades stay where they are if a sector changes hands. They don't do anything for as long as it's neutral.
- **Stacking:** Some upgrades can be added two or three times. Every one of them needs the same amount of goods again, and takes up one of the three places. But most of them add a smaller bonus each time, so that it's worth it to mix them. The table shows the total for one, two and three of them.

| Upgrade | What it does | One / two / three of them | Where | Goods per minute, for each of them |
|---|---|---|---|---|
| Asteroid Deflector | Removes all asteroids | Only one | Asteroid fields | Shield Emitters: 2 + 0.2 per station module<br>Superconductors: 1 + 0.1 per station module |
| Rich Veins | More ore in every asteroid | +25 / 40 / 50 % | Asteroid fields | Machine Parts: 4<br>Lab Supplies: 2 |
| Transmutation | Turns some of the other asteroids into one of the ores in the sector | 25 / 50 / 75 % | Asteroid fields | Fusion Cores: 1 |
| Orbital Lock | Nothing orbits around the star anymore: planets, stations, gates and the generator stay where they are | Only one | Solar systems | Engine Parts: 2 + 0.1 per station module<br>Superconductors: 1 |
| Planetary Engineering | More build power on all planets | 2x / 3x / 4x | Solar systems | Steel Beams: 2 + 0.5 per planetary building<br>Tools: 1 + 0.1 per planetary building |
| Overdrive | Faster production, on stations and planets | +25 / 40 / 50 % | Everywhere | Coolant: 2 + 0.5 per station module or planetary building<br>Control Units: 1 + 0.2 per station module or planetary building |
| Deep Storage | The generator stores enough of everything for 100 minutes | Only one | Everywhere | Batteries: 1 + 0.1 per station module |
| Shield Harmonics | Ships and stations of the owner take less damage | -20 / 30 / 35 % | Everywhere | Shield Emitters: 1 + 0.2 per station module |
| Weapon Amplifier | Ships and stations of the owner deal more damage | +20 / 30 / 35 % | Everywhere | Weapon Parts: 1 + 0.2 per station module |
| Slipstream | Ships of the owner are faster | +25 / 40 / 50 % | Everywhere | Engine Parts: 1 + 0.1 per station module<br>Hydrogen: 4 + 0.2 per station module |
| Docking Control | More ships can dock or undock at the same time, at every station and planet. That includes harvesters at [gas giants](raw_resources/gas_giants.md) | 2x / 3x / 4x | Everywhere | Circuits: 1 + 0.2 per station module |

All of these numbers are just a first guess, and get balanced later. They're in [generator_upgrades](../../assets/data/generator_upgrades), together with the goods.

- **Asteroid Deflector:** With that, it's possible to build stations in an asteroid field. But if it stops, asteroids come back one by one, and destroy every station they hit. Players get a warning before they remove it. There's nothing left to mine either, so it can't be combined with Rich Veins or Transmutation.
- **Transmutation:** Players choose one of the ores that already exist in the sector, and some of all the other asteroids turn into it. It's a single ore for the whole sector, no matter how many of these upgrades it has.
- **Asteroids on their way:** Transmutation and Rich Veins only affect asteroids that enter the sector while the upgrade is running. They stay like that until they leave again.
- **Overdrive:** It counts for everything that's produced, and for building ships, but not for recycling. Whatever has already been started isn't affected.
- **Next to asteroids:** Ships are able to mine in every sector, no matter who owns it, and nobody is able to build next to [asteroids](raw_resources/asteroids.md#stations) without the Deflector. So upgrades are the reason to own such a sector, besides deciding who opens its [gates](map.md#gates).

Two other ways didn't work out:
- If generators needed better goods because of better modules, nobody could switch to the next [tier](items_and_progression.md#tiers-of-station-modules). They'd need goods right away that they aren't able to make yet.
- If more valuable sectors were more expensive to own, nobody would stay there. Players would just take the resources and leave. What makes a sector valuable also depends a lot on the situation.

# Other Effects
💡 **Idea:** Sector ownership in general is useful for AI navigation, as ships can easily avoid hostile sectors without needing to check what's inside ([#34](https://github.com/Jacudibu/rusty_space/issues/34)).

✅ **Implemented:** Besides that, colored sector borders in the respective faction color is mostly a visual effect.

# Analysis: How do other Games manage Sector Ownership?
### X4: Sector Claim Modules
Setup: Stations contain administration modules.
Action: The first faction to build one of those modules owns the sector. 
Reward: ??? I don't think there's any direct advantage besides being able to police said sector

Downsides: Transferring Sectors in a peaceful way is not possible.

### Screeps: Dump resources into Control Nodes
Setup: Most Sectors hold a Controller. 
Action: A creep has to be ordered to move to that controller and actively increase a claim timer.
Reward: Claiming a sector doubles the resources inside.

### EVE
Setup: Territorial Claim Units & Infrastructure Hubs
Action: TCUs/IHubs need to be built in a system and regularly provided with resources
Reward: TCUs lower fuel consumption of stations in that system, IHubs allow all kinds of sector upgrades (Jump Beacons / Jammers, allowing Capital Shipyards, More Ore & Anomalies)

### AI War
Setup: Build one of multiple Command Stations
Action: The building needs to be built
Reward: Depending on the built station, the sector will have different buffs. Military stations are way bulkier too.


# Claiming Sectors should not be free.
✅ **Implemented:** I like the idea that laying claims to a sector comes with a reoccurring cost, as that keeps the economy busy. It increases with every module that's built in there, to give people yet another reason to expand.

✅ **Implemented:** Optionally paying more for a greater reward is a very juicy idea as well, that's what [upgrades](#upgrades) are for.

💡 **Idea:** Could also somewhat exponentially increase the cost, instead of adding the same amount for every module.

## Potential Rewards
💡 **Idea**
- ✅ **Implemented:** Other factions cannot claim a sector while it is already claimed. It must first be forced into a neutral state.
- Increase the amount of ore found in asteroids. ✅ **Implemented:** That's one of the [upgrades](#upgrades)
- Buff friendly ships. ✅ **Implemented:** So are these
