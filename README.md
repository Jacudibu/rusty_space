[![License: AGPL 3](https://img.shields.io/badge/License-AGPL%203-lightgrey.svg)](https://www.gnu.org/licenses/agpl-3.0.html)
[![Discord](https://img.shields.io/discord/1261690805417152652.svg?logo=discord&logoColor=white&logoWidth=20&labelColor=7289DA&label=Discord&color=17cf48)](https://discord.gg/dxHkY7z2YC)

An economy focused RTS / Space Sandbox written in Rust and Bevy, highly inspired by games such as AI War and the entirety of the X-Series.

Right now things are still very Work-in-Progressy. I'll be more open to contributions once I've figured out more about the general direction this will take, which includes filling [docs](docs) with a proper game design document. :>

[Here's a sorta prioritized todo/task list.](https://github.com/users/Jacudibu/projects/4/views/1)

## Running
`cargo run` opens the main menu. Choose New Game to decide what the map is going to be like, and which ships and stations are already there.
`cargo run -- --seed 42` skips the menu and always starts on the same map, and `cargo run -- --help` lists everything else that's possible.
`cargo run -- --test-universe` starts in a small test universe instead, where everything is already up and running. Its size can be configured.
`cargo run -- --test-colonies` starts in a single huge solar system with every kind of planet, stations that produce everything, and hundreds of ships. That's a good place to try out colonies.

`cargo run -- --test-war` lets two factions with 200 warships each clash, and `--test-war 1000` even larger ones. Best used with `--release`.
Use `cargo run --release -- --stress-test` to see how well your machine copes with 200.000 trade ships.

Escape opens the game menu. Press F5 to save, and F9 to load. There's only a single save file for now, which is located at `saves/quicksave.ron`. If you want to keep it before you save another game, rename it. The main menu continues whatever is the latest file in there.
Save files only work with the version of the game that created them.

Right click on the map to choose what the selected ships should do there. Hold the Ctrl key to do that before everything else. The small hexagons along their way can be dragged around, or removed through the same menu.

To play with friends, one of you hosts their current game in the game menu. Everyone else joins from within the main menu with the IP address of the host. `cargo run -- --host` and `cargo run -- --join <address>` do the same thing right away, and `--name <name>` is what the others call you. Over the internet, the host has to open the UDP port 24550, or all of you use a VPN. Everyone needs the same version of the game.

Alt (the left one) shows or hides icons next to all ships, which tell what they are up to. They turn red if a ship would like to do something, but is unable to.

F1 shows or hides the frame rate and the speed of the simulation.

Items, recipes, modules and ships are defined in [assets/data](assets/data).

## Crate overview
```mermaid
flowchart BT
    economy --> game_data
    common --> economy

    persistence --> common
    navigation --> common
    entity_spawners --> persistence

    ship_ai --> navigation
    universe_builder --> entity_spawners
    save_games --> entity_spawners
    map_generation --> universe_builder
    new_game --> map_generation
    new_game --> save_games
    simulation --> entity_spawners
    simulation --> map_generation
    player_commands --> entity_spawners
    player_commands --> ship_ai
    player_input --> player_commands
    graphics --> player_input
    multiplayer --> player_commands
    multiplayer --> save_games
    gui --> graphics
    gui --> save_games
    gui --> multiplayer
    gui --> new_game

    main --> universe_builder
    main --> new_game
    main --> simulation
    main --> ship_ai
    main --> gui
    main --> multiplayer
```

There is also `test_utils` which uses `universe_builder` to help build a `TestApp` which may be used by any crates' test dependencies.

`main` only constructs the bevy App through plugins, and decides what a new game starts with.
`gui` is still a big, unfinished, work in progress nightmare right now. :)

Have a look at the readme files in the individual crate subfolders for more details.

### Contributing

Right now a lot of things are still changing constantly - my vision for this game isn't set in stone yet, and I'm mostly just "following the fun" whilst learning more about rust and bevy. Once things are more ironed out and set in stone, I might get more open to people contributing stuff, but for now... please don't. :')

So technically, at the moment the best way to support development might be reviewing what I got and giving me hints on how I could do better!

[//]: # (### Your contributions)

[//]: # (Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in this project by you shall be licensed under the same CC BY-NC-SA 4.0 license and may also be upstreamed under more permissive licenses to further support the bevy ecosystem, as mentioned previously.)

[//]: # (Furthermore, by contributing, you agree that if I start accepting donations through any means which do not affect the general availability and accessibility of the game and any of its content in any way &#40;such as Patreon, Ko-Fi, GitHub Sponsors, "Pay what you want" on itch.io, some kind of tip jar without in-game rewards on Steam&#41; in the future, it doesn't violate the Non-Commercial use clause of this license.)
