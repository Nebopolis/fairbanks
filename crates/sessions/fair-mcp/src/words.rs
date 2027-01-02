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
use fair_protocol::prelude::{
    FindingWords, RefusedReading, ReportOutcome, ReportedFinding, Row, Stat, TaskEnded, Tell,
    Verdict,
};
use fair_protocol::views::{
    BoundReply, Brief, CheckReply, Finished, JobsInReach, NextStep, Ran, ReviewBrief, StepReply,
    TaskBrief,
};
use fair_protocol::{
    Active, Error, EventId, Home, HostMode, HostedModes, Returns, Role, SeatAnswer,
};

use crate::tools::JobRef;

/// A value a session reads, in the plugin's words.
pub(crate) trait Renders {
    /// The words a session of `role` reads of it.
    fn render(&self, role: Role, into: &mut String);
}

/// The words a session of `role` reads of `value`.
pub(crate) fn rendered(value: &impl Renders, role: Role) -> String {
    let mut into = String::new();
    value.render(role, &mut into);
    into
}

/// The role a session's words render for when no host is asked: the first the protocol's rule gives it while no host answers.
pub(crate) fn role_of(home: &Home) -> Role {
    let roles = home.roles(HostedModes::default(), || SeatAnswer::Unheard);
    roles
        .first()
        .copied()
        .unwrap_or(Role::Works(Returns::Result))
}

/// What the plugin's server tells every session as it connects, then how its runtime arms a person's feed, `arms_feed`.
pub(crate) fn instructions(arms_feed: &CrateWords) -> String {
    format!(
        "fairbanks carries compact .fair designs to code and documents. A worker calls {} first. A session that wants a design carried calls {}, and settles what comes up in that job. {}",
        calls::Brief::NAME,
        calls::Start::NAME,
        Plainly(arms_feed)
    )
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
    calls::Finish => "Finish a job: retire every worker its host launched, remove their worktrees, branches and sessions, delete the job's change refs, and stop the host, whichever session serves it. A running change does not land. Call it when the job's work is done, before the job worktree is removed. In tooled mode it first merges the job's local design into the design main, once the job's pull request has merged and the default branch is updated.",
    calls::Status => "The host's state: pause, changes in progress, workers, open events, open decisions, and the layers a run takes.",
    calls::Events => "Events after an event, oldest first.",
    calls::Show => "The detail of an event (e<n>), change (c<n>) or worker (worker:<session>). With the id rows, one page of the open findings, with their total and where the next page starts, and apart the outdated findings: reported rows whose place a land changed since the report, which close_outdated closes together.",
    calls::Answer => "Answer a question event.",
    calls::Decide => "Choose one of the options an engine decision or host event offers, or wait on a question, which keeps it open for a person's answer. The host records the choice with its why and with who made it: the job's supervisor, or a person.",
    calls::Undo => "Revert a landed change on the job branch.",
    calls::Resume => "Release held changes.",
    calls::Cancel => "Set the running change or reading aside. Its commits stay, and the host reads and carries its edit again, with any later commits. A run ends instead, and starts again only on a new run, unless commits under it changed what it writes, when it runs again on top of them.",
    calls::Commit => "In tooled mode, commit the job's local design files to its design branch. The host reads the commit as it reads any other. A native project refuses it: use git commit there.",
    calls::Reviewed => "For a reviewer only: end your review, as your last call, even when you found nothing.",
    calls::Design => "Read and query the design, ties, and existing code bindings in your workspace's design folder. Only a task whose brief asks for a change of the design may edit it.",
    calls::Poll => "For a host running in mode external: return open work slots awaiting bind, active slots with working/idle state and any newly drained notices, host-retired workers since the previous poll, events since cursor, open events, checks running, and job standing. Pass wait_secs (up to 60) to block until new work, retirements, notices, or state changes arrive.",
    calls::Bind => "For a host running in mode external: bind a worker to an open slot (s<n>, reader<n>, or review<n>), prepare its host-owned worktree, and return its worker session id and worktree path. Leave include_brief false (default) so the worker calls brief into its own context; set include_brief true to return the rendered brief inline.",
    calls::Unbind => "For a host running in mode external: unbind a worker from its slot. Set keep_edits=true to snapshot uncommitted worktree edits so the next worker on that slot resumes from them.",
    calls::Holds => calls::Holds::NAME,
    calls::Tools => calls::Tools::NAME,
    calls::TurnEnds => calls::TurnEnds::NAME,
    calls::HandInRefused => calls::HandInRefused::NAME,
}

impl Describe for calls::Start {
    fn describe(_role: Role, arms_feed: &CrateWords, into: &mut String) {
        let _ = write!(
            into,
            "Start a job's fairbanks host in this session, delegate host startup to a configured external orchestrator when mode is omitted, or join the host another session already runs. A started host goes on with the job's running change. Call it for a job before any other tool that acts on that job. {}",
            Plainly(arms_feed)
        );
    }
}

impl Describe for calls::RunCarry {
    fn describe(_role: Role, _arms_feed: &CrateWords, into: &mut String) {
        let _ = write!(
            into,
            "Rerun layers or outputs explicitly from the design as it stands. Normal work starts from commits, so use this only for an explicit rerun. It waits until no commit is unread. Give layers, paths or both; {} lists the layers. A note goes in its briefs as a direction. For a narrow fix after a failing check, name the paths and give a note that quotes the failure from the check's excerpt and says to change only the fix. To accept the suggested edit of a row, give only apply.",
            calls::Status::NAME
        );
    }
}

impl Describe for calls::Brief {
    fn describe(role: Role, _arms_feed: &CrateWords, into: &mut String) {
        if role.orchestrates() {
            into.push_str(
                "Get the bound worker's current task or review brief. Pass `worker` when more than one worker is active. Call it first, and again after a `new_task` notice to load the new brief and reset the worktree.",
            );
        } else {
            into.push_str(
                "Get your current task or review brief. Call it first, and again whenever the feed or a hook says so. The first call for a task resets your workspace to the task's input.",
            );
        }
    }
}

impl Describe for calls::Ask {
    fn describe(role: Role, _arms_feed: &CrateWords, into: &mut String) {
        if role.orchestrates() {
            into.push_str(
                "Ask a question you cannot settle from the brief and the project. Pass `worker` when more than one worker is active, then return control so the orchestrator can answer and resume your turn.",
            );
        } else {
            into.push_str(
                "Ask the supervisor a question you cannot settle from the brief and the project. End your turn after asking. The answer arrives on the feed.",
            );
        }
    }
}

impl Describe for calls::Review {
    fn describe(role: Role, _arms_feed: &CrateWords, into: &mut String) {
        let reviewer_action = if role.orchestrates() {
            "open a reviewer slot awaiting `bind` for"
        } else {
            "launch a fresh reviewer of"
        };
        let _ = write!(
            into,
            "Review code against the design: a dry run of the import that the commits up to a revision, or a diff applied to the job branch tip, would cause. It applies nothing, and reports the findings and imports it would raise. Give of with rev or diff. With of's reviewer next instead, {reviewer_action} the job's work since the last finished review. While a change runs, it reads the change's accepted results on top of its parent. A state a reviewer already read gets none, unless that review failed. With reviewer between, it covers the range from its from to its to instead, and with neither the job's whole work. In a tooled job, from and to must be views, as settled events and {} name them, and not code commits from git log.",
            calls::Status::NAME
        );
    }
}

impl Describe for calls::Pause {
    fn describe(_role: Role, _arms_feed: &CrateWords, into: &mut String) {
        let _ = write!(
            into,
            "Hold new changes and the running change's tasks until {}.",
            calls::Resume::NAME
        );
    }
}

