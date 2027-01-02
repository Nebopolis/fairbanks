//! The rows and kept edits that wait for a commit of the job's own: rows a
//! follow, a call or a reviewer owes the open rows, closes of open rows, the
//! hand edits a follow kept that no layer carries back, each at the blob
//! the follow read, and the stamps of the ties table's rows: those a person's
//! agreement gives and those a settle found unstamped. Rows come to wait only through the engine's own values,
//! and a rows commit's land stops exactly the ones it carried from waiting.

use std::collections::{BTreeMap, BTreeSet};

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
    /// The left-out rows whose edit the follow read and which asks nothing of it.
    #[serde(default)]
    taken: BTreeSet<RowId>,
    kept: BTreeMap<RepoPath, Option<BlobId>>,
    /// Each node a person agreed its code carries as it stands, with the fold it was agreed at.
    #[serde(default)]
    agreed: BTreeMap<NodeKey, ShortHash>,
    /// The nodes a person's edits changed that say what they said.
    #[serde(default)]
    same: SaysSame,
    /// A rows commit is due though no row waits: a settle found rows to stamp, or somebody built on the design, so what its check found is read again.
    #[serde(default)]
    stamps: bool,
}

impl Waiting {
    /// Nothing waits.
    pub(crate) fn is_empty(&self) -> bool {
        self.rows.is_empty()
            && self.closes.is_empty()
            && self.taken.is_empty()
            && self.kept.is_empty()
            && self.agreed.is_empty()
            && self.same.is_empty()
            && !self.stamps
    }

    /// Each node a person agreed its code carries as it stands, with the fold it was agreed at.
    pub(crate) fn agreed(&self) -> &BTreeMap<NodeKey, ShortHash> {
        &self.agreed
    }

    /// A person agreed the code of `node` carries it as it stands at `fold`.
    pub(crate) fn agree(&mut self, node: NodeKey, fold: ShortHash) {
        self.agreed.insert(node, fold);
    }

    /// The nodes a person's edits changed that say what they said.
    pub(crate) fn same(&self) -> &SaysSame {
        &self.same
    }

    /// A person's edit left the nodes of `same` saying what they said.
    pub(crate) fn says_same(&mut self, same: SaysSame) {
        self.same.then(same);
    }

    /// A rows commit is due, which stamps rows and reads those of a recheck again.
    pub(crate) fn stamp(&mut self) {
        self.stamps = true;
    }

    /// The rows that wait to open.
    pub(crate) fn rows(&self) -> Vec<Row> {
        self.rows.clone()
    }

    /// The kept edits that wait, each at the blob the follow read.
    pub(crate) fn kept(&self) -> &BTreeMap<RepoPath, Option<BlobId>> {
        &self.kept
    }

    /// Adds each of `rows` that does not wait already; a later row of an id in place of an earlier, but for one that an earlier row covers.
    pub(crate) fn add(&mut self, rows: impl IntoIterator<Item = Row>) {
        for row in rows {
            if !self
                .rows
                .iter()
                .any(|waits| *waits == row || waits.covers(&row))
            {
                self.rows.retain(|waits| waits.id() != row.id());
                self.rows.push(row);
            }
        }
    }

    /// `rows`, the open rows of a tip, as what waits leaves them: each row that waits added by its kind in `kinds`, and each close that waits made; the rows it closed.
    pub(crate) fn leave(&self, rows: &mut Rows, kinds: &RowKinds) -> Vec<Row> {
        for row in &self.rows {
            rows.add(row.clone(), kinds);
        }
        let mut closed = rows.close(&self.closes);
        closed.extend(rows.take(&self.taken));
        closed
    }

    /// Adds the rows of `notes`.
    pub(crate) fn note(&mut self, notes: Vec<RowNote>) {
        self.add(notes.into_iter().map(|RowNote(row)| row));
    }

    /// Adds each close of `closes`.
    pub(crate) fn close(&mut self, closes: Vec<(RowId, fair_base::SentWords)>) {
        self.closes.extend(closes);
    }

    /// Takes the left-out rows `rows` off the open ones, since this host read their edit.
    pub(crate) fn take(&mut self, rows: impl IntoIterator<Item = RowId>) {
        self.taken.extend(rows);
    }

    /// Keeps the hand edit of `path` at `blob`, as the follow read it.
    pub(crate) fn keep(&mut self, path: RepoPath, blob: Option<BlobId>) {
        self.kept.insert(path, blob);
    }

    /// The kept edits of `paths` no longer wait, since their files moved and the next follow reads them again.
    pub(crate) fn unkeep(&mut self, paths: &[RepoPath]) {
        self.kept.retain(|path, _| !paths.contains(path));
    }

    /// A rows commit that carried `carried` landed, or found nothing to write: each row, close and kept edit it carried stops waiting, unless it changed since.
    pub(crate) fn landed(&mut self, carried: &RowsCarried) {
        self.rows.retain(|row| !carried.rows.contains(row));
        self.closes.retain(|key, _| !carried.closes.contains(key));
        self.taken.retain(|key| !carried.closes.contains(key));
        self.kept.retain(|path, _| !carried.kept.contains(path));
        self.agreed.retain(|node, _| !carried.agreed.contains(node));
        self.same.landed(&carried.same);
        self.stamps &= !carried.stamped;
    }

    /// What a rows commit carries of what waits now.
    pub(crate) fn carried(&self) -> RowsCarried {
        RowsCarried {
            rows: self.rows.clone(),
            closes: (self.closes.keys().chain(&self.taken)).cloned().collect(),
            kept: self.kept.keys().cloned().collect(),
            agreed: self.agreed.keys().copied().collect(),
            same: self.same.clone(),
            stamped: self.stamps,
        }
    }
}
