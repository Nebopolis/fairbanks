//! The words a session reads, which are the plugin's own: each value a
//! session is told renders through [`Renders`] for the role of the session
//! that reads it. The protocol's values render through their owners' text
//! ([`Plainly`]) without matching any owner enum; the plugin's own words are
//! the server's instructions, each tool's description per role, what the
//! server tells of its own tools, a worker's call no host takes, a feed's
//! notes and job lines, and the hooks' lines.

use std::fmt::Write as _;
use std::path::PathBuf;

use fair_base::{CrateWords, JobHash, Plainly, ReportKind};
use fair_form::Json;
use fair_protocol::calls::{self, Answered, Call};
use fair_protocol::events::{Event, FeedItem, Told};
use fair_protocol::prelude::{FindingWords, Row, Stat, TaskEnded, Tell, Verdict};
use fair_protocol::views::{
    BoundReply, Brief, CheckReply, Finished, JobsInReach, NextStep, Ran, ReviewBrief, StepReply,
    TaskBrief,
};
use fair_protocol::{EventId, Home, HostMode, HostedModes, Returns, Role, SeatAnswer};

use crate::tools::JobRef;

/// A value a session reads, in the plugin's words.
pub(crate) trait Renders {
    /// The words a session of `role` reads of it.
    fn render(&self, role: Role, into: &mut String);
}

/// The words a session of `role` reads of `value`.
pub(crate) fn rendered(value: &impl Renders, role: Role) -> String {
    todo!()
}

/// The role a session's words render for when no host is asked: the first the protocol's rule gives it while no host answers.
pub(crate) fn role_of(home: &Home) -> Role {
    todo!()
}

/// What the plugin's server tells every session as it connects, then how its runtime arms a person's feed, `arms_feed`.
pub(crate) fn instructions(arms_feed: &CrateWords) -> String {
    todo!()
}

/// What a call of `fair-protocol` does, as a session of `role` reads it in its tool list;
/// every call in [`fair_protocol::for_each_call!`] must implement this trait so adding or
/// renaming a call fails to compile here rather than falling back to a raw name.
pub(crate) trait Describe: Call {
    /// Writes this call's tool description for `role` into `into`; `start`'s ends with `arms_feed`.
    fn describe(role: Role, arms_feed: &CrateWords, into: &mut String);
}

macro_rules! describe_static {
    ($($call:ty => $text:expr,)*) => {$(
        impl Describe for $call {
            fn describe(_role: Role, _arms_feed: &CrateWords, into: &mut String) {
                into.push_str($text);
            }
        }
    )*};
}

describe_static! {
    calls::Jobs => "The jobs in reach, one per checkout: those of the repository that holds this session's directory, else of each repository directly under it, else of each checkout a session reached, and the jobs this session holds. Each job's hash and path, and whether its host is served by this session, joined by this session, served by another session, restarting, parked, or not started. A hash names only a job this lists. A path names a job anywhere.",
    calls::Finish => "Finish a job: retire every worker its host launched, remove their worktrees, branches and sessions, delete the job's change refs, and stop the host, whichever session serves it. A running change does not land. Call it when the user says the job is done, before the job worktree is removed. In tooled mode it first merges the job's local design into the design main, once the job's pull request has merged and the default branch is updated.",
    calls::Status => "The host's state: pause, changes in progress, workers, open events, open decisions, and the layers a run takes.",
    calls::Events => "Events after an event, oldest first.",
    calls::Show => "The detail of an event (e<n>), change (c<n>) or worker (worker:<session>). With the id rows, one page of the open findings, with their total and where the next page starts, and apart the outdated findings: reported rows whose place a land changed since the report, which a person may close together with close_outdated.",
    calls::Answer => "Answer a question event.",
    calls::Decide => "Choose one of the options an engine decision or host event offers, or wait on a question, which keeps it open for a person's answer. The host records the choice with its why and with who made it: the job's supervisor, or a person.",
    calls::Undo => "Revert a landed change on the job branch.",
    calls::Resume => "Release held changes.",
    calls::Cancel => "Set the running change or reading aside. Its commits stay, and the host reads and carries its edit again, with any later commits. A run ends instead, and starts again only on a new run, unless commits under it changed what it writes, when it runs again on top of them.",
    calls::Commit => "In tooled mode, commit the job's local design files to its design branch. The host reads the commit as it reads any other. A native project refuses it: use git commit there.",
    calls::Reviewed => "For a reviewer only: end your review, as your last call, even when you found nothing.",
    calls::Design => "Read and query the design, ties, and existing code bindings in your workspace's design folder. Only a task whose brief says it carries back to the design may edit it.",
    calls::Poll => "For a host running in mode external: return open work slots awaiting bind, active slots with working/idle state and any newly drained notices, host-retired workers since the previous poll, events since cursor, open events, checks running, and job standing. Pass wait_secs (up to 60) to block until new work, retirements, notices, or state changes arrive.",
    calls::Bind => "For a host running in mode external: bind a worker to an open slot (s<n>, reader<n>, or review<n>), prepare its host-owned worktree, and return its worker session id and worktree path. Leave include_brief false (default) so the worker calls brief into its own context; set include_brief true to return the rendered brief inline.",
    calls::Unbind => "For a host running in mode external: unbind a worker from its slot. Set keep_edits=true to snapshot uncommitted worktree edits so the next worker on that slot resumes from them.",
    calls::Holds => calls::Holds::NAME,
    calls::Tools => calls::Tools::NAME,
    calls::TurnEnds => calls::TurnEnds::NAME,
}

