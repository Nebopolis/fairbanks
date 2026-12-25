//! Per-crate review ledger (`review.tsv`): plan-review feedback, real-code failures, dispute
//! rulings, and whole-suite counterexample patches with judge verdicts.

use std::collections::BTreeSet;
use std::fmt::{self, Write as _};
use std::path::PathBuf;

use fair_accept::{Direction, Failure, RunOutcome, TestId, TestTarget, Unrecorded, Verdict};
use fair_form::{Format, Print, Printer, Raw};

/// Version header of `review.tsv`.
const HEADER: &str = "# fair-review 1";
const META_PREFIX: &str = "# meta\t";

/// Maximum plan-review send-backs per planning cycle.
pub(super) const MAX_PLAN_SEND_BACKS: u8 = 1;
/// Maximum writer rework send-backs per review cycle.
pub(super) const MAX_SEND_BACKS: u8 = 1;

/// Outcome of running a counterexample patch against the crate's entire active test suite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum PatchOutcome {
    /// A wrong patch killed by one or more tests in the crate suite.
    Caught(Vec<TestId>),
    /// A wrong patch under which every test in the crate suite passed.
    Survived,
    /// A permitted patch under which every test in the crate suite passed.
    Clean,
    /// A permitted patch that caused one or more tests to fail (or fail to compile after `src` built).
    FalseReject(Vec<TestId>),
    /// The patch did not build (`src` indicates whether the crate's own `src` compiled).
    Unbuilt { src: bool, reason: String },
    /// The patch touched files outside `<crate>/src/` or touched test code.
    OutOfScope(String),
    /// The patch did not apply cleanly.
    Unapplied(String),
}

impl PatchOutcome {
    /// Whether this wrong patch applied, stayed in scope, compiled both `src` and tests, and
    /// actually executed the test suite (`Caught` or `Survived`).
    pub(super) fn tested_wrong(&self) -> bool {
        matches!(self, PatchOutcome::Caught(_) | PatchOutcome::Survived)
    }

    /// Whether this outcome requires a judge ruling.
    pub(super) fn needs_judge(&self) -> bool {
        matches!(self, PatchOutcome::Survived | PatchOutcome::FalseReject(_))
    }
}

/// One counterexample patch run against the crate's active test suite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SuiteCounter {
    pub(super) id: usize,
    pub(super) intent: String,
    pub(super) direction: Direction,
    pub(super) claim: String,
    pub(super) diff: String,
    pub(super) outcome: PatchOutcome,
    pub(super) verdict: Option<Verdict>,
}

impl SuiteCounter {
    /// Whether the judge upheld this counterexample as a real problem requiring writer rework. A
    /// slip the tests no longer compile under is still one, since no test ran against it.
    pub(super) fn upheld_problem(&self) -> bool {
        matches!(
            (&self.outcome, &self.verdict),
            (
                PatchOutcome::Survived | PatchOutcome::Unbuilt { src: true, .. },
                Some(Verdict::Slip(_))
            ) | (PatchOutcome::FalseReject(_), Some(Verdict::Upheld(_)))
        )
    }
}

/// One test failure on the real code (or an upheld dispute ruling kept on a guarding test).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RealFailure {
    pub(super) intent: String,
    pub(super) test: TestId,
    pub(super) outcome: RunOutcome,
    pub(super) ruling: Option<Failure>,
}

/// Persisted review state for one crate under `<verify>/accepted/<crate-slug>/review.tsv`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct SuiteReview {
    /// Monotonic count of accepted turns for this crate, ensuring unique step working folders.
    pub(super) turn: u32,
    pub(super) plan_rounds: u8,
    pub(super) plan_feedback: Option<String>,
    pub(super) pre_body_send_backs: u8,
    pub(super) send_backs: u8,
    pub(super) reviewed_digest: Option<String>,
    pub(super) failures: Vec<RealFailure>,
    pub(super) counters: Vec<SuiteCounter>,
    /// Upheld crate-wide (`*`) wrong slips carried across a bounded post-body plan revision
    /// (`revision: 0 -> 1`) so the next review mechanically verifies the revised suite kills them.
    pub(super) carried_slips: Vec<SuiteCounter>,
    /// Dispute rulings where the judge confirmed a guarding test checks the design (`test -> why`).
    pub(super) upheld_guards: Vec<(TestId, String)>,
}

