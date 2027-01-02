# Terrestrial Planets
*Planets which are mainly composed of rock and metal and have at least semi-solid surfaces may serve as a mid- to lategame resource source. They are rarer than asteroids and require a heavy resource investment to exploit them. Similarly to gas giants, they can serve as a near infinite source of materials in the late game.*

So far, all they do is fly in circles around their star. Players can see which ores there are, and settle on them. Colonies start with a spaceport, and players decide about everything else in the [window](#planet-window) of the planet.

## Resources
✅ **Implemented:** Planets share some of their resources with asteroids: iron ore, crystal ore, copper ore and ice. But **lithium** and **oil** only exist on planets. Batteries and fusion cores need lithium, so nobody is able to open the [most expensive gates](../map.md#gates) without a colony. The same is going to be true for [T3 modules](../items_and_progression.md#tiers-of-station-modules). Everything up to T2 works without planets.

There are four kinds of planets, depending on how [warm](../artistic_vision.md#planets-and-stars) they are. Each of them has something that's always there, [buildings](#buildings) that don't work anywhere else, and needs another material for everything that gets built on it. All of these materials contain something from asteroids or gas giants, so no planet can make them on its own:

| Climate | Surface | Always there | Every building also needs |
|---|---|---|---|
| Molten | Lava | Endless heat, and richer ores than anywhere else (except for lithium) | Superalloys, because they stay strong when it's extremely hot |
| Hot | Desert | Lithium and oil, both left behind by oceans that have dried up | 🛠️ Coolant, but nobody is able to make that yet. Until then, they don't need anything |
| Temperate | Oceans | Endless water, and crops that grow on their own. This is the best place to start | Nothing |
| Cold | Ice | Endless ice | Composites, as insulation |

On top of that, every planet has one or two kinds of ore, and [mines](#buildings) only work for those. Otherwise, a single one could replace most of the asteroids, and two planets with the same climate would be identical. Which ones they are is random: iron, crystal or copper ore. Lithium counts as one of them. Hot planets always have it, and molten ones sometimes do. But over there, mines only dig it up half as fast as on hot planets.

This is just a first version, playtesting is going to show how it works out. There are no biomes, every planet has the same surface everywhere.

## Colonies
✅ **Implemented**, except for [starting on a planet](#starting-on-a-planet) ([#21](https://github.com/Jacudibu/rusty_space/issues/21))

Players can settle on planets. That works just like building a station, but its modules are called buildings here. Resources on planets never run out.

The first building of every colony is a spaceport. The one on the planet where players [start](#starting-on-a-planet) is going to exist right from the beginning. All others need the same materials as [T2 modules](../items_and_progression.md#tiers-of-station-modules), including the first one on another planet.

Colonies never have everything they need. Ships have to bring the rest, and what that is depends on the planet.

[Workers](../workforce_and_crew/overview.md) follow the same rules as on stations. They are the running costs of a colony.

### Founding a Colony
✅ **Implemented**

That works like building a station: Players select a planet that's still free, and place a spaceport there. That's only possible in [their own sectors](../sector_claiming.md). After that, a dashed circle around it slowly fills up: half of it with the materials that arrive, and the other half while the spaceport is being built. Traders bring the materials, and a construction ship builds the spaceport.

Placing a spaceport reserves the planet, but only for as long as there's some progress. Otherwise, a single player could block all planets forever, without ever building anything. If nobody has built anything for five minutes, the construction site and everything in it disappear, and the planet is free again. Deliveries alone don't count, somebody has to do something with these materials.

The details of the planet show how much time is left. Ships that are still on their way keep their cargo.

The colony has the same name as its planet, and is always right on top of it. That's why players click on the planet if they want to know something about the colony, or if ships should fly there.

✅ **Implemented:** As soon as the spaceport is finished, planets have an icon on the map and a circle in the color of their owner, so they are easy to tell apart from all the others. Without an icon of their own, they show something the colony sells, or a flag if there's nothing but a spaceport. It's made in the same editor as [the ones of stations](../stations.md#station-icons), but sits right on top of the planet, without a hexagon around it.

### Constructing Buildings
Players queue up buildings, and the colony builds them on its own, one after another. It doesn't need any construction ships. Traders bring the materials, just like for stations. Ships have to land at the spaceport for that, only the first one is supplied from orbit. If there already are some in its storage, the colony uses those first.

- **Materials:** All buildings need at least the materials of [T1 modules](../items_and_progression.md#tiers-of-station-modules).
- **Rising costs:** There's no limit for the number of buildings, but every one of them makes the next one 10 % more expensive, compared to its original costs. That's the case for all of its materials, and the spaceport counts as well. So it's up to the players how many they want to afford. Every planet counts its own buildings, so it's always worth it to settle on another one.
- **Build power:** Every building needs a certain amount of it, which decides how long it takes. All planets have the same build power for now, as much as a single construction tool. ✅ **Implemented:** [Upgrades](../sector_claiming.md#upgrades) for generators increase it.
- **No tiers:** Unlike station modules, there's only one version of every building. All it takes to unlock them is getting the materials.

Buildings are a [data type of their own](#data-files). Each of them defines which kinds of planets it can be built on.

Every colony has to keep at least one spaceport. Everything else can be torn down, but nobody gets the materials back. All buildings after that are cheaper again.

### Planet Window
✅ **Implemented**

It works like the [one for stations](../stations.md#station-window), with a few differences:

- There's a single − and + for each building, because there are no tiers. Every row shows how many energy cells it needs or makes per minute, and what it produces.
- The list of new buildings has three categories: resource extraction, production and defense. It always shows all of them at the same position. Those that don't work on this planet are disabled, and tell why. The same goes for those which are already there, because the + in the table above is meant for that.
- At the top, there's the sunlight, a single number for the surplus energy of the colony or how much of it is missing, and an icon for each of its ores. The tooltips show supply and demand, and the names of the ores.
- Renaming a colony also renames its planet.
- Tooltips on every + and in that list show what the next building costs, and how long it takes.
- The name of a planet is always visible below it, unless the camera is really far away.

### Buildings
Planets do their own thing. They don't have the same modules as stations, but buildings that make use of whatever is special about them:

| Where | Building | What it does |
|---|---|---|
| Everywhere | **Spaceport** | Ships land here instead of at a docking bay. It also has some storage |
| | **Solar power plant** | Makes [energy cells](#power) out of [sunlight](../items_and_progression.md#sunlight). That's great close to a star, but not on cold planets |
| | **Oil power plant** | Burns oil, and makes a lot more energy cells than a solar power plant. Planets without oil have to buy it |
| | **Storage** | Same as on stations |
| | **Beam, Kinetic and Missile Defense** | [Turrets](../warfare.md#defenses) that fire at enemy ships |
| | **Mine** | Digs up one of the ores of the planet forever, without any ships. That's faster on molten planets, except for lithium |
| Molten | **Forge** | Refined metals, silica or copper wire. It gets more out of the same ore than any station, and hardly needs any energy cells, because the lava does the melting |
| | **Geothermal plant** | Makes energy cells out of lava, a lot more than a solar power plant |
| Hot | **Oil well** | Endless oil |
| | **Oil refinery** | Turns oil into polymers, without any methane or hydrogen |
| Temperate | **Pump** | Endless water |
| | **Farm** | Crops, without any water |
| | **Meal factory** | Turns crops and water into meals |
| | **Electrolyzer** | Turns water into hydrogen, for everyone who doesn't have a gas giant. That needs a lot of energy cells |
| | **Bioplastics plant** | Turns crops into polymers |
| Cold | **Ice mine** | Endless ice |
| | **Cold fab** | Wafers or circuits. It gets more out of the same ingredients than a station, because cooling is free |

Planets without a forge send their ore into space, where stations or a forge on another planet turn it into something useful. There are no shipyards on planets, and nothing that needs [T2 modules](../items_and_progression.md#made-in-t2-modules) can be made there, because that only works in weightlessness. So planets and stations always need each other.

### Power
Buildings run on energy cells, just like better station modules. Colonies make them in power plants, buy them if they need more than that, and sell whatever is left over. So it's up to the players whether a colony takes care of its own energy, or depends on deliveries.

- If there aren't enough energy cells, buildings have to wait for them. Power plants don't need any, so everything starts again as soon as there's one of them.
- Cold planets hardly get any sunlight. They depend on oil, or on energy cells from somewhere else.
- Oil can only be burned on planets, not on stations. So all energy still comes from solar systems.
- Launching a ship doesn't cost anything. We tried that, but a queue of ships that's waiting for energy cells was just confusing.

Colonies need some energy cells for the [generator](../sector_claiming.md#generators) of their solar system, because nobody can build solar panels in space before it's running.

### Owners
Only one faction can settle on a planet at the same time, so good ones are worth racing for. In a [war](../warfare.md#buildings), enemies can bombard a colony until nothing is left of it. After that, the planet is free again.

💡 **Ideas**
- Planets could be the only place where nobody needs a powered [generator](../sector_claiming.md#generators) to build something.
- Colonies stay with their owner, even if somebody else claims the sector around them. That way, there's always a home to start over from.

### Starting on a Planet
✅ **Implemented** ([#150](https://github.com/Jacudibu/rusty_space/issues/150)): Players [start](../../README.md#start) on a planet. It's always a temperate one with oceans, iron and copper ore, and gets about as much sunlight as Earth. These buildings are already there:

- A spaceport
- Three solar power plants
- A copper mine
- Everything it takes to make food: a pump, a farm and a meal factory
- An electrolyzer for hydrogen. Wafers need it, and there's no ship for harvesting gas at the start

There are also enough energy cells to wake up the [generator](../sector_claiming.md#generators) of the solar system. The buildings don't do anything before that, so it's the first thing players have to do in order to expand.

All other buildings need T1 materials, and the first of those come from T0 stations in space. So players also start with three ships: one for mining, one for trading and one for building.

💡 **Idea:** With copper on the first planet, there's no need for copper asteroids nearby anymore. They can be hidden behind the first gates instead.

## Data Files
There are two folders for planets in [`assets/data`](../../../assets/data/README.md). All numbers in here are placeholders.

### Buildings
✅ **Implemented:** All of them are in `planet_buildings`, because they share the same rules. `kind` defines what a building does. Without `climates`, it works on every planet. `category` only decides where it's listed inside the window, that's either `ResourceExtraction`, `Defense` or `Production`, which is the default.

```ron
// oil_refinery.ron
(
    name: "Oil Refinery",
    kind: Production(recipe: "polymers_recipe_oil_refinery"),
    utilities: "tool_item",
    climates: ["hot_climate"],
    construction: (
        required_build_power: 900,
        required_materials: [
            (item: "steel_beam_item", amount: 40),
            (item: "panel_item", amount: 20),
            (item: "machine_part_item", amount: 20),
        ],
    ),
)
```

| Kind | What's special about it |
|---|---|
| `Production(recipe: "…")` | Everything that turns goods into others, but also oil wells, pumps and the oil power plant. There's one building for every product, so there are three forges and two cold fabs |
| `Mine(ore: "…", recipe: "…")` | Only works on planets with that ore |
| `SolarPower(recipe: "…")` | Faster or slower, depending on the [sunlight](../items_and_progression.md#sunlight) |
| `Defense(turrets: (weapon: "…", small: …, medium: …, large: …))` | The weapon is the one of a [ship](../ship_configuration.md#data-files), and every size has to exist over there |
| `Storage(capacity: …)` | |
| `Spaceport(ship_capacity: …, simultaneous_interactions: …, capacity: …)` | |

Recipes are in the same folder as those of stations. The energy cells a building needs are a part of its recipe. `utilities` are for the workers, so everything with a recipe needs them.

### Climates
✅ **Implemented:** `planet_climates` has one file for each of the four climates. It contains everything that's true for the whole planet, so that buildings don't have to repeat it.

```ron
// molten_climate.ron
(
    additional_materials: [(item: "superalloy_item", amount: 10)],
    guaranteed_ores: [],
    possible_ores: ["iron_ore_item", "crystal_ore_item", "copper_ore_item", "lithium_item"],
    mining_speed: 200,
    mining_speed_overrides: [(ore: "lithium_item", speed: 50)],
)
```

`additional_materials` are for every building except for spaceports, because those are the same everywhere. Speeds are percentages.

## Open Questions
- How do [generators](../sector_claiming.md#generators) affect planets? There's no need to decide that yet.
