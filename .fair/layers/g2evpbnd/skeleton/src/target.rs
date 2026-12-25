use std::collections::{BTreeMap, BTreeSet, VecDeque};

use fair_base::{
    Codes, CrateName, Files, FilesAs as _, FolderPath, Located, Name, NodeKey, PartKey, RepoDir,
    RepoEntry, RepoPath,
};
use fair_code::Manifest;
use fair_lang::{
    Covering, DeliverableOf, Design, FieldType, KindDecl, KindField, KindName, LayerName, NodeName,
    PlainFolder,
};
use fair_layer::engine::LayerOf;
use fair_layer::{
    AnyKind, Findings, GapClass, LayerError, Over, StageProgram, Target, TargetKind, UnitKey,
};
use fair_rust_tests::{ACCEPTED_TESTS, slug_of_dir};

use crate::adapters::AdaptersLayer;
use crate::oracle::OracleLayer;
use crate::probes::scope::ProbeLayer;
use crate::suite::{
    BoundaryRule, NegativeSpec, PlainText, SuiteFileFault, VectorSpec, derived_negatives_for,
    derived_obligations_for, derived_vectors_for, parse_boundaries, parse_negative,
    parse_obligations, parse_vectors,
};
use crate::verdict::VerifyVerdict;
use crate::{LoweredMachine, lower_machine};

/// Layer 1 name (`oracle`): deterministic oracle generation and upward `.fair` verification gate.
pub(crate) const ORACLE_LAYER: LayerName = fair_base::fixed!(LayerName, "oracle");
/// Layer 2 name (`adapters`): thin target-language verification harnesses and result checking.
pub(crate) const ADAPTERS_LAYER: LayerName = fair_base::fixed!(LayerName, "adapters");

/// Conventional oracle-owned concrete vector suite filename under a `deliver.verify` folder.
pub(crate) const VECTORS_FILE: &str = "vectors.jsonl";
/// Conventional oracle-owned negative rejection suite filename under a `deliver.verify` folder.
pub(crate) const NEGATIVE_FILE: &str = "negative.jsonl";
/// Deterministically generated `.fair` call-boundary rules filename under a `deliver.verify` folder.
pub(crate) const BOUNDARIES_FILE: &str = "boundaries.tsv";
/// Deterministically generated `.fair` + `std.*` verification obligations filename.
pub(crate) const OBLIGATIONS_FILE: &str = "obligations.jsonl";

