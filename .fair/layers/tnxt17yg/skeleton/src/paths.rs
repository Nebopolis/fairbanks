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
        todo!()
    }

    /// The narrowed value.
    #[must_use]
    pub fn get(&self) -> &T {
        todo!()
    }
}

impl<S, T> Scoped<S, Vec<T>> {
    /// An empty narrowed list, for default facts before a caller narrows paths.
    pub(crate) const fn empty_vec() -> Scoped<S, Vec<T>> {
        todo!()
    }

    /// Its items as a slice.
    #[must_use]
    pub fn as_slice(&self) -> &[T] {
        todo!()
    }

    /// Each item in order.
    pub fn iter(&self) -> slice::Iter<'_, T> {
        todo!()
    }

    /// Whether it holds no item.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        todo!()
    }

    /// How many items it holds.
    #[must_use]
    pub fn len(&self) -> usize {
        todo!()
    }
}

impl<'a, S, T> IntoIterator for &'a Scoped<S, Vec<T>> {
    type Item = &'a T;
    type IntoIter = slice::Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        todo!()
    }
}

impl<S, T> Scoped<S, BTreeSet<T>> {
    /// An empty narrowed set, for default facts before a caller narrows paths or parts.
    pub(crate) const fn empty_set() -> Scoped<S, BTreeSet<T>> {
        todo!()
    }

    /// Each item in order.
    pub fn iter(&self) -> btree_set::Iter<'_, T> {
        todo!()
    }

    /// Whether it holds no item.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        todo!()
    }

    /// How many items it holds.
    #[must_use]
    pub fn len(&self) -> usize {
        todo!()
    }
}

impl<S, T: Ord> Scoped<S, BTreeSet<T>> {
    /// Whether `value` is among the narrowed items.
    #[must_use]
    pub fn contains<Q: Ord + ?Sized>(&self, value: &Q) -> bool
    where
        T: Borrow<Q>,
    {
        todo!()
    }
}

impl<'a, S, T> IntoIterator for &'a Scoped<S, BTreeSet<T>> {
    type Item = &'a T;
    type IntoIter = btree_set::Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        todo!()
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
        todo!()
    }
}

impl<'w> UnitPaths<'w, OfUnits> {
    /// The paths written and granted, and the design parts read, by `units`, one task's or stage's own units.
    pub fn of_units(units: impl IntoIterator<Item = &'w Unit>) -> UnitPaths<'w, OfUnits> {
        todo!()
    }

    /// The paths of `paths` one of its units' tasks may write.
    #[must_use]
    pub fn granted<'p, C: FromIterator<RepoPath>>(
        &self,
        paths: impl IntoIterator<Item = &'p RepoPath>,
    ) -> Scoped<OfGranted, C> {
        todo!()
    }

    /// The design parts of `parts` that one of its units reads.
    #[must_use]
    pub fn parts<'p>(
        &self,
        parts: impl IntoIterator<Item = &'p PartKey>,
    ) -> Scoped<OfUnits, BTreeSet<PartKey>> {
        todo!()
    }
}

impl<S> UnitPaths<'_, S> {
    /// Whether one of its units writes `path`, as an output or at a land.
    #[must_use]
    pub fn writes(&self, path: &RepoPath) -> bool {
        todo!()
    }

    /// The edits of `edits` of a path it writes.
    #[must_use]
    pub fn edits<'r>(&self, edits: &[HandEdit<'r>]) -> Scoped<S, Vec<HandEdit<'r>>> {
        todo!()
    }

    /// The paths of `paths` it writes.
    #[must_use]
    pub fn paths<'p, C: FromIterator<RepoPath>>(
        &self,
        paths: impl IntoIterator<Item = &'p RepoPath>,
    ) -> Scoped<S, C> {
        todo!()
    }

    /// The renames of `renames` from or to a path it writes.
    #[must_use]
    pub fn renames(&self, renames: &[Rename]) -> Scoped<S, Vec<Rename>> {
        todo!()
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
/// `probes/`), beside `src/` in `tests/`, or ephemerally in the shared folder, but must
/// never overlap a code deliverable's `src/` subtree or another auxiliary target's
/// output directory.
#[must_use]
pub fn check_path_partition(claims: &[PathClaim]) -> Vec<PartitionConflict> {
    todo!()
}

#[cfg(test)]
mod partition_tests {
    use super::*;

    fn dir(s: &str) -> fair_base::RepoDir {
        todo!()
    }

    #[test]
    fn allows_model_and_probes_beside_src_and_blocks_src_overlap() {
        todo!()
    }
}