impl Describe for calls::Extend {
    fn describe(_role: Role, _arms_feed: &CrateWords, into: &mut String) {
        let _ = write!(
            into,
            "Put the commits that moved the job branch under the running change, each with its message and diff, in the change's later briefs. A commit whose diff is too long for a brief gives only its paths and their line counts, and a count of any paths past those. The change lands on top of them, and the host reads them after the land. It refuses when they changed what the change writes, since its land would drop their work. Call {} then, and the change's edit, or its run, is carried again on top of them.",
            calls::Cancel::NAME
        );
    }
}

impl Describe for calls::Override {
    fn describe(_role: Role, _arms_feed: &CrateWords, into: &mut String) {
        let _ = write!(
            into,
            "Replace the reading of a commit. An edit that a reading or a change is working on is set aside, that commit reads as you say, and its other commits keep their readings or go to the reader. An unread commit reads as you say when it comes up, and a landed edit runs again with your reading as its direction. A reading that makes a landed edit upstream runs nothing, and the answer names the change whose {} brings its lines back.",
            calls::Undo::NAME
        );
    }
}

impl Describe for calls::Step {
    fn describe(_role: Role, _arms_feed: &CrateWords, into: &mut String) {
        let _ = write!(
            into,
            "For a host started in mode in_session: say what to do next. When no change runs, it reads what was committed and starts the next work. It returns a task to do in its workspace, a wait while the host runs the checks on the tip, what holds the work, or settled. It also lists the events raised since the last {} and the events still open.",
            calls::Step::NAME
        );
    }
}

impl Describe for calls::Check {
    fn describe(role: Role, _arms_feed: &CrateWords, into: &mut String) {
        let _ = if role.is_worker() {
            into.write_str(
                "Run a check listed in your brief (`compile`, `test` with optional `target` args, `doc`, `verify`, `cargo_dep_<id>`, or a declared check), or the host's `design` check of your workspace. Checks run in a staged checkout with the job's check wrapper and environment (including projecting skeleton copies for `skeleton` tasks and silencing lints on in-progress `todo!()` stubs), so build, test, verify, and lint through this tool. The result is advice. It settles nothing.",
            )
        } else if role.orchestrates() {
            write!(
                into,
                "Run a check on a bound worker's worktree when `worker` is passed (`compile`, `test` with optional `target` args, `doc`, `verify`, `cargo_dep_<id>`, a declared check, or `design`), blocking until the result returns, or until the check takes longer than it should. Without `worker`, checks the job's checkout as it stands (committed or not), by a name {} shows, or from a project below the checkout's top the design check of that project's design, unless the call names the job. The result is advice. It settles nothing.",
                calls::Status::NAME
            )
        } else {
            write!(
                into,
                "Run one of the project's declared checks, such as build or test, or the host's design check with a scope, a folder or a node, each by the name {} shows. It answers when the check ends, or says so when it takes longer than it should. A session that started its host in mode in_session, with a task under way checks that task's workspace. Otherwise it checks the job's worktree as it stands, committed or not, in the worktree's check checkout under the check wrapper. From a session in a project below the worktree's top, it runs only the design check, on that project's design, unless the call names the job. The result is advice.",
                calls::Status::NAME
            )
        };
    }
}

impl Describe for calls::Ties {
    fn describe(_: Role, _: &CrateWords, into: &mut String) {
        into.push_str("Use preflight=true with your final draft edits or alone before submit. A layer refusal keeps valid staged links. Use pending=true to find outstanding work, unbound items, tests, nodes and statements. Copy snapshot to confirm suggestions [I1], bind items to nodes {I2:[N1,N2]}, or claim tests [{test:T1, exercises:[S1,S2], tag:decision, why:...}]. Refresh after editing. Inspect the saved draft with {}. Use files and nodes for focused lookups. Stage other links in put using crate-relative paths for code and repository paths for adapter tests. Addition batches can save good links and report corrections. Use forget for pending changes and remove for standing links. The host writes all rows.");
    }
}

impl Describe for calls::Submit {
    fn describe(role: Role, _arms_feed: &CrateWords, into: &mut String) {
        let _ = if role.is_worker() {
            write!(
                into,
                "Submit your workspace once the task is finished. The host holds the result, and the feed says whether it holds: what the layer finds in it comes back as advice and lands as findings. A result that leaves a file the host must read unreadable does not land and stays in your workspace. Stage ties with the ties tool first. A result that changes a file when your task writes none comes back on the feed. Correct it and call {} again.",
                calls::Submit::NAME
            )
        } else if role.orchestrates() {
            write!(
                into,
                "Submit a bound worker's workspace once its task is finished (pass `worker` when more than one worker is active). Stage ties with the ties tool first. The host judges the result and delivers the verdict on the orchestrator's next `{}`. If sent back, fix the refusals and call `{}` again.",
                calls::Poll::NAME,
                calls::Submit::NAME
            )
        } else {
            write!(
                into,
                "For a host started in mode in_session: submit the workspace of the task under way, once the task is finished. The host holds the result, and the next {} says whether it holds: what the layer finds in it comes back as advice and lands as findings. A result that leaves a file the host must read unreadable does not land, so fix the file and {} again. Stage links with the ties tool before calling {}.",
                calls::Step::NAME,
                calls::Submit::NAME,
                calls::Submit::NAME
            )
        };
    }
}

impl Describe for calls::Reading {
    fn describe(role: Role, _arms_feed: &CrateWords, into: &mut String) {
        let _ = if role.is_worker() {
            write!(
                into,
                "Return your reading of the edit. The feed says whether it is taken, which ends your task; fix a refused one and call {} again.",
                calls::Reading::NAME
            )
        } else if role.orchestrates() {
            write!(
                into,
                "Return a bound reader's reading of the edit (pass `worker` when more than one worker is active), then return control to the orchestrator. Its verdict arrives on the next `{}` and ends the reader's task; fix a refused one and call `{}` again.",
                calls::Poll::NAME,
                calls::Reading::NAME
            )
        } else {
            write!(
                into,
                "For a host started in mode in_session: return the reading of the edit that the {}'s reading task asks for. A later {} says whether it is taken, which ends that task; fix a refused one and call {} again.",
                calls::Step::NAME,
                calls::Step::NAME,
                calls::Reading::NAME
            )
        };
        into.push_str(" A newer reading takes the place of one still being judged.");
    }
}

impl Describe for calls::Finding {
    fn describe(role: Role, _arms_feed: &CrateWords, into: &mut String) {
        let _ = if role.is_worker() {
            into.write_str(
                "If check supplied a diagnostic for a file owned elsewhere, give just evidence and text. Otherwise report something the change cannot do or that disagrees, then go on with your task. It is saved at once as one row of the open findings, and the host commits the row after the change ends, however it ends. A repeat of its node and kind updates the row until that commit, and after it the written row stands. With closes, it closes a row your brief lists instead, when the change lands. What it comes to arrives on the feed.",
            )
        } else if role.orchestrates() {
            into.write_str(
                "Report a finding for a bound worker (pass `worker` when more than one worker is active). If check supplied a diagnostic for a file owned elsewhere, give just evidence and text. Otherwise report something the change cannot do or that disagrees, then go on with your task. It is saved at once as one row of the open findings, and the host commits the row after the change ends. With closes, it closes a row the brief lists when the change lands.",
            )
        } else {
            into.write_str(
                "For a host started in mode in_session: report something the change of the task under way cannot do or that disagrees. It is saved at once as one row of the open findings, and the host commits the row after the change ends, however it ends. A repeat of its node and kind joins the row. With closes, it closes a row the task's brief lists instead, when the change lands.",
            )
        };
        into.push_str(" For concrete edit needed, give the primary node or file in node and all additional repository file paths in targets. With a dot, list all files in targets. Paths mentioned in prose do not route work. To close a finding, send only closes and text.");
    }
}

