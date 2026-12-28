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
- [Random maps](../../docs/design/map.md#random-maps) contain all kinds of asteroids, and all items with `is_gas: true` in gas giants. New ones show up on their own. An ore without any asteroid, or a gas without `is_gas`, doesn't exist on the map.
- Production modules with `requires_star: true` can only be built in sectors with a star.
- Stations are neither able to store anything nor can they be docked at without storage and docking modules.
  Building those should only require raw materials, as nobody would be able to produce anything else otherwise.
