# simulation
This is where the entire universe gets simulated. Every module exports its own plugin, which then gets bundled up together and re-exported again.

It has no idea how any of this looks, that's up to the `graphics` crate.

(Technically, all of those could be their own creates. Maybe something for the future?)

### asteroids
Updates Asteroids: Movement and (re-/de-)spawning them.

### physics
Moves ships and everything in orbit. Ships have to stop at the border of their [sector](../../docs/design/map.md).

### production
Provides systems which handle material and ship production systems.

Shipyards work through their orders from first to last. If there aren't enough materials for the next ship, everything it needs is kept until the rest arrives. Orders behind it don't have to wait for that, but they may only use what's left. Otherwise, cheap ships would always overtake expensive ones.

If somebody changes the template of a ship, everything that isn't under construction yet will be built with the [new design](../common/README.md#what-ships-look-like).
