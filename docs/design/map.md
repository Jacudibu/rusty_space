✅ **Implemented**, but only as a small test universe so far. Bigger ones are going to be [generated randomly](https://github.com/Jacudibu/rusty_space/issues/16).

The game world is spread out across a hexagonal grid. Every single one of those cells represents a sector.
Boundaries between sectors cannot be directly crossed, units need to pass through gates within the sectors in order to initiate a sector transition through hyperspace. There are fewer gates than sector edges - which means that some sectors might only be reached through certain paths, forming natural hubs and choke points. There might be bigger, visual gaps on the map in order to separate sectors which aren't easily reached from one another through a direct gate path. 

Some sectors might be completely empty (except for a single gate leading elsewhere, and their [generator](sector_claiming.md#generators)), others might host busy asteroid fields or solar systems. Either are useful for players: providing either a comparatively safe, empty building space or valuable resources to fuel such a spot.  

### Orbits
✅ **Implemented**

Everything inside of a solar system orbits around the star in its center: planets, gates, stations and the generator. The closer something is, the faster it moves, so things on different orbits are going to pass each other over and over again. That's why orbits need to be far enough away from each other to fit a station on each of them, no matter where everything else is right now. There's only enough space for three orbits, so new stations end up on one of the existing ones if there are that many.

### Lore
Space is separated into small bubbles, which people call sectors nowadays. Every single one of them is only stable within a certain range. There's nothing beyond its edge, so that's where every ship comes to a halt. Gates are the only connection between two bubbles. Nobody really knows how the bubbles or the gate network work.

Bubbles are 3D, it's just the [user interface](artistic_vision.md#the-user-interface-of-a-colony) that simplifies them into 2D.

The loading screen tells players about most of this (`crates/gui/src/loading_screen.rs`).

There's a [generator](sector_claiming.md#generators) in every bubble, left behind by an ancient civilization that nobody understands. Even while dormant, these generators could be the reason why the bubbles exist in the first place. But it's only safe to build something in there once somebody powers them.

💡 **Ideas**
- Bubbles protect everything inside from dangerous space radiation, but a dormant generator isn't strong enough for that. It only keeps the bubble itself alive.
- Ships can withstand this radiation for a while, stations can't. That's why they stop working when their generator runs dry, and why it needs more energy for every module. Planets protect their [colonies](raw_resources/terrestrial_planets.md#colonies) on their own.
- The same civilization might have built the gates. Both are machines that wake up if somebody throws enough goods at them. But gates stay open forever, while generators stay hungry.
- Some bubbles might be unstable, so their border slowly shrinks and pulls everything towards the center of the sector.

### Gates
🛠️ **Planned**

Gates need to be opened before anybody can use them. Nobody is able to close them again after that, so defense isn't too easy. Right now, all of them are always open.

💡 **Ideas**
- Opening a gate costs a lot of goods.
- The sectors behind a gate are only generated and simulated once it's open, so the map can keep on growing.
- [Another faction](factions.md#meeting-other-factions) might come through a gate as soon as it opens.
- If a gate connects two sectors that already exist, players are able to see that, and get a warning when the other side starts to power it.

### Sector Ownership
✅ **Implemented**

A sector can be [claimed](sector_claiming.md) by a faction. Its edges and its generator have the color of the owner. Nobody else is able to build or run stations in there.

💡 **Idea:** Factions will be more inclined to keep hostile units outside their owned sectors. Some factions might already view it as a hostile action to just claim a sector right next to them, leading to interesting border conflicts.

### Sector Borders
✅ **Implemented**

Ships are stopped as soon as they reach the border. They are still able to turn around and fly away from it on their own, nothing pulls them back.
It's hard to notice during normal gameplay, since every target is inside of a sector. It's mostly for ships which are about to enter a gate and then get other orders: They don't slow down on their way to a gate, and our current transport ships need about 170 units to stop.
