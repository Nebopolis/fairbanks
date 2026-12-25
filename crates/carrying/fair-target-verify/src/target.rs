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
    /// A recorded step departs from its state machine: the design, the code or the recording is wrong.
    #[codes(code = "trace_mismatch", severity = Error)]
    TraceMismatch,
    /// A recording, or a line of it, does not read as steps of the design's machines.
    #[codes(code = "trace_unread", severity = Error)]
    TraceUnread,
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
    /// checks cannot make, a mismatch whose wrong side is not known, or else a fault the worker
    /// must fix.
    pub(crate) fn gap_class(code: &'static fair_base::DeclaredCode) -> GapClass {
        if code == VerifyFinding::CoverageMissing.declared() {
            GapClass::Owed
        } else if code == VerifyFinding::PartialCoverage.declared() {
            GapClass::Unsupported
        } else if code == VerifyFinding::TraceMismatch.declared() {
            GapClass::Investigate
        } else {
            GapClass::Fix
        }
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
        format!("machine:{}", self.lowered.module_name)
            .parse::<UnitKey>()
            .unwrap_or(fair_base::fixed!(UnitKey, "machine"))
    }

    /// Each verdict stated at this machine's declaration.
    pub(crate) fn state(
        &self,
        verdicts: impl IntoIterator<Item = VerifyVerdict>,
        found: &mut Findings,
    ) {
        for verdict in verdicts {
            let text = verdict.to_string();
            let subject = verdict
                .subject()
                .map_or(fair_base::StatedSubject::WHOLE, |k| {
                    fair_base::StatedSubject::row(crate::oracle::verdict_row_key(k))
                });
            found.finding_at_on(
                verdict.finding.declared(),
                &self.at,
                subject,
                fair_base::said!(text.as_str()),
            );
        }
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
        StageProgram::file(self.path.clone())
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
        Self {
            vectors: derived_vectors_for(design, Some(deliverable)),
            negatives: derived_negatives_for(design, Some(deliverable)),
            obligations: derived_obligations_for(design, Some(deliverable)),
        }
    }
}

pub(crate) fn is_ephemeral(design: &Design, folder: &RepoDir) -> bool {
    design
        .deliverables()
        .ephemeral_folders()
        .contains(&RepoEntry::Dir(folder.clone()))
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
        self.adapter_targets
            .iter()
            .filter(|t| !t.auto || t.exists)
            .map(AdapterTarget::to_program)
            .collect()
    }

    /// Finds the [`AdapterTarget`] matching `path`.
    pub(crate) fn adapter_for(&self, path: &RepoPath) -> Option<&AdapterTarget> {
        self.adapter_targets.iter().find(|t| t.path == *path)
    }

    /// Deterministic unit key for an adapter target.
    pub(crate) fn adapter_unit_key(&self, target: &AdapterTarget) -> Option<UnitKey> {
        let in_deliv = fair_base::InDeliverable::within(&self.folder, &target.path)?;
        Some(UnitKey::of_file(&in_deliv))
    }

    pub(crate) fn file_path(&self, rel: &str) -> RepoPath {
        self.folder
            .resolve_file(rel)
            .unwrap_or_else(|| self.folder.join(&fair_base::fixed!(RepoPath, "spec")))
    }

    pub(crate) fn tla_path(&self, module_name: &str) -> RepoPath {
        self.file_path(&format!("{module_name}.tla"))
    }

    pub(crate) fn cfg_path(&self, module_name: &str) -> RepoPath {
        self.file_path(&format!("{module_name}.cfg"))
    }

    /// Whether `path` is owned by the `oracle` layer (not editable by `adapters`).
    pub(crate) fn is_oracle_path(&self, path: &RepoPath) -> bool {
        if self.vectors_path.as_ref() == Some(path)
            || self.negative_path.as_ref() == Some(path)
            || self.boundaries_path.as_ref() == Some(path)
            || self.obligations_path.as_ref() == Some(path)
        {
            return true;
        }
        let Some(rel) = self.folder.holds(path) else {
            return false;
        };
        let rel_str = rel.as_str();
        rel_str == VECTORS_FILE
            || rel_str == NEGATIVE_FILE
            || rel_str == BOUNDARIES_FILE
            || rel_str == OBLIGATIONS_FILE
            || rel_str.starts_with("probes/")
            || path.extension().is_some_and(|ext| {
                ext.eq_ignore_ascii_case("tla") || ext.eq_ignore_ascii_case("cfg")
            })
    }
}

