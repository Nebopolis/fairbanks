use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use fair_base::{
    Digest, Fails as _, Files as _, NodeKey, NodePath, ObjectId, RepoDir, RepoEntry, RepoPath,
    TreeId,
};
use fair_form::{Format as _, Toml};
use fair_lang::{CheckName, DeclaredCheck};
use fair_layer::engine::StageKey;
use fair_project::{LocalFiles, ReadCommit, Repository, Snapshot, ViewCommit};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::call::{CallKind, Called, CheckTarget};
use crate::error::RunFault;
use crate::pool::Included;
use crate::{CheckCall, CheckId, CheckResult, RunError};

/// Task context that shapes how a worker's `check` call resolves against its workspace tree.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkerCheckContext {
    /// The task's own deliverable, when the caller is a worker holding a task.
    pub own_deliverable: Option<NodeKey>,
    /// Other deliverables that hold the task's own outputs, such as the crate whose tests an accepted-tests writer writes. Its shorthand checks run on the first Cargo package of them when its own deliverable is not a Cargo package.
    pub writes_in: Vec<NodeKey>,
    /// True for compile-only stages (such as `skeleton`) whose own deliverable runs compile checks rather than full test or lint gates.
    pub compile_only_own: bool,
    /// True for pre-comment stages (such as `bodies`) whose own deliverable defers documentation lints on `cargo clippy` checks.
    pub defer_doc_lints: bool,
    /// Closed covered deliverables overlapped by the task's write grant (such as `bodies` after it closes before `adapters` runs).
    pub closed_covered: Vec<NodeKey>,
    /// Closed covered deliverables whose Cargo lint checks currently defer documentation lints in the active change.
    pub deferred_doc_deliverables: Vec<NodeKey>,
    /// Other deliverables overlapped by the task's write grant that still have open tasks (such as `bodies` waiting on `adapters`).
    pub open_covered: Vec<NodeKey>,
    /// Verification stages reachable for this task (its own runner stage, or verification stages covering its deliverable).
    pub verify_stages: Vec<StageKey>,
    /// True when the crate being checked still contains `todo!()` stubs under `src/`.
    pub has_todo_stubs: bool,
}

/// What a check runs on: a tree, as the read commit a slot stages as HEAD, on the view whose fork base it reads, from the checkout whose ignored files a declared check copies in, with the checks the tree declares, read once when it is made. Copies share the underlying data through an `Arc`, so asks on one tree clone no declarations. It is saved as its ids and those checks, and the digest of those files as they stood when it was made keys a declared check's result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckOn(Arc<CheckOnData>);

/// The shared data of [`CheckOn`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct CheckOnData {
    dir: PathBuf,
    tree: TreeId,
    /// The commit its tree is, which a slot stages as HEAD.
    commit: ReadCommit,
    /// The view the commit stands on, which the fork base reads.
    on: ViewCommit,
    included: Digest,
    /// The tree is the commit's own, so the design check's findings are the commit's.
    own: bool,
    declared: DeclaredChecks,
    /// Built-in compile-only checks (`cargo check --all-targets`, lints silenced) keyed by deliverable for Cargo packages whose manifest exists in the tree.
    #[serde(default)]
    compiles: BTreeMap<NodeKey, Declared>,
    /// Built-in package-scoped strict rustdoc checks (`cargo doc --no-deps`, `RUSTDOCFLAGS="-D warnings"`) keyed by deliverable for Cargo packages whose manifest exists in the tree.
    #[serde(default)]
    docs: BTreeMap<NodeKey, Declared>,
    /// Built-in package-scoped doctest checks (`cargo test --doc`) keyed by deliverable for Cargo packages whose manifest exists in the tree.
    #[serde(default)]
    doctests: BTreeMap<NodeKey, Declared>,
    /// Direct Cargo path-dependency consumers of each Cargo package deliverable.
    #[serde(default)]
    consumers: BTreeMap<NodeKey, Vec<NodeKey>>,
    /// The entries its design declares ephemeral, which every stage copies in from the job's checkout.
    ephemeral: Vec<RepoEntry>,
}