/// Renders a JSON value pretty-printed into `into`.
fn push_json(value: &impl serde::Serialize, into: &mut String) {
    match Json(value).pretty() {
        Ok(text) => into.push_str(&text),
        Err(err) => {
            let _ = write!(into, "could not format reply: {err}");
        }
    }
}

/// Renders what the engine tells a worker: a verdict opens with the hand-back it judges and what it came to, so a line cut short still says which submit it is.
fn push_tell(tell: &Tell, role: Role, into: &mut String) {
    let brief_has_full = !role.serves_in_session();
    let _ = match tell {
        Tell::Judged { of, verdict } => {
            match verdict {
                Verdict::Holds { advice } => {
                    let _ = write!(into, "Submit {of} accepted; the task is done.");
                    if !advice.is_empty() {
                        into.push_str(" Advice:");
                    }
                    for row in advice {
                        let _ = write!(into, "\n- {}", Plainly(row.text()));
                    }
                }
                Verdict::SentBack { refused } => {
                    let start = into.len();
                    let _ = write!(
                        into,
                        "Submit {of} sent back; fix {} and submit again:",
                        plural(refused.len(), "refusal")
                    );
                    push_bounded_refusals(refused, start, brief_has_full, into);
                }
                Verdict::Stuck { refused } => {
                    let start = into.len();
                    let _ = write!(into, "Submit {of} stuck:");
                    push_bounded_refusals(refused, start, false, into);
                }
            }
            Ok(())
        }
        Tell::Reported(ReportedFinding { of: None, outcome }) => {
            write!(into, "{}", Plainly(outcome))
        }
        Tell::Reported(ReportedFinding {
            of: Some(of),
            outcome: ReportOutcome::Refused(why),
        }) => write!(into, "Finding {of} refused: {}.", Plainly(why)),
        Tell::Reported(ReportedFinding {
            of: Some(of),
            outcome: ReportOutcome::Opened(id),
        }) => write!(
            into,
            "Finding {of} saved as `{id}`. It opens when the change lands."
        ),
        Tell::Reported(ReportedFinding {
            of: Some(of),
            outcome,
        }) => {
            let said = Plainly(outcome).to_string();
            match said.strip_prefix("Noted: ") {
                Some(rest) => write!(into, "Finding {of} noted: {rest}"),
                None => write!(into, "Finding {of}: {said}"),
            }
        }
        Tell::Refused(RefusedReading { of, why }) => {
            let of = of.map_or_default(|of| format!(" {of}"));
            write!(
                into,
                "Reading{of} refused: {}. If it is your newest, fix it and call {} again.",
                Plainly(why),
                calls::Reading::NAME
            )
        }
        Tell::GoOn => write!(
            into,
            "A person let the edit give way. Continue with your task."
        ),
        Tell::Ended(why) => into.write_str(match why {
            TaskEnded::Done => "Task accepted.",
            TaskEnded::SetAside => "Change set aside.",
            TaskEnded::Dropped => "Change dropped.",
            TaskEnded::LandsAccepted => "Change ended; what it accepted lands.",
            TaskEnded::Finished => "Job finished.",
        }),
    };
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
    let mut used_chars = into[tell_start..].chars().count();
    let total = items.len();
    let mut shown = 0;
    let mut condensed_any = false;
    for (idx, item) in items.iter().enumerate() {
        let text = Plainly(item).to_string();
        let entry_chars = 3 + text.chars().count();
        let has_more = idx + 1 < total;
        let limit = if has_more {
            FEED_TELL_MAX_CHARS.saturating_sub(FEED_FOOTER_RESERVE)
        } else {
            FEED_TELL_MAX_CHARS
        };
        if used_chars + entry_chars <= limit {
            let _ = write!(into, "\n- {text}");
            used_chars += entry_chars;
            shown += 1;
            continue;
        }
        if shown == 0 {
            let max_item = FEED_TELL_MAX_CHARS
                .saturating_sub(FEED_FOOTER_RESERVE)
                .saturating_sub(used_chars + 3);
            let condensed = condense_feed_refusal(&text, max_item);
            let _ = write!(into, "\n- {condensed}");
            shown = 1;
            condensed_any = true;
        }
        break;
    }
    let omitted = total.saturating_sub(shown);
    if omitted > 0 {
        let noun = if omitted == 1 { "refusal" } else { "refusals" };
        if brief_has_full {
            let _ = write!(
                into,
                "\n(+{omitted} more {noun}; call `{}` to read all {total} refusals in full.)",
                calls::Brief::NAME
            );
        } else {
            let _ = write!(into, "\n(+{omitted} more {noun}.)");
        }
    } else if condensed_any && brief_has_full {
        let _ = write!(
            into,
            "\n(Call `{}` to read the full refusal text.)",
            calls::Brief::NAME
        );
    }
}

/// Condenses a single refusal item to at most `max_chars` Unicode scalar values, preserving
/// trailing verification guidance when present.
fn condense_feed_refusal(text: &str, max_chars: usize) -> String {
    const GUIDANCE: &str = ". The design decides ";
    if text.chars().count() <= max_chars {
        return text.to_owned();
    }
    if max_chars <= 3 {
        return text.chars().take(max_chars).collect();
    }
    if max_chars < 80 {
        let cut = text
            .char_indices()
            .nth(max_chars - 3)
            .map_or(text.len(), |(idx, _)| idx);
        return format!("{}...", text[..cut].trim_end());
    }
    if let Some(pos) = text.rfind(GUIDANCE) {
        let tail = &text[pos..];
        let tail_chars = tail.chars().count();
        if tail_chars + 40 < max_chars {
            let head_budget = max_chars - tail_chars - 4;
            let cut = text
                .char_indices()
                .nth(head_budget)
                .map_or(pos, |(idx, _)| idx.min(pos));
            let head = trim_prefix_ws(&text[..cut]);
            return format!("{head} ...{tail}");
        }
    }
    let sep = " ... ";
    let body = max_chars - sep.chars().count();
    let tail_budget = (body / 3).min(420);
    let head_budget = body - tail_budget;
    let total = text.chars().count();
    let head_cut = text
        .char_indices()
        .nth(head_budget)
        .map_or(text.len(), |(idx, _)| idx);
    let tail_start = text
        .char_indices()
        .nth(total - tail_budget)
        .map_or(text.len(), |(idx, _)| idx);
    format!(
        "{}{sep}{}",
        trim_prefix_ws(&text[..head_cut]),
        trim_suffix_ws(&text[tail_start..])
    )
}

fn trim_prefix_ws(slice: &str) -> &str {
    match slice.rfind(char::is_whitespace) {
        Some(ws) if ws > slice.len() / 2 => slice[..ws].trim_end(),
        _ => slice.trim_end(),
    }
}

fn trim_suffix_ws(slice: &str) -> &str {
    match slice.find(char::is_whitespace) {
        Some(ws) if ws < slice.len() / 2 => slice[ws..].trim_start(),
        _ => slice.trim_start(),
    }
}

/// `count` of `noun`, in its plural when it is not one.
fn plural(count: usize, noun: &str) -> String {
    if count == 1 {
        format!("1 {noun}")
    } else {
        format!("{count} {noun}s")
    }
}

