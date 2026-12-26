use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};
use std::path::Path;
use std::time::Duration;

use fair_base::{CheckEnd, CitedText, Digest, NoVerdict, RepoPath};
use fair_lang::{FindingCites, FindingWords, NodeName};
use fair_layer::{LayerWords, engine::StageKey};
use fair_os::{Disk, End};
use serde::{Deserialize, Serialize};

use crate::call::Called;
use crate::{CheckAsk, CheckId, CheckOn};

/// The most bytes of what a check printed its excerpt keeps from each end.
const EXCERPT_END: usize = 4 * 1024;
/// The longest excerpt kept whole: both ends and the line that counts what was left out between them.
pub(crate) const EXCERPT_WHOLE: usize = 2 * EXCERPT_END + 64;
/// The most paths a result names.
const NAMED_PATHS: usize = 64;
/// The most bytes of one block a result keeps under a path.
const NAMED_BLOCK: usize = 2 * 1024;
/// The most bytes of blocks a result keeps under all its paths.
const NAMED_ALL: usize = 16 * 1024;
/// The most bytes of declared checks' blocks the failing part of a brief carries, and the refusals of the same selection, beside a line for each check and path they name.
const FAILING_ALL: usize = 16 * 1024;

/// What stands after a path whose blocks an earlier check said or the budget left out.
const NO_BLOCKS: &str = ", whose errors are said above or left out\n";

/// What a check gave: the call it answers, with the design check's scope or a declared check's target, the digest of the tree, the commit and the ignored files it ran on, how it ended with the verdict the checks decided, every finding of the design check or an excerpt of what a declared check printed, cut once as it ran, and each path a failure names with the blocks that name it, under one budget. A person reads it whole; [`CheckResult::cut`] gives the kilobytes an agent's context and the saved state keep. Only the checks make one, and one read from its saved form keeps its paths under the same budget.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, fair_base::Leaf)]
#[serde(from = "Saved")]
pub struct CheckResult {
    /// A declared check's name and definition fingerprint. Older results cannot prove a closure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    definition: Option<fair_base::Cell>,
    call: Called,
    /// None for a folder no repository holds, whose result answers no ask.
    on: Option<Digest>,
    outcome: CheckEnd,
    excerpt: Shown,
    #[parts(text)]
    named: BTreeMap<RepoPath, Vec<String>>,
    /// For each path in `named`, the other files that declare the private items its error blocks read.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    declared: BTreeMap<RepoPath, BTreeSet<RepoPath>>,
    /// The blocks the budget left out, and the paths.
    left_out: (usize, usize),
    /// A run's deliverable and the error findings of its judgement, which the gate refuses whole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    departing: Option<Box<Departing>>,
    /// Whether this check ran in relaxed mode (lint-relaxed declared check or compile-only stage run), so it never satisfies a strict ask on the same tree.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    relaxed: bool,
}

/// What a run found that departs from its deliverable's design: the deliverable it ran for, as the design names it, each behavioral disagreement error as a line, each mismatch that has to be investigated, each missing-coverage error as a line, and each gap its judgement states as its line without its place, which a settle says beside the design check's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, fair_base::Leaf)]
struct Departing {
    name: NodeName,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    only_unsupported: bool,
    #[parts(text)]
    errors: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    mismatches: Vec<Mismatch>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[parts(text)]
    missing: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[parts(text)]
    gaps: Vec<String>,
}

impl Departing {
    /// Whether anything in it fails its run.
    fn fails(&self) -> bool {
        !self.errors.is_empty() || !self.mismatches.is_empty() || !self.missing.is_empty()
    }

    /// Each line it fails its run by, with its missing coverage where `missing`, round-robin across error categories.
    fn failures(&self, missing: bool) -> Vec<String> {
        let mismatches = self.mismatches.iter().map(|mismatch| mismatch.line.clone());
        let disagreements: Vec<String> = self.errors.iter().cloned().chain(mismatches).collect();
        let missing: &[String] = if missing { &self.missing } else { &[] };
        interleave_error_categories(&disagreements, missing)
    }
}

/// Something the code was seen to do that departs from the design, where the code, the design or what was recorded may be wrong: the line that says it, and the key it keeps in every run that finds it, which holds no line number.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, fair_base::Leaf)]
pub(crate) struct Mismatch {
    #[parts(text)]
    pub(crate) key: String,
    #[parts(text)]
    pub(crate) line: String,
}

/// The findings that fail a stage run, by what each asks.
#[derive(Debug, Default)]
pub(crate) struct Departures {
    /// Those its worker must fix, as lines.
    pub(crate) errors: Vec<String>,
    /// Those that have to be investigated.
    pub(crate) mismatches: Vec<Mismatch>,
    /// Those a later stage owes, as lines.
    pub(crate) missing: Vec<String>,
}

/// What a result shows of its run: what the program printed, cut once, or the design check's findings; or why the run gave no verdict or the design did not read, in its owner's words.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, fair_base::Leaf)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Shown {
    /// The text.
    Printed(#[parts(text)] String),
    /// The words.
    Said(#[parts(text)] FindingWords),
}

/// A result as it is saved or sent, its paths read back under the budget that bound them.
#[derive(Deserialize)]
struct Saved {
    #[serde(default)]
    definition: Option<fair_base::Cell>,
    call: Called,
    on: Option<Digest>,
    outcome: CheckEnd,
    excerpt: Shown,
    named: BTreeMap<RepoPath, Vec<String>>,
    #[serde(default)]
    declared: BTreeMap<RepoPath, BTreeSet<RepoPath>>,
    left_out: (usize, usize),
    #[serde(default)]
    departing: Option<Box<Departing>>,
    #[serde(default)]
    relaxed: bool,
}

impl From<Saved> for CheckResult {
    fn from(saved: Saved) -> CheckResult {
        let (named, (blocks, paths)) = bounded(saved.named);
        let mut declared = saved.declared;
        declared.retain(|path, _| named.contains_key(path));
        CheckResult {
            definition: saved.definition,
            call: saved.call,
            on: saved.on,
            outcome: saved.outcome,
            excerpt: saved.excerpt,
            named,
            declared,
            left_out: (saved.left_out.0 + blocks, saved.left_out.1 + paths),
            departing: saved.departing,
            relaxed: saved.relaxed,
        }
    }
}

/// What happened to a check that ended as `end`, as it reads after the check's name.
#[must_use]
pub const fn what_happened(end: CheckEnd) -> &'static str {
    match end {
        CheckEnd::Passed => "passed",
        CheckEnd::Failed => "failed",
        CheckEnd::NoVerdict(why) => match why {
            NoVerdict::Stopped => "was stopped by a person",
            NoVerdict::TimedOut => "ran out of time and was killed",
            NoVerdict::Unrun => "could not start",
            NoVerdict::PoolStopped => "was cut off because the job was stopping",
            NoVerdict::Machine => {
                "broke off because git or the disk failed while it read the files"
            }
            NoVerdict::Unheard => "crashed before it could report a result",
            NoVerdict::NoDesign => "found no design to check",
            NoVerdict::NoScope => "was asked about a folder or node that the design does not have",
        },
    }
}

