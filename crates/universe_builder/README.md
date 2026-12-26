# universe_builder
This crate provides easy tools to build a universe manually - the output is valid save data, which can then be thrown into universe spawner.

This is mostly going to be used for testing purposes - in the finished game, maps should be randomly generated.

Sectors are neutral by default. `with_owner` fills the generator, which lasts for ten minutes, and nothing gets produced or built in there after that. Use `with_energy_cells` if a test takes longer.
