//! The layer contract: what an output target implements so the engine can
//! carry a project to its outputs and back. A target declares its kinds of
//! deliverable and the files that follow wholly from the design ([`Target`],
//! [`TargetKind`], [`Derives`]), and each declaration is the one copy of
//! its kind. The contract's edge reads the
//! kinds in use once and checks them across every target there
//! ([`engine::InUse::new`]), and every fact of a kind or a layer is read
//! from the value it keeps. A kind's declaration carries its form and its
//! scope rule as types, which type its layers, so each is
//! handed what its deliverable ships and its scope by type. A layer is a
//! stage of its kind ([`Layer`]): it reads one deliverable at one revision
//! into a shape of its own and states over that shape its units, its
//! steps, a task's brief, its judgement of a result, what it writes at a
//! land and what it checks; its capabilities hold what only some layers
//! answer, each stated once, by whether the layer has it. Every value a position reads or writes ([`Over`], [`TaskOver`],
//! [`Offered`], [`LandOver`], [`Gone`], [`Units`], [`Writing`],
//! [`TiesOf`], [`Findings`]) is made here alone, by the engine's face
//! ([`engine`]), for a deliverable of the layer's own kind. The engine
//! reads a stage's shape once for each revision it holds, the first time a
//! position asks. A layer never holds the project at a revision, since no
//! target ships a build that names the repository's crates: it reads
//! its deliverable through [`Over`], and writes rows only through
//! [`TiesOf`], bound to its deliverable and to the roles its facts give. A
//! path is from the repository's top but where a row names a file, under
//! its deliverable's folder (`fair_base::InDeliverable`), whether the row
//! is read or written. The engine refuses a row a worker states of a role
//! its layer's facts do not let it state, and takes each other unless the
//! layer refuses it. It resolves each hold once to the stages it is on, by
//! layer and by the deliverable its code lies in, and hands each hold to a
//! layer that tests holds by item one at a time.

#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]
#![deny(dead_code, unreachable_pub, unnameable_types)]

/// The deliverables a host works on, where whoever started it named some.
mod active;
/// A brief in two parts, its rendered form, and an appendix's name.
mod brief;
/// What a change's edit is: its id, what stands, a hand edit.
mod change;
/// Documentation lint deferral list and ephemeral relaxation helpers.
mod doc_lints;
pub mod engine;
/// Every error a layer or the contract's edge returns.
mod error;
/// The facts of a layer the engine asks.
mod facts;
/// What a layer finds and what a hold test gives.
mod found;
/// What a land reads, and a stage a land removes.
mod land;
/// The traits a layer implements.
mod layer;
/// A result as its layer judges it.
mod offered;
/// One deliverable at one revision, as a layer reads it.
mod over;
/// What a pass reads, and a batch it leaves.
mod pass;
/// The one path rule: paths and design parts narrowed by stated units' scope.
mod paths;
/// The kinds of rows, a row a layer notes, and the rows a position reads and writes.
mod rows;
/// The findings of a settle's check that deliverables show.
mod shown;
/// A layer's stage over one deliverable.
mod stage;
/// What a layer's worker hands back beside its workspace.
mod stated;
/// A kind of deliverable as its target declares it, and the target.
mod target;
/// What one task of a layer sees, and its steps.
mod task;
/// A layer's units as it states them.
mod units;
/// The words of a change's carrying and who tells them.
mod words;
/// What a position writes, by the moment it runs at.
mod writing;

pub use active::{Active, NoneNamed, Unnamed};
pub use brief::{Appendix, BriefText};
pub use change::{ChangeId, HandEdit, Stands, code_of};
pub use doc_lints::{
    DEFERRED_DOC_LINTS, RelaxedDocLints, relax_crate_doc_lints, relax_toml_doc_forbids,
};
pub use error::LayerError;
pub use facts::{DesignWork, LayerFacts, ResultWakes, RowRoles, Runs};
pub use found::{Departing, Unrealized};
pub use land::{Gone, LandFacts, LandKind, LandOver};
pub use layer::{
    AuditPolicy, Audits, CriticFinding, Decides, GapClass, Layer, ReadsEdits, RunsPrograms,
    RunsTasks, StageProgram,
};
pub use offered::Offered;
pub use offered::StatedRow;
pub use over::Over;
pub use pass::{Commit, History, PassFacts};
pub use paths::{PartitionConflict, PathClaim, check_path_partition};
pub use rows::TiesOf;
pub use rows::{Findings, Joins, Noted, RowAt, RowHead, RowKind, Seen, WrittenOver};
pub use shown::Found;
pub use stated::StatedCells;
pub use target::{
    AnyDerives, AnyKind, DeriveName, Derives, Indexer, IndexerName, Target, TargetKind,
};
pub use task::{
    ChangedFiles, Direction, Index, OrderFacts, Reads, Referrers, ShapeMoved, StepName, Steps,
    TaskFacts, TaskOver, TaskWhy, Token, Transform, UpstreamCheck, UpstreamFinding, UpstreamHints,
    UpstreamSummary, Writes, Written,
};
pub use units::{PartRead, StaleLine, Unit, UnitKey, Units};
pub use words::{LayerWords, PLAIN_PROSE_STYLE, Teller};
pub use writing::OpensRows;
pub use writing::{Accepting, AfterLanding, AtLanding, Deciding, Transforming, Writing};