impl Serialize for CheckOn {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        todo!()
    }
}

impl<'de> Deserialize<'de> for CheckOn {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        todo!()
    }
}

/// The checks a tree declares, as read when its [`CheckOn`] was made.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum DeclaredChecks {
    /// Each check it declares.
    Declared(Vec<Declared>),
    /// Its design does not read, so it declares no check, and its design check says why.
    Unread,
}

struct ReadChecks {
    declared: DeclaredChecks,
    compiles: BTreeMap<NodeKey, Declared>,
    docs: BTreeMap<NodeKey, Declared>,
    doctests: BTreeMap<NodeKey, Declared>,
    consumers: BTreeMap<NodeKey, Vec<NodeKey>>,
    ephemeral: Vec<RepoEntry>,
}

impl DeclaredChecks {
    /// The checks the design of `snapshot` declares, built-in Cargo compile, doc, and doctest checks for package deliverables, and the entries it declares ephemeral, read once; or that it does not read by the tree's fault, which declares none.
    fn of(snapshot: &Snapshot<'_>) -> Result<ReadChecks, RunError> {
        todo!()
    }
}

/// Extracts relative path dependency directories declared inside Cargo dependency sections.
fn manifest_path_deps(text: &str) -> Vec<String> {
    todo!()
}

/// Resolves a relative Cargo path dependency from `base_dir` into a normalized repo-relative directory key.
fn resolve_dep_dir(base_dir: &str, rel: &str) -> Option<String> {
    todo!()
}

/// Minimal `Cargo.toml` shape used to discover package/workspace doc and doctest targets.
#[derive(Default, Deserialize)]
struct CargoManifest {
    package: Option<CargoPackage>,
    lib: Option<CargoLib>,
    #[serde(default)]
    bin: Vec<CargoBin>,
    workspace: Option<CargoWorkspace>,
}

#[derive(Default, Deserialize)]
struct CargoPackage {
    name: Option<String>,
    autolib: Option<bool>,
    autobins: Option<bool>,
}

#[derive(Default, Deserialize)]
struct CargoLib {
    name: Option<String>,
    doctest: Option<bool>,
    doc: Option<bool>,
}

#[derive(Default, Deserialize)]
struct CargoBin {
    name: Option<String>,
    path: Option<String>,
    doc: Option<bool>,
}

#[derive(Default, Deserialize)]
struct CargoWorkspace {
    #[serde(default)]
    members: Vec<String>,
}

/// Discovered package metadata and rustdoc/doctest targets for one Cargo manifest directory.
struct ManifestTargets {
    pkg_name: Option<String>,
    doc_crates: Vec<String>,
    has_doctestable_lib: bool,
}

/// Validates a Cargo crate or target identifier (ASCII alphanumeric, `-`, or `_`).
fn valid_cargo_name(name: &str) -> Option<&str> {
    todo!()
}

/// Normalizes a Cargo package or target name to rustdoc's snake-case HTML directory name.
fn normalize_crate_name(name: &str) -> String {
    todo!()
}

/// Checks whether `path` is present in `snapshot`, ignoring file-fault read errors.
fn snapshot_has_file(snapshot: &Snapshot<'_>, path: &RepoPath) -> Result<bool, RunError> {
    todo!()
}

/// Inspects a single package `Cargo.toml` in `dir` for its package name, rustdoc crate output dirs,
/// and whether it has a doctestable library target.
fn inspect_package_targets(
    snapshot: &Snapshot<'_>,
    dir: &RepoDir,
    manifest: &CargoManifest,
) -> Result<ManifestTargets, RunError> {
    todo!()
}

/// Resolves immediate workspace member directories under `dir` from `[workspace].members` entries.
fn workspace_member_dirs(
    snapshot: &Snapshot<'_>,
    dir: &RepoDir,
    members: &[String],
) -> Result<Vec<RepoDir>, RunError> {
    todo!()
}

