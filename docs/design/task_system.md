# Associated Structs
## ShipBehavior
✅ **Implemented**

They assign new TaskGroups to ship whenever they are idle. Basically a finite state machine.
Added to ship entities as `ShipBehavior<BehaviorData>`.
A ship may only have one active behavior at once. The role of the ship decides which one that is, and its owner is able to change it.

✅ **Implemented:** Ships with a `ShipBehavior<FleetBehavior>` don't act autonomously, their tasks are created by their [fleet](warfare.md#fleets).

💡 **Idea:** `ShipBehavior<StationControlled>` could do the same for stations, in order to better coordinate actions.

## TaskQueue
✅ **Implemented**, but with single tasks instead of TaskGroups.

A queue of TaskGroups.
Added to ship entities as `TaskQueue` Component.
Contains an active `Option<TaskGroup>` and a `VecDequeue<TaskGroup>` to add more.
Notifies TaskGroups inside them in case of changes to the planned schedule, so they get a chance to re-evaluate their stuff. Might just update one TaskGroup per frame, front to back.

**Struct Members:**
- `active_task` : `Option<TaskGroup>` 
- `queue` : `VecDequeue<TaskGroup>` 

## TaskGroup (New!)
💡 **Idea** ([#4](https://github.com/Jacudibu/rusty_space/issues/4))

✅ **Implemented:** Some of this already works without any groups. Every task has a unique ID, ships make a new plan if their target leaves the sector, and players can drag positions around on the map, or remove them.

A collection of tasks necessary to achieve a specific goal. 
These are visible (and editable) in the GUI. (and maybe editable through gizmos at the target position when a ship is selected)
Populated with a `Vec<Task>` once they are created, which gets updated when necessary.
Can be cancelled individually. Follow-up TaskGroup(s) need to be re-evaluated accordingly.
Re-Evaluation requires the current ship position or the position where the ship ahead of this TaskGroup is expected to end up.

**Struct Members:**
- `goal` -> `TaskKind` of the goal of this TaskGroup.
- `tasks_to_achieve_goal` -> `Vec<Task>` necessary to achieve the goal. If Empty, Goal is next!
- `position_when_completed` -> Enum: `AbsolutePosition` | `StaticEntityPosition` | `Entity`
  - StaticEntityPosition only needs to check for destruction and cancel itself accordingly 
  - In case of Entity, we need to track & re-evaluate when the target entity moves sectors. That's a bit more annoying, but necessary for pretty much any task which can target ships.
  - Only really necessary to be updated when ship is selected in GUI, as ShipAIs only search for new tasks on idle ships.
- `repeat`: If true, on completion this TaskGroup is added back at the end of the TaskQueue.
- `id`: A unique ID (only needs to be unique to the assigned TaskQueue, but we could also spawn TaskGroups as entities and use that as ID?)
- `depends_on`: id of another TaskGroup which *has* to be executed before this one. Usually just needed for trade runs. 

When a ship is selected, we might want to visualize each TaskGroup as tiny, interactable gizmos; e.g. the MoveTo TaskGroup could have a drag+droppable endpoint. This would require an entity.

## Task
✅ **Implemented**

An individual unit of work. The current task is added to ships entities as `ShipTask<TaskData>` and run in parallel with `par_iter_mut`.
These aren't visible to the user (besides the goal of the ship as an [icon](artistic_vision.md#task-icons)), but are used to render the preview gizmo lines on selected ships. As long as there aren't any TaskGroups, players get to see all of them.

Struct Members vary depending on the Task.

## TaskKind
✅ **Implemented**

Enum containing variants (containing data) for all tasks, used anywhere where we don't want to handle generics.

# Commands, Events & Task Lifecycle
✅ **Implemented**

Commands are sent when somebody wants something, events are sent once something has happened.

- `InsertTaskIntoQueueCommand`
Task Creation **always** happens through these. 
They make sure the TaskQueues are filled properly, and affected entities are informed about incoming ships (when applicable).
Commands are executed in the order in which they've been sent, no matter which task they ask for.

- `CancelTaskCommand`
Sent when a Task should be cancelled, no matter whether it's already running or still queued up. Everything after it is cancelled as well.

- `TaskStartedEvent<TaskData>`
A task has been started.
- `TaskCompletedEvent<TaskData>`
A task has been completed.
- `TaskCancelledEvent<TaskData>`
A task has been cancelled. Its `state` tells whether that happened **inside the Queue** or whilst it was **active**. 
Active tasks are also cancelled when another task with a higher priority was added to the front of the queue, such as fleeing from attackers. They are going to be resumed later on.

Active Tasks are added to ship Entities through a `ShipTask<TaskData>`. There's an individual system to update the ships for each task, usually utilizing `par_iter_mut` in some way.