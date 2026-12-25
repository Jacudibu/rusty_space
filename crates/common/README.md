# common
Top-level crate for cross-cutting concerns without any particular owner. It shouldn't have any dependencies to other internal crates.

## Commands and events
Systems talk to each other through [messages](https://docs.rs/bevy/latest/bevy/ecs/message/index.html), and their name tells what to expect. That's the case in all crates:
- `...Command`: Somebody wants something to happen, such as `DestroyShipCommand` or `InsertTaskIntoQueueCommand`. Whoever is responsible for it executes it, or ignores it if that isn't possible.
- `...Event`: Something has already happened, such as `StationModulesChangedEvent` or `TaskCompletedEvent`. Anyone who's interested may react to it, and whoever sends it doesn't need to care about that.

The name only depends on the meaning, and not on the mechanism that Bevy uses for it: these are the right names for messages as well as for observers.

## Finding things inside a sector
Everything inside a sector has an `InSector<T>` component, whereby `T` is the component which tells what kind of thing it is: `InSector<Ship>`, `InSector<Station>`, `InSector<Gate>`...
Bevy keeps the other side in sync, so `SectorContents<Ship>` on a sector always contains all the ships inside of it.

- To move something into another sector, insert a new `InSector`. To make it leave, remove `InSector` or despawn the entity. There's nothing else to take care of.
- Use `AnyInSector` in queries if it doesn't matter what kind of thing it is.
- `SectorContents` has a different order on every machine, so sort by persistent ids whenever that [makes a difference](../../docs/technical/networking.md#determinism).
