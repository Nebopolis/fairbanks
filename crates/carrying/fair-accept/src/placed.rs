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
        self.digest
    }

    /// Exact Rust source of the test item when placed.
    #[must_use]
    pub fn source(&self) -> &str {
        &self.source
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
        self.diff.is_some()
    }
}

impl fmt::Display for PlacedDiff {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.diff {
            None => write!(
                f,
                "`{}` ({}): unchanged since placement ({})",
                self.test.name, self.test.target, self.placed_digest
            ),
            Some(diff) => write!(
                f,
                "`{}` ({}): changed since placement ({} -> {})\n{diff}",
                self.test.name, self.test.target, self.placed_digest, self.current_digest
            ),
        }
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
        let entry = self.entries.entry(test).or_insert_with(|| PlacedEntry {
            digest: Digest::of(source.as_bytes()),
            source,
        });
        entry.digest
    }

    /// The frozen snapshot of `test`, if recorded.
    #[must_use]
    pub fn get(&self, test: &TestId) -> Option<&PlacedEntry> {
        self.entries.get(test)
    }

    /// Every frozen test and its entry, in deterministic order.
    pub fn iter(&self) -> impl Iterator<Item = (&TestId, &PlacedEntry)> {
        self.entries.iter()
    }

    /// Whether no snapshots are recorded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Compares `current` against the frozen placed snapshot of `test`, or `None` if `test` has
    /// no placed snapshot.
    #[must_use]
    pub fn diff(&self, test: &TestId, current: &str) -> Option<PlacedDiff> {
        let entry = self.entries.get(test)?;
        Some(diff_with_digest(test, entry.digest, &entry.source, current))
    }
}

/// Computes the placement diff between `placed` and `current` for `test`.
#[must_use]
pub fn diff_placed(test: &TestId, placed: &str, current: &str) -> PlacedDiff {
    diff_with_digest(test, Digest::of(placed.as_bytes()), placed, current)
}

fn diff_with_digest(
    test: &TestId,
    placed_digest: Digest,
    placed: &str,
    current: &str,
) -> PlacedDiff {
    let current_digest = Digest::of(current.as_bytes());
    let diff = if placed == current {
        None
    } else {
        let old_label = format!("placed/{}", test.name);
        let new_label = format!("current/{}", test.name);
        Some(
            similar::TextDiff::from_lines(placed, current)
                .unified_diff()
                .context_radius(DIFF_CONTEXT)
                .header(&old_label, &new_label)
                .to_string(),
        )
    };
    PlacedDiff {
        test: test.clone(),
        placed_digest,
        current_digest,
        diff,
    }
}

impl Format for PlacedSnapshots {
    type Fault = Unrecorded;

    fn read(raw: Raw<'_>) -> Result<PlacedSnapshots, Unrecorded> {
        let mut snapshots = PlacedSnapshots::default();
        let body = raw
            .text()
            .map_err(|fault| Unrecorded::for_file("placed.tsv", 0, fault.to_string()))?;
        if body.is_empty() {
            let why = format!("empty file; expected `{HEADER}`");
            return Err(Unrecorded::for_file("placed.tsv", 0, why));
        }
        for (at, line) in body.lines().enumerate() {
            let fault = |why: String| Unrecorded::for_file("placed.tsv", at + 1, why);
            if at == 0 {
                if line != HEADER {
                    return Err(fault(format!("the first line is not `{HEADER}`")));
                }
                continue;
            }
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let cells: Vec<&str> = line.split('\t').collect();
            let [krate, target, name, digest, source] = cells[..] else {
                return Err(fault(format!("{} cells, not 5", cells.len())));
            };
            let test = TestId {
                krate: PathBuf::from(unescape(krate).map_err(fault)?),
                target: unescape(target)
                    .map_err(fault)?
                    .parse::<TestTarget>()
                    .map_err(|err| fault(err.to_string()))?,
                name: unescape(name).map_err(fault)?,
            };
            let expected = digest
                .parse::<Digest>()
                .map_err(|err| fault(err.to_string()))?;
            let source = unescape(source).map_err(fault)?;
            let actual = Digest::of(source.as_bytes());
            if actual != expected {
                return Err(fault(format!(
                    "placed snapshot digest `{expected}` does not match source `{actual}`"
                )));
            }
            if snapshots.entries.contains_key(&test) {
                return Err(fault(format!(
                    "duplicate placed snapshot for `{}`",
                    test.name
                )));
            }
            snapshots.entries.insert(
                test,
                PlacedEntry {
                    digest: actual,
                    source,
                },
            );
        }
        Ok(snapshots)
    }
}

