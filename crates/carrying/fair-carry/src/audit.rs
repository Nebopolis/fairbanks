//! Automatic post-carry adversarial critic finding extraction and finding-scoped cross-tile
//! consolidator clustering.
//!
//! When a read-only adversarial critic emits blocking findings, this module:
//! 1. Resolves each finding's primary place and explicit file targets. Only older findings
//!    without recorded targets infer additional paths from prose.
//! 2. Filters paths strictly through the owning layer's `Audits::consolidator_path` predicate so
//!    consolidator write grants never escape the deliverable's editable source/test files.
//! 3. Partitions routable findings into disjoint/bounded file clusters via deterministic
//!    union-find (merging overlapping file sets up to [`MAX_CLUSTER_FILES`] files, and ordering
//!    any remaining overlapping clusters sequentially via `wait_on` edges so concurrent
//!    consolidators never share a file).

use std::collections::{BTreeMap, BTreeSet};

use fair_base::RepoPath;
use fair_layer::CriticFinding;
use fair_layer::engine::StageKey;
use fair_propagate::RowId;
use fair_schedule::ConsolidatorCluster;
use serde::{Deserialize, Serialize};

/// Maximum number of editable files merged into one finding-scoped consolidator cluster when
/// combining separate overlapping critic findings.
pub(crate) const MAX_CLUSTER_FILES: usize = 6;

/// Maximum number of post-carry audit cycles started for one stage within a single change,
/// bounding re-audits after post-audit `Plan::grow` wakes.
pub(crate) const MAX_AUDIT_CYCLES: u32 = 3;

/// Per-stage progress of the automatic post-carry adversarial critic + consolidator cycle within
/// a running change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum AuditProgress {
    /// Read-only adversarial critic round `pass` (1-indexed) is open.
    Critic {
        /// 1-indexed critic round (1 = initial, 2 = after consolidator pass 1, 3 = after pass 2).
        pass: u32,
        /// Number of consolidator passes already completed before this critic round.
        consolidator_passes: u32,
    },
    /// Finding-scoped consolidator pass `pass` (`1..=AuditPolicy::max_consolidator_passes`) is open.
    Consolidating {
        /// Consolidator pass number.
        pass: u32,
    },
    /// Audit cycle finished (clean verdict, unroutable-only findings, final pass with
    /// `AuditPolicy::verifies_after == false`, or capped at `AuditPolicy::max_consolidator_passes`).
    Done,
}

/// What a task's judgement decided for the running change's automatic audit state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum AuditOutcome {
    /// No audit transition.
    #[default]
    None,
    /// A forward-carry task on an `Audits`-enabled stage accepted, marking the stage eligible for
    /// post-carry adversarial auditing once every task of that stage closes.
    Candidate(StageKey),
    /// A critic round completed cleanly (zero blocking findings), hit the layer's
    /// `AuditPolicy` consolidator cap, or emitted only findings naming no editable deliverable file.
    CriticDone(StageKey),
    /// A critic round emitted blocking findings routed into bounded consolidator clusters.
    SpawnConsolidators {
        /// Audited stage owning the deliverable.
        stage: StageKey,
        /// Consolidator pass number (`1..=AuditPolicy::max_consolidator_passes`).
        next_pass: u32,
        /// Disjoint/bounded consolidator clusters to schedule.
        clusters: Vec<ConsolidatorCluster>,
        /// Critic finding row ids consumed into consolidator briefs (removed from open rows so
        /// resolved findings do not linger on land).
        consumed_rows: Vec<RowId>,
    },
}

/// Scans whitespace-delimited tokens in `text` for file paths (stripping surrounding punctuation
/// and optional `:line[:col]` suffixes).
pub(crate) fn collect_path_tokens(text: &str, out: &mut BTreeSet<RepoPath>) {
    for raw in text.split_whitespace() {
        let trimmed = raw
            .trim_start_matches(|ch: char| {
                matches!(
                    ch,
                    '`' | '\'' | '"' | '(' | ')' | '[' | ']' | '{' | '}' | '<' | '>' | ',' | ';'
                )
            })
            .trim_end_matches(|ch: char| {
                matches!(
                    ch,
                    '`' | '\''
                        | '"'
                        | '('
                        | ')'
                        | '['
                        | ']'
                        | '{'
                        | '}'
                        | '<'
                        | '>'
                        | ','
                        | ';'
                        | '.'
                        | ':'
                )
            });
        let cleaned = strip_line_col_suffix(trimmed);
        let cleaned = cleaned.strip_prefix("./").unwrap_or(cleaned);
        let is_root_known = cleaned == "Cargo.toml"
            || cleaned
                .rsplit_once('.')
                .is_some_and(|(stem, ext)| !stem.is_empty() && ext.eq_ignore_ascii_case("md"));
        if cleaned.is_empty() || (!cleaned.contains('/') && !is_root_known) {
            continue;
        }
        if let Ok(path) = cleaned.parse::<RepoPath>() {
            out.insert(path);
        }
    }
}

