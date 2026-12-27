💡 **Idea**

Collecting ideas on how to improve things further down the line here.

# Sectors

✅ **Implemented:** Sectors know which ships are inside, and ships don't belong to any sector whilst they are inside a gate. But all
ships are still updated at once.

Sectors store an array of EntityIDs of ships inside them. Instead of updating all ships at once, we'll only process a
bunch of sectors per frame. Ships will be removed from a sector as soon as they enter the gate.

A resource will keep track of all ships which are currently transitioning, and they'll get an extra component to be
ignored by other systems.

# Custom Ship Icons
Custom ship configurations can use customized ship icons. Every Ship tier should come with its own set of "base" Icons for generic roles, such as freighter or fighter. Users can then add other, smaller detail icons on top, e.g. a small gun at the font or a missile icon in the center. Instead of having one entity with multiple sprite children, save these sprites dynamically as new assets, alongside selected versions.

# Station Balancing

In X4, players can usually just pick a single sector as their home base and put an infinite amount of infinitely big
Stations there. While practical (and also rather logical), this approach completely removes any need to actually expand.
In order to remedy this and make sector ownership matter more, building bigger stations or multiple stations in the same
sector should come at a cost.

✅ **Implemented:** Stations themselves don't become more expensive. Instead, the [generator](design/sector_claiming.md#generators)
of a sector needs more energy cells for every module that's built in there. Could explain that away with weird space magic
effects, which get harder to withstand the more there already is in the vicinity or so.

Some other ideas:

- Systems with lots and big stations attract space bugs, which want to eat that juicy metal (Similar to Kha'ak in X4,
  but instead of just randomly appearing in mining areas, they get drawn to the stations here)
- ✅ **Implemented:** There's a minimum distance between stations, probably twice its size or so.
- Building Stations in systems with Solar Systems require expensive radiation shielding and cannot be placed within vicinity to the orbit paths of planets... and only at a distance to the sun which would avoid component malfunction.
- Building Stations in systems with Asteroids require expensive protective plating. ✅ **Implemented:** For now, it [isn't possible](design/raw_resources/asteroids.md#stations) at all.
- Ores can be compressed at stations and then be moved more efficiently to different sectors -> if someone builds a station in an asteroid field, it'd probably be this or a refinery. Thus, make compressed ore easier to transport than refined metals.

# Rendering

Might try to spin our own there, allowing us the following:

- Using proper 2D Transforms, dropping the Z values for vectors and simplifying rotations.
- Every sector renders the entities inside if it's visible. The final image is just stitched together. Might be able to parallelize this.

But before we invest any energy into this, we first need to have a bunch of cross-sector logic going and the whole
simulation needs to be fleshed out enough to do some meaningful benchmarks. A nice learning opportunity, even if things
might fail.
