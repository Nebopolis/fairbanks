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
        Self {
            finding,
            subject: None,
            text,
        }
    }

    /// Builds a [`VerifyVerdict`] from its finding code and human-readable text.
    #[must_use]
    pub(crate) fn from_parts(finding: VerifyFinding, text: String) -> Self {
        Self {
            finding,
            subject: None,
            text,
        }
    }

    /// Attaches a deterministic per-violation subject key so distinct findings under the same
    /// code and deliverable declaration do not collide in `.fair/findings`.
    #[must_use]
    pub fn with_subject(mut self, subject: impl Into<String>) -> Self {
        let key = subject.into();
        if !key.is_empty() {
            self.subject = Some(key);
        }
        self
    }

    /// The per-violation subject key, if set.
    #[must_use]
    pub fn subject(&self) -> Option<&str> {
        self.subject.as_deref()
    }
}

impl fmt::Display for VerifyVerdict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

fn path_of(trace: &[TraceStep]) -> String {
    trace
        .iter()
        .map(|s| format!("{}({})", s.state, s.event))
        .collect::<Vec<_>>()
        .join(" -> ")
}

/// The finding an outcome of checking `machine` states: `violation` or `deadlock`, the `unchecked` gap of a search a bound cut or a checker that could not run, and none for a whole pass.
#[must_use]
pub fn outcome_verdicts(machine: &LoweredMachine, outcome: &CheckOutcome) -> Vec<VerifyVerdict> {
    let name = &machine.source_name;
    let (finding, subject, text) = match outcome {
        CheckOutcome::Passed { cut: Some(cut), .. } => {
            let states = cut.states().then(|| {
                format!(
                    "the bound of {MAX_FIELD_BFS_STATES} states, so the states past the first {MAX_FIELD_BFS_STATES} it reached, and the moves from them, were not searched"
                )
            });
            let successors = cut.successors().then(|| {
                format!(
                    "the bound of {MAX_MOVE_SUCCESSORS} successors of one move, so a move's successors past its first {MAX_MOVE_SUCCESSORS}, and the states only they reach, were not searched"
                )
            });
            let reached = [states, successors]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join("; and ");
            (
                VerifyFinding::Unchecked,
                format!("machine:unchecked:{name}"),
                format!(
                    "{name}: the tool did not check the whole machine: its search reached {reached}; a gap in the tool, not a fault of the design"
                ),
            )
        }
        CheckOutcome::Unavailable { reason } => (
            VerifyFinding::Unchecked,
            format!("machine:unchecked:{name}"),
            format!(
                "{name}: the tool did not check the machine, since its model checker could not run ({reason}), so none of its states were searched; a gap in the tool, not a fault of the design"
            ),
        ),
        CheckOutcome::Deadlock { state, trace } => (
            VerifyFinding::Deadlock,
            format!("deadlock:{name}:{state}"),
            format!("DEADLOCK at `{state}` via {}", path_of(trace)),
        ),
        CheckOutcome::Violation { property, trace } => (
            VerifyFinding::Violation,
            format!("violation:{name}:{property}"),
            format!("VIOLATION `{property}` via {}", path_of(trace)),
        ),
        CheckOutcome::Passed { cut: None, .. } => return Vec::new(),
    };
    vec![VerifyVerdict::new(finding, text).with_subject(subject)]
}

/// The `trace_mismatch` finding of each mismatch of `report`, named by its `source` (a file or an adapter).
#[must_use]
pub fn trace_verdicts(source: &str, report: &TraceReport) -> Vec<VerifyVerdict> {
    (report.mismatches.iter())
        .map(|m| {
            VerifyVerdict::new(
                VerifyFinding::TraceMismatch,
                format!("{source}:{}: {}", m.line, m.message),
            )
            .with_subject(format!("trace:{source}:{}", m.line))
        })
        .collect()
}

/// The `trace_mismatch` finding of a trace file of `source` that gave no report.
#[must_use]
pub fn fault_verdict(source: &str, fault: &TraceFileFault) -> VerifyVerdict {
    VerifyVerdict::new(VerifyFinding::TraceMismatch, format!("{source}: {fault}"))
        .with_subject(format!("trace_fault:{source}"))
}