impl SuiteReview {
    pub(super) fn has_code_break(&self) -> bool {
        self.failures
            .iter()
            .any(|f| matches!(f.ruling, Some(Failure::Code(_))))
    }

    pub(super) fn unruled_failures(&self) -> Vec<&RealFailure> {
        self.failures
            .iter()
            .filter(|f| f.ruling.is_none())
            .collect()
    }

    pub(super) fn unfounded_failures(&self) -> Vec<&RealFailure> {
        self.failures
            .iter()
            .filter(|f| matches!(f.ruling, Some(Failure::Test(_))))
            .collect()
    }

    pub(super) fn code_breaks(&self) -> Vec<&RealFailure> {
        self.failures
            .iter()
            .filter(|f| matches!(f.ruling, Some(Failure::Code(_))))
            .collect()
    }

    pub(super) fn unruled_counters(&self) -> Vec<&SuiteCounter> {
        self.counters
            .iter()
            .filter(|c| c.outcome.needs_judge() && c.verdict.is_none())
            .collect()
    }

    pub(super) fn upheld_problems(&self) -> Vec<&SuiteCounter> {
        self.counters
            .iter()
            .filter(|c| c.upheld_problem())
            .collect()
    }

    /// Tests directly blamed by an unfounded real-code failure (`Failure::Test`) or an upheld
    /// `FalseReject` permitted patch, which the writer is allowed to update or supersede.
    pub(super) fn reworkable_tests(&self) -> BTreeSet<TestId> {
        let mut tests = BTreeSet::new();
        for failure in self.unfounded_failures() {
            tests.insert(failure.test.clone());
        }
        for problem in self.upheld_problems() {
            if let PatchOutcome::FalseReject(failing) = &problem.outcome {
                tests.extend(failing.iter().cloned());
            }
        }
        tests
    }

    pub(super) fn next_counter_id(&self) -> usize {
        self.counters.iter().map(|c| c.id).max().unwrap_or(0) + 1
    }

    pub(super) fn guard_ruling(&self, test: &TestId) -> Option<&str> {
        self.upheld_guards
            .iter()
            .find(|(t, _)| t == test)
            .map(|(_, why)| why.as_str())
    }

    pub(super) fn record_guard_ruling(&mut self, test: TestId, why: String) {
        if let Some((_, existing)) = self.upheld_guards.iter_mut().find(|(t, _)| *t == test) {
            *existing = why;
        } else {
            self.upheld_guards.push((test, why));
        }
    }
}

impl Format for SuiteReview {
    type Fault = Unrecorded;

    fn read(raw: Raw<'_>) -> Result<SuiteReview, Unrecorded> {
        let body = raw.text().map_err(|fault| Unrecorded {
            file: "review.tsv",
            line: 0,
            why: fault.to_string(),
        })?;
        let mut review = SuiteReview::default();
        let mut saw_header = false;
        let mut saw_meta = false;

        for (at, line) in body.lines().enumerate() {
            let fault = |why: String| Unrecorded {
                file: "review.tsv",
                line: at + 1,
                why,
            };
            if at == 0 {
                if line != HEADER {
                    return Err(fault(format!("the first line is not `{HEADER}`")));
                }
                saw_header = true;
                continue;
            }
            if let Some(meta) = line.strip_prefix(META_PREFIX) {
                if saw_meta {
                    return Err(fault("duplicate `# meta` line".to_owned()));
                }
                parse_meta(meta, &mut review).map_err(fault)?;
                saw_meta = true;
                continue;
            }
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            parse_review_row(line, &mut review).map_err(fault)?;
        }
        if !saw_header {
            return Err(Unrecorded {
                file: "review.tsv",
                line: 0,
                why: format!("empty file; expected `{HEADER}`"),
            });
        }
        if !saw_meta {
            return Err(Unrecorded {
                file: "review.tsv",
                line: 0,
                why: "missing `# meta` line".to_owned(),
            });
        }
        Ok(review)
    }
}

