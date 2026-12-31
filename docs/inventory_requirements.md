Attempts to figure out the perfect inventory system

# Glossary
- `Allowed Items` refers to which items may fit into the respective inventory


# Areas
## Ships
✅ **Implemented**

All Items allowed at any time, though behaviours focus on one at a time.
Storage Space limited by ship configuration, never changes once built. (unless reconfigured)

💡 **Idea:** Dynamic Buy, Sell what isn't needed. (capital ships only). Prices should default to Demand-Based + X to expedite resupply.

🛠️ **Planned:** [Ore bays and gas tanks](design/ship_configuration.md#cargo-bays) only take ore or gas, but a lot more of it.

## Stations
✅ **Implemented**

Allowed Items dictated by production
Storage Space limited by constructed modules, changes dynamically. Maybe with player intervention? (💡 **Idea**)
Dynamic Buy + Sell based on inventory capacities, Prices depend on inventory.
~~Special Storage Types for certain, hard to transport goods (Ore, Gas)~~ KISS

## Construction Sites
✅ **Implemented**, but goods that aren't needed anymore go to the station, nobody sells them.

Allowed Items dictated by materials
Storage space basically infinite (up to however many goods are required)
Static Buy + Sell: Only buy goods we need in exact quantities, sell everything we don't. Prices default to Max/Min, and the last goods are worth even more. Otherwise, traders would always find something better to do than to deliver them.