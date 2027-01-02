# ship_ai
Every ship has a role (`ShipRole`), such as trading or mining. It decides which `ShipBehavior<T>` is attached to the ship, which in turn selects the tasks the ship should execute.
Tasks are then filled into the `TaskQueue`, and the active task will be attached to the entity as `ShipTask<T>`.
Every one of them has a unique `TaskId`, which stays the same until it's done, no matter what else is going on in the queue. That's how a player tells the ship what to cancel.

In multiplayer sessions, behaviors are going to run on every machine. They all come to the same decisions, as long as we stick to the rules for [determinism](../../docs/technical/networking.md#determinism).

#### How tasks are executed
All of this happens within the `SimulationSystems` sets (common), in this order:

1. `TaskLifecycle::update` works on all active tasks and tells whether they are finished.
2. `TaskLifecycle::on_completed` wraps up finished tasks, and the next task within the queue becomes active.
3. Behaviors send `InsertTaskIntoQueueCommand`s for idle ships. Those of players come from `player_commands`, and are already there at the start of the tick.
4. Cancelled tasks are removed from the queues, together with everything after them.
5. `TaskLifecycle::check` tells whether the ship is able to do this at all, it might not have the right equipment. If it is, `TaskLifecycle::create_tasks` turns the command into a `TaskPlan`, which adds whatever else is necessary, such as undocking or travelling through gates.
   The plan starts at the state the ship is going to be in once it has completed everything that's already queued up.
6. `TaskLifecycle::on_cancelled` reverts everything the cancelled tasks have done so far.
7. `TaskLifecycle::on_started` initializes tasks which just became active.

If the target of a ship leaves the sector, the ship can't just fly straight towards it, since gates are the only way to get there. So `TaskLifecycle::update` returns `TaskResult::NeedsNewPlan`, and right before step 5, the active task is replaced by a new plan to achieve the same thing. Everything after it stays in the queue. If these tasks were planned for another sector, they are going to ask for a new plan as well once it's their turn.

`ShipAbilities` uses the same checks to find out what a ship would do before anyone sends a command.

#### Following others
Ships never stop following somebody (`Follow`) on their own, as long as there's somebody to follow. So it ends as soon as they get something else to do, otherwise that would have to wait forever. Tasks with a higher priority only interrupt it, afterwards the ship continues to follow.

#### Changing roles
Players can give their ships another role with a `ChangeRoleCommand` (`roles`), right before step 3. The new behavior takes over as soon as the ship is idle, and players decide whether it should finish or drop all of its open tasks first. `AvailableRoles` knows what a ship is equipped for, and ignores everything else. The role itself isn't saved, since it's always the one that matches the behavior.

New ships start with the default role of their template (`DefaultShipRole`). For miners and harvesters, that might be whatever is the closest to their shipyard. If there's nothing to do for them, they hold their position until their owner comes up with something else. `AvailableDefaultRoles` knows which roles would make sense for a ship that doesn't exist yet.

#### Changing waypoints
Players can move or remove a single `MoveToPosition` with a `ChangeWaypointCommand` (`waypoints`), right after new plans have been made and before step 5. Everything after it stays in the queue, only the way there and the way to the next target are planned again. `WaypointPlanner::preview` does the same thing without changing anything, so players see what they are about to do.

#### When something goes wrong
If something goes wrong along the way, all tasks of the affected ship are cancelled and its behavior decides what to do next.

#### How ships pick their targets
- Traders look for the highest profit per travel time (`Broker` and `Market`). If there's still something on board, they sell that first. Miners and harvesters do the same once they are full. They keep whatever nobody wants, and go back to work with the space that's left.
- Traders also deliver energy cells to generators and goods to closed gates, but only if their faction wants that (`suppliers`). Nobody else would sell anything to those, no matter how much they pay.
- Ships that are assigned to a building (`TradeAssignment`) use the same `Market`, but only see the deals this building is part of (`TradeFilter`). They decide before all other traders, because they have less to choose from. If there's no profit, their owner decides whether they still deliver something (`at_any_price`). Whatever is on board and not needed there is sold to anyone else. Assigned ships ignore the `suppliers` of a generator. If their building is gone or belongs to somebody else, they hold their position.
- Builders share the work: Every ship that's already on its way makes a construction site less attractive for the others. They ignore sites without power.
- Miners look for the asteroid that yields the most ore per travel time, without the ore that other miners are about to take. If there's nothing left, they choose another sector in the same way.
- Harvesters fly to the closest gas giant, unless going somewhere else is faster than waiting in line.
- None of the above look for work in sectors with armed enemies (`DangerSearch`). The way there isn't checked, so they might still fly through one.
- Guards look for the enemy their guns are best against (`EnemySearch`), but only inside their own sector. Stations are next, and `Attack` drops those again as soon as there's an enemy ship. If there's nobody, they get repairs and ammunition. They are the only ones who don't care what everybody else is doing.

Ships decide one after another, sorted by their persistent id, and take everyone who came before them into account.

#### Fleets
`Fleets` (common) knows what every fleet is supposed to do, and `ShipBehavior<FleetBehavior>` which ships belong to it. `command_fleets` (`fleets`) turns the order into tasks for each of them:

- The slowest ship leads. Everyone in the same sector is with the fleet, all others follow the leader until they get there.
- Ships only get tasks from their fleet while they are idle. So whatever players tell a single ship comes first, and it returns to its fleet once it's done. A new current order for the fleet cancels all of that, but one that's only added to the queue doesn't.
- `limit_speed` makes sure that nobody arrives before the others.
- Retreats still work the same way, but it's up to the fleet whether they are allowed (`FleetSupplies`). `resupply_fleets` (`retreats`) sends away everyone who's missing anything, no matter what's allowed. The fleet doesn't follow its orders until all of them are back (`Fleet::is_resupplying`).
- `fleet_replacements` sends ships from the reserve or from other fleets wherever somebody is missing. That happens one tick before `simulation` starts to build whoever is still missing after that (`ships_for_fleets`).

#### Invasions
Ships of [Evil Gates](../../docs/design/warfare.md#evil-gates) that attack others are regular fleets. `invasions` gives them the orders which usually come from players: Once per second, every fleet with nothing left to do gets the closest station of an enemy as its next target. Fleets without ships are disbanded.

#### Fighting
`Attack` only takes care of the movement: The ship gets close enough for its weapons, and keeps facing its target. Shots are fired by `combat` (simulation), and that also happens when the ship is doing something completely different. With `pursue`, it follows its target into other sectors. That's the case for everything players have asked for.

#### Retreating
`combat` (simulation) sends a `ShipIsInTroubleEvent` in the moment a ship is attacked, badly damaged or out of ammunition. `start_retreats` (`retreats`) decides whether that's a reason to leave. If it is, the ship gets a `Retreat`, and all of its tasks are cancelled. For as long as it has that component, its behavior doesn't see it as idle, and `handle_idle_ships` decides what it does instead: get to a station, wait until it's safe, and go back.

Commands of players remove the `Retreat` (`player_commands`), so they always have the last word.

`Repair` takes the materials when it starts and restores the hull at the end. `Shipyards` knows who is able to repair a ship.

#### Moving items
There are two tasks for that, and both reserve everything as soon as they are planned (`item_exchange`):

- `ExchangeWares` is for stations and colonies. Ships have to dock there first. The same goes for the construction site of a colony, as soon as it has a spaceport.
- `TransferItems` is for everything else that has an inventory: ships, all other construction sites, generators, closed gates, cargo crates and wrecks. It's enough to be close to them. If the target moves away in the meantime, the ship follows it and tries again, and everything stays reserved until then.

When a gate opens, there's nothing left to deliver. Ships notice that once it's their turn, and cancel whatever they wanted to do there.

#### Losing cargo
Ships leave a [cargo crate](../../docs/design/map.md#cargo-crates) behind in three ways. All of them send a `CargoWasDroppedEvent`, and `cargo_crates` (simulation) takes care of the rest:

- `DropCargo` is a task like any other: The ship flies somewhere and leaves a certain amount of a single item there.
- `JettisonCargoCommand` cancels all tasks and drops everything right away (`jettison`).
- Destroyed ships leave some of their cargo behind (`ship_destruction`). Some of them send a `ShipBecameAWreckEvent` instead, and turn into a [wreck](../../docs/design/map.md#wrecks). What happens only depends on the seed of the universe and the id of the ship, so nobody has to tell other players about it.

Ships that are docked or inside a gate don't leave anything behind.

#### Tugging wrecks
`RecycleWreck` is the only task that's ever requested. It adds a `TugWreck` if the ship doesn't have the wreck yet, which attaches it with the `TuggedBy` relationship (common). As soon as the wreck is within range of the station, the ship lets go of it, and `wrecks` (simulation) takes care of the rest. Nobody else touches a wreck that belongs to a recycling module (`PulledBy`), and recyclers also ignore those which are only waiting for one.

`tractor_beams` takes care of everything in between: Ships with a wreck get an `Engine` that also has to move the weight of the wreck, no matter what they are doing, and let go of it as soon as there's no `RecycleWreck` for it inside their queue anymore. So nothing that changes the tasks of a ship has to know about wrecks.

#### Adding new ShipTasks
1. Add a `NewTask` struct in (common) `ship_tasks`
2. Add it to (common) `TaskKind`
3. Fix compile errors for missing `TaskKind` matches
4. Implement `TaskLifecycle` for `NewTask`