impl CheckResult {
    /// What happened to its check, as it reads after the check's name.
    #[must_use]
    pub const fn what_happened(&self) -> &'static str {
        what_happened(self.outcome)
    }

    /// It with the time `limit` its run was killed at, where it ran out of time.
    pub(crate) fn at_limit(mut self, limit: Duration) -> CheckResult {
        if self.outcome.no_verdict() == Some(NoVerdict::TimedOut)
            && let Shown::Printed(text) = &mut self.excerpt
        {
            let _ = write!(
                text,
                "\nIts limit is {}s, which `check_timeout_secs` sets.",
                limit.as_secs()
            );
        }
        self
    }

    /// The result of the declared `call` on the tree `on` digests, whose program ended as `end` says, with the paths a failure's output names (stripping `slot_dir` from absolute paths and resolving crate-relative paths under `--manifest-path`).
    pub(crate) fn ran(
        call: Called,
        on: Digest,
        end: &End,
        slot_dir: Option<&Path>,
        check_args: &[String],
    ) -> CheckResult {
        let outcome = end.by().verdict();
        let (named, mut declared) = if outcome.failed() {
            of_output(&end.printed().to_string(), slot_dir, check_args)
        } else {
            (BTreeMap::new(), BTreeMap::new())
        };
        let result = CheckResult::printed((call, on), end, outcome, named);
        declared.retain(|path, _| result.named.contains_key(path));
        CheckResult { declared, ..result }
    }

    /// The result of the run `call` on the tree `on` digests whose program `end` says ended without the output the run judges: it ended with no verdict, or failed, or exited well and wrote nothing, which fails. It says which before what the program printed, and names no path, since what failed is not a file to write again.
    pub(crate) fn unran(call: Called, on: Digest, end: &End) -> CheckResult {
        let (outcome, why) = match end.by().verdict() {
            CheckEnd::Passed => (
                CheckEnd::Failed,
                "the program ended well and wrote nothing to the file its last argument names, where the run reads its results".to_owned(),
            ),
            other => (other, format!("the program {}", end.by())),
        };
        let printed = end.printed().excerpt(EXCERPT_END, EXCERPT_END).to_string();
        let shown = if printed.is_empty() {
            why
        } else {
            format!("{why}; it printed:\n{printed}")
        };
        CheckResult::of(
            (call, Some(on)),
            outcome,
            Shown::Printed(shown),
            BTreeMap::new(),
        )
    }

    /// The result of `call` on the tree `on` digests whose program ended as `end` says with `outcome`, showing what it printed and how it ended.
    fn printed(
        (call, on): (Called, Digest),
        end: &End,
        outcome: CheckEnd,
        named: BTreeMap<RepoPath, Vec<String>>,
    ) -> CheckResult {
        let mut shown = end.printed().excerpt(EXCERPT_END, EXCERPT_END).to_string();
        // A run that gave no verdict, or did not exit with a code, shows how it ended.
        if outcome.no_verdict().is_some() || !end.by().exited_with_code() {
            if shown.is_empty() {
                shown = end.by().to_string();
            } else {
                shown.push('\n');
                shown.push_str(&end.by().to_string());
            }
        }
        CheckResult::of((call, Some(on)), outcome, Shown::Printed(shown), named)
    }

    /// The result of `call` on the tree `on` digests that gave no verdict for `why`, as `said` words it, which says nothing where none.
    pub(crate) fn none(
        call: Called,
        on: Digest,
        why: NoVerdict,
        said: Option<FindingWords>,
    ) -> CheckResult {
        let outcome = CheckEnd::NoVerdict(why);
        let shown = said.map_or_else(|| Shown::Printed(String::new()), Shown::Said);
        CheckResult::of((call, Some(on)), outcome, shown, BTreeMap::new())
    }

    /// The result of `ask` that gave no verdict for `why`, preserving `ask`'s strictness so a relaxed `NoVerdict` answers its own ask and never answers a strict ask.
    pub(crate) fn none_for(
        ask: &CheckAsk,
        why: NoVerdict,
        said: Option<FindingWords>,
    ) -> CheckResult {
        CheckResult::none(ask.call(), ask.on.digest(), why, said).with_relaxed(ask.relaxed())
    }

    /// A failed declared check whose message is bounded via [`excerpt`] at construction time.
    pub(crate) fn failed_printed(
        (call, on): (Called, Digest),
        message: &str,
        named: BTreeMap<RepoPath, Vec<String>>,
    ) -> CheckResult {
        CheckResult::of(
            (call, Some(on)),
            CheckEnd::Failed,
            Shown::Printed(excerpt(message)),
            named,
        )
    }

    /// The one maker: the result of `call` on the tree `on` digests, none for a folder, what it shows, and `named` bounded. A design result's outcome comes only from [`crate::DesignRun`]'s one rule.
    pub(crate) fn of(
        (call, on): (Called, Option<Digest>),
        outcome: CheckEnd,
        excerpt: Shown,
        named: BTreeMap<RepoPath, Vec<String>>,
    ) -> CheckResult {
        let (named, left_out) = bounded(named);
        CheckResult {
            definition: None,
            call,
            on,
            outcome,
            excerpt,
            named,
            declared: BTreeMap::new(),
            left_out,
            departing: None,
            relaxed: false,
        }
    }

    /// A run before implementation can record observations but cannot vouch for the result.
    #[must_use]
    pub const fn is_preliminary(&self) -> bool {
        self.relaxed && !matches!(self.call, Called::Check(_))
    }

    /// Marks whether this result came from a relaxed check run.
    pub(crate) fn with_relaxed(mut self, relaxed: bool) -> CheckResult {
        self.relaxed = relaxed;
        self
    }

    /// Whether this result came from a relaxed check run (lint-relaxed declared check or compile-only stage run).
    #[must_use]
    pub const fn is_relaxed(&self) -> bool {
        self.relaxed
    }

    /// It as the result of a run for the deliverable `name`, whose judgement found `departures` and `gaps`.
    pub(crate) fn departing(
        self,
        name: NodeName,
        departures: Departures,
        gaps: Vec<String>,
        only_unsupported: bool,
    ) -> CheckResult {
        let Departures {
            errors,
            mismatches,
            missing,
        } = departures;
        CheckResult {
            departing: Some(Box::new(Departing {
                name,
                only_unsupported,
                errors,
                mismatches,
                missing,
                gaps,
            })),
            ..self
        }
    }

    /// A full run left only unsupported requirements. Its strict verdict still fails.
    #[must_use]
    pub fn only_unsupported(&self) -> bool {
        self.outcome.failed()
            && !self.relaxed
            && matches!(self.call, Called::Run(_))
            && (self.departing.as_ref())
                .is_some_and(|run| run.only_unsupported && run.mismatches.is_empty())
    }

    /// This run's result less its mismatches, which ask for an investigation: it passes when nothing else failed it.
    #[must_use]
    pub fn less_mismatches(&self) -> CheckResult {
        let Some(departing) = (self.departing.as_deref()).filter(|run| !run.mismatches.is_empty())
        else {
            return self.clone();
        };
        self.left(Departing {
            mismatches: Vec::new(),
            ..departing.clone()
        })
    }

    /// It with `departing` left of what it found.
    fn left(&self, departing: Departing) -> CheckResult {
        let outcome = if departing.fails() {
            CheckEnd::Failed
        } else {
            CheckEnd::Passed
        };
        CheckResult {
            outcome,
            departing: Some(Box::new(departing)),
            ..self.clone()
        }
    }

    /// Each mismatch its judgement found, as the key it keeps in every run and the line that says it.
    pub fn mismatches(&self) -> impl Iterator<Item = (&str, &str)> {
        (self.departing.iter())
            .flat_map(|departing| &departing.mismatches)
            .map(|mismatch| (mismatch.key.as_str(), mismatch.line.as_str()))
    }

    /// Whether it is a run that gave no judgement, so what it does not name may still hold.
    #[must_use]
    pub fn unjudged(&self) -> bool {
        matches!(self.call, Called::Run(_)) && self.departing.is_none()
    }

    /// This run's result less each error and mismatch that `before`, the same run on the tree its change started from, finds too, and those as a result of their own: the result whole and none when this is no failed run of `before`'s stage or `before` finds none of them. A mismatch is the same by its key, since a recording made again moves its line. A run left with no error, no mismatch and nothing missing passes.
    #[must_use]
    pub fn less_inherited(&self, before: &CheckResult) -> (CheckResult, Option<CheckResult>) {
        let (Called::Run(stage), Called::Run(earlier)) = (&self.call, &before.call) else {
            return (self.clone(), None);
        };
        let (Some(departing), Some(was)) = (self.departing.as_deref(), before.departing.as_deref())
        else {
            return (self.clone(), None);
        };
        let (inherited, own): (Vec<String>, Vec<String>) =
            (departing.errors.iter().cloned()).partition(|error| was.errors.contains(error));
        let (stood, new): (Vec<Mismatch>, Vec<Mismatch>) = (departing.mismatches.iter().cloned())
            .partition(|mismatch| was.mismatches.iter().any(|had| had.key == mismatch.key));
        let none_inherited = inherited.is_empty() && stood.is_empty();
        if stage != earlier || !self.outcome.failed() || none_inherited {
            return (self.clone(), None);
        }
        let left = self.left(Departing {
            errors: own,
            mismatches: new,
            ..departing.clone()
        });
        let theirs = CheckResult {
            departing: Some(Box::new(Departing {
                errors: inherited,
                mismatches: stood,
                missing: Vec::new(),
                gaps: Vec::new(),
                ..departing.clone()
            })),
            ..self.clone()
        };
        (left, Some(theirs))
    }

    /// Each gap a run's judgement stated, as its line without its place: none for any other check, whose gaps a settle reads from the design check's findings.
    #[must_use]
    pub fn gaps(&self) -> &[String] {
        self.departing
            .as_deref()
            .map_or(&[], |departing| &departing.gaps)
    }

    /// It in kilobytes, as an agent's context and the saved state keep it: a design check's findings cut once to its first and last few KiB with a line that counts what was left out between them, and a declared check's excerpt kept as its run cut it.
    #[must_use]
    pub fn cut(self) -> CheckResult {
        if self.call.check().declared_name().is_some() {
            return self;
        }
        let excerpt = match self.excerpt {
            Shown::Printed(text) => Shown::Printed(excerpt(&text)),
            Shown::Said(words) => Shown::Said(words),
        };
        CheckResult { excerpt, ..self }
    }

    /// The check, as a status and a view name it.
    #[must_use]
    pub fn check(&self) -> CheckId {
        self.call.check()
    }

    /// It as the answer for what `on` is the digest of, which gives the check nothing else to read.
    pub(crate) fn on(self, on: Digest) -> CheckResult {
        CheckResult {
            on: Some(on),
            ..self
        }
    }

    pub(crate) fn with_definition(mut self, definition: &[u8]) -> Self {
        self.definition = format!("{}-{}", self.check(), Digest::of(definition))
            .parse()
            .ok();
        self
    }

    /// Stable across changes to checked files and distinct for different commands of the same name.
    #[must_use]
    pub fn evidence_key(&self) -> Option<&fair_base::Cell> {
        self.evidence_call()?;
        self.definition.as_ref()
    }

    /// The exact whole declared check a worker can cite, excluding scoped, relaxed and infrastructure results.
    #[must_use]
    pub fn evidence_call(&self) -> Option<&crate::CheckCall> {
        let Called::Check(call) = &self.call else {
            return None;
        };
        (self.on.is_some()
            && self.whole()
            && !self.is_relaxed()
            && self.check().declared_name().is_some())
        .then_some(call)
    }

    /// Actionable named failures, one per file. Each reference includes the checked revision
    /// and diagnostic text. A rerun cannot silently retarget a selection to another file.
    pub fn diagnostics(&self) -> impl Iterator<Item = (String, &RepoPath)> {
        let eligible = self.evidence_key().is_some() && self.outcome.failed();
        self.named.iter().filter_map(move |(path, blocks)| {
            if !eligible
                || !blocks
                    .iter()
                    .any(|block| named_block_priority(&strip_ansi(block)) < 2)
            {
                return None;
            }
            let key = format!("{:?} {:?} {path} {blocks:?}", self.definition, self.on);
            Some((Digest::of(key.as_bytes()).to_string(), path))
        })
    }

    /// The call it answers.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn call(&self) -> &Called {
        &self.call
    }

    /// Whether it answers `ask`: it ran with the same call and strictness on the same tree, commit and ignored files, and it says something of that tree, so a run the pool's stop, a lost thread or a machine fault ended answers nothing and its ask still waits.
    #[must_use]
    pub fn answers(&self, ask: &CheckAsk) -> bool {
        self.outcome.of_tree()
            && self.call == ask.call()
            && self.on == Some(ask.on.digest())
            && self.relaxed == ask.relaxed()
    }

    /// Whether it is the result of a run, of any stage, on the tree `on` stands for, and says something of that tree: what a task keeps while its handed result waits.
    #[must_use]
    pub fn runs_on(&self, on: &CheckOn) -> bool {
        self.outcome.of_tree()
            && matches!(self.call, Called::Run(_))
            && self.on == Some(on.digest())
    }

    /// Whether a task keeps `kept`, an earlier result of the same check, beside it: both are runs, on different trees, as a run on a task's merged result and the same run on its change's accepted tree are.
    #[must_use]
    pub fn stands_beside(&self, kept: &CheckResult) -> bool {
        matches!(self.call, Called::Run(_)) && self.call == kept.call && self.on != kept.on
    }

    /// Whether it ran its whole check: the design check with no scope, or a declared check with no target, as its call says.
    #[must_use]
    pub fn whole(&self) -> bool {
        self.call.whole()
    }

    /// How it ended.
    #[must_use]
    pub fn outcome(&self) -> CheckEnd {
        self.outcome
    }

    /// Whether any result in `results` is a failed declared check.
    #[must_use]
    pub fn any_declared_failed(results: &[CheckResult]) -> bool {
        results
            .iter()
            .any(|result| result.outcome.failed() && result.check().declared_name().is_some())
    }

    /// Every finding of the design check, or what a declared check printed, cut once as it ran to its first and last few KiB with a line that counts what was left out between them, what `fair-os` left out of a long run among it; or why it gave no verdict.
    #[must_use]
    pub fn excerpt(&self) -> Excerpt<'_> {
        Excerpt(&self.excerpt)
    }

    /// Whether this result's excerpt contains a cut marker (`[N bytes left out]`) produced when
    /// output exceeded the raw byte budget.
    #[must_use]
    pub fn is_excerpt_cut(&self) -> bool {
        has_excerpt_cut_marker(&self.excerpt().to_string())
    }

    /// A concise structured summary of this result for feeds and oversized failures:
    /// passing runs keep only summary lines, failing verification runs deduplicate and balance
    /// across error categories, and failing declared or design checks lead with severity-ranked
    /// diagnostic blocks instead of raw head/tail byte slices.
    #[must_use]
    pub fn summary(&self) -> String {
        if !self.outcome.passed()
            && let Some(departing) = self
                .departing
                .as_deref()
                .filter(|departing| departing.fails())
        {
            return summarize_dedup_lines(&departing.failures(true), SUMMARY_MAX_LINES, "failure");
        }
        let raw_owned = self.excerpt().to_string();
        let cleaned = strip_ansi(&raw_owned);
        let raw = cleaned.as_ref();
        if self.outcome.passed() {
            return summarize_passing(raw);
        }
        if !self.named.is_empty() && has_actionable_named_blocks(&self.named) {
            return summarize_named_blocks(
                &self.named,
                self.left_out.0,
                raw,
                self.outcome.no_verdict().is_some(),
            );
        }
        summarize_unstructured_failure(raw, self.outcome.no_verdict().is_some())
    }

    /// When this result is a failed `Called::Run(stage)` with missing-coverage items (whether or
    /// not behavioral errors are also present), returns that run stage and its missing-coverage lines.
    #[must_use]
    pub fn missing_coverage(&self) -> Option<(&StageKey, &[String])> {
        if self.outcome.passed() {
            return None;
        }
        let Called::Run(stage) = &self.call else {
            return None;
        };
        let departing = self.departing.as_deref()?;
        if departing.missing.is_empty() {
            None
        } else {
            Some((stage, &departing.missing))
        }
    }

    /// Records one failed `Called::Run` result into `runs` or `unran`, deferring unran and missing-coverage errors when `deferred` holds, with every line round-robin across error categories, since each line is a cause of the run's refusal that no other text holds.
    fn push_run_failure(
        &self,
        check: CheckId,
        deferred: bool,
        runs: &mut Vec<Departing>,
        unran: &mut Vec<UnranCheck>,
    ) {
        if let Some(departing) = self
            .departing
            .as_deref()
            .filter(|departing| departing.fails())
        {
            let kept = departing.failures(!deferred);
            if kept.is_empty() {
                return;
            }
            runs.push(Departing {
                name: departing.name.clone(),
                only_unsupported: departing.only_unsupported,
                errors: kept,
                mismatches: Vec::new(),
                missing: Vec::new(),
                gaps: Vec::new(),
            });
        } else if !deferred {
            unran.push(UnranCheck {
                check,
                ended: self.outcome.no_verdict(),
                excerpt: self.excerpt().to_string(),
            });
        }
    }

    /// The paths of the non-passing results in `results` for which `owns` holds, with each check's blocks on each, under one budget that leaves out blocks and never a check or a path it names, alongside any verification runs that failed or did not complete and any declared checks that failed or gave no verdict outside `owns`. When `defer_run` holds for a run's stage (because that stage has an unaccepted task in the same change), unran failures and missing-coverage errors are deferred to that pending task while behavioral disagreements are still refused immediately. Results that passed are skipped so every caller passes its results unfiltered.
    #[must_use]
    pub fn failing(
        results: &[CheckResult],
        owns: impl Fn(&RepoPath) -> bool,
        defer_run: impl Fn(&StageKey) -> bool,
    ) -> Failing {
        let mut paths: Vec<RepoPath> = Vec::new();
        let mut other_paths: Vec<RepoPath> = Vec::new();
        let mut checks: Vec<FailedCheck> = Vec::new();
        let mut runs: Vec<Departing> = Vec::new();
        let mut unran: Vec<UnranCheck> = Vec::new();
        let mut unowned: Vec<UnownedCheck> = Vec::new();
        let mut seen_blocks: std::collections::BTreeSet<(RepoPath, String)> =
            std::collections::BTreeSet::new();
        let mut seen_unowned: std::collections::BTreeSet<(Vec<RepoPath>, String)> =
            std::collections::BTreeSet::new();
        let mut bytes = 0_usize;
        let mut left = 0_usize;
        for result in results.iter().filter(|result| !result.outcome.passed()) {
            let check = result.check();
            let defer = match &result.call {
                Called::Run(stage) => Some(defer_run(stage)),
                _ => None,
            };
            if let Some(defer) = defer {
                result.push_run_failure(check, defer, &mut runs, &mut unran);
                continue;
            }
            let mut on: Vec<(RepoPath, Vec<String>)> = Vec::new();
            let mut declared_outside: Vec<RepoPath> = Vec::new();
            let mut outside: Vec<RepoPath> = Vec::new();
            if result.outcome.failed() {
                for (path, blocks) in &result.named {
                    if owns(path) {
                        if !paths.contains(path) {
                            paths.push(path.clone());
                        }
                        for declared in result.declared.get(path).into_iter().flatten() {
                            if !owns(declared) && !declared_outside.contains(declared) {
                                declared_outside.push(declared.clone());
                            }
                        }
                        bytes += check.to_string().len() + path.as_str().len() + 10;
                        let mut kept = Vec::new();
                        for block in blocks {
                            let said = (path.clone(), block.clone());
                            if seen_blocks.contains(&said) {
                                continue;
                            }
                            if bytes + block.len() + 2 > FAILING_ALL {
                                left += 1;
                                continue;
                            }
                            bytes += block.len() + 2;
                            seen_blocks.insert(said);
                            kept.push(block.clone());
                        }
                        on.push((path.clone(), kept));
                    } else {
                        outside.push(path.clone());
                        if !other_paths.contains(path) {
                            other_paths.push(path.clone());
                        }
                    }
                }
            }
            if !on.is_empty() {
                checks.push(FailedCheck {
                    check,
                    on,
                    declared_outside,
                });
            } else if check.declared_name().is_some() {
                let excerpt = result.excerpt().to_string();
                if seen_unowned.insert((outside.clone(), excerpt.clone())) {
                    unowned.push(UnownedCheck {
                        check,
                        paths: outside,
                        excerpt,
                        ended: result.outcome.no_verdict(),
                    });
                }
            }
            left += result.left_out.0;
        }
        Failing {
            paths,
            other_paths,
            checks,
            runs,
            unran,
            unowned,
            left,
        }
    }
}