/// The `uncovered_transition` finding of a reachable `transition` of `machine` that no trace covers.
#[must_use]
pub fn uncovered_verdict(
    machine: &LoweredMachine,
    transition: &MachineTransition,
) -> VerifyVerdict {
    VerifyVerdict::new(
        VerifyFinding::UncoveredTransition,
        format!(
            "{}: no trace covers the transition `{} --[{}]--> {}`",
            machine.source_name, transition.from, transition.event, transition.to
        ),
    )
    .with_subject(format!(
        "uncovered:{}:{}:{}:{}",
        machine.source_name, transition.from, transition.event, transition.to
    ))
}

/// A `vector_mismatch` finding for a concrete `.fair` input/output vector failure.
#[must_use]
pub fn vector_verdict(text: String) -> VerifyVerdict {
    VerifyVerdict::new(VerifyFinding::VectorMismatch, text)
}

/// A `negative_accepted` finding when a negative compile-time or API invariant was unexpectedly accepted.
#[must_use]
pub fn negative_verdict(text: String) -> VerifyVerdict {
    VerifyVerdict::new(VerifyFinding::NegativeAccepted, text)
}

/// A `boundary_violation` finding when a source file or package violates a call or dependency boundary.
#[must_use]
pub fn boundary_verdict(text: String) -> VerifyVerdict {
    VerifyVerdict::new(VerifyFinding::BoundaryViolation, text)
}

/// A `verify_uncovered` finding when a covered verification item has no `verifies` tie row.
#[must_use]
pub fn verify_uncovered_verdict(text: String) -> VerifyVerdict {
    VerifyVerdict::new(VerifyFinding::VerifyUncovered, text)
}

/// A `verify_dangling` finding when a `verifies` tie row points to a missing node or file.
#[must_use]
pub fn verify_dangling_verdict(text: String) -> VerifyVerdict {
    VerifyVerdict::new(VerifyFinding::VerifyDangling, text)
}

/// An `unheld_tie` gap when a `verifies` tie row ties a node no check holds a statement of.
#[must_use]
pub(crate) fn unheld_tie_verdict(text: String) -> VerifyVerdict {
    VerifyVerdict::new(VerifyFinding::UnheldTie, text)
}

/// A `back_disagreement` finding when an upward carry from verification artifacts disagrees with `.fair`.
#[must_use]
pub fn back_disagreement_verdict(text: String) -> VerifyVerdict {
    VerifyVerdict::new(VerifyFinding::BackDisagreement, text)
}

/// A `surface_violation` finding when a delivered package leaks private or `opaque` `.fair` internals.
#[must_use]
pub fn surface_verdict(text: String) -> VerifyVerdict {
    VerifyVerdict::new(VerifyFinding::SurfaceViolation, text)
}

/// A `surface_mismatch` finding when a delivered package fails to satisfy a consumer package's surface references.
#[must_use]
pub fn surface_mismatch_verdict(text: String) -> VerifyVerdict {
    VerifyVerdict::new(VerifyFinding::SurfaceMismatch, text)
}

/// An `obligation_failed` finding when a derived verification obligation fails or is omitted.
#[must_use]
pub fn obligation_verdict(text: String) -> VerifyVerdict {
    VerifyVerdict::new(VerifyFinding::ObligationFailed, text)
}

/// A `hygiene_violation` finding when a production module contains `unsafe`, `#[allow(...)]`, or unguarded panics.
#[must_use]
pub fn hygiene_verdict(text: String) -> VerifyVerdict {
    VerifyVerdict::new(VerifyFinding::HygieneViolation, text)
}

