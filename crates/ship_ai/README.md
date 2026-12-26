# ship_ai
Every ship has a role (`ShipRole`), such as trading or mining. It decides which `ShipBehavior<T>` is attached to the ship, which in turn selects the tasks the ship should execute.
Tasks are then filled into the `TaskQueue`, and the active task will be attached to the entity as `ShipTask<T>`.
Every one of them has a unique `TaskId`, which stays the same until it's done, no matter what else is going on in the queue. That's how a player tells the ship what to cancel.

In multiplayer sessions, behaviors are only run on the session owner's machine, and the task lists get synchronized across clients... which hopefully is enough to have some sort of pseudo-lockstep with minimal automated desync correction.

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
- Traders also deliver energy cells to generators, but only if their faction wants that (`Generator::suppliers`). Nobody else would sell anything to those, no matter how much they pay.
- Builders share the work: Every ship that's already on its way makes a construction site less attractive for the others. They ignore sites without power.
- Miners look for the asteroid that yields the most ore per travel time, without the ore that other miners are about to take. If there's nothing left, they choose another sector in the same way.
- Harvesters fly to the closest gas giant, unless going somewhere else is faster than waiting in line.

Ships decide one after another, sorted by their persistent id, and take everyone who came before them into account.

#### Adding new ShipTasks
1. Add a `NewTask` struct in (common) `ship_tasks`
2. Add it to (common) `TaskKind`
3. Fix compile errors for missing `TaskKind` matches
4. Implement `TaskLifecycle` for `NewTask`
