//! Reads, resolves, merges and edits the ties table, which links design nodes to code, tests, page headings and verifying files.
//!
//! A [`TiesTable`] is the parsed file, and each of its rows holds a [`Tie`]. The crate does no I/O of its own: the caller supplies the file's bytes and, through [`TiedParts`], the code and design of one revision.
//!
//! [`TiesAt`] resolves a table against those parts and reports which targets are gone or lag behind their node. [`TiesEditing`] changes rows and yields a [`TiesEdit`].
//!
//! [`CommitSpan`] finds where tied code went between two revisions, and [`TiesEditing::move_rows`] applies the result. [`TiesTable::merged`] merges two versions of a table. A [`ConfirmedTable`] records the nodes and items that someone compared.
//!
//! ```text
//! file bytes ──> TiesTable ──┬──> TiesAt       (resolve at a revision)
//!                            ├──> TiesEditing  (change rows)
//!                            └──> merged       (merge with another version)
//! ```
//!
//! # Examples
//!
//! ```
//! use fair_form::Format as _;
//! use fair_ties::{TieRows as _, TiesTable};
//!
//! let text = "# fair-ties 2\naaaaaaa1\tbbbbbbb1:src/lib.rs\trun\tcarries\thost\n";
//! let table = TiesTable::read_bytes(text.as_bytes())?.whole()?;
//!
//! assert_eq!(table.rows().count(), 1);
//! # Ok::<(), fair_ties::Unresolved>(())
//! ```

#![forbid(unsafe_code, clippy::disallowed_methods, clippy::disallowed_types)]
#![deny(dead_code, unreachable_pub, unnameable_types)]

mod at;
pub mod codes;
mod confirmed;
mod declared;
mod follow;
mod resolve;
mod role;
mod tie;
mod ties;

pub use at::{CodeAt, CodeDeliverable, DocPlace, FileAt};
pub use confirmed::{ConfirmedTable, TiedItem};
pub use declared::{CodeFacts, Fallen, TiedParts, Unresolved};
pub use follow::{CommitSpan, Moves};
pub use resolve::{ResolvedRow, TiesAt};
pub use role::{CodeRole, Place, TieRole};
pub use tie::{Link, LinkFault, Recorder, Stamp, TestReason, Tie, TieRows, UnreadNames};
pub use ties::{
    MarkedTable, MergeSide, TestTieCounts, TiesEdit, TiesEditing, TiesMeeting, TiesMerged,
    TiesTable,
};