/// Resolves a node reference string (either a `NodeKey` or a `.fair` `NodeName`) in `design`.
pub(crate) fn resolve_node_ref(design: &Design, raw: &str) -> Option<NodeKey> {
    if let Ok(key) = raw.parse::<NodeKey>()
        && design.node(key).is_some()
    {
        return Some(key);
    }
    if let Ok(name) = raw.parse::<NodeName>()
        && let Ok(key) = design.resolve(&name)
    {
        return Some(key);
    }
    // Field/variant obligation labels look like ``the field `a.b.C.f` `` or ``the variant `a.b.E.v` ``.
    let inner = raw
        .strip_prefix("the field `")
        .or_else(|| raw.strip_prefix("the variant `"))
        .and_then(|s| s.strip_suffix('`'))?;
    let (parent, _) = inner.rsplit_once('.')?;
    let name = parent.parse::<NodeName>().ok()?;
    design.resolve(&name).ok()
}

/// Reads the shared [`VerifyShape`] of a `deliver.verify` deliverable at `over`.
pub(crate) fn shape_of(
    over: &Over<'_>,
    own: DeliverableOf<'_, PlainFolder, Covering>,
) -> Result<VerifyShape, LayerError> {
    read_shape(
        over.design(),
        over.files(),
        own.deliverable(),
        own.ships().clone(),
    )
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
    let ephemeral = is_ephemeral(design, &folder);

    let machines: Vec<CoveredMachine> = covered_machines(design, deliverable)
        .into_iter()
        .map(|m| CoveredMachine {
            key: m.key,
            at: m.at,
            nodes: m.nodes,
            lowered: lower_machine(&m.spec),
        })
        .collect();

    let explicit_adapters: Vec<RepoPath> = (deliverable.texts(&VERIFY_ADAPTERS).iter())
        .filter_map(|written| folder.resolve_file(written))
        .collect();

    let vectors_suite = read_optional_suite_from(files, &folder, VECTORS_FILE, parse_vectors)?;
    let negative_suite = read_optional_suite_from(files, &folder, NEGATIVE_FILE, parse_negative)?;
    let boundaries_suite =
        read_optional_suite_from(files, &folder, BOUNDARIES_FILE, parse_boundaries)?;
    let obligations_suite =
        read_optional_suite_from(files, &folder, OBLIGATIONS_FILE, parse_obligations)?;

    let suite_nodes = collect_suite_nodes(
        design,
        &vectors_suite.items,
        &negative_suite.items,
        &boundaries_suite.items,
        &obligations_suite.items,
    );

    let derived = (!ephemeral).then(|| DerivedSuites::of(design, deliverable));

    let adapter_targets = build_adapter_targets(
        design,
        files,
        deliverable,
        &folder,
        derived.as_ref(),
        &explicit_adapters,
    )?;

    Ok(VerifyShape {
        folder,
        ephemeral,
        machines,
        adapter_targets,
        vectors_path: vectors_suite.path,
        vectors: vectors_suite.items,
        vectors_fault: vectors_suite.fault,
        negative_path: negative_suite.path,
        negatives: negative_suite.items,
        negatives_fault: negative_suite.fault,
        boundaries_path: boundaries_suite.path,
        boundaries: boundaries_suite.items,
        boundaries_fault: boundaries_suite.fault,
        obligations_path: obligations_suite.path,
        obligations: obligations_suite.items,
        obligations_fault: obligations_suite.fault,
        derived,
        suite_nodes,
    })
}