/// Strips a trailing `:line` or `:line:col` suffix from a path token when all stripped segments
/// are ASCII digits.
fn strip_line_col_suffix(token: &str) -> &str {
    let mut current = token;
    for _ in 0..2 {
        let Some((prefix, tail)) = current.rsplit_once(':') else {
            break;
        };
        if !tail.is_empty() && tail.bytes().all(|b| b.is_ascii_digit()) {
            current = prefix;
        } else {
            break;
        }
    }
    current
}

/// Deterministic union-find over finding indices, tracking each component's file set so merging
/// stays bounded by [`MAX_CLUSTER_FILES`].
struct DisjointClusters {
    parent: Vec<usize>,
    files: Vec<BTreeSet<RepoPath>>,
}

impl DisjointClusters {
    fn new(file_sets: Vec<BTreeSet<RepoPath>>) -> Self {
        let n = file_sets.len();
        Self {
            parent: (0..n).collect(),
            files: file_sets,
        }
    }

    fn find(&mut self, mut x: usize) -> usize {
        while self.parent[x] != x {
            let p = self.parent[x];
            self.parent[x] = self.parent[p];
            x = p;
        }
        x
    }

    /// Merges the components of `a` and `b` when they are distinct and their combined unique file
    /// count stays within [`MAX_CLUSTER_FILES`].
    fn try_union(&mut self, a: usize, b: usize) {
        let ra = self.find(a);
        let rb = self.find(b);
        if ra == rb {
            return;
        }
        let (lo, hi) = if ra < rb { (ra, rb) } else { (rb, ra) };
        let overlap = self.files[lo].intersection(&self.files[hi]).count();
        let combined = self.files[lo].len() + self.files[hi].len() - overlap;
        if combined > MAX_CLUSTER_FILES {
            return;
        }
        let moved = std::mem::take(&mut self.files[hi]);
        self.files[lo].extend(moved);
        self.parent[hi] = lo;
    }
}

struct RawCluster {
    files: BTreeSet<RepoPath>,
    findings: Vec<CriticFinding>,
    split_tag: Option<(usize, usize)>,
}

/// Merges overlapping bounded findings (`<= MAX_CLUSTER_FILES` files each) via union-find into
/// raw clusters while keeping every merged cluster within [`MAX_CLUSTER_FILES`].
fn merge_regular_findings(regular: Vec<CriticFinding>) -> Vec<RawCluster> {
    let file_sets: Vec<BTreeSet<RepoPath>> = regular
        .iter()
        .map(|finding| finding.files.iter().cloned().collect())
        .collect();
    let mut uf = DisjointClusters::new(file_sets);

    let mut by_file: BTreeMap<RepoPath, Vec<usize>> = BTreeMap::new();
    for (idx, finding) in regular.iter().enumerate() {
        for path in &finding.files {
            by_file.entry(path.clone()).or_default().push(idx);
        }
    }
    for indices in by_file.values() {
        for pair in indices.windows(2) {
            uf.try_union(pair[0], pair[1]);
        }
    }

    let mut grouped: BTreeMap<usize, (BTreeSet<RepoPath>, Vec<CriticFinding>)> = BTreeMap::new();
    for (idx, finding) in regular.into_iter().enumerate() {
        let root = uf.find(idx);
        let entry = grouped.entry(root).or_default();
        entry.0.extend(finding.files.iter().cloned());
        entry.1.push(finding);
    }

    grouped
        .into_values()
        .map(|(files, findings)| RawCluster {
            files,
            findings,
            split_tag: None,
        })
        .collect()
}

