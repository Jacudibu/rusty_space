# Workforce
✅ **Implemented**

While production plants can work fully automated, even in the distant future it's still better to have someone there to oversee things. Machines never learned to do paperwork properly, after all.

Every production and shipyard module has its own workforce. Nobody has to build any habitation modules for them, because our focus is on production, and not on what workers want. Storage and docking modules don't need anybody.

## Happiness
Everyone on a station shares the same happiness, anything from 0 to 100 %. The happier they are, the faster they get things done:

- At 0 %, everything takes as long as it would without any workers. That's what every station starts with, and nobody has to do anything about it.
- At 100 %, everything is twice as fast. That goes for production as well as for ships.

Food, utilities and entertainment are worth a third each. Happiness slowly moves towards the sum of everything the workers have right now: It takes a bit more than eight minutes to get from 0 to 100 %, and just as long to get back. So it's not the end of the world if a delivery is a bit late.

Whatever is already being built doesn't get any faster or slower. The new speed counts for whatever gets started next.

## Consumables
Every module uses up one of each per minute. The more modules there are, the more they consume, which makes them one of our [running costs](../running_costs.md#workforce).

- **Food:** Meals.
- **Utilities:** They depend on the kind of module, see below.
- **Entertainment:** Gadgets. They need electronics, so workers have to wait for them until a faction is a bit further along.

Workers need these all the time, even if there's nothing to do for their module. Otherwise, nobody would need anything anymore as soon as all storages are full.

What all of these are made of is part of the [goods](../items_and_progression.md#goods).

### Utilities
| Utilities | Who needs them |
|---|---|
| Tools | Heavy industry: Refined Metals, Silica, Copper Wire, Water, Graphite, Polymers, Steel Beams, Panels, Machine Parts, Graphene, Superalloys, Composites, Tools, and all shipyards |
| Lab Supplies | Electronics and farms: Wafers, Circuits, Control Units, Gadgets, Lab Supplies, Crops, Meals, Solar Panels |

If there's both on the same station, each kind only counts for the modules that need it. Three modules with tools and one without lab supplies are worth three quarters of that third, so 25 %.

### Who gets what
Stations buy everything their workers want on their own, enough for one hour. That doesn't take up a lot of space, the rest of the storage is there for actual production. New stations start without any of it. Whoever makes these goods keeps just as much for its own workers, and sells the rest.

Owners can turn off each of these goods for each of their stations. If they do so, the station doesn't buy it for its workers anymore, and they don't use up what's already there. Goods that are needed for production as well are still going to be bought for that.

### Numbers
All of these are just a first guess, and defined in `crates/common/src/constants.rs`. Balancing them comes later.

💡 **Idea:** What workers want could depend on the preferences of the individual [races](races.md).

# Crews
💡 **Idea**

Ship crews are optional, but give slight bonuses to ships when they are assigned, as well as slowly repairing those ships over time. They can also be used to board ships, in case that ever turns into a feature. Bigger ships can staff more crew at once.

Crew is taken directly from a shipyards' workforce, incentivizing the usage of consumables there to keep up with demand in case the shipyard is producing crewed ships non-stop.