/// The paths failed checks name that one reader owns, with each check's blocks on each path, each failed run's findings whole, and any declared checks that did not pass outside the reader's paths, kilobytes however many checks failed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Failing {
    paths: Vec<RepoPath>,
    /// Paths outside `owns` named by failed declared checks.
    #[serde(default)]
    other_paths: Vec<RepoPath>,
    checks: Vec<FailedCheck>,
    /// The runs whose judgement found errors, which no path holds.
    #[serde(default)]
    runs: Vec<Departing>,
    /// Verification runs that exited non-zero, wrote no output, or gave no verdict.
    #[serde(default)]
    unran: Vec<UnranCheck>,
    /// Declared checks that failed or gave no verdict with no diagnostics inside `owns`.
    #[serde(default)]
    unowned: Vec<UnownedCheck>,
    /// The blocks the budget left out.
    left: usize,
}

/// One verification run that failed before producing judged findings.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct UnranCheck {
    check: CheckId,
    /// What kept it from a result, none where it failed.
    #[serde(default)]
    ended: Option<NoVerdict>,
    excerpt: String,
}

/// One declared check that did not pass and named no file inside `owns`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct UnownedCheck {
    check: CheckId,
    paths: Vec<RepoPath>,
    excerpt: String,
    /// What kept it from a result, none where it failed.
    #[serde(default)]
    ended: Option<NoVerdict>,
}

/// One failed check's blocks the budget kept, on each path it names, none where an earlier check said them all or the budget left them out, and the files outside `owns` that declare the private items its errors on those paths read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct FailedCheck {
    check: CheckId,
    on: Vec<(RepoPath, Vec<String>)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    declared_outside: Vec<RepoPath>,
}

impl Failing {
    /// The paths inside `owns` named by failed checks.
    #[must_use]
    pub fn paths(&self) -> &[RepoPath] {
        &self.paths
    }

    /// The paths outside `owns` named by failed declared checks.
    #[must_use]
    pub fn other_paths(&self) -> &[RepoPath] {
        &self.other_paths
    }

    /// Refusals for declared checks that did not pass and named no file inside `owns` (such as an upstream compile error, linker error, or check timeout).
    #[must_use]
    pub fn unowned_refusals(&self) -> Vec<LayerWords> {
        let mut out = Vec::new();
        for failed in &self.unowned {
            let Some(name) = failed.check.declared_name() else {
                continue;
            };
            let mut text = CitedText::<FindingCites>::new()
                .text("Check ")
                .cite(name.clone());
            if let Some(why) = failed.ended {
                text = (text.text(" ").text(what_happened(CheckEnd::NoVerdict(why))))
                    .text(", so your code could not be verified:");
            } else if failed.paths.is_empty() {
                text = text.text(" failed without naming a file you write:");
            } else {
                text = text.text(" failed outside files you write (");
                for (idx, path) in failed.paths.iter().enumerate() {
                    if idx > 0 {
                        text = text.text(", ");
                    }
                    text = text.cite(path.clone());
                }
                text = text.text("), so your code could not be verified:");
            }
            if !failed.excerpt.trim().is_empty() {
                text = text.text("\n").text(&failed.excerpt);
            }
            let words: FindingWords = fair_base::said!(&text);
            out.push(words.widen());
        }
        out
    }

    /// Each failed check's refusal of the files it names, in this crate's own words, citing the check by its name and each file, holding the blocks this selection kept under its one budget. The submit asks only declared checks and verification runs, so the design check refuses none.
    #[must_use]
    pub fn refusals(&self) -> Vec<LayerWords> {
        let mut out = Vec::new();
        for failed in &self.checks {
            let Some(name) = failed.check.declared_name() else {
                continue;
            };
            let mut text = CitedText::<FindingCites>::new()
                .text("Your check ")
                .cite(name.clone());
            if name.to_string().starts_with("cargo_dep_") {
                text = text.text(" fails in a downstream consumer (adjust your crate's API to match these callers, or report a `concrete edit needed` finding with the sibling file’s repository path in `node`):");
            } else if failed.declared_outside.is_empty() {
                text = text.text(" fails in files you write:");
            } else {
                text = text.text(" fails in files you write, reading items declared private in ");
                for (idx, path) in failed.declared_outside.iter().enumerate() {
                    if idx > 0 {
                        text = text.text(", ");
                    }
                    text = text.cite(path.clone());
                }
                text = text.text(", which you do not write: their visibility is set there, so report a `concrete edit needed` finding on that file with the change it needs:");
            }
            for (path, blocks) in &failed.on {
                text = text.text("\n").cite(path.clone());
                text = if blocks.is_empty() {
                    text.text(NO_BLOCKS)
                } else {
                    text.text(":\n").text(&blocks.join("\n\n")).text("\n")
                };
            }
            if self.left > 0 {
                text = text.text(&format!("\n[{} more blocks left out]\n", self.left));
            }
            let words: FindingWords = fair_base::said!(&text);
            out.push(words.widen());
        }
        for run in &self.runs {
            let mut text = CitedText::<FindingCites>::new()
                .text("Your change departs from the verification ")
                .cite(run.name.cited())
                .text(":");
            for error in &run.errors {
                text = text.text("\n").text(error);
            }
            let words: FindingWords = fair_base::said!(&text);
            out.push(words.widen());
        }
        for failed in &self.unran {
            let mut text = CitedText::<FindingCites>::new().text(&format!(
                "Verification run `{}` {}:",
                failed.check,
                what_happened(failed.ended.map_or(CheckEnd::Failed, CheckEnd::NoVerdict))
            ));
            if !failed.excerpt.trim().is_empty() {
                text = text.text("\n").text(&failed.excerpt);
            }
            let words: FindingWords = fair_base::said!(&text);
            out.push(words.widen());
        }
        out
    }
}

/// Each check's blocks on each path, with a line that counts the blocks the budget left out.
impl fmt::Display for Failing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for failed in &self.checks {
            for (path, blocks) in &failed.on {
                write!(f, "\n`{}` on {path}", failed.check)?;
                if blocks.is_empty() {
                    f.write_str(NO_BLOCKS)?;
                } else {
                    write!(f, ":\n{}\n", blocks.join("\n\n"))?;
                }
            }
        }
        for run in &self.runs {
            write!(
                f,
                "\nyour change departs from the verification {}:\n{}\n",
                run.name,
                run.errors.join("\n")
            )?;
        }
        if self.left > 0 {
            writeln!(f, "\n[{} more blocks left out]", self.left)?;
        }
        Ok(())
    }
}

fair_base::typed_text!(Failing);

/// A check's excerpt: what its program printed, or the design check's findings, as this crate cut it; or why it gave no verdict, in its owner's words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Excerpt<'r>(&'r Shown);

/// Printed text as one piece; words as their pieces.
impl fair_base::TypedText for Excerpt<'_> {
    type Ref = FindingCites;

    fn render<T: fair_base::Render<FindingCites> + ?Sized>(&self, to: &mut T) -> fmt::Result {
        match self.0 {
            Shown::Printed(text) => to.text(text),
            Shown::Said(words) => words.render(to),
        }
    }
}

/// Printed text is this crate's words; words keep their author.
impl fair_base::OwnWords for Excerpt<'_> {
    type Ref = FindingCites;

    fn words(&self) -> FindingWords {
        match self.0 {
            Shown::Printed(text) => fair_base::said!(text),
            Shown::Said(words) => words.clone(),
        }
    }
}

/// Its words, read plainly.
impl fmt::Display for Excerpt<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&fair_base::Plainly(self), f)
    }
}

/// `shown` cut to its first and last [`EXCERPT_END`] bytes, with a line that counts the bytes between them; whole when it fits.
fn excerpt(shown: &str) -> String {
    if shown.len() <= EXCERPT_WHOLE {
        return shown.to_owned();
    }
    let head = shown.floor_char_boundary(EXCERPT_END.min(shown.len()));
    let tail = shown.ceil_char_boundary(shown.len().saturating_sub(EXCERPT_END).max(head));
    let between = u64::try_from(tail - head).unwrap_or(u64::MAX);
    format!(
        "{}\n[{between} bytes left out]\n{}",
        &shown[..head],
        &shown[tail..]
    )
}

/// `named` under the budget: at most [`NAMED_PATHS`] paths, each block cut to [`NAMED_BLOCK`] bytes, and [`NAMED_ALL`] bytes in all, with how many blocks and paths it left out.
fn bounded(
    named: BTreeMap<RepoPath, Vec<String>>,
) -> (BTreeMap<RepoPath, Vec<String>>, (usize, usize)) {
    let (mut kept, mut all) = (BTreeMap::new(), 0);
    let (mut blocks_out, mut paths_out) = (0, 0);
    for (path, blocks) in named {
        if kept.len() == NAMED_PATHS {
            paths_out += 1;
            blocks_out += blocks.len();
            continue;
        }
        let mut held = Vec::new();
        for block in blocks {
            // A block cut before keeps its length, so a result read back is cut as it was.
            let block = if block.len() > NAMED_BLOCK + 64 {
                let end = block.floor_char_boundary(NAMED_BLOCK);
                format!("{}\n[{} bytes left out]", &block[..end], block.len() - end)
            } else {
                block
            };
            if all + block.len() > NAMED_ALL {
                blocks_out += 1;
                continue;
            }
            all += block.len();
            held.push(block);
        }
        if held.is_empty() {
            paths_out += 1;
        } else {
            kept.insert(path, held);
        }
    }
    (kept, (blocks_out, paths_out))
}

/// Extracts parent and ancestor directories of `--manifest-path` arguments so crate-relative (`src/lib.rs`) and workspace-relative (`fair-deliver/src/selected.rs`) compiler paths resolve to repository-relative paths (`crates/language/fair-deliver/src/selected.rs`).
fn manifest_dirs(args: &[String]) -> Vec<&str> {
    let mut dirs = Vec::new();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        let manifest = if arg == "--manifest-path" {
            iter.next().map(String::as_str)
        } else {
            arg.strip_prefix("--manifest-path=")
        };
        if let Some(manifest) = manifest {
            let mut cur = manifest;
            while let Some((parent, _)) = cur.rsplit_once('/') {
                if parent.is_empty() {
                    break;
                }
                if !dirs.contains(&parent) {
                    dirs.push(parent);
                }
                cur = parent;
            }
        }
    }
    dirs
}

/// Normalizes a printed file path against `slot_dir` (stripping absolute slot prefixes such as rustfmt's `Diff in /.../slot/0/...`) and `--manifest-path` parent directories.
fn normalize_path(
    raw: &str,
    prefixes: &[String],
    slot_dir: Option<&Path>,
    bases: &[&str],
) -> Option<RepoPath> {
    let stripped = prefixes
        .iter()
        .find_map(|prefix| raw.strip_prefix(prefix.as_str()))
        .unwrap_or(raw);
    let path = RepoPath::written(stripped).ok()?;
    if let Some(dir) = slot_dir
        && !Disk::is_file(&dir.join(path.as_str()))
    {
        for base in bases {
            let candidate = format!("{base}/{}", path.as_str());
            if Disk::is_file(&dir.join(&candidate))
                && let Ok(resolved) = RepoPath::written(&candidate)
            {
                return Some(resolved);
            }
        }
    }
    Some(path)
}

/// Strips ANSI CSI escape sequences (such as `\x1b[1m`, `\x1b[94m`, `\x1b[0m`) from `text` so
/// `CARGO_TERM_COLOR=always` output parses identically to plain compiler diagnostics.
fn strip_ansi(text: &str) -> std::borrow::Cow<'_, str> {
    if !text.contains('\x1b') {
        return std::borrow::Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' && chars.peek() == Some(&'[') {
            chars.next();
            for c in chars.by_ref() {
                if ('@'..='~').contains(&c) {
                    break;
                }
            }
        } else {
            out.push(ch);
        }
    }
    std::borrow::Cow::Owned(out)
}

/// The paths a failed check's output points at: those a compiler's arrow or a panic names, or else every `path:line` word, each with the blocks of output that name it; and for each, the other files that declare the private items its error blocks read.
fn of_output(
    output: &str,
    slot_dir: Option<&Path>,
    check_args: &[String],
) -> (
    BTreeMap<RepoPath, Vec<String>>,
    BTreeMap<RepoPath, BTreeSet<RepoPath>>,
) {
    let cleaned = strip_ansi(output);
    let output = cleaned.as_ref();
    let mut prefixes = Vec::new();
    if let Some(dir) = slot_dir {
        let mut raw = dir.display().to_string();
        if !raw.ends_with('/') {
            raw.push('/');
        }
        prefixes.push(raw);
        let real_path = Disk::real(dir);
        let mut real = real_path.display().to_string();
        if !real.ends_with('/') {
            real.push('/');
        }
        if !prefixes.contains(&real) {
            prefixes.push(real);
        }
    }
    let bases = manifest_dirs(check_args);
    let blocks = || {
        (output.split("\n\n"))
            .map(str::trim)
            .filter(|b| !b.is_empty())
    };
    let pointed = blocks().any(|b| pointer(b).is_some());
    let has_non_warning = pointed && blocks().any(|b| pointer(b).is_some() && !is_warning_block(b));
    let path_of = |word: &str| {
        let (raw_path, line) = word.split_once(':')?;
        if !line.starts_with(|c: char| c.is_ascii_digit()) {
            return None;
        }
        normalize_path(raw_path, &prefixes, slot_dir, &bases)
    };
    let mut named: BTreeMap<RepoPath, Vec<String>> = BTreeMap::new();
    let mut declared: BTreeMap<RepoPath, BTreeSet<RepoPath>> = BTreeMap::new();
    for block in blocks() {
        if has_non_warning && is_warning_block(block) {
            continue;
        }
        let words: Vec<&str> = if pointed {
            pointer(block).into_iter().collect()
        } else {
            block.split_whitespace().collect()
        };
        for path in words.into_iter().filter_map(path_of) {
            if pointed && reads_private(block) {
                let elsewhere: BTreeSet<RepoPath> = (spans(block).into_iter())
                    .filter_map(path_of)
                    .filter(|other| *other != path)
                    .collect();
                if !elsewhere.is_empty() {
                    declared.entry(path.clone()).or_default().extend(elsewhere);
                }
            }
            let held = named.entry(path).or_default();
            if !held.iter().any(|b| b == block) {
                held.push(block.to_owned());
            }
        }
    }
    (named, declared)
}

