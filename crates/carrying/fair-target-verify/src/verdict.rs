use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use fair_lang::MachineTransition;
use fair_model::{
    CheckOutcome, LoweredMachine, MAX_FIELD_BFS_STATES, MAX_MOVE_SUCCESSORS, TraceFileFault,
    TraceMismatch, TraceMismatchKind, TraceReport, TraceStep, uncovered_reachable,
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

    /// Whether it says where the code departs, so what is wrong there has to be found.
    #[must_use]
    pub fn asks_what_is_wrong(&self) -> bool {
        VerifyFinding::gap_class(self.finding.declared()) == fair_layer::GapClass::Investigate
    }
}

impl fmt::Display for VerifyVerdict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

/// The way `trace` takes, and nothing for a finding of TLC, which has none.
fn via(trace: &[TraceStep]) -> String {
    let steps: Vec<_> = (trace.iter())
        .map(|s| format!("{}({})", s.state, s.event))
        .collect();
    if steps.is_empty() {
        String::new()
    } else {
        format!(" via {}", steps.join(" -> "))
    }
}

/// The finding an outcome of checking `machine` states: `violation` or `deadlock`, the `unchecked` gap of a search a bound cut, a finding it did not decide or a checker that could not run, and none for a whole pass.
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
        CheckOutcome::Undecided { found, trace } => (
            VerifyFinding::Unchecked,
            format!("machine:unchecked:{name}"),
            format!(
                "{name}: the tool did not decide a finding, {found}{}: it comes only through what the model does not read whole, and the design's own check decides it; a gap in the tool, not a fault of the design",
                via(trace)
            ),
        ),
        CheckOutcome::Deadlock { state, trace } => (
            VerifyFinding::Deadlock,
            format!("deadlock:{name}:{state}"),
            format!("DEADLOCK at `{state}`{}", via(trace)),
        ),
        CheckOutcome::Violation { property, trace } => (
            VerifyFinding::Violation,
            format!("violation:{name}:{property}"),
            format!("VIOLATION `{property}`{}", via(trace)),
        ),
        CheckOutcome::Passed { cut: None, .. } => return Vec::new(),
    };
    vec![VerifyVerdict::new(finding, text).with_subject(subject)]
}

/// The findings of `report`, which judged a trace of `machines`, named by its `source` (a file or an adapter), by the first line of each: a `trace_mismatch` for each way its steps depart from their machines, at however many steps, and a `trace_unread` for each line that is no step of one.
#[must_use]
pub fn trace_verdicts(
    source: &str,
    machines: &[LoweredMachine],
    report: &TraceReport,
) -> Vec<VerifyVerdict> {
    let mut found: BTreeMap<String, (VerifyFinding, &TraceMismatch, usize)> = BTreeMap::new();
    for mismatch in &report.mismatches {
        let (finding, subject) = match departure(machines, mismatch) {
            Some(departs) => (
                VerifyFinding::TraceMismatch,
                format!("trace:{source}:{departs}"),
            ),
            None => (
                VerifyFinding::TraceUnread,
                format!("trace_unread:{source}:{}", mismatch.line),
            ),
        };
        let (_, _, steps) = found.entry(subject).or_insert((finding, mismatch, 0));
        *steps += 1;
    }
    let mut found: Vec<_> = found.into_iter().collect();
    found.sort_by_key(|(_, (_, first, _))| first.line);
    (found.into_iter())
        .map(|(subject, (finding, first, steps))| {
            let often = match steps {
                1 => String::new(),
                _ => format!(" (at {steps} steps, this one first)"),
            };
            let text = format!("{source}:{}: {}{often}", first.line, first.message);
            VerifyVerdict::new(finding, text).with_subject(subject)
        })
        .collect()
}

