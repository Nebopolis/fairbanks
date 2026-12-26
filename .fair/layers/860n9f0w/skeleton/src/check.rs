use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};
use std::path::Path;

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
        todo!()
    }

    /// Each line it fails its run by, with its missing coverage where `missing`, round-robin across error categories.
    fn failures(&self, missing: bool) -> Vec<String> {
        todo!()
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
        todo!()
    }
}

impl CheckResult {
    /// The result of the declared `call` on the tree `on` digests, whose program ended as `end` says, with the paths a failure's output names (stripping `slot_dir` from absolute paths and resolving crate-relative paths under `--manifest-path`).
    pub(crate) fn ran(
        call: Called,
        on: Digest,
        end: &End,
        slot_dir: Option<&Path>,
        check_args: &[String],
    ) -> CheckResult {
        todo!()
    }

    /// The result of the run `call` on the tree `on` digests whose program `end` says ended without the output the run judges: it ended with no verdict, or failed, or exited well and wrote nothing, which fails. It says which before what the program printed, and names no path, since what failed is not a file to write again.
    pub(crate) fn unran(call: Called, on: Digest, end: &End) -> CheckResult {
        todo!()
    }

    /// The result of `call` on the tree `on` digests whose program ended as `end` says with `outcome`, showing what it printed and how it ended.
    fn printed(
        (call, on): (Called, Digest),
        end: &End,
        outcome: CheckEnd,
        named: BTreeMap<RepoPath, Vec<String>>,
    ) -> CheckResult {
        todo!()
    }

    /// The result of `call` on the tree `on` digests that gave no verdict for `why`, as `said` words it, which says nothing where none.
    pub(crate) fn none(
        call: Called,
        on: Digest,
        why: NoVerdict,
        said: Option<FindingWords>,
    ) -> CheckResult {
        todo!()
    }

    /// The result of `ask` that gave no verdict for `why`, preserving `ask`'s strictness so a relaxed `NoVerdict` answers its own ask and never answers a strict ask.
    pub(crate) fn none_for(
        ask: &CheckAsk,
        why: NoVerdict,
        said: Option<FindingWords>,
    ) -> CheckResult {
        todo!()
    }

    /// A failed declared check whose message is bounded via [`excerpt`] at construction time.
    pub(crate) fn failed_printed(
        (call, on): (Called, Digest),
        message: &str,
        named: BTreeMap<RepoPath, Vec<String>>,
    ) -> CheckResult {
        todo!()
    }

    /// The one maker: the result of `call` on the tree `on` digests, none for a folder, what it shows, and `named` bounded. A design result's outcome comes only from [`crate::DesignRun`]'s one rule.
    pub(crate) fn of(
        (call, on): (Called, Option<Digest>),
        outcome: CheckEnd,
        excerpt: Shown,
        named: BTreeMap<RepoPath, Vec<String>>,
    ) -> CheckResult {
        todo!()
    }

    /// A run before implementation can record observations but cannot vouch for the result.
    #[must_use]
    pub const fn is_preliminary(&self) -> bool {
        todo!()
    }

    /// Marks whether this result came from a relaxed check run.
    pub(crate) fn with_relaxed(mut self, relaxed: bool) -> CheckResult {
        todo!()
    }

    /// Whether this result came from a relaxed check run (lint-relaxed declared check or compile-only stage run).
    #[must_use]
    pub const fn is_relaxed(&self) -> bool {
        todo!()
    }

    /// It as the result of a run for the deliverable `name`, whose judgement found `departures` and `gaps`.
    pub(crate) fn departing(
        self,
        name: NodeName,
        departures: Departures,
        gaps: Vec<String>,
        only_unsupported: bool,
    ) -> CheckResult {
        todo!()
    }

    /// A full run left only unsupported requirements. Its strict verdict still fails.
    #[must_use]
    pub fn only_unsupported(&self) -> bool {
        todo!()
    }

    /// This run's result less its mismatches, which ask for an investigation: it passes when nothing else failed it.
    #[must_use]
    pub fn less_mismatches(&self) -> CheckResult {
        todo!()
    }

    /// It with `departing` left of what it found.
    fn left(&self, departing: Departing) -> CheckResult {
        todo!()
    }