/// Parses `manifest_text` for a deliverable at `dir` (supporting both package manifests and
/// virtual workspace manifests) to extract package name, rustdoc crate dirs, and doctest support.
fn inspect_manifest_targets(
    snapshot: &Snapshot<'_>,
    dir: &RepoDir,
    manifest_text: Option<&str>,
) -> Result<ManifestTargets, RunError> {
    todo!()
}

/// Returns whether the Cargo manifest in `dir` has a doctestable library target (either a package
/// with a library target whose `doctest` is not disabled, or a virtual workspace with at least one
/// such member).
///
/// # Errors
/// When git fails reading the manifest or source tree.
pub fn cargo_has_doctest(snapshot: &Snapshot<'_>, dir: &RepoDir) -> Result<bool, RunError> {
    todo!()
}

/// Built-in Cargo compile/doc/doctest checks and direct consumer edges discovered from workspace manifests.
struct CargoChecks {
    compiles: BTreeMap<NodeKey, Declared>,
    docs: BTreeMap<NodeKey, Declared>,
    doctests: BTreeMap<NodeKey, Declared>,
    consumers: BTreeMap<NodeKey, Vec<NodeKey>>,
}

/// Builds the built-in compile, strict rustdoc, and doctest [`Declared`] checks for one Cargo deliverable.
fn deliverable_cargo_checks(
    key: NodeKey,
    manifest_dir: &str,
    manifest_path: &str,
    targets: &ManifestTargets,
) -> (Option<Declared>, Option<Declared>, Option<Declared>) {
    todo!()
}

/// Builds compile-only checks (`cargo check --manifest-path <dir>/Cargo.toml --all-targets`), strict rustdoc checks (`cargo doc --manifest-path <dir>/Cargo.toml --no-deps [-p <pkg>]`), and doctest checks (`cargo test --manifest-path <dir>/Cargo.toml --doc [-p <pkg>]`, only when a doctestable library target exists) for each deliverable directory that holds a `Cargo.toml`, along with the reverse direct path-dependency consumer map.
fn cargo_checks_of(
    snapshot: &Snapshot<'_>,
    deliverables: &fair_lang::Deliverables,
) -> Result<CargoChecks, RunError> {
    todo!()
}

/// Returns direct Cargo path-dependency consumers of `deliverable` in `snapshot` with their `cargo_dep_<key>` check names.
///
/// # Errors
/// When git fails reading workspace manifests.
pub fn cargo_consumer_checks(
    snapshot: &Snapshot<'_>,
    deliverables: &fair_lang::Deliverables,
    deliverable: NodeKey,
) -> Result<Vec<(NodeKey, CheckName)>, RunError> {
    todo!()
}

/// The tree and the commit, which keep a result's checkout from gc.
impl fair_base::Parts<ObjectId> for CheckOn {
    fn parts(&self, each: &mut dyn FnMut(ObjectId)) {
        todo!()
    }
}

impl CheckOn {
    /// `commit`'s own tree, from the job's checkout.
    ///
    /// # Errors
    /// When git or a read of the checkout's ignored files fails, or the tree's design does not read by the machine's fault.
    pub fn commit(repository: &Repository, commit: &ViewCommit) -> Result<CheckOn, RunError> {
        todo!()
    }

    /// The tree of `built`, a commit the engine built on the view `on`, from the job's checkout. It is not `on`'s own files, so it is not [`CheckOn::own`]: the design check's run of it is keyed apart from the run of `on`'s own tree and is never the memo `design_of` answers for `on`.
    ///
    /// # Errors
    /// When git or a read of the checkout's ignored files fails, or the tree's design does not read by the machine's fault.
    pub fn over(
        repository: &Repository,
        built: &ReadCommit,
        on: &ViewCommit,
    ) -> Result<CheckOn, RunError> {
        todo!()
    }

    /// The tree of the commit `head`, standing on the view `on`, from the job's checkout.
    fn of_tree(
        repository: &Repository,
        (head, on): (&ReadCommit, &ViewCommit),
        own: bool,
    ) -> Result<CheckOn, RunError> {
        todo!()
    }