/// A `coverage_missing` finding when a verification adapter omits a required vector, negative case, obligation, or result section.
#[must_use]
pub(crate) fn coverage_missing_verdict(text: String) -> VerifyVerdict {
    VerifyVerdict::new(VerifyFinding::CoverageMissing, text)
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
        MachineTransition {
            from: from.into(),
            event: event.into(),
            to: to.into(),
            guarded: false,
            calls: Vec::new(),
            exits: false,
            guard_expr: None,
            binds: true,
            field_updates: BTreeMap::new(),
            reads: Vec::new(),
            lost_updates: Vec::new(),
        }
    }

    /// A door that opens and closes, plus a `lock` move into `locked`, which `terminal` may or may not mark as an end.
    fn door(terminal: &[&str]) -> LoweredMachine {
        lower_machine(&MachineSpec {
            name: "door.life"
                .parse::<NodePath>()
                .unwrap_or_else(|_| unreachable!()),
            component: None,
            refines: None,
            phase_field: None,
            state_fields: Vec::new(),
            finite_fields: Vec::new(),
            inputs: Vec::new(),
            states: vec!["closed".into(), "open".into(), "locked".into()],
            initial: vec!["closed".into()],
            terminal: terminal.iter().map(|s| (*s).to_owned()).collect(),
            events: vec!["open".into(), "close".into(), "lock".into()],
            transitions: vec![
                step("closed", "open", "open"),
                step("open", "close", "closed"),
                step("closed", "lock", "locked"),
            ],
            rules: Vec::new(),
            invariants: Vec::new(),
            refusals: Vec::new(),
            exits: Vec::new(),
            pairs: Vec::new(),
            losses: Vec::new(),
            unstated: Vec::new(),
        })
    }

    fn trace(lines: &[&str]) -> TraceReport {
        let text = format!("# fair-trace 1\n{}\n", lines.join("\n"));
        verify_jsonl_trace_report(&[door(&["locked"])], &text)
    }

    fn uncovered(reports: &[TraceReport]) -> Vec<VerifyVerdict> {
        let machine = door(&["locked"]);
        (uncovered_reachable(&machine, reports).into_iter())
            .map(|t| uncovered_verdict(&machine, t))
            .collect()
    }

    const OPEN: &str =
        r#"{"machine":"door.life","instance":"d","state":"closed","event":"open","next":"open"}"#;
    const CLOSE: &str =
        r#"{"machine":"door.life","instance":"d","state":"open","event":"close","next":"closed"}"#;
    const LOCK: &str =
        r#"{"machine":"door.life","instance":"d","state":"closed","event":"lock","next":"locked"}"#;

    #[test]
    fn a_door_that_can_lock_for_good_without_an_end_state_deadlocks() {
        let machine = door(&[]);
        let outcome = BuiltinChecker.check(&machine);
        let verdicts = outcome_verdicts(&machine, &outcome);
        assert_eq!(verdicts.len(), 1);
        assert_eq!(verdicts[0].finding, VerifyFinding::Deadlock);
        assert_eq!(
            verdicts[0].subject.as_deref(),
            Some("deadlock:door.life:locked")
        );

        let violation = outcome_verdicts(
            &machine,
            &CheckOutcome::Violation {
                property: "safe".into(),
                trace: Vec::new(),
            },
        );
        assert_eq!(
            violation[0].subject.as_deref(),
            Some("violation:door.life:safe")
        );
    }

    #[test]
    fn a_machine_whose_checker_could_not_run_is_a_gap() {
        let machine = door(&["locked"]);
        let outcome = CheckOutcome::Unavailable {
            reason: "no tlc".into(),
        };
        let verdicts = outcome_verdicts(&machine, &outcome);
        assert_eq!(verdicts.len(), 1);
        assert_eq!(verdicts[0].finding, VerifyFinding::Unchecked);
        assert!(verdicts[0].to_string().contains("door.life"));
    }

    #[test]
    fn a_trace_that_opens_a_locked_door_is_a_mismatch() {
        let open_locked = r#"{"machine":"door.life","instance":"d","state":"locked","event":"open","next":"open"}"#;
        let report = trace(&[LOCK, open_locked]);
        let verdicts = trace_verdicts("adapters/door.sh", &report);
        assert_eq!(verdicts.len(), 1);
        assert_eq!(verdicts[0].finding, VerifyFinding::TraceMismatch);
        assert!(verdicts[0].to_string().starts_with("adapters/door.sh:3:"));
    }

    #[test]
    fn a_trace_that_never_locks_the_door_leaves_the_lock_move_uncovered() {
        let verdicts = uncovered(&[trace(&[OPEN, CLOSE])]);
        assert_eq!(verdicts.len(), 1);
        assert_eq!(verdicts[0].finding, VerifyFinding::UncoveredTransition);
        assert!(
            verdicts[0]
                .to_string()
                .contains("closed --[lock]--> locked")
        );

        let with_lock = trace(&[OPEN, CLOSE, LOCK]);
        assert_eq!(uncovered(&[with_lock]), Vec::new());
    }
}
