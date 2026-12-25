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

💡 **Idea:** There should also be a toggleable "Me/Friends/Enemies" color setting to further simplify that color coding. Colors in general should always be customizable, even those of non-player factions.

### Custom Ship Icons
💡 **Idea**

Players can combine a variety of smaller icons to create their own ship icons for different roles.

### Planets
💡 **Idea** ([#38](https://github.com/Jacudibu/rusty_space/issues/38))

In order to differentiate between all that player-made stuff and nature, Planets and Suns could be displayed as actual 3D Spheres - that'd allow us to visualize their orbital inclination as well as their axial rotation, whilst also enabling us to use bevy's fancy lighting effects for them.

Gas giants could be multiple spheres with transparent textures, rotating individually for an extra fancy effect.
