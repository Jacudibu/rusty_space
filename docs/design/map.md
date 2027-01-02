✅ **Implemented**

The game world consists of hexagonal [sectors](#sector-sizes). They come in [clusters](#random-maps) of sectors that touch each other. There's nothing but empty space in between, which makes it easier to recognize where you are.
Boundaries between sectors cannot be directly crossed, units need to pass through gates within the sectors in order to initiate a sector transition through hyperspace. There are fewer gates than sector edges - which means that some sectors might only be reached through certain paths, forming natural hubs and choke points.

Some sectors might be completely empty (except for a single gate leading elsewhere, and their [generator](sector_claiming.md#generators)), others might host busy asteroid fields or solar systems. Either are useful for players: providing either a comparatively safe, empty building space or valuable resources to fuel such a spot.  

### Random Maps
✅ **Implemented**

Every new game starts on a different map. It has no end, but only the sectors that somebody is able to reach really exist. All others get created once somebody opens a [gate](#gates) that leads to their cluster, so nobody needs to simulate them before that.

- **Seed:** The entire map depends on a single number and on its [settings](#map-settings), no matter which gates get opened first. `cargo run -- --seed 42` always leads to the same map, and the number of any other one is written into the log. Save files contain it as well.
- **Clusters:** A couple of sectors that are right next to each other. The space between two clusters would usually be large enough for another sector, but there's nothing in there, and no way to get there. Only the lines between two gates lead across it, some of which are a lot longer than others. That doesn't make a difference to ships, they always need the same time to get through a gate.
- **Sizes:** Every sector has its own [size](#sector-sizes), and the largest ones are easy to recognize from far away. The largest one in every cluster always is a solar system with lots of planets.
- **Gates:** There's a way to everywhere, but it might be a detour. Within a cluster, there are just enough gates to get from every sector to all the others. The clusters themselves are connected through the two sectors that are closest to each other. On top of that, there are some additional gates, depending on the [gate frequency](#map-settings). Some sectors are dead ends because of that, and others are hubs with lots of gates. Only the gates between two clusters are closed at first, the ones within a cluster are always open. The [first sector](#gates) is the only exception. That's why opening a gate creates the entire cluster behind it. There's always at least one more gate to open.
- **Asteroid fields** are the most common sectors. There are always at least two kinds of [asteroids](raw_resources/asteroids.md) in there, sometimes three or four. The amounts are random: it might be about the same of everything, or a lot more of one of them. The larger the sector, the more of them there are. Nobody is able to [build stations](raw_resources/asteroids.md#stations) in there.
- **Solar systems:** There's one in every cluster, and it's always the largest sector in there. Players can add [more of them](#map-settings). There are one to three [planets](raw_resources/terrestrial_planets.md) or [gas giants](raw_resources/gas_giants.md) around the star, and up to seven of them in the largest sectors. All of them are on the [orbits](#orbits) below. That's also where the gates and the generator are, each of them on a random one. By default, every third system has an [asteroid belt](raw_resources/asteroids.md#asteroid-belts) as well, as long as it has at least three orbits.
- **Empty sectors** offer lots of space for stations.
- **[Names](#names):** Every cluster is named after a real star.

New asteroids and gases show up as soon as they are part of the [data files](../../assets/data/README.md). That only changes sectors which don't exist yet.

Players start in the largest sector of the first cluster, together with all of their ships. That's their [tiny pocket of space](../README.md#start). Like the largest one of any other cluster, it's a solar system. But this one always has a temperate planet with oceans, which is where [players start](raw_resources/terrestrial_planets.md#starting-on-a-planet). The [generator](sector_claiming.md#generators) is on the same orbit, right on the other side of the star. There's also a gas giant with hydrogen and methane, and an [asteroid belt](raw_resources/asteroids.md#asteroid-belts) with iron, crystals and copper. That's everything it takes to build all T1 [station modules](items_and_progression.md#tiers-of-station-modules), all in one place. The belt never respawns, so there's a reason to look for more somewhere else. There's always an asteroid field with cobalt in one of the clusters next to the first one, because the [gates](#gates) after that need it. Ice might be further away. The other sectors of the cluster are hidden until somebody [opens a gate](#gates). They are as random as everywhere else, and so is the amount of closed gates that lead to the next clusters.

The numbers are first guesses, they are defined in `crates/map_generation`, `crates/new_game` and the defaults of `MapSettings`. `cargo run -- --test-universe` still starts in the small test universe, which is always the same.

💡 **Idea:** Sectors further away from the start have more resources, or rarer ones.

### Names
✅ **Implemented**

Players talk about sectors and planets by their name, coordinates don't show up anywhere on a random map:

- **Clusters** are named after a real star, for example Absolutno. All names are in a single [data file](../../assets/data/README.md).
- **Sectors** have the name of their cluster and a letter: Absolutno A, Absolutno B, and so on.
- **Stars** have the same name as their sector.
- **Planets** also have a Roman number, starting with the one that's closest to the star: Absolutno A-I, Absolutno A-II, and so on. Whoever [settles on one](raw_resources/terrestrial_planets.md#colonies) may give it another name.
- **Gates** have the names of both sectors, even if nobody has ever been on the other side.

There are never two clusters with the same name, no matter in which order they are found. The ones around the start use up all names first. Only those which are really far away have to use one of them again, together with a number: Absolutno 2 A.

The seed of the map decides which cluster gets which name.

### Map Settings
✅ **Implemented**

Players decide what their map is going to be like before they start a new game. None of it can be changed later on, since it also counts for all the sectors nobody has found yet.

- **Presets** change everything below at once: Standard, Rich or Sparse. Every single setting can still be adjusted after that.
- **Seed:** A random number, or the one of a friend.
- **Asteroid fields, star systems and empty sectors:** How common they are. That doesn't include the [largest sector of every cluster](#random-maps), which always is a star system. So with 10 % star systems, every tenth of the other sectors is another one. By default, there aren't any others, and it's 60 % asteroid fields and 40 % empty sectors. They always add up to 100 %: raising one of them lowers the other two by the same amount, and the other way around. If one of them is already at 0 %, the last one takes the rest. The [size](#sector-sizes) of a sector only decides who gets what, so these are still the right numbers for all of these sectors together.
- **Asteroid belts:** How many star systems have an [asteroid belt](raw_resources/asteroids.md#asteroid-belts), from 0 to 100 %. Only counts systems with enough space for one. The one players start in always has a belt. A higher frequency only adds more belts, all the others stay the same.
- **Minimum and maximum cluster size:** How many sectors there are in a [cluster](#random-maps), both between 2 and 8. Every size in between is just as likely as all the others. By default, that's 3 to 6 sectors. The larger the clusters, the more there is to find behind a single closed gate.
- **Gate frequency:** The odds for a gate between two neighbors that would also be connected without it. That counts for sectors within the same cluster, and for clusters that are next to each other. A lower frequency means more linear connections and dead ends. With 0 %, there's only a single way to everywhere. The default is 25 %. A higher frequency means more possible paths from one sector to another, which also makes it harder to defend something.
- **Gate cost:** How many goods it takes to open a [gate](#gates). Which ones only depends on its distance to the start.
- **Ores:** Every single one of them has its own frequency (how likely it is to find a field or a belt with it), density (how many asteroids there are in a field or a belt) and richness (how much ore there is in every asteroid, which also makes them larger). Some ores are harder to find than others, even if all of them are at 100 %. The highest possible value is 200 %.

- **Ships and stations:** What players start with, on top of their [planet](raw_resources/terrestrial_planets.md#starting-on-a-planet). By default, that's three ships and no stations. With stations, the generator is already running, otherwise nobody owns the first sector. There are up to 1000 ships of every kind, but only one station, so all of them always fit into the first sector. Instead, players choose the size of each station from 1 to 10, or 0 to start without it: a larger one has more modules, storage, docking bays and goods.
- **Exchange string:** A short text that contains the seed and everything above, including the ships and stations. Copy it to share a start with somebody else, or paste one to get exactly the same. It looks like `>>>AbCd...<<<`, just like in Factorio. Strings from older versions stop working when there are new settings.

The gate frequency only adds gates. What's inside of a sector always stays the same. There's no setting for the space between clusters. On average, it's a bit wider than a normal sector, and anything beyond that looked too far away.

The first sector always offers everything that's needed to get started, but the settings for ores also count for its asteroid belt.

An optional **preview** shows as much of the map as there's space for. It can't be moved around, since it's only there to get an idea of the settings, and shouldn't take away all of the surprises.

💡 **Idea:** Once there are [AI factions](factions.md#ai-factions), choose how much of the map is already open and developed, see [the start](../README.md#start).

### Orbits
✅ **Implemented**

Everything inside of a solar system orbits around the star in its center: planets, gates, stations and the generator. The closer something is, the faster it moves, so things on different orbits are going to pass each other over and over again. That's why orbits need to be far enough away from each other to fit a station on each of them, no matter where everything else is right now.

Ships aren't in orbit, they fly wherever they want. But they move along with whatever they are working on: construction sites, gas giants, and asteroids in a belt. The same goes for ships that are waiting for their turn to dock or to harvest.

In a normal sector, there's only enough space for three orbits, so new stations end up on one of the existing ones if there are that many. The smallest sectors have two of them, and the largest ones have seven.

The space between orbits is a minimum. An [asteroid belt](raw_resources/asteroids.md#asteroid-belts) takes the place of at least one orbit, and all the others have to be far enough away from its innermost and outermost asteroid. So there's more space in between two orbits if there's a belt.

### Stars
✅ **Implemented**

Stars have between 0.2 and 3 times the mass of our sun. Their [class and color](artistic_vision.md#planets-and-stars) follow from that:

| Class | Mass, compared to the sun | Chance |
|---|---|---|
| M (red) | 0.2 to 0.44 | 25 % |
| K (orange) | 0.45 to 0.79 | 34 % |
| G (yellow) | 0.8 to 1.03 | 11 % |
| F (pale yellow) | 1.04 to 1.39 | 15 % |
| A (white) | 1.4 to 2.09 | 9 % |
| B (light blue) | 2.1 to 3 | 6 % |

In reality, about three out of four stars are red. But the gate network is artificial, so it doesn't have to follow the same odds: the ancients decided which stars they connected. Only the [first one](#random-maps) is always similar to our sun: it's just as bright as it has to be for the planet players start on. There are no O stars (blue), because those burn out after a few million years, and the ancients have been gone for a lot longer than that.

### Sector Sizes
✅ **Implemented**

Sectors are hexagons with a radius that's anywhere between 75 % and 200 % of the normal one. About half of them have exactly 100 %, most of the others are close to it, and only about one out of 30 is larger than 165 %. With twice the radius, there's four times as much space: more room for stations, more asteroids, and more [orbits](#orbits) around a star. But ships also need longer to get from one gate to the next one.

The size also makes a difference for what's inside. What counts is how large a sector is compared to the ones in its own [cluster](#random-maps) and in those next to it, except for the largest ones. The more of them are smaller, the more likely it is a solar system, and the more of them are larger, the more likely it is an asteroid field. The largest one of every cluster always is a solar system, no matter what. All the others only make a difference if players have asked for [more star systems](#map-settings). Empty sectors are just as common with every size.

They wouldn't fit into a normal hexagonal grid without gaps, so every sector can be anywhere on the map. New ones are placed into the corner between two others, or at the edge of a single one. Two sectors in a cluster either share a part of their border, or they are so far away from each other that there'd be enough space for another one. Only the corners don't always fit together, which leaves some tiny holes between three sectors. They never overlap.

The first sector follows the same rules as the largest one of any other cluster. It's just never smaller than 100 %, because an [asteroid belt](raw_resources/asteroids.md#asteroid-belts) wouldn't fit otherwise.

### Lore
Space is separated into small bubbles, which people call sectors nowadays. Every single one of them is only stable within a certain range, and some are larger than others. There's nothing beyond its edge, so that's where every ship comes to a halt. Gates are the only connection between two bubbles. Nobody really knows how the bubbles or the gate network work.

Bubbles are 3D, it's just the [user interface](artistic_vision.md#the-user-interface-of-a-colony) that simplifies them into 2D.

The loading screen tells players about most of this (`crates/gui/src/loading_screen.rs`).

There's a [generator](sector_claiming.md#generators) in every bubble, left behind by an ancient civilization that nobody understands. Even while dormant, these generators could be the reason why the bubbles exist in the first place. But it's only safe to build something in there once somebody powers them. Asteroids don't even leave a scratch on them, while everything we build gets torn apart sooner or later.

💡 **Ideas**
- Bubbles protect everything inside from dangerous space radiation, but a dormant generator isn't strong enough for that. It only keeps the bubble itself alive.
- Ships can withstand this radiation for a while, stations can't. That's why they stop working when their generator runs dry, and why it needs more energy for every module. Planets protect their [colonies](raw_resources/terrestrial_planets.md#colonies) on their own.
- The same civilization might have built the gates. Both are machines that wake up if somebody throws enough goods at them. But [gates](#gates) stay open forever, while generators stay hungry.
- Some bubbles might be unstable, so their border slowly shrinks and pulls everything towards the center of the sector.

### Gates
✅ **Implemented**

Gates can be closed. Ships don't get through those, and they don't even look for anything on the other side. Whoever wants to change that has to throw enough goods at them:

- **Deliveries:** Players see which goods a gate needs, how many of them are already there, and how many are still on their way. Same as for [generators](sector_claiming.md#generators), they decide with a box on every gate whether their traders deliver those. The box is empty by default. The last goods are worth a lot more to them, otherwise they'd always find something better to do. Ships can also be sent there by hand, no matter what the box says. Nobody is able to get the goods out again. Ships don't dock at a gate, it's enough to be close by.
- **Opening:** Nothing happens on its own. Once everything is there, players decide when it's time to press the button.
- **Both sides:** A gate and its counterpart always open together. It's enough to fill one of them. Each side has its own goods, and whatever has been delivered to the other one ends up in a [cargo crate](#cargo-crates) right next to it.
- **Who can do that:** Everyone in a neutral sector, and only the owner in any other one. If somebody claims the sector in the meantime, they also get everything that has already been delivered.
- **No way back:** Nobody is able to close a gate again, so defense isn't too easy.

Every pair of gates knows on its own whether it's open and what it needs. A [huge universe](../README.md#start) that's already developed just starts with lots of open gates, so small fish don't have to care about any of that until they get to its edge.

The further away from the start a gate is, the more advanced goods it needs. What counts is how many clusters players have to cross to get there. If a gate is between two of them, it's the one that's further away:

| Distance | Goods |
|---|---|
| From the first sector to the others in its own cluster | Refined metals and a few wafers |
| 1 to 2 clusters | Everything T1 [modules](items_and_progression.md#tiers-of-station-modules) are made of: steel beams, panels, machine parts |
| 3 to 6 clusters | The same for T2 modules: superalloys, composites, control units |
| All others | The same for T3 modules: smart plating, superconductors, batteries |

The first sector is the only one with closed gates to its own cluster, so that everyone gets to open a cheap one first. Just like everywhere else, nobody sees what's behind them until then. If that sector has open gates to some others of the cluster, they all show up at once. The goods for T3 are [made in T2 modules](items_and_progression.md#made-in-t2-modules). Batteries need lithium, so the map ends at these gates for everyone without a [colony](raw_resources/terrestrial_planets.md#colonies). Rare earths, lithium and helium have always been somewhere in front of them on hundreds of maps, at most five clusters away from the start.

How many goods it takes is one of the [settings](#map-settings), and 100 % is just a first guess, defined in `crates/map_generation/src/gate_costs.rs`. In the test universe, there's a single closed gate to the left of the first sector, and it's a cheap one.

On a [random map](#random-maps), most closed gates lead to another cluster, and the ones in the [first sector](#gates) also to its own. Most of the time, nobody has ever seen what's over there, and none of it exists before the gate opens. There's no counterpart on the other side until then, just a line on the map that fades out in the right direction. The details of the gate give a rough hint about the first sector behind it: something bright, lots of rocks, or just darkness. All the others in that cluster are a surprise.

If there's more than one gate that leads to the same cluster, only one of them opens. The others stay closed, but they get their counterpart.

💡 **Ideas**
- [Another faction](factions.md#meeting-other-factions) might come through a gate as soon as it opens.
- If a gate connects two sectors that already exist, players are able to see that, and get a warning when the other side starts to power it.

### List of Closed Gates
✅ **Implemented**

A window at the right side of the screen lists every closed gate in all sectors that have been discovered so far. Each of them shows its goods, how many of these are already there or on their way, and a hint about the other side. Players tick the box for their traders and open the gate right in there. A click on a gate selects it.

Gates that are ready come first, followed by the cheapest ones. The ones only somebody else may open are at the end. If both sides of a gate already exist, each of them has its own entry, because they also have their own goods.

### Cargo Crates
✅ **Implemented** ([#148](https://github.com/Jacudibu/rusty_space/issues/148))

Whatever is left behind drifts through space inside a cargo crate. That happens for four reasons:

- **Dropped cargo:** Players tell their ships to leave something at a certain position with the menu for right clicks, or to drop everything right away with a button in the window of the ship. The latter also cancels everything the ship was about to do. In both cases, the crate ends up right behind the ship.
- **Destroyed ships:** A random part of the cargo survives, up to half of each item. Some ships leave a [wreck](#wrecks) instead of a crate, with the cargo still inside.
- **Destroyed stations:** Same here, but that also includes the materials they were made of.
- **Opened gates:** If a [gate](#gates) is opened from the other side, nobody needs the goods that have already been delivered to this one.

Crates have space for everything. Anyone may put something inside or take it out again, no matter who has left it there. For traders, it's just another place that sells goods, only that they don't cost anything. That includes our own ones, so whatever we drop might be gone soon.

If there's already a crate nearby, new cargo ends up in there. Crates only disappear once they are empty. There's no space for them inside a station or a gate, so ships can't drop anything in there, and nothing is left if they are destroyed.

### Wrecks
✅ **Implemented** ([#158](https://github.com/Jacudibu/rusty_space/issues/158))

30 % of all destroyed ships leave a wreck behind instead of a cargo crate, even if they didn't have any cargo. All that's left to see is a colorless, transparent outline of their hull. Wrecks don't belong to anybody, and stay until somebody takes care of them.

- **Cargo:** Whatever has survived is still inside, and anyone may take it out right there. It's not possible to put anything inside.
- **Parts:** Between 10 % and 30 % of the materials of the ship can be recovered. That's decided at random as soon as it's destroyed, and players see the exact amounts if they select the wreck. These can only be recycled. For that, a ship with a [tractor beam](ship_configuration.md#tools) has to tug the wreck to one of its own stations with a [recycling module](stations.md#recycling). On the way, the wreck trails right behind it. It's as heavy as the ship used to be, and that [weight](ship_configuration.md#slots) is added to the one that hauls it, so large wrecks slow it down a lot more than small ones. Traveling through gates takes as long as always.
- **Close to a station:** Ships only drop the wreck somewhere around the station, which has tractor beams of its own and [pulls it in](stations.md#recycling) from there.
- If the ship gets something else to do, retreats or is destroyed, the wreck stays where it is, and anyone may continue from there. Only if that happens inside a gate, both of them are gone.

Players tell a ship to do that with the menu for right clicks, which always chooses the station that's the closest to the wreck. [Recyclers](factions.md#what-can-a-faction-do) do it on their own.

### Sector Ownership
✅ **Implemented**

A sector can be [claimed](sector_claiming.md) by a faction. Its edges and its generator have the color of the owner. Nobody else is able to build or run stations in there.

💡 **Idea:** Factions will be more inclined to keep hostile units outside their owned sectors. Some factions might already view it as a hostile action to just claim a sector right next to them, leading to interesting border conflicts.

### Sector Borders
✅ **Implemented**

Ships are stopped as soon as they reach the border. They are still able to turn around and fly away from it on their own, nothing pulls them back.
It's hard to notice during normal gameplay, since every target is inside of a sector. It's mostly for ships which are about to enter a gate and then get other orders: They don't slow down on their way to a gate, and our current transport ships need about 170 units to stop.
