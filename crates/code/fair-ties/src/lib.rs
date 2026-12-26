//! A ties table that links a `.fair` design to its code and pages.
//!
//! A [`TiesTable`] holds the rows of one ties file. Each row is a [`Tie`] that links a design node to a code file or item, a page heading, a verifying file, or no code. A row with no node records an untied code item. Tables parse from and print to text form. [`TiesTable::merged`] performs a three-way merge over a common base and returns a [`TiesMerged`] result, wrapping conflicts in a [`TiesMeeting`].
//!
//! [`TiedParts`] gathers one revision's table, design, and code. [`TiesEditing`] edits a table over one revision by adding and removing rows, moving rows to new code, restamping rows, and updating page headings. [`TiesAt`] resolves a table against one revision and reports findings for unread lines and missing or unreadable targets.
//!
//! A [`ConfirmedTable`] holds, beside the ties table, the hash each tied item had when someone last confirmed its tie.
//!
//! [`CommitSpan`] pairs two revisions of a commit with its renames and changed files. [`CommitSpan::follow`] returns [`Moves`], listing rows that moved and rows with no clear destination. Callers apply those moves through [`TiesEditing`]. The crate performs no I/O. [`codes`] declares its finding codes.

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