/// Findings declared by the unified verification target (`deliver.verify`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Codes)]
#[codes(word = "verify")]
pub enum VerifyFinding {
    /// A lowered state machine violates a safety or reachability property.
    #[codes(code = "violation", severity = Error)]
    Violation,
    /// A non-terminal reachable state has no outgoing transition (deadlock).
    #[codes(code = "deadlock", severity = Warning)]
    Deadlock,
    /// An execution trace step violates the lowered state machine specification.
    #[codes(code = "trace_mismatch", severity = Error)]
    TraceMismatch,
    /// One or more reachable machine transitions were not exercised by the verified execution traces.
    #[codes(code = "uncovered_transition", severity = Warning)]
    UncoveredTransition,
    /// Checked-in `.tla` or `.cfg` output has drifted from the deterministic lowering.
    #[codes(code = "stale", severity = Error)]
    Stale,
    /// The declared `deliver.verify` folder overlaps a code `src/` tree or another auxiliary target.
    #[codes(code = "partition", severity = Error)]
    Partition,
    /// A concrete `.fair` input/output vector disagrees with `fair-interp` or with observed adapter results.
    #[codes(code = "vector_mismatch", severity = Error)]
    VectorMismatch,
    /// A negative compile-time or API rejection case expected to be rejected was accepted.
    #[codes(code = "negative_accepted", severity = Error)]
    NegativeAccepted,
    /// A source file or package outside allowed callers referenced a restricted cross-deliverable symbol or dependency.
    #[codes(code = "boundary_violation", severity = Error)]
    BoundaryViolation,
    /// An upward carry (`Direction::Back`) edited `.fair` in a way that disagrees with the verification suite.
    #[codes(code = "back_disagreement", severity = Error)]
    BackDisagreement,
    /// A delivered package exports a private `.fair` symbol or leaks fields/variants of a `pub opaque` type.
    #[codes(code = "surface_violation", severity = Error)]
    SurfaceViolation,
    /// A delivered package's exported surface fails to satisfy a dependent consumer package's references or compilation contract.
    #[codes(code = "surface_mismatch", severity = Error)]
    SurfaceMismatch,
    /// A deterministically derived verification obligation in `obligations.jsonl` failed.
    #[codes(code = "obligation_failed", severity = Error)]
    ObligationFailed,
    /// Verification lacks an observation for an assigned requirement.
    #[codes(code = "partial_coverage", severity = Error)]
    PartialCoverage,
    /// A production module contains `unsafe`, `#[allow(...)]`, unguarded panics, or silent error drops.
    #[codes(code = "hygiene_violation", severity = Error)]
    HygieneViolation,
    /// The result of a world probe, including an optional unavailable observation.
    #[codes(code = "probe_observation", severity = Note)]
    ProbeObservation,
    /// A real-world probe command failed or a required observation is missing.
    #[codes(code = "probe_failed", severity = Error)]
    ProbeFailed,
    /// A real-world probe observation contradicted a declared expectation, `observed.fact`, or rule.
    #[codes(code = "probe_contradiction", severity = Error)]
    ProbeContradiction,
    /// A `design/meta/probes.tsv` or `sizes.tsv` table has a mismatched version header.
    #[codes(code = "probe_version", severity = Error)]
    ProbeVersion,
    /// A `deliver.verify` sets `rust_tests`, whose generated tests are gone: the `accepted_tests` layer writes a covered crate's tests unless the verify turns it off.
    #[codes(code = "rust_tests_retired", severity = Error)]
    RustTestsRetired,
    /// A covered machine or declared verification item has no `verifies` tie row.
    #[codes(code = "verify_uncovered", severity = Warning)]
    VerifyUncovered,
    /// A `verifies` tie row points to a missing design node or missing verification file.
    #[codes(code = "verify_dangling", severity = Error)]
    VerifyDangling,
    /// A tie row points at no check that holds a statement of its node: a `verifies` row to `obligations.jsonl` or to a hook, which no check runs, or to a negative of a statement, which an earlier tool or revision wrote and nothing removes in silence.
    #[codes(code = "unheld_tie", severity = Gap)]
    UnheldTie,
    /// A verification adapter omitted a required spec, emitted an unknown spec id, or lacked a result header.
    #[codes(code = "coverage_missing", severity = Error)]
    CoverageMissing,
    /// What the design states that the tool does not check: a covered machine whose model check a bound cut or whose checker could not run. A gap in the tool, no fault of the design or the crate.
    #[codes(code = "unchecked", severity = Gap)]
    Unchecked,
    /// A code deliverable no `deliver.verify` covers: no carry writes or runs a check of it, so nothing checks its statements. The design's choice, no fault of the design or of the tool; a `deliver.verify` whose `covers` reaches it would check it.
    #[codes(code = "unverified_crate", severity = Gap)]
    UnverifiedCrate,
    /// A statement of a crate a `deliver.verify` with `accepted_tests` covers has no accepted test after its last round: the judge upheld a counterexample against its tests, or confirmed no wrong patch they caught.
    #[codes(code = "unaccepted", severity = Error)]
    Unaccepted,
    /// A statement of a crate a `deliver.verify` with `accepted_tests` covers has no Rust item tied to it, so no test can claim it.
    #[codes(code = "untied_statement", severity = Error)]
    UntiedStatement,
    /// The code breaks a statement of a crate a `deliver.verify` with `accepted_tests` covers: a
    /// claiming test fails on it, and the judge ruled the code at fault.
    #[codes(code = "code_breaks_statement", severity = Error)]
    CodeBreaks,
    /// A result fails an accepted test of a statement it does not change, in a crate a
    /// `deliver.verify` with `accepted_tests` covers.
    #[codes(code = "accepted_test_fails", severity = Error)]
    AcceptedTestFails,
}

impl VerifyFinding {
    /// What a failing finding of `code` asks: coverage the adapters owe, an observation the
    /// checks cannot make, or else a fault the worker must fix.
    pub(crate) fn gap_class(code: &'static fair_base::DeclaredCode) -> GapClass {
        todo!()
    }
}

/// The conformance adapters of a `deliver.verify`: programs in its folder, each of which drives the built program and writes a versioned result file (`# fair-trace 1`, `# fair-vector-results 1`, or `# fair-negative-results 1`) to the path it is given.
static VERIFY_ADAPTERS: KindField = KindField {
    name: fair_base::fixed!(Name, "adapters"),
    ty: FieldType::texts(),
    about: "the verification adapters, each a program in the verify folder that is run with one argument, the path of the versioned output it writes",
};

