//! The carry engine the host drives. [`Engine`] holds the kinds of
//! deliverable of the targets in use, with their layers, and the kinds of
//! rows the host raises, which the host declares as a target declares its
//! own. [`Carrying`] is the job's whole carrying state, one value the host
//! saves as a map of its parts that writes and reads itself
//! ([`SavedCarrying`]): the
//! tip, the edit under way and its readings, the overrides, what its landed
//! backs leave its one forward carry, an after-land change of the ties table
//! a land held back, the change slot's one machine with its change and each
//! task's run, the land machine with the one land in flight and the job's
//! own commits owed behind it, the open stops, the rows that wait, the
//! seats, the settled tiles, the pass, the tip's code index, the look's own
//! marks, the id the next change takes, and the work the job owes: every
//! ask in order, the followed edit's, a call's run and a queued one among
//! them, which one type alone writes. Reading an edit is the engine's: the
//! reader's start, its reading checked and taken, the one follow of its
//! rows, and what stands of the edit, which the plan and the layers read. A
//! verdict, a report or a reading that contradicts holds names only holds
//! with a key, whose stops a person answers; a hold with no
//! key comes back as an unnamed-node notice, and no task waits on it.
//!
//! The engine owns the change slot's machine, and the host keeps none of
//! its own. Every public move takes values only, moves the state, and
//! answers with [`Next`]: the session effects, the reads off the owner
//! ([`SlotRead`]), the land ([`LandAsk`]), the settle's checks and the
//! decisions a person makes, in order, and the facts the host words. The
//! state is the one place anything pending waits: a worker's result and
//! reports and the reader's reading wait in it until a read's readout takes
//! them. The state comes in parts ([`Carrying::parts`]), each task with its
//! plan entry and each seat a part of its own, each a
//! `fair_base::Versioned` behind its own `Arc` with the version of its last
//! move, which only its accessor moves; so a copy for a read shares every
//! part, and a save writes only the parts that moved. A read
//! runs itself over a copy and goes back to [`Move::took`], which takes its
//! readout only when no part it read moved since. A few reads stay the
//! host's to ask with no move: a task's brief and its role tools, a
//! reviewer's report and approval, an override's read
//! ([`Carrying::overriding`]), and what the slot shows ([`Carrying::slot`]).
//!
//! Every commit the job lands is a case of one value the engine builds: a
//! change's land, a dropped change's, the open rows with the hand edits a
//! follow kept, evidence, ids, a stop's answer, an edit reversed and an
//! undo. One land runs at a time, begun in the land machine, run through
//! the one call that reaches the land journal ([`LandAsk::land`]), and ended
//! or read back after a restart by its own kind's record step in
//! [`Move::landed`]. Every tree the engine builds goes through its one
//! writer, which writes a path under the shared folder only for the
//! stage whose kept folder holds it, or as the engine's own record and rows,
//! and brings a tree git merged or reversed in through the same checks. A
//! land removes each stage the record holds whose deliverable the design
//! lost, by the paths only that stage wrote and that still hold their
//! carried blob, and applies every layer's change of the ties table, each
//! opened by the engine over the project it applies to, to the table as it
//! stands; an edit made over an older table reaches a newer one by one
//! rule, so on a moved tip the land refuses a row the tip also changed, as
//! it refuses a file. A layer writes rows only of the roles it writes or
//! judges, and a worker's row of any other role is sent back to it. The
//! rows an edit moves, a person's and the follow's, route to units by one
//! rule, `fair_propagate::Work::rows_of`.

#![forbid(clippy::disallowed_types)]
#![deny(dead_code, unreachable_pub, unnameable_types)]

