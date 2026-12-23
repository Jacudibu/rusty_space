# universe_loader
Provides a plugin to convert save data into entities and components.

This happens step by step, with sectors, gates, stations and ships being spawned one after another.
Once all of them exist, `references` restores everything that connects them to each other, such as tasks, docked ships and planned trades.

Use `load_universe` to replace the current universe with another one.
