# Terrestrial Planets
💡 **Idea**

*Planets which are mainly composed of rock and metal and have at least semi-solid surfaces may serve as a mid- to lategame resource source. They are rarer than asteroids and require a heavy resource investment to exploit them. Similarly to gas giants, they can serve as a near infinite source of materials in the late game.*

So far, all they do is fly in circles around their star.

## Resources
🛠️ **Planned:** Planets share most of their resources with asteroids: iron ore, crystal ore, copper ore and ice. But **lithium** only exists on planets. Batteries and fusion cores need it, so nobody is able to build [T3](../items_and_progression.md#tiers-of-station-modules) without a colony. Everything up to T2 works without planets.

What a planet has depends on how [warm](../artistic_vision.md#planets-and-stars) it is, and so does what's needed for every building on it. All of these materials contain something from asteroids or gas giants, so no planet can make them on its own. This is just a first version, playtesting is going to show how it works out:

| Climate | What it's good for | What's missing | Every building also needs |
|---|---|---|---|
| Molten | The richest iron, crystal and copper ores | Ice, Lithium | Superalloys |
| Hot | Lithium, left behind by oceans that have dried up | Ice | Coolant |
| Temperate | Oceans and crops that grow on their own, so this is the best place to start | Lithium | Nothing |
| Cold | Endless ice | Lithium | Composites, as insulation |

## Colonies
🛠️ **Planned** ([#21](https://github.com/Jacudibu/rusty_space/issues/21))

Players can settle on planets. That works just like building a station, but its modules are called buildings here. Resources on planets never run out.

The first building of every colony is a spaceport. The one on the planet where players [start](#starting-on-a-planet) already exists. All others need the same materials as [T2 modules](../items_and_progression.md#tiers-of-station-modules), including the first one on another planet.

Colonies never have everything they need. Ships have to bring the rest, and what that is depends on the planet.

There's no limit for the number of buildings, but they get more expensive the more of them there are. So it's up to the players how many they want to afford. Every planet counts its own buildings, so it's always worth it to settle on another one. What makes them more expensive has to be something that doesn't exist on the planet itself, because everything else is endless.

### Buildings
| Where | Building | What it does |
|---|---|---|
| Only on planets | **Mine** | Digs up a single resource forever, without any ships. How fast depends on the [climate](#resources) |
| | **Power plant** | Provides [power](#power) for all the other buildings |
| | **Spaceport** | Ships land here instead of at a docking bay. [Launching](#gravity) them costs energy cells |
| Planets and stations | **Farm** | Grows crops. That needs water, except on temperate planets, where they grow on their own |
| | **Factories** | Make all the [goods](../items_and_progression.md#goods) that only need T0 or T1 modules |
| | **Storage** | Same as on stations |
| | **Small shipyard** | Enough to build the first ships |
| Only on stations | **High-tech factories** | Make all the goods that need [T2 modules](../items_and_progression.md#made-in-t2-modules), such as superconductors. That only works in weightlessness |
| | **Large shipyards** | Large ships would never get off the ground |

Lithium only exists on planets, and high-tech goods can only be made in space. So neither of them can replace the other.

### Power
Buildings don't need any energy cells. Power plants keep them running instead, and use whatever the planet has to offer: lava, wind or sunlight. The more there is on a planet, the more of them it needs.

If there's more power than necessary, the rest gets stored in energy cells, without any additional buildings. Colonies need some of them for the [generator](../sector_claiming.md#generators) of their solar system, because nobody can build solar panels in space before it's running.

If there's not enough power, all buildings slow down by the same amount.

### Owners
Only one faction can settle on a planet at the same time, so good ones are worth racing for. Once there's [combat](https://github.com/Jacudibu/rusty_space/issues/29), others are able to bombard them.

💡 **Ideas**
- Planets could be the only place where nobody needs a powered [generator](../sector_claiming.md#generators) to build something.
- Colonies stay with their owner, even if somebody else claims the sector around them. That way, there's always a home to start over from.

### Starting on a Planet
🛠️ **Planned**, but only for later: Players [start](../../README.md#start) on a planet, instead of somewhere in space with a random assembly of stations. It's always a temperate one. In order to expand, they have to power the generator of their solar system.

💡 **Idea:** T0 factories are enough for that. They're able to make everything for the first T1 ships, as long as [hydrogen](../items_and_progression.md#raw-resources) can be made out of water. The first trip then goes to a gas giant, because T1 modules need its methane.

## Gravity
🛠️ **Planned**

Because of its gravity, launching a ship from a planet costs energy cells. The spaceport takes them out of the storage of its colony, so ships don't need any fuel tanks. Landing is free.

That makes up for the endless supply on the ground, and asteroids stay the cheaper source for as long as there are enough of them. Colonies make energy cells out of their own [power](#power), so nobody gets stuck on the ground because some other resource is missing.

💡 **Ideas**
- Launches cost more on heavier planets, and with more cargo on board.
- Later on, [space elevators](asteroids.md#nickel--iron) could get rid of these costs.

## Open Questions
- How do [generators](../sector_claiming.md#generators) affect planets? There's no need to decide that yet.
- What happens to a colony that has been bombarded for long enough? Can somebody else take it over?
- Do buildings have [tiers](../items_and_progression.md#tiers-of-station-modules) as well, or do players just build more of the same?
- Buildings on temperate planets don't need anything from space at first. So what makes them more expensive over there? Steel beams could work, because they need methane from gas giants.
