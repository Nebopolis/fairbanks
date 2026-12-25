//! Scheduling: the plan of a change and which of its tasks start now, on which abstract worker. A plan sizes each stage's units by what its layer measured while their inputs hold, and cuts the stage's work into tiles within its deliverable by `fair-tiles`' one rule, so a tile is that rule's [`fair_tiles::Tile`] with its stage and key; it gives each tile that holds work a task and orders the tasks by what each gives and needs. A plan holds none of its tasks: the engine holds each task's entry with its run, one versioned part per task, and the plan reads and moves them through the table it is given ([`PlanTasks`]). A running plan's tiles are saved apart, and a restore reads the rest again ([`SavedPlan`]). Its works and tiles are shared, so a copy of a plan copies nothing. A seat is a worker the schedule names by id, one per tile, kept across changes while a plan keeps its tile or a new tile goes on from it; the host binds each seat to a session of its runtime and tells the schedule what became of it. It reads each stage's work and the record through `fair-propagate`, and a layer's order through the layer contract.

#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]
#![deny(dead_code, unreachable_pub, unnameable_types)]

/// Every error fair-schedule returns.
mod error;
/// The plan of a change: its tiles, its tasks and their order.
mod plan;
/// The seats of a job and what the schedule asks the host to make of them.
mod seats;
/// A tile of a plan, as one cut gives it and as the next cut keeps it.
mod tiles;

pub use error::ScheduleError;
pub use plan::{
    AuditTask, ConsolidatorCluster, Grows, Growth, NewTasks, OwnerTurn, Plan, PlanAsk, PlanTasks,
    PlanTasksMut, PlanTiles, SavedPlan, Task, TaskGraph, TaskId, TaskSlot, UpstreamPlan,
};
pub use seats::{Assignment, Model, Needing, Room, RoomMade, Seat, SeatId, Seats};
pub use tiles::{PlanTile, SettledTile, TileKey};