    /// Each mismatch its judgement found, as the key it keeps in every run and the line that says it.
    pub fn mismatches(&self) -> impl Iterator<Item = (&str, &str)> {
        todo!()
    }

    /// Whether it is a run that gave no judgement, so what it does not name may still hold.
    #[must_use]
    pub fn unjudged(&self) -> bool {
        todo!()
    }

    /// This run's result less each error and mismatch that `before`, the same run on the tree its change started from, finds too, and those as a result of their own: the result whole and none when this is no failed run of `before`'s stage or `before` finds none of them. A mismatch is the same by its key, since a recording made again moves its line. A run left with no error, no mismatch and nothing missing passes.
    #[must_use]
    pub fn less_inherited(&self, before: &CheckResult) -> (CheckResult, Option<CheckResult>) {
        todo!()
    }

    /// Each gap a run's judgement stated, as its line without its place: none for any other check, whose gaps a settle reads from the design check's findings.
    #[must_use]
    pub fn gaps(&self) -> &[String] {
        todo!()
    }

    /// It in kilobytes, as an agent's context and the saved state keep it: a design check's findings cut once to its first and last few KiB with a line that counts what was left out between them, and a declared check's excerpt kept as its run cut it.
    #[must_use]
    pub fn cut(self) -> CheckResult {
        todo!()
    }

    /// The check, as a status and a view name it.
    #[must_use]
    pub fn check(&self) -> CheckId {
        todo!()
    }

    pub(crate) fn with_definition(mut self, definition: &[u8]) -> Self {
        todo!()
    }

    /// Stable across changes to checked files and distinct for different commands of the same name.
    #[must_use]
    pub fn evidence_key(&self) -> Option<&fair_base::Cell> {
        todo!()
    }

    /// The exact whole declared check a worker can cite, excluding scoped, relaxed and infrastructure results.
    #[must_use]
    pub fn evidence_call(&self) -> Option<&crate::CheckCall> {
        todo!()
    }

    /// Actionable named failures, one per file. Each reference includes the checked revision
    /// and diagnostic text. A rerun cannot silently retarget a selection to another file.
    pub fn diagnostics(&self) -> impl Iterator<Item = (String, &RepoPath)> {
        todo!()
    }

    /// The call it answers.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn call(&self) -> &Called {
        todo!()
    }

    /// Whether it answers `ask`: it ran with the same call and strictness on the same tree, commit and ignored files, and it says something of that tree, so a run the pool's stop, a lost thread or a machine fault ended answers nothing and its ask still waits.
    #[must_use]
    pub fn answers(&self, ask: &CheckAsk) -> bool {
        todo!()
    }

    /// Whether it is the result of a run, of any stage, on the tree `on` stands for, and says something of that tree: what a task keeps while its handed result waits.
    #[must_use]
    pub fn runs_on(&self, on: &CheckOn) -> bool {
        todo!()
    }

    /// Whether a task keeps `kept`, an earlier result of the same check, beside it: both are runs, on different trees, as a run on a task's merged result and the same run on its change's accepted tree are.
    #[must_use]
    pub fn stands_beside(&self, kept: &CheckResult) -> bool {
        todo!()
    }

    /// Whether it ran its whole check: the design check with no scope, or a declared check with no target, as its call says.
    #[must_use]
    pub fn whole(&self) -> bool {
        todo!()
    }

    /// How it ended.
    #[must_use]
    pub fn outcome(&self) -> CheckEnd {
        todo!()
    }

    /// Whether any result in `results` is a failed declared check.
    #[must_use]
    pub fn any_declared_failed(results: &[CheckResult]) -> bool {
        todo!()
    }

    /// Every finding of the design check, or what a declared check printed, cut once as it ran to its first and last few KiB with a line that counts what was left out between them, what `fair-os` left out of a long run among it; or why it gave no verdict.
    #[must_use]
    pub fn excerpt(&self) -> Excerpt<'_> {
        todo!()
    }

    /// Whether this result's excerpt contains a cut marker (`[N bytes left out]`) produced when
    /// output exceeded the raw byte budget.
    #[must_use]
    pub fn is_excerpt_cut(&self) -> bool {
        todo!()
    }

    /// A concise structured summary of this result for feeds and oversized failures:
    /// passing runs keep only summary lines, failing verification runs deduplicate and balance
    /// across error categories, and failing declared or design checks lead with severity-ranked
    /// diagnostic blocks instead of raw head/tail byte slices.
    #[must_use]
    pub fn summary(&self) -> String {
        todo!()
    }

    /// When this result is a failed `Called::Run(stage)` with missing-coverage items (whether or
    /// not behavioral errors are also present), returns that run stage and its missing-coverage lines.
    #[must_use]
    pub fn missing_coverage(&self) -> Option<(&StageKey, &[String])> {
        todo!()
    }

    /// Records one failed `Called::Run` result into `runs` or `unran`, deferring unran and missing-coverage errors when `deferred` holds, with every line round-robin across error categories, since each line is a cause of the run's refusal that no other text holds.
    fn push_run_failure(
        &self,
        check: CheckId,
        deferred: bool,
        runs: &mut Vec<Departing>,
        unran: &mut Vec<UnranCheck>,
    ) {
        todo!()
    }

    /// The paths of the non-passing results in `results` for which `owns` holds, with each check's blocks on each, under one budget that leaves out blocks and never a check or a path it names, alongside any verification runs that failed or did not complete and any declared checks that failed or gave no verdict outside `owns`. When `defer_run` holds for a run's stage (because that stage has an unaccepted task in the same change), unran failures and missing-coverage errors are deferred to that pending task while behavioral disagreements are still refused immediately. Results that passed are skipped so every caller passes its results unfiltered.
    #[must_use]
    pub fn failing(
        results: &[CheckResult],
        owns: impl Fn(&RepoPath) -> bool,
        defer_run: impl Fn(&StageKey) -> bool,
    ) -> Failing {
        todo!()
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
    excerpt: String,
}

