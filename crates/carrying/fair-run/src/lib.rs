//! Checks, one concept: a check started on a tree, run, its output validated
//! into a result with its verdict, which an agent's context and the saved
//! state keep cut to kilobytes, and the result given to whoever asked, which
//! keeps none. A tree is a commit's own or a checkout's
//! files as they stand ([`CheckOn`]), a check is called by its name with its
//! scope or its target ([`CheckCall`]), and asked of a tree that declares it
//! ([`CheckAsk`]). A declared check runs as a bounded process in a pool of
//! check checkouts, which the pool stages itself: the tree on its commit,
//! and the ignored files `.worktreeinclude` names. The whole design check
//! runs in process, and is joined here alone ([`DesignCheck`]): the
//! language's check of the design, the project's own findings, and each
//! layer's through the layer contract's face; it has the prover's bounds
//! only, so a stop ends it for those who hear it and it ends by itself. Every check starts the same way, returns at
//! once, and is heard exactly once ([`Hear`]). The pool has one other use,
//! a command a target names run in a slot ([`Checks::slot_output`]), with
//! cargo's shared target, in `rust`. Each process runs through a `fair-os`
//! runner, under its slot's stop.

#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]
#![deny(dead_code, unreachable_pub, unnameable_types)]

/// A check by its name, and a check as a caller asks it.
mod call;
/// What a check gives: its result, how it ended, and the failing part of a brief.
mod check;
/// A job's checks: the queue and its pool's slots.
mod checks;
/// The whole design check.
mod design;
/// Every error fair-run returns.
mod error;
/// Who hears a run, and the number its asker gives it.
mod hear;
/// The line for the shared build target, and what its holder says of itself.
mod line;
/// What a check runs on, and a check asked of a tree.
mod on;
/// The passes of declared checks that every host of a clone reads.
mod passes;
/// The checkouts a job's checks run in, and how a slot is staged.
mod pool;
/// Rust's tools for declared checks.
mod rust;
/// Where a run stands.
mod status;

pub use call::{CallUnread, CheckCall, CheckId};
pub use check::Excerpt;
pub use check::{CheckResult, Failing, what_happened};
pub use checks::{Checks, SlotOutput, Standstill};
pub use design::{Asking, DesignCheck, DesignRun, gap_lines};
pub use error::RunError;
pub use hear::{Hear, RunNumber};
pub use on::{
    CheckAsk, CheckOn, WorkerCheckContext, cargo_consumer_checks, cargo_has_doctest,
    declared_checks_for,
};
pub use status::CheckStatus;