/// Whether a compiler's block is an error that its code reads an item another module keeps private, as `E0603`, `E0616`, `E0624`, and `E0423` or `E0532` on private fields say: the cause is the item's visibility where it is declared.
fn reads_private(block: &str) -> bool {
    (block.lines())
        .map(str::trim_start)
        .find(|line| line.starts_with("error[") || line.starts_with("error:"))
        .is_some_and(|line| line.contains("private"))
}

/// The words each span of a compiler's block points at, in order: its own arrow's, each note's or help's arrow, and each span in another file.
fn spans(block: &str) -> Vec<&str> {
    let words: Vec<&str> = block.split_whitespace().collect();
    (words.windows(2))
        .filter(|pair| pair[0] == "-->" || pair[0] == ":::")
        .map(|pair| pair[1])
        .collect()
}

/// Whether a pointed diagnostic block is purely a compiler warning (not an error or test failure).
fn is_warning_block(block: &str) -> bool {
    let first = block.lines().next().unwrap_or("").trim_start();
    first.starts_with("warning:") || first.starts_with("warning[")
}

/// The word a block's arrow or panic points at, as `src/lib.rs:3:5`.
fn pointer(block: &str) -> Option<&str> {
    let words: Vec<&str> = block.split_whitespace().collect();
    let arrow = words.iter().position(|w| *w == "-->");
    let panic = words.windows(2).position(|w| w == ["panicked", "at"]);
    let after = match (arrow, panic) {
        (Some(a), Some(p)) if p + 1 < a => p + 2,
        (Some(a), _) => a + 1,
        (None, Some(p)) => p + 2,
        (None, None) => return None,
    };
    words.get(after).copied()
}

fn error_category_bucket(line: &str) -> u8 {
    if line.contains("vector `") || line.contains("vector_mismatch") {
        0
    } else if line.contains("obligation `") || line.contains("obligation_failed") {
        1
    } else if line.contains("negative case `") || line.contains("negative_accepted") {
        2
    } else if line.contains("boundary ")
        || line.contains("boundary_violation")
        || line.contains("boundary_violated")
    {
        3
    } else if line.contains("trace") || line.contains("VIOLATION ") || line.contains("DEADLOCK ") {
        4
    } else {
        5
    }
}

const SUMMARY_MAX_LINES: usize = 12;
const SUMMARY_MAX_BLOCKS: usize = 8;
const SUMMARY_BLOCK_MAX_LINES: usize = 8;
const SUMMARY_BLOCK_MAX_CHARS: usize = 600;
const SUMMARY_MAX_CHARS: usize = 2200;
const SUMMARY_PASS_MAX_LINES: usize = 6;
const SUMMARY_PASS_MAX_BYTES: usize = 400;
const SUMMARY_RAW_MAX_LINES: usize = 16;
const SUMMARY_RAW_MAX_BYTES: usize = 2200;

/// Whether `text` contains a standalone `[<digits> bytes left out]` cut marker line.
fn has_excerpt_cut_marker(text: &str) -> bool {
    text.lines().any(|line| {
        line.trim()
            .strip_prefix('[')
            .and_then(|s| s.strip_suffix(" bytes left out]"))
            .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
    })
}

/// Whether `block` is a non-failing design gap (`gap[...]`).
fn is_gap_block(block: &str) -> bool {
    let first = block.lines().next().unwrap_or("").trim_start();
    first.starts_with("gap[") || first.starts_with("gap:")
}

/// Priority bucket for ranking named diagnostic blocks so errors always precede warnings and gaps.
fn named_block_priority(block: &str) -> u8 {
    let first = block.lines().next().unwrap_or("").trim_start();
    if first.starts_with("error[") || first.starts_with("error:") {
        0
    } else if !is_warning_block(block) && !is_gap_block(block) {
        1
    } else if is_warning_block(block) {
        2
    } else {
        3
    }
}

/// Whether `named` contains at least one non-warning, non-gap block (so warning-only `named`
/// captures do not mask an unpointed linker/crash error on a failing check).
fn has_actionable_named_blocks(named: &BTreeMap<RepoPath, Vec<String>>) -> bool {
    named.values().flatten().any(|block| {
        let cleaned = strip_ansi(block);
        let b = cleaned.as_ref();
        !is_warning_block(b) && !is_gap_block(b)
    })
}

/// Keeps short passing output verbatim, and condenses noisy passing output to summary lines.
fn summarize_passing(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.lines().count() <= SUMMARY_PASS_MAX_LINES && trimmed.len() <= SUMMARY_PASS_MAX_BYTES
    {
        return trimmed.to_owned();
    }
    let notable: Vec<&str> = trimmed
        .lines()
        .map(str::trim)
        .filter(|line| {
            !is_gap_block(line)
                && (line.starts_with("test result:")
                    || line.starts_with("Finished ")
                    || line.starts_with("passed (")
                    || line.starts_with("Doc-tests ")
                    || line.contains("tests run:")
                    || (line.contains("errors,") && line.contains("warnings")))
        })
        .collect();
    if !notable.is_empty() {
        let mut kept: Vec<String> = Vec::new();
        let mut chars = 0;
        for line in notable.into_iter().rev() {
            if kept.is_empty() {
                let first = condense_failure_line(line, SUMMARY_MAX_CHARS);
                chars = first.chars().count();
                kept.push(first);
                continue;
            }
            let added = line.chars().count() + 1;
            if chars + added > SUMMARY_MAX_CHARS {
                break;
            }
            chars += added;
            kept.push(line.to_owned());
        }
        kept.reverse();
        return kept.join("\n");
    }
    let mut tail: Vec<String> = Vec::new();
    let mut chars = 0;
    for line in trimmed
        .lines()
        .rev()
        .filter(|l| !l.trim().is_empty())
        .take(3)
    {
        if tail.is_empty() {
            let first = condense_failure_line(line, SUMMARY_MAX_CHARS);
            chars = first.chars().count();
            tail.push(first);
            continue;
        }
        let added = line.chars().count() + 1;
        if chars + added > SUMMARY_MAX_CHARS {
            break;
        }
        chars += added;
        tail.push(line.to_owned());
    }
    tail.reverse();
    tail.join("\n")
}

/// Takes a prefix of `text` of at most `max_chars` Unicode scalar values, preferring a whitespace boundary.
fn prefix_chars(text: &str, max_chars: usize) -> &str {
    if text.chars().count() <= max_chars {
        return text;
    }
    let cut = text
        .char_indices()
        .nth(max_chars)
        .map_or(text.len(), |(idx, _)| idx);
    let slice = &text[..cut];
    match slice.rfind(char::is_whitespace) {
        Some(ws) if ws > slice.len() / 2 => slice[..ws].trim_end(),
        _ => slice.trim_end(),
    }
}

/// Takes a suffix of `text` of at most `max_chars` Unicode scalar values, preferring a whitespace boundary.
fn suffix_chars(text: &str, max_chars: usize) -> &str {
    let total = text.chars().count();
    if total <= max_chars {
        return text;
    }
    let start = text
        .char_indices()
        .nth(total - max_chars)
        .map_or(text.len(), |(idx, _)| idx);
    let slice = &text[start..];
    match slice.find(char::is_whitespace) {
        Some(ws) if ws < slice.len() / 2 => slice[ws..].trim_start(),
        _ => slice.trim_start(),
    }
}

/// Condenses a single oversized failure line to at most `max_chars` Unicode scalar values while
/// preserving verification guidance sentences and summarizing long statement or cause lists cleanly.
fn condense_failure_line(text: &str, max_chars: usize) -> String {
    const BROKE_MARKER: &str = "The comparisons that broke name ";
    const GUIDANCE_MARKER: &str = ". The design decides ";
    const MIN_HEAD: usize = 120;
    const MIN_IDS: usize = 80;
    if text.chars().count() <= max_chars {
        return text.to_owned();
    }
    if max_chars <= 3 {
        return text.chars().take(max_chars).collect();
    }
    if let Some(broke_pos) = text.find(BROKE_MARKER) {
        let head = &text[..broke_pos];
        let after_broke = &text[broke_pos + BROKE_MARKER.len()..];
        let (ids_text, guidance) = match after_broke.find(GUIDANCE_MARKER) {
            Some(pos) => (&after_broke[..pos], &after_broke[pos..]),
            None => (after_broke, ""),
        };
        let guidance_chars = guidance.chars().count();
        let overhead = BROKE_MARKER.chars().count() + guidance_chars + 1;
        if max_chars >= overhead + MIN_HEAD + MIN_IDS {
            let remaining = max_chars - overhead;
            let max_ids = 420.min(remaining - MIN_HEAD);
            let ids_budget = (remaining / 3).clamp(MIN_IDS, max_ids);
            let head_budget = remaining - ids_budget;
            let condensed_head = condense_cause_head(head.trim_end(), head_budget);
            let condensed_ids = condense_comma_list(ids_text.trim(), ids_budget);
            let combined = format!("{condensed_head} {BROKE_MARKER}{condensed_ids}{guidance}");
            if combined.chars().count() <= max_chars {
                return combined;
            }
        }
    }
    if max_chars < 80 {
        return format!("{}...", prefix_chars(text, max_chars - 3));
    }
    let sep = " ... ";
    let body = max_chars - sep.chars().count();
    let tail_budget = (body / 3).min(420);
    let head_budget = body - tail_budget;
    format!(
        "{}{sep}{}",
        prefix_chars(text, head_budget),
        suffix_chars(text, tail_budget)
    )
}

/// Condenses the failure-cause head of a verification line at `; ` cause boundaries when possible.
fn condense_cause_head(head: &str, max_chars: usize) -> String {
    const MAX_SUFFIX: usize = 6;
    if head.chars().count() <= max_chars {
        return head.to_owned();
    }
    let budget = max_chars.saturating_sub(MAX_SUFFIX);
    let mut out = String::new();
    for (idx, part) in head.split(" ; ").enumerate() {
        let sep = if idx == 0 { "" } else { " ; " };
        let piece_len = sep.chars().count() + part.chars().count();
        if idx > 0 && out.chars().count() + piece_len > budget {
            break;
        }
        if idx == 0 && piece_len > budget {
            out.push_str(prefix_chars(part, budget));
            break;
        }
        out.push_str(sep);
        out.push_str(part);
    }
    let open_parens = out.chars().filter(|&c| c == '(').count();
    let close_parens = out.chars().filter(|&c| c == ')').count();
    let suffix = if open_parens > close_parens {
        " ...)."
    } else {
        " ..."
    };
    format!("{out}{suffix}")
}

/// Keeps leading comma-separated items within `max_chars` and appends `(+N more)` for omitted items.
fn condense_comma_list(list: &str, max_chars: usize) -> String {
    const RESERVE: usize = 18;
    if list.chars().count() <= max_chars {
        return list.to_owned();
    }
    let parts: Vec<&str> = list.split(", ").collect();
    let budget = max_chars.saturating_sub(RESERVE);
    let mut kept = Vec::new();
    let mut chars = 0;
    for part in &parts {
        let part_chars = part.chars().count();
        if kept.is_empty() && part_chars > budget {
            kept.push(prefix_chars(part, budget));
            break;
        }
        let added = if kept.is_empty() {
            part_chars
        } else {
            part_chars + 2
        };
        if !kept.is_empty() && chars + added > budget {
            break;
        }
        chars += added;
        kept.push(*part);
    }
    let omitted = parts.len().saturating_sub(kept.len());
    if omitted > 0 {
        format!("{}, (+{omitted} more)", kept.join(", "))
    } else {
        kept.join(", ")
    }
}

/// Deduplicates `items` preserving first-seen order, prefixes repeated items with `[Nx]`, and caps
/// both item count and total rendered characters so feed notifications never overflow.
fn summarize_dedup_lines(items: &[String], max_items: usize, noun: &str) -> String {
    summarize_dedup_lines_within(items, max_items, noun, SUMMARY_MAX_CHARS)
}

/// Deduplicates `items` within `max_chars` total Unicode scalar values.
fn summarize_dedup_lines_within(
    items: &[String],
    max_items: usize,
    noun: &str,
    max_chars: usize,
) -> String {
    let mut distinct: Vec<(&str, usize)> = Vec::new();
    let mut index: BTreeMap<&str, usize> = BTreeMap::new();
    for item in items {
        let key = item.trim();
        if key.is_empty() {
            continue;
        }
        if let Some(&slot) = index.get(key) {
            if let Some(entry) = distinct.get_mut(slot) {
                entry.1 += 1;
            }
        } else {
            let slot = distinct.len();
            index.insert(key, slot);
            distinct.push((key, 1));
        }
    }
    let total_distinct = distinct.len();
    let footer_reserve = 56;
    let body_budget = max_chars.saturating_sub(footer_reserve);
    let mut lines: Vec<String> = Vec::new();
    let mut used_chars = 0;
    for (text, count) in distinct.into_iter().take(max_items) {
        let raw_line = if count > 1 {
            format!("[{count}x] {text}")
        } else {
            text.to_owned()
        };
        if lines.is_empty() {
            let line = condense_failure_line(&raw_line, body_budget);
            used_chars = line.chars().count();
            lines.push(line);
            continue;
        }
        let needed = 1 + raw_line.chars().count();
        if used_chars + needed > body_budget {
            let remaining = body_budget.saturating_sub(used_chars + 1);
            if remaining >= 240 && raw_line.chars().count() > remaining {
                let condensed = condense_failure_line(&raw_line, remaining);
                lines.push(condensed);
            }
            break;
        }
        used_chars += needed;
        lines.push(raw_line);
    }
    let omitted = total_distinct.saturating_sub(lines.len());
    if omitted > 0 {
        lines.push(format!("(+{omitted} more distinct {noun}(s))"));
    }
    lines.join("\n")
}

/// Trims a single diagnostic block to at most [`SUMMARY_BLOCK_MAX_LINES`] lines and [`SUMMARY_BLOCK_MAX_CHARS`] chars.
fn trim_summary_block(block: &str) -> String {
    const FOOTER_RESERVE: usize = 24;
    let body_budget = SUMMARY_BLOCK_MAX_CHARS.saturating_sub(FOOTER_RESERVE);
    let mut out: Vec<String> = Vec::new();
    let mut chars = 0;
    let total_lines = block.lines().count();
    for line in block.lines().take(SUMMARY_BLOCK_MAX_LINES) {
        if out.is_empty() {
            let first = condense_failure_line(line, body_budget);
            chars = first.chars().count();
            out.push(first);
            continue;
        }
        let added = line.chars().count() + 1;
        if chars + added > body_budget {
            break;
        }
        chars += added;
        out.push(line.to_owned());
    }
    let clipped = total_lines.saturating_sub(out.len());
    let mut joined = out.join("\n");
    if clipped > 0 {
        let _ = write!(joined, "\n  [+{clipped} more lines]");
    }
    joined
}