/// Additional Rust crate dependencies and features for verification adapters, each written
/// `"crate"` (helper crate) or `"crate/feature"` (enable a feature on a reached or helper crate).
static VERIFY_DEPS: KindField = KindField {
    name: fair_base::fixed!(Name, "deps"),
    ty: FieldType::texts(),
    about: "additional crates and features for verification adapters, each `crate` or `crate/feature`",
};

/// A retired setting, declared so a design that still sets it is told what replaced it.
pub(crate) static RUST_TESTS: KindField = KindField {
    name: fair_base::fixed!(Name, "rust_tests"),
    ty: FieldType::bool(false),
    about: "retired: no tests are generated; agents write each covered crate's tests unless `accepted_tests = false`",
};

/// The `deliver.verify` deliverable kind: a unified bidirectional verification folder holding lowered TLA+ specs, concrete vectors, negative invariants, call/dependency boundaries, world probes, and runnable verification adapters.
static VERIFY_KIND: KindDecl<PlainFolder, Covering> = KindDecl {
    name: fair_base::fixed!(KindName, "verify"),
    about: "a unified bidirectional verification folder holding lowered TLA+ specs, concrete vectors, negative invariants, call and dependency boundaries, world probes, and verification adapters",
    fields: &[&VERIFY_ADAPTERS, &VERIFY_DEPS, &RUST_TESTS, &ACCEPTED_TESTS],
    scope: Covering,
    form: PlainFolder,
    codes: VerifyFinding::DECLARED,
};

/// One machine a `deliver.model` covers: its key, where it is declared, every node declared inside it, and its lowering.
pub(crate) struct CoveredMachine {
    pub(crate) key: NodeKey,
    pub(crate) at: Located,
    pub(crate) nodes: BTreeSet<NodeKey>,
    pub(crate) lowered: LoweredMachine,
}

impl CoveredMachine {
    /// Deterministic unit key for this covered machine in the `oracle` layer.
    pub(crate) fn unit_key(&self) -> UnitKey {
        todo!()
    }

    /// Each verdict stated at this machine's declaration.
    pub(crate) fn state(
        &self,
        verdicts: impl IntoIterator<Item = VerifyVerdict>,
        found: &mut Findings,
    ) {
        todo!()
    }
}

/// One verification adapter and the exact slice of covered nodes it verifies.
#[derive(Clone, Debug)]
pub(crate) struct AdapterTarget {
    /// Path relative to repository root (`verify/adapters/<slug>` for an automatic adapter of a
    /// non-Rust deliverable, or an explicit one such as `verify/run.sh`).
    pub(crate) path: RepoPath,
    /// `true` when auto-derived from `deliver.verify` ↔ `deliver.code` overlap; `false` when declared in `adapters = { ... }`.
    pub(crate) auto: bool,
    /// Whether `path` exists in the current revision's files.
    pub(crate) exists: bool,
    /// Overlapping `deliver.code` slug and directory when auto-derived.
    pub(crate) code_deliverable: Option<(String, RepoDir)>,
    /// Overlapping `deliver.code` deliverable key when auto-derived.
    pub(crate) code_deliverable_key: Option<NodeKey>,
    /// Transitive upstream `deliver.code` deliverable keys that `code_deliverable_key` depends on (via Cargo path deps or `.fair` imports).
    pub(crate) upstream_deliverable_keys: BTreeSet<NodeKey>,
    /// Covered design nodes belonging to this target's slice.
    pub(crate) nodes: BTreeSet<NodeKey>,
}

impl AdapterTarget {
    /// Builds the [`StageProgram`] that runs this verification target.
    pub(crate) fn to_program(&self) -> StageProgram {
        todo!()
    }
}

/// Derived suites computed once per non-ephemeral [`VerifyShape`] from the revision's design.
pub(crate) struct DerivedSuites {
    pub(crate) vectors: Vec<VectorSpec>,
    pub(crate) negatives: Vec<NegativeSpec>,
    pub(crate) obligations: Vec<fair_lang::DerivedObligation>,
}

impl DerivedSuites {
    /// Derives the design's vector, negative, and obligation suites for `deliverable`.
    pub(crate) fn of(design: &Design, deliverable: &fair_lang::Deliverable) -> Self {
        todo!()
    }
}

pub(crate) fn is_ephemeral(design: &Design, folder: &RepoDir) -> bool {
    todo!()
}