/// Collects every design node key referenced by parsed on-disk suite files.
fn collect_suite_nodes(
    design: &Design,
    vectors: &[VectorSpec],
    negatives: &[NegativeSpec],
    boundaries: &[BoundaryRule],
    obligations: &[fair_lang::DerivedObligation],
) -> BTreeSet<NodeKey> {
    let mut suite_nodes = BTreeSet::new();
    for spec in vectors {
        if let Some(node) = resolve_node_ref(design, &spec.node) {
            suite_nodes.insert(node);
        }
    }
    for spec in negatives {
        if let Some(node) = resolve_node_ref(design, &spec.node) {
            suite_nodes.insert(node);
        }
    }
    for rule in boundaries {
        if let Some(node) = resolve_node_ref(design, &rule.node) {
            suite_nodes.insert(node);
        }
    }
    for ob in obligations {
        if let Some(node) = ob.key.or_else(|| resolve_node_ref(design, &ob.node)) {
            suite_nodes.insert(node);
        }
    }
    suite_nodes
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
    design
        .machines()
        .into_iter()
        .filter_map(|spec| {
            let (key, _) = design.selected(&spec.name)?;
            let part = design.part(&PartKey::Section(key))?;
            if !design.holds_part(deliverable, part) {
                return None;
            }
            let nodes = (design.parts().iter())
                .filter_map(|p| p.as_node())
                .filter(|n| design.declared_in(n.key, key))
                .map(|n| n.key)
                .collect();
            Some(CoveredMachineSpec {
                key,
                at: part.at(),
                nodes,
                spec,
            })
        })
        .collect()
}

/// Collects every node with at least one machine, vector, negative, or obligation derived from
/// `design` alone (independent of on-disk suite caches).
fn verifiable_nodes_of(
    design: &Design,
    deliverable: &fair_lang::Deliverable,
    derived: &DerivedSuites,
) -> BTreeSet<NodeKey> {
    let mut nodes: BTreeSet<NodeKey> = covered_machines(design, deliverable)
        .into_iter()
        .flat_map(|m| std::iter::once(m.key).chain(m.nodes))
        .collect();
    for spec in &derived.vectors {
        if let Some(node) = resolve_node_ref(design, &spec.node) {
            nodes.insert(node);
        }
    }
    for spec in &derived.negatives {
        if let Some(node) = resolve_node_ref(design, &spec.node) {
            nodes.insert(node);
        }
    }
    for ob in &derived.obligations {
        if let Some(node) = ob.key.or_else(|| resolve_node_ref(design, &ob.node)) {
            nodes.insert(node);
        }
    }
    nodes
}

