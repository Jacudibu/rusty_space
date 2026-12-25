The game world is spread out across a hexagonal grid. Every single one of those cells represents a sector.
Boundaries between sectors cannot be directly crossed, units need to pass through gates within the sectors in order to initiate a sector transition through hyperspace. There are fewer gates than sector edges - which means that some sectors might only be reached through certain paths, forming natural hubs and choke points. There might be bigger, visual gaps on the map in order to separate sectors which aren't easily reached from one another through a direct gate path. 

Some sectors might be completely empty (except for a single gate leading elsewhere), others might host busy asteroid fields or solar systems. Either are useful for players: providing either a comparatively safe, empty building space or valuable resources to fuel such a spot.  

### Sector Ownership
A sector can be claimed by a faction. This will be represented visually by differently colored edges. 
Ownership doesn't directly change anything mechanics wise, but factions will be more inclined to keep hostile units outside their owned sectors. Some factions might already view it as a hostile action to just claim a sector right next to them, leading to interesting border conflicts.

### Sector Borders
**Lore:** Every sector is a bubble of space which is only stable within a certain range. There's nothing beyond its edge, so that's where every ship comes to a halt. Gates are the only connection between two bubbles.

The loading screen tells players about it (`crates/gui/src/loading_screen.rs`).

**In the game:** Ships are stopped as soon as they reach the border. They are still able to turn around and fly away from it on their own, nothing pulls them back.
It's hard to notice during normal gameplay, since every target is inside of a sector. It's mostly for ships which are about to enter a gate and then get other orders: They don't slow down on their way to a gate, and our current transport ships need about 170 units to stop.

**Ideas for later:** *(nothing of this has been decided yet)*
- Some bubbles might be unstable, so their border slowly shrinks and pulls everything towards the center of the sector.
