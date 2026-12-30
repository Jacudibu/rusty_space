# Game Data
Everything in here is loaded when the game starts, so there's no need to recompile anything after changing these files.

- There's one folder for every kind of thing, and one file for every single thing in there.
- The name of a file (without `.ron`) is the id of whatever it defines. Renaming the file changes the id.
- That's also how entries reference each other: the ingredients of a recipe are the names of files inside [items](items).
- Everything that shows up in the game uses the `name` inside the file instead, so that one can be changed at any time.
- Some ids are also used in the code, e.g. by the test universe. Search for `create_id_constants!` before renaming a file.
- The game refuses to start if something doesn't add up, and tells you which file needs fixing.
- That's also the case if an image is missing or broken. There's going to be a list with all of them, and the files that use them.
- Durations are in milliseconds.
- Items can have a `color`, for example `"#ff8800"`. It's used for their icon, for the asteroids that contain them, and for the preview of the map. Without one, they stay white. Every ore needs its own, so that players are able to recognize it from far away. Other raw resources have one as well, but nothing that's produced by a station does.
- [Random maps](../../docs/design/map.md#random-maps) contain all kinds of asteroids, and all items with `is_gas: true` in gas giants. New ones show up on their own. The `frequency` of an asteroid is a percentage, so there are only half as many fields with 50. An ore without any asteroid, or a gas without `is_gas`, doesn't exist on the map.
- What can be mined on [planets](../../docs/design/raw_resources/terrestrial_planets.md#resources) depends on their climate. There's exactly one file for each of the four in [planet_climates](planet_climates), and the game knows them by their name. Every planet has all of the `guaranteed_ores`. If that's less than two, there's a chance for some of the `possible_ores`, so there's always at least one ore. `additional_materials` are for every building except for spaceports. The `mining_speed` of mines is a percentage, and `mining_speed_overrides` replace it for single ores.
- Everything in [planet_buildings](planet_buildings) can only be built on planets. The game needs `spaceport.ron`, because every [colony](../../docs/design/raw_resources/terrestrial_planets.md#colonies) starts with one of these. `kind` defines [what a building does](../../docs/design/raw_resources/terrestrial_planets.md#data-files). It works on every planet, unless there are any `climates`. Mines and everything else that gets raw resources out of a planet have the `category: ResourceExtraction`, so players find them next to each other. All others are listed under production.
- Production modules with `requires_star: true` can only be built in sectors with a star. How fast they are depends on the [sunlight](../../docs/design/items_and_progression.md#sunlight) over there, the `duration` of their recipes is the one for 100 %.
- Every station module has a [tier](../../docs/design/items_and_progression.md#tiers-of-station-modules). Its name shouldn't mention that, because the game adds it on its own. Modules of one tier should only be made of goods that modules of the previous one are able to produce, otherwise nobody could ever build them. T0 modules only need ore from asteroids.
- The `utilities` of a production module, a shipyard module or a building with a recipe are what its [workers](../../docs/design/workforce_and_crew/overview.md#utilities) want besides food and entertainment: `"tool_item"` for heavy industry, or `"lab_supplies_item"` for electronics and farms. Any other item would work as well.
- The `build_speed` of a shipyard is a percentage of the time that's defined by the hulls of ships. With 200, it only takes half as long.
- Stations are neither able to store anything nor can they be docked at without storage and docking modules.