/// Renders the unreturned-task reminder for `returns` and `role`.
fn push_unreturned(returns: Returns, role: Role, into: &mut String) {
    let here = role.serves_in_session();
    let _ = match (returns, here) {
        (Returns::Result, false) => write!(
            into,
            "Your task is not submitted. Call {} with a summary when it is complete, or {} if you are stuck.",
            calls::Submit::NAME,
            calls::Ask::NAME
        ),
        (Returns::Result, true) => write!(
            into,
            "Your task is not submitted. Call {} with a summary when it is complete, or ask the user if you are stuck.",
            calls::Submit::NAME
        ),
        (Returns::Read, false) => write!(
            into,
            "Your reading is not returned. Call {} to read it, and call {} when it is complete.",
            calls::Brief::NAME,
            calls::Reading::NAME
        ),
        (Returns::Read, true) => write!(
            into,
            "Your reading is not returned. Call {} when it is complete, or ask the user if you are stuck.",
            calls::Reading::NAME
        ),
        (Returns::Review, _) => write!(
            into,
            "Your review has not ended. Call {} when it is complete.",
            calls::Reviewed::NAME
        ),
    };
}

/// Renders why the hand-in call of `returns` was refused, then how to call it again.
fn push_call_refused(returns: Returns, why: &Error, role: Role, into: &mut String) {
    let call = match returns {
        Returns::Result => calls::Submit::NAME,
        Returns::Read => calls::Reading::NAME,
        Returns::Review => calls::Reviewed::NAME,
    };
    let why = match why {
        Error::Refused(refused) => Plainly(refused).to_string(),
        other => Plainly(other).to_string(),
    };
    let why = why.trim_end_matches('.');
    let _ = write!(into, "Your last call of {call} was refused: {why}. ");
    push_unreturned(returns, role, into);
}

/// Renders a `CheckReply`: for the worker feed (`feed == true`) or when a failing check's raw
/// excerpt was cut by byte size, uses the structured summary; otherwise keeps the excerpt verbatim.
fn push_check(reply: &CheckReply, feed: bool, into: &mut String) {
    match reply {
        CheckReply::Ran { run, result } => {
            if let Some(run) = run {
                let _ = write!(into, "run {run} ");
            }
            let _ = write!(into, "{}: {}", result.check(), result.what_happened());
            let body = if feed || (!result.outcome().passed() && result.is_excerpt_cut()) {
                result.summary()
            } else {
                Plainly(&result.clone().cut().excerpt()).to_string()
            };
            if !body.is_empty() {
                let _ = write!(into, "\n{body}");
            }
            if feed && result.diagnostics().next().is_some() {
                into.push_str("\nCall ties with pending=true for finding evidence.");
                return;
            }
            for (index, (evidence, path)) in result.diagnostics().enumerate() {
                if index == 0 {
                    into.push_str("\nFor a defect owned elsewhere call finding with only evidence and text explaining the required edit. The host rechecks these at settle.");
                }
                let _ = write!(into, "\n{path} evidence {evidence}");
            }
        }
        CheckReply::Queued(status) => {
            let _ = write!(
                into,
                "Check {} is queued. End your turn. The feed wakes you with its result.",
                status.check()
            );
        }
    }
}

/// Renders a `TaskBrief` for `role` into `into`.
fn push_task_brief(brief: &TaskBrief, role: Role, into: &mut String) {
    let here = role.serves_in_session();
    match brief.returns {
        Returns::Result => {
            let _ = writeln!(
                into,
                "If you cannot meet an edit, call {} with kind {}, say what you tried, what you left and the constraint that stops it, and finish your task as far as you can, unless its reply says a person decides.",
                calls::Finding::NAME,
                ReportKind::UNSATISFIABLE
            );
            if here {
                let _ = writeln!(
                    into,
                    "When a question needs an answer, ask the user, and offer only choices your own task can carry out. What another layer would have to do is not a choice. Report it with {}, and go on with your task.\nWhen the task is finished, call {} with your result: a summary, the rows it states and, when you finish a person's edit, its departures.",
                    calls::Finding::NAME,
                    calls::Submit::NAME
                );
            } else {
                let _ = writeln!(
                    into,
                    "When you call {}, offer only choices your own task can carry out. What another layer would have to do is not a choice. Report it with {}, and go on with your task.\nWhen the task is finished, call {} with your result: a summary, the rows it states and, when you finish a person's edit, its departures.",
                    calls::Ask::NAME,
                    calls::Finding::NAME,
                    calls::Submit::NAME
                );
            }
        }
        Returns::Read => {
            into.push_str("This reading changes no file and runs no check.\n");
            if here {
                let _ = writeln!(
                    into,
                    "When a question needs an answer, ask the user, and offer only choices your own task can carry out. What another layer would have to do is not a choice.\nWhen the reading is finished, call {} with what the edit means.",
                    calls::Reading::NAME
                );
            } else {
                let _ = writeln!(
                    into,
                    "When the reading is finished, call {} with what the edit means.",
                    calls::Reading::NAME
                );
            }
        }
        Returns::Review => {}
    }
    if let Some(workspace) = &brief.workspace {
        let _ = writeln!(
            into,
            "Your assigned worktree is {}. Use file tools there for granted paths. No worktree setup is needed.",
            workspace.display()
        );
    }
    if brief.reset {
        into.push_str(
            "Your workspace was reset to this task's input, so files of an earlier task are gone.\n",
        );
    }
    if brief.kept {
        into.push_str(
            "Your workspace holds the edits a previous worker made on this task, so go on from them.\n",
        );
    }
    if brief.design {
        let _ = writeln!(
            into,
            "This task works on the design, so you may call {}.",
            calls::Design::NAME
        );
    }
    let _ = write!(into, "\n{}", brief.task);
    if !brief.questions.is_empty() {
        into.push_str("\nQuestions asked on this task:\n");
        for asked in &brief.questions {
            let _ = writeln!(into, "{}: {}", asked.id, asked.question);
            let _ = match &asked.answer {
                Some(answer) => writeln!(into, "Answer: {answer}"),
                None => writeln!(
                    into,
                    "Not answered yet. The answer reaches you when it comes."
                ),
            };
        }
    }
}

/// Holistic review standard included in manual review briefs.
const HOLISTIC_REVIEW_STANDARD: &str = "\nHolistic Review Standard (oversight against the Pass 1 engineering bar):\n\
- Spec-to-Rust fidelity: verify behavior matches the `.fair` specification, including places where Rust runtime semantics (numeric bounds, error classification, ordering, boundary inputs, invariants) can diverge from mathematical `.fair` specs.\n\
- Algorithmic and resource soundness: check for avoidable super-linear paths, redundant work inside loops, and unnecessary full-structure copies where indexed lookups, streaming, or borrowed views fit.\n\
- Encapsulation and workspace reuse: check that internal state stays encapsulated behind narrow seams, modules stay cohesive with zero dead helpers or `#[allow]` attributes, and the crate reuses listed upstream workspace derives, macros, traits, and helpers instead of reimplementing them.\n\
- Verification honesty: verify tests exercise real public behavior and edge cases rather than tautologies, trivial derives, or broken expectations.\n";

