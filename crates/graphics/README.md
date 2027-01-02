# graphics
Everything about how the universe looks. The simulation doesn't know about any of this, so it's able to run without a window, images or a graphics card, for example during tests or on a dedicated server.

- `svg`: Turns .svg files into textures while loading them, so nothing else has to care about vector graphics. There are 8 pixels for every unit, which is enough for the closest zoom on a high resolution monitor. The [sprites folder](../../assets/sprites) explains what the files should look like.
- `sprite_handles`: Loads all images, and generates the highlighted versions for everything that can be selected. The definitions in `game_data` only contain the paths of their images. If any image is missing or broken, the game refuses to start and lists all of them, together with the files that use them (`broken_images`). So images shouldn't be loaded anywhere else.
- `sprites`: Attaches sprites to whatever has been spawned by the simulation, and hides docked ships.
- `station_icons`: Draws the icons on top of stations. That's either what their owner has created, or whatever they are selling.
- `ship_icons`: Draws whatever players have placed on top of the hull in one of their templates. Every ship has its own layer (`z_layers::of_ship`), so ships that overlap also cover the icons of whoever is behind them.
- `task_icons`: Draws what ships are up to right next to them, if the player wants to see that. They are children of their ship, but always upright.
- `celestials`: Planets and stars, the only things that aren't sprites. `planets` and `stars` decide what they look like, based on what the simulation knows about them. `planet.wesl` and `star.wesl` are the shaders that draw them, `pixel_sphere.wesl` is what both have in common, and `materials` is how they receive the result. The shaders also take care of everything that moves: how far a planet has turned, on which side the light is, and the flames around stars. So nothing has to be updated while the game is running.
- `faction_colors`, `selection`, `asteroid_fading`: Change these sprites depending on what's going on.
- `overview`: Replaces everything else when the camera is far away. `MapOverview` (`player_input`) decides when that is, and `gui` adds the text. All details are on the normal render layer and the overview has its own one, so the camera just stops looking at the details, and nobody has to hide thousands of sprites. Gizmos are always in front of everything, so new ones with details need to be added to `groups_with_details`.
  - `sectors`: The hexagons that cover the details, and shake during fights.
  - `fights`: How strong every fight is, based on the damage of the most recent shots.
  - `ship_dots`: All ships in a single draw call, no matter how many there are. Their positions before and after the last tick are sent to the graphics card once per tick, and `ship_dots.wesl` takes care of everything in between.
- `construction_site_preview`: Shows where the next station would be placed, and what's in the way.
- `gizmos`: Everything that's made out of lines: borders of sectors in the color of their owner, connections between gates, the direction of gates nobody has been through yet, orbits, where selected ships are going, and the handles to change that. Shots and the health of damaged ships as well, `combat_gizmos` turns every `ShotWasFiredEvent` into something that's visible for a moment.
- `simulation_transform`: Remembers where everything was before and after the last tick, and moves sprites smoothly from one to the other. This is the only place that turns a `SectorPosition` into a global one in order to display it.

There's only one direction: This crate reads the state of the simulation, but it never changes it.

To see all kinds of planets and stars next to each other, run `cargo run -p graphics --example celestials`. That's the fastest way to check what a change to them looks like.

## Adding something new
Spawn the entity without any graphics, then add a system in here which looks for `Added<YourComponent>` and attaches the sprite.
The size of a texture has nothing to do with the size inside a sector, so sprites always need a `custom_size`. `SelectableSprite::create_sprite` takes care of that.

Shaders are only compiled when there's something on the screen that needs them, so mistakes would go unnoticed for a while. That's why there's a test for all of them in `celestials/materials.rs` which does the same thing without a graphics card.

Systems which change existing sprites should also look for `Added<Sprite>`. The sprite might be attached one frame after your component, and they'd miss it otherwise.
