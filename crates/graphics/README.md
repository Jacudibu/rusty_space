# graphics
Everything about how the universe looks. The simulation doesn't know about any of this, so it's able to run without a window, images or a graphics card, for example during tests or on a dedicated server.

- `sprite_handles`: Loads all images, and generates the highlighted versions for everything that can be selected. The definitions in `game_data` only contain the paths of their images.
- `sprites`: Attaches sprites to whatever has been spawned by the simulation, and hides docked ships.
- `faction_colors`, `selection`, `asteroid_fading`: Change these sprites depending on what's going on.
- `interpolation`: Moves sprites smoothly from one tick to the next.

There's only one direction: This crate reads the state of the simulation, but it never changes it.

## Adding something new
Spawn the entity without any graphics, then add a system in here which looks for `Added<YourComponent>` and attaches the sprite.
Systems which change existing sprites should also look for `Added<Sprite>`. The sprite might be attached one frame after your component, and they'd miss it otherwise.