/// Renders a `ReviewBrief` into `into`.
fn push_review_brief(brief: &ReviewBrief, into: &mut String) {
    let what = brief.running.map_or_else(String::new, |change| {
        format!(
            " while change {change} runs, read as the change's accepted results on top of its parent"
        )
    });
    if !brief.mismatches.is_empty() {
        push_mismatches(brief, into);
        push_range(brief, into);
        push_design(&brief.design, into);
        return;
    }
    let _ = writeln!(
        into,
        "You review the work of a fairbanks job{what}. This review covers {}..{}, and the job forked at {}.",
        brief.from.id(),
        brief.to.id(),
        brief.fork.id()
    );
    let _ = writeln!(
        into,
        "Judge whether the work does what the commit messages and decisions intend. Check that code reuses imported shared types and helpers instead of adding parallel local duplicates. Judge against formal `.fair` declarations: if code contradicts a formal type, op signature, or rule, report a disagreement on the `.fair` node. {} Report each disagreement with {}. Close any stale open finding listed below by passing its key in {}. End your review with {}, even when you found nothing.",
        Plainly(&fair_agent::GitAllowed),
        calls::Finding::NAME,
        calls::Reviewed::NAME,
        calls::Reviewed::NAME
    );
    into.push_str(HOLISTIC_REVIEW_STANDARD);
    push_range(brief, into);
    push_open_findings(&brief.rows, into);
    push_design(&brief.design, into);
}

/// What a review of mismatches is asked, and each of them.
fn push_mismatches(brief: &ReviewBrief, into: &mut String) {
    let _ = writeln!(
        into,
        "The checks of a fairbanks job at {} saw the code take steps that its design does not have. The code, what recorded its steps or the design may be wrong. Find out which, for each mismatch below. The job forked at {}.",
        brief.to.id(),
        brief.fork.id()
    );
    let _ = writeln!(
        into,
        "Each mismatch names the program that recorded the step, with the line of its recording, then the step. Read the machine in the design, the code that takes the step, and that program, and run the program again when it tells you more. {} Change no file.",
        Plainly(&fair_agent::GitAllowed)
    );
    let _ = writeln!(
        into,
        "End with {}, whose `mismatches` answers each one by its id:\n- `rewrite`, when the recording or the code is wrong: the files that are wrong, and why. The task that writes them again reads your why.\n- `design`, when the code is right: the edit of the design you propose, and why. A person decides on it.\n- `unknown`, when you cannot tell: what speaks for each side. A person decides.\n\nMismatches:",
        calls::Reviewed::NAME
    );
    for (id, what) in &brief.mismatches {
        let _ = writeln!(into, "- {id}: {what}");
    }
}

/// The files, commit messages and decisions of a review's range.
fn push_range(brief: &ReviewBrief, into: &mut String) {
    push_changed(&brief.changed, into);
    if !brief.messages.is_empty() {
        into.push_str("\nCommit messages:\n");
        for message in &brief.messages {
            let _ = writeln!(into, "---\n{message}");
        }
    }
    if !brief.decisions.is_empty() {
        into.push_str("\nDecisions and settles:\n");
        for event in &brief.decisions {
            let _ = writeln!(into, "{}", Plainly(event));
        }
    }
}

/// The files a brief's range changed.
fn push_changed(changed: &[Stat], into: &mut String) {
    if !changed.is_empty() {
        into.push_str("\nChanged files:\n");
        for stat in changed {
            let added = stat.added.map_or_else(|| "-".to_owned(), |n| n.to_string());
            let removed = stat
                .removed
                .map_or_else(|| "-".to_owned(), |n| n.to_string());
            let _ = writeln!(into, "+{added} -{removed} {}", stat.path.as_str());
        }
    }
}

/// The open rows a reviewer reads.
fn push_open_findings(rows: &[Row], into: &mut String) {
    if !rows.is_empty() {
        into.push_str("\nOpen findings:\n");
        for row in rows {
            let _ = writeln!(
                into,
                "- key `{}` ({}): {}",
                row.id(),
                row.kind(),
                Plainly(row.text())
            );
            if let Some(targets) = row.targets() {
                for path in targets {
                    let _ = writeln!(into, "  Additional file `{path}`");
                }
            }
        }
    }
}

/// How a reviewer's range changes the design.
fn push_design(design: &FindingWords, into: &mut String) {
    let design = Plainly(design).to_string();
    if !design.is_empty() {
        let _ = write!(into, "\nDesign changes:\n{design}");
    }
}

/// Renders a `Brief` for `role` into `into`.
fn push_brief(brief: &Brief, role: Role, into: &mut String) {
    match brief {
        Brief::Task(task) => push_task_brief(task, role, into),
        Brief::Review(review) => push_review_brief(review, into),
    }
}

/// Renders a `Finished` reply into `into`.
fn push_finished(finished: &Finished, into: &mut String) {
    let mut parts: Vec<String> = Vec::new();
    if let Some(design) = &finished.design {
        parts.push(Plainly(design).to_string());
    }
    if let Some(change) = finished.dropped {
        parts.push(format!("Dropped {change}."));
    }
    parts.push(format!("Retired {} workers.", finished.retired.len()));
    into.push_str(&parts.join(" "));
}

/// Renders a `StepReply` for `role` into `into`.
fn push_step(reply: &StepReply, role: Role, into: &mut String) {
    if !reply.events.is_empty() {
        into.push_str("New events:\n");
        for event in &reply.events {
            let _ = writeln!(into, "{}", Plainly(event));
        }
        into.push('\n');
    }
    if !reply.told.is_empty() {
        into.push_str("Told of your task:\n");
        for told in &reply.told {
            told.render(role, into);
            into.push('\n');
        }
        into.push('\n');
    }
    match &reply.next {
        NextStep::Task {
            task,
            workspace,
            brief,
        } => {
            let label = task.map_or_else(|| "reading".to_owned(), |id| id.to_string());
            let _ = write!(
                into,
                "Task {label}. Do it yourself in the workspace {}, and read and edit files only there.\n\n",
                workspace.display()
            );
            push_brief(brief, Role::Serves, into);
        }
        NextStep::Stands { stands, asked } => {
            let _ = write!(into, "{}", Plainly(stands));
            if let Some(event) = asked {
                let _ = write!(into, " (waiting on {event})");
            }
            let _ = writeln!(into, ". Call {} again when ready.", calls::Step::NAME);
        }
    }
    if !reply.open.is_empty() && !matches!(reply.next, NextStep::Task { .. }) {
        into.push_str("\nOpen events: ");
        for (at, event) in reply.open.iter().enumerate() {
            if at > 0 {
                into.push_str(", ");
            }
            let _ = write!(into, "{event}");
        }
        into.push('\n');
    }
}

/// Renders a `BoundReply` for `role` into `into`.
fn push_bound(bound: &BoundReply, role: Role, into: &mut String) {
    if let Some(brief) = &bound.brief {
        let _ = writeln!(
            into,
            "Bound slot {} to worker {} in worktree {}.\n",
            bound.slot,
            bound.worker.as_str(),
            bound.worktree.display()
        );
        push_brief(brief, role, into);
    } else {
        let _ = write!(
            into,
            "Bound slot {} to worker {} in worktree {}. Have worker {} call {} first.",
            bound.slot,
            bound.worker.as_str(),
            bound.worktree.display(),
            bound.worker.as_str(),
            calls::Brief::NAME
        );
    }
}

/// Closed set of worker hand-back replies rendered by [`push_worker_ack`].
#[derive(Clone, Copy)]
enum WorkerAck {
    Submit(fair_protocol::prelude::HandBack),
    Reading(fair_protocol::prelude::HandBack),
    Ask(EventId),
    Finding(Option<fair_protocol::prelude::FindingNumber>),
    Reviewed,
}