impl Print for SuiteReview {
    fn print(&self, out: &mut Printer<'_>) -> std::io::Result<()> {
        let mut buf = String::new();
        let _ = writeln!(buf, "{HEADER}");
        let feedback = self
            .plan_feedback
            .as_deref()
            .map_or_else(String::new, escape);
        let digest = self
            .reviewed_digest
            .as_deref()
            .map_or_else(String::new, escape);
        let _ = writeln!(
            buf,
            "{META_PREFIX}turn={}\tplan_rounds={}\tpre_body_send_backs={}\tsend_backs={}\tdigest={digest}\tfeedback={feedback}",
            self.turn, self.plan_rounds, self.pre_body_send_backs, self.send_backs
        );
        for failure in &self.failures {
            let ruling = match &failure.ruling {
                None => String::new(),
                Some(r) => format!("{},{}", r.call(), escape(r.rationale())),
            };
            let _ = writeln!(
                buf,
                "failure\t{}\t{}\t{}\t{ruling}",
                escape(&failure.intent),
                format_test_id(&failure.test),
                escape(&format_run_outcome(&failure.outcome)),
            );
        }
        for counter in &self.counters {
            let verdict = match &counter.verdict {
                None => String::new(),
                Some(v) => format!("{},{}", escape(&v.call()), escape(v.rationale())),
            };
            let _ = writeln!(
                buf,
                "counter\t{}\t{}\t{}\t{}\t{verdict}\t{}\t{}",
                counter.id,
                escape(&counter.intent),
                counter.direction,
                format_patch_outcome(&counter.outcome),
                escape(&counter.claim),
                escape(&counter.diff),
            );
        }
        for slip in &self.carried_slips {
            let why = slip
                .verdict
                .as_ref()
                .map_or("", fair_accept::Verdict::rationale);
            let _ = writeln!(
                buf,
                "slip\t{}\t{}\t{}\t{}",
                slip.id,
                escape(&slip.claim),
                escape(&slip.diff),
                escape(why),
            );
        }
        for (test, why) in &self.upheld_guards {
            let _ = writeln!(buf, "guard\t{}\t{}", format_test_id(test), escape(why));
        }
        out.text(&buf);
        Ok(())
    }
}

fn parse_review_row(line: &str, review: &mut SuiteReview) -> Result<(), String> {
    let cells: Vec<&str> = line.split('\t').collect();
    match cells.as_slice() {
        ["failure", intent, test, outcome, ruling] => {
            review.failures.push(RealFailure {
                intent: unescape(intent)?,
                test: parse_test_id(test)?,
                outcome: parse_run_outcome(outcome)?,
                ruling: parse_failure_ruling(ruling)?,
            });
        }
        [
            "counter",
            id,
            intent,
            direction,
            outcome,
            verdict,
            claim,
            diff,
        ] => {
            let id = id
                .parse::<usize>()
                .map_err(|_| format!("invalid counter id `{id}`"))?;
            let direction = direction
                .parse::<Direction>()
                .map_err(|err| err.to_string())?;
            let outcome = parse_patch_outcome(outcome)?;
            let verdict = parse_counter_verdict(direction, verdict)?;
            review.counters.push(SuiteCounter {
                id,
                intent: unescape(intent)?,
                direction,
                claim: unescape(claim)?,
                diff: unescape(diff)?,
                outcome,
                verdict,
            });
        }
        ["slip", id, claim, diff, why] => {
            let id = id
                .parse::<usize>()
                .map_err(|_| format!("invalid slip id `{id}`"))?;
            review.carried_slips.push(SuiteCounter {
                id,
                intent: "*".to_owned(),
                direction: Direction::Wrong,
                claim: unescape(claim)?,
                diff: unescape(diff)?,
                outcome: PatchOutcome::Survived,
                verdict: Some(Verdict::Slip(unescape(why)?)),
            });
        }
        ["guard", test, why] => {
            review
                .upheld_guards
                .push((parse_test_id(test)?, unescape(why)?));
        }
        _ => return Err(format!("unrecognized review row `{line}`")),
    }
    Ok(())
}

fn parse_meta(meta: &str, review: &mut SuiteReview) -> Result<(), String> {
    for part in meta.split('\t') {
        let Some((key, val)) = part.split_once('=') else {
            return Err(format!("invalid meta field `{part}`"));
        };
        match key {
            "turn" => {
                review.turn = val
                    .parse::<u32>()
                    .map_err(|_| format!("invalid turn `{val}`"))?;
            }
            "plan_rounds" => {
                review.plan_rounds = val
                    .parse::<u8>()
                    .map_err(|_| format!("invalid plan_rounds `{val}`"))?;
            }
            "pre_body_send_backs" => {
                review.pre_body_send_backs = val
                    .parse::<u8>()
                    .map_err(|_| format!("invalid pre_body_send_backs `{val}`"))?;
            }
            "send_backs" => {
                review.send_backs = val
                    .parse::<u8>()
                    .map_err(|_| format!("invalid send_backs `{val}`"))?;
            }
            "digest" => {
                review.reviewed_digest = if val.is_empty() {
                    None
                } else {
                    Some(unescape(val)?)
                };
            }
            "feedback" => {
                review.plan_feedback = if val.is_empty() {
                    None
                } else {
                    Some(unescape(val)?)
                };
            }
            other => return Err(format!("unknown meta field `{other}`")),
        }
    }
    Ok(())
}