/// What tells the step of `mismatch` from every other that departs: its machine as the design has it now, its state and event, and what departs there; none where it is no step of a machine. Its line and the values it holds say nothing, since a recording made again moves both.
fn departure(machines: &[LoweredMachine], mismatch: &TraceMismatch) -> Option<String> {
    let step = mismatch.step.as_ref()?;
    let what = match &mismatch.kind {
        TraceMismatchKind::VersionMismatch
        | TraceMismatchKind::MalformedJson
        | TraceMismatchKind::UnknownMachine => return None,
        TraceMismatchKind::InvalidInitial => "start".to_owned(),
        TraceMismatchKind::StateDiscontinuity { left } => format!("left in {left}"),
        TraceMismatchKind::IllegalTransition => format!("to {}", step.next),
        TraceMismatchKind::FalseGuard { .. } => format!("guard to {}", step.next),
        TraceMismatchKind::UnknownField { field } => format!("no field {field}"),
        TraceMismatchKind::WrongField { field, .. } => format!("field {field}"),
        TraceMismatchKind::UnmodeledAction { action } => format!("action {action}"),
    };
    let machine = machines.iter().find(|m| m.source_name == step.machine)?;
    let mut design = fair_base::Digest::of(machine.tla.as_bytes()).to_string();
    design.truncate(DESIGN_DIGITS);
    Some(format!(
        "{}@{design}:{}:{}:{what}",
        step.machine, step.state, step.event
    ))
}

/// How many digits of a machine's digest tell one form of its design from another.
const DESIGN_DIGITS: usize = 12;

/// The `trace_unread` finding of a trace file of `source` that gave no report.
#[must_use]
pub fn fault_verdict(source: &str, fault: &TraceFileFault) -> VerifyVerdict {
    VerifyVerdict::new(VerifyFinding::TraceUnread, format!("{source}: {fault}"))
        .with_subject(format!("trace_fault:{source}"))
}

/// The `uncovered_transition` finding of each reachable transition of `machine` that no trace of `reports` covers, but one on a state and event at which a step departs, and those only it leads to: no recording covers them until what is wrong there is found.
#[must_use]
pub fn uncovered_verdicts(machine: &LoweredMachine, reports: &[TraceReport]) -> Vec<VerifyVerdict> {
    let leaf = |event: &str| event.rsplit('.').next().map(str::to_owned);
    let departed: BTreeSet<_> = (reports.iter())
        .flat_map(|report| &report.mismatches)
        .filter_map(|mismatch| mismatch.step.as_ref())
        .filter(|step| step.machine == machine.source_name)
        .map(|step| (step.state.clone(), leaf(&step.event)))
        .collect();
    let mut covered = machine.clone();
    (covered.transitions).retain(|t| !departed.contains(&(t.from.clone(), leaf(&t.event))));
    (uncovered_reachable(&covered, reports).into_iter())
        .map(|transition| uncovered_verdict(machine, transition))
        .collect()
}