/// Renders that a finding is saved, with its number when it has one.
fn push_saved(of: Option<fair_protocol::prelude::FindingNumber>, into: &mut String) {
    let _ = match of {
        Some(of) => write!(into, "Saved for the change as finding {of}."),
        None => write!(into, "Saved for the change."),
    };
}

/// Renders worker hand-back replies (`submit`, `reading`, `ask`, `finding`, `reviewed`) for `role`.
fn push_worker_ack(ack: WorkerAck, role: Role, into: &mut String) {
    let here = role.serves_in_session();
    let orchestrates = role.orchestrates();
    match ack {
        WorkerAck::Submit(of) if here => {
            let _ = write!(
                into,
                "Submit {of} is in; its verdict follows. Call {}.",
                calls::Step::NAME
            );
        }
        WorkerAck::Submit(of) if orchestrates => {
            let _ = write!(
                into,
                "Submit {of} is in. Return control to the orchestrator to poll the verdict."
            );
        }
        WorkerAck::Submit(of) => {
            let _ = write!(
                into,
                "Submit {of} is in. End your turn with one short line of text; the verdict on submit {of} arrives on the feed, and when the feed says New task, call {} and do that task.",
                calls::Brief::NAME
            );
        }
        WorkerAck::Reading(of) if here => {
            let _ = write!(
                into,
                "Reading {of} is in; its verdict follows. Call {}.",
                calls::Step::NAME
            );
        }
        WorkerAck::Reading(of) if orchestrates => {
            let _ = write!(
                into,
                "Reading {of} is in. Return control to the orchestrator to poll the verdict."
            );
        }
        WorkerAck::Reading(of) => {
            let _ = write!(
                into,
                "Reading {of} is in. End your turn with one short line of text; the verdict on reading {of} arrives on the feed."
            );
        }
        WorkerAck::Ask(event) if orchestrates => {
            let _ = write!(
                into,
                "Asked as {event}. Return control so the orchestrator can answer and resume your turn."
            );
        }
        WorkerAck::Ask(event) => {
            let _ = write!(
                into,
                "Asked as {event}. End your turn. The answer arrives on the feed."
            );
        }
        WorkerAck::Finding(of) if here => {
            push_saved(of, into);
            let _ = write!(
                into,
                " A later {} says what it comes to. Go on with your task.",
                calls::Step::NAME
            );
        }
        WorkerAck::Finding(of) if orchestrates => {
            push_saved(of, into);
            into.push_str(" Go on with your task.");
        }
        WorkerAck::Finding(of) => {
            push_saved(of, into);
            into.push_str(" What it comes to arrives on the feed. Go on with your task.");
        }
        WorkerAck::Reviewed if orchestrates => {
            into.push_str("Your review has ended. Return control to the orchestrator.");
        }
        WorkerAck::Reviewed => {
            into.push_str("Your review has ended. End your turn with one short line of text.");
        }
    }
}

impl Renders for Answered {
    fn render(&self, role: Role, into: &mut String) {
        match self {
            Answered::Status(status) => push_json(status, into),
            Answered::Events(events) if events.is_empty() => into.push_str("No events."),
            Answered::Events(events) => push_json(events, into),
            Answered::Show(details) => push_json(details, into),
            Answered::Answer(()) => into.push_str("Answered."),
            Answered::Decide(()) => into.push_str("Decided."),
            Answered::RunCarry(Ran::Began(change)) => {
                let _ = write!(into, "Began {change}.");
            }
            Answered::RunCarry(Ran::Waits) => {
                into.push_str("Run queued; waiting on commits or pass.");
            }
            Answered::Undo(()) => into.push_str("Reverted."),
            Answered::Cancel(said) | Answered::Extend(said) | Answered::Override(said) => {
                if said.is_empty() {
                    into.push_str("Done.");
                } else {
                    for (at, item) in said.iter().enumerate() {
                        if at > 0 {
                            into.push('\n');
                        }
                        let _ = write!(into, "{}", Plainly(item));
                    }
                }
            }
            Answered::Commit(commit) => {
                let _ = write!(into, "Committed {commit}.");
            }
            Answered::Review(reply) => push_json(reply, into),
            Answered::Pause(()) => {
                let _ = write!(
                    into,
                    "Paused. New changes and the running change's tasks wait until {}.",
                    calls::Resume::NAME
                );
            }
            Answered::Resume(()) => into.push_str("Resumed."),
            Answered::Finish(finished) => push_finished(finished, into),
            Answered::Step(step) => push_step(step, role, into),
            Answered::Poll(reply) => push_json(reply, into),
            Answered::Bind(bound) => push_bound(bound, role, into),
            Answered::Unbind(()) => into.push_str("Unbound worker."),
            Answered::Brief(brief) => push_brief(brief, role, into),
            Answered::Check(reply) => push_check(reply, false, into),
            Answered::Ties(report) => into.push_str(report),
            Answered::Submit(of) => push_worker_ack(WorkerAck::Submit(*of), role, into),
            Answered::Reading(of) => push_worker_ack(WorkerAck::Reading(*of), role, into),
            Answered::Ask(event) => push_worker_ack(WorkerAck::Ask(*event), role, into),
            Answered::Finding(of) => push_worker_ack(WorkerAck::Finding(*of), role, into),
            Answered::Reviewed(()) => push_worker_ack(WorkerAck::Reviewed, role, into),
            Answered::Design(words) => {
                let _ = write!(into, "{}", Plainly(words));
            }
            Answered::Holds(_)
            | Answered::Tools(_)
            | Answered::TurnEnds(_)
            | Answered::HandInRefused(()) => {}
        }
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
    AlreadyStarted {
        /// The job.
        job: JobHash,
        /// Whether the call named deliverables other than the host's.
        other_deliverables: bool,
        /// The deliverables it works on, all where none.
        deliverables: Option<Active>,
    },
    /// The session started the host of the job at the checkout in `mode`.
    Started {
        /// The job.
        job: JobHash,
        /// Its checkout.
        root: PathBuf,
        /// The mode the host runs in.
        mode: HostMode,
        /// The deliverables it works on, all where none.
        deliverables: Option<Active>,
    },
    /// The configured orchestrator started the host of the job at the checkout, and this session joined it as a client.
    Orchestrated {
        /// The job.
        job: JobHash,
        /// Its checkout.
        root: PathBuf,
        /// Whether the call named deliverables other than the host's.
        other_deliverables: bool,
        /// The deliverables it works on, all where none.
        deliverables: Option<Active>,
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
        /// Whether the call named deliverables other than the host's.
        other_deliverables: bool,
        /// The deliverables it works on, all where none.
        deliverables: Option<Active>,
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
    #[expect(
        clippy::too_many_lines,
        reason = "one arm for each thing the server says"
    )]
    fn render(&self, _role: Role, into: &mut String) {
        let (jobs, start, finish) = (calls::Jobs::NAME, calls::Start::NAME, calls::Finish::NAME);
        let _ = match self {
            ServerTold::Jobs(list) => {
                push_json(list, into);
                Ok(())
            }
            ServerTold::UnknownTool(name) => write!(
                into,
                "No tool is {name}. Call {jobs} to list the jobs, or {start} to start one."
            ),
            ServerTold::NotStarted => write!(
                into,
                "No fairbanks host is started in this session. Call {start} first."
            ),
            ServerTold::NameOne(list) => {
                let names: Vec<String> = list.iter().map(ToString::to_string).collect();
                write!(
                    into,
                    "This session holds the hosts of jobs {}. Name one with the `job` argument.",
                    names.join(", ")
                )
            }
            ServerTold::NotHeld(job) => write!(
                into,
                "The host of job {job} is not started in this session. Call {start} with that job first."
            ),
            ServerTold::UnknownJob(job) => write!(
                into,
                "No job is {job}. Call {jobs} to list the jobs, or name a path in its checkout."
            ),
            ServerTold::NoJobs(dir) => write!(
                into,
                "No repository holds or lies directly under {}, and no session reached a job yet. Call {start} with a job's path.",
                dir.display()
            ),
            ServerTold::NoCheckout(dir) => write!(
                into,
                "{} is in no checkout. Call {jobs} to list the jobs, or name a job's path.",
                dir.display()
            ),
            ServerTold::AlreadyStarted {
                job,
                other_deliverables,
                deliverables,
            } => write!(
                into,
                "The host of job {job} is already started in this session."
            )
            .and_then(|()| push_works(*other_deliverables, deliverables.as_ref(), into)),
            ServerTold::Started {
                job,
                root,
                mode,
                deliverables,
            } => push_started(*job, root, *mode, into)
                .and_then(|()| push_limited(deliverables.as_ref(), into)),
            ServerTold::Orchestrated {
                job,
                root,
                other_deliverables,
                deliverables,
            } => push_orchestrated(
                (*job, root),
                *other_deliverables,
                deliverables.as_ref(),
                into,
            ),
            ServerTold::OrchestratorRan(end) => push_orchestrator_ran(end, into),
            ServerTold::OrchestratorUnanswered => write!(
                into,
                "The configured orchestrator exited cleanly, but no host answered on the job socket."
            ),
            ServerTold::Joined {
                job,
                root,
                asked_mismatch,
                other_deliverables,
                deliverables,
            } => {
                let warns = (asked_mismatch.is_some(), *other_deliverables);
                push_joined((*job, root), warns, deliverables.as_ref(), into)
            }
            ServerTold::StartBusy => write!(
                into,
                "Another session is starting or stopping the host, so it did not answer. Call {start} again."
            ),
            ServerTold::Finished(job, finished) => {
                let _ = write!(into, "Job {job}: ");
                push_finished(finished, into);
                Ok(())
            }
            ServerTold::FinishRestarting(job) => write!(
                into,
                "The host of job {job} is restarting on a new build. Call {finish} again."
            ),
            ServerTold::FinishNoHost(job) => write!(
                into,
                "No host runs for job {job}. Call {start} with that job, then {finish}."
            ),
            ServerTold::FinishBusy => write!(
                into,
                "Another session is starting or stopping the host. Call {finish} again."
            ),
        };
    }
}