fn format_test_id(test: &TestId) -> String {
    format!(
        "{},{},{}",
        escape(&test.krate.display().to_string()),
        escape(&test.target.to_string()),
        escape(&test.name),
    )
}

fn parse_test_id(cell: &str) -> Result<TestId, String> {
    let parts = split_unescaped(cell, ',');
    let [krate, target, name] = parts.as_slice() else {
        return Err(format!("test id `{cell}` is not `crate,target,name`"));
    };
    Ok(TestId {
        krate: PathBuf::from(unescape(krate)?),
        target: unescape(target)?
            .parse::<TestTarget>()
            .map_err(|err| err.to_string())?,
        name: unescape(name)?,
    })
}

fn format_test_list(tests: &[TestId]) -> String {
    tests
        .iter()
        .map(format_test_id)
        .collect::<Vec<_>>()
        .join(";")
}

fn parse_test_list(cell: &str) -> Result<Vec<TestId>, String> {
    if cell.is_empty() {
        return Ok(Vec::new());
    }
    split_unescaped(cell, ';')
        .into_iter()
        .map(parse_test_id)
        .collect()
}

fn format_patch_outcome(outcome: &PatchOutcome) -> String {
    match outcome {
        PatchOutcome::Caught(tests) => format!("caught:{}", format_test_list(tests)),
        PatchOutcome::Survived => "survived".to_owned(),
        PatchOutcome::Clean => "clean".to_owned(),
        PatchOutcome::FalseReject(tests) => format!("false-reject:{}", format_test_list(tests)),
        PatchOutcome::Unbuilt { src: false, reason } => format!("unbuilt:src:{}", escape(reason)),
        PatchOutcome::Unbuilt { src: true, reason } => format!("unbuilt:tests:{}", escape(reason)),
        PatchOutcome::OutOfScope(why) => format!("out-of-scope:{}", escape(why)),
        PatchOutcome::Unapplied(why) => format!("unapplied:{}", escape(why)),
    }
}

fn parse_patch_outcome(cell: &str) -> Result<PatchOutcome, String> {
    if cell == "survived" {
        return Ok(PatchOutcome::Survived);
    }
    if cell == "clean" {
        return Ok(PatchOutcome::Clean);
    }
    let Some((head, rest)) = cell.split_once(':') else {
        return Err(format!("invalid patch outcome `{cell}`"));
    };
    match head {
        "caught" => Ok(PatchOutcome::Caught(parse_test_list(rest)?)),
        "false-reject" => Ok(PatchOutcome::FalseReject(parse_test_list(rest)?)),
        "unbuilt" => match rest.split_once(':') {
            Some(("src", reason)) => Ok(PatchOutcome::Unbuilt {
                src: false,
                reason: unescape(reason)?,
            }),
            Some(("tests", reason)) => Ok(PatchOutcome::Unbuilt {
                src: true,
                reason: unescape(reason)?,
            }),
            _ => Err(format!("invalid unbuilt outcome `{cell}`")),
        },
        "out-of-scope" => Ok(PatchOutcome::OutOfScope(unescape(rest)?)),
        "unapplied" => Ok(PatchOutcome::Unapplied(unescape(rest)?)),
        _ => Err(format!("invalid patch outcome `{cell}`")),
    }
}

fn format_run_outcome(outcome: &RunOutcome) -> String {
    match outcome {
        RunOutcome::Passed => "passed".to_owned(),
        RunOutcome::Missing => "missing".to_owned(),
        RunOutcome::Failed { site: None } => "failed".to_owned(),
        RunOutcome::Failed { site: Some(site) } => format!("failed:{site}"),
        RunOutcome::Unbuilt { src: false, reason } => format!("unbuilt:src:{reason}"),
        RunOutcome::Unbuilt { src: true, reason } => format!("unbuilt:tests:{reason}"),
        RunOutcome::OutOfScope(why) => format!("out-of-scope:{why}"),
        RunOutcome::Unapplied(why) => format!("unapplied:{why}"),
        RunOutcome::Unanswered(why) => format!("unanswered:{why}"),
    }
}