/// One declared check that did not pass and named no file inside `owns`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct UnownedCheck {
    check: CheckId,
    paths: Vec<RepoPath>,
    excerpt: String,
    no_verdict: bool,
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
        todo!()
    }

    /// The paths outside `owns` named by failed declared checks.
    #[must_use]
    pub fn other_paths(&self) -> &[RepoPath] {
        todo!()
    }

    /// Refusals for declared checks that did not pass and named no file inside `owns` (such as an upstream compile error, linker error, or check timeout).
    #[must_use]
    pub fn unowned_refusals(&self) -> Vec<LayerWords> {
        todo!()
    }

    /// Each failed check's refusal of the files it names, in this crate's own words, citing the check by its name and each file, holding the blocks this selection kept under its one budget. The submit asks only declared checks and verification runs, so the design check refuses none.
    #[must_use]
    pub fn refusals(&self) -> Vec<LayerWords> {
        todo!()
    }
}

/// Each check's blocks on each path, with a line that counts the blocks the budget left out.
impl fmt::Display for Failing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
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
        todo!()
    }
}

/// Printed text is this crate's words; words keep their author.
impl fair_base::OwnWords for Excerpt<'_> {
    type Ref = FindingCites;

    fn words(&self) -> FindingWords {
        todo!()
    }
}

/// Its words, read plainly.
impl fmt::Display for Excerpt<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

/// `shown` cut to its first and last [`EXCERPT_END`] bytes, with a line that counts the bytes between them; whole when it fits.
fn excerpt(shown: &str) -> String {
    todo!()
}

/// `named` under the budget: at most [`NAMED_PATHS`] paths, each block cut to [`NAMED_BLOCK`] bytes, and [`NAMED_ALL`] bytes in all, with how many blocks and paths it left out.
fn bounded(
    named: BTreeMap<RepoPath, Vec<String>>,
) -> (BTreeMap<RepoPath, Vec<String>>, (usize, usize)) {
    todo!()
}

/// Extracts parent and ancestor directories of `--manifest-path` arguments so crate-relative (`src/lib.rs`) and workspace-relative (`fair-deliver/src/selected.rs`) compiler paths resolve to repository-relative paths (`crates/language/fair-deliver/src/selected.rs`).
fn manifest_dirs(args: &[String]) -> Vec<&str> {
    todo!()
}

