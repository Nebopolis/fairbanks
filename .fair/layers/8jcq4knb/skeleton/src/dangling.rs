//! Dangling-code detection for Rust crates: non-test items under `src/` (or `build.rs`)
//! that have no `carries` tie in `meta/ties.tsv`.

use std::collections::{BTreeMap, BTreeSet};

use fair_base::{Files, InDeliverable, NodeKey, RepoDir, RepoPath, RowKey, Unreadable, Word as _};
use fair_code::{CodeFiles, CodeItems, InPackage, ItemKey, ItemKind, ReadFile};
use fair_lang::{Design, PartKind};
use fair_layer::{LayerError, Over, StatedRow};
use fair_ties::{CodeRole, TieRole, TiesAt};

use crate::kinds::RequiresTie;
use crate::krate::Crate;
use crate::target::{ADOPTED, CRATE};

/// One non-test item in a crate's source tree with no `carries` tie in `meta/ties.tsv`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DanglingItem {
    /// Repository-relative path to the Rust source file.
    pub path: RepoPath,
    /// Symbol name as `fair-code` reads it (e.g. `Checkout::holding`, `<Claim as Drop>::drop`).
    pub symbol: String,
}

/// Dangling-item audit summary for one declared `deliver.code`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CrateDangling {
    /// Crate folder relative to repository root.
    pub folder: RepoDir,
    /// Whether the crate declares `adopted = true`.
    pub adopted: bool,
    /// Number of non-test logic/data items checked in the crate.
    pub checked_items: usize,
    /// Non-test items with no `carries` tie in `meta/ties.tsv`.
    pub dangling: Vec<DanglingItem>,
}

/// Whether `file` under `folder` is non-test crate source (`src/**/*.rs` or `build.rs`).
pub(crate) fn is_crate_source(folder: &RepoDir, file: &InDeliverable) -> bool {
    todo!()
}

/// Counts non-test items in `items` and collects those lacking an explicit `carries` tie in `deliverable`.
fn scan_file_items(
    path: &RepoPath,
    items: &CodeItems,
    deliverable: NodeKey,
    ties_at: &TiesAt,
    checked: &mut usize,
    out: &mut Vec<DanglingItem>,
) {
    todo!()
}

/// Dangling non-test items in one source `file`, evaluated against `over` plus `stated` rows
/// during `BodiesLayer::accept` for `adopted = true` crates.
///
/// # Errors
/// When the ties table does not read.
pub(crate) fn dangling_in_file(
    over: &Over<'_>,
    krate: &Crate,
    file: &InDeliverable,
    items: &CodeItems,
    stated: &[StatedRow],
) -> Result<Vec<DanglingItem>, LayerError> {
    todo!()
}

/// Refuses a `bodies` submission on an `adopted = true` crate when `file` declares any untied
/// non-test item (including inherent and trait methods).
///
/// # Errors
/// When the ties table does not read.
pub(crate) fn refuse_dangling(
    over: &Over<'_>,
    krate: &Crate,
    file: &InDeliverable,
    items: &CodeItems,
    stated: &[StatedRow],
    out: &mut fair_layer::Writing<'_, fair_layer::Accepting>,
) -> Result<(), LayerError> {
    todo!()
}

/// Whether `kind` is a coarse type container rather than a behavioral node.
fn is_coarse_container(kind: PartKind) -> bool {
    todo!()
}

/// Whether `kind` is a behavioral design node whose invocation deserves specific attribution.
fn is_behavioral_node(kind: PartKind) -> bool {
    todo!()
}

/// Refuses a `bodies` submission on an `adopted = true` crate when `file` declares any `#[test]`
/// function lacking an explicit `tests` tie in `meta/ties.tsv`.
///
/// # Errors
/// When the ties table does not read.
pub(crate) fn refuse_untied_tests(
    over: &Over<'_>,
    krate: &Crate,
    file: &InDeliverable,
    items: &CodeItems,
    stated: &[StatedRow],
    out: &mut fair_layer::Writing<'_, fair_layer::Accepting>,
) -> Result<(), LayerError> {
    todo!()
}

/// Runs all three adopted-crate tie checks (`dangling`, untied `#[test]`, and coarse parent-only
/// ties) for one source file.
///
/// # Errors
/// When the ties table does not read.
pub(crate) fn refuse_adopted_ties(
    over: &Over<'_>,
    krate: &Crate,
    file: &InDeliverable,
    items: &CodeItems,
    stated: &[StatedRow],
    out: &mut fair_layer::Writing<'_, fair_layer::Accepting>,
) -> Result<(), LayerError> {
    todo!()
}