/// Shared reading of one `deliver.verify` for both `oracle` and `adapters` layers.
pub(crate) struct VerifyShape {
    pub(crate) folder: RepoDir,
    pub(crate) ephemeral: bool,
    pub(crate) machines: Vec<CoveredMachine>,
    pub(crate) adapter_targets: Vec<AdapterTarget>,
    pub(crate) vectors_path: Option<RepoPath>,
    pub(crate) vectors: Vec<VectorSpec>,
    pub(crate) vectors_fault: Option<SuiteFileFault>,
    pub(crate) negative_path: Option<RepoPath>,
    pub(crate) negatives: Vec<NegativeSpec>,
    pub(crate) negatives_fault: Option<SuiteFileFault>,
    pub(crate) boundaries_path: Option<RepoPath>,
    pub(crate) boundaries: Vec<BoundaryRule>,
    pub(crate) boundaries_fault: Option<SuiteFileFault>,
    pub(crate) obligations_path: Option<RepoPath>,
    pub(crate) obligations: Vec<fair_lang::DerivedObligation>,
    pub(crate) obligations_fault: Option<SuiteFileFault>,
    pub(crate) derived: Option<DerivedSuites>,
    pub(crate) suite_nodes: BTreeSet<NodeKey>,
}

impl VerifyShape {
    /// Explicit adapters always run. Legacy automatic adapters run when present.
    pub(crate) fn runnable_adapters(&self) -> Vec<StageProgram> {
        todo!()
    }

    /// Finds the [`AdapterTarget`] matching `path`.
    pub(crate) fn adapter_for(&self, path: &RepoPath) -> Option<&AdapterTarget> {
        todo!()
    }

    /// Deterministic unit key for an adapter target.
    pub(crate) fn adapter_unit_key(&self, target: &AdapterTarget) -> Option<UnitKey> {
        todo!()
    }

    pub(crate) fn file_path(&self, rel: &str) -> RepoPath {
        todo!()
    }

    pub(crate) fn tla_path(&self, module_name: &str) -> RepoPath {
        todo!()
    }

    pub(crate) fn cfg_path(&self, module_name: &str) -> RepoPath {
        todo!()
    }

    /// Whether `path` is owned by the `oracle` layer (not editable by `adapters`).
    pub(crate) fn is_oracle_path(&self, path: &RepoPath) -> bool {
        todo!()
    }
}

/// Resolves a node reference string (either a `NodeKey` or a `.fair` `NodeName`) in `design`.
pub(crate) fn resolve_node_ref(design: &Design, raw: &str) -> Option<NodeKey> {
    todo!()
}

/// Reads the shared [`VerifyShape`] of a `deliver.verify` deliverable at `over`.
pub(crate) fn shape_of(
    over: &Over<'_>,
    own: DeliverableOf<'_, PlainFolder, Covering>,
) -> Result<VerifyShape, LayerError> {
    todo!()
}

/// The shape of the `deliver.verify` deliverable `deliverable` of `design`, which ships `folder`,
/// in `files`.
///
/// # Errors
/// A suite file or an adapter's file does not read.
pub(crate) fn read_shape(
    design: &Design,
    files: &dyn Files,
    deliverable: &fair_lang::Deliverable,
    folder: RepoDir,
) -> Result<VerifyShape, LayerError> {
    todo!()
}

/// Collects every design node key referenced by parsed on-disk suite files.
fn collect_suite_nodes(
    design: &Design,
    vectors: &[VectorSpec],
    negatives: &[NegativeSpec],
    boundaries: &[BoundaryRule],
    obligations: &[fair_lang::DerivedObligation],
) -> BTreeSet<NodeKey> {
    todo!()
}

/// One machine `deliverable` covers in `design`, before TLA+ lowering.
struct CoveredMachineSpec {
    key: NodeKey,
    at: Located,
    nodes: BTreeSet<NodeKey>,
    spec: fair_lang::MachineSpec,
}

/// Returns every machine covered by `deliverable` in `design`, with its key, declaration location,
/// inner node keys, and spec (without lowering TLA+).
fn covered_machines(
    design: &Design,
    deliverable: &fair_lang::Deliverable,
) -> Vec<CoveredMachineSpec> {
    todo!()
}

/// Collects every node with at least one machine, vector, negative, or obligation derived from
/// `design` alone (independent of on-disk suite caches).
fn verifiable_nodes_of(
    design: &Design,
    deliverable: &fair_lang::Deliverable,
    derived: &DerivedSuites,
) -> BTreeSet<NodeKey> {
    todo!()
}

/// Computes transitive upstream `deliver.code` keys (via Cargo path deps and `.fair` imports)
/// for every `deliver.code` deliverable, building direct edges once before traversing.
fn upstream_code_map(
    design: &Design,
    files: &dyn Files,
    code_delivs: &[&fair_lang::Deliverable],
    cargo_toml: &RepoPath,
) -> Result<BTreeMap<NodeKey, BTreeSet<NodeKey>>, LayerError> {
    todo!()
}

