# player_input
Everything through which the player interacts with the game world using mouse and keyboard:

- `camera`: Controls the in-game camera. C moves it to whatever is selected, and Tab switches between the overview and the sector below the mouse. `MapOverview` knows whether it's so far away that `graphics` and `gui` show an overview instead of all the details.
- `entity_selection`: Handles selecting entities with the mouse cursor. Selected entities have a component attached to them, `graphics` uses that to highlight them. Whoever wants to change the selection uses `Selection`, just like the lists in `gui` do. There's either a selection or a `SelectedFleet`, never both. The ships of that fleet are marked with `InSelectedFleet`.
- `construction_site_placement`: Finds a place for the next station, and creates an empty one over there. `graphics` displays a preview of that. As soon as it's placed, `PlacedStation` tells `gui` to open a window, where players decide what it consists of.
- `pausing`: Pauses the game.
- `context_menu`: Opens and closes the menu for right clicks on the map and in the `selection_menu`, and remembers what was below the mouse. `gui` decides what's inside.
- `selection_menu`: Remembers everything that was below the mouse when the player has clicked on more than one thing at once, no matter with which button. A left click itself selects the station or planet if there is one, and whatever is in front otherwise, and the next one closes the menu without getting lost, so double clicks still work. `gui` lists what's inside: left clicks select something, and right clicks open the `context_menu` for it.
- `building_picker`: While this is active, the next click picks the building a ship should work for, without changing the selection. A click on nothing cancels it. `gui` starts it, changes the cursor, and uses whatever has been picked. `AssignableBuildings` knows which buildings are possible.
- `waypoints`: Every position our selected ships were told to fly to has a handle, which can be dragged around, or removed through the context menu. `graphics` displays them, together with the way the ships would take.
- `task_icons`: The left Alt key decides whether `graphics` shows what ships are up to.
- `caught_clicks`: Makes sure that a click is only meant for one of these.

Whoever reacts to clicks belongs into one of the `ClickSystems`. Whatever is in front of everything else comes first: windows, both menus, the building picker, waypoints, and finally everything else on the map. Check `CaughtClicks` before you react to a click, and catch it if nobody else should.

It takes a while until a command is executed if the game is paused, or if it has to get to the host and back first. That's why the handles remember which changes are still [on their way](../player_commands/README.md#until-it-happens).

None of this changes the simulation directly, that's only possible through the commands inside `player_commands`.