struct BehavioralTies {
    by_sym: BTreeMap<String, BTreeSet<NodeKey>>,
    added_in_file: BTreeMap<String, Vec<NodeKey>>,
}

fn collect_behavioral_ties(
    over: &Over<'_>,
    file: &InDeliverable,
    stated: &[StatedRow],
    gone: &BTreeSet<RowKey>,
) -> Result<BehavioralTies, LayerError> {
    todo!()
}

/// Refuses a `bodies` submission on an `adopted = true` crate when a non-test function or method in
/// `file` is tied *only* to coarse parent type node(s) (`record`/`enum`/`interface`/`type`) even
/// though its body directly invokes unambiguous crate items carrying behavioral design nodes
/// (`fn`/`op`/`rule`/`effect`/`transition`/`case`).
///
/// # Errors
/// When the ties table does not read.
pub(crate) fn refuse_coarse_parent_ties(
    over: &Over<'_>,
    krate: &Crate,
    file: &InDeliverable,
    items: &CodeItems,
    stated: &[StatedRow],
    out: &mut fair_layer::Writing<'_, fair_layer::Accepting>,
) -> Result<(), LayerError> {
    todo!()
}

/// Dangling non-test items in `krate`, evaluated during `BodiesLayer::check`.
///
/// # Errors
/// When a source file or the ties table does not read.
pub(crate) fn dangling_in_crate(
    over: &Over<'_>,
    krate: &Crate,
) -> Result<Vec<DanglingItem>, LayerError> {
    todo!()
}

/// Audits every declared `deliver.code` in `design` for dangling non-test items.
///
/// # Errors
/// When listing crate paths or reading a Rust source file fails.
pub fn audit_dangling(
    design: &Design,
    files: &dyn Files,
    reading: &CodeFiles,
    ties_at: &TiesAt,
) -> Result<Vec<CrateDangling>, Unreadable> {
    todo!()
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;
    use std::path::Path;
    use std::time::Duration;

    use fair_form::Whole;
    use fair_layer::Target as _;
    use fair_layer::engine::InUse;
    use fair_os::{Disk, Scratch, WholeFile as _};
    use fair_project::{Folder, GitCaller, Identity, Opening};

    use crate::{Code, audit_dangling};

    fn test_opening() -> (InUse, Opening) {
        todo!()
    }

    fn write_text(path: &Path, body: &str) {
        todo!()
    }

    fn setup_project(opening: &Opening, adopted: bool, tie_helper: bool) -> Scratch {
        todo!()
    }

    #[test]
    fn audit_reports_untied_non_test_items_and_ignores_tests() {
        todo!()
    }

    #[test]
    fn audit_reports_zero_dangling_when_every_non_test_item_has_carries_tie() {
        todo!()
    }

    fn bodies_codes(in_use: &InUse, dir: &Scratch, opening: &Opening) -> Vec<String> {
        todo!()
    }

    #[test]
    fn bodies_check_emits_code_dangling_only_for_adopted_crates() {
        todo!()
    }

    fn setup_hygiene_project(opening: &Opening, adopted: bool, clean: bool) -> Scratch {
        todo!()
    }

    #[test]
    fn bodies_check_enforces_adopted_design_hygiene() {
        todo!()
    }

    /// An adopted crate with three `pub` consts no other design folder reads: the crate's
    /// `tests/` import `FORMAT_VERSION`, a `#[cfg(test)]` test of `src/` reads `INLINE_LIMIT`,
    /// and no test reads `UNREAD_LIMIT`.
    fn setup_tested_const_project(opening: &Opening) -> Scratch {
        todo!()
    }

    #[test]
    fn unused_export_counts_the_crates_tests_folder_as_a_reader() {
        todo!()
    }

    #[test]
    fn bodies_check_accepts_adopted_pub_fn_library_without_interface_wrapper() {
        todo!()
    }

    #[test]
    fn audit_requires_explicit_carries_tie_for_methods() {
        todo!()
    }

    #[test]
    fn audit_ignores_untied_macro_generated_trait_impls_while_allowing_explicit_ties() {
        todo!()
    }
}