/// What of a person's edit is answered before any worker is asked.
mod answered;
/// Non-seat sessions the engine schedules: reviews, inside its room, and the supervisor.
mod aside;
/// Automatic post-carry adversarial critic finding clustering and audit state.
mod audit;
/// A change: what to plan, the plan read off the owner, its begin, and how it stands.
mod change;
/// The work on a design itself that a person's run asks for, which a quiet tip does.
mod designing;
/// The engine of the targets in use, and what a revision owes.
mod engine;
/// Every error fair-carry returns.
mod error;
/// The import of outputs that stand, one read for every import of a change.
mod imports;
/// What one task sees.
mod input;
/// The job's own commits: the one value, the land machine, the journal's one call, and the reasons.
mod job;
/// A worker's edits kept while its task waits, and brought back over what landed since.
mod kept;
/// A change's land.
mod land;
/// The hand edits a limited host leaves to the next host that works on what they change.
mod left_out;
/// The reads the slot asks off the owner, and the look's order.
mod look;
/// The mismatches a settle's runs find, and where each stands.
mod mismatch;
/// The work the job owes, in order, and its only writer.
mod owed;
/// The builds of the job's own commits, and the record step of each kind's land.
mod own;
/// The pass and the tip's code index.
mod pass;
/// Reading an edit: the span, the reader, its reading, and the follow.
mod reading;
/// The nodes an edit left saying what they said.
mod same;
/// The change slot's one machine, and the answer every move gives.
mod slot;
/// The carrying state, its version and a move's refusal.
mod state;
#[cfg(test)]
mod stories;
/// A change's tasks: their steps, seats, briefs, reports and results.
mod task;
pub mod toolbox;
/// The one writer of the trees the engine builds.
mod trees;
/// Commits that move the job branch under a running change.
mod under;
/// The rows and kept edits that wait for a commit of the job's own.
mod waiting;
/// Words for the carried engine types.
mod words;

pub use aside::{
    ReviewAsk, ReviewAsked, ReviewRefused, ReviewRun, ReviewStart, ReviewTarget, ReviewerId,
    Reviews, Supervising, SupervisorObserve, unix_now,
};
pub(crate) use change::Ask;
pub(crate) use change::Cascade;
pub use change::ChangeView;
pub(crate) use change::HandEdited;
pub(crate) use change::RunNote;
pub(crate) use change::Standing;
pub use change::{NoChange, Phase, Rerun};

pub use designing::DesignRun;
pub(crate) use engine::Fix;
pub(crate) use engine::IndexMade;
pub use engine::{Engine, FreshStart, GivenIndex, IndexSource};
pub use error::CarryError;
pub use job::{JobCommit, LandAsk, LandRan, LandReason, Unbuilt};
pub use look::{ReadKey, ReadLane, ReadOrder, SlotRead, SlotReadout};
pub use mismatch::{AnswerRefused, AskedWhy, MismatchId, Rewritten, WhatIsWrong};
pub use owed::OwedId;
pub use reading::OverrideRead;
pub use reading::{ReaderStart, ReadingRefused};
pub use slot::SlotView;
pub use slot::{
    Action, ChangeDetails, ChangeStatus, CheckedFor, Checking, Decided, Decision, DecisionKind,
    Gaps, HOST_RELAUNCHES, Head, Heed, JobStands, Move, Next, Overrode, Owe, RefusedMoved,
    RefusedReading, Relaunch, ReportOutcome, ReportedFinding, ReviewEnd, Said, SeatMove,
    SessionEnd, SlotStatus, Start, StuckOn, TaskEnded, TaskHolder, Tell,
};

pub use state::{
    Carrying, Refused, SavedCarrying, SavedParts, StateFound, StateKey, StatePart, StatePartValue,
};
pub use task::{
    CHECK_RETRIES, DesignAccess, FindingNumber, HandBack, Handed, MODEL_ESCALATIONS, Notice,
    ReportRefused, ReviewTaken, TASK_SEND_BACKS, TaskStart, TaskState, UPSTREAM_BLOCKS, Verdict,
    WorkerCheckPlan,
};
pub use task::{Recovery, TaskView};

pub use waiting::RowNote;

pub(crate) use fair_layer::engine::Stage;
pub use fair_layer::engine::StageKey;
pub use fair_layer::{
    Active, AnyDerives, AnyKind, BriefText, ChangeId, Departing, Direction, LayerWords, NoneNamed,
    RowAt, Target, TaskWhy, Teller, Unnamed,
};
pub(crate) use fair_layer::{Stands, StepName};

pub use fair_propagate::{
    PropagateError, Row, RowCounts, RowId, RowKinds, Rows, RowsPage, RowsRead, UnreadRow, Unscoped,
    engine_files,
};

pub(crate) use fair_schedule::ScheduleError;
pub use fair_schedule::{Model, Room, Seat, SeatId, TaskId, TileKey};

use change::Plans;
use pass::PassRead;
use reading::{CheckedReading, Follow, UnreadSpan};
use task::{Judged, ReportRead, ReportTaken, Stepped};
use trees::TiesEdited;
