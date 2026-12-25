Sectors are neutral by default. But that's boring! So how do we claim them and what do we get in return?

# Generators
🛠️ **Planned** ([#31](https://github.com/Jacudibu/rusty_space/issues/31))

- Factions need to claim a sector in order to build in it, and nobody else is able to run stations in there.
- Claiming a sector requires a generator, and that one needs goods all the time (see [running costs](running_costs.md)).
- Without these goods, all stations in the sector shut down. If that takes too long, the sector becomes neutral again, and anybody can claim it.
- The first sector of a faction is free, so nobody ever loses everything.

That's also how to take a sector away from somebody else: Just keep blowing up its supplies for long enough. With a large fleet, even a small fish is able to do that.

💡 **Ideas**
- The more there is in a sector, the more its generator needs. That's yet another reason to expand, and explains the "weird space magic effects" in our [notes](../notes.md#station-balancing).
- Generators run on energy cells.
- Stations blow up some time after their generator has lost its power. If somebody else powers a new one before that happens, they get to keep the stations. That turns every siege into a race.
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
🛠️ **Planned:** I like the idea that laying claims to a sector comes with a reoccurring cost, as that keeps the economy busy.

💡 **Idea:** Optionally paying more for a greater reward is a very juicy idea as well. Could also somewhat exponentially increase the cost based on the size of the stations owned in that system to give people yet another reason to expand.

## Potential Rewards
💡 **Idea**
- 🛠️ **Planned:** Other factions cannot claim a sector while it is already claimed. It must first be forced into a neutral state.
- Increase the amount of ore found in asteroids
- Buff friendly ships
