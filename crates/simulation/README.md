# simulation
This is where the entire universe gets simulated. Every module exports its own plugin, which then gets bundled up together and re-exported again.

It has no idea how any of this looks, that's up to the `graphics` crate.

(Technically, all of those could be their own creates. Maybe something for the future?)

### asteroids
Updates Asteroids: Movement and (re-/de-)spawning them. Those in a [belt](../../docs/design/raw_resources/asteroids.md#asteroid-belts) never respawn, and once all of them are gone, so is the `AsteroidBelt` of their sector.

### cargo_crates
Puts everything that has been dropped into a [cargo crate](../../docs/design/map.md#cargo-crates), or adds it to one that's already nearby. Removes them once they are empty.

### build_orders
Changes the [modules](../../docs/design/stations.md#station-window) of a station whenever somebody asks for it. `ModulePlan` (common) knows what's going to be built, what's torn down right away, and what has to stay until its replacement is done. `construction_sites` takes care of the building part, and then hands over everything that isn't needed anymore to `tear_down`.

### combat
Lets all [guns](../../docs/design/warfare.md#combat) fire that are ready and have an enemy within reach. Everyone chooses their targets at the same time with an `EnemySearch` (common), because that's what takes long with thousands of ships. After that, the shots are fired one after another, sorted by the id of the ship. Stations come last.

This doesn't depend on tasks. `Attack` (ship_ai) only decides where a ship goes, and which target its forward guns prefer. Stations are only fired at if they are the target of an `Attack`. They fire back with the turrets of their defense modules, but only for as long as they have power. `StationExtensions::guns` (common) knows which ones there are, and `update_guns` keeps the component up to date. How much damage a shot does and how attractive a target is are part of `combat` in the common crate. For everything that's only there for the looks, there's the `ShotWasFiredEvent`. Ships that have a reason to leave the fight get a `ShipIsInTroubleEvent`, and `retreats` (ship_ai) takes care of the rest.

### gates
Opens [gates](../../docs/design/map.md#gates) as soon as somebody wants that, and removes everything that isn't needed anymore. Goods on the other side are dropped. Ships which are still on their way or waiting in line notice that on their own.

### evil_gates
Lets ships out of [Evil Gates](../../docs/design/warfare.md#evil-gates). Which one it is and where it waits only depends on the seed of the universe and the id of the ship. Whom they attack is up to `invasions` (ship_ai).

### map_growth
Creates the entire cluster of sectors behind a gate as soon as it opens, together with all gates in there. `map_generation` decides what it looks like.

### generators
Uses up energy cells, and decides who owns which [sector](../../docs/design/sector_claiming.md#generators). As soon as a generator runs dry, its sector becomes neutral. The first delivery after that claims the sector, together with all of its stations.

### physics
Moves ships and everything in orbit. Ships move along with whatever they are building, harvesting, mining or waiting for. Ships have to stop at the border of their [sector](../../docs/design/map.md). [Wrecks](../../docs/design/map.md#wrecks) follow the ship they are attached to, even through gates, or move towards the station whose module is pulling them in.

### production
Provides systems which handle material and ship production systems. Nothing new gets started in stations without power, but whatever is already running gets finished.

`recycling` takes the wrecks apart that `wrecks` has assigned to a module, once they've arrived. The items stay inside the wreck until there's space for them, so stations don't need to remember anything about it.

If a station has modules of several [tiers](../../docs/design/items_and_progression.md#tiers-of-station-modules), the most advanced ones are the first to get ingredients, and the fastest shipyard module gets to build the next ship.

Shipyards work through their orders from first to last. If there aren't enough materials for the next ship, everything it needs is kept until the rest arrives. Orders behind it don't have to wait for that, but they may only use what's left. Otherwise, cheap ships would always overtake expensive ones.
Modules that are still idle after that replace the missing ships of fleets once per second (`ships_for_fleets`), without touching the materials for the orders in the queue.

If somebody changes the template of a ship, everything that isn't under construction yet will be built with the [new design](../common/README.md#what-ships-look-like).

### station_destruction
Removes [stations](../../docs/design/warfare.md#buildings) without any hull points, together with everything that belongs to them, and releases docked ships. Everyone else who has something to do there notices on their own that it's gone. Colonies lose one [building](../../docs/design/warfare.md#buildings) after another before that happens. Also takes care of the hull points of stations whose modules have changed.

### station_repairs
Lets damaged stations ask for [repairs](../../docs/design/warfare.md#repairs) as soon as the fight is over. These are the first job of their construction site, and `construction_sites` takes care of the rest.

### stations
Changes the name and the icon of stations, and removes those that never got any modules.

### tear_down
Removes [modules](../../docs/design/items_and_progression.md#tearing-down-modules) of stations, and cancels whatever they were working on. `ModuleCounts` (common) decides which ones have to stay, and everyone who wants to know that in advance should ask it as well.

### workforce
Uses up what the [workers](../../docs/design/workforce_and_crew/overview.md) of a station want once per second, and changes their happiness. `production` asks them how long something is going to take.

### wrecks
Turns destroyed ships into [wrecks](../../docs/design/map.md#wrecks) if `ship_destruction` (ship_ai) tells it to. Every idle recycling module gets the closest wreck within its range (`PulledBy`). They never disappear on their own.