/// Partitions routable critic findings into deterministic disjoint/bounded consolidator clusters.
///
/// Any individual finding naming more than [`MAX_CLUSTER_FILES`] files is split into deterministic
/// sorted chunks of at most [`MAX_CLUSTER_FILES`] files chained sequentially via `wait_on` edges.
/// Smaller overlapping findings whose merged file set fits within [`MAX_CLUSTER_FILES`] are merged
/// via union-find into a single cluster. If two overlapping clusters cannot merge without
/// exceeding [`MAX_CLUSTER_FILES`], they stay separate and the later cluster waits on the earlier
/// one so concurrent consolidators never edit the same file simultaneously.
///
/// Returns `(clusters, consumed_row_ids)` in deterministic order.
pub(crate) fn cluster_findings(
    entries: Vec<(RowId, CriticFinding)>,
) -> (Vec<ConsolidatorCluster>, Vec<RowId>) {
    if entries.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let mut consumed = Vec::with_capacity(entries.len());
    let mut seen_rows = BTreeSet::new();
    let mut regular: Vec<CriticFinding> = Vec::new();
    let mut raw_clusters: Vec<RawCluster> = Vec::new();

    for (origin_idx, (row_id, mut finding)) in entries.into_iter().enumerate() {
        finding.files.sort();
        finding.files.dedup();
        if finding.files.is_empty() {
            continue;
        }
        if seen_rows.insert(row_id.clone()) {
            consumed.push(row_id);
        }
        if finding.files.len() > MAX_CLUSTER_FILES {
            for (chunk_idx, chunk) in finding.files.chunks(MAX_CLUSTER_FILES).enumerate() {
                raw_clusters.push(RawCluster {
                    files: chunk.iter().cloned().collect(),
                    findings: vec![CriticFinding {
                        files: chunk.to_vec(),
                        text: finding.text.clone(),
                        suggested: finding.suggested.clone(),
                    }],
                    split_tag: Some((origin_idx, chunk_idx)),
                });
            }
        } else {
            regular.push(finding);
        }
    }

    raw_clusters.extend(merge_regular_findings(regular));
    raw_clusters.sort_by(|a, b| {
        a.files
            .cmp(&b.files)
            .then_with(|| a.split_tag.cmp(&b.split_tag))
    });

    let mut clusters: Vec<ConsolidatorCluster> = Vec::with_capacity(raw_clusters.len());
    let mut seen_sets: Vec<BTreeSet<RepoPath>> = Vec::with_capacity(raw_clusters.len());
    let mut split_positions: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for (cluster_idx, raw) in raw_clusters.into_iter().enumerate() {
        let RawCluster {
            files: file_set,
            findings,
            split_tag,
        } = raw;
        let mut wait_on = Vec::new();
        for (prev_idx, prev_files) in seen_sets.iter().enumerate() {
            if !prev_files.is_disjoint(&file_set) {
                wait_on.push(prev_idx);
            }
        }
        if let Some((origin_idx, chunk_idx)) = split_tag {
            if let Some(prev_chunk) = chunk_idx.checked_sub(1)
                && let Some(&prev_idx) = split_positions.get(&(origin_idx, prev_chunk))
                && !wait_on.contains(&prev_idx)
            {
                wait_on.push(prev_idx);
            }
            split_positions.insert((origin_idx, chunk_idx), cluster_idx);
        }
        wait_on.sort_unstable();
        wait_on.dedup();
        let files: Vec<RepoPath> = file_set.iter().cloned().collect();
        seen_sets.push(file_set);
        clusters.push(ConsolidatorCluster {
            files,
            findings,
            wait_on,
        });
    }

    (clusters, consumed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(s: &str) -> RepoPath {
        s.parse().expect("valid repo path")
    }

    fn row_id(s: &str) -> RowId {
        fair_propagate::row_of_noted(&fair_layer::Noted::new(
            &fair_propagate::kinds::REPORTED,
            fair_layer::RowAt::Path(path(s)),
            fair_base::FindingKind::from(fair_base::ReportKind::CONCRETE_EDIT_NEEDED),
            fair_base::said!(s),
        ))
        .id()
    }

    fn finding(files: &[&str], label: &str) -> (RowId, CriticFinding) {
        let mut sorted: Vec<RepoPath> = files.iter().map(|s| path(s)).collect();
        sorted.sort();
        sorted.dedup();
        (
            row_id(files[0]),
            CriticFinding {
                files: sorted,
                text: fair_base::said!(label),
                suggested: fair_base::said!(""),
            },
        )
    }

    #[test]
    fn disjoint_findings_form_independent_parallel_clusters() {
        let (clusters, consumed) = cluster_findings(vec![
            finding(&["pkg/src/a.rs", "pkg/src/b.rs"], "ab issue"),
            finding(&["pkg/src/x.rs", "pkg/src/y.rs"], "xy issue"),
        ]);
        assert_eq!(consumed.len(), 2);
        assert_eq!(clusters.len(), 2);
        assert_eq!(
            clusters[0].files,
            vec![path("pkg/src/a.rs"), path("pkg/src/b.rs")]
        );
        assert_eq!(clusters[0].wait_on, Vec::<usize>::new());
        assert_eq!(
            clusters[1].files,
            vec![path("pkg/src/x.rs"), path("pkg/src/y.rs")]
        );
        assert_eq!(clusters[1].wait_on, Vec::<usize>::new());
    }

    #[test]
    fn overlapping_findings_within_cap_merge_into_one_cluster() {
        let (clusters, consumed) = cluster_findings(vec![
            finding(&["pkg/src/a.rs", "pkg/src/b.rs"], "ab issue"),
            finding(&["pkg/src/b.rs", "pkg/src/c.rs"], "bc issue"),
        ]);
        assert_eq!(consumed.len(), 2);
        assert_eq!(clusters.len(), 1);
        assert_eq!(
            clusters[0].files,
            vec![
                path("pkg/src/a.rs"),
                path("pkg/src/b.rs"),
                path("pkg/src/c.rs"),
            ]
        );
        assert_eq!(clusters[0].findings.len(), 2);
        assert_eq!(clusters[0].wait_on, Vec::<usize>::new());
    }

    #[test]
    fn oversized_overlapping_findings_stay_bounded_and_serialize_via_wait_on() {
        let (clusters, consumed) = cluster_findings(vec![
            finding(
                &[
                    "pkg/src/f1.rs",
                    "pkg/src/f2.rs",
                    "pkg/src/f3.rs",
                    "pkg/src/f4.rs",
                ],
                "first four",
            ),
            finding(
                &[
                    "pkg/src/f4.rs",
                    "pkg/src/f5.rs",
                    "pkg/src/f6.rs",
                    "pkg/src/f7.rs",
                ],
                "overlapping four",
            ),
        ]);
        assert_eq!(consumed.len(), 2);
        assert_eq!(clusters.len(), 2);
        assert!(clusters[0].files.len() <= MAX_CLUSTER_FILES);
        assert!(clusters[1].files.len() <= MAX_CLUSTER_FILES);
        assert_eq!(clusters[0].wait_on, Vec::<usize>::new());
        assert_eq!(clusters[1].wait_on, vec![0]);
    }

    #[test]
    fn collect_path_tokens_handles_repo_relative_crate_relative_and_line_numbers() {
        let mut out = BTreeSet::new();
        collect_path_tokens(
            "Mismatch between `src/a.rs:42:7`, `crates/alpha/src/b.rs:10`, (tests/edge.rs), `./src/c.rs:3`, `.fair/layers/abc/skeleton/src/at.rs`., `README.md`, `guide.md`, and `Cargo.toml:14`.",
            &mut out,
        );
        assert!(out.contains(&path("src/a.rs")), "{out:?}");
        assert!(out.contains(&path("crates/alpha/src/b.rs")), "{out:?}");
        assert!(out.contains(&path("tests/edge.rs")), "{out:?}");
        assert!(out.contains(&path("src/c.rs")), "{out:?}");
        assert!(
            out.contains(&path(".fair/layers/abc/skeleton/src/at.rs")),
            "{out:?}"
        );
        assert!(out.contains(&path("README.md")), "{out:?}");
        assert!(out.contains(&path("guide.md")), "{out:?}");
        assert!(out.contains(&path("Cargo.toml")), "{out:?}");
    }

    #[test]
    fn single_finding_exceeding_max_cluster_files_splits_into_sequential_bounded_chunks() {
        let (clusters, consumed) = cluster_findings(vec![finding(
            &[
                "pkg/src/f1.rs",
                "pkg/src/f2.rs",
                "pkg/src/f3.rs",
                "pkg/src/f4.rs",
                "pkg/src/f5.rs",
                "pkg/src/f6.rs",
                "pkg/src/f7.rs",
                "pkg/src/f8.rs",
                "pkg/src/f9.rs",
            ],
            "nine-file finding",
        )]);
        assert_eq!(consumed.len(), 1);
        assert_eq!(clusters.len(), 2);
        assert_eq!(clusters[0].files.len(), MAX_CLUSTER_FILES);
        assert_eq!(clusters[1].files.len(), 3);
        assert_eq!(clusters[0].wait_on, Vec::<usize>::new());
        assert_eq!(clusters[1].wait_on, vec![0]);
    }
}
