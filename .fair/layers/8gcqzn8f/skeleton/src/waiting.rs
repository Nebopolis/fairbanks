//! The rows and kept edits that wait for a commit of the job's own: rows a
//! follow, a call or a reviewer owes the open rows, closes of open rows, the
//! hand edits a follow kept that no layer carries back, each at the blob
//! the follow read, and the stamps of the ties table's rows: those a person's
//! agreement gives and those a settle found unstamped. Rows come to wait only through the engine's own values,
//! and a rows commit's land stops exactly the ones it carried from waiting.

use std::collections::BTreeMap;

use fair_base::{BlobId, NodeKey, RepoPath, ShortHash};
use serde::{Deserialize, Serialize};

use crate::job::RowsCarried;
use crate::same::SaysSame;
use crate::{Row, RowId, RowKinds, Rows};

/// A row the job owes the open rows, which only the engine makes: from a kind the host declared, or from a reviewer's report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowNote(pub(crate) Row);

/// The rows and kept edits that wait, as the state saves them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Waiting {
    rows: Vec<Row>,
    closes: BTreeMap<RowId, fair_base::SentWords>,
    kept: BTreeMap<RepoPath, Option<BlobId>>,
    /// Each node a person agreed its code carries as it stands, with the fold it was agreed at.
    #[serde(default)]
    agreed: BTreeMap<NodeKey, ShortHash>,
    /// The nodes a person's edits changed that say what they said.
    #[serde(default)]
    same: SaysSame,
    /// A settle found rows to stamp.
    #[serde(default)]
    stamps: bool,
}

impl Waiting {
    /// Nothing waits.
    pub(crate) fn is_empty(&self) -> bool {
        todo!()
    }

    /// Each node a person agreed its code carries as it stands, with the fold it was agreed at.
    pub(crate) fn agreed(&self) -> &BTreeMap<NodeKey, ShortHash> {
        todo!()
    }

    /// A person agreed the code of `node` carries it as it stands at `fold`.
    pub(crate) fn agree(&mut self, node: NodeKey, fold: ShortHash) {
        todo!()
    }

    /// The nodes a person's edits changed that say what they said.
    pub(crate) fn same(&self) -> &SaysSame {
        todo!()
    }

    /// A person's edit left the nodes of `same` saying what they said.
    pub(crate) fn says_same(&mut self, same: SaysSame) {
        todo!()
    }

    /// A settle found rows to stamp.
    pub(crate) fn stamp(&mut self) {
        todo!()
    }

    /// The rows that wait to open.
    pub(crate) fn rows(&self) -> Vec<Row> {
        todo!()
    }

    /// The kept edits that wait, each at the blob the follow read.
    pub(crate) fn kept(&self) -> &BTreeMap<RepoPath, Option<BlobId>> {
        todo!()
    }

    /// Adds `rows`; a later row of an id in place of an earlier.
    pub(crate) fn add(&mut self, rows: impl IntoIterator<Item = Row>) {
        todo!()
    }

    /// `rows`, the open rows of a tip, as what waits leaves them: each row that waits added by its kind in `kinds`, and each close that waits made; the rows it closed.
    pub(crate) fn leave(&self, rows: &mut Rows, kinds: &RowKinds) -> Vec<Row> {
        todo!()
    }

    /// Adds the rows of `notes`.
    pub(crate) fn note(&mut self, notes: Vec<RowNote>) {
        todo!()
    }

    /// Adds each close of `closes`.
    pub(crate) fn close(&mut self, closes: Vec<(RowId, fair_base::SentWords)>) {
        todo!()
    }

    /// Keeps the hand edit of `path` at `blob`, as the follow read it.
    pub(crate) fn keep(&mut self, path: RepoPath, blob: Option<BlobId>) {
        todo!()
    }

    /// The kept edits of `paths` no longer wait, since their files moved and the next follow reads them again.
    pub(crate) fn unkeep(&mut self, paths: &[RepoPath]) {
        todo!()
    }

    /// A rows commit that carried `carried` landed, or found nothing to write: each row, close and kept edit it carried stops waiting, unless it changed since.
    pub(crate) fn landed(&mut self, carried: &RowsCarried) {
        todo!()
    }

    /// What a rows commit carries of what waits now.
    pub(crate) fn carried(&self) -> RowsCarried {
        todo!()
    }
}
