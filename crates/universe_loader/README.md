# universe_loader
Provides a plugin to convert save data into entities and components.

This happens step by step, with sectors, gates, stations and ships being spawned one after another.
Every frame only spawns as much as its `LoadingBudget` allows, so that the loading screen keeps moving. The result must never depend on it.
`cargo run -- --slow-loading` sets a `MinStepDuration`, to have a closer look at the loading screen.
Once all of them exist, `references` restores everything that connects them to each other, such as tasks, docked ships and planned trades.

Use `load_universe` to replace the current universe with another one.
