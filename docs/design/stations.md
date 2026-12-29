# Stations
Stations are hexagons with a flat side at the bottom. They consist of [modules](items_and_progression.md#tiers-of-station-modules), and it's up to their owner which ones.

## Station Window
🛠️ **Planned** ([#124](https://github.com/Jacudibu/rusty_space/issues/124))

There's a single window to put together new stations and to change existing ones.

- **Modules:** A table with one row for everything a station could make, plus storage, docking bays and shipyards. Every tier has its own column with a − and a +. Each row also tells how much it makes per minute, now and once everything is built.
- **Balance:** Everything the station is going to sell and buy per minute, without the bonus from [happy workers](workforce_and_crew/overview.md). If the station could make something on its own instead of buying it, there's a button for that.
- **Build order:** One entry for each row of the table that's going to change. Players choose what gets built first.
- **Materials** for all of that, and how many energy cells the [generator](sector_claiming.md#generators) is going to need.

Nothing happens until players press Apply, and then all changes are requested at once.

A − and a + in the same row belong together: The old modules keep on working until all the new ones in that row are done, and are torn down after that. That's how stations get better modules without a break in between. If there's only a −, the module is [torn down](items_and_progression.md#tearing-down-modules) right away. Modules that have already used up some of their materials can't be cancelled anymore.

💡 **Idea:** Blueprints. Players decide what a station should sell, and get a list of all the modules it takes. Several stations may share the same blueprint, and all of them can be updated at once.

## Station Icons
🛠️ **Planned** ([#124](https://github.com/Jacudibu/rusty_space/issues/124))

By default, stations show whatever they are selling. Players can also create their own icon in the window of the station:

- **Main icon:** Any good, or one of a couple of other things, such as a ship. It can be moved, but always has the same size.
- **Sub-icons:** Up to six smaller ones on top of it. They can be any good, or a simple sign such as an arrow, a star or a number. Players move them with the mouse, and change their size by dragging one of the corners. Whoever drags one of them far out of the station gets rid of it.

Icons always stay inside the outline of the station. Just like the modules, a new icon has to wait for Apply.

💡 **Idea:** The same for [ships](artistic_vision.md#custom-ship-icons).