fn parse_run_outcome(cell: &str) -> Result<RunOutcome, String> {
    let word = unescape(cell)?;
    let (head, rest) = word
        .split_once(':')
        .map_or((word.as_str(), None), |(a, b)| (a, Some(b)));
    Ok(match (head, rest) {
        ("passed", None) => RunOutcome::Passed,
        ("missing", None) => RunOutcome::Missing,
        ("failed", site) => RunOutcome::Failed {
            site: site.map(str::to_owned),
        },
        ("unbuilt", Some(rest)) => match rest.split_once(':') {
            Some(("src", reason)) => RunOutcome::Unbuilt {
                src: false,
                reason: reason.to_owned(),
            },
            Some(("tests", reason)) => RunOutcome::Unbuilt {
                src: true,
                reason: reason.to_owned(),
            },
            _ => return Err(format!("invalid run outcome `{word}`")),
        },
        ("out-of-scope", Some(why)) => RunOutcome::OutOfScope(why.to_owned()),
        ("unapplied", Some(why)) => RunOutcome::Unapplied(why.to_owned()),
        ("unanswered", Some(why)) => RunOutcome::Unanswered(why.to_owned()),
        _ => return Err(format!("invalid run outcome `{word}`")),
    })
}

fn parse_failure_ruling(raw_cell: &str) -> Result<Option<Failure>, String> {
    if raw_cell.is_empty() {
        return Ok(None);
    }
    let parts = split_unescaped(raw_cell, ',');
    let [call, why] = parts.as_slice() else {
        return Err(format!("invalid failure ruling `{raw_cell}`"));
    };
    Failure::read(call, unescape(why)?)
        .map(Some)
        .map_err(|err| err.to_string())
}

fn parse_counter_verdict(direction: Direction, raw_cell: &str) -> Result<Option<Verdict>, String> {
    if raw_cell.is_empty() {
        return Ok(None);
    }
    let parts = split_unescaped(raw_cell, ',');
    let [call, why] = parts.as_slice() else {
        return Err(format!("invalid counter verdict `{raw_cell}`"));
    };
    Verdict::read(direction, &unescape(call)?, unescape(why)?)
        .map(Some)
        .map_err(|err| err.to_string())
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            ';' | ',' | '=' | '#' => {
                out.push('\\');
                out.push(c);
            }
            c => out.push(c),
        }
    }
    out
}

fn unescape(text: &str) -> Result<String, String> {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        out.push(match chars.next() {
            Some('\\') => '\\',
            Some('t') => '\t',
            Some('n') => '\n',
            Some('r') => '\r',
            Some(c @ (';' | ',' | '=' | '#')) => c,
            _ => return Err(format!("`{text}` holds an invalid backslash escape")),
        });
    }
    Ok(out)
}

fn split_unescaped(text: &str, sep: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let (mut start, mut escaped) = (0, false);
    for (at, c) in text.char_indices() {
        if escaped {
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == sep {
            parts.push(&text[start..at]);
            start = at + c.len_utf8();
        }
    }
    parts.push(&text[start..]);
    parts
}

impl fmt::Display for PatchOutcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PatchOutcome::Caught(tests) => {
                let names: Vec<&str> = tests.iter().map(|t| t.name.as_str()).collect();
                write!(f, "caught by {}", names.join(", "))
            }
            PatchOutcome::Survived => f.write_str("survived (all tests passed)"),
            PatchOutcome::Clean => f.write_str("passed all tests"),
            PatchOutcome::FalseReject(tests) => {
                let names: Vec<&str> = tests.iter().map(|t| t.name.as_str()).collect();
                write!(f, "failed tests {}", names.join(", "))
            }
            PatchOutcome::Unbuilt { src, reason } => write!(
                f,
                "did not build ({} built): {reason}",
                if *src { "`src`" } else { "not even `src`" }
            ),
            PatchOutcome::OutOfScope(why) => write!(f, "left scope: {why}"),
            PatchOutcome::Unapplied(why) => write!(f, "did not apply: {why}"),
        }
    }
}
