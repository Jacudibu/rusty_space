# Game Data
Everything in here is loaded when the game starts, so there's no need to recompile anything after changing these files.

- Every entry is identified by its `id` (or its `name` for things which don't have a separate id yet), which has to be unique within its file.
- That's also how entries reference each other, e.g. the ingredients of a recipe are the names of items inside `items.ron`.
- The game refuses to start if something doesn't add up, and tells you which entry needs fixing.
- Durations are in milliseconds.