/// Picks the most informative trailing summary line from `raw` (preferring failure summaries over passing sub-suites).
fn trailing_failure_summary_line(raw: &str, no_verdict: bool) -> Option<&str> {
    let failing_test = raw
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| line.starts_with("test result: FAILED"));
    if failing_test.is_some() {
        return failing_test;
    }
    let matched = raw.lines().rev().map(str::trim).find(|line| {
        line.starts_with("error: could not compile")
            || line.starts_with("error: aborting due to")
            || line.starts_with("error: linking with")
            || line.starts_with("error: process didn't exit successfully")
            || (line.contains("error") && line.contains("warning") && line.contains("gap"))
    });
    if matched.is_some() {
        return matched;
    }
    if no_verdict {
        return raw.lines().rev().map(str::trim).find(|l| !l.is_empty());
    }
    None
}

/// Summarizes parsed per-file failure blocks, ranking errors before warnings and gaps, deduplicating
/// repeats, and preserving trailing failure summary lines.
fn summarize_named_blocks(
    named: &BTreeMap<RepoPath, Vec<String>>,
    extra_omitted: usize,
    raw: &str,
    no_verdict: bool,
) -> String {
    let mut distinct: Vec<(u8, &str, usize)> = Vec::new();
    let mut index: BTreeMap<&str, usize> = BTreeMap::new();
    for blocks in named.values() {
        for block in blocks {
            let key = block.trim();
            if key.is_empty() {
                continue;
            }
            if let Some(&slot) = index.get(key) {
                if let Some(entry) = distinct.get_mut(slot) {
                    entry.2 += 1;
                }
            } else {
                let slot = distinct.len();
                index.insert(key, slot);
                distinct.push((named_block_priority(key), key, 1));
            }
        }
    }
    // Stable sort keeps first-seen order within each severity tier while putting errors ahead of warnings/gaps.
    distinct.sort_by_key(|(priority, _, _)| *priority);
    let total_distinct = distinct.len();
    let tail =
        trailing_failure_summary_line(raw, no_verdict).map(|t| condense_failure_line(t, 240));
    let tail_reserve = tail.as_deref().map_or(0, |t| t.chars().count() + 2);
    let footer_reserve = 48 + tail_reserve;
    let body_budget = SUMMARY_MAX_CHARS.saturating_sub(footer_reserve);
    let mut out: Vec<String> = Vec::new();
    let mut used_chars = 0;
    for (_, block, count) in distinct.into_iter().take(SUMMARY_MAX_BLOCKS) {
        let trimmed = trim_summary_block(block);
        let rendered = if count > 1 {
            format!("[{count}x] {trimmed}")
        } else {
            trimmed
        };
        if out.is_empty() {
            let first = condense_failure_line(&rendered, body_budget);
            used_chars = first.chars().count();
            out.push(first);
            continue;
        }
        let added = rendered.chars().count() + 2;
        if used_chars + added > body_budget {
            break;
        }
        used_chars += added;
        out.push(rendered);
    }
    let omitted = total_distinct.saturating_sub(out.len()) + extra_omitted;
    if let Some(tail) = tail
        && !out.iter().any(|b| b.contains(&tail))
    {
        out.push(tail);
    }
    if omitted > 0 {
        out.push(format!("(+{omitted} more failure block(s))"));
    }
    out.join("\n\n")
}

/// Whether a line starts an unstructured failure/panic block whose following context lines should stay attached.
fn is_unstructured_failure_start(trimmed: &str) -> bool {
    if trimmed.starts_with("test ") && trimmed.ends_with(" ... ok") {
        return false;
    }
    trimmed.starts_with("error[")
        || trimmed.starts_with("error:")
        || trimmed.starts_with("thread '") && trimmed.contains("panicked at")
        || trimmed.starts_with("---- ") && trimmed.ends_with(" stdout ----")
        || trimmed.starts_with("test result: FAILED")
        || trimmed.contains(" ... FAILED")
        || trimmed.contains("VIOLATION ")
        || trimmed.contains("DEADLOCK ")
}

/// Summarizes failing output with no actionable `departing` or `named` blocks, keeping short context
/// lines after panic/error headers and preserving `NoVerdict` termination reasons.
fn summarize_unstructured_failure(raw: &str, no_verdict: bool) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.lines().count() <= SUMMARY_RAW_MAX_LINES
        && trimmed.len() <= SUMMARY_RAW_MAX_BYTES
        && !has_excerpt_cut_marker(trimmed)
    {
        return trimmed.to_owned();
    }
    let lines: Vec<&str> = trimmed.lines().collect();
    let mut blocks: Vec<String> = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let cur = lines[i].trim();
        if !is_unstructured_failure_start(cur) {
            i += 1;
            continue;
        }
        let mut group = vec![cur];
        let mut j = i + 1;
        while j < lines.len() && group.len() < 5 {
            let next = lines[j].trim();
            if next.is_empty()
                || is_unstructured_failure_start(next)
                || next.starts_with("note: run with ")
                || next.starts_with("stack backtrace:")
                || (next.starts_with("test ") && next.ends_with(" ... ok"))
            {
                break;
            }
            group.push(next);
            j += 1;
        }
        blocks.push(trim_summary_block(&group.join("\n")));
        i = j;
    }
    if !blocks.is_empty() {
        let last = if no_verdict {
            lines
                .iter()
                .rev()
                .map(|l| l.trim())
                .find(|l| !l.is_empty())
                .map(|l| condense_failure_line(l, 240))
        } else {
            None
        };
        let last_reserve = last.as_deref().map_or(0, |l| l.chars().count() + 1);
        let mut out = summarize_dedup_lines_within(
            &blocks,
            SUMMARY_MAX_BLOCKS,
            "failure",
            SUMMARY_MAX_CHARS.saturating_sub(last_reserve),
        );
        if let Some(last) = last
            && !out.contains(&last)
        {
            let _ = write!(out, "\n{last}");
        }
        return out;
    }
    summarize_unstructured_head_tail(&lines)
}

/// Keeps leading and trailing non-empty lines of unstructured failing output within [`SUMMARY_MAX_CHARS`].
fn summarize_unstructured_head_tail(lines: &[&str]) -> String {
    let non_empty: Vec<&str> = lines
        .iter()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect();
    let cap_line = |l: &str| {
        if l.chars().count() <= 240 {
            l.to_owned()
        } else {
            format!("{}...", prefix_chars(l, 237))
        }
    };
    let capped: Vec<String> = non_empty.iter().map(|l| cap_line(l)).collect();
    let total_chars: usize = capped.iter().map(|l| l.chars().count() + 1).sum();
    if capped.len() <= SUMMARY_RAW_MAX_LINES && total_chars <= SUMMARY_MAX_CHARS {
        return capped.join("\n");
    }
    let half_budget = SUMMARY_MAX_CHARS.saturating_sub(48) / 2;
    let mut head_lines: Vec<String> = Vec::new();
    let mut head_chars = 0;
    for line in capped.iter().take(SUMMARY_RAW_MAX_LINES / 2) {
        let added = line.chars().count() + 1;
        if !head_lines.is_empty() && head_chars + added > half_budget {
            break;
        }
        head_chars += added;
        head_lines.push(line.clone());
    }
    let mut tail_lines: Vec<String> = Vec::new();
    let mut tail_chars = 0;
    for line in capped
        .iter()
        .skip(head_lines.len())
        .rev()
        .take(SUMMARY_RAW_MAX_LINES / 2)
    {
        let added = line.chars().count() + 1;
        if !tail_lines.is_empty() && tail_chars + added > half_budget {
            break;
        }
        tail_chars += added;
        tail_lines.push(line.clone());
    }
    tail_lines.reverse();
    let skipped = capped
        .len()
        .saturating_sub(head_lines.len() + tail_lines.len());
    if skipped > 0 {
        head_lines.push(format!("[{skipped} lines omitted]"));
    }
    head_lines.extend(tail_lines);
    head_lines.join("\n")
}

