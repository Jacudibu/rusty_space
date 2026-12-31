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
