# common
Top-level crate for cross-cutting concerns without any particular owner. It shouldn't have any dependencies to other internal crates.

## Commands and events
Systems talk to each other through [messages](https://docs.rs/bevy/latest/bevy/ecs/message/index.html), and their name tells what to expect. That's the case in all crates:
- `...Command`: Somebody wants something to happen, such as `DestroyShipCommand` or `InsertTaskIntoQueueCommand`. Whoever is responsible for it executes it, or ignores it if that isn't possible.
- `...Event`: Something has already happened, such as `StationModulesChangedEvent` or `TaskCompletedEvent`. Anyone who's interested may react to it, and whoever sends it doesn't need to care about that.

The name only depends on the meaning, and not on the mechanism that Bevy uses for it: these are the right names for messages as well as for observers.

## Where things are
Everything has a `SectorPosition`, which consists of a sector and the local position inside of it. `[0, 0]` is the center of the sector.
That's the only kind of position the simulation knows. Numbers stay small that way no matter how big the universe is, and they aren't rounded when they are saved.

- Two positions within the same sector can be compared directly. For everything else, there's `SectorPosition::relative_to`.
- The direction in which a ship is facing is a separate component, `Rotation`.
- Global positions are only needed to draw things, the [graphics crate](../graphics) takes care of that.
- The coordinate of a sector is only its name. Two neighbors might have coordinates that are further away from each other, or the other way around. Where it really is on the map is part of its `MapPosition`, and `MapLayout::to_global_position` turns that into a global one.

## What ships look like
- `ShipDesign` is everything players decide about: name, hull, equipment and default role.
- `ShipTemplate` is what can be ordered at a shipyard. It belongs to a single faction, and contains all versions of its design.
- `ShipConfiguration` is one of these versions, together with everything that can be calculated from it, such as the required materials.

Orders refer to a template (`ShipTemplateId`) and always use its latest version. Ships refer to the version they were built with (`ShipConfigId`), so a version must never change once it's there. All of them are part of the `ShipConfigurationManifest`.

Every faction starts with its own transporter, miner, harvester and builder (`StartingTemplates`). Whoever creates a faction also has to add these. The ids that start with `MOCK_` are only there for tests, where it usually doesn't matter whom a template belongs to.

## Who is able to fight
- `Wars` knows which factions are enemies. By default, everybody is at peace.
- `Health` is the shield and hull of a ship, or just the hull of a station. The shield is calculated from the time since the last hit, so nothing has to change while it recharges.
- `Guns` are all guns of a ship, and when they are ready again. Ships without any of them don't have this component.
- `combat` knows how much damage a gun does to somebody, and how attractive that makes them as a target.
- `Retreat` is on every ship that flees or needs repairs, and knows where it has to return to.
- `EnemySearch` finds the best target without comparing everyone. Usually, that's what takes the most time in a large fight, so use it for everything that looks for enemies.
- `Fleets` are all fleets with their queue of orders and the ships they want. `Fleet` makes sure that only the last order goes on forever. Which ships belong to them is up to the `ShipRole` of each ship. `FleetRequests` compares both, and knows who gets the next ship.
- The rules are described in the [docs](../../docs/design/warfare.md#combat), and some of the numbers are part of the `constants`.

## Who owns a sector
Every sector has exactly one `Generator`, which is identified by the coordinate of the sector. Both of them always have the same `Owner`, or none at all while the generator is dormant.

- `SectorOwnership` knows who owns a sector, and whether a station has power. Without power, it can't produce or build anything.
- `EnergyDemand` knows how many energy cells a generator needs and stores, which depends on all the modules in its sector.
- The rules are described in the [docs](../../docs/design/sector_claiming.md#generators), and the numbers are part of the `constants`.

## Who works on a station
Every station has a `Workforce`, which knows how happy they are, what they have right now, and what their owner doesn't want to give them. If there aren't any production or shipyard modules, nobody works there, and it's empty.

- `WorkforceDemand` knows how many modules have workers, what these want, and how happy they are going to be with it.
- `Workforce::speed_up` turns the usual duration of something into how long it takes right now.
- `StockPlanner` takes care of buying supplies, together with everything else a station needs.
- The rules are described in the [docs](../../docs/design/workforce_and_crew/overview.md), and the numbers are part of the `constants`.

## Which gates are closed
Two gates always belong together, and `GateExit` leads from one to the other. If the sector on the other side doesn't exist yet, there's only one of them, with an `UnexploredGate` instead of a `GateExit`.

As long as they are closed, all of them have a `ClosedGate` component, which knows what's required and who supplies it. They also have an `Inventory` and `BuyOrders`, so ships deliver goods to them just like they would to a construction site. All of that is gone once they are open.

- `SectorOwnership::may_open` knows who is allowed to supply and open a gate.
- To react to it, wait for the `GateWasOpenedEvent`. There's only one for both sides. If it was an unexplored gate, the new sector gets created within the same tick.
- The rules are described in the [docs](../../docs/design/map.md#gates), and the default goods are part of the `constants`.

## Finding things inside a sector
Everything inside a sector has an `InSector<T>` component, whereby `T` is the component which tells what kind of thing it is: `InSector<Ship>`, `InSector<Station>`, `InSector<Gate>`...
Bevy keeps the other side in sync, so `SectorContents<Ship>` on a sector always contains all the ships inside of it.

- To move something into another sector, insert a new `InSector` and change its `SectorPosition`. To make it leave, remove `InSector` or despawn the entity.
- Ships inside a gate aren't inside any sector, so they don't have this component. Their `SectorPosition` is already relative to the sector they are about to enter.
- Use the `SectorPosition` if you just want to know in which sector something is.
- `SectorContents` has a different order on every machine, so sort by persistent ids whenever that [makes a difference](../../docs/technical/networking.md#determinism).