/// One non-`ties_only` `deliver.code` deliverable reached by an auto-derived adapter of a
/// `deliver.verify`, answered from the design alone.
struct ReachedCode {
    key: NodeKey,
    dir: RepoDir,
    slug: String,
    nodes: BTreeSet<NodeKey>,
}

/// Returns every non-`ties_only` `deliver.code` deliverable that an auto-derived adapter of
/// `deliverable` reaches, derived from `design` alone.
fn reached_code_deliverables(
    design: &Design,
    deliverable: &fair_lang::Deliverable,
    derived: &DerivedSuites,
) -> Vec<ReachedCode> {
    todo!()
}

/// Collects every node key in the folders of `seed_nodes` and `seed_folders` plus all folders
/// transitively imported by them, so suites regenerate whenever any referenced type,
/// constant, or helper changes.
pub(crate) fn transitive_folder_nodes(
    design: &Design,
    seed_nodes: impl IntoIterator<Item = NodeKey>,
    seed_folders: impl IntoIterator<Item = FolderPath>,
) -> BTreeSet<NodeKey> {
    todo!()
}

/// Each `deliver.code` deliverable of `design` that is not `ties_only` and ships a folder, with
/// its folder.
pub(crate) fn carried_code(
    design: &Design,
) -> impl Iterator<Item = (&fair_lang::Deliverable, RepoDir)> {
    todo!()
}

fn ties_only(code: &fair_lang::Deliverable) -> bool {
    todo!()
}

pub(crate) fn code_folders(
    design: &Design,
) -> impl Iterator<Item = (&fair_lang::Deliverable, RepoDir)> {
    todo!()
}

/// The whole code deliverable a report of its statements names.
pub(crate) struct CodeScope {
    pub(crate) key: NodeKey,
    pub(crate) dir: RepoDir,
    pub(crate) nodes: BTreeSet<NodeKey>,
    pub(crate) ties_only: bool,
}

impl CodeScope {
    pub(crate) fn named(design: &Design, asked: &str) -> Result<Self, crate::NoAccount> {
        todo!()
    }

    fn of(design: &Design, code: &fair_lang::Deliverable, dir: RepoDir) -> Self {
        todo!()
    }
}

/// Declared assignments include explicit adapters even where the oracle has no automatic target.
pub(crate) fn verification_scopes(
    design: &Design,
) -> impl Iterator<Item = (&fair_lang::Deliverable, RepoDir, BTreeSet<String>)> {
    todo!()
}

/// Each code deliverable of `design` that is not `ties_only` and ships a folder whose nodes no
/// `deliver.verify`'s `covers` reaches, with the line that declares it, its folder and its nodes.
pub(crate) fn unverified_code(design: &Design) -> Vec<(Located, RepoDir, BTreeSet<NodeKey>)> {
    todo!()
}

/// The nodes of `design` that every one of `holders` holds.
fn nodes_held<'a>(
    design: &'a Design,
    holders: &'a [&fair_lang::Deliverable],
) -> impl Iterator<Item = NodeKey> + 'a {
    todo!()
}

/// Derives adapter targets: explicit `adapters = { ... }` entries when configured, otherwise
/// one adapter `<verify>/adapters/<slug>` for each deliverable returned by
/// [`reached_code_deliverables`]. A crate that ships a `Cargo.toml` takes one only where that file
/// is in the tree, so no worker is asked to write an adapter of a Rust crate.
fn build_adapter_targets(
    design: &Design,
    files: &dyn Files,
    deliverable: &fair_lang::Deliverable,
    folder: &RepoDir,
    derived: Option<&DerivedSuites>,
    explicit_adapters: &[RepoPath],
) -> Result<Vec<AdapterTarget>, LayerError> {
    todo!()
}

struct OptionalSuite<T> {
    path: Option<RepoPath>,
    items: Vec<T>,
    fault: Option<SuiteFileFault>,
}

fn read_optional_suite_from<T>(
    files: &dyn Files,
    folder: &RepoDir,
    rel: &str,
    parse: fn(&str) -> Result<Vec<T>, SuiteFileFault>,
) -> Result<OptionalSuite<T>, LayerError> {
    todo!()
}

/// The unified bidirectional verification target (`deliver.verify`):
/// Oracle, adapters and independent world probes.
#[derive(Clone, Copy, Debug, Default)]
pub struct Verify;

impl Target for Verify {
    fn kinds(&self) -> Vec<AnyKind> {
        todo!()
    }
}

/// The kind `deliver.verify`.
fn verify_kinds() -> Vec<AnyKind> {
    todo!()
}