impl Describe for calls::Start {
    fn describe(_role: Role, arms_feed: &CrateWords, into: &mut String) {
        todo!()
    }
}

impl Describe for calls::RunCarry {
    fn describe(_role: Role, _arms_feed: &CrateWords, into: &mut String) {
        todo!()
    }
}

impl Describe for calls::Brief {
    fn describe(role: Role, _arms_feed: &CrateWords, into: &mut String) {
        todo!()
    }
}

impl Describe for calls::Ask {
    fn describe(role: Role, _arms_feed: &CrateWords, into: &mut String) {
        todo!()
    }
}

impl Describe for calls::Review {
    fn describe(role: Role, _arms_feed: &CrateWords, into: &mut String) {
        todo!()
    }
}

impl Describe for calls::Pause {
    fn describe(_role: Role, _arms_feed: &CrateWords, into: &mut String) {
        todo!()
    }
}

impl Describe for calls::Extend {
    fn describe(_role: Role, _arms_feed: &CrateWords, into: &mut String) {
        todo!()
    }
}

impl Describe for calls::Override {
    fn describe(_role: Role, _arms_feed: &CrateWords, into: &mut String) {
        todo!()
    }
}

impl Describe for calls::Step {
    fn describe(_role: Role, _arms_feed: &CrateWords, into: &mut String) {
        todo!()
    }
}

impl Describe for calls::Check {
    fn describe(role: Role, _arms_feed: &CrateWords, into: &mut String) {
        todo!()
    }
}

impl Describe for calls::Ties {
    fn describe(_: Role, _: &CrateWords, into: &mut String) {
        todo!()
    }
}

impl Describe for calls::Submit {
    fn describe(role: Role, _arms_feed: &CrateWords, into: &mut String) {
        todo!()
    }
}

impl Describe for calls::Reading {
    fn describe(role: Role, _arms_feed: &CrateWords, into: &mut String) {
        todo!()
    }
}

impl Describe for calls::Finding {
    fn describe(role: Role, _arms_feed: &CrateWords, into: &mut String) {
        todo!()
    }
}

/// Renders a JSON value pretty-printed into `into`.
fn push_json(value: &impl serde::Serialize, into: &mut String) {
    todo!()
}

/// Renders what the engine tells a worker: a verdict opens with the hand-back it judges and what it came to, so a line cut short still says which submit it is.
fn push_tell(tell: &Tell, role: Role, into: &mut String) {
    todo!()
}

/// Maximum rendered characters for a worker feed verdict so batched monitor notifications stay
/// below Claude Code's 3,000-character truncation cutoff.
const FEED_TELL_MAX_CHARS: usize = 2400;

/// Space reserved at the end of a bounded feed verdict for the `call brief` overflow footer.
const FEED_FOOTER_RESERVE: usize = 96;

/// Renders refusal items into `into`, keeping short lists verbatim and summarizing oversized lists
/// below [`FEED_TELL_MAX_CHARS`], pointing to `brief` when the caller can read the full list there.
fn push_bounded_refusals<W: fair_base::TypedText>(
    items: &[W],
    tell_start: usize,
    brief_has_full: bool,
    into: &mut String,
) {
    todo!()
}

/// Condenses a single refusal item to at most `max_chars` Unicode scalar values, preserving
/// trailing verification guidance when present.
fn condense_feed_refusal(text: &str, max_chars: usize) -> String {
    todo!()
}