impl Print for PlacedSnapshots {
    fn print(&self, out: &mut Printer<'_>) -> std::io::Result<()> {
        let mut text = String::new();
        let _ = writeln!(text, "{HEADER}");
        let _ = writeln!(text, "{COLUMNS}");
        for (test, entry) in &self.entries {
            let _ = writeln!(
                text,
                "{}\t{}\t{}\t{}\t{}",
                escape(&test.krate.display().to_string()),
                escape(&test.target.to_string()),
                escape(&test.name),
                entry.digest,
                escape(&entry.source),
            );
        }
        out.text(&text);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use fair_form::{Format as _, Printout};

    use super::{PlacedSnapshots, diff_placed};
    use crate::{TestId, TestTarget};

    fn sample_id(name: &str) -> TestId {
        TestId {
            krate: PathBuf::from("crates/facts/fair-facts"),
            target: TestTarget::Test("behavior".to_owned()),
            name: name.to_owned(),
        }
    }

    #[test]
    fn freeze_keeps_first_placed_source_and_round_trips_through_table() {
        let id = sample_id("checks_header");
        let original = "#[test]\nfn checks_header() {\n    assert_eq!(1, 1);\n}\n";
        let weakened = "#[test]\nfn checks_header() {\n    assert!(true);\n}\n";

        let mut placed = PlacedSnapshots::default();
        let d1 = placed.freeze(id.clone(), original.to_owned());
        let d2 = placed.freeze(id.clone(), weakened.to_owned());
        assert_eq!(d1, d2);
        let entry = placed.get(&id).expect("entry exists");
        assert_eq!(entry.digest(), d1);
        assert_eq!(entry.source(), original);

        let printed = Printout::of(&placed).expect("prints placed snapshots");
        let mut bytes = Vec::new();
        printed.write_to(&mut bytes).expect("writes bytes");
        let decoded = PlacedSnapshots::read_bytes(&bytes).expect("reads placed snapshots");
        assert_eq!(decoded, placed);

        let unchanged = decoded.diff(&id, original).expect("snapshot exists");
        assert!(!unchanged.changed());
        assert!(unchanged.diff.is_none());

        let changed = decoded.diff(&id, weakened).expect("snapshot exists");
        assert!(changed.changed());
        let diff_text = changed.diff.as_deref().expect("unified diff present");
        assert!(diff_text.contains("-    assert_eq!(1, 1);"), "{diff_text}");
        assert!(diff_text.contains("+    assert!(true);"), "{diff_text}");
    }

    #[test]
    fn a_record_cut_to_nothing_is_no_record_of_no_tests() {
        let of_none = Printout::of(&PlacedSnapshots::default()).expect("prints no snapshots");
        let mut bytes = Vec::new();
        of_none.write_to(&mut bytes).expect("writes bytes");
        let read = PlacedSnapshots::read_bytes(&bytes).expect("reads no snapshots");
        assert!(read.is_empty());

        assert!(PlacedSnapshots::read_bytes(b"").is_err());
    }

    #[test]
    fn diff_placed_reports_unchanged_and_handles_trailing_newline_only_change() {
        let id = sample_id("exact");
        let with_newline = "#[test]\nfn exact() {}\n";
        let without_newline = "#[test]\nfn exact() {}";

        let same = diff_placed(&id, with_newline, with_newline);
        assert!(!same.changed());
        assert_eq!(same.placed_digest, same.current_digest);

        let nl = diff_placed(&id, with_newline, without_newline);
        assert!(nl.changed());
        let diff_text = nl.diff.as_deref().expect("hunk for trailing newline");
        assert!(diff_text.contains("@@"), "{diff_text}");
        assert!(
            diff_text.contains("No newline at end of file"),
            "{diff_text}"
        );
    }

    #[test]
    fn corrupted_digest_and_bad_header_report_placed_tsv() {
        let id = sample_id("tampered");
        let mut placed = PlacedSnapshots::default();
        placed.freeze(id, "#[test]\nfn tampered() {}\n".to_owned());
        let printed = Printout::of(&placed).expect("prints");
        let mut bytes = Vec::new();
        printed.write_to(&mut bytes).expect("writes");
        let fair_form::Whole(text) = fair_form::Whole::read_bytes(&bytes).expect("utf8");
        let text = text.replace("tampered()", "changed()");
        let err = PlacedSnapshots::read_bytes(text.as_bytes()).expect_err("rejects mismatch");
        assert!(err.why.contains("does not match source"), "{err}");
        let rendered = err.to_string();
        assert!(rendered.contains("placed.tsv"), "{rendered}");
        assert!(!rendered.contains("table.tsv"), "{rendered}");

        let header_err = PlacedSnapshots::read_bytes(b"# wrong\n").expect_err("rejects bad header");
        assert!(
            header_err.to_string().contains("placed.tsv"),
            "{header_err}"
        );
    }
}