/// Renders [`ServerTold::OrchestratorRan`] with a bounded output excerpt.
fn push_orchestrator_ran(end: &fair_os::End, into: &mut String) -> std::fmt::Result {
    let detail = end.printed().excerpt(2048, 2048).to_string();
    if detail.is_empty() {
        write!(
            into,
            "The configured orchestrator did not start the host: it {}.",
            end.by()
        )
    } else {
        write!(
            into,
            "The configured orchestrator did not start the host: it {}.\n{detail}",
            end.by()
        )
    }
}

/// Renders [`ServerTold::Orchestrated`] into `into`.
fn push_orchestrated(
    (job, root): (JobHash, &std::path::Path),
    other_deliverables: bool,
    deliverables: Option<&Active>,
    into: &mut String,
) -> std::fmt::Result {
    write!(
        into,
        "Started the host of job {job} at {} through the configured orchestrator. This session joined it as a client.",
        root.display()
    )?;
    push_works(other_deliverables, deliverables, into)
}

/// Renders [`ServerTold::Joined`] into `into`, warning where the host runs another way, or works on other deliverables, than the call asks.
fn push_joined(
    (job, root): (JobHash, &std::path::Path),
    (other_mode, other_deliverables): (bool, bool),
    deliverables: Option<&Active>,
    into: &mut String,
) -> std::fmt::Result {
    let how = if other_mode {
        " The host runs its tasks as that session started it, whatever mode this call asks."
    } else {
        ""
    };
    write!(
        into,
        "Another session already serves the host of job {job} at {}. This session joined it as a client.{how}",
        root.display()
    )?;
    push_works(other_deliverables, deliverables, into)
}

/// Says into `into` what a host another start chose works on: a warning where the call named other deliverables, else those it is limited to.
fn push_works(other: bool, deliverables: Option<&Active>, into: &mut String) -> std::fmt::Result {
    if !other {
        return push_limited(deliverables, into);
    }
    let works = Active::said(deliverables);
    write!(
        into,
        " The host works on {works}, whatever deliverables this call names."
    )
}

/// Names into `into` the deliverables a host works on, where it works on some alone.
fn push_limited(active: Option<&Active>, into: &mut String) -> std::fmt::Result {
    active.map_or(Ok(()), |active| {
        write!(into, " It works on the deliverables {active} alone.")
    })
}

/// Renders [`ServerTold::Started`] into `into`.
fn push_started(
    job: JobHash,
    root: &std::path::Path,
    mode: HostMode,
    into: &mut String,
) -> std::fmt::Result {
    let root = root.display();
    match mode {
        HostMode::InSession => write!(
            into,
            "Started the host of job {job} at {root}. This session does its tasks one at a time. Call {}.",
            calls::Step::NAME
        ),
        HostMode::External => write!(
            into,
            "Started the host of job {job} at {root} in external mode. Call {} to see open work slots.",
            calls::Poll::NAME
        ),
        HostMode::Background => write!(into, "Started the host of job {job} at {root}."),
    }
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
        into.push_str(match self {
            Unserved::NoHost => "No fairbanks host is running for this project. End your turn.",
            Unserved::Unrecorded => {
                "No fairbanks job has recorded this session yet. End your turn."
            }
            Unserved::Dismissed => {
                "The fairbanks host no longer holds this session as a worker. End your turn."
            }
            Unserved::Restarting => {
                "The fairbanks host is restarting on a new build. Call this tool again."
            }
            Unserved::Parked => {
                "The fairbanks job is parked, so this worker stops until the job goes on."
            }
        });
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
        match self {
            FeedNote::HostStopped => into.push_str("the host stopped."),
            FeedNote::Dropped(after) => {
                let after = after.map_or_else(|| "its start".to_owned(), |id| id.to_string());
                let _ = write!(
                    into,
                    "the event log dropped events after {after} while this feed was away. `{}` holds what still needs a person.",
                    calls::Status::NAME
                );
            }
        }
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
        let _ = write!(into, "job {}: {}", self.job, self.line);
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
        let _ = match (self, role) {
            (HookLine::Started, Role::Works(Returns::Result)) => write!(
                into,
                "This session is a fairbanks worker. Call {} first to read your task; later tasks arrive on the feed as a line that says to call {}. Work only inside this worktree, and call {} when the task is finished. After {}, end your turn.",
                calls::Brief::NAME,
                calls::Brief::NAME,
                calls::Submit::NAME,
                calls::Submit::NAME
            ),
            (HookLine::Started, Role::Works(Returns::Read)) => write!(
                into,
                "This session is a fairbanks reader. Call {} first to read the commits to classify. Change no file and run no check, and call {} when the reading is finished. After {}, end your turn.",
                calls::Brief::NAME,
                calls::Reading::NAME,
                calls::Reading::NAME
            ),
            (HookLine::Started, Role::Works(Returns::Review)) => write!(
                into,
                "This session is a fairbanks reviewer. Call {} first to read the review range and inputs, report disagreements with {}, and end with {}.",
                calls::Brief::NAME,
                calls::Finding::NAME,
                calls::Reviewed::NAME
            ),
            (HookLine::Started, Role::Supervises) => {
                push_supervisor_start(into);
                Ok(())
            }
            (HookLine::Resumed, Role::Works(Returns::Result)) => {
                write!(
                    into,
                    "This worker session resumed. Call the {} tool.",
                    calls::Brief::NAME
                )
            }
            (HookLine::Resumed, Role::Works(Returns::Read)) => {
                write!(
                    into,
                    "This reader session resumed. Call the {} tool.",
                    calls::Brief::NAME
                )
            }
            (HookLine::Resumed, Role::Works(Returns::Review)) => {
                write!(
                    into,
                    "This reviewer session resumed. Call the {} tool.",
                    calls::Brief::NAME
                )
            }
            (HookLine::Resumed, Role::Supervises) => write!(
                into,
                "This job supervisor session resumed. Call {} and {} to inspect open events, resolve every supervisor-actionable event with {} or {}, and then end your turn.",
                calls::Status::NAME,
                calls::Events::NAME,
                calls::Answer::NAME,
                calls::Decide::NAME
            ),
            (_, Role::Drives | Role::Serves | Role::Orchestrates) => Ok(()),
        };
    }
}