    /// Re-bases this [`CheckOn`] onto `snapshot`'s tree (keeping the same commit, view, checkout, and included digest) when `accept` wrote derived files or merged earlier parallel results.
    ///
    /// # Errors
    /// When the tree's design fails to read by the machine's fault.
    pub fn with_tree(&self, snapshot: &Snapshot<'_>) -> Result<CheckOn, RunError> {
        todo!()
    }

    /// The files of the checkout at `dir` as they stand, committed or not, with the job's `local` files, on the read commit its HEAD is at.
    ///
    /// # Errors
    /// When no checkout of the repository is at `dir`, git fails, the checkout has no commit yet, or the tree's design does not read by the machine's fault.
    pub fn standing(
        repository: &Repository,
        dir: &Path,
        local: &LocalFiles,
    ) -> Result<CheckOn, RunError> {
        todo!()
    }

    /// The files of a worker's checkout at `dir` as [`CheckOn::standing`] reads them, with the ids rows [`fair_project::Snapshot::minted`] writes for its nodes that lack one against the design of its task's `input`, as the land takes them.
    ///
    /// # Errors
    /// As [`CheckOn::standing`], and when git fails reading `input`.
    pub fn worker(
        repository: &Repository,
        dir: &Path,
        local: &LocalFiles,
        input: &ReadCommit,
    ) -> Result<CheckOn, RunError> {
        todo!()
    }

    /// The files of the checkout at `dir` as they stand, with the rows minted against `input`'s design where a task's input is given.
    fn of_checkout(
        repository: &Repository,
        dir: &Path,
        local: &LocalFiles,
        input: Option<&ReadCommit>,
    ) -> Result<CheckOn, RunError> {
        todo!()
    }

    /// The design check, then each check the tree declares; the design check alone when the tree's design does not read, whose run then says why.
    #[must_use]
    pub fn checks(&self) -> Vec<CheckAsk> {
        todo!()
    }

    /// The whole design check (`check design`) on this tree.
    #[must_use]
    pub fn design_check(&self) -> CheckAsk {
        todo!()
    }

    /// The whole ask of each check the tree declares of `deliverable` (either declared inside its scope or a root-level check whose arguments target its shipped path); none when its design does not read.
    #[must_use]
    pub fn checks_of(&self, deliverable: NodeKey) -> Vec<CheckAsk> {
        todo!()
    }

    /// The compile-only check (`cargo check --manifest-path <dir>/Cargo.toml --all-targets`, lints silenced) for `deliverable` when it holds a `Cargo.toml`.
    #[must_use]
    pub fn compile_of(&self, deliverable: NodeKey) -> Option<CheckAsk> {
        todo!()
    }

    /// The strict package-scoped rustdoc check (`cargo doc --manifest-path <dir>/Cargo.toml --no-deps [-p <pkg>]` with `RUSTDOCFLAGS="-D warnings"` and unresolved `[<code>` HTML scan) for `deliverable` when it holds a `Cargo.toml`.
    #[must_use]
    pub fn doc_of(&self, deliverable: NodeKey) -> Option<CheckAsk> {
        todo!()
    }

    /// The strict package-scoped doctest check (`cargo test --manifest-path <dir>/Cargo.toml --doc [-p <pkg>]`) for `deliverable` when it holds a `Cargo.toml`.
    #[must_use]
    pub fn doctest_of(&self, deliverable: NodeKey) -> Option<CheckAsk> {
        todo!()
    }

    /// All direct and transitive Cargo path-dependency consumers of `deliverable`.
    #[must_use]
    pub fn all_downstream_of(&self, deliverable: NodeKey) -> Vec<NodeKey> {
        todo!()
    }

    /// Compile-only library/binary checks for direct Cargo path-dependency consumers of `deliverable`.
    /// Omits `--all-targets` so a downstream consumer's ununified workspace `[dev-dependencies]` cannot block an upstream crate.
    #[must_use]
    pub fn downstream_compiles_of(&self, deliverable: NodeKey) -> Vec<(NodeKey, CheckAsk)> {
        todo!()
    }

