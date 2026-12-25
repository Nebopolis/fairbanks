//! Frozen test sources recorded at placement (before bodies run) and line diffs against their
//! current text, so a test weakened before its first accepted commit is always visible.

use std::collections::BTreeMap;
use std::fmt::{self, Write as _};
use std::path::PathBuf;

use fair_base::Digest;
use fair_form::{Format, Print, Printer, Raw};

use crate::table::{escape, unescape};
use crate::{TestId, TestTarget, Unrecorded};

/// The version header of `placed.tsv`.
const HEADER: &str = "# fair-placed 1";
/// The column comment written below the header.
const COLUMNS: &str = "# crate\ttarget\ttest\tdigest\tsource";
/// Context lines included around each hunk in a placement diff.
const DIFF_CONTEXT: usize = 3;

/// One test's frozen source as it stood when first placed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacedEntry {
    digest: Digest,
    source: String,
}

impl PlacedEntry {
    /// Digest of the frozen placed source.
    #[must_use]
    pub fn digest(&self) -> Digest {
        todo!()
    }

    /// Exact Rust source of the test item when placed.
    #[must_use]
    pub fn source(&self) -> &str {
        todo!()
    }
}

/// The change between a test's frozen source at placement and its current source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacedDiff {
    /// The test compared.
    pub test: TestId,
    /// Digest of the frozen placed source.
    pub placed_digest: Digest,
    /// Digest of the current source.
    pub current_digest: Digest,
    /// Unified diff from placed to current, or `None` when unchanged.
    pub diff: Option<String>,
}

impl PlacedDiff {
    /// Whether the test's current source differs from its placed form.
    #[must_use]
    pub fn changed(&self) -> bool {
        todo!()
    }
}

impl fmt::Display for PlacedDiff {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

/// Frozen test sources captured at placement (`placed.tsv`), keyed by [`TestId`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PlacedSnapshots {
    entries: BTreeMap<TestId, PlacedEntry>,
}

impl PlacedSnapshots {
    /// Freezes `source` for `test` if no snapshot is recorded yet, returning the stored digest.
    ///
    /// An already-frozen test keeps its original placed source so later edits cannot overwrite the
    /// baseline.
    pub fn freeze(&mut self, test: TestId, source: String) -> Digest {
        todo!()
    }

    /// The frozen snapshot of `test`, if recorded.
    #[must_use]
    pub fn get(&self, test: &TestId) -> Option<&PlacedEntry> {
        todo!()
    }

    /// Every frozen test and its entry, in deterministic order.
    pub fn iter(&self) -> impl Iterator<Item = (&TestId, &PlacedEntry)> {
        todo!()
    }

    /// Whether no snapshots are recorded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        todo!()
    }

    /// Compares `current` against the frozen placed snapshot of `test`, or `None` if `test` has
    /// no placed snapshot.
    #[must_use]
    pub fn diff(&self, test: &TestId, current: &str) -> Option<PlacedDiff> {
        todo!()
    }
}

/// Computes the placement diff between `placed` and `current` for `test`.
#[must_use]
pub fn diff_placed(test: &TestId, placed: &str, current: &str) -> PlacedDiff {
    todo!()
}

fn diff_with_digest(
    test: &TestId,
    placed_digest: Digest,
    placed: &str,
    current: &str,
) -> PlacedDiff {
    todo!()
}

impl Format for PlacedSnapshots {
    type Fault = Unrecorded;

    fn read(raw: Raw<'_>) -> Result<PlacedSnapshots, Unrecorded> {
        todo!()
    }
}

impl Print for PlacedSnapshots {
    fn print(&self, out: &mut Printer<'_>) -> std::io::Result<()> {
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use fair_form::{Format as _, Printout};

    use super::{PlacedSnapshots, diff_placed};
    use crate::{TestId, TestTarget};

    fn sample_id(name: &str) -> TestId {
        todo!()
    }

    #[test]
    fn freeze_keeps_first_placed_source_and_round_trips_through_table() {
        todo!()
    }

    #[test]
    fn a_record_cut_to_nothing_is_no_record_of_no_tests() {
        todo!()
    }

    #[test]
    fn diff_placed_reports_unchanged_and_handles_trailing_newline_only_change() {
        todo!()
    }

    #[test]
    fn corrupted_digest_and_bad_header_report_placed_tsv() {
        todo!()
    }
}