/// Computes transitive upstream `deliver.code` keys (via Cargo path deps and `.fair` imports)
/// for every `deliver.code` deliverable, building direct edges once before traversing.
fn upstream_code_map(
    design: &Design,
    files: &dyn Files,
    code_delivs: &[&fair_lang::Deliverable],
    cargo_toml: &RepoPath,
) -> Result<BTreeMap<NodeKey, BTreeSet<NodeKey>>, LayerError> {
    let mut pkg_to_deliv: BTreeMap<CrateName, NodeKey> = BTreeMap::new();
    let mut raw_path_deps: BTreeMap<NodeKey, BTreeSet<CrateName>> = BTreeMap::new();
    for entry in code_delivs {
        let RepoEntry::Dir(dir) = entry.entry() else {
            continue;
        };
        if let Some(manifest) = files
            .read_as::<Manifest>(&dir.join(cargo_toml))?
            .present()
            .ok()
            .flatten()
        {
            if let Some(pkg) = manifest.package_name() {
                pkg_to_deliv.insert(pkg, entry.key);
            }
            raw_path_deps.insert(entry.key, manifest.path_dependency_names());
        }
    }
    let mut direct: BTreeMap<NodeKey, BTreeSet<NodeKey>> = BTreeMap::new();
    for entry in code_delivs {
        let edges = direct.entry(entry.key).or_default();
        if let Some(dep_names) = raw_path_deps.get(&entry.key) {
            for dep_name in dep_names {
                if let Some(&dep_key) = pkg_to_deliv.get(dep_name)
                    && dep_key != entry.key
                {
                    edges.insert(dep_key);
                }
            }
        }
        for ext_node in design.external_uses(entry) {
            let Some(part) = design.part(&PartKey::Section(ext_node)) else {
                continue;
            };
            for candidate in code_delivs {
                if candidate.key != entry.key && design.holds_part(candidate, part) {
                    edges.insert(candidate.key);
                }
            }
        }
    }
    let mut out = BTreeMap::new();
    for start in code_delivs {
        let mut visited: BTreeSet<NodeKey> = BTreeSet::from([start.key]);
        let mut queue: VecDeque<NodeKey> = VecDeque::from([start.key]);
        while let Some(cur) = queue.pop_front() {
            if let Some(neighbors) = direct.get(&cur) {
                for &next in neighbors {
                    if visited.insert(next) {
                        queue.push_back(next);
                    }
                }
            }
        }
        visited.remove(&start.key);
        out.insert(start.key, visited);
    }
    Ok(out)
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
    if !deliverable.texts(&VERIFY_ADAPTERS).is_empty() {
        return Vec::new();
    }

    let verifiable_nodes = verifiable_nodes_of(design, deliverable, derived);
    let mut seen_slugs: BTreeSet<String> = BTreeSet::new();
    let mut out = Vec::new();

    for (code_deliv, dir) in carried_code(design) {
        let nodes: BTreeSet<_> = nodes_held(design, &[code_deliv, deliverable]).collect();
        if nodes.is_empty() || nodes.is_disjoint(&verifiable_nodes) {
            continue;
        }
        let slug = slug_of_dir(&dir);
        if slug.is_empty() || !seen_slugs.insert(slug.clone()) {
            continue;
        }
        out.push(ReachedCode {
            key: code_deliv.key,
            dir,
            slug,
            nodes,
        });
    }
    out
}

/// Collects every node key in the folders of `seed_nodes` and `seed_folders` plus all folders
/// transitively imported by them, so suites regenerate whenever any referenced type,
/// constant, or helper changes.
pub(crate) fn transitive_folder_nodes(
    design: &Design,
    seed_nodes: impl IntoIterator<Item = NodeKey>,
    seed_folders: impl IntoIterator<Item = FolderPath>,
) -> BTreeSet<NodeKey> {
    let mut visited_folders: BTreeSet<FolderPath> = BTreeSet::new();
    let mut queue: VecDeque<FolderPath> = VecDeque::new();
    let mut out: BTreeSet<NodeKey> = BTreeSet::new();

    for node in seed_nodes {
        out.insert(node);
        if let Some(part) = design.part(&PartKey::Section(node)) {
            let folder = part.file.folder().clone();
            if visited_folders.insert(folder.clone()) {
                queue.push_back(folder);
            }
        }
    }
    for folder in seed_folders {
        if visited_folders.insert(folder.clone()) {
            queue.push_back(folder);
        }
    }
    while let Some(folder) = queue.pop_front() {
        if let Ok(imports) = design.imports(&folder) {
            for imported in imports.into_keys() {
                if visited_folders.insert(imported.clone()) {
                    queue.push_back(imported);
                }
            }
        }
    }
    for part in design.parts() {
        if let Some(node) = part.as_node()
            && visited_folders.contains(part.file.folder())
        {
            out.insert(node.key);
        }
    }
    out
}