/// Normalizes a printed file path against `slot_dir` (stripping absolute slot prefixes such as rustfmt's `Diff in /.../slot/0/...`) and `--manifest-path` parent directories.
fn normalize_path(
    raw: &str,
    prefixes: &[String],
    slot_dir: Option<&Path>,
    bases: &[&str],
) -> Option<RepoPath> {
    todo!()
}

/// Strips ANSI CSI escape sequences (such as `\x1b[1m`, `\x1b[94m`, `\x1b[0m`) from `text` so
/// `CARGO_TERM_COLOR=always` output parses identically to plain compiler diagnostics.
fn strip_ansi(text: &str) -> std::borrow::Cow<'_, str> {
    todo!()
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
    todo!()
}

/// Whether a compiler's block is an error that its code reads an item another module keeps private, as `E0603`, `E0616`, `E0624`, and `E0423` or `E0532` on private fields say: the cause is the item's visibility where it is declared.
fn reads_private(block: &str) -> bool {
    todo!()
}

/// The words each span of a compiler's block points at, in order: its own arrow's, each note's or help's arrow, and each span in another file.
fn spans(block: &str) -> Vec<&str> {
    todo!()
}

/// Whether a pointed diagnostic block is purely a compiler warning (not an error or test failure).
fn is_warning_block(block: &str) -> bool {
    todo!()
}

/// The word a block's arrow or panic points at, as `src/lib.rs:3:5`.
fn pointer(block: &str) -> Option<&str> {
    todo!()
}

fn error_category_bucket(line: &str) -> u8 {
    todo!()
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
    todo!()
}

/// Whether `block` is a non-failing design gap (`gap[...]`).
fn is_gap_block(block: &str) -> bool {
    todo!()
}

/// Priority bucket for ranking named diagnostic blocks so errors always precede warnings and gaps.
fn named_block_priority(block: &str) -> u8 {
    todo!()
}

/// Whether `named` contains at least one non-warning, non-gap block (so warning-only `named`
/// captures do not mask an unpointed linker/crash error on a failing check).
fn has_actionable_named_blocks(named: &BTreeMap<RepoPath, Vec<String>>) -> bool {
    todo!()
}

/// Keeps short passing output verbatim, and condenses noisy passing output to summary lines.
fn summarize_passing(raw: &str) -> String {
    todo!()
}

/// Takes a prefix of `text` of at most `max_chars` Unicode scalar values, preferring a whitespace boundary.
fn prefix_chars(text: &str, max_chars: usize) -> &str {
    todo!()
}

/// Takes a suffix of `text` of at most `max_chars` Unicode scalar values, preferring a whitespace boundary.
fn suffix_chars(text: &str, max_chars: usize) -> &str {
    todo!()
}

/// Condenses a single oversized failure line to at most `max_chars` Unicode scalar values while
/// preserving verification guidance sentences and summarizing long statement or cause lists cleanly.
fn condense_failure_line(text: &str, max_chars: usize) -> String {
    todo!()
}

/// Condenses the failure-cause head of a verification line at `; ` cause boundaries when possible.
fn condense_cause_head(head: &str, max_chars: usize) -> String {
    todo!()
}

/// Keeps leading comma-separated items within `max_chars` and appends `(+N more)` for omitted items.
fn condense_comma_list(list: &str, max_chars: usize) -> String {
    todo!()
}

/// Deduplicates `items` preserving first-seen order, prefixes repeated items with `[Nx]`, and caps
/// both item count and total rendered characters so feed notifications never overflow.
fn summarize_dedup_lines(items: &[String], max_items: usize, noun: &str) -> String {
    todo!()
}

/// Deduplicates `items` within `max_chars` total Unicode scalar values.
fn summarize_dedup_lines_within(
    items: &[String],
    max_items: usize,
    noun: &str,
    max_chars: usize,
) -> String {
    todo!()
}

/// Trims a single diagnostic block to at most [`SUMMARY_BLOCK_MAX_LINES`] lines and [`SUMMARY_BLOCK_MAX_CHARS`] chars.
fn trim_summary_block(block: &str) -> String {
    todo!()
}

/// Picks the most informative trailing summary line from `raw` (preferring failure summaries over passing sub-suites).
fn trailing_failure_summary_line(raw: &str, no_verdict: bool) -> Option<&str> {
    todo!()
}