    /// The ask of the run of `stage`'s programs on this tree: each program run in one staged slot, then their outputs judged by the stage's layer against the tree's design.
    #[must_use]
    pub fn run_of(&self, stage: StageKey) -> CheckAsk {
        todo!()
    }

    /// Like [`CheckOn::run_of`], but marks host-judged verification programs as pre-implementation
    /// (`compile_only = true`) so test-first stages compile-check tests without expecting
    /// un-updated implementation code to pass runtime assertions yet.
    #[must_use]
    pub fn compile_run_of(&self, stage: StageKey) -> CheckAsk {
        todo!()
    }

    /// Whether `result` answers any built-in compile or downstream consumer check on this tree.
    #[must_use]
    fn answers_compile(&self, result: &CheckResult) -> bool {
        todo!()
    }

    /// Whether `result` answers any whole check on this tree: the design check, any declared check (strict or doc-deferred), or any built-in compile, downstream consumer, rustdoc, or doctest check.
    #[must_use]
    pub fn answers_any(&self, result: &CheckResult) -> bool {
        todo!()
    }

    /// Compile-only library/binary check (`cargo_dep_<consumer>`) for one Cargo deliverable without `--all-targets`.
    fn dep_compile_of(&self, consumer: NodeKey, target: CheckTarget) -> Option<CheckAsk> {
        todo!()
    }

    /// Built-in crate test check (`cargo test --manifest-path <dir>/Cargo.toml`) for `deliverable`.
    fn test_of(
        &self,
        deliverable: NodeKey,
        lint_relaxation: LintRelaxation,
        target: CheckTarget,
    ) -> Option<CheckAsk> {
        todo!()
    }

    /// Picks the primary Cargo deliverable for a worker's shorthand `"compile"`, `"test"`, `"doc"`, or `"doctest"` check: its own, else one its outputs are in, else one its grant covers.
    fn primary_cargo_deliverable(&self, ctx: &WorkerCheckContext) -> Option<NodeKey> {
        todo!()
    }

    /// Resolves a worker's `check` call against this tree and its task context:
    /// - `"compile"` (and `cargo_check_<id>`): lint-capped `cargo check --all-targets` on the crate, preserving `target`.
    /// - `"test"` (and `cargo_test_<id>`): `cargo test` on the crate (lint-capped while `todo!()` stubs or open covered tasks remain), preserving `target`.
    /// - `"doc"` (and `cargo_doc_<id>`): package-scoped strict `cargo doc --no-deps` (`RUSTDOCFLAGS="-D warnings"` plus rendered HTML `[<code>...</code>]` bracket scan) on the crate, preserving `target`.
    /// - `"doctest"` (and `cargo_doctest_<id>`): package-scoped `cargo test --doc` on the crate when it has a doctestable library target, preserving `target`.
    /// - `"verify"`: runs the reachable verification stage (`compile_run_of` while `todo!()` stubs or open covered tasks remain, else full `run_of`), preserving `target` filter words.
    /// - `cargo_dep_<id>`: lint-capped `cargo check` (without `--all-targets`) on any workspace Cargo consumer, preserving `target`.
    /// - Project-declared checks: routes checks of `own_deliverable` (when `compile_only_own`) or `open_covered` deliverables to `compile_of`, and defers doc lints on Cargo lint/gate/test checks of `own_deliverable` (when `defer_doc_lints` is true) or `deferred_doc_deliverables`, preserving `target`.
    ///
    /// # Errors
    /// The tree declares no such check, or its design does not read.
    pub fn ask_for_worker(
        &self,
        call: CheckCall,
        ctx: &WorkerCheckContext,
    ) -> Result<CheckAsk, RunError> {
        todo!()
    }