/// Each `deliver.code` deliverable of `design` that is not `ties_only` and ships a folder, with
/// its folder.
pub(crate) fn carried_code(
    design: &Design,
) -> impl Iterator<Item = (&fair_lang::Deliverable, RepoDir)> {
    code_folders(design).filter(|(code, _)| !ties_only(code))
}

fn ties_only(code: &fair_lang::Deliverable) -> bool {
    code.truth_of(&fair_base::fixed!(Name, "ties_only"))
}

pub(crate) fn code_folders(
    design: &Design,
) -> impl Iterator<Item = (&fair_lang::Deliverable, RepoDir)> {
    let code_kind = fair_base::fixed!(KindName, "code");
    (design.deliverables().iter())
        .filter(move |d| d.kind == code_kind)
        .filter_map(|d| match d.entry() {
            RepoEntry::Dir(dir) => Some((d, dir)),
            RepoEntry::File(_) => None,
        })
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
        let folders: Vec<_> = code_folders(design).collect();
        let exact = |dir: &RepoDir| asked.trim_end_matches('/') == dir.path_text();
        let by_path = folders.iter().any(|(_, dir)| exact(dir));
        let matches: Vec<_> = folders
            .iter()
            .filter(|(_, dir)| {
                if by_path {
                    exact(dir)
                } else {
                    asked == slug_of_dir(dir)
                }
            })
            .collect();
        let [entry] = matches.as_slice() else {
            let asked = asked.to_owned();
            return Err(if matches.is_empty() {
                crate::NoAccount::Unnamed {
                    asked,
                    known: folders.into_iter().map(|(_, dir)| dir).collect(),
                }
            } else {
                crate::NoAccount::Ambiguous {
                    asked,
                    folders: matches.into_iter().map(|(_, dir)| dir.clone()).collect(),
                }
            });
        };
        let (code, dir) = *entry;
        Ok(Self::of(design, code, dir.clone()))
    }

    fn of(design: &Design, code: &fair_lang::Deliverable, dir: RepoDir) -> Self {
        let ties_only = ties_only(code);
        Self {
            key: code.key,
            dir,
            nodes: if ties_only {
                BTreeSet::new()
            } else {
                nodes_held(design, &[code]).collect()
            },
            ties_only,
        }
    }
}

/// Declared assignments include explicit adapters even where the oracle has no automatic target.
pub(crate) fn verification_scopes(
    design: &Design,
) -> impl Iterator<Item = (&fair_lang::Deliverable, RepoDir, BTreeSet<String>)> {
    design.deliverables().of(&VERIFY_KIND).map(|own| {
        (
            own.deliverable(),
            own.ships().clone(),
            own.deliverable().texts(&VERIFY_ADAPTERS),
        )
    })
}

/// Each code deliverable of `design` that is not `ties_only` and ships a folder whose nodes no
/// `deliver.verify`'s `covers` reaches, with the line that declares it, its folder and its nodes.
pub(crate) fn unverified_code(design: &Design) -> Vec<(Located, RepoDir, BTreeSet<NodeKey>)> {
    let verifies: Vec<&fair_lang::Deliverable> = (design.deliverables().iter())
        .filter(|d| d.kind == VERIFY_KIND.name)
        .collect();
    carried_code(design)
        .filter_map(|(code, dir)| {
            let nodes: BTreeSet<NodeKey> = nodes_held(design, &[code]).collect();
            let covered = (nodes.iter()).any(|node| {
                (design.part(&PartKey::Section(*node))).is_some_and(|part| {
                    (verifies.iter()).any(|verify| design.holds_part(verify, part))
                })
            });
            (!nodes.is_empty() && !covered).then(|| (code.at.clone(), dir, nodes))
        })
        .collect()
}

