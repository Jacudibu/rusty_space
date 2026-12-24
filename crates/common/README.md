# common
Top-level crate for cross-cutting concerns without any particular owner. It shouldn't have any dependencies to other internal crates.

## Finding things inside a sector
Everything inside a sector has an `InSector<T>` component, whereby `T` is the component which tells what kind of thing it is: `InSector<Ship>`, `InSector<Station>`, `InSector<Gate>`...
Bevy keeps the other side in sync, so `SectorContents<Ship>` on a sector always contains all the ships inside of it.

- To move something into another sector, insert a new `InSector`. To make it leave, remove `InSector` or despawn the entity. There's nothing else to take care of.
- Use `AnyInSector` in queries if it doesn't matter what kind of thing it is.
- `SectorContents` has a different order on every machine, so sort by persistent ids whenever that [makes a difference](../../docs/technical/networking.md#determinism).
