# Sprites
All of our graphics are .svg files. They are turned into ordinary images when the game loads, so any vector graphics program can be used to edit them. Only the planets and stars on the map are different, [shaders](../../crates/graphics/src/celestials) draw them.

- One unit inside a file equals one unit inside a sector, so its `width` and `height` define how large it is going to be. Ships and icons use 16x16, stations and everything else 32x32.
- Black outlines have a width of one unit. Leave half a unit of space towards the edge of the image, otherwise the outline is cut off.
- Draw everything that's going to be tinted (e.g. in the color of a faction) in white.
- The highlighted corners around selected things are generated, there's no need to draw them.
- Text and embedded images aren't supported. Convert text to paths instead.
