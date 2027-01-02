# Art? What is art? 
✅ **Implemented**

Anything player-made will be displayed as abstract vector graphics with a size of 16x16 or 32x32 units. White with black borders. Beautiful programmer art. Quick to produce, cheap to render (At least during the development process, once we have the time/resources to invest more than 2 minutes per sprite more details are totally gonna be a thing).

All of them are .svg files, which are turned into sprites when the game starts. That way they are sharp at every zoom level, and still just as cheap to render as any other sprite. [assets/sprites](../../assets/sprites) explains how to draw them.

A selected object will have rectangular edges drawn around it. This should just be a simple sprite swap - these swapped sprites can also be generated from the existing sprites, rather than be stored/created manually.

### The User Interface of a Colony
🛠️ **Planned**

The game itself plays the role of the user interface of a real space colony. That's why everything looks so abstract: [Bubbles](map.md#lore) are 3D, but the interface simplifies them into 2D, which is a lot easier to parse for its users.

💡 **Idea:** The name of the game could be the abbreviation of some words, followed by OS. It needs to be unique and searchable, and ideally also pronounceable.

### Colors
Anything player-made will be tinted in the respective faction color.

Every ore has its own color as well. That's what its asteroids and its icon look like everywhere: on the map, in all windows, and in the [preview](map.md#map-settings) of a new one. The stars in there have the color of the real ones too.

💡 **Idea:** There should also be a toggleable "Me/Friends/Enemies" color setting to further simplify that color coding. Colors in general should always be customizable, even those of non-player factions.

### Custom Station Icons
✅ **Implemented**

Players combine a large icon with several smaller ones, see [stations](stations.md#station-icons).

### Custom Ship Icons
🛠️ **Planned**

Players can combine a variety of smaller icons to create their own icon for every [template](ship_configuration.md#templates). That way, they can tell apart ships with the same hull but different roles.

### Task Icons
✅ **Implemented** ([#182](https://github.com/Jacudibu/rusty_space/issues/182))

The left Alt key shows or hides icons in the top right corner of every ship. They are hidden if the camera is too far away.

The first icon is what the ship is going to do. Flying to a station and docking there is only a part of that, so a ship on its way to sell something already shows that it's selling. The second one is below it, and only there if there's more to say:

| Ship | First icon | Second icon |
|---|---|---|
| Trades, transfers or drops something | Buy, sell, or a cargo crate | The item |
| Mines or harvests | The asteroid or a planet | The ore or gas |
| [Retreats](warfare.md) | Running figure | Why: a wrench for repairs, crossed out rounds if it needs ammunition, a peace sign if it's a civilian |

If a ship has a job but can't find anything to do, such as a miner without a buyer, the first icon is whatever it would like to do, in red. The same goes for warships that are waiting for repairs or ammunition nobody has. Ships without a job aren't stuck, they are just waiting for orders.

### Overview
✅ **Implemented** ([#5](https://github.com/Jacudibu/rusty_space/issues/5))

Zooming out turns the map into an overview. It's there to see what's going on everywhere at a glance, and to zoom back in somewhere else. Details and overview simply fade into each other. Tab is a shortcut for that: it zooms out to the summaries of all sectors, and back in on the sector below the mouse. The further away the camera is, the less there is to see:

1. Sectors turn into a hexagon in the color of their owner, with a summary in front: their name, the star and its planets, ores, how many stations there are, how much energy is left in the generator, and fleets. Planets with a colony have a ring in the color of whoever owns it. Fleets are wherever most of their ships are.
2. Once there isn't enough space for that anymore, only the names of entire clusters are left.

Less than 25 % energy is red. From even further away, clusters have a warning sign if that's the case for one of our own sectors.

Every ship is a dot in the color of its faction. They are transparent, so that busy routes light up. Selected ships are larger and in front of all the others.

Hexagons shake while there's a fight in their sector, and so do their borders on every other zoom level. The more damage is dealt, the stronger they do. Text always stands still. Shots are still visible in front of the summaries, but not once there are only clusters left.

Nothing can be selected with a click in there, because nobody could see what it would be.

💡 **Idea:** A double click on a sector could zoom right into it.

### Planets and stars
✅ **Implemented** ([#38](https://github.com/Jacudibu/rusty_space/issues/38))

In order to differentiate between all that player-made stuff and nature, planets and stars are colorful pixel art. Shaders draw them as spheres that spin around their axis, inspired by [PixelPlanets](https://github.com/Deep-Fold/PixelPlanets). The side of a planet that faces the star is lit, so it changes while they are moving along their orbit.

All planets are as large as stations, because sectors with several orbits look cramped otherwise. What they look like depends on their properties:

| Property | What it changes |
|---|---|
| Kind | Solid planets have land, oceans, clouds and craters. Gas giants have bands, a storm, and sometimes rings |
| Distance to the star, mass of the star | How warm it is. From hot to cold, solid planets are covered in lava, deserts, oceans and ice. Gas giants are glowing, white, or brown and blue |
| Mass | Planets with less than a tenth of the mass of earth can't hold on to an atmosphere, so there are only craters |
| Id | Everything else: the shape of continents, which colors exactly, how much it's tilted, how fast it spins. Two planets never look the same |
| No star in the sector | Cold and dark |

Stars are spheres of boiling plasma, surrounded by flames. They are 1.5 times as large as stations:

| Property | What it changes |
|---|---|
| Mass | The color, because heavy stars are hotter. From light to heavy they are red, orange, yellow, white and blue, with the same limits as in [reality](https://en.wikipedia.org/wiki/Stellar_classification#Harvard_spectral_classification). Light stars have dark spots and larger bubbles. The flames of the lightest and heaviest ones reach the furthest |
| Id | Everything else, just like for planets |

Apart from the size of stars, none of this has an effect on the simulation, and it isn't saved either. Once planets have more properties (water, for example), they should replace whatever is up to chance right now.
