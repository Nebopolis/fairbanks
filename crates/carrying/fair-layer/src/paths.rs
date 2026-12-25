use std::borrow::Borrow;
use std::collections::{BTreeSet, btree_set};
use std::marker::PhantomData;
use std::slice;

use fair_base::{EntrySet, PartKey, Rename, RepoPath};

use crate::engine::StatedUnit as _;
use crate::{HandEdit, Unit};

/// Scope marker: paths covered by every unit of one deliverable across its stages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OfDeliverable;

/// Scope marker: paths or design parts covered by a task's own units.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OfUnits;

/// Scope marker: paths covered by the granted outputs (`outputs`, not `landed`) of a task's own units.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OfGranted;

/// A value narrowed by the one path rule ([`UnitPaths`]) to scope `S`: only [`UnitPaths`] constructs one, so no call site can pass unfiltered paths or mix deliverable-wide, unit-wide and granted scopes.
///
/// A deliverable's paths cannot stand where a task's granted paths are required:
///
/// ```compile_fail,E0308
/// use fair_base::RepoPath;
/// use fair_layer::TaskFacts;
/// use fair_layer::engine::{OfDeliverable, Scoped};
///
/// fn widen<'a>(facts: &mut TaskFacts<'a>, wide: &'a Scoped<OfDeliverable, Vec<RepoPath>>) {
///     facts.reworks = wide;
/// }
/// ```
///
/// Unfiltered paths cannot stand where deliverable-scoped paths are required:
///
/// ```compile_fail,E0308
/// use fair_base::RepoPath;
/// use fair_layer::engine::StageAt;
///
/// fn raw(stage: &dyn StageAt, removed: &[RepoPath]) {
///     let _ = stage.forced(removed);
/// }
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scoped<S, T> {
    value: T,
    scope: PhantomData<S>,
}

impl<S, T> Scoped<S, T> {
    fn new(value: T) -> Scoped<S, T> {
        Scoped {
            value,
            scope: PhantomData,
        }
    }

    /// The narrowed value.
    #[must_use]
    pub fn get(&self) -> &T {
        &self.value
    }
}

impl<S, T> Scoped<S, Vec<T>> {
    /// An empty narrowed list, for default facts before a caller narrows paths.
    pub(crate) const fn empty_vec() -> Scoped<S, Vec<T>> {
        Scoped {
            value: Vec::new(),
            scope: PhantomData,
        }
    }

    /// Its items as a slice.
    #[must_use]
    pub fn as_slice(&self) -> &[T] {
        &self.value
    }

    /// Each item in order.
    pub fn iter(&self) -> slice::Iter<'_, T> {
        self.value.iter()
    }

    /// Whether it holds no item.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.value.is_empty()
    }

    /// How many items it holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.value.len()
    }
}

impl<'a, S, T> IntoIterator for &'a Scoped<S, Vec<T>> {
    type Item = &'a T;
    type IntoIter = slice::Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.value.iter()
    }
}

impl<S, T> Scoped<S, BTreeSet<T>> {
    /// An empty narrowed set, for default facts before a caller narrows paths or parts.
    pub(crate) const fn empty_set() -> Scoped<S, BTreeSet<T>> {
        Scoped {
            value: BTreeSet::new(),
            scope: PhantomData,
        }
    }

    /// Each item in order.
    pub fn iter(&self) -> btree_set::Iter<'_, T> {
        self.value.iter()
    }

    /// Whether it holds no item.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.value.is_empty()
    }

    /// How many items it holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.value.len()
    }
}

impl<S, T: Ord> Scoped<S, BTreeSet<T>> {
    /// Whether `value` is among the narrowed items.
    #[must_use]
    pub fn contains<Q: Ord + ?Sized>(&self, value: &Q) -> bool
    where
        T: Borrow<Q>,
    {
        self.value.contains(value)
    }
}

impl<'a, S, T> IntoIterator for &'a Scoped<S, BTreeSet<T>> {
    type Item = &'a T;
    type IntoIter = btree_set::Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.value.iter()
    }
}

/// What belongs to a set of stated units under scope `S`: each path one of them writes ([`UnitPaths::writes`]), and for [`OfUnits`], each path one of them grants ([`UnitPaths::granted`]) and each design part they read. Entries are held in [`EntrySet`]s so filtering `W` paths against `U` units avoids scanning every file entry.
pub struct UnitPaths<'w, S> {
    granted: EntrySet,
    landed: EntrySet,
    parts: BTreeSet<&'w PartKey>,
    scope: PhantomData<S>,
}