fn trim_prefix_ws(slice: &str) -> &str {
    todo!()
}

fn trim_suffix_ws(slice: &str) -> &str {
    todo!()
}

/// `count` of `noun`, in its plural when it is not one.
fn plural(count: usize, noun: &str) -> String {
    todo!()
}

/// Renders the unreturned-task reminder for `returns` and `role`.
fn push_unreturned(returns: Returns, role: Role, into: &mut String) {
    todo!()
}

/// Renders a `CheckReply`: for the worker feed (`feed == true`) or when a failing check's raw
/// excerpt was cut by byte size, uses the structured summary; otherwise keeps the excerpt verbatim.
fn push_check(reply: &CheckReply, feed: bool, into: &mut String) {
    todo!()
}

/// Renders a `TaskBrief` for `role` into `into`.
fn push_task_brief(brief: &TaskBrief, role: Role, into: &mut String) {
    todo!()
}

/// Holistic review standard included in manual review briefs.
const HOLISTIC_REVIEW_STANDARD: &str = "\nHolistic Review Standard (oversight against the Pass 1 engineering bar):\n\
- Spec-to-Rust fidelity: verify behavior matches the `.fair` specification, including places where Rust runtime semantics (numeric bounds, error classification, ordering, boundary inputs, invariants) can diverge from mathematical `.fair` specs.\n\
- Algorithmic and resource soundness: check for avoidable super-linear paths, redundant work inside loops, and unnecessary full-structure copies where indexed lookups, streaming, or borrowed views fit.\n\
- Encapsulation and workspace reuse: check that internal state stays encapsulated behind narrow seams, modules stay cohesive with zero dead helpers or `#[allow]` attributes, and the crate reuses listed upstream workspace derives, macros, traits, and helpers instead of reimplementing them.\n\
- Verification honesty: verify tests exercise real public behavior and edge cases rather than tautologies, trivial derives, or broken expectations.\n";

/// Renders a `ReviewBrief` into `into`.
fn push_review_brief(brief: &ReviewBrief, into: &mut String) {
    todo!()
}

/// The files a brief's range changed.
fn push_changed(changed: &[Stat], into: &mut String) {
    todo!()
}

/// The open rows a reviewer reads.
fn push_open_findings(rows: &[Row], into: &mut String) {
    todo!()
}

/// How a reviewer's range changes the design.
fn push_design(design: &FindingWords, into: &mut String) {
    todo!()
}

/// Renders a `Brief` for `role` into `into`.
fn push_brief(brief: &Brief, role: Role, into: &mut String) {
    todo!()
}

/// Renders a `Finished` reply into `into`.
fn push_finished(finished: &Finished, into: &mut String) {
    todo!()
}

/// Renders a `StepReply` for `role` into `into`.
fn push_step(reply: &StepReply, role: Role, into: &mut String) {
    todo!()
}

/// Renders a `BoundReply` for `role` into `into`.
fn push_bound(bound: &BoundReply, role: Role, into: &mut String) {
    todo!()
}

/// Closed set of worker hand-back replies rendered by [`push_worker_ack`].
#[derive(Clone, Copy)]
enum WorkerAck {
    Submit(fair_protocol::prelude::HandBack),
    Reading,
    Ask(EventId),
    Finding,
    Reviewed,
}

/// Renders worker hand-back replies (`submit`, `reading`, `ask`, `finding`, `reviewed`) for `role`.
fn push_worker_ack(ack: WorkerAck, role: Role, into: &mut String) {
    todo!()
}

impl Renders for Answered {
    fn render(&self, role: Role, into: &mut String) {
        todo!()
    }
}

