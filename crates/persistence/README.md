# persistence
This crate handles reading and writing save files.

`data` contains a complete copy of everything that needs to be persisted, using persistent ids instead of entities.
State that can be derived from the rest, such as planned trades and prices, isn't part of it.

`save_file` turns that into a file, and vice versa. Every file starts with the version of its format.

There are no migrations yet: `SAVE_FILE_VERSION` needs to be increased for every change within `data`, and files with any other version are rejected.

Use `save_games` to create this data from a running universe, and to turn it back into one.