/// Renders the job supervisor's session-start instructions into `into`.
fn push_supervisor_start(into: &mut String) {
    let start = calls::Start::NAME;
    let status = calls::Status::NAME;
    let events = calls::Events::NAME;
    let show = calls::Show::NAME;
    let answer = calls::Answer::NAME;
    let decide = calls::Decide::NAME;
    let run = calls::RunCarry::NAME;
    let undo = calls::Undo::NAME;
    let finish = calls::Finish::NAME;
    let git = Plainly(&fair_agent::GitAllowed);
    let runtime = fair_base::RuntimeDir::at_root();
    let host_stopped = rendered(&FeedNote::HostStopped, Role::Supervises);
    let _ = write!(
        into,
        "You are the job's own supervisor of this fairbanks job, a background session with no person at its keyboard. Do not read the `supervise` skill, which is for a person's interactive session. The host handles what is mechanical and keeps the event log; it launched you because events need a supervisor's decision, and there is no person acting as a backstop for routine questions, stalls, or stuck tasks. The host holds your turn until every supervisor-actionable open event is resolved.\n\n\
         Call `{start}` once to make sure this session has joined the host, then call `{status}` and `{events}` to read the open events waiting on a supervisor. Later events reach you on your feed, one line each, as `job <hash>: <id>: <summary>`. Read each event with `{show}` before you act on it. Resolve every supervisor-actionable open event below, leave other feed lines alone, then end your turn. Your session stays for later events.\n\n\
         - question: a worker asked. Read the question, the design, and the codebase (source, tests, or supporting code) until you know the answer, then call `{answer}`. Do not abandon a question for a person to answer. A worker reads files and calls its brief's tools, and is told: {git} So name no other tool or command in an answer. When the answer needs another layer to act, the worker's task cannot do it, so use `{run}` with a note after the change lands. A person's edit of code is the person's direction: never answer that the design wins over it. A question a person answered or chose `wait` on is theirs: do nothing more about it.\n\
         - settled with a failed declared check: when the fix is narrow and clear, call `{run}` with its paths and a note that holds the check's output and says to change only the fix. When a run of yours for the same failure landed and the check still fails, call `{run}` again with a stronger model in `model` (such as `opus`): only that run's change runs on it. Otherwise do nothing.\n\
         - stuck: for a check far past its usual time, read what it still runs in `{status}`, then `{decide}` `stop` for a hung check, which kills it, or leave the event open for a slow one, since it closes when the check ends. An event about a check closes too when the check stands still for another reason, and a new one says which. For a check that has yet to run, `stop` ends its wait and tells who waits on it, but not what it waits behind: when that is a check of another job, leave the event open for a person, since it closes when the check gets on. For any other stall or stuck task, choose what `{show}` lists: `wake` a stalled worker, `relaunch` a stalled worker on a new seat, `retire` an idle worker, or `retry` a stuck task with its saved edits. If it has no saved edits, its steps run again. Only a person can discard saved edits with `start_over`. When a task you relaunched or retried is stuck again the same way, relaunch or retry it with a stronger model in `model` (such as `opus`): only that change runs on it. Never choose `drop`, `land_accepted`, `revert_edit`, or `wait`.\n\
         - `blast` decision (offers `continue` and `revert_edit`): a person's edit's carry back changed the design, and its cascade waits. Choose `continue` with `{decide}` when the design nodes and the cascade's tasks it names are in proportion to the edit's lines. Only a person may choose `revert_edit`, so leave a disproportionate blast open for the person.\n\n\
         Give every `{decide}` a `why` that a person and a reviewer can read later. The host records your choices as the supervisor's and tells the person of each, so send no message. A person's word beats your choice: do not make again a choice a person made.\n\n\
         Never answer any other decision or a conflict, never reverse a choice already made, never do anything on a remote, and never call `{undo}` or `{finish}`. Call `{run}` only as these instructions say, and never do a worker's task. Never read briefs, tiles, worker transcripts, workers' worktrees, or `{runtime}`. Once your feed prints `{host_stopped}`, call no tool for the job, since a call would claim the host while the job parks."
    );
}

impl Renders for fair_protocol::Error {
    fn render(&self, _role: Role, into: &mut String) {
        let _ = write!(into, "{}", Plainly(self));
    }
}

impl Renders for Event {
    fn render(&self, _role: Role, into: &mut String) {
        let _ = write!(into, "{}", Plainly(self));
    }
}

impl Renders for Told {
    fn render(&self, role: Role, into: &mut String) {
        let here = role.serves_in_session();
        match self {
            Told::Engine(tell) => push_tell(tell, role, into),
            Told::NewTask if here => {
                let _ = write!(into, "New task: call {}.", calls::Step::NAME);
            }
            Told::NewTask => {
                let _ = write!(into, "New task: call {}.", calls::Brief::NAME);
            }
            Told::CheckEnded(reply) => push_check(reply, true, into),
            Told::Ruled(ruling) => {
                let _ = write!(into, "{}", Plainly(ruling));
            }
            Told::Unreturned(returns) => push_unreturned(*returns, role, into),
            Told::CallRefused { returns, why } => push_call_refused(*returns, why, role, into),
            Told::SupervisorOpen(events) => push_supervisor_open(events, into),
        }
    }
}

/// Renders the turn-end hold prompt telling the job supervisor which open events still wait on it.
fn push_supervisor_open(events: &[EventId], into: &mut String) {
    let ids = events
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    let (subject, pronoun, inspect) = if events.len() == 1 {
        ("event still waits", "it", "it")
    } else {
        ("events still wait", "them", "each")
    };
    let _ = write!(
        into,
        "Open {subject} on the job supervisor: {ids}. Do not end your turn leaving {pronoun} open for a person. Inspect {inspect} with `{}`, read the design and codebase until you know the answer, and resolve {inspect} with `{}` or `{}`.",
        calls::Show::NAME,
        calls::Answer::NAME,
        calls::Decide::NAME,
    );
}

impl Renders for FeedItem {
    fn render(&self, role: Role, into: &mut String) {
        match self {
            FeedItem::Raised(event) => event.render(role, into),
            FeedItem::Worker(told) => told.render(role, into),
            FeedItem::Unsaved(error) => {
                let _ = write!(into, "The host's state did not save: {}", Plainly(error));
            }
        }
    }
}