    /// Resolves a project-declared check against a worker's task context (compile-only rerouting, open covered deliverables, and doc-lint deferral).
    fn resolve_declared_for_worker(
        &self,
        found: &Declared,
        target: CheckTarget,
        ctx: &WorkerCheckContext,
    ) -> CheckAsk {
        todo!()
    }

    /// Resolves built-in worker shorthand checks (`compile`, `test`, `doc`, `doctest`, `verify`, `cargo_check_*`, `cargo_doc_*`, `cargo_doctest_*`, `cargo_dep_*`, `cargo_test_*`).
    fn resolve_builtin_for_worker(
        &self,
        name: &CheckName,
        target: CheckTarget,
        ctx: &WorkerCheckContext,
    ) -> Option<CheckAsk> {
        todo!()
    }

    /// Names of checks available to a worker in `ctx`, for `NoSuchCheck` error hints.
    fn worker_available_check_names(
        &self,
        declared: &[Declared],
        ctx: &WorkerCheckContext,
    ) -> Vec<CheckName> {
        todo!()
    }

    /// The ask of `call` on this tree: the design check with its scope, which its run resolves against the design it reads, or a declared check as this tree declares it, with the call's target added to its arguments.
    ///
    /// # Errors
    /// The tree declares no such check, or its design does not read.
    pub fn ask(&self, call: CheckCall) -> Result<CheckAsk, RunError> {
        todo!()
    }

    /// The checks the tree declares.
    pub(crate) fn declared(&self) -> Result<&[Declared], RunError> {
        todo!()
    }

    /// The ask `asked` on this tree.
    fn asking(&self, asked: Asked) -> CheckAsk {
        todo!()
    }

    /// The digest of the tree, the read commit and the ignored files it stands on, which a result holds to say what it ran on.
    pub(crate) fn digest(&self) -> Digest {
        todo!()
    }

    /// The checkout whose ignored files a declared check copies in.
    pub(crate) fn dir(&self) -> &Path {
        todo!()
    }

    /// The entries its design declares ephemeral.
    pub(crate) fn ephemeral(&self) -> &[RepoEntry] {
        todo!()
    }

    /// The tree.
    pub(crate) fn tree(&self) -> &TreeId {
        todo!()
    }

    /// The view it stands on, which the fork base reads.
    pub(crate) fn on(&self) -> &ViewCommit {
        todo!()
    }

    /// The commit its tree is, which a slot stages as HEAD.
    pub(crate) fn head(&self) -> &ReadCommit {
        todo!()
    }

    /// The digest of the ignored files a stage copies in, as they stood when it was made.
    pub(crate) fn included(&self) -> Digest {
        todo!()
    }

    /// Whether the tree is its commit's own.
    pub(crate) fn own(&self) -> bool {
        todo!()
    }
}

/// How a declared Cargo check relaxes lints during pre-settle stages.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum LintRelaxation {
    /// Enforces every configured lint strictly.
    #[default]
    None,
    /// Silences all rustc lints via `RUSTFLAGS="--cap-lints=allow"`.
    CapAll,
    /// Defers documentation lints (`fair_layer::DEFERRED_DOC_LINTS`) on Cargo lint/gate/test runs.
    DeferDocs,
}

impl LintRelaxation {
    /// Whether this relaxation weakens strict lint enforcement.
    pub(crate) const fn is_relaxed(self) -> bool {
        todo!()
    }
}

/// Rendered rustdoc HTML targets to scan after `cargo doc --no-deps` exits 0.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) struct DocScan {
    /// Repo-relative directory holding the checked `Cargo.toml` (empty for a root manifest).
    pub(crate) manifest_dir: String,
    /// Sorted, deduplicated snake-case rustdoc output directory names under `<target>/doc/`.
    pub(crate) crates: Vec<String>,
}

