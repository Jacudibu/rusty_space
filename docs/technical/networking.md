Multiplayer will be a big headache to get working. What it's going to be like for players is described in [co-op](../design/co_op.md), this page is about everything behind it.

### Non-Functional stuff.
🛠️ **Planned**

**Co-Op is the main priority.**
Thus, it's perfectly fine if combat feels a bit wonky for clients. Similarly, I'm not too worried about cheating or hiding data from specific clients. Players should be able to share the same faction, or to play as separate factions. 

Code Adjustments necessary for networking should only have a minimal impact on single-player performance.

### Roadmap to Multiplayer
🛠️ **Planned** ([#25](https://github.com/Jacudibu/rusty_space/issues/25))

First, we got to define a way on how to initially sync the game
- [x] Saving and Loading Game
   - This includes assigning unique IDs to every relevant entity which are valid across sessions
- [x] The same save always turns into the same universe (see [determinism](#determinism))

After that, everybody has to calculate the same ticks.
- [x] Clients only calculate a tick once they've received all of its commands from the host
- [x] The host makes sure that commands come from somebody who belongs to that faction
- [x] Compare checksums every now and then. If they are different, the client downloads the universe again, and writes both versions into files so that we can find out why

Next up, we need to get our clients connected with each other. This can happen either in a lobby or directly during gameplay. The latter is probably a little more annoying to set up, but very nice to have in order to support reconnecting to existing games.
- [x] Add an option to host a game 
- [x] Add an option to join a hosted game
   - [x] Clients download map from host
   - [x] Host simulation pauses during download to avoid needing to catch up.
   - [x] Compare the version of the game and a checksum of `assets/data` first
- [x] Show who's playing, how good their connection is, and who everyone is waiting for
- [x] The host is able to remove somebody

All of it can be found in [`multiplayer`](../../crates/multiplayer/README.md), its readme explains how it works.

With perfectly deterministic lockstep, this is enough. In the tests, everyone ends up with the same universe, even if it takes 300 milliseconds until there's an answer, or if every fifth packet gets lost. Nobody has tried it with a real network, on Windows or macOS, or for more than a couple of minutes yet.

#### Why not all at the same time?
There's always some time in between a click and the moment in which everyone knows about it. Instead of agreeing on a tick in the future, the host is simply ahead of everyone else: It executes a command in its next tick, and that one is still in the future for all clients.

- The host doesn't notice any delay at all, and never has to wait for somebody's connection.
- Clients have to wait for their command to get to the host and back, and up to two ticks on top of that. Within the same continent, that's usually about 0.2 seconds, and 0.5 with somebody on the other side of the world. That's fine, since ships need a lot longer than that to get anywhere. Queues, lists and waypoints change right away on their screen, even though the simulation doesn't know about it yet.
- Lost packets are sent again, so they only make it a bit slower.

### Player Commands
✅ **Implemented**

Everything players do to the universe is a `PlayerCommand` (see the [readme of `player_commands`](../../crates/player_commands/README.md)). They only use persistent ids, know which faction they belong to, and are executed at the start of a tick after checking whether the faction is allowed to do so.

In multiplayer, the host assigns a tick to every command, and sends them to everyone else. As long as everyone executes the same commands in the same order at the start of the same tick, they all end up with the same universe.

Pausing affects everyone as well, but there aren't any ticks whilst the game is paused. That's why `SetPaused` is executed right away, and has its own kind of message in multiplayer.

### Determinism
✅ **Implemented**

Two copies of the same save file turn into the same universe, even if they run on different systems (tried with two versions of Ubuntu so far, not with Windows or macOS). `copies_of_a_universe_stay_the_same` (save_games) makes sure that it stays like this. There are three rules to follow:

**Use `bevy::math::ops` for functions like `sin`, `atan2` or `powf`.**
The ones of the standard library come from the operating system, and already return slightly different results on Ubuntu 24.04 and 26.04. After a thousand ticks, the same ships are doing something else because of that. Clippy complains about them (see [`clippy.toml`](../../clippy.toml)), and Bevy's `libm` feature makes sure that Bevy itself doesn't use them either. `+`, `-`, `*`, `/` and `sqrt` are fine, they have the same result everywhere.

**Whenever the order makes a difference, sort by something that's part of the save file.**
That's usually the persistent id, or the coordinate for sectors. All of these are different on every machine, or every time a universe is loaded:
- `Entity`, and with that also the order in which a `Query` returns them
- The iteration order of a `HashMap` or `HashSet`, use their `BTree` counterparts instead
- The order in which threads finish their work

The order makes a difference as soon as things compete with each other (the first ship gets the best trade), new ids are assigned, or something needs to be chosen out of multiple equally good options.

New ids come from the `NextPersistentIds` resource. The static `next()` functions are shared by the entire process, and only meant to be used whilst building a new universe.

**Random numbers come from the `UniverseSeed`.**
It returns a `ChaCha8Rng`, which always leads to the same numbers for the same seed. The algorithm behind `StdRng` may change with every update of `rand`. Things that need random numbers for different purposes use different variants of `RandomNumbersFor`, so they don't affect each other. If `seeds_always_lead_to_the_same_asteroids` (universe_builder) or `seeds_always_lead_to_the_same_map` (map_generation) fails after updating a dependency, everyone with the older version gets another universe for the same seed.

### Experiment
💡 **Idea**

We only need these if lockstep on its own isn't enough:

- Change Simulation Logic to only use fixed floating points. Either via the [`fixed` crate](https://crates.io/crates/fixed) or by just scaling local coordinates by factor 100000 and storing them as i32 or so.
  - Avoids all the terrible things about floating point imprecision
  - Might be a lot of work to get right
- If running Task Creation on every client turns out to be a headache despite everything being sorted, only let it run on the host and sync the results to clients
- Periodically sync units (one by one, never all at once), depending on available network bandwidth
- If a client detects something might be off with a specific entity based on incoming commands, request immediate sync
- If a client selects an entity, immediately sync it


### External Crates
✅ **Implemented**

We could have used `bevy_replicon` or `lightyear`... technically we don't need any of the automated ECS replication features, just sending events more or less reliably over network is already enough, meaning we'd entirely skip their respective `Replicated` marker components.

That's why we are using [`bevy_renet`](https://github.com/lucaspoffo/renet). It sends messages reliably and in order, and nothing else. It connects players through an IP address, and would also support Steam.

💡 **Idea:** For invite codes, we'd need something like [`iroh`](https://docs.iroh.computer/about/faq): It connects most players directly without opening any ports, and everyone else through a relay server.



### Interesting Reads
Gaffer On Games about Floating points and determinism (spoiler: they are non-deterministic and ugly)<br> 
https://gafferongames.com/post/floating_point_determinism/

AI War I actually used Lockstep, whereas AI War II uses a healthy mix of everything to self-heal from desyncs whenever they happen. Very inspirational. Game logic apparently runs at just 10 UPS.<br>
https://wiki.arcengames.com/index.php?title=Category:AI_War_2:_All_About_Multiplayer#AI_War_Classic:_The_Lockstep_Model

Factorios first Version supporting Multiplayer was 0.11 in late 2014. It's using Lockstep.<br>
First blog post ever talking about the topic: https://www.factorio.com/blog/post/fff-76<br>
There are many more where they talk about all their issues with desync.