/// The nodes of `design` that every one of `holders` holds.
fn nodes_held<'a>(
    design: &'a Design,
    holders: &'a [&fair_lang::Deliverable],
) -> impl Iterator<Item = NodeKey> + 'a {
    (design.parts().iter()).filter_map(move |part| {
        let node = part.as_node()?;
        (holders.iter())
            .all(|holder| design.holds_part(holder, part))
            .then_some(node.key)
    })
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
    if !explicit_adapters.is_empty() {
        let all_covered_nodes: BTreeSet<NodeKey> = design
            .parts()
            .iter()
            .filter_map(|part| {
                let node = part.as_node()?;
                design.holds_part(deliverable, part).then_some(node.key)
            })
            .collect();
        return Ok(explicit_adapters
            .iter()
            .map(|path| AdapterTarget {
                path: path.clone(),
                auto: false,
                exists: true,
                code_deliverable: None,
                code_deliverable_key: None,
                upstream_deliverable_keys: BTreeSet::new(),
                nodes: all_covered_nodes.clone(),
            })
            .collect());
    }

    let Some(derived) = derived else {
        return Ok(Vec::new());
    };

    let code_kind = fair_base::fixed!(KindName, "code");
    let cargo_toml = fair_base::fixed!(RepoPath, "Cargo.toml");
    let code_delivs: Vec<&fair_lang::Deliverable> = design
        .deliverables()
        .iter()
        .filter(|d| d.kind == code_kind)
        .collect();
    let mut upstream_map = upstream_code_map(design, files, &code_delivs, &cargo_toml)?;
    let mut targets = Vec::new();

    for reached in reached_code_deliverables(design, deliverable, derived) {
        let Some(file_path) = folder.resolve_file(&format!("adapters/{}", reached.slug)) else {
            continue;
        };
        let exists = files.is_file(&file_path)?;
        if !exists && files.is_file(&reached.dir.join(&cargo_toml))? {
            continue;
        }
        let upstream_deliverable_keys = upstream_map.remove(&reached.key).unwrap_or_default();
        targets.push(AdapterTarget {
            path: file_path,
            auto: true,
            exists,
            code_deliverable: Some((reached.slug, reached.dir)),
            code_deliverable_key: Some(reached.key),
            upstream_deliverable_keys,
            nodes: reached.nodes,
        });
    }
    Ok(targets)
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
    let Some(path) = folder.resolve_file(rel) else {
        return Ok(OptionalSuite {
            path: None,
            items: Vec::new(),
            fault: None,
        });
    };
    let read = files.read_as::<PlainText>(&path)?;
    let Some(PlainText(text)) = read
        .present()
        .map_err(|fault| fair_base::Unreadable::undecodable(&path, fair_base::said!(&fault)))?
    else {
        return Ok(OptionalSuite {
            path: None,
            items: Vec::new(),
            fault: None,
        });
    };
    match parse(&text) {
        Ok(items) => Ok(OptionalSuite {
            path: Some(path),
            items,
            fault: None,
        }),
        Err(fault) => Ok(OptionalSuite {
            path: Some(path),
            items: Vec::new(),
            fault: Some(fault),
        }),
    }
}

/// The unified bidirectional verification target (`deliver.verify`):
/// Oracle, adapters and independent world probes.
#[derive(Clone, Copy, Debug, Default)]
pub struct Verify;

impl Target for Verify {
    fn kinds(&self) -> Vec<AnyKind> {
        verify_kinds()
    }
}

/// The kind `deliver.verify`.
fn verify_kinds() -> Vec<AnyKind> {
    let layers: Vec<Box<dyn LayerOf<PlainFolder, Covering>>> = vec![
        Box::new(OracleLayer::new()),
        Box::new(AdaptersLayer::new()),
        Box::new(ProbeLayer::new()),
        Box::new(crate::accepted::Accepted::new()),
        Box::new(crate::accepted::Wiring::new()),
    ];
    vec![
        TargetKind {
            decl: &VERIFY_KIND,
            layers,
            rows: Vec::new(),
            indexer: None,
            kept: fair_base::fixed!(Name, "verify"),
        }
        .into_any(),
    ]
}