/// A check as a tree declares it: its name, its program and its arguments, the deliverable it belongs to, and any deliverables a root-level check targets by shipped path.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(from = "SavedDeclared")]
pub(crate) struct Declared {
    pub(crate) name: CheckName,
    pub(crate) program: String,
    pub(crate) args: Vec<String>,
    pub(crate) of: Option<NodeKey>,
    #[serde(default)]
    pub(crate) targets: Vec<NodeKey>,
    /// How lints are relaxed when this check runs.
    #[serde(default)]
    pub(crate) lint_relaxation: LintRelaxation,
    /// Extra flags appended to `RUSTDOCFLAGS` when this check runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) rustdocflags: Option<String>,
    /// Rendered rustdoc HTML directories to scan for literal `[<code>...</code>]` links after `cargo doc` exits 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) doc_scan: Option<DocScan>,
}

/// Persisted wire shape of [`Declared`], migrating legacy `cap_lints: true` and `doc_crate` records.
#[derive(Deserialize)]
struct SavedDeclared {
    name: CheckName,
    program: String,
    args: Vec<String>,
    of: Option<NodeKey>,
    #[serde(default)]
    targets: Vec<NodeKey>,
    #[serde(default)]
    lint_relaxation: Option<LintRelaxation>,
    #[serde(default)]
    cap_lints: bool,
    #[serde(default)]
    rustdocflags: Option<String>,
    #[serde(default)]
    doc_scan: Option<DocScan>,
    #[serde(default)]
    doc_crate: Option<String>,
}

/// Extracts the repo-relative crate directory from `--manifest-path` when migrating legacy `doc_crate` records.
fn legacy_manifest_dir(args: &[String]) -> String {
    todo!()
}

impl From<SavedDeclared> for Declared {
    fn from(saved: SavedDeclared) -> Declared {
        todo!()
    }
}

/// Whether root-level check `check` (`check.of.is_none()`) has a path argument targeting `ship`.
fn root_check_targets_ship(check: &DeclaredCheck, ship: &str) -> bool {
    todo!()
}

/// Names of declared checks in `deliverables` targeting `deliverable` (either explicitly via `of`
/// or as a root-level check whose arguments point at `deliverable`'s shipped path).
#[must_use]
pub fn declared_checks_for(
    deliverables: &fair_lang::Deliverables,
    deliverable: NodeKey,
) -> Vec<CheckName> {
    todo!()
}

impl Declared {
    /// Builds a resolved check entry, mapping root-level checks (`of == None`) onto every deliverable whose shipped path falls under a path argument of the check.
    fn of(check: &DeclaredCheck, deliverables: &fair_lang::Deliverables) -> Declared {
        todo!()
    }

    /// Whether it builds in the shared target.
    pub(crate) fn builds(&self) -> bool {
        todo!()
    }

    /// Whether it invokes `cargo clippy`.
    pub(crate) fn is_cargo_clippy(&self) -> bool {
        todo!()
    }

    /// Whether it invokes a Cargo lint check (`cargo clippy` or `cargo ... --lint`).
    pub(crate) fn is_cargo_lint(&self) -> bool {
        todo!()
    }

    /// Whether it runs Cargo lints/tests where documentation lints can be deferred.
    pub(crate) fn can_defer_docs(&self) -> bool {
        todo!()
    }
}

/// One resolved check asked on a tree, internal to this crate.
#[derive(Clone, Debug)]
pub(crate) enum Asked {
    Design {
        scope: Option<NodePath>,
    },
    Declared {
        declared: Declared,
        target: CheckTarget,
    },
    Run {
        stage: StageKey,
        compile_only: bool,
        target: CheckTarget,
    },
}

/// A call asked on a tree, its declared check resolved once to the check the tree declares. Made by [`CheckOn`]'s ask methods.
#[derive(Clone, Debug)]
pub struct CheckAsk {
    pub(crate) on: CheckOn,
    pub(crate) asked: Asked,
}

/// The tree and the commit it is asked on.
impl fair_base::Parts<ObjectId> for CheckAsk {
    fn parts(&self, each: &mut dyn FnMut(ObjectId)) {
        todo!()
    }
}

impl CheckAsk {
    /// The check it asks.
    #[must_use]
    pub fn check(&self) -> CheckId {
        todo!()
    }

