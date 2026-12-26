Sectors are neutral by default. But that's boring! So how do we claim them and what do we get in return?

# Generators
🛠️ **Planned** ([#31](https://github.com/Jacudibu/rusty_space/issues/31))

Every sector has a generator. Nobody has to build them: They're remnants of an ancient civilization that nobody understands, and they stay dormant until somebody supplies them with energy cells.

- **Claiming:** Whoever powers a dormant generator owns the sector. Factions have to do that before they can build in there, and nobody else is able to run stations in it.
- **Running costs:** Generators need energy cells all the time, and even more of them for every module that's built in their sector (see [running costs](running_costs.md#sectors)).
- **Supplies:** Every generator has its own storage, which lasts for about ten minutes when it's full. Traders keep it filled, for now with regular buy orders, just like those of a station. Players can turn that on and off with a box on every generator, which is ticked for all sectors they own. Neutral sectors start with an empty box, and ticking it makes their traders claim that sector. Ships can also be sent there by hand, no matter what the box says.
- **Losing a sector:** As soon as the storage is empty, the sector becomes neutral, so it's clearly visible why all of its stations stop working. Nothing gets produced or built in there anymore. Ships are still able to dock, undock, and exchange goods with these stations, so their owner has some time to evacuate everything. By default, the box stays ticked until somebody else claims the sector, so traders also try to win it back on their own.
- **Taking over:** Whoever powers the generator next also gets all the stations in its sector. That could be somebody else, but their previous owner is also able to win them back.
- **No exceptions:** Even the first sector of a faction works like that, so it's possible to lose everything. It's a good idea to always keep some energy cells in stock: Ships are still able to take them out of a station that has stopped working, and bring them to the generator by hand.

To take a sector away from somebody else, just keep blowing up its supplies for long enough. With a large fleet, even a small fish is able to do that. Sectors without a star are the easiest targets: They can't make any [energy cells](items_and_progression.md#t1-pure-scrap) on their own, so they always depend on deliveries.

💡 **Ideas**
- Not all generators are the same. Some of them need more than others, have to be repaired first, or want something a lot stranger than energy cells. That's something for later, a single kind is enough for a start.
- Once there's combat, stations could blow up if nobody powers their generator for too long. That turns every siege into a race.
- Factions can build things around their generators, such as storage for a longer siege, or something that makes them need less.
- In a universe that's already developed, a couple of sectors stay neutral, so that newcomers have a place to settle down.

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
🛠️ **Planned:** I like the idea that laying claims to a sector comes with a reoccurring cost, as that keeps the economy busy. It increases with every module that's built in there, to give people yet another reason to expand.

💡 **Idea:** Optionally paying more for a greater reward is a very juicy idea as well. Could also somewhat exponentially increase the cost, instead of adding the same amount for every module.

## Potential Rewards
💡 **Idea**
- 🛠️ **Planned:** Other factions cannot claim a sector while it is already claimed. It must first be forced into a neutral state.
- Increase the amount of ore found in asteroids
- Buff friendly ships

# Open Questions
- Is anybody able to loot the stations in a neutral sector? For now, goods can only be exchanged with stations of the same faction.