fn uncovered_verdict(machine: &LoweredMachine, transition: &MachineTransition) -> VerifyVerdict {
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
    use fair_model::{BuiltinChecker, ModelChecker as _, lower_machine, verify_jsonl_trace_report};

    fn step(from: &str, event: &str, to: &str) -> MachineTransition {
        MachineTransition {
            from: from.into(),
            event: event.into(),
            to: to.into(),
            guarded: false,
            calls: Vec::new(),
            guard_expr: None,
            binds: true,
            field_updates: BTreeMap::new(),
            reads: Vec::new(),
            lost_updates: Vec::new(),
            guard_whole: true,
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
            within: Vec::new(),
            within_whole: true,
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

    /// The findings of a trace of `lines` that `source` made.
    fn traced(source: &str, lines: &[&str]) -> Vec<VerifyVerdict> {
        trace_verdicts(source, &[door(&["locked"])], &trace(lines))
    }

    fn uncovered(reports: &[TraceReport]) -> Vec<VerifyVerdict> {
        uncovered_verdicts(&door(&["locked"]), reports)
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
    fn a_door_that_may_lock_behind_a_guard_the_model_does_not_read_is_a_gap() {
        let mut machine = door(&[]);
        machine.transitions[2].guard_whole = false;
        let outcome = BuiltinChecker.check(&machine);
        let verdicts = outcome_verdicts(&machine, &outcome);
        assert_eq!(verdicts.len(), 1);
        assert_eq!(verdicts[0].finding, VerifyFinding::Unchecked);
        assert!(
            verdicts[0]
                .to_string()
                .contains("deadlock at `locked` via closed(INIT) -> locked(lock)"),
            "{}",
            verdicts[0]
        );
    }

    #[test]
    fn a_trace_that_opens_a_locked_door_is_a_mismatch() {
        let open_locked = r#"{"machine":"door.life","instance":"d","state":"locked","event":"open","next":"open"}"#;
        let verdicts = traced("adapters/door.sh", &[LOCK, open_locked]);
        assert_eq!(verdicts.len(), 1);
        assert_eq!(verdicts[0].finding, VerifyFinding::TraceMismatch);
        assert!(verdicts[0].to_string().starts_with("adapters/door.sh:3:"));
    }

    #[test]
    fn a_mismatch_is_the_same_wherever_its_step_stands_and_however_often_it_comes() {
        let forced = |instance: &str, event: &str, next: &str| {
            format!(
                r#"{{"machine":"door.life","instance":"{instance}","state":"open","event":"{event}","next":"{next}"}}"#
            )
        };
        let subjects = |lines: &[&str]| {
            let verdicts = traced("door.sh", lines);
            let subjects: Vec<String> =
                (verdicts.iter().map(|v| v.subject().unwrap().to_owned())).collect();
            (subjects, verdicts)
        };
        let locks = forced("d", "lock", "locked");
        let (once, _) = subjects(&[OPEN, &locks]);
        let [subject] = once.as_slice() else {
            panic!("{once:?}")
        };
        assert!(
            subject.starts_with("trace:door.sh:door.life@")
                && subject.ends_with(":open:lock:to locked"),
            "{subject}"
        );

        // Steps before it, and the same step of two more doors.
        let others: Vec<String> = (["e", "f"].iter())
            .flat_map(|door| [OPEN, &locks].map(|line| line.replace("\"d\"", &format!("{door:?}"))))
            .collect();
        let mut lines = vec![OPEN, CLOSE, OPEN, &locks];
        lines.extend(others.iter().map(String::as_str));
        let (thrice, verdicts) = subjects(&lines);
        assert_eq!(thrice, once);
        let said = verdicts[0].to_string();
        assert!(
            said.starts_with("door.sh:5:") && said.contains("at 3 steps"),
            "{said}"
        );

        let (other, _) = subjects(&[OPEN, &forced("d", "lock", "closed")]);
        assert_ne!(other, once);

        // The same step once the design of its machine changed.
        let changed = trace_verdicts("door.sh", &[door(&[])], &trace(&[OPEN, &locks]));
        assert_ne!(changed[0].subject(), Some(subject.as_str()));
    }

    #[test]
    fn a_line_that_is_no_step_of_a_machine_is_unread_and_no_mismatch() {
        let unknown = OPEN.replace("door.life", "window.life");
        for line in ["{", &unknown] {
            let verdicts = traced("door.sh", &[OPEN, line]);
            assert_eq!(verdicts.len(), 1, "{verdicts:?}");
            assert_eq!(verdicts[0].finding, VerifyFinding::TraceUnread);
            let class = VerifyFinding::gap_class(VerifyFinding::TraceUnread.declared());
            assert_eq!(class, fair_layer::GapClass::Fix);
        }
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

    #[test]
    fn a_move_a_step_departs_on_and_those_it_leads_to_are_not_uncovered() {
        let stays = OPEN.replace(r#""next":"open""#, r#""next":"closed""#);
        let verdicts = uncovered(&[trace(&[&stays])]);
        let said: Vec<String> = verdicts.iter().map(ToString::to_string).collect();
        assert!(
            matches!(said.as_slice(), [lock] if lock.contains("closed --[lock]--> locked")),
            "{said:?}"
        );
    }
}
