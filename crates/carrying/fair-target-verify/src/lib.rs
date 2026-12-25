//! The unified bidirectional verification target (`deliver.verify`):
//!
//! - Layer 1 (`oracle`): deterministic `.fair` -> `.tla`/`.cfg` lowering, explicit-state
//!   model checking (built-in pure-Rust BFS plus optional TLC oracle), `fair-interp`
//!   concrete `# fair-vectors 1` specs, `# fair-negative 1` rejection specs,
//!   `# fair-boundaries 1` call and dependency boundary rules checked over `fair-code`,
//!   `.fair` surface/opacity and production hygiene checks, and bidirectional
//!   upward carry (`Direction::Back`) gated by `.fair` re-checking.
//! - Layer 2 (`adapters`): thin target-language harnesses strictly isolated from `oracle`
//!   and `deliver.code` `src/`, verifying `# fair-trace 1`, `# fair-vector-results 1`,
//!   and `# fair-negative-results 1` outputs.
//! - `accepted_tests`: agent-written tests, countered by a reviewer's patches the host runs.
//! - The independent `probes` layer runs world probes in the staged checkout.

#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]
#![deny(dead_code, unreachable_pub, unnameable_types)]

/// `accepted_tests`: agent-written tests, countered by a reviewer's patches the host runs, and judged.
mod accepted;
/// Each statement of a code deliverable with its class, its verification scopes and the tests that claim it.
mod accounted;
/// Layer 2 (`adapters`): thin verification harnesses and deterministic output judges.
mod adapters;
/// Layer 1 (`oracle`): deterministic oracle generation and upward `.fair` verification gate.
mod oracle;
/// Verification-scope probe layer and re-exported probe runner/table helpers from `fair-model`.
mod probes;
/// Language-agnostic verification suite formats and deterministic checkers.
mod suite;
/// The `deliver.verify` target declaration and shared shape.
mod target;
/// The one map from check, trace, probe, and suite outcomes to the target's findings.
mod verdict;

pub use accounted::{NoAccount, SortedScopes, sort_statements};
pub use fair_model::{
    BuiltinChecker, CheckOutcome, Cut, LoweredMachine, MachineTraceCoverage, ModelChecker,
    PROBES_VERSION, ProbeCoverage, ProbeObservation, ProbeRow, ProbeSpec, ProbeStatus, ProbeTable,
    ProductOutcome, ProductStep, SIZES_VERSION, SizeRow, TRACE_VERSION, TableError, TlcChecker,
    TraceEvent, TraceFieldValue, TraceFileFault, TraceMismatch, TraceMismatchKind, TraceReport,
    TraceStep, carry_back_observations, check_design, check_interacting_products, check_product,
    covering_traces, emit_lowered, format_jsonl_trace, load_probes_dir, lower_design,
    lower_machine, probe_coverage, read_probes_table, read_sizes_table, run_probe, run_probes_dir,
    uncovered_reachable, verify_jsonl_trace, verify_jsonl_trace_file,
    verify_jsonl_trace_file_report, verify_jsonl_trace_report, write_jsonl_trace_file,
    write_probes_table, write_sizes_table,
};
pub use suite::{
    BOUNDARIES_VERSION, BoundaryRule, EmittedSuiteCounts, NEGATIVE_RESULTS_VERSION,
    NEGATIVE_VERSION, NegativeExpect, NegativeOutcome, NegativeResult, NegativeSpec,
    OBLIGATION_RESULTS_VERSION, OBLIGATIONS_VERSION, ObligationResult, OutputKind, ReconciledSuite,
    SuiteEntry, SuiteFileFault, VECTOR_RESULTS_VERSION, VECTORS_VERSION, VectorFailure,
    VectorResult, VectorSpec, check_boundaries, check_consumer_surface, check_prod_hygiene,
    check_surface_and_opacity, check_vectors_against_design, classify_output, consumer_workspaces,
    derived_boundaries_for, derived_negatives_for, derived_obligations_for, derived_vectors_for,
    emit_suite, format_boundaries, format_negatives, format_obligations, format_vectors,
    parse_boundaries, parse_negative, parse_obligations, parse_vectors, reconcile_suite,
    split_output_sections, vector_failure_verdict, verify_negative_results,
    verify_obligation_results, verify_vector_results,
};
pub use target::{Verify, VerifyFinding};
pub use verdict::{
    VerifyVerdict, back_disagreement_verdict, boundary_verdict, fault_verdict, hygiene_verdict,
    negative_verdict, obligation_verdict, outcome_verdicts, surface_mismatch_verdict,
    surface_verdict, trace_verdicts, uncovered_verdicts, vector_verdict, verify_dangling_verdict,
    verify_uncovered_verdict,
};
