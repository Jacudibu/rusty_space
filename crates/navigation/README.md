# navigation
Given a start position and certain restrictions (as well as preferences), what's the most optimal path to take?
This subcrate tries to solve this question.

- `GateNetwork` knows which sectors are connected with each other, without closed gates. Everything below uses it.
- `find_path` returns the gates which need to be traversed in order to get somewhere.
- `surrounding_sector_search` finds the closest sectors with something specific in them.
- `Distances` estimates how far things are away from each other. That's a lot faster than searching for an actual path, so use this to compare targets.