    /// Defers documentation lints when this ask is a strict Cargo lint or test check. Returns all other asks unchanged.
    #[must_use]
    pub fn deferring_docs(mut self) -> CheckAsk {
        todo!()
    }

    /// What whoever waits on it hears when the host that runs it is gone.
    #[must_use]
    pub fn lost(&self) -> CheckResult {
        todo!()
    }

    /// Whether this ask runs in relaxed mode (`CapAll` or `DeferDocs` for declared checks, `compile_only` for stage runs).
    pub(crate) fn relaxed(&self) -> bool {
        todo!()
    }

    /// The folder or node a design check is narrowed to; none for the whole one and for any other ask.
    pub(crate) fn scope(&self) -> Option<&NodePath> {
        todo!()
    }

    /// The call it answers, its declared check named again, which its result holds.
    pub(crate) fn call(&self) -> Called {
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::fmt::Write as _;
    use std::process::Command;
    use std::time::Duration;

    use fair_form::{Json, Whole};
    use fair_layer::engine::InUse;
    use fair_os::{Disk, Processes, Run, Runner as _, Scratch, WholeFile as _};
    use fair_project::{GitCaller, Identity, Opening};

    #[test]
    fn checks_shares_declarations_across_two_hundred_asks_without_cloning_them() {
        todo!()
    }

    fn init_check_repo(dir: &std::path::Path, files: &[(&str, &str)], opening: &Opening) {
        todo!()
    }

    #[test]
    fn root_declared_checks_match_deliverables_under_their_path_argument() {
        todo!()
    }

    #[test]
    fn manifest_path_deps_extracts_direct_path_dependencies() {
        todo!()
    }

    fn worker_check_fixture() -> (Scratch, CheckOn, NodeKey, NodeKey) {
        todo!()
    }

    #[test]
    fn ask_for_worker_resolves_skeleton_compile_and_dep_checks() {
        todo!()
    }

    #[test]
    fn ask_for_worker_resolves_bodies_test_and_verify_with_relaxed_isolation() {
        todo!()
    }

    #[test]
    fn ask_for_worker_forwards_verify_target_words_without_answering_full_verify() {
        todo!()
    }

    #[test]
    fn ask_for_worker_resolves_adapters_code_lint_to_test_clippy() {
        todo!()
    }

    #[test]
    fn deferring_docs_relaxes_clippy_asks_and_worker_context_only() {
        todo!()
    }

    #[test]
    fn worker_context_defer_doc_lints_relaxes_own_lint_gate_and_test_only() {
        todo!()
    }

    #[test]
    fn deferred_doc_deliverables_relaxes_covered_clippy_checks() {
        todo!()
    }

    #[test]
    fn doc_of_builds_strict_package_scoped_rustdoc_and_resolves_for_worker() {
        todo!()
    }

    #[test]
    fn doc_of_omits_package_flag_for_virtual_workspace_manifest() {
        todo!()
    }

    #[test]
    fn defer_doc_lints_covers_unscoped_root_clippy_checks_for_cargo_deliverables() {
        todo!()
    }

    #[test]
    fn legacy_cap_lints_json_decodes_to_cap_all_and_answers_compile() {
        todo!()
    }

    #[test]
    fn answers_any_keeps_whole_doc_and_deferred_clippy_results() {
        todo!()
    }

    #[test]
    fn doctest_of_and_doc_crate_resolve_for_worker_and_answers_any() {
        todo!()
    }

    #[test]
    fn closed_covered_resolves_worker_shorthands_in_multi_crate_repo() {
        todo!()
    }

    #[test]
    fn declared_checks_for_matches_split_and_equals_manifest_paths() {
        todo!()
    }

    fn setup_manifest_targets_repo() -> (Scratch, Repository, fair_project::ViewCommit) {
        todo!()
    }

    #[test]
    fn manifest_parsing_handles_bin_only_doctest_false_and_custom_lib() {
        todo!()
    }

    #[test]
    fn legacy_doc_crate_migrates_into_doc_scan() {
        todo!()
    }
}