impl<'w> UnitPaths<'w, OfDeliverable> {
    /// The paths written by `units`, every unit of every stage over one deliverable.
    pub fn of_deliverable(
        units: impl IntoIterator<Item = &'w Unit>,
    ) -> UnitPaths<'w, OfDeliverable> {
        let mut granted = EntrySet::default();
        let mut landed = EntrySet::default();
        for unit in units {
            granted.extend(unit.outputs());
            landed.extend(unit.landed());
        }
        UnitPaths {
            granted,
            landed,
            parts: BTreeSet::new(),
            scope: PhantomData,
        }
    }
}

impl<'w> UnitPaths<'w, OfUnits> {
    /// The paths written and granted, and the design parts read, by `units`, one task's or stage's own units.
    pub fn of_units(units: impl IntoIterator<Item = &'w Unit>) -> UnitPaths<'w, OfUnits> {
        let mut granted = EntrySet::default();
        let mut landed = EntrySet::default();
        let mut parts = BTreeSet::new();
        for unit in units {
            for entry in unit.outputs() {
                granted.insert(entry);
            }
            landed.extend(unit.landed());
            for (part, _) in unit.reads() {
                parts.insert(part);
            }
        }
        UnitPaths {
            granted,
            landed,
            parts,
            scope: PhantomData,
        }
    }

    /// The paths of `paths` one of its units' tasks may write.
    #[must_use]
    pub fn granted<'p, C: FromIterator<RepoPath>>(
        &self,
        paths: impl IntoIterator<Item = &'p RepoPath>,
    ) -> Scoped<OfGranted, C> {
        Scoped::new(
            (paths.into_iter())
                .filter(|path| self.granted.covers(path))
                .cloned()
                .collect(),
        )
    }

    /// The design parts of `parts` that one of its units reads.
    #[must_use]
    pub fn parts<'p>(
        &self,
        parts: impl IntoIterator<Item = &'p PartKey>,
    ) -> Scoped<OfUnits, BTreeSet<PartKey>> {
        Scoped::new(
            (parts.into_iter())
                .filter(|part| self.parts.contains(part))
                .cloned()
                .collect(),
        )
    }
}

impl<S> UnitPaths<'_, S> {
    /// Whether one of its units writes `path`, as an output or at a land.
    #[must_use]
    pub fn writes(&self, path: &RepoPath) -> bool {
        self.granted.covers(path) || self.landed.covers(path)
    }

    /// The edits of `edits` of a path it writes.
    #[must_use]
    pub fn edits<'r>(&self, edits: &[HandEdit<'r>]) -> Scoped<S, Vec<HandEdit<'r>>> {
        Scoped::new(
            (edits.iter())
                .filter(|edit| self.writes(edit.path()))
                .copied()
                .collect(),
        )
    }

    /// The paths of `paths` it writes.
    #[must_use]
    pub fn paths<'p, C: FromIterator<RepoPath>>(
        &self,
        paths: impl IntoIterator<Item = &'p RepoPath>,
    ) -> Scoped<S, C> {
        Scoped::new(
            (paths.into_iter())
                .filter(|path| self.writes(path))
                .cloned()
                .collect(),
        )
    }

    /// The renames of `renames` from or to a path it writes.
    #[must_use]
    pub fn renames(&self, renames: &[Rename]) -> Scoped<S, Vec<Rename>> {
        Scoped::new(
            (renames.iter())
                .filter(|rename| self.writes(&rename.from) || self.writes(&rename.to))
                .cloned()
                .collect(),
        )
    }
}

/// One deliverable's declared repository path ownership for partition checking.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathClaim {
    /// Human-readable deliverable label (e.g. `deliver.verify spec`).
    pub owner: String,
    /// Repository directory claimed by this deliverable.
    pub dir: fair_base::RepoDir,
    /// True for code deliverables (whose `src/` subtree is isolated from auxiliary targets).
    pub is_code: bool,
}

/// A path-ownership conflict between deliverables.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PartitionConflict {
    /// An auxiliary target (`deliver.verify` or `deliver.page`) writes inside a code deliverable's `src/` tree.
    TouchesCodeSrc {
        /// The auxiliary target label.
        target: String,
        /// The target's claimed path.
        target_dir: fair_base::RepoDir,
        /// The code deliverable whose `src/` tree is overlapped.
        code: String,
    },
    /// Two auxiliary deliverables claim overlapping output directories.
    OverlappingTargets {
        /// First deliverable label.
        first: String,
        /// Second deliverable label.
        second: String,
        /// First claimed directory.
        first_dir: fair_base::RepoDir,
        /// Second claimed directory.
        second_dir: fair_base::RepoDir,
    },
}