fn interleave_error_categories(errors: &[String], missing: &[String]) -> Vec<String> {
    let mut buckets: [std::collections::VecDeque<String>; 7] = Default::default();
    for line in errors {
        buckets[usize::from(error_category_bucket(line))].push_back(line.clone());
    }
    for line in missing {
        buckets[6].push_back(line.clone());
    }
    let mut out = Vec::with_capacity(errors.len() + missing.len());
    loop {
        let mut progressed = false;
        for bucket in &mut buckets {
            if let Some(line) = bucket.pop_front() {
                out.push(line);
                progressed = true;
            }
        }
        if !progressed {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU64;

    use super::*;
    use crate::CheckCall;
    use fair_form::{Format as _, Json, Whole};
    use fair_os::{Emitted, Printed};

    /// A run that exited with `code`, its stdout cut by `fair-os` with `left_out` bytes left out between `head` and `tail`.
    fn cut(code: i32, head: &str, left_out: NonZeroU64, tail: &str) -> End {
        End::fake(
            fair_os::By::Exit(fair_os::Exit::Code(code)),
            Printed::fake(
                Emitted::cut(&Whole(head.to_owned()), left_out, &Whole(tail.to_owned())),
                Emitted::empty(),
            ),
        )
    }

    /// A run that exited with `code` and printed `out` whole on stdout.
    fn whole(code: i32, out: &str) -> End {
        End::fake(
            fair_os::By::Exit(fair_os::Exit::Code(code)),
            Printed::fake(Emitted::whole(&Whole(out.to_owned())), Emitted::empty()),
        )
    }

    #[test]
    fn ansi_colored_rustc_output_parses_paths_and_ignores_warnings() {
        let colored = "\x1b[1m\x1b[33mwarning\x1b[0m: unused variable\n \x1b[1m\x1b[94m--> \x1b[0msrc/warn.rs:1:5\n\n\
                       \x1b[1m\x1b[91merror[E0061]\x1b[0m\x1b[1m: missing argument\x1b[0m\n \x1b[1m\x1b[94m--> \x1b[0msrc/z.rs:2:5\n\
                       \x1b[1m\x1b[92mnote\x1b[0m: defined here\n \x1b[1m\x1b[94m--> \x1b[0msrc/a.rs:1:8\n";
        let (named, _) = of_output(colored, None, &[]);
        let keys: Vec<&str> = named.keys().map(RepoPath::as_str).collect();
        assert_eq!(keys, vec!["src/z.rs"]);
    }

    /// Two of the blocks a crate's `cargo check` printed when its task's files read a private enum and field that another file declares, and a call of the task's own with a missing argument, whose note points at the function in another file.
    const PRIVATE_ELSEWHERE: &str = "    Checking fair-ties v0.1.0 (/pool/0/crates/code/fair-ties)
error[E0061]: this function takes 1 argument but 0 arguments were supplied
   --> fair-ties/src/ties/table.rs:400:9
    |
400 |         stamp_of()
    |         ^^^^^^^^-- argument #1 is missing
    |
note: function defined here
   --> fair-ties/src/at.rs:10:8
    |
10  | pub fn stamp_of(at: &At) -> Stamp {
    |        ^^^^^^^^


error[E0603]: enum `LinkShape` is private
  --> fair-ties/src/ties.rs:21:11
   |
21 | use code::LinkShape;
   |           ^^^^^^^^^ private enum
   |
note: the enum `LinkShape` is defined here
  --> fair-ties/src/ties/code.rs:43:1
   |
43 | enum LinkShape {
   | ^^^^^^^^^^^^^^

error[E0616]: field `0` of struct `Link` is private
   --> fair-ties/src/ties/table.rs:315:50
    |
315 |         Holder::Node { link, .. } => match &link.0 {
    |                                                  ^ private field

error: could not compile `fair-ties` (lib) due to 2 previous errors
";

    #[test]
    fn a_refusal_names_the_file_outside_the_task_that_declares_the_items_its_errors_name() {
        use fair_os::{Scratch, WholeFile as _};

        let slot = Scratch::new().unwrap();
        for path in [
            "src/at.rs",
            "src/ties.rs",
            "src/ties/code.rs",
            "src/ties/table.rs",
        ] {
            let at = slot.path().join("crates/code/fair-ties").join(path);
            Disk::make_dir(at.parent().unwrap()).unwrap();
            at.write_whole(&Whole(String::new())).unwrap();
        }
        let args = [
            "--manifest-path".to_owned(),
            "crates/code/fair-ties/Cargo.toml".to_owned(),
        ];
        let result = CheckResult::ran(
            CheckCall::read("cargo_check", Vec::new()).unwrap().into(),
            Digest::of(b"tree"),
            &whole(101, PRIVATE_ELSEWHERE),
            Some(slot.path()),
            &args,
        );
        let writes = |path: &RepoPath| {
            [
                "crates/code/fair-ties/src/ties.rs",
                "crates/code/fair-ties/src/ties/table.rs",
            ]
            .contains(&path.as_str())
        };
        let refusals: Vec<String> = (CheckResult::failing(&[result], writes, |_| false).refusals())
            .iter()
            .map(|words| fair_base::Plainly(words).to_string())
            .collect();
        assert_eq!(refusals.len(), 1, "{refusals:?}");
        assert!(
            refusals[0].contains("fails in files you write, reading items declared private in `crates/code/fair-ties/src/ties/code.rs`, which you do not write"),
            "{}",
            refusals[0]
        );
        assert!(
            refusals[0].contains("`crates/code/fair-ties/src/ties.rs`:\n"),
            "{}",
            refusals[0]
        );
        assert!(
            refusals[0].contains("`crates/code/fair-ties/src/ties/table.rs`:\n"),
            "{}",
            refusals[0]
        );
        for code in ["error[E0603]", "error[E0616]", "error[E0061]"] {
            assert!(refusals[0].contains(code), "{code}: {}", refusals[0]);
        }
    }

    #[test]
    fn a_declared_check_over_eight_kib_is_cut_once_with_the_full_count() {
        use std::process::Command;
        use std::time::Duration;

        use fair_os::{Processes, Run, Runner as _};

        let total = 12 * 1024;
        let mut command = Command::new("sh");
        command.args(["-c", &format!("head -c {total} /dev/zero | tr '\\0' a")]);
        let end = Processes
            .wait(Run::new(command, Duration::from_secs(5)))
            .unwrap();
        let call = CheckCall::read("gate", Vec::new()).unwrap().into();
        let result = CheckResult::ran(call, Digest::of(b"tree"), &end, None, &[]);
        let text = result.excerpt().to_string();
        assert_eq!(text.matches("bytes left out").count(), 1, "{text}");
        let expected_left = total - 2 * EXCERPT_END;
        assert!(
            text.contains(&format!("[{expected_left} bytes left out]")),
            "{text}"
        );
        // Cutting or saving a declared check's result leaves its one cut unchanged.
        assert_eq!(result.clone().cut(), result);
        let saved = serde_json::to_string(&result).unwrap();
        let read = Json::<CheckResult>::read_bytes(saved.as_bytes()).unwrap().0;
        assert_eq!(read, result);
    }

    #[test]
    fn a_result_is_kilobytes_and_counts_every_byte_left_out_however_it_was_made() {
        let head = format!("src/a.rs:1: wrong\n{}", "h".repeat(EXCERPT_END));
        let tail = "t".repeat(EXCERPT_END);
        let call: Called = CheckCall::read("gate", Vec::new()).unwrap().into();
        let on = Digest::of(b"tree");
        let result = CheckResult::ran(
            call.clone(),
            on,
            &cut(1, &head, NonZeroU64::new(1 << 20).unwrap(), &tail),
            None,
            &[],
        );
        assert!(result.outcome().failed());
        assert!(result.excerpt().to_string().len() <= EXCERPT_WHOLE);
        let between = head.len() - EXCERPT_END;
        assert!(
            result
                .excerpt()
                .to_string()
                .contains(&format!("[{} bytes left out]", (1 << 20) + between))
        );
        assert_eq!(result.call(), &call);
        let saved = serde_json::to_string(&result).unwrap();
        let read = Json::<CheckResult>::read_bytes(saved.as_bytes()).unwrap().0;
        assert_eq!(read, result);
    }

    #[test]
    fn a_result_shows_every_finding_and_its_cut_is_kilobytes() {
        let findings: Vec<String> = (1..=400)
            .map(|n| {
                format!("error[ties.gone] meta/ties.tsv:{n}: `k:src/a.rs` has no item `item_{n}`")
            })
            .collect();
        let shown = findings.join("\n");
        assert!(shown.len() > 2 * EXCERPT_WHOLE);
        let call = CheckCall::read("design", Vec::new()).unwrap().into();
        let on = (call, Some(Digest::of(b"tree")));
        let result = CheckResult::of(on, CheckEnd::Failed, Shown::Printed(shown), BTreeMap::new());
        // A person reads every finding, as the result crosses a process's edge.
        let sent = serde_json::to_string(&result).unwrap();
        let read = Json::<CheckResult>::read_bytes(sent.as_bytes()).unwrap().0;
        for each in [&result, &read] {
            let text = each.excerpt().to_string();
            assert!(findings.iter().all(|line| text.contains(line.as_str())));
            assert!(!text.contains("bytes left out"));
        }
        // An agent's context and the saved state keep kilobytes.
        let cut = result.cut().excerpt().to_string();
        assert!(cut.len() <= EXCERPT_WHOLE && cut.contains("bytes left out"));
    }

    #[test]
    fn diagnostic_references_require_the_same_whole_strict_failure() {
        let run = |tree: &[u8], target, code| {
            let call = CheckCall::read("gate", target).unwrap().into();
            CheckResult::ran(
                call,
                Digest::of(tree),
                &whole(code, "src/a.rs:1: wrong"),
                None,
                &[],
            )
        };
        let failed = run(b"first", Vec::new(), 1).with_definition(b"gate A");
        assert_ne!(
            failed.evidence_key(),
            failed.clone().with_definition(b"gate B").evidence_key()
        );
        let (id, file) = failed.diagnostics().next().unwrap();
        assert_eq!(file.as_str(), "src/a.rs");
        assert_eq!(failed.diagnostics().next().unwrap().0, id);
        assert_ne!(
            run(b"second", Vec::new(), 1)
                .with_definition(b"gate A")
                .diagnostics()
                .next()
                .unwrap()
                .0,
            id
        );
        assert!(
            run(b"first", Vec::new(), 0)
                .with_definition(b"gate A")
                .diagnostics()
                .next()
                .is_none()
        );
        assert!(
            run(b"first", vec!["--lib".to_owned()], 1)
                .with_definition(b"gate A")
                .diagnostics()
                .next()
                .is_none()
        );
        assert!(failed.with_relaxed(true).diagnostics().next().is_none());
    }

    #[test]
    fn the_failing_part_of_a_brief_names_owned_paths_under_its_own_budget() {
        let block = |n: usize| format!("src/a.rs:{n}: wrong\n{}", "x".repeat(NAMED_BLOCK));
        let output: Vec<String> = (1..=40).map(block).collect();
        let end = whole(1, &output.join("\n\n"));
        let failed: Vec<CheckResult> = (0..4)
            .map(|_| {
                let call = CheckCall::read("gate", Vec::new()).unwrap().into();
                CheckResult::ran(call, Digest::of(b"tree"), &end, None, &[])
            })
            .collect();
        let failing = CheckResult::failing(&failed, |path| path.as_str() == "src/a.rs", |_| false);
        assert_eq!(failing.paths(), [fair_base::fixed!(RepoPath, "src/a.rs")]);
        let text = failing.to_string();
        assert!(text.len() <= FAILING_ALL + 256);
        assert!(text.contains("more blocks left out"));
        assert_eq!(
            CheckResult::failing(&failed, |_| false, |_| false).paths(),
            []
        );
    }

    #[test]
    fn each_failed_check_is_refused_however_long_or_often_said_its_errors_are() {
        let long: Vec<String> = (1..=200)
            .map(|n| format!("src/a.rs:{n}: wrong\n{}", "x".repeat(180)))
            .collect();
        let ran = |name: &str, out: &str| {
            let call = CheckCall::read(name, Vec::new()).unwrap().into();
            CheckResult::ran(call, Digest::of(b"tree"), &whole(1, out), None, &[])
        };
        let failed = [
            ran("lint", &long.join("\n\n")),
            ran("test", "src/a.rs:900: another error"),
            ran("same", "src/a.rs:900: another error"),
        ];
        let failing = CheckResult::failing(&failed, |path| path.as_str() == "src/a.rs", |_| false);
        let refusals: Vec<String> = (failing.refusals().iter())
            .map(|words| fair_base::Plainly(words).to_string())
            .collect();
        assert_eq!(refusals.len(), 3, "{refusals:?}");
        for (refusal, name) in refusals.iter().zip(["`lint`", "`test`", "`same`"]) {
            assert!(refusal.contains(name), "{refusal}");
            assert!(refusal.contains("`src/a.rs`"), "{refusal}");
        }
        assert!(refusals[0].contains("src/a.rs:1: wrong"), "{}", refusals[0]);
        assert!(refusals[0].contains("more blocks left out"));
        assert!(failing.to_string().len() <= FAILING_ALL + 256);
    }

    #[test]
    fn rustfmt_absolute_slot_paths_and_manifest_relative_paths_normalize_to_repo_paths() {
        use fair_os::{Scratch, WholeFile as _};

        let slot = Scratch::new().unwrap();
        let part = slot.path().join("crates/fair-tiles/src/part.rs");
        let tile = slot.path().join("crates/fair-tiles/src/tile.rs");
        Disk::make_dir(part.parent().unwrap()).unwrap();
        part.write_whole(&Whole(String::new())).unwrap();
        tile.write_whole(&Whole(String::new())).unwrap();

        // 1. rustfmt prints absolute paths rooted at the check slot directory.
        let fmt_out = format!(
            "Diff in {}:{line}:\n-a\n+b\nDiff in {}:{line2}:\n-c\n+d\n",
            part.display(),
            tile.display(),
            line = 486,
            line2 = 36
        );
        let fmt_call = CheckCall::read("crate_fmt", Vec::new()).unwrap().into();
        let fmt_res = CheckResult::ran(
            fmt_call,
            Digest::of(b"tree"),
            &whole(1, &fmt_out),
            Some(slot.path()),
            &[],
        );
        let fmt_failing = CheckResult::failing(
            &[fmt_res],
            |p| p.as_str().starts_with("crates/fair-tiles/src/"),
            |_| false,
        );
        assert_eq!(
            fmt_failing.paths(),
            [
                fair_base::fixed!(RepoPath, "crates/fair-tiles/src/part.rs"),
                fair_base::fixed!(RepoPath, "crates/fair-tiles/src/tile.rs"),
            ]
        );
        assert_eq!(fmt_failing.refusals().len(), 1);

        // 2. rustc under `--manifest-path crates/fair-tiles/Cargo.toml` prints crate-relative `src/part.rs`.
        let rustc_out = "error[E0308]: mismatched types\n --> src/part.rs:10:5\n  |\n10 |     1\n";
        let test_call = CheckCall::read("crate_test", Vec::new()).unwrap().into();
        let args = vec![
            "test".to_owned(),
            "--manifest-path".to_owned(),
            "crates/fair-tiles/Cargo.toml".to_owned(),
        ];
        let test_res = CheckResult::ran(
            test_call,
            Digest::of(b"tree"),
            &whole(1, rustc_out),
            Some(slot.path()),
            &args,
        );
        let test_failing = CheckResult::failing(
            &[test_res],
            |p| p.as_str() == "crates/fair-tiles/src/part.rs",
            |_| false,
        );
        assert_eq!(
            test_failing.paths(),
            [fair_base::fixed!(RepoPath, "crates/fair-tiles/src/part.rs")]
        );
        assert_eq!(test_failing.refusals().len(), 1);

        // 3. rustc under `--manifest-path crates/fair-tiles/Cargo.toml` in a Cargo workspace prints workspace-relative `fair-tiles/src/part.rs`.
        let ws_out = "error[E0432]: unresolved import\n --> fair-tiles/src/part.rs:7:17\n  |\n7 | use foo;\n";
        let ws_call = CheckCall::read("crate_check", Vec::new()).unwrap().into();
        let ws_res = CheckResult::ran(
            ws_call,
            Digest::of(b"tree"),
            &whole(1, ws_out),
            Some(slot.path()),
            &args,
        );
        let ws_failing = CheckResult::failing(
            &[ws_res],
            |p| p.as_str() == "crates/fair-tiles/src/part.rs",
            |_| false,
        );
        assert_eq!(
            ws_failing.paths(),
            [fair_base::fixed!(RepoPath, "crates/fair-tiles/src/part.rs")]
        );
        assert_eq!(ws_failing.refusals().len(), 1);
    }

    #[test]
    fn warning_blocks_never_crowd_out_error_blocks() {
        let slot = fair_os::Scratch::new().unwrap();
        let part = slot.path().join("crates/fair-tiles/src/part.rs");
        let tile = slot.path().join("crates/fair-tiles/src/tile.rs");
        fair_os::Disk::make_dir(part.parent().unwrap()).unwrap();
        fair_os::WholeFile::write_whole(part.as_path(), &Whole("pub fn a() {}\n".to_owned()))
            .unwrap();
        fair_os::WholeFile::write_whole(tile.as_path(), &Whole("pub fn b() {}\n".to_owned()))
            .unwrap();
        let args = vec![
            "check".to_owned(),
            "--manifest-path".to_owned(),
            "crates/fair-tiles/Cargo.toml".to_owned(),
        ];
        let mut noisy = String::new();
        for i in 0..60 {
            use std::fmt::Write as _;
            let line = i + 1;
            let _ = writeln!(
                noisy,
                "warning: unused variable `x_{i}`\n --> fair-tiles/src/tile.rs:{line}:5\n  |\n{line} | let x_{i} = 1;\n"
            );
        }
        noisy.push_str(
            "error[E0365]: `TableFinding` is only public within the crate\n --> fair-tiles/src/part.rs:40:12\n  |\n40 | pub use TableFinding;\n",
        );
        let noisy_call = CheckCall::read("crate_check", Vec::new()).unwrap().into();
        let noisy_res = CheckResult::ran(
            noisy_call,
            Digest::of(b"tree"),
            &whole(1, &noisy),
            Some(slot.path()),
            &args,
        );
        let noisy_failing = CheckResult::failing(
            &[noisy_res],
            |p| p.as_str() == "crates/fair-tiles/src/part.rs",
            |_| false,
        );
        assert_eq!(
            noisy_failing.paths(),
            [fair_base::fixed!(RepoPath, "crates/fair-tiles/src/part.rs")]
        );
        assert!(
            noisy_failing.to_string().contains("E0365"),
            "expected error block E0365 to survive warning flood, got:\n{noisy_failing}"
        );
    }

    #[test]
    fn non_passing_checks_outside_grant_no_verdict_and_unran_runs_never_pass_silently() {
        // 1. Declared check failed in a file outside the task's grant.
        let out_of_grant_err = "error[E0599]: no method `ties_item`\n --> crates/repository/fair-lift/src/lifting.rs:461:5\n";
        let call = CheckCall::read("sessions_lint", Vec::new()).unwrap().into();
        let out_of_grant = CheckResult::ran(
            call,
            Digest::of(b"tree"),
            &whole(1, out_of_grant_err),
            None,
            &[],
        );
        let failing = CheckResult::failing(
            &[out_of_grant],
            |p| p.as_str().starts_with("crates/sessions/fair-mcp/"),
            |_| false,
        );
        assert_eq!(failing.refusals().len(), 0);
        assert_eq!(
            failing.other_paths(),
            [fair_base::fixed!(
                RepoPath,
                "crates/repository/fair-lift/src/lifting.rs"
            )]
        );
        assert_eq!(failing.unowned_refusals().len(), 1);

        // 2. Declared check gave no verdict (timeout).
        let call = CheckCall::read("sessions_test", Vec::new()).unwrap().into();
        let timed_out = CheckResult::none(
            call,
            Digest::of(b"tree"),
            NoVerdict::TimedOut,
            Some(fair_base::said!("still running at bound")),
        );
        let failing = CheckResult::failing(&[timed_out], |_| true, |_| false);
        assert_eq!(failing.refusals().len(), 0);
        assert_eq!(failing.other_paths(), []);
        let [refusal] = &failing.unowned_refusals()[..] else {
            panic!("one refusal");
        };
        assert_eq!(
            fair_base::Plainly(refusal).to_string(),
            "Check `sessions_test` ran out of time and was killed, so your code could not be verified:\nstill running at bound"
        );

        // 3. Verification run crashed or wrote nothing (`CheckResult::unran`).
        let stage = fair_layer::engine::StageKey {
            deliverable: "atra5gw9".parse().unwrap(),
            layer: "adapters".parse().unwrap(),
        };
        let unran = CheckResult::unran(
            Called::Run(stage.clone()),
            Digest::of(b"tree"),
            &whole(1, "adapter failed to compile"),
        );
        let strict = CheckResult::failing(std::slice::from_ref(&unran), |_| false, |_| false);
        assert_eq!(strict.refusals().len(), 1);
        assert_eq!(strict.unowned_refusals().len(), 0);
        let deferred = CheckResult::failing(&[unran], |_| false, |s| s == &stage);
        assert_eq!(deferred.refusals().len(), 0);
        assert_eq!(deferred.unowned_refusals().len(), 0);
    }

    #[test]
    fn pending_run_defers_missing_coverage_enforces_disagreements_and_refuses_large_runs_whole() {
        let stage = fair_layer::engine::StageKey {
            deliverable: "atra5gw9".parse().unwrap(),
            layer: "adapters".parse().unwrap(),
        };

        // 1. Pending run defers missing-coverage errors but still refuses behavioral disagreements.
        let missing_only = CheckResult::of(
            (Called::Run(stage.clone()), Some(Digest::of(b"tree"))),
            CheckEnd::Failed,
            Shown::Printed(String::new()),
            BTreeMap::new(),
        )
        .departing(
            "spec".parse().unwrap(),
            Departures {
                missing: vec!["missing observed result for vector `tied_roles#1`".to_owned()],
                ..Departures::default()
            },
            Vec::new(),
            false,
        );
        assert_eq!(
            CheckResult::failing(std::slice::from_ref(&missing_only), |_| false, |_| false)
                .refusals()
                .len(),
            1
        );
        assert_eq!(
            CheckResult::failing(&[missing_only], |_| false, |s| s == &stage)
                .refusals()
                .len(),
            0
        );

        let mismatch = CheckResult::of(
            (Called::Run(stage.clone()), Some(Digest::of(b"tree"))),
            CheckEnd::Failed,
            Shown::Printed(String::new()),
            BTreeMap::new(),
        )
        .departing(
            "spec".parse().unwrap(),
            Departures {
                errors: vec!["vector `alpha#1` expected `20`, got `15`".to_owned()],
                missing: vec!["missing observed result for vector `tied_roles#1`".to_owned()],
                ..Departures::default()
            },
            Vec::new(),
            false,
        );
        let deferred_mismatch = CheckResult::failing(&[mismatch], |_| false, |s| s == &stage);
        assert_eq!(deferred_mismatch.refusals().len(), 1);
        let text = fair_base::Plainly(&deferred_mismatch.refusals()[0]).to_string();
        assert!(text.contains("expected `20`, got `15`"), "{text}");
        assert!(!text.contains("tied_roles#1"), "{text}");

        // 5. Large (>16 KiB) run failures are refused whole, since no other text holds a line left out.
        let huge_missing: Vec<String> = (0..300)
            .map(|i| {
                format!(
                    "verify/adapters/fair_ties: missing observed result for vector `language.ties.fn_{i:03}#1` ({})",
                    "x".repeat(60)
                )
            })
            .collect();
        let huge = CheckResult::of(
            (Called::Run(stage.clone()), Some(Digest::of(b"tree"))),
            CheckEnd::Failed,
            Shown::Printed(String::new()),
            BTreeMap::new(),
        )
        .departing(
            "spec".parse().unwrap(),
            Departures {
                missing: huge_missing,
                ..Departures::default()
            },
            Vec::new(),
            false,
        );
        let strict_huge = CheckResult::failing(std::slice::from_ref(&huge), |_| false, |_| false);
        assert_eq!(strict_huge.refusals().len(), 1);
        let huge_text = fair_base::Plainly(&strict_huge.refusals()[0]).to_string();
        assert!(!huge_text.contains("left out"), "{huge_text}");
        assert!(huge_text.len() > FAILING_ALL, "{}", huge_text.len());
        for i in 0..300 {
            assert!(
                huge_text.contains(&format!("`language.ties.fn_{i:03}#1`")),
                "{i}: {huge_text}"
            );
        }
        assert_eq!(
            CheckResult::failing(&[huge], |_| false, |s| s == &stage)
                .refusals()
                .len(),
            0
        );
    }

    fn mismatch(key: &str, line: &str) -> Mismatch {
        Mismatch {
            key: key.to_owned(),
            line: format!("error[verify.trace_mismatch] trace line {line}"),
        }
    }

    /// A failed stage run that departs by `departures`.
    fn departed(departures: Departures, only_unsupported: bool) -> CheckResult {
        let stage: StageKey = "3k9m2x7q/adapters".parse().unwrap();
        CheckResult::of(
            (Called::Run(stage), Some(Digest::of(b"tree"))),
            CheckEnd::Failed,
            Shown::Printed(String::new()),
            BTreeMap::new(),
        )
        .departing(
            "spec".parse().unwrap(),
            departures,
            Vec::new(),
            only_unsupported,
        )
    }

    #[test]
    fn a_run_less_its_mismatches_fails_by_what_else_failed_it() {
        let run = |errors: &[&str], only_unsupported| {
            let departures = Departures {
                errors: errors.iter().map(|&error| error.to_owned()).collect(),
                mismatches: vec![mismatch("lock", "3")],
                missing: Vec::new(),
            };
            departed(departures, only_unsupported)
        };
        let left = run(&[], false).less_mismatches();
        assert_eq!(left.outcome(), CheckEnd::Passed);
        assert_eq!(left.mismatches().count(), 0);

        let unread = run(&["error[verify.trace_unread] line 4"], false).less_mismatches();
        assert_eq!(unread.outcome(), CheckEnd::Failed);
        assert!(!unread.only_unsupported());

        let partial = run(&["error[verify.partial_coverage] op"], true);
        assert!(!partial.only_unsupported());
        assert!(partial.less_mismatches().only_unsupported());
    }

    #[test]
    fn a_mismatch_that_only_moved_its_line_was_there_before() {
        let run = |mismatches: Vec<Mismatch>| {
            let departures = Departures {
                mismatches,
                ..Departures::default()
            };
            departed(departures, false)
        };
        let before = run(vec![mismatch("lock", "3")]);

        let (own, theirs) = run(vec![mismatch("lock", "7")]).less_inherited(&before);
        assert_eq!(own.outcome(), CheckEnd::Passed);
        assert!(theirs.unwrap().summary().contains("trace line 7"));

        let more = run(vec![mismatch("lock", "7"), mismatch("open", "3")]);
        let (own, theirs) = more.less_inherited(&before);
        assert_eq!(own.outcome(), CheckEnd::Failed);
        assert!(theirs.is_some());
        let refused = CheckResult::failing(&[own], |_| false, |_| false).refusals();
        let said = fair_base::Plainly(&refused[0]).to_string();
        assert!(
            said.contains("trace line 3") && !said.contains("trace line 7"),
            "{said}"
        );

        let other = run(vec![mismatch("open", "3")]);
        assert_eq!(other.less_inherited(&before), (other.clone(), None));
    }

    #[test]
    fn round_robin_error_categories_preserves_vector_and_obligation_failures() {
        let stage = fair_layer::engine::StageKey {
            deliverable: "atra5gw9".parse().unwrap(),
            layer: "adapters".parse().unwrap(),
        };
        let mut mixed_errors: Vec<String> = (0..180)
            .map(|i| {
                format!(
                    "verify/adapters/fair_ties:{i}: trace mismatch at step {i} ({})",
                    "t".repeat(90)
                )
            })
            .collect();
        mixed_errors.push(
            "verify/adapters/fair_ties: vector `language.ties.Tie.node#1` expected `\"aaaa\"`, got `none`"
                .to_owned(),
        );
        mixed_errors.push(
            "verify/adapters/fair_ties: obligation `rule:language.ties.r_restamp` failed"
                .to_owned(),
        );
        mixed_errors.push(
            "verify/adapters/fair_ties: negative case `opaque:language.ties.Tie` accepted"
                .to_owned(),
        );
        let mixed = CheckResult::of(
            (Called::Run(stage), Some(Digest::of(b"tree"))),
            CheckEnd::Failed,
            Shown::Printed(String::new()),
            BTreeMap::new(),
        )
        .departing(
            "spec".parse().unwrap(),
            Departures {
                errors: mixed_errors,
                ..Departures::default()
            },
            Vec::new(),
            false,
        );
        let mixed_failing = CheckResult::failing(&[mixed], |_| false, |_| false);
        let mixed_text = fair_base::Plainly(&mixed_failing.refusals()[0]).to_string();
        assert!(
            mixed_text.contains("vector `language.ties.Tie.node#1`"),
            "{mixed_text}"
        );
        assert!(
            mixed_text.contains("obligation `rule:language.ties.r_restamp`"),
            "{mixed_text}"
        );
        assert!(
            mixed_text.contains("negative case `opaque:language.ties.Tie`"),
            "{mixed_text}"
        );
        assert!(mixed_text.contains("trace mismatch"), "{mixed_text}");
    }

    #[test]
    fn failing_deduplicates_identical_owned_and_unowned_errors_across_checks() {
        let owned_path: RepoPath = "crates/code/fair-ties/src/lib.rs".parse().unwrap();
        let unowned_path: RepoPath = "crates/repository/fair-project/src/ties.rs"
            .parse()
            .unwrap();
        let dup_owned = "error[E0277]: `LinkFault` doesn't implement `OwnWords`".to_owned();
        let distinct_owned = "error[E0599]: no method named `standing`".to_owned();
        let dup_unowned = "error[E0277]: the trait bound `FileAt: Display` is not satisfied";
        let distinct_unowned = "error[E0308]: mismatched types in fair-project";

        let mut results = Vec::new();
        for idx in 0..5 {
            let call: Called = CheckCall::read(&format!("cargo_dep_{idx}"), Vec::new())
                .unwrap()
                .into();
            let mut named = BTreeMap::new();
            let mut blocks = vec![dup_owned.clone()];
            if idx == 4 {
                blocks.push(distinct_owned.clone());
            }
            named.insert(owned_path.clone(), blocks);
            results.push(CheckResult::of(
                (call, Some(Digest::of(b"tree"))),
                CheckEnd::Failed,
                Shown::Printed(String::new()),
                named,
            ));
        }

        let failing_owned = CheckResult::failing(&results, |p| p == &owned_path, |_| false);
        let owned_refusals = failing_owned.refusals();
        assert_eq!(
            owned_refusals.len(),
            5,
            "each failed check is named, though its error is said once"
        );
        let joined_owned: String = owned_refusals
            .iter()
            .map(|r| fair_base::Plainly(r).to_string())
            .collect::<Vec<_>>()
            .join("\n---\n");
        assert_eq!(
            joined_owned.matches(&dup_owned).count(),
            1,
            "duplicate owned error must appear once:\n{joined_owned}"
        );
        assert_eq!(
            joined_owned.matches(&distinct_owned).count(),
            1,
            "distinct later error must survive deduplication:\n{joined_owned}"
        );

        let mut unowned_results = Vec::new();
        for idx in 0..5 {
            let call: Called = CheckCall::read(&format!("cargo_dep_unowned_{idx}"), Vec::new())
                .unwrap()
                .into();
            let mut named = BTreeMap::new();
            named.insert(unowned_path.clone(), vec!["err".to_owned()]);
            let excerpt = if idx == 4 {
                distinct_unowned
            } else {
                dup_unowned
            };
            unowned_results.push(CheckResult::of(
                (call, Some(Digest::of(b"tree"))),
                CheckEnd::Failed,
                Shown::Printed(excerpt.to_owned()),
                named,
            ));
        }
        let failing_unowned =
            CheckResult::failing(&unowned_results, |p| p == &owned_path, |_| false);
        let unowned_refusals = failing_unowned.unowned_refusals();
        assert_eq!(
            unowned_refusals.len(),
            2,
            "expected 1 deduped unowned error + 1 distinct unowned error"
        );
    }

    #[test]
    fn cargo_dep_refusal_names_downstream_consumer_not_owned_files() {
        let consumer_path = fair_base::fixed!(RepoPath, "crates/consumer/src/lib.rs");
        let call: Called = CheckCall::read("cargo_dep_abc", Vec::new()).unwrap().into();
        let mut named = BTreeMap::new();
        named.insert(
            consumer_path.clone(),
            vec!["error[E0107]: expected 0 lifetime arguments".to_owned()],
        );
        let result = CheckResult::of(
            (call, Some(Digest::of(b"tree"))),
            CheckEnd::Failed,
            Shown::Printed("error[E0107]".to_owned()),
            named,
        );
        let failing = CheckResult::failing(&[result], |p| p == &consumer_path, |_| false);
        let refusals: Vec<String> = failing
            .refusals()
            .iter()
            .map(|w| fair_base::Plainly(w).to_string())
            .collect();
        assert_eq!(refusals.len(), 1);
        assert!(
            refusals[0].contains("fails in a downstream consumer"),
            "{}",
            refusals[0]
        );
        assert!(!refusals[0].contains("fails in files you write"));
    }

    #[test]
    fn summary_condenses_passing_noise_and_surfaces_mid_output_errors_and_departing_categories() {
        let call: Called = CheckCall::read("test", Vec::new()).unwrap().into();
        let on = Digest::of(b"tree");

        // Noisy passing check condenses to its test result line.
        let mut passing_out = String::new();
        for i in 0..80 {
            let _ = writeln!(passing_out, "test suite::case_{i} ... ok");
        }
        passing_out.push_str("test result: ok. 80 passed; 0 failed; 0 ignored\n");
        let passing = CheckResult::ran(call.clone(), on, &whole(0, &passing_out), None, &[]);
        assert_eq!(
            passing.summary(),
            "test result: ok. 80 passed; 0 failed; 0 ignored"
        );

        // Failing declared check with >8 KiB of compile noise surfaces the buried error block.
        let mut noisy_fail = "Compiling dep v0.1.0\n".repeat(300);
        noisy_fail.push_str(
            "\nerror[E0308]: mismatched types\n --> src/lib.rs:42:5\n  |\n42 |     true\n  |     ^^^^ expected `u32`, found `bool`\n\n",
        );
        noisy_fail.push_str(&"Checking other v0.1.0\n".repeat(300));
        noisy_fail.push_str("error: could not compile `alpha` (lib) due to 1 previous error\n");
        let failing = CheckResult::ran(call.clone(), on, &whole(101, &noisy_fail), None, &[]);
        assert!(
            failing.excerpt().to_string().contains("bytes left out"),
            "raw excerpt should be cut"
        );
        let summary = failing.summary();
        assert!(
            summary.contains("error[E0308]: mismatched types"),
            "buried error must appear in summary:\n{summary}"
        );
        assert!(
            summary.contains("error: could not compile `alpha`"),
            "trailing summary line must appear:\n{summary}"
        );

        // Failing verification run balances across categories and deduplicates repeats.
        let stage: StageKey = "3k9m2x7q/adapters".parse().unwrap();
        let run_result = CheckResult::of(
            (Called::Run(stage), Some(on)),
            CheckEnd::Failed,
            Shown::Printed(String::new()),
            BTreeMap::new(),
        )
        .departing(
            "ties".parse().unwrap(),
            Departures {
                errors: vec![
                    "error[verify.obligation_failed] obligation `r_one` failed".to_owned(),
                ],
                mismatches: ["one", "two"].map(|key| mismatch(key, "A")).into(),
                missing: vec!["error[verify.coverage_missing] missing test".to_owned()],
            },
            Vec::new(),
            false,
        );
        let run_summary = run_result.summary();
        assert!(
            run_summary.contains("[2x] error[verify.trace_mismatch] trace line A"),
            "{run_summary}"
        );
        assert!(
            run_summary.contains("error[verify.obligation_failed] obligation `r_one` failed"),
            "{run_summary}"
        );
        assert!(
            run_summary.contains("error[verify.coverage_missing] missing test"),
            "{run_summary}"
        );
    }

    #[test]
    fn summary_ranks_design_errors_ahead_of_gaps_and_handles_warning_only_named_and_ansi_and_timeouts()
     {
        let on = Digest::of(b"tree");

        // Design check with 10 gaps in `design/a.fair` and 1 error in `design/z.fair`: error must surface.
        let mut design_named = BTreeMap::new();
        design_named.insert(
            fair_base::fixed!(RepoPath, "design/a.fair"),
            (0..10)
                .map(|i| format!("gap[verify.gap] design/a.fair:{i} missing gap {i}"))
                .collect(),
        );
        design_named.insert(
            fair_base::fixed!(RepoPath, "design/z.fair"),
            vec!["error[types.mismatch] design/z.fair:9 wrong type".to_owned()],
        );
        let design_res = CheckResult::of(
            (CheckCall::design(None).into(), Some(on)),
            CheckEnd::Failed,
            Shown::Printed("1 error, 0 warnings and 10 gaps".to_owned()),
            design_named,
        );
        let design_summary = design_res.summary();
        assert!(
            design_summary.starts_with("error[types.mismatch] design/z.fair:9 wrong type"),
            "error must rank ahead of gaps:\n{design_summary}"
        );
        assert!(
            design_summary.contains("1 error, 0 warnings and 10 gaps"),
            "footer must remain:\n{design_summary}"
        );

        // Warning-only `named` block must not hide an unpointed linker error.
        let warn_and_link = "\
warning: unused variable `x`
 --> src/lib.rs:4:9

error: linking with `cc` failed: exit status: 1
  = note: undefined reference to `missing_sym`
";
        let link_call: Called = CheckCall::read("test", Vec::new()).unwrap().into();
        let link_res =
            CheckResult::ran(link_call.clone(), on, &whole(101, warn_and_link), None, &[]);
        let link_summary = link_res.summary();
        assert!(
            link_summary.contains("error: linking with `cc` failed"),
            "unpointed linker error must surface:\n{link_summary}"
        );
        assert!(
            link_summary.contains("undefined reference to `missing_sym`"),
            "context line after unpointed error must stay attached:\n{link_summary}"
        );

        // Passing ANSI-colored cargo output strips ANSI escapes before matching `test result:`.
        let mut ansi_pass = String::new();
        for i in 0..40 {
            let _ = writeln!(ansi_pass, "test suite::case_{i} ... \x1b[32mok\x1b[0m");
        }
        ansi_pass.push_str("\x1b[1mtest result: ok.\x1b[0m 40 passed; 0 failed; 0 ignored\n");
        let ansi_res = CheckResult::ran(link_call.clone(), on, &whole(0, &ansi_pass), None, &[]);
        assert_eq!(
            ansi_res.summary(),
            "test result: ok. 40 passed; 0 failed; 0 ignored"
        );

        // NoVerdict timeout keeps its trailing termination reason alongside panicked lines.
        let mut timed_out_out = "test suite::test_assertion_fmt ... ok\n".repeat(40);
        timed_out_out
            .push_str("thread 'suite::hang' panicked at /rustc/std/panic.rs:1:1:\nboom payload\n");
        let timed_out_end = End::fake(
            fair_os::By::Bound {
                running: Vec::new(),
            },
            Printed::fake(Emitted::whole(&Whole(timed_out_out)), Emitted::empty()),
        );
        let timed_out = CheckResult::ran(link_call, on, &timed_out_end, None, &[]);
        let timed_summary = timed_out.summary();
        assert!(
            !timed_summary.contains("test_assertion_fmt ... ok"),
            "passing test matching `assertion` must not leak:\n{timed_summary}"
        );
        assert!(timed_summary.contains("boom payload"), "{timed_summary}");
        assert!(
            timed_summary.contains(&timed_out_end.by().to_string()),
            "timeout reason must be preserved:\n{timed_summary}"
        );

        // Literal `bytes left out` inside test output does not trigger `is_excerpt_cut()`.
        let literal_call: Called = CheckCall::read("test", Vec::new()).unwrap().into();
        let literal_res = CheckResult::ran(
            literal_call,
            on,
            &whole(
                101,
                "assertion failed: expected \"bytes left out\" in text\n",
            ),
            None,
            &[],
        );
        assert!(!literal_res.is_excerpt_cut());
    }

    #[test]
    fn summary_condenses_oversized_verify_line_preserving_guidance_under_monitor_cap() {
        let statements: Vec<String> = (0..60)
            .map(|i| format!("`branch:language.ties.op_{i:02}.case`"))
            .collect();
        let causes: Vec<String> = (0..8)
            .map(|i| {
                format!(
                    "[10x, e.g. case_long_name_{i:02} panicked at src/__fair_oracle.rs:{}:13]: SpecHooks::op_{i:02} differs from its .fair body with payload {}",
                    100 + i,
                    "x".repeat(160)
                )
            })
            .collect();
        let guidance = ". The design decides which is wrong. If the hook that binds them asserts more than the statements state, change it to what they state. If the crate breaks a statement, keep the hook as written and report a concrete edit needed finding.";
        let huge_verify = format!(
            "error[verify.obligation_failed] project.fair:249: fair_ties: the generated checks fail on the crate as built (675 failed: {}). The comparisons that broke name {}{guidance}",
            causes.join(" ; "),
            statements.join(", ")
        );
        assert!(huge_verify.chars().count() > 4000);
        let summarized = summarize_dedup_lines(&[huge_verify], SUMMARY_MAX_LINES, "failure");
        assert!(
            summarized.chars().count() <= SUMMARY_MAX_CHARS,
            "summary exceeded monitor budget ({} chars):\n{summarized}",
            summarized.chars().count()
        );
        assert!(
            summarized.contains("error[verify.obligation_failed]"),
            "{summarized}"
        );
        assert!(
            summarized.contains("The comparisons that broke name "),
            "{summarized}"
        );
        assert!(summarized.contains("more)"), "{summarized}");
        assert!(
            summarized.ends_with(guidance),
            "guidance sentence must survive condensation intact:\n{summarized}"
        );
    }

    #[test]
    fn summary_caps_multi_item_dedup_and_named_blocks_under_monitor_cap() {
        let items: Vec<String> = (0..20)
            .map(|i| format!("error[E{i:04}]: failure detail {}", "z".repeat(420)))
            .collect();
        let dedup = summarize_dedup_lines(&items, SUMMARY_MAX_LINES, "failure");
        assert!(
            dedup.chars().count() <= SUMMARY_MAX_CHARS,
            "dedup exceeded monitor budget ({} chars)",
            dedup.chars().count()
        );
        assert!(dedup.contains("more distinct failure(s))"), "{dedup}");

        let mut named = BTreeMap::new();
        for i in 0..10 {
            let path: RepoPath = format!("src/mod_{i}.rs").parse().unwrap();
            let block = format!(
                "error[E0308]: mismatched types in mod_{i}\n --> src/mod_{i}.rs:10:1\n   |\n10 | {}\n",
                "a".repeat(520)
            );
            named.insert(path, vec![block]);
        }
        let raw = "test result: FAILED. 0 passed; 10 failed";
        let blocks = summarize_named_blocks(&named, 0, raw, false);
        assert!(
            blocks.chars().count() <= SUMMARY_MAX_CHARS,
            "named blocks exceeded monitor budget ({} chars):\n{blocks}",
            blocks.chars().count()
        );
        assert!(
            blocks.contains("test result: FAILED. 0 passed; 10 failed"),
            "{blocks}"
        );
        assert!(blocks.contains("more failure block(s))"), "{blocks}");
    }

    #[test]
    fn check_result_summary_enforces_monitor_cap_across_all_paths_and_tight_budgets() {
        let on = Digest::of(b"tree");
        let call = || -> Called { CheckCall::read("test", Vec::new()).unwrap().into() };

        // 1. Passing notable line > 2,200 chars.
        let huge_notable = format!("Finished `test` profile {}", "p".repeat(3000));
        let res_notable = CheckResult::ran(call(), on, &whole(0, &huge_notable), None, &[]);
        assert!(
            res_notable.summary().chars().count() <= SUMMARY_MAX_CHARS,
            "notable passing summary exceeded cap: {}",
            res_notable.summary().chars().count()
        );

        // 2. Passing non-notable tail lines > 2,200 chars.
        let huge_tail = format!(
            "{}\n{}\n{}",
            "a".repeat(1200),
            "b".repeat(1200),
            "c".repeat(1200)
        );
        let res_tail = CheckResult::ran(call(), on, &whole(0, &huge_tail), None, &[]);
        assert!(
            res_tail.summary().chars().count() <= SUMMARY_MAX_CHARS,
            "tail passing summary exceeded cap: {}",
            res_tail.summary().chars().count()
        );

        // 3. Named block with single >600-char line + huge error: linking tail.
        let long_link_tail = format!("error: linking with `cc` failed: {}", "flag ".repeat(700));
        let named_raw = format!(
            "error[E0308]: {}\n --> src/lib.rs:1:1\n\n{long_link_tail}\n",
            "m".repeat(1900)
        );
        let res_named = CheckResult::ran(call(), on, &whole(101, &named_raw), None, &[]);
        assert!(
            res_named.summary().chars().count() <= SUMMARY_MAX_CHARS,
            "named-block summary with long tail exceeded cap: {}",
            res_named.summary().chars().count()
        );

        // 4. Unstructured NoVerdict failure with dense panic blocks + huge final line.
        let mut dense = String::new();
        for i in 0..8 {
            let _ = writeln!(
                dense,
                "thread 'test_{i}' panicked at src/lib.rs:{i}:1:\n{}",
                "d".repeat(500)
            );
        }
        let _ = writeln!(dense, "killed by runner: {}", "k".repeat(2500));
        let no_verdict_end = End::fake(
            fair_os::By::Bound {
                running: Vec::new(),
            },
            Printed::fake(Emitted::whole(&Whole(dense)), Emitted::empty()),
        );
        let res_unstructured = CheckResult::ran(call(), on, &no_verdict_end, None, &[]);
        assert!(
            res_unstructured.summary().chars().count() <= SUMMARY_MAX_CHARS,
            "unstructured no-verdict summary exceeded cap: {}",
            res_unstructured.summary().chars().count()
        );

        // 5. Tight budget (480 chars) preserves error header instead of starving head to 0.
        let guidance = ". The design decides which is wrong. If the hook that binds them asserts more than the statements state, change it to what they state. If the crate breaks a statement, keep the hook as written and report a concrete edit needed finding naming the file and statement.";
        let tight_line = format!(
            "error[verify.obligation_failed] project.fair:249: fair_ties: the generated checks fail ({}). The comparisons that broke name `branch:a.b`, `branch:c.d`{guidance}",
            "cause ".repeat(80)
        );
        let tight = condense_failure_line(&tight_line, 480);
        assert!(tight.chars().count() <= 480, "{}", tight.chars().count());
        assert!(
            tight.starts_with("error[verify.obligation_failed]"),
            "tight budget must preserve error prefix: {tight}"
        );

        // 6. Edge bounds: max_chars = 0..=3 and multi-byte UTF-8 boundaries.
        assert_eq!(suffix_chars("hello world", 0), "");
        assert_eq!(condense_failure_line("hello world", 0), "");
        assert_eq!(condense_failure_line("hello world", 2), "he");
        let utf8 = "error[verify.obligation_failed]: ‘→’ ".repeat(100);
        let condensed_utf8 = condense_failure_line(&utf8, 120);
        assert!(condensed_utf8.chars().count() <= 120);
    }
}
