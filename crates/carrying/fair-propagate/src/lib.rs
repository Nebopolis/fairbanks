//! Propagation: the kinds of deliverable in use and their layers, each
//! stage's work over each deliverable of its kind, which units are clean and
//! which dirty against the carry record, and the two shared files under
//! the shared folder, whose names it owns: the carry record, `.fair/carry`, and the
//! open rows, `.fair/findings`. A layer's state is kept by its stage, one
//! deliverable at one layer, and the record keeps which stage wrote each
//! output, so a stage whose deliverable the design lost can be removed. A
//! stage's [`Work`] is the engine's: [`Work::at`] and [`Works::of`] make it
//! over a revision the layer contract's engine face reads, from the units
//! its layer states, with the stage's top, each part's digest and each
//! unit's inputs by one rule, and keep their own record of each unit
//! ([`WorkUnit`]); rows reach its units by one rule, [`Work::rows_of`]. The
//! kinds of rows in use are the engine's own ([`kinds`]), those the kinds in
//! use declare, and those the host raises, each declared by its owner.

#![forbid(clippy::disallowed_types)]
#![deny(dead_code, unreachable_pub, unnameable_types)]

/// Every error fair-propagate returns.
mod error;
/// The kinds of deliverable in use, their layers and the kinds of rows.
mod layers;
/// The carry record.
mod record;
/// The open rows and their kinds.
mod rows;
/// A stage's tree's keys.
mod stage;
/// A stage's work, and the one rule rows reach its units by.
mod work;
/// Each stage's work over a project, and what is stale.
mod works;

pub use error::PropagateError;
pub(crate) use error::{PropagateFailed, RecordFault};
pub use layers::Layers;
pub use record::CarriedOutput;
pub use record::{CarryRecord, LayerUnit, engine_files};
pub use rows::{
    Row, RowCounts, RowId, RowKinds, Rows, RowsPage, RowsRead, UnreadRow, kinds, row_of_noted,
};

pub use stage::TreeKey;
pub use work::{RoutedRows, RowUse, Work, WorkUnit};
pub use works::{Edited, Scope, UnrealizedUnits, Unscoped, Works};
