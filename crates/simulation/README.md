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