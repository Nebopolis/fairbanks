use std::fmt;

use fair_lang::MachineTransition;
use fair_model::{
    CheckOutcome, LoweredMachine, MAX_FIELD_BFS_STATES, MAX_MOVE_SUCCESSORS, TraceFileFault,
    TraceReport, TraceStep,
};

use crate::target::VerifyFinding;

/// One finding the verification target states, before it is placed: its code, optional per-violation subject key, and its words, which it prints by `Display`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifyVerdict {
    pub(crate) finding: VerifyFinding,
    subject: Option<String>,
    text: String,
}

impl VerifyVerdict {
    fn new(finding: VerifyFinding, text: String) -> Self {
        todo!()
    }

    /// Builds a [`VerifyVerdict`] from its finding code and human-readable text.
    #[must_use]
    pub(crate) fn from_parts(finding: VerifyFinding, text: String) -> Self {
        todo!()
    }

    /// Attaches a deterministic per-violation subject key so distinct findings under the same
    /// code and deliverable declaration do not collide in `.fair/findings`.
    #[must_use]
    pub fn with_subject(mut self, subject: impl Into<String>) -> Self {
        todo!()
    }

    /// The per-violation subject key, if set.
    #[must_use]
    pub fn subject(&self) -> Option<&str> {
        todo!()
    }
}

impl fmt::Display for VerifyVerdict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

fn path_of(trace: &[TraceStep]) -> String {
    todo!()
}

/// The finding an outcome of checking `machine` states: `violation` or `deadlock`, the `unchecked` gap of a search a bound cut or a checker that could not run, and none for a whole pass.
#[must_use]
pub fn outcome_verdicts(machine: &LoweredMachine, outcome: &CheckOutcome) -> Vec<VerifyVerdict> {
    todo!()
}

/// The `trace_mismatch` finding of each mismatch of `report`, named by its `source` (a file or an adapter).
#[must_use]
pub fn trace_verdicts(source: &str, report: &TraceReport) -> Vec<VerifyVerdict> {
    todo!()
}

/// The `trace_mismatch` finding of a trace file of `source` that gave no report.
#[must_use]
pub fn fault_verdict(source: &str, fault: &TraceFileFault) -> VerifyVerdict {
    todo!()
}

/// The `uncovered_transition` finding of a reachable `transition` of `machine` that no trace covers.
#[must_use]
pub fn uncovered_verdict(
    machine: &LoweredMachine,
    transition: &MachineTransition,
) -> VerifyVerdict {
    todo!()
}

/// A `vector_mismatch` finding for a concrete `.fair` input/output vector failure.
#[must_use]
pub fn vector_verdict(text: String) -> VerifyVerdict {
    todo!()
}

/// A `negative_accepted` finding when a negative compile-time or API invariant was unexpectedly accepted.
#[must_use]
pub fn negative_verdict(text: String) -> VerifyVerdict {
    todo!()
}

/// A `boundary_violation` finding when a source file or package violates a call or dependency boundary.
#[must_use]
pub fn boundary_verdict(text: String) -> VerifyVerdict {
    todo!()
}

/// A `verify_uncovered` finding when a covered verification item has no `verifies` tie row.
#[must_use]
pub fn verify_uncovered_verdict(text: String) -> VerifyVerdict {
    todo!()
}

/// A `verify_dangling` finding when a `verifies` tie row points to a missing node or file.
#[must_use]
pub fn verify_dangling_verdict(text: String) -> VerifyVerdict {
    todo!()
}

/// An `unheld_tie` gap when a `verifies` tie row ties a node no check holds a statement of.
#[must_use]
pub(crate) fn unheld_tie_verdict(text: String) -> VerifyVerdict {
    todo!()
}

/// A `back_disagreement` finding when an upward carry from verification artifacts disagrees with `.fair`.
#[must_use]
pub fn back_disagreement_verdict(text: String) -> VerifyVerdict {
    todo!()
}

/// A `surface_violation` finding when a delivered package leaks private or `opaque` `.fair` internals.
#[must_use]
pub fn surface_verdict(text: String) -> VerifyVerdict {
    todo!()
}

/// A `surface_mismatch` finding when a delivered package fails to satisfy a consumer package's surface references.
#[must_use]
pub fn surface_mismatch_verdict(text: String) -> VerifyVerdict {
    todo!()
}

/// An `obligation_failed` finding when a derived verification obligation fails or is omitted.
#[must_use]
pub fn obligation_verdict(text: String) -> VerifyVerdict {
    todo!()
}

/// A `hygiene_violation` finding when a production module contains `unsafe`, `#[allow(...)]`, or unguarded panics.
#[must_use]
pub fn hygiene_verdict(text: String) -> VerifyVerdict {
    todo!()
}

/// A `coverage_missing` finding when a verification adapter omits a required vector, negative case, obligation, or result section.
#[must_use]
pub(crate) fn coverage_missing_verdict(text: String) -> VerifyVerdict {
    todo!()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use fair_base::NodePath;
    use fair_lang::{MachineSpec, MachineTransition};

    use super::*;
    use fair_model::{
        BuiltinChecker, ModelChecker as _, lower_machine, uncovered_reachable,
        verify_jsonl_trace_report,
    };

    fn step(from: &str, event: &str, to: &str) -> MachineTransition {
        todo!()
    }

    /// A door that opens and closes, plus a `lock` move into `locked`, which `terminal` may or may not mark as an end.
    fn door(terminal: &[&str]) -> LoweredMachine {
        todo!()
    }

    fn trace(lines: &[&str]) -> TraceReport {
        todo!()
    }

    fn uncovered(reports: &[TraceReport]) -> Vec<VerifyVerdict> {
        todo!()
    }

    const OPEN: &str =
        r#"{"machine":"door.life","instance":"d","state":"closed","event":"open","next":"open"}"#;
    const CLOSE: &str =
        r#"{"machine":"door.life","instance":"d","state":"open","event":"close","next":"closed"}"#;
    const LOCK: &str =
        r#"{"machine":"door.life","instance":"d","state":"closed","event":"lock","next":"locked"}"#;

    #[test]
    fn a_door_that_can_lock_for_good_without_an_end_state_deadlocks() {
        todo!()
    }

    #[test]
    fn a_machine_whose_checker_could_not_run_is_a_gap() {
        todo!()
    }

    #[test]
    fn a_trace_that_opens_a_locked_door_is_a_mismatch() {
        todo!()
    }

    #[test]
    fn a_trace_that_never_locks_the_door_leaves_the_lock_move_uncovered() {
        todo!()
    }
}