/// Checks path-ownership partitioning across code, model, probe, and doc deliverables.
///
/// Auxiliary targets may live in dedicated top-level folders (such as `model/` or
/// `probes/`), beside `src/` in `tests/`, or ephemerally under the shared folder, but must
/// never overlap a code deliverable's `src/` subtree or another auxiliary target's
/// output directory.
#[must_use]
pub fn check_path_partition(claims: &[PathClaim]) -> Vec<PartitionConflict> {
    let mut conflicts = Vec::new();
    let dir_str = |d: &fair_base::RepoDir| -> String {
        let s = d.to_string();
        s.trim_matches('/').to_owned()
    };
    let contains_dir = |parent: &str, child: &str| -> bool {
        if parent.is_empty() {
            return true;
        }
        child == parent || child.starts_with(&format!("{parent}/"))
    };

    for aux in claims.iter().filter(|c| !c.is_code) {
        let aux_s = dir_str(&aux.dir);
        for code in claims.iter().filter(|c| c.is_code) {
            let code_s = dir_str(&code.dir);
            let src = if code_s.is_empty() {
                "src".to_owned()
            } else {
                format!("{code_s}/src")
            };
            if contains_dir(&src, &aux_s) || contains_dir(&aux_s, &src) && !aux_s.is_empty() {
                conflicts.push(PartitionConflict::TouchesCodeSrc {
                    target: aux.owner.clone(),
                    target_dir: aux.dir.clone(),
                    code: code.owner.clone(),
                });
            }
        }
    }

    let auxes: Vec<&PathClaim> = claims.iter().filter(|c| !c.is_code).collect();
    for (i, a) in auxes.iter().enumerate() {
        let a_s = dir_str(&a.dir);
        for b in &auxes[i + 1..] {
            let b_s = dir_str(&b.dir);
            if contains_dir(&a_s, &b_s) || contains_dir(&b_s, &a_s) {
                conflicts.push(PartitionConflict::OverlappingTargets {
                    first: a.owner.clone(),
                    second: b.owner.clone(),
                    first_dir: a.dir.clone(),
                    second_dir: b.dir.clone(),
                });
            }
        }
    }
    conflicts
}

#[cfg(test)]
mod partition_tests {
    use super::*;

    fn dir(s: &str) -> fair_base::RepoDir {
        if s.is_empty() {
            fair_base::RepoDir::TOP
        } else {
            fair_base::RepoDir::named(s).unwrap_or_else(|| panic!("invalid RepoDir `{s}`"))
        }
    }

    #[test]
    fn allows_model_and_probes_beside_src_and_blocks_src_overlap() {
        let ok = check_path_partition(&[
            PathClaim {
                owner: "crate app".into(),
                dir: dir(""),
                is_code: true,
            },
            PathClaim {
                owner: "model spec".into(),
                dir: dir("model"),
                is_code: false,
            },
            PathClaim {
                owner: "model tests".into(),
                dir: dir("tests/model"),
                is_code: false,
            },
            PathClaim {
                owner: "probe facts".into(),
                dir: dir("probes"),
                is_code: false,
            },
            PathClaim {
                owner: "probe tmp".into(),
                dir: dir(".fair/probes"),
                is_code: false,
            },
        ]);
        assert!(ok.is_empty(), "expected clean partition, got: {ok:?}");

        let bad_src = check_path_partition(&[
            PathClaim {
                owner: "crate app".into(),
                dir: dir(""),
                is_code: true,
            },
            PathClaim {
                owner: "model bad".into(),
                dir: dir("src/model"),
                is_code: false,
            },
        ]);
        assert!(
            matches!(
                bad_src.as_slice(),
                [PartitionConflict::TouchesCodeSrc { .. }]
            ),
            "expected TouchesCodeSrc, got: {bad_src:?}"
        );

        let bad_overlap = check_path_partition(&[
            PathClaim {
                owner: "model a".into(),
                dir: dir("model"),
                is_code: false,
            },
            PathClaim {
                owner: "probe b".into(),
                dir: dir("model/probes"),
                is_code: false,
            },
        ]);
        assert!(
            matches!(
                bad_overlap.as_slice(),
                [PartitionConflict::OverlappingTargets { .. }]
            ),
            "expected OverlappingTargets, got: {bad_overlap:?}"
        );
    }
}