/// What the plugin's server tells a session of a tool it runs itself, of the job a call names, or of a tool it has no such name for.
#[derive(Debug)]
pub(crate) enum ServerTold {
    /// The jobs in reach.
    Jobs(JobsInReach),
    /// No tool of the session has this name, as the caller gave it.
    UnknownTool(String),
    /// The session holds no host.
    NotStarted,
    /// The session holds these jobs' hosts, so a call names one.
    NameOne(Vec<JobHash>),
    /// The session holds no host of the job.
    NotHeld(JobHash),
    /// No job of those in reach is the one named, as named.
    UnknownJob(JobRef),
    /// No repository holds or lies directly under the session's folder, and it reached no job.
    NoJobs(PathBuf),
    /// No checkout holds the session's folder.
    NoCheckout(PathBuf),
    /// The session already holds the job's host.
    AlreadyStarted(JobHash),
    /// The session started the host of the job at the checkout in `mode`.
    Started {
        /// The job.
        job: JobHash,
        /// Its checkout.
        root: PathBuf,
        /// The mode the host runs in.
        mode: HostMode,
    },
    /// The configured orchestrator started the host of the job at the checkout, and this session joined it as a client.
    Orchestrated {
        /// The job.
        job: JobHash,
        /// Its checkout.
        root: PathBuf,
    },
    /// The configured external orchestrator exited unsuccessfully or timed out.
    OrchestratorRan(Box<fair_os::End>),
    /// The configured external orchestrator exited cleanly, but no host answered on the job socket.
    OrchestratorUnanswered,
    /// The session joined the host another serves of the job at the checkout; with `asked_mismatch` when the requested mode cannot be honored as a client.
    Joined {
        /// The job.
        job: JobHash,
        /// Its checkout.
        root: PathBuf,
        /// The requested mode that did not match the running host (or `in_session`/`external`, which only the serving session can drive).
        asked_mismatch: Option<HostMode>,
    },
    /// Another session starts or stops the host, which did not answer, so a start goes again.
    StartBusy,
    /// The job finished, as its host says.
    Finished(JobHash, Box<Finished>),
    /// The job's host restarts on a new build, so a finish goes again.
    FinishRestarting(JobHash),
    /// No host runs for the job, so a finish starts one first.
    FinishNoHost(JobHash),
    /// Another session starts or stops the host, so a finish goes again.
    FinishBusy,
}

impl Renders for ServerTold {
    fn render(&self, _role: Role, into: &mut String) {
        todo!()
    }
}

/// Renders [`ServerTold::OrchestratorRan`] with a bounded output excerpt.
fn push_orchestrator_ran(end: &fair_os::End, into: &mut String) -> std::fmt::Result {
    todo!()
}

/// Renders [`ServerTold::Started`] into `into`.
fn push_started(
    job: JobHash,
    root: &std::path::Path,
    mode: HostMode,
    into: &mut String,
) -> std::fmt::Result {
    todo!()
}

/// Why the plugin answers a worker itself, with no host's answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unserved {
    /// No host runs for its project.
    NoHost,
    /// No job's record lists its session yet.
    Unrecorded,
    /// The host no longer holds its session as a worker.
    Dismissed,
    /// The host restarts on a new build.
    Restarting,
    /// Its job is parked.
    Parked,
}

impl Renders for Unserved {
    fn render(&self, _role: Role, into: &mut String) {
        todo!()
    }
}

/// What a person's or the job supervisor's feed prints of a host beside its events.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FeedNote {
    /// The host it heard stopped answering.
    HostStopped,
    /// The host's log dropped events after this one, none for its start, while the feed was away.
    Dropped(Option<EventId>),
}

impl Renders for FeedNote {
    fn render(&self, _role: Role, into: &mut String) {
        todo!()
    }
}

/// A line of a person's or the supervisor's feed, which names the job it is of.
pub(crate) struct JobLine<'l> {
    /// The job.
    pub(crate) job: JobHash,
    /// The line, as its item renders.
    pub(crate) line: &'l str,
}

impl Renders for JobLine<'_> {
    fn render(&self, _role: Role, into: &mut String) {
        todo!()
    }
}

/// The lines a runtime's hook tells a launched session as it starts or resumes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HookLine {
    /// What a launched session knows as it starts.
    Started,
    /// The prompt of a session that starts again after a park.
    Resumed,
}

impl Renders for HookLine {
    fn render(&self, role: Role, into: &mut String) {
        todo!()
    }
}

/// Renders the job supervisor's session-start instructions into `into`.
fn push_supervisor_start(into: &mut String) {
    todo!()
}

impl Renders for fair_protocol::Error {
    fn render(&self, _role: Role, into: &mut String) {
        todo!()
    }
}

impl Renders for Event {
    fn render(&self, _role: Role, into: &mut String) {
        todo!()
    }
}

impl Renders for Told {
    fn render(&self, role: Role, into: &mut String) {
        todo!()
    }
}

/// Renders the turn-end hold prompt telling the job supervisor which open events still wait on it.
fn push_supervisor_open(events: &[EventId], into: &mut String) {
    todo!()
}

impl Renders for FeedItem {
    fn render(&self, role: Role, into: &mut String) {
        todo!()
    }
}