/// Summarizes parsed per-file failure blocks, ranking errors before warnings and gaps, deduplicating
/// repeats, and preserving trailing failure summary lines.
fn summarize_named_blocks(
    named: &BTreeMap<RepoPath, Vec<String>>,
    extra_omitted: usize,
    raw: &str,
    no_verdict: bool,
) -> String {
    todo!()
}

/// Whether a line starts an unstructured failure/panic block whose following context lines should stay attached.
fn is_unstructured_failure_start(trimmed: &str) -> bool {
    todo!()
}

/// Summarizes failing output with no actionable `departing` or `named` blocks, keeping short context
/// lines after panic/error headers and preserving `NoVerdict` termination reasons.
fn summarize_unstructured_failure(raw: &str, no_verdict: bool) -> String {
    todo!()
}

/// Keeps leading and trailing non-empty lines of unstructured failing output within [`SUMMARY_MAX_CHARS`].
fn summarize_unstructured_head_tail(lines: &[&str]) -> String {
    todo!()
}

fn interleave_error_categories(errors: &[String], missing: &[String]) -> Vec<String> {
    todo!()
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
        todo!()
    }

    /// A run that exited with `code` and printed `out` whole on stdout.
    fn whole(code: i32, out: &str) -> End {
        todo!()
    }

    #[test]
    fn ansi_colored_rustc_output_parses_paths_and_ignores_warnings() {
        todo!()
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
        todo!()
    }

    #[test]
    fn a_declared_check_over_eight_kib_is_cut_once_with_the_full_count() {
        todo!()
    }

    #[test]
    fn a_result_is_kilobytes_and_counts_every_byte_left_out_however_it_was_made() {
        todo!()
    }

    #[test]
    fn a_result_shows_every_finding_and_its_cut_is_kilobytes() {
        todo!()
    }

    #[test]
    fn diagnostic_references_require_the_same_whole_strict_failure() {
        todo!()
    }

    #[test]
    fn the_failing_part_of_a_brief_names_owned_paths_under_its_own_budget() {
        todo!()
    }

    #[test]
    fn each_failed_check_is_refused_however_long_or_often_said_its_errors_are() {
        todo!()
    }

    #[test]
    fn rustfmt_absolute_slot_paths_and_manifest_relative_paths_normalize_to_repo_paths() {
        todo!()
    }

    #[test]
    fn warning_blocks_never_crowd_out_error_blocks() {
        todo!()
    }

    #[test]
    fn non_passing_checks_outside_grant_no_verdict_and_unran_runs_never_pass_silently() {
        todo!()
    }

    #[test]
    fn pending_run_defers_missing_coverage_enforces_disagreements_and_refuses_large_runs_whole() {
        todo!()
    }

    fn mismatch(key: &str, line: &str) -> Mismatch {
        todo!()
    }

    /// A failed stage run that departs by `departures`.
    fn departed(departures: Departures, only_unsupported: bool) -> CheckResult {
        todo!()
    }

    #[test]
    fn a_run_less_its_mismatches_fails_by_what_else_failed_it() {
        todo!()
    }

    #[test]
    fn a_mismatch_that_only_moved_its_line_was_there_before() {
        todo!()
    }

    #[test]
    fn round_robin_error_categories_preserves_vector_and_obligation_failures() {
        todo!()
    }

    #[test]
    fn failing_deduplicates_identical_owned_and_unowned_errors_across_checks() {
        todo!()
    }

    #[test]
    fn cargo_dep_refusal_names_downstream_consumer_not_owned_files() {
        todo!()
    }

    #[test]
    fn summary_condenses_passing_noise_and_surfaces_mid_output_errors_and_departing_categories() {
        todo!()
    }

    #[test]
    fn summary_ranks_design_errors_ahead_of_gaps_and_handles_warning_only_named_and_ansi_and_timeouts()
     {
         todo!()
     }

    #[test]
    fn summary_condenses_oversized_verify_line_preserving_guidance_under_monitor_cap() {
        todo!()
    }

    #[test]
    fn summary_caps_multi_item_dedup_and_named_blocks_under_monitor_cap() {
        todo!()
    }

    #[test]
    fn check_result_summary_enforces_monitor_cap_across_all_paths_and_tight_budgets() {
        todo!()
    }
}
