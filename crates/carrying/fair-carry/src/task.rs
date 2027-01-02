use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use fair_base::{
    Clock, Fails as _, FindingKind, FoundPath, NodeKey, NodePath, ObjectId, PartVersion, RepoEntry,
    RepoPath, Tier, Versioned,
};
use fair_layer::engine::{LayerInUse, Made as _, Revision, StageAt, StatedUnit as _};
use fair_layer::{BriefText, ChangedFiles, DesignWork, Noted};
use fair_project::{Diff, NewMessage, ProjectError, ReadCommit, Report, Repository, Submitted};
use fair_propagate::{LayerUnit, RowUse, Work, Works, kinds};
use fair_schedule::{
    Assignment, AuditTask, Grows, Growth, Needing, NewTasks, Plan, PlanTasks, PlanTasksMut,
    RoomMade, ScheduleError, Task, TaskGraph, TaskSlot,
};
use serde::{Deserialize, Serialize};

use crate::audit::{AuditOutcome, AuditProgress};
use crate::change::{Discovery, InSlot, TaskBase};
use crate::designing;
use crate::error::Carried;
use crate::input::{Context, with_input};
use crate::kept::KeptOver;
use crate::slot::StuckOnKind;
use crate::state::{StateFoundKind, StateRead};
use crate::trees::{self, Tied, WrittenBy};
use crate::{
    CarryError, Carrying, Direction, Engine, Model, Refused, Room, Row, RowId, SeatId, Stage,
    StageKey, StateFound, TaskId, TaskWhy, TileKey,
};
use fair_run::{CheckAsk, CheckOn, CheckResult};
use fair_ties::{MergeSide, TiesEdit};

/// Where a task stands, which its part of the state holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskState {
    /// It waits on the tasks it depends on, or its turn.
    Waiting,
    /// Its steps ran, and it waits for a seat.
    NeedsSeat {
        /// The commit its steps left.
        current: ReadCommit,
        /// It holds a previous worker's kept edits.
        kept: bool,
    },
    /// It runs on a seat.
    Working {
        /// The seat.
        seat: SeatId,
        /// The commit it started from.
        current: ReadCommit,
        /// It holds a previous worker's kept edits.
        kept: bool,
    },
    /// Its transforms settled it, and their result waits to be judged as a worker's would be.
    Settled {
        /// The commit its transforms left.
        current: ReadCommit,
    },
    /// Its worker on `seat` handed back its result, which waits in the state to be judged.
    Handed {
        /// The seat.
        seat: SeatId,
        /// The commit it started from.
        current: ReadCommit,
        /// It holds a previous worker's kept edits.
        kept: bool,
    },
    /// Its result is in the change, or it had no question, so the land counts its units carried.
    Accepted,
    /// A person chose to land what its change accepted before this task closed, so the land leaves its units owed; or it is work on the design that got stuck, which leaves the design as it was.
    Unfinished,
    /// It waits on a person's choice, for this reason.
    Stuck(crate::StuckOn),
}

impl TaskState {
    /// Whether a failure a person decides can stick it: neither closed nor stuck already.
    #[must_use]
    pub(crate) fn can_stick(&self) -> bool {
        !self.closed() && !matches!(self, TaskState::Stuck(_))
    }

    /// Whether nothing of it changes again in its change, which lands once every task is closed.
    #[must_use]
    pub(crate) fn closed(&self) -> bool {
        match self {
            TaskState::Accepted | TaskState::Unfinished => true,
            TaskState::Waiting
            | TaskState::NeedsSeat { .. }
            | TaskState::Working { .. }
            | TaskState::Settled { .. }
            | TaskState::Handed { .. }
            | TaskState::Stuck(_) => false,
        }
    }

    /// This task's coarse lifecycle slot for the schedule's [`TaskGraph`].
    fn slot(&self) -> TaskSlot {
        match self {
            TaskState::Waiting => TaskSlot::Waiting,
            TaskState::Accepted | TaskState::Unfinished => TaskSlot::Closed,
            TaskState::NeedsSeat { .. }
            | TaskState::Working { .. }
            | TaskState::Settled { .. }
            | TaskState::Handed { .. }
            | TaskState::Stuck(_) => TaskSlot::Active,
        }
    }

    /// Whether the task itself is accepted, so its result stands to land if its change's land is not dropped.
    pub(crate) fn carries(&self) -> bool {
        match self {
            TaskState::Accepted => true,
            TaskState::Unfinished
            | TaskState::Waiting
            | TaskState::NeedsSeat { .. }
            | TaskState::Working { .. }
            | TaskState::Settled { .. }
            | TaskState::Handed { .. }
            | TaskState::Stuck(_) => false,
        }
    }

    /// The commit it works from, when it has one.
    pub(crate) fn current(&self) -> Option<&ReadCommit> {
        match self {
            TaskState::NeedsSeat { current, .. }
            | TaskState::Working { current, .. }
            | TaskState::Settled { current }
            | TaskState::Handed { current, .. } => Some(current),
            TaskState::Waiting
            | TaskState::Accepted
            | TaskState::Unfinished
            | TaskState::Stuck(_) => None,
        }
    }

    /// The seat its worker holds, while it has one.
    pub(crate) fn seat(&self) -> Option<SeatId> {
        match self {
            TaskState::Working { seat, .. } | TaskState::Handed { seat, .. } => Some(*seat),
            TaskState::Waiting
            | TaskState::NeedsSeat { .. }
            | TaskState::Settled { .. }
            | TaskState::Accepted
            | TaskState::Unfinished
            | TaskState::Stuck(_) => None,
        }
    }
}

/// Persisted check/verify outcome recorded on an accepted task for downstream transform hints.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum StoredVerifyOutcome {
    /// Structured check outcome with name, pass flag, and summary.
    Structured {
        check: String,
        passed: bool,
        summary: String,
    },
    /// Legacy pre-structured single-line check outcome (`"<check>: <outcome>"`).
    Legacy(String),
}

impl StoredVerifyOutcome {
    /// Converts this stored outcome into a typed [`fair_layer::UpstreamCheck`] tagged with `layer`.
    pub(crate) fn to_upstream_check(
        &self,
        layer: fair_lang::LayerName,
    ) -> fair_layer::UpstreamCheck {
        match self {
            StoredVerifyOutcome::Structured {
                check,
                passed,
                summary,
            } => fair_layer::UpstreamCheck {
                layer,
                check: check.clone(),
                passed: *passed,
                summary: summary.clone(),
            },
            StoredVerifyOutcome::Legacy(line) => {
                let (check, summary) = line
                    .split_once(": ")
                    .map_or((line.as_str(), ""), |(c, s)| (c, s));
                fair_layer::UpstreamCheck {
                    layer,
                    check: check.to_owned(),
                    passed: summary.eq_ignore_ascii_case("passed"),
                    summary: summary.to_owned(),
                }
            }
        }
    }
}

/// One task of the change in the slot, one part of the state: its entry in the plan, which wakes and waits move, where it stands, what its steps were built on, the statements its worker made that wait for a move to take them, and what its accepted result leaves the change's land.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct TaskRun {
    entry: Task,
    state: TaskState,
    /// What its steps were built on and left, which its result is merged as the change over and its worker's writes are granted against.
    #[serde(default)]
    pub(crate) base: Option<TaskBase>,
    /// The worker's kept edits, preserved across stuck states so a relaunch starts from them until the task closes or retries from its steps.
    #[serde(default)]
    kept: Option<ReadCommit>,
    /// Where its worker starts from kept edits brought over a landing: each file both changed, which its brief names.
    #[serde(default)]
    kept_met: Option<Vec<RepoPath>>,
    /// The result its worker handed back, while it waits to be judged.
    #[serde(default)]
    handed: Option<Box<Handed>>,
    /// Incremental worker choices retained with the workspace until acceptance.
    #[serde(default)]
    draft: fair_project::StatedTies,
    /// The last result its workers handed back, which the next one counts on from.
    #[serde(default)]
    last_hand_back: Option<HandBack>,
    /// Its last result that was sent back, with each refusal, kept while the task waits for a seat or works and until its worker hands back again, which a new seat hears and the end of its worker's turn repeats.
    #[serde(default)]
    sent_back: Option<Box<(HandBack, Vec<crate::LayerWords>)>>,
    /// Whole check results recorded on this task while working or while its result waits to be judged.
    #[serde(default)]
    checks: Vec<CheckResult>,
    /// The reports its worker made, in order, while they wait to be read.
    #[serde(default)]
    reports: Vec<Report<RowId>>,
    /// The reports taken or dropped so far, which the next one counts on from.
    #[serde(default)]
    reports_read: u32,
    /// What was refused of its reports while its result waits to be judged, which sends that result back: its worker had handed it in before it could hear.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    reports_refused: Vec<crate::LayerWords>,
    /// What its worker said it did, once accepted.
    #[serde(default)]
    pub(crate) summary: fair_base::SentWords,
    /// Compact check and verification outcomes kept on acceptance for downstream hint dossiers.
    #[serde(default)]
    pub(crate) verify_outcomes: Vec<StoredVerifyOutcome>,
    /// The paths its accepted result wrote.
    #[serde(default)]
    pub(crate) written: Vec<RepoPath>,
    /// The change's accepted commit its accepted result left, which a later judgement runs a check
    /// on to find the first result that failed it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) left: Option<ReadCommit>,
    /// The units its accepted result or no-question step carried, with each unit's input digest from the work at that task's input.
    #[serde(default)]
    pub(crate) carried: BTreeMap<fair_layer::UnitKey, fair_base::Digest>,
    /// The order in which this task was accepted within its change, preserved across save and restore.
    #[serde(default)]
    pub(crate) accepted_at: Option<u64>,
    /// The rows its worker reported and those the layer and the engine found in its result, which open as the change lands.
    #[serde(default)]
    pub(crate) rows: Vec<Row>,
    /// Pure intra-change seam rows left on `rows` at accept (same-stage sibling seams or
    /// intra-change follow-up seams targeting outputs of unstarted follow-up tiles), mapped to
    /// the remaining target paths whose owners have not yet accepted after seeing the row. When a
    /// row's path set empties, the row is removed from `rows`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) pending_seam_rows: BTreeMap<RowId, BTreeSet<RepoPath>>,
    /// `(reporter, row_id)` pairs present in other tasks' `rows` when this task was last seated,
    /// so accept-time seam settlement only clears pending seam rows that existed before this
    /// worker built its brief.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub(crate) briefed_rows: BTreeSet<(TaskId, RowId)>,
    /// The rows its worker closed, which close as the change lands.
    #[serde(default)]
    pub(crate) closes: BTreeMap<RowId, fair_base::SentWords>,
    /// The row its worker reported that says the person's edit the change carries cannot be met, which waits on a person's decision.
    #[serde(default)]
    pub(crate) uncarried: Option<Row>,
    /// Departures stated by the worker when handing back its task, shown on an open `Uncarried` decision.
    #[serde(default)]
    pub(crate) departures: fair_project::Departures,
    /// Whether a read of it failed on the machine's fault since its result last changed, so the next such failure sticks it.
    #[serde(default)]
    read_failed: bool,
    /// How many results of this task were sent back in the current model round, regardless of whether the refusals matched, reset on accept, model escalation, or a person's retry.
    #[serde(default)]
    send_backs: u32,
    /// Upstream tiles already grown once when a declared check failed outside this task's write grant, preventing infinite grow loops.
    #[serde(default)]
    upstream_grew: BTreeSet<fair_schedule::TileKey>,
    /// Failing check diagnostics from a downstream tile that blocked on and woke this tile to heal cross-tile errors.
    #[serde(default)]
    blocked_note: Vec<crate::LayerWords>,
    /// How many times this task re-blocked on upstream deliverables, reset on a person's retry.
    #[serde(default)]
    reblocks: u32,
    /// How many times the host automatically relaunched this task's session since it started or a person retried it.
    #[serde(default)]
    pub(crate) relaunches: u32,
    /// The seat whose session made its last hand-back, which a retry forgets, so that session's close counts as one with no submit of its own after it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    handed_by: Option<SeatId>,
    /// It held a seat in this change, so a later seating, such as a retry's or an escalation's, goes back to its tile's idle seat and its session's end counts toward the bound on sessions with no submit.
    #[serde(default)]
    held_seat: bool,
    /// The sessions in a row that closed on it with no submit of their own since its last hand-back; a retry from its saved edits keeps them, since it runs on the same input.
    #[serde(default, skip_serializing_if = "crate::slot::Unsubmitted::is_empty")]
    unsubmitted: crate::slot::Unsubmitted,
    /// The tier its layer gave this task's worker in place of the layer's own, as its steps last found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tier: Option<Tier>,
    /// The stronger model tier this task escalated to after hitting [`TASK_SEND_BACKS`], if it has escalated.
    #[serde(default)]
    escalated_tier: Option<Tier>,
    /// How many times this task escalated to a stronger model tier after hitting [`TASK_SEND_BACKS`].
    #[serde(default)]
    escalations: u32,
    /// How many times each asked check of the current handed or settled result was retried after giving no verdict.
    #[serde(default)]
    pub(crate) check_retries: BTreeMap<fair_run::CheckId, u32>,
    /// Why work on the design closed unfinished, until a move says it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    unfinished: Option<crate::StuckOn>,
}

/// How many results a task's workers may have sent back (identical or differing refusals) before the task escalates model tier or goes stuck for a person to decide.
pub const TASK_SEND_BACKS: u32 = 3;

/// How many times a task may re-block on upstream deliverables or cross-tile seams (`settled` or `handed` to `waiting`) before going stuck for a person to decide.
pub const UPSTREAM_BLOCKS: u32 = 6;

/// How many times a task stuck on repeated send-backs escalates to the next model tier before waiting on a person.
pub const MODEL_ESCALATIONS: u32 = 1;

/// How many times the host retries a task check that gave a transient no-verdict before sticking the task.
pub const CHECK_RETRIES: u32 = 1;

/// Where the next attempt of a stuck task begins.
#[derive(Clone, Copy)]
pub(crate) enum RetryFrom {
    /// Keep the previous worker's edits when available.
    SavedEdits,
    /// A person explicitly chose to discard any saved edits.
    Steps,
}

/// What happened to a task whose handed result was sent back.
enum SendBackOutcome {
    /// Sent back to continue working (or waiting for a seat).
    Retry,
    /// Hit [`TASK_SEND_BACKS`] and escalated once to the next model tier on a fresh seat.
    Escalated,
    /// Hit [`TASK_SEND_BACKS`] with no further escalation and went stuck for a person.
    Stuck,
}

impl TaskRun {
    fn mention_draft(&self, brief: &mut BriefText) {
        if !self.draft.add.is_empty() || !self.draft.remove.is_empty() {
            brief.push_own(fair_base::said!("\nThis task has a saved tie draft. Call ties with {} to review it before submitting. Submit includes it automatically.\n"));
        }
    }

    /// Appends every refusal from the last sent-back submit so `brief` exposes the full list even
    /// when a short monitor feed notification summarized it.
    fn mention_sent_back(&self, brief: &mut BriefText) {
        let Some((of, refused)) = self.sent_back.as_deref() else {
            return;
        };
        if refused.is_empty() {
            return;
        }
        let header = format!(
            "\nLast submit (Submit {of}) was sent back with {} refusal(s); fix them and submit again:\n",
            refused.len()
        );
        brief.push_own(fair_base::said!(&header));
        for item in refused {
            brief.push_own(fair_base::said!("- "));
            brief.push_own(item.clone());
            brief.push_own(fair_base::said!("\n"));
        }
    }

    /// The task of `entry`, which waits.
    fn waiting(entry: Task) -> TaskRun {
        TaskRun {
            entry,
            state: TaskState::Waiting,
            base: None,
            kept: None,
            kept_met: None,
            handed: None,
            draft: fair_project::StatedTies::default(),
            last_hand_back: None,
            sent_back: None,
            send_backs: 0,
            upstream_grew: BTreeSet::new(),
            blocked_note: Vec::new(),
            reblocks: 0,
            checks: Vec::new(),
            reports: Vec::new(),
            reports_read: 0,
            reports_refused: Vec::new(),
            summary: fair_base::SentWords::default(),
            verify_outcomes: Vec::new(),
            written: Vec::new(),
            left: None,
            carried: BTreeMap::new(),
            accepted_at: None,
            rows: Vec::new(),
            pending_seam_rows: BTreeMap::new(),
            briefed_rows: BTreeSet::new(),
            closes: BTreeMap::new(),
            uncarried: None,
            departures: fair_project::Departures::default(),
            read_failed: false,
            relaunches: 0,
            handed_by: None,
            held_seat: false,
            unsubmitted: crate::slot::Unsubmitted::default(),
            tier: None,
            escalated_tier: None,
            escalations: 0,
            check_retries: BTreeMap::new(),
            unfinished: None,
        }
    }

    /// Its run of sessions with no submit of their own, with the session of `seat` that closed with `why` after the checks it recorded, and the refusals its last result was sent back with when it holds them; none when that session made the last hand-back.
    fn closed_unsubmitted(
        &self,
        seat: SeatId,
        why: Option<crate::LayerWords>,
    ) -> Option<crate::slot::Unsubmitted> {
        if self.handed_by == Some(seat) {
            return None;
        }
        let mut streak = self.unsubmitted.clone();
        let mut checks = Vec::new();
        for result in &self.checks {
            let ran = (result.check(), result.outcome());
            if !checks.contains(&ran) {
                checks.push(ran);
            }
        }
        (streak.sessions).push(crate::slot::UnsubmittedSession { why, checks });
        if let Some((_, refused)) = self.sent_back.as_deref()
            && !refused.is_empty()
        {
            streak.refused.clone_from(refused);
        }
        Some(streak)
    }

    /// Whether the close of `seat`'s session would be the [`crate::slot::UNSUBMITTED_SESSIONS`]th in a row with no submit of its own: the one bound the relaunch answer and the close both read.
    pub(crate) fn unsubmitted_at_bound(&self, seat: SeatId) -> bool {
        self.handed_by != Some(seat)
            && self.unsubmitted.sessions.len() + 1 >= crate::slot::UNSUBMITTED_SESSIONS
    }

    /// Its entry in the plan.
    pub(crate) fn entry(&self) -> &Task {
        &self.entry
    }

    /// Where it stands.
    pub(crate) fn state(&self) -> &TaskState {
        &self.state
    }

    /// What its accepted worker said it did.
    pub(crate) fn summary(&self) -> &fair_base::SentWords {
        &self.summary
    }

    /// The paths its accepted result wrote.
    pub(crate) fn written(&self) -> &[RepoPath] {
        &self.written
    }

    /// The result its worker handed back that waits to be judged.
    pub(crate) fn handed(&self) -> Option<&Handed> {
        self.handed.as_deref()
    }

    /// The first report its worker made that waits to be read.
    pub(crate) fn report(&self) -> Option<&Report<RowId>> {
        self.reports.first()
    }

    /// Whether its first report can be read now: one that names a place waits for the result of a worker who writes the design, since it speaks of the design as that result leaves it.
    fn reads_report(&self) -> bool {
        let speaks_of_result = self.design_work().is_some_and(DesignWork::writes);
        self.report().is_some_and(|report| {
            self.handed.is_some() || !speaks_of_result || !matches!(report, Report::Open { .. })
        })
    }

    /// The work on the design it does, none for a task that writes an output or decides rows.
    pub(crate) fn design_work(&self) -> Option<DesignWork> {
        self.entry.batch()?.design_work()
    }

    /// It enters `state`; a state its worker no longer works in takes no statement, so those that wait go. Work on the design that gets stuck closes unfinished in its place, since the design stands as it was and nobody needs to decide on it.
    pub(crate) fn enter(&mut self, state: TaskState) {
        let state = match state {
            TaskState::Stuck(on) if self.design_work().is_some() => {
                self.unfinished = Some(on);
                TaskState::Unfinished
            }
            state => state,
        };
        if !matches!(
            state,
            TaskState::NeedsSeat { .. } | TaskState::Working { .. } | TaskState::Handed { .. }
        ) {
            self.handed = None;
            let dropped = u32::try_from(self.reports.len()).unwrap_or(u32::MAX);
            self.reports_read = self.reports_read.saturating_add(dropped);
            self.reports.clear();
        }
        if !matches!(state, TaskState::Handed { .. }) {
            self.reports_refused.clear();
        }
        if !matches!(
            state,
            TaskState::NeedsSeat { .. } | TaskState::Working { .. }
        ) {
            self.sent_back = None;
        }
        if matches!(state, TaskState::Accepted) {
            self.verify_outcomes = self
                .checks
                .iter()
                .filter(|check| !check.is_preliminary())
                .map(|check| StoredVerifyOutcome::Structured {
                    check: check.check().to_string(),
                    passed: check.outcome().passed(),
                    summary: check.what_happened().to_owned(),
                })
                .collect();
        }
        if !matches!(
            state,
            TaskState::Working { .. } | TaskState::Handed { .. } | TaskState::Settled { .. }
        ) {
            self.checks.clear();
        }
        if !matches!(state, TaskState::Working { .. } | TaskState::Handed { .. }) {
            self.briefed_rows.clear();
        }
        if !matches!(state, TaskState::Handed { .. } | TaskState::Settled { .. }) {
            self.check_retries.clear();
        }
        self.read_failed = false;
        if matches!(state, TaskState::Accepted) {
            self.send_backs = 0;
        }
        if !matches!(state, TaskState::Accepted) {
            self.carried.clear();
            self.accepted_at = None;
            self.left = None;
            self.verify_outcomes.clear();
        }
        if matches!(
            state,
            TaskState::Waiting | TaskState::Accepted | TaskState::Unfinished
        ) {
            self.kept = None;
            self.kept_met = None;
        }
        if matches!(state, TaskState::Accepted | TaskState::Unfinished) {
            self.draft = fair_project::StatedTies::default();
        }
        self.state = state;
    }

    /// It waits again with `kept`, its worker's edits over the steps its base names, which its next steps bring over what landed since: a task that waits with none starts afresh.
    fn wait_with(&mut self, kept: Option<ReadCommit>) {
        self.enter(TaskState::Waiting);
        self.kept = kept.filter(|_| self.base.is_some());
        if self.kept.is_none() {
            // A ties-only task has no file commit. Its choices still belong to this task.
            self.base = None;
        }
    }

    /// Its workers' edits as it stands: those of the result that waits to be judged, else those its worker started from.
    fn held_edits(&self) -> Option<ReadCommit> {
        if let Some(kept) = (self.handed.as_deref()).and_then(|handed| handed.kept.as_ref()) {
            return Some(kept.clone());
        }
        match &self.state {
            TaskState::NeedsSeat { current, kept }
            | TaskState::Working { current, kept, .. }
            | TaskState::Handed { current, kept, .. } => kept.then(|| current.clone()),
            TaskState::Waiting
            | TaskState::Settled { .. }
            | TaskState::Accepted
            | TaskState::Unfinished
            | TaskState::Stuck(_) => None,
        }
    }

    /// It goes stuck on `on` with its workers' edits kept, so a retry goes on from them.
    fn stick(&mut self, on: crate::StuckOn) {
        if let Some(held) = self.held_edits() {
            self.kept = Some(held);
        }
        self.enter(TaskState::Stuck(on));
    }

    /// It waits for a seat, whose worker starts from the edits its workers left, or from `current` where they left none.
    fn reseat(&mut self, current: ReadCommit) {
        let next = match self.held_edits() {
            Some(held) => {
                self.kept = Some(held.clone());
                TaskState::NeedsSeat {
                    current: held,
                    kept: true,
                }
            }
            None => TaskState::NeedsSeat {
                current,
                kept: false,
            },
        };
        self.handed = None;
        self.enter(next);
    }

    /// Sends its handed result, the hand-back `of`, back with `refused`: its worker works on at `seat` where it still holds one, or it waits for a seat with its edits kept; once [`TASK_SEND_BACKS`] results have been sent back in this round, it escalates to `next_tier` on a fresh seat with its edits and `refused` when available, or else goes stuck on `refused` for a person with its edits kept.
    fn send_back(
        &mut self,
        refused: Vec<crate::LayerWords>,
        seat: Option<SeatId>,
        of: Option<HandBack>,
        next_tier: Option<Tier>,
    ) -> SendBackOutcome {
        let TaskState::Handed { current, kept, .. } = self.state() else {
            self.handed = None;
            return SendBackOutcome::Retry;
        };
        let (current, kept) = (current.clone(), *kept);
        self.send_backs = self.send_backs.saturating_add(1);
        if self.send_backs >= TASK_SEND_BACKS {
            if let Some(tier) = next_tier {
                self.escalated_tier = Some(tier);
                self.escalations = self.escalations.saturating_add(1);
                self.send_backs = 0;
                self.reseat(current);
                if let Some(of) = of {
                    self.sent_back = Some(Box::new((of, refused)));
                }
                return SendBackOutcome::Escalated;
            }
            self.stick(crate::StuckOn(StuckOnKind::Repeats(refused)));
            return SendBackOutcome::Stuck;
        }
        if let Some(seat) = seat {
            self.handed = None;
            self.enter(TaskState::Working {
                seat,
                current,
                kept,
            });
        } else {
            self.reseat(current);
        }
        if let Some(of) = of {
            self.sent_back = Some(Box::new((of, refused)));
        }
        SendBackOutcome::Retry
    }

    fn diagnostic_row(
        &self,
        evidence: &fair_base::Cell,
        text: fair_base::SentWords,
    ) -> Result<fair_propagate::Row, ReportRefused> {
        let Some((result, path)) = self.diagnostic(evidence) else {
            return Err(ReportRefused(ReportRefusedKind::StaleEvidence));
        };
        let kind = fair_base::ReportKind::CONCRETE_EDIT_NEEDED;
        let at = fair_layer::RowAt::Path(path.clone());
        let noted = Noted::new(&kinds::DIAGNOSTIC, at, kind.into(), text.into());
        let why = fair_base::CitedText::from(
            format!(
                "Evidence {evidence} from {}. Recheck before closure.",
                result.check()
            )
            .as_str(),
        );
        let Some(key) = result.evidence_key() else {
            return Err(ReportRefused(ReportRefusedKind::StaleEvidence));
        };
        let row = fair_propagate::row_of_noted(&noted.detailed(key).suggesting(why))
            .targeting(Vec::new());
        Ok(row)
    }

    fn diagnostic(&self, evidence: &fair_base::Cell) -> Option<(&CheckResult, &RepoPath)> {
        self.checks.iter().find_map(|result| {
            let (_, path) = result
                .diagnostics()
                .find(|(id, _)| id == evidence.as_str())?;
            Some((result, path))
        })
    }

    /// Records `result`, replacing each earlier result of the same check and strictness, but for
    /// a run on another tree while its handed result waits, which the judge reads beside it: a run
    /// on the merged result, on the change's accepted tree and on the tree an earlier result left.
    pub(crate) fn record_check(&mut self, result: CheckResult) {
        let handed = matches!(
            self.state,
            TaskState::Handed { .. } | TaskState::Settled { .. }
        );
        self.checks.retain(|kept| {
            kept.check() != result.check()
                || kept.is_relaxed() != result.is_relaxed()
                || (handed && result.stands_beside(kept))
        });
        self.checks.push(result);
    }

    /// Whether `result` belongs on this task now: whole while working, or answering an ask of its waiting handed result.
    pub(crate) fn would_record(&self, result: &CheckResult) -> bool {
        if !result.outcome().of_tree() {
            return false;
        }
        match &self.state {
            TaskState::Working { .. } => result.whole(),
            TaskState::Handed { .. } => self
                .handed
                .as_deref()
                .is_some_and(|handed| handed.keeps(result)),
            _ => false,
        }
    }

    /// The recorded result that answers `ask`, if any.
    pub(crate) fn check_answer(&self, ask: &CheckAsk) -> Option<&CheckResult> {
        self.checks.iter().find(|result| result.answers(ask))
    }

    /// Its worker handed back `handed`, which waits here to be judged when the task works, as the hand-back it counts.
    fn hand(&mut self, handed: Handed) -> HandBack {
        let of = self.last_hand_back.map_or(HandBack::FIRST, HandBack::next);
        self.last_hand_back = Some(of);
        self.sent_back = None;
        self.read_failed = false;
        self.check_retries.clear();
        if let TaskState::Working {
            seat,
            current,
            kept,
        } = &self.state
        {
            self.handed_by = Some(*seat);
            self.unsubmitted = crate::slot::Unsubmitted::default();
            self.state = TaskState::Handed {
                seat: *seat,
                current: current.clone(),
                kept: *kept,
            };
            if !handed.submitted.departures.is_empty() {
                self.departures.merge(&handed.submitted.departures);
            }
            // A check that never answered is no result to reuse, so it runs again.
            self.checks
                .retain(|result| result.outcome().no_verdict().is_none() && handed.keeps(result));
            self.handed = Some(Box::new(handed));
        }
        of
    }

    /// Its worker, who holds it, reported `report`, which waits here to be read, as the finding it counts.
    fn note(&mut self, report: Report<RowId>) -> FindingNumber {
        let of = FindingNumber::after(self.reports_read, self.reports.len());
        self.reports.push(report);
        of
    }

    /// Number of upstream/sibling seam reblock rounds this task has taken.
    #[cfg(test)]
    pub(crate) fn reblocks(&self) -> u32 {
        self.reblocks
    }

    /// The objects it names.
    pub(crate) fn parts(&self, each: &mut dyn FnMut(ObjectId)) {
        if let Some(current) = self.state.current() {
            each(current.id().object());
        }
        if let Some(base) = &self.base {
            each(base.base.id().object());
            each(base.steps.id().object());
        }
        if let Some(kept) = &self.kept {
            each(kept.id().object());
        }
        if let Some(handed) = &self.handed {
            fair_base::Parts::parts(&**handed, each);
        }
    }
}

/// Each task of the change in the slot, its plan entry with its run, each a part of its own behind its own `Arc`, alongside maintained indices by state, tile, dependency, written path and reported rows so per-call queries follow active/touched tasks rather than every task in the project.
#[derive(Clone, Debug, Default)]
pub(crate) struct Tasks(Arc<TasksInner>);

#[derive(Clone, Debug, Default)]
struct TasksInner {
    runs: BTreeMap<TaskId, Versioned<TaskRun>>,
    graph: TaskGraph,
    needs_seat: BTreeSet<TaskId>,
    working: BTreeSet<TaskId>,
    deciding: BTreeSet<TaskId>,
    reported: BTreeSet<TaskId>,
    judging: BTreeSet<TaskId>,
    written_by: BTreeMap<RepoPath, (u64, TaskId)>,
    accepted_by_tile: BTreeMap<TileKey, BTreeSet<TaskId>>,
    next_accept: u64,
    with_rows: BTreeSet<TaskId>,
    #[cfg(test)]
    walks: Arc<std::sync::atomic::AtomicUsize>,
}

impl TasksInner {
    #[cfg(test)]
    fn count_walk(&self, n: usize) {
        self.walks
            .fetch_add(n, std::sync::atomic::Ordering::Relaxed);
    }

    /// Rebuilds every index from `runs` in one pass.
    fn from_runs(runs: BTreeMap<TaskId, Versioned<TaskRun>>) -> TasksInner {
        let graph = TaskGraph::from_tasks(
            runs.iter()
                .map(|(&id, part)| (id, part.entry(), part.state().slot())),
        );
        let mut inner = TasksInner {
            runs,
            graph,
            ..TasksInner::default()
        };
        let ids: Vec<TaskId> = inner.runs.keys().copied().collect();
        for id in &ids {
            let Some(part) = inner.runs.get(id) else {
                continue;
            };
            let run = &**part;
            if let Some(order) = run.accepted_at {
                inner.next_accept = inner.next_accept.max(order);
            }
            let accepted_at = run.accepted_at.unwrap_or(0);
            if matches!(run.state(), TaskState::NeedsSeat { .. }) {
                inner.needs_seat.insert(*id);
            }
            if matches!(run.state(), TaskState::Working { .. }) {
                inner.working.insert(*id);
            }
            if matches!(run.state(), TaskState::Stuck(_)) || run.uncarried.is_some() {
                inner.deciding.insert(*id);
            }
            if run.reads_report() {
                inner.reported.insert(*id);
            }
            if run.handed().is_some() || matches!(run.state(), TaskState::Settled { .. }) {
                inner.judging.insert(*id);
            }
            if !run.rows.is_empty() {
                inner.with_rows.insert(*id);
            }
            if run.state().carries() {
                inner
                    .accepted_by_tile
                    .entry(run.entry.tile_key().clone())
                    .or_default()
                    .insert(*id);
            }
            for path in run.written() {
                let replace = inner
                    .written_by
                    .get(path)
                    .is_none_or(|(prev, _)| *prev <= accepted_at);
                if replace {
                    inner.written_by.insert(path.clone(), (accepted_at, *id));
                }
            }
        }
        inner
    }

    /// Synchronizes all index entries for `id` after mutating its `TaskRun`.
    fn sync_one(&mut self, id: TaskId) {
        let Some(part) = self.runs.get(&id) else {
            return;
        };
        let run = &**part;
        let accepted_at = run.accepted_at.unwrap_or(0);
        let slot = run.state().slot();
        let is_needs_seat = matches!(run.state(), TaskState::NeedsSeat { .. });
        let is_working = matches!(run.state(), TaskState::Working { .. });
        let is_deciding = matches!(run.state(), TaskState::Stuck(_)) || run.uncarried.is_some();
        let is_reported = run.reads_report();
        let is_judging = run.handed().is_some() || matches!(run.state(), TaskState::Settled { .. });
        let has_rows = !run.rows.is_empty();
        let carries = run.state().carries();
        let tile = run.entry.tile_key().clone();
        let written: Vec<RepoPath> = run.written().to_vec();

        if is_needs_seat {
            self.needs_seat.insert(id);
        } else {
            self.needs_seat.remove(&id);
        }
        if is_working {
            self.working.insert(id);
        } else {
            self.working.remove(&id);
        }
        if is_deciding {
            self.deciding.insert(id);
        } else {
            self.deciding.remove(&id);
        }
        if is_reported {
            self.reported.insert(id);
        } else {
            self.reported.remove(&id);
        }
        if is_judging {
            self.judging.insert(id);
        } else {
            self.judging.remove(&id);
        }
        if has_rows {
            self.with_rows.insert(id);
        } else {
            self.with_rows.remove(&id);
        }
        if carries {
            self.accepted_by_tile.entry(tile).or_default().insert(id);
        } else if let Some(set) = self.accepted_by_tile.get_mut(&tile) {
            set.remove(&id);
            if set.is_empty() {
                self.accepted_by_tile.remove(&tile);
            }
        }
        for path in written {
            let replace = self
                .written_by
                .get(&path)
                .is_none_or(|(prev, _)| *prev <= accepted_at);
            if replace {
                self.written_by.insert(path, (accepted_at, id));
            }
        }
        self.graph.set_slot(id, slot);
    }
}

impl Tasks {
    /// The tasks of a plan as it begins, each waiting, made by a move of `clock`.
    pub(crate) fn of(tasks: NewTasks, clock: &mut Clock) -> Tasks {
        let runs: BTreeMap<TaskId, Versioned<TaskRun>> = (tasks.into_iter())
            .map(|(id, entry)| (id, Versioned::new(TaskRun::waiting(entry), clock)))
            .collect();
        Tasks(Arc::new(TasksInner::from_runs(runs)))
    }

    /// The tasks as a save held them.
    pub(crate) fn restored(runs: BTreeMap<TaskId, TaskRun>) -> Tasks {
        let runs: BTreeMap<TaskId, Versioned<TaskRun>> = (runs.into_iter())
            .map(|(id, run)| (id, Versioned::restored(run)))
            .collect();
        Tasks(Arc::new(TasksInner::from_runs(runs)))
    }

    /// The table a move of the plan moves its tasks through, each move counted by `clock`.
    pub(crate) fn moving<'t>(&'t mut self, clock: &'t mut Clock) -> TasksMoving<'t> {
        TasksMoving { tasks: self, clock }
    }

    /// Total number of tasks registered in this plan.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.0.runs.len()
    }

    /// Task `id`'s run.
    pub(crate) fn get(&self, id: TaskId) -> Option<&TaskRun> {
        self.0.runs.get(&id).map(|part| &**part)
    }

    /// The number of the first report on `task` that waits to be read.
    pub(crate) fn first_finding(&self, task: TaskId) -> Option<FindingNumber> {
        let run = self.get(task)?;
        (run.report()).map(|_| FindingNumber::after(run.reports_read, 0))
    }

    /// Where task `id` stands.
    pub(crate) fn state(&self, id: TaskId) -> Option<&TaskState> {
        self.get(id).map(TaskRun::state)
    }

    /// The version of task `id`'s last move.
    pub(crate) fn at(&self, id: TaskId) -> Option<PartVersion> {
        self.0.runs.get(&id).map(Versioned::at)
    }

    /// Mutates task `id`'s run with `f`, counted by `clock`, then synchronizes every task index.
    pub(crate) fn update<R>(
        &mut self,
        id: TaskId,
        clock: &mut Clock,
        f: impl FnOnce(&mut TaskRun) -> R,
    ) -> Option<R> {
        let inner = Arc::make_mut(&mut self.0);
        let out = {
            let run = inner.runs.get_mut(&id)?.edit(clock);
            let out = f(run);
            if matches!(run.state(), TaskState::Accepted) && run.accepted_at.is_none() {
                inner.next_accept += 1;
                run.accepted_at = Some(inner.next_accept);
            }
            out
        };
        inner.sync_one(id);
        Some(out)
    }

    /// Mutates task `id`'s plan entry in place (for fields that do not change state, tile or deps).
    fn edit_entry(&mut self, id: TaskId, clock: &mut Clock) -> Option<&mut Task> {
        Arc::make_mut(&mut self.0)
            .runs
            .get_mut(&id)
            .map(|part| &mut part.edit(clock).entry)
    }

    /// Whether every task is closed, in O(1).
    pub(crate) fn all_closed(&self) -> bool {
        self.0.graph.all_closed()
    }

    /// Whether any task is working or waiting for a seat, in O(1).
    pub(crate) fn has_active(&self) -> bool {
        !self.0.working.is_empty() || !self.0.needs_seat.is_empty()
    }

    /// Tasks waiting on a person's decision (stuck non-held or uncarried), in id order, in O(|deciding|).
    pub(crate) fn deciding_ids(&self) -> Vec<TaskId> {
        #[cfg(test)]
        self.0.count_walk(self.0.deciding.len());
        self.0.deciding.iter().copied().collect()
    }

    /// Whether any task waits on a person's decision, in O(1).
    pub(crate) fn has_deciding(&self) -> bool {
        !self.0.deciding.is_empty()
    }

    /// Tasks ready to step, in id order, in O(|ready|).
    pub(crate) fn ready_ids(&self) -> Vec<TaskId> {
        let ids = self.0.graph.ready_ids();
        #[cfg(test)]
        self.0.count_walk(ids.len());
        ids
    }

    /// Tasks waiting for a seat, in id order, in `O(|needs_seat|)`.
    pub(crate) fn needs_seat_ids(&self) -> Vec<TaskId> {
        #[cfg(test)]
        self.0.count_walk(self.0.needs_seat.len());
        self.0.needs_seat.iter().copied().collect()
    }

    /// Tasks with pending reports, in id order, in O(|reported|).
    pub(crate) fn reported_ids(&self) -> Vec<TaskId> {
        #[cfg(test)]
        self.0.count_walk(self.0.reported.len());
        self.0.reported.iter().copied().collect()
    }

    /// Tasks waiting to be judged (handed or settled), in id order, in O(|judging|).
    pub(crate) fn judging_ids(&self) -> Vec<TaskId> {
        #[cfg(test)]
        self.0.count_walk(self.0.judging.len());
        self.0.judging.iter().copied().collect()
    }

    /// The accepted task whose result last wrote `path`, in O(log P).
    pub(crate) fn written_by(&self, path: &RepoPath) -> Option<TaskId> {
        #[cfg(test)]
        self.0.count_walk(1);
        self.0.written_by.get(path).map(|(_, id)| *id)
    }

    /// Every row reported by tasks that have reported rows, in `O(|with_rows|)`.
    pub(crate) fn reported_rows(&self) -> impl Iterator<Item = (TaskId, &Row)> {
        #[cfg(test)]
        self.0.count_walk(self.0.with_rows.len());
        self.0
            .with_rows
            .iter()
            .filter_map(|id| self.0.runs.get(id).map(|run| (*id, run)))
            .flat_map(|(id, run)| run.rows.iter().map(move |row| (id, row)))
    }

    /// Current task-walk count for tests, resetting it to zero.
    #[cfg(test)]
    pub(crate) fn take_walks(&self) -> usize {
        self.0.walks.swap(0, std::sync::atomic::Ordering::Relaxed)
    }

    /// Accepted tasks of `tile` in id order, in `O(|accepted on tile|)`.
    pub(crate) fn accepted_on(&self, tile: &TileKey) -> impl Iterator<Item = (TaskId, &TaskRun)> {
        let ids = self.0.accepted_by_tile.get(tile);
        #[cfg(test)]
        if let Some(ids) = ids {
            self.0.count_walk(ids.len());
        }
        ids.into_iter()
            .flatten()
            .filter_map(|id| self.0.runs.get(id).map(|part| (*id, &**part)))
    }

    /// Unclosed tasks in id order, in `O(|open|)`.
    pub(crate) fn open(&self) -> impl Iterator<Item = (TaskId, &TaskRun)> {
        let open = self.0.graph.open_ids();
        #[cfg(test)]
        self.0.count_walk(open.len());
        open.iter()
            .filter_map(|id| self.0.runs.get(id).map(|part| (*id, &**part)))
    }

    /// Each task with its run.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (TaskId, &TaskRun)> {
        #[cfg(test)]
        self.0.count_walk(self.0.runs.len());
        self.0.runs.iter().map(|(id, part)| (*id, &**part))
    }

    /// Each task with the version of its last move and its run.
    pub(crate) fn parts(&self) -> impl Iterator<Item = (TaskId, PartVersion, &TaskRun)> {
        self.0
            .runs
            .iter()
            .map(|(id, part)| (*id, part.at(), &**part))
    }
}

/// A task waits until it steps, and stays open until it is accepted.
impl PlanTasks for Tasks {
    fn task(&self, id: TaskId) -> Option<&Task> {
        self.get(id).map(TaskRun::entry)
    }

    fn graph(&self) -> &TaskGraph {
        &self.0.graph
    }
}

/// The tasks of the change in the slot as a move of its plan moves them, each move counted by the state's clock.
pub(crate) struct TasksMoving<'t> {
    tasks: &'t mut Tasks,
    clock: &'t mut Clock,
}

impl PlanTasks for TasksMoving<'_> {
    fn task(&self, id: TaskId) -> Option<&Task> {
        self.tasks.task(id)
    }

    fn graph(&self) -> &TaskGraph {
        self.tasks.graph()
    }
}

/// A wake, a wait and a pass's batch move the task they touch, and add a task that waits.
impl PlanTasksMut for TasksMoving<'_> {
    fn task_mut(&mut self, id: TaskId) -> Option<&mut Task> {
        self.tasks.edit_entry(id, self.clock)
    }

    fn insert(&mut self, id: TaskId, task: Task) {
        let inner = Arc::make_mut(&mut self.tasks.0);
        let part = Versioned::new(TaskRun::waiting(task), self.clock);
        inner.runs.insert(id, part);
    }

    fn graph_mut(&mut self) -> &mut TaskGraph {
        &mut Arc::make_mut(&mut self.tasks.0).graph
    }

    fn clock(&mut self) -> &mut Clock {
        self.clock
    }
}

/// One task, as a status, a brief or an event shows it, which the protocol sends.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskView {
    /// Its id.
    pub id: TaskId,
    /// Its deliverable and layer.
    pub stage: StageKey,
    /// Its tile.
    pub tile: TileKey,
    /// Which way it moves content.
    pub direction: Direction,
    /// Why it has work.
    pub why: Vec<TaskWhy>,
    /// Where it stands.
    pub state: TaskState,
    /// What its worker said it did, once accepted, as it sent it.
    pub summary: fair_base::SentWords,
}

/// What a task's steps came to, read off the owner on commits it built from the task's input; only [`Carrying::step`] makes one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Stepped {
    task: TaskId,
    outcome: StepOutcome,
    /// The commit the steps were built on.
    base: ReadCommit,
}

/// The commits a task's steps built.
impl fair_base::Parts<ObjectId> for Stepped {
    fn parts(&self, each: &mut dyn FnMut(ObjectId)) {
        match &self.outcome {
            StepOutcome::Settled { current }
            | StepOutcome::NeedsWorker {
                current,
                kept: None,
                ..
            } => {
                each(current.id().object());
            }
            StepOutcome::NeedsWorker {
                current,
                kept: Some(kept),
                ..
            } => {
                each(current.id().object());
                each(kept.commit().id().object());
            }
            StepOutcome::NoQuestion { .. } | StepOutcome::Broke { .. } => {}
        }
    }
}

/// What a task's steps came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum StepOutcome {
    /// The task has no question, so it counts as carried with no step run, at these unit input digests.
    NoQuestion {
        /// Each carried unit's input digest from the work at the task's input.
        carried: BTreeMap<fair_layer::UnitKey, fair_base::Digest>,
    },
    /// The transforms settled it.
    Settled {
        /// The commit they left, which is its result.
        current: ReadCommit,
    },
    /// It needs a worker.
    NeedsWorker {
        /// The commit the steps left, which the worker starts from unless it has kept edits.
        current: ReadCommit,
        /// The edits its earlier worker kept, brought over `current`, which the worker starts from.
        kept: Option<KeptOver>,
        /// The tier its layer gives this task's worker in place of the layer's own.
        tier: Option<Tier>,
    },
    /// The layer's rules refused what a transform wrote.
    Broke {
        /// The transform.
        step: crate::StepName,
        /// Each rule broken, worded.
        found: Vec<crate::LayerWords>,
    },
}

/// What the design tool, which the host runs over a worker's workspace, lets the worker of a task do: the engine's answer for each task, which no layer states.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DesignAccess {
    /// Reads, and edits shown as previews, as the reader of an edit does.
    Reads,
    /// Reads and edits, which write the workspace's design, as a carry back does.
    Edits,
}

/// What a session needs to take a task: the commit its worktree resets to, its model and its layer's own tools. A layer's worker hands its result back with `done`.
#[derive(Clone, Debug)]
pub struct TaskStart {
    /// The task.
    pub task: TaskId,
    /// Its seat.
    pub seat: SeatId,
    /// The commit its worktree resets to.
    pub input: ReadCommit,
    /// It holds a previous worker's kept edits.
    pub kept: bool,
    /// The model.
    pub model: Model,
    /// What the design tool lets its worker do, as its layer says for its direction; none when the task has no design tool.
    pub design: Option<DesignAccess>,
    /// Launch without project-level instruction files (such as `CLAUDE.md`).
    pub omit_project_instructions: bool,
}

/// A worker's workspace as it handed it back: its files as they stood with the ids rows the land mints them, which its own checks ran on, the changes over the task's input, and what it said; a held one is saved with the state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Handed {
    /// The workspace's files as they stood, with the ids rows the land mints for its new nodes, on the read commit its HEAD is at.
    pub on: CheckOn,
    /// Its changes over the task's input, the commit its workspace reset to; empty for a task its transforms settled.
    pub diff: Diff,
    /// Worker files changed by submit-time formatting, as originally submitted.
    #[serde(default, skip_serializing_if = "Diff::is_empty")]
    pub originals: Diff,
    /// Its changes on a commit, as [`Carrying::handed_edits`] keeps them, which its task goes on from wherever the result does not hold; none where it changed nothing the task writes.
    #[serde(default)]
    pub kept: Option<ReadCommit>,
    /// What it said with `done`.
    pub submitted: Submitted,
}

impl Handed {
    /// Preserve the bytes before formatting without changing the worker's retry tree.
    fn witness(
        &self,
        engine: &Engine,
        repository: &Repository,
        kept: &ReadCommit,
        by: WrittenBy<'_>,
        path: &RepoPath,
    ) -> Result<ReadCommit, CarryError> {
        let Some(original) = self.originals.get(path) else {
            return Ok(kept.clone());
        };
        let raw = Diff::from([(path.clone(), original.clone())]);
        let tree = trees::moved(&repository.at(kept)?, by, &raw)?;
        engine.keep_edits(repository, &tree, kept)
    }

    /// Whether a task keeps `result` while this hand-back waits: it answers any whole check on this tree (design, declared strict or doc-deferred, built-in compile, built-in rustdoc, or built-in doctest), or is a run on that tree.
    fn keeps(&self, result: &CheckResult) -> bool {
        result.runs_on(&self.on) || self.on.answers_any(result)
    }
}

/// Resolved check tree and worker context for one worker `check` tool call.
#[derive(Clone, Debug)]
pub struct WorkerCheckPlan {
    /// The tree to check (with the deliverable's kept skeleton projected onto `<crate_dir>/` for skeleton workers).
    pub on: CheckOn,
    /// Task context shaping how `"compile"`, `"test"`, `"verify"`, `cargo_dep_*`, and declared checks resolve.
    pub context: fair_run::WorkerCheckContext,
}

/// The workspace's tree and commit, and the blobs of its changes.
impl fair_base::Parts<ObjectId> for Handed {
    fn parts(&self, each: &mut dyn FnMut(ObjectId)) {
        self.on.parts(each);
        for file in self.diff.values().chain(self.originals.values()).flatten() {
            each(file.blob.object());
        }
        if let Some(kept) = &self.kept {
            each(kept.id().object());
        }
    }
}

/// Why a report was not taken, which the host tells the worker in the protocol's words.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ReportRefused(pub(crate) ReportRefusedKind);

/// Each reason a report was not taken.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ReportRefusedKind {
    /// The row names no node, path or dot.
    NoPlace,
    /// A concrete edit needs a node or at least one file.
    NoTarget,
    /// The diagnostic is not a failed check held for this task on this tree.
    StaleEvidence,
    /// Only a concrete edit routes additional files.
    UnexpectedTargets,
    /// The row's path names a folder of the revision, where a row's path names a file.
    Folder(fair_base::RepoDir),
    /// The close names a row the task's brief does not list.
    NotListed(RowId),
    /// A reviewer's close names a row that is not open or whose kind no reviewer closes.
    Unclosable(RowId),
    /// The row's node is placed in a file the task writes that holds nothing realizing it: the task writes what realizes it.
    Placed {
        /// The node.
        node: fair_lang::NodeLabel,
        /// The file it is placed in.
        path: RepoPath,
    },
}

/// What a reviewer's report comes to over a project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewTaken(pub(crate) Taken);

/// What a reviewer's report asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Taken {
    /// A row to open.
    Opens(crate::RowNote),
    /// An open row to close, with why.
    Closes(RowId, fair_base::SentWords),
}

impl ReviewTaken {
    /// A row to open, its place named against the design as a task's report names it.
    pub(crate) fn opens(note: crate::RowNote) -> ReviewTaken {
        ReviewTaken(Taken::Opens(note))
    }

    /// An open row a reviewer may close, with why it no longer holds.
    pub(crate) fn closes(key: RowId, reason: fair_base::SentWords) -> ReviewTaken {
        ReviewTaken(Taken::Closes(key, reason))
    }
}

/// What a report's row reads as.
#[derive(Clone, Debug, PartialEq, Eq)]
enum ReportedAs {
    /// A row to open.
    Opens(Row),
    /// A row the brief lists, to close.
    Closes(RowId, fair_base::SentWords),
    /// No row: the node is placed where nothing realizes it, so the report wakes the tasks that write its file, whose change reads the node.
    Wakes,
}

/// A worker's report read against its task, off the owner: the row with its place named as rows hold it, or the units it wakes with what they give and need.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ReportRead {
    task: TaskId,
    report: ReportedAs,
    growth: Growth,
}

/// What a report did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ReportTaken {
    /// The row opens when the change ends, and the host raises it now. An unsatisfiable row also asks a person to decide the edit.
    Opened {
        /// The row.
        row: Row,
        /// The tasks of the units whose outputs it asks an edit of.
        woke: Vec<TaskId>,
    },
    /// The row the task's brief lists closes when the change lands.
    Closes,
    /// No row opens: the tasks that write the file a node is placed in, where nothing realizes it, carry the node.
    Woke,
}

/// What the engine tells the host beside a move, which the host raises as it sees fit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Notice(pub(crate) NoticeKind);

/// Each notice the engine tells the host beside a move.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum NoticeKind {
    /// A shape moved and the tip has no code index, so only names reached what refers to it.
    Unindexed,
    /// A shape came back to the outputs of units a shape already woke, which a chain wakes once.
    ShapesAgain(Vec<RepoEntry>),
    /// A pass's batches left these changed nodes with no row, so they reached no code.
    Undecided(Vec<NodePath>),
    /// A run asked for work on the design of these deliverables, which owe other work, so none was done.
    DesignLeft(Vec<NodePath>),
    /// No worker finished work on the design in these files, for this reason, so they stay as they were.
    DesignUnfinished {
        /// The files.
        of: Vec<RepoEntry>,
        /// Why.
        why: crate::StuckOn,
    },
    /// These nodes have no id, so no row can tie them and no stop can name them: changed nodes a pass met, or holds a result, a report or a reading contradicts, which hold nothing until they have one.
    Unnamed(Vec<NodePath>),
    /// What a result reaches could not be read, with the error's kind and words.
    Unreached(fair_base::SaidFailure<fair_lang::FindingCites>),
}

/// A result judged against its grant and its layer's rules, with what it wakes, read off the owner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Judged {
    task: TaskId,
    discoveries: Vec<Discovery>,
    verdict: Verdict,
    merged: Option<ReadCommit>,
    written: Vec<RepoPath>,
    /// Each carried unit's input digest from the work at the task's input.
    carried: BTreeMap<fair_layer::UnitKey, fair_base::Digest>,
    /// The rows the engine found of the result: each path it writes over another task's result with no wait between them.
    overlaps: Vec<Row>,
    summary: fair_base::SentWords,
    woken: Woken,
    /// What it adds to the change's plan, ordered by the plan.
    growth: Growth,
    /// Post-carry adversarial audit transition decided by this judgement.
    audit: AuditOutcome,
    /// Pure intra-change seam rows left on this task at accept, keyed to the target paths whose
    /// owners have not yet accepted.
    pending_seam_rows: BTreeMap<RowId, BTreeSet<RepoPath>>,
    /// Owned unit outputs (excluding `extra_grants`) of an accepted non-audit, non-workerless
    /// task, matching `rows_of` visibility for clearing matching pending seam paths.
    accept_writes: Vec<RepoEntry>,
    /// Whether the accepted task's stage is doc-only (`runs_docs`), which may only settle pending
    /// seam rows reported by another `runs_docs` stage.
    acceptor_runs_docs: bool,
    /// Per-tile diagnostic lines attached to downstream sibling tasks woken by `growth` (for
    /// example unowned check failures deferred across a cyclic sibling wake).
    woke_notes: Vec<(fair_schedule::TileKey, crate::LayerWords)>,
}

/// What a result wakes of its change, read off the owner, which its accept applies.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Woken {
    /// The shapes it moved, each of which wakes what refers to it once in the change.
    seen: Vec<fair_layer::ShapeMoved>,
    /// The units a shape woke, which no later shape wakes again.
    chained: Vec<LayerUnit>,
    /// What to raise.
    notices: Vec<Notice>,
}

impl Judged {
    /// The task.
    pub(crate) fn task(&self) -> TaskId {
        self.task
    }

    /// What it comes to.
    pub(crate) fn verdict(&self) -> &Verdict {
        &self.verdict
    }
}

/// Details of a task blocked on an upstream deliverable or same-crate sibling tile.
#[derive(Clone, Debug)]
pub(crate) struct BlockedUpstream {
    pub(crate) task: TaskId,
    pub(crate) growth: Growth,
    pub(crate) grew_tiles: Vec<fair_schedule::TileKey>,
    pub(crate) existing_deps: Vec<TaskId>,
    pub(crate) refused: Vec<crate::LayerWords>,
    /// Per-tile routing of `blocked_note` lines to matching `deps`; when empty, every `dep`
    /// receives all of `refused`.
    pub(crate) dep_tile_notes: Vec<(fair_schedule::TileKey, crate::LayerWords)>,
    /// Seam notes attached directly to waiting sibling tasks when a single consumed seam row
    /// cites both a blocking upstream owner and a waiting downstream owner.
    pub(crate) extra_notes: Vec<(TaskId, crate::LayerWords)>,
    pub(crate) consumed_rows: Vec<Row>,
}

/// What a task's judge gives: a verdict, submit-time checks whose answers the task's record lacks, or an upstream block that grows/waits on the failing deliverable or sibling seam tile.
#[derive(Clone, Debug)]
pub(crate) enum JudgeOut {
    /// A verdict.
    Verdict(Box<Judged>),
    /// Checks the host runs in its pool before the judge runs again.
    OweChecks { task: TaskId, asks: Vec<CheckAsk> },
    /// Blocked on another deliverable's failing check or a same-crate sibling tile's requested seam; park with its worker's edits kept, wake the owner, and resume once it accepts.
    Blocked(Box<BlockedUpstream>),
}

/// All layer names transitively upstream of `stage` on the same deliverable.
fn upstream_layers(at: &Revision<'_>, stage: &Stage) -> BTreeSet<fair_lang::LayerName> {
    let mut visited = BTreeSet::new();
    let mut queue: std::collections::VecDeque<fair_lang::LayerName> =
        std::collections::VecDeque::new();
    if let Some(own) = at.stage(stage) {
        for name in &own.layer().facts().upstream {
            if visited.insert(name.clone()) {
                queue.push_back(name.clone());
            }
        }
    }
    while let Some(name) = queue.pop_front() {
        let up = StageKey {
            deliverable: stage.deliverable,
            layer: name,
        };
        if let Some(found) = at.stage_of(&up) {
            for parent in &found.layer().facts().upstream {
                if visited.insert(parent.clone()) {
                    queue.push_back(parent.clone());
                }
            }
        }
    }
    visited
}

/// Whether the result of `entry` runs its deliverable's checks, which is what makes the rules of its change its own to show.
pub(crate) fn runs_checks(layer: &dyn StageAt, entry: &Task) -> bool {
    layer.layer().facts().runs_checks && entry.direction().runs_checks()
}

/// The commits and blobs a judge built.
impl fair_base::Parts<ObjectId> for JudgeOut {
    fn parts(&self, each: &mut dyn FnMut(ObjectId)) {
        match self {
            JudgeOut::Verdict(judged) => judged.parts(each),
            JudgeOut::OweChecks { .. } | JudgeOut::Blocked { .. } => {}
        }
    }
}

/// The commits and blobs a judge built.
impl fair_base::Parts<ObjectId> for Judged {
    fn parts(&self, each: &mut dyn FnMut(ObjectId)) {
        for found in &self.discoveries {
            found.kept.parts(each);
        }
        if let Some(merged) = &self.merged {
            each(merged.id().object());
        }
    }
}

/// What a judged result comes to, which its accept records.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// It holds, and its accept takes it into the change, with what the layer found in it.
    Holds {
        /// The rows the layer found in the result, which open once the change lands and which its worker is told as advice.
        advice: Vec<Row>,
    },
    /// The worker is told why the result is refused, and its task stays.
    SentBack {
        /// Each refusal, in the words of its owner: the engine for the grant and the kept folders, the project or the language for an untaken write, the layer, or the checks for a failed declared check.
        refused: Vec<crate::LayerWords>,
    },
    /// It does not hold, and no worker wrote it to be told: its transforms' result, which its accept leaves stuck.
    Stuck {
        /// Each refusal, in the words of its owner.
        refused: Vec<crate::LayerWords>,
    },
}

/// Which of its task's results a worker handed back, counted from 1 over the task's life, so the verdict on it reads apart from the verdict on an earlier one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct HandBack(std::num::NonZeroU32);

impl HandBack {
    /// A task's first hand-back, which a service with no engine answers.
    pub const FIRST: HandBack = HandBack(std::num::NonZeroU32::MIN);

    /// The hand-back after this one.
    pub(crate) fn next(self) -> HandBack {
        HandBack(self.0.saturating_add(1))
    }
}

/// The hand-back's number, as a person counts it.
impl std::fmt::Display for HandBack {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

/// Which of its task's findings a worker reported, counted from 1 over the task's life, so what it comes to reads apart from an earlier one's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct FindingNumber(std::num::NonZeroU32);

impl FindingNumber {
    /// A task's first finding.
    pub const FIRST: FindingNumber = FindingNumber(std::num::NonZeroU32::MIN);

    /// The finding `place` places past the first `read`.
    fn after(read: u32, place: usize) -> FindingNumber {
        let place = u32::try_from(place).unwrap_or(u32::MAX);
        FindingNumber(Self::FIRST.0.saturating_add(read).saturating_add(place))
    }
}

/// The finding's number, as a person counts it.
impl std::fmt::Display for FindingNumber {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

/// What an accept did beside recording the verdict: the seat whose worker hears it, and what to raise, among it the notice of each hold with no key the result contradicts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Accepted {
    /// The seat that held the task.
    pub(crate) seat: Option<SeatId>,
    /// The hand-back the verdict judged, read before the accept clears it; none when the task is gone or no worker handed it back.
    pub(crate) of: Option<HandBack>,
    /// What to raise.
    pub(crate) notices: Vec<Notice>,
}

/// Reads unified diffs for edits with both versions present.
fn edit_patches(
    repository: &Repository,
    edits: &[crate::HandEdited],
) -> Result<BTreeMap<RepoPath, fair_project::DiffText>, CarryError> {
    let mut patches = BTreeMap::new();
    for edit in edits {
        if let Some((Some(was), now)) = edit.blobs.kept() {
            patches.insert(
                edit.path.clone(),
                repository.file_patch(&edit.path, was, now)?,
            );
        }
    }
    Ok(patches)
}

/// Builds the brief for an automatic post-carry critic or finding-scoped consolidator task.
fn audit_brief(
    engine: &Engine,
    slot: &InSlot<'_>,
    context: &Context<'_>,
    tree: &fair_project::Snapshot<'_>,
    task: TaskId,
    run: &TaskRun,
    audit: &AuditTask,
) -> Result<BriefText, CarryError> {
    with_input(
        engine,
        (&slot.change.plan, slot.tasks),
        context,
        tree,
        task,
        |layer, seen, staged| match audit {
            AuditTask::Critic { pass, .. } => layered(layer, layer.critic_brief(*pass)),
            AuditTask::Consolidate {
                pass,
                files,
                findings,
            } => {
                let mut brief = layered(layer, layer.consolidator_brief(*pass, files, findings))?;
                append_worker_checks_brief(
                    &mut brief,
                    engine,
                    slot.change,
                    slot.tasks,
                    staged,
                    tree,
                    task,
                    layer,
                    seen,
                    run,
                );
                Ok(brief)
            }
        },
    )
}

/// A layer's error, named by its layer.
pub(crate) fn layered<T>(
    layer: &dyn StageAt,
    result: Result<T, fair_layer::LayerError>,
) -> Result<T, CarryError> {
    result.map_err(|error| CarryError(Carried::Layer(layer.stage().layer.name().clone(), error)))
}

/// The input digests of `units` of `stage` from the work over `at`: empty for a carry-back task.
fn carried_units(
    at: &Revision<'_>,
    stage: &Stage,
    direction: Direction,
    units: &[fair_layer::UnitKey],
) -> Result<BTreeMap<fair_layer::UnitKey, fair_base::Digest>, CarryError> {
    if direction == Direction::Back {
        return Ok(BTreeMap::new());
    }
    let Some(work) = Work::at(at, stage)? else {
        return Ok(BTreeMap::new());
    };
    Ok((units.iter())
        .filter_map(|unit| Some((unit.clone(), work.inputs(unit)?)))
        .collect())
}

/// What a task may write: a batch's grant, or the outputs of the units it owns as its layer states them at its input and the hand-edited outputs it writes again.
pub(crate) fn grant_of(
    seen: &crate::input::TaskSeen<'_>,
    batch: Option<&fair_layer::engine::Batch>,
) -> Vec<RepoEntry> {
    if let Some(batch) = batch {
        return batch.grant().to_vec();
    }
    let mut grant: Vec<RepoEntry> = seen.outputs().cloned().collect();
    grant.extend(seen.facts.reworks.iter().cloned().map(RepoEntry::File));
    grant.sort();
    grant.dedup();
    grant
}

/// What an audit task may write: nothing for a read-only critic, and only the exact files named by
/// its finding cluster for a finding-scoped consolidator.
fn audit_grant(audit: &AuditTask) -> Vec<RepoEntry> {
    match audit {
        AuditTask::Critic { .. } => Vec::new(),
        AuditTask::Consolidate { files, .. } => {
            files.iter().cloned().map(RepoEntry::File).collect()
        }
    }
}

/// What a task may write, including the design directory when carrying back and any unit-level
/// forward-carry extra grants (such as crate-root boundary cleanup in child modules). Audit tasks
/// override the normal unit grant with [`audit_grant`].
pub(crate) fn effective_grant(seen: &crate::input::TaskSeen<'_>, run: &TaskRun) -> Vec<RepoEntry> {
    if let Some(audit) = run.entry().audit() {
        return audit_grant(audit);
    }
    let mut grant = grant_of(seen, run.entry().batch());
    if run.entry().direction().is_carry() && run.entry().batch().is_none() {
        for unit in &seen.stated {
            grant.extend(unit.extra_grants().iter().cloned());
        }
        grant.sort();
        grant.dedup();
    }
    // A carry back edits the design with its design tool, so its result may write the design.
    if run.entry().direction() == Direction::Back {
        let design = fair_base::RepoDir::from(&fair_base::FolderPath::top());
        grant.push(RepoEntry::Dir(design));
    }
    grant
}

/// A change's tasks: their steps, seats, briefs, tools, reports and results.
impl Carrying {
    /// The tasks ready to step: waiting, with each task they depend on closed and no upstream
    /// audited stage still pending audit completion; none unless the change's tasks run.
    pub(crate) fn ready(&self) -> Vec<TaskId> {
        let Ok(slot) = self.running() else {
            return Vec::new();
        };
        let ids = slot.tasks.ready_ids();
        if ids.is_empty() {
            return ids;
        }
        let pending_audits = slot.pending_audit_stages();
        if pending_audits.is_empty() {
            return ids;
        }
        slot.change
            .plan
            .unblocked_ready(ids, &pending_audits, slot.tasks)
    }

    /// The working task's saved choices, including any from a sent-back result.
    #[must_use]
    pub fn draft(&self, task: TaskId) -> Option<&fair_project::StatedTies> {
        let run = self.state.tasks.get(task)?;
        matches!(run.state(), TaskState::Working { .. }).then_some(&run.draft)
    }

    /// The live check result behind a citation, only for the worker's current task.
    #[must_use]
    pub fn evidence(&self, task: TaskId, id: &fair_base::Cell) -> Option<&CheckResult> {
        let run = self.state.tasks.get(task)?;
        if !matches!(run.state(), TaskState::Working { .. }) {
            return None;
        }
        run.diagnostic(id).map(|(result, _)| result)
    }

    pub(crate) fn stage_ties(&mut self, task: TaskId, draft: fair_project::StatedTies) {
        self.state
            .tasks
            .update(task, &mut self.state.clock, |run| run.draft = draft);
    }

    /// Build a proposed draft on the seat lane. A refused edit leaves the original draft intact.
    ///
    /// # Errors
    /// The task's layer, design or workspace cannot be read.
    pub fn preview_ties(
        &self,
        engine: &Engine,
        repository: &Repository,
        task: TaskId,
        dir: &std::path::Path,
        mut call: crate::toolbox::Ties,
    ) -> Result<crate::toolbox::Preview, CarryError> {
        use crate::toolbox::Preview;
        let read = StateRead::new(&self.state);
        let (context, slot) = Context::of(&read, repository, task)?;
        let run = slot
            .run(task)
            .map_err(|why| CarryError(Carried::Nothing(why)))?;
        let tree = repository.at(run.state().current().unwrap_or(slot.accepted))?;
        let worktree = repository.worktree(dir)?;
        let local = repository.local_files()?;
        let working = standing_for_worker_check(&worktree, &local, &tree)?;
        with_input(
            engine,
            (&slot.change.plan, slot.tasks),
            &context,
            &tree,
            task,
            |layer, seen, input_at| {
                let mut report = Vec::new();
                let inspect = call.inspect();
                if matches!(run.entry().audit(), Some(AuditTask::Critic { .. })) {
                    return Ok(if inspect {
                        Preview::Unchanged("Read-only critic. No tie roles available.".to_owned())
                    } else {
                        Preview::Refused("A read-only critic cannot stage ties.".to_owned())
                    });
                }
                if inspect {
                    let roles = &layer.layer().facts().rows.states;
                    let names = roles.iter().map(ToString::to_string).collect::<Vec<_>>();
                    report.push(format!("Allowed roles [{}]", names.join(", ")));
                }
                let grant = effective_grant(seen, run);
                let preflight = call.preflight;
                if call.pending || preflight {
                    run.pending_edits(&slot, task, input_at, &mut report)?;
                }
                if call.pending || (preflight && inspect) {
                    run.pending_work(seen, &mut report);
                }
                if preflight
                    && (call.pending
                        || !call.nodes.is_empty()
                        || !call.files.is_empty()
                        || (inspect && call.snapshot.is_some()))
                {
                    return Ok(Preview::Refused(
                        "Use preflight alone or with draft edits.".to_owned(),
                    ));
                }
                if preflight && inspect {
                    return Preview::Unchanged(report.join("\n")).checked(&run.draft, |draft| {
                        run.preflight(engine, layer, seen, &tree, working, draft)
                    });
                }
                let errors =
                    match call.resolve_references(&working, layer, &grant, &run.draft, &mut report)
                    {
                        Ok(errors) => errors,
                        Err(why) => return Ok(Preview::Refused(format!("Draft unchanged. {why}"))),
                    };
                let preview = call.preview(&run.draft, report, errors, |edit, report| {
                    run.check_draft(layer, seen, &working, &grant, edit, report)
                })?;
                if preflight {
                    preview.checked(&run.draft, |draft| {
                        run.preflight(engine, layer, seen, &tree, working, draft)
                    })
                } else {
                    Ok(preview)
                }
            },
        )
    }

    /// The write grant of `task` at its current input commit: every file or directory the worker may write; `None` if the task is not running or its grant cannot be read.
    #[must_use]
    pub fn task_grant(
        &self,
        engine: &Engine,
        repository: &Repository,
        task: TaskId,
    ) -> Option<Vec<RepoEntry>> {
        let state = StateRead::new(&self.state);
        let (context, slot) = Context::of(&state, repository, task).ok()?;
        let change = slot.change;
        let run = slot.run(task).ok()?;
        let current = run.state().current()?;
        let input_tree = repository.at(current).ok()?;
        with_input(
            engine,
            (&change.plan, slot.tasks),
            &context,
            &input_tree,
            task,
            |_, seen, _| Ok(effective_grant(seen, run)),
        )
        .ok()
    }

    /// The edits a worker of `task` hands back, `diff` over `input` that `standing` holds, on a commit its task goes on from; none where it changed nothing the task writes. Its changes outside the task's grant, and of the tables no worker writes, are left out, unless the grant does not read or the language or a folder the host keeps takes none of the rest: then every change stays, for a later worker to mend.
    ///
    /// # Errors
    /// Git does not read the input or write the commit.
    pub fn handed_edits(
        &self,
        engine: &Engine,
        repository: &Repository,
        task: TaskId,
        (input, standing): (&ReadCommit, &fair_project::Snapshot<'_>),
        diff: &Diff,
    ) -> Result<Option<ReadCommit>, CarryError> {
        let slot = self.in_slot();
        let stage = (slot.as_ref()).and_then(|slot| slot.change.stage_of(task, slot.tasks));
        let (Some(stage), Some(grant)) = (stage, self.task_grant(engine, repository, task)) else {
            return Ok(if diff.is_empty() {
                None
            } else {
                Some(engine.keep_edits(repository, standing, input)?)
            });
        };
        let granted = granted_edits(diff, &grant);
        if granted.is_empty() {
            return Ok(None);
        }
        let kept = match trees::brought(&repository.at(input)?, WrittenBy::Stage(stage), &granted) {
            Ok(Ok(tree)) => engine.keep_edits(repository, &tree, input)?,
            Ok(Err(_)) | Err(CarryError(Carried::Kept(_))) => {
                engine.keep_edits(repository, standing, input)?
            }
            Err(error) => return Err(error),
        };
        Ok(Some(kept))
    }

    /// Builds the check tree and worker context for `task`'s standing workspace at `dir`. Work on
    /// the design is checked with the ties its hand-back would land, as its judge checks it.
    /// For compile-only skeleton stages, projects the edits of the kept skeleton onto the
    /// crate directory in an in-memory git tree without touching the worker's checkout.
    ///
    /// # Errors
    /// When git fails reading the workspace or its design fails to read by the machine's fault.
    pub fn worker_check_plan(
        &self,
        engine: &Engine,
        repository: &Repository,
        task: TaskId,
        dir: &std::path::Path,
        local: &fair_project::LocalFiles,
        input: &ReadCommit,
    ) -> Result<WorkerCheckPlan, CarryError> {
        let mut on = CheckOn::worker(repository, dir, local, input)?;
        let worktree = repository.worktree(dir)?;
        let input_tree = repository.at(input)?;
        let mut standing = standing_for_worker_check(&worktree, local, &input_tree)?;

        let default_plan = |on| {
            Ok(WorkerCheckPlan {
                on,
                context: fair_run::WorkerCheckContext::default(),
            })
        };
        let read = StateRead::new(&self.state);
        let Ok((context, slot)) = Context::of(&read, repository, task) else {
            return default_plan(on);
        };
        let change = slot.change;
        let Ok(run) = slot.run(task) else {
            return default_plan(on);
        };
        let Some(stage) = change.stage_of(task, slot.tasks).cloned() else {
            return default_plan(on);
        };

        if run.design_work().is_some() {
            let at = (&context, &slot, &stage, task);
            return run.design_check_plan(engine, at, &input_tree, (on, standing));
        }
        let defer_doc_lints = stage.layer.facts().defers_doc_lints;
        let meta = with_input(
            engine,
            (&change.plan, slot.tasks),
            &context,
            &input_tree,
            task,
            |layer, seen, _| {
                let runs_full = runs_checks(layer, run.entry());
                let compile_only_own = !runs_full
                    && layer.layer().facts().runs_compile
                    && run.entry().direction().runs_checks();
                let is_runner = layer.is_program_runner();
                let grant = effective_grant(seen, run);
                let outputs = grant_of(seen, run.entry().batch());
                let touched = touched_nodes_of(stage.deliverable, seen, run);
                Ok((compile_only_own, is_runner, (grant, outputs), touched))
            },
        );
        let Ok((compile_only_own, is_runner, (grant, outputs), touched)) = meta else {
            return Ok(WorkerCheckPlan {
                on,
                context: fallback_worker_context(stage.deliverable, defer_doc_lints),
            });
        };

        let own_dir = deliverable_dir(&standing, &input_tree, stage.deliverable);
        if compile_only_own
            && let Some(crate_dir) = &own_dir
            && let Some(projected) =
                trees::project_skeleton_for_check(&standing, &input_tree, &stage.kept(), crate_dir)?
        {
            standing = projected;
            on = on.with_tree(&standing)?;
        }

        let covered = input_tree.at().map_or_else(
            |_| CoveredGrant::default(),
            |at| {
                covered_for_grant(
                    change,
                    slot.tasks,
                    task,
                    at.design().deliverables(),
                    stage.deliverable,
                    defer_doc_lints,
                    (&grant, &outputs),
                )
            },
        );
        let verify_stages = if compile_only_own {
            Vec::new()
        } else {
            reachable_verify_stages(
                engine,
                (&standing, &input_tree),
                &stage,
                (is_runner, run.entry().direction()),
                &touched,
            )
        };
        let has_todo_stubs = cargo_scan_dir(&standing, &input_tree, own_dir, &covered)
            .is_some_and(|dir| crate_has_todo_stubs(&standing, &dir));

        Ok(WorkerCheckPlan {
            on,
            context: fair_run::WorkerCheckContext {
                own_deliverable: Some(stage.deliverable),
                writes_in: covered.writes,
                compile_only_own,
                defer_doc_lints,
                closed_covered: covered.closed,
                deferred_doc_deliverables: covered.deferred_docs,
                open_covered: covered.open,
                verify_stages,
                has_todo_stubs,
            },
        })
    }
}

/// Reads `worktree`'s standing tree with any minted design keys from `input_tree`.
fn standing_for_worker_check<'a>(
    worktree: &'a fair_project::Worktree,
    local: &fair_project::LocalFiles,
    input_tree: &fair_project::Snapshot<'_>,
) -> Result<fair_project::Snapshot<'a>, CarryError> {
    let mut standing = worktree.standing(local)?;
    let since = match input_tree.design() {
        Ok(design) => Some(design),
        Err(error) if error.failure().of_the_files() => None,
        Err(error) => return Err(error.into()),
    };
    if let Some(minted) = standing.minted(since)? {
        standing = minted;
    }
    Ok(standing)
}

/// Whether the design of `tree` reads, which a worker's half-written files need not.
fn design_reads(tree: &fair_project::Snapshot<'_>) -> Result<bool, CarryError> {
    match tree.design() {
        Ok(_) => Ok(true),
        Err(error) if error.failure().of_the_files() => Ok(false),
        Err(error) => Err(error.into()),
    }
}

/// Minimal worker check context used when a task's input tree cannot be read.
fn fallback_worker_context(
    deliverable: NodeKey,
    defer_doc_lints: bool,
) -> fair_run::WorkerCheckContext {
    fair_run::WorkerCheckContext {
        own_deliverable: Some(deliverable),
        writes_in: Vec::new(),
        compile_only_own: false,
        defer_doc_lints,
        closed_covered: Vec::new(),
        deferred_doc_deliverables: Vec::new(),
        open_covered: Vec::new(),
        verify_stages: Vec::new(),
        has_todo_stubs: false,
    }
}

/// Collects the deliverable and design nodes touched by `task`.
fn touched_nodes_of(
    deliverable: NodeKey,
    seen: &crate::input::TaskSeen<'_>,
    run: &TaskRun,
) -> BTreeSet<NodeKey> {
    let is_consolidate = run.entry().why().contains(&TaskWhy::Consolidate);
    let mut touched: BTreeSet<NodeKey> = run.entry().changed_nodes().collect();
    touched.insert(deliverable);
    if is_consolidate && seen.facts.units.is_empty() {
        for unit in seen.work.units().values() {
            touched.extend(unit.stated().nodes());
        }
    } else {
        for key in seen.facts.units {
            if let Some(unit) = seen.work.units().get(key) {
                touched.extend(unit.stated().nodes());
            }
        }
    }
    touched
}

/// Looks up the repo directory of `deliverable` in `standing`, falling back to `input_tree`.
fn deliverable_dir(
    standing: &fair_project::Snapshot<'_>,
    input_tree: &fair_project::Snapshot<'_>,
    deliverable: NodeKey,
) -> Option<fair_base::RepoDir> {
    let at = standing.at().or_else(|_| input_tree.at()).ok()?;
    match at.design().deliverables().get(&deliverable)?.entry() {
        RepoEntry::Dir(dir) => Some(dir),
        RepoEntry::File(_) => None,
    }
}

/// Resolves verification stages reachable for `stage` on `standing` (falling back to `input_tree`).
fn reachable_verify_stages(
    engine: &Engine,
    (standing, input_tree): (&fair_project::Snapshot<'_>, &fair_project::Snapshot<'_>),
    stage: &Stage,
    (is_runner, direction): (bool, Direction),
    touched: &BTreeSet<NodeKey>,
) -> Vec<StageKey> {
    let Ok(at) = standing.at().or_else(|_| input_tree.at()) else {
        return Vec::new();
    };
    let revision = engine.layers().in_use().read(at);
    if is_runner {
        let stage_key = stage.key();
        if let Some(own) = revision.stage_of(&stage_key)
            && own.programs().is_ok_and(|progs| !progs.is_empty())
        {
            return vec![stage_key];
        }
        return Vec::new();
    }
    revision
        .runs_reached(touched, direction)
        .unwrap_or_default()
}

/// Picks the Cargo package directory to scan for `todo!()` stubs (`own_dir`, or the first crate the
/// task's outputs are in, or the first covered crate).
fn cargo_scan_dir(
    standing: &fair_project::Snapshot<'_>,
    input_tree: &fair_project::Snapshot<'_>,
    own_dir: Option<fair_base::RepoDir>,
    covered: &CoveredGrant,
) -> Option<fair_base::RepoDir> {
    let cargo_toml = fair_base::fixed!(RepoPath, "Cargo.toml");
    if let Some(dir) = own_dir
        && standing
            .file(&dir.join(&cargo_toml))
            .ok()
            .flatten()
            .is_some()
    {
        return Some(dir);
    }
    let at = standing.at().or_else(|_| input_tree.at()).ok()?;
    let deliverables = at.design().deliverables();
    covered
        .picked_first()
        .find_map(|deliv| match deliverables.get(&deliv)?.entry() {
            RepoEntry::Dir(dir)
                if standing
                    .file(&dir.join(&cargo_toml))
                    .ok()
                    .flatten()
                    .is_some() =>
            {
                Some(dir)
            }
            _ => None,
        })
}

/// Whether `grant` overlaps `deliv`'s shipped file or folder.
fn grant_overlaps_deliverable(grant: &[RepoEntry], deliv: &fair_lang::Deliverable) -> bool {
    grant.iter().any(|entry| match entry {
        RepoEntry::File(path) => deliv.entry().covers(path),
        RepoEntry::Dir(dir) => match deliv.entry() {
            RepoEntry::Dir(deliv_dir) => {
                let grant_dir = dir.to_string();
                let target_dir = deliv_dir.to_string();
                grant_dir.starts_with(&target_dir) || target_dir.starts_with(&grant_dir)
            }
            RepoEntry::File(deliv_file) => entry.covers(&deliv_file),
        },
    })
}

/// Whether an open task on another deliverable leaves that deliverable's implementation pending for `asking_task`.
fn open_task_defers_covered_checks(
    tasks: &Tasks,
    open_id: TaskId,
    open_stage: &fair_layer::engine::Stage,
    open_run: &TaskRun,
    asking_task: TaskId,
) -> bool {
    if open_stage.layer.facts().runs_docs {
        return false;
    }
    open_run.entry().audit().is_none()
        || !open_stage.layer.facts().runs_checks
        || (matches!(
            open_run.entry().audit(),
            Some(AuditTask::Consolidate { .. })
        ) && tasks.0.graph.waits_on(open_id, asking_task))
}

/// Whether `deliv` has an accepted `defers_doc_lints` stage and either an open non-audit `runs_docs` task or no later non-deferring accept.
fn deliverable_defers_docs(
    change: &crate::change::Change<Plan>,
    tasks: &Tasks,
    deliv: NodeKey,
) -> bool {
    let mut latest_deferred: Option<(u64, usize)> = None;
    let mut strict_accepted: Vec<(u64, usize)> = Vec::new();
    for (id, run) in tasks.iter() {
        if !run.state().carries() {
            continue;
        }
        let Some(stage) = change.stage_of(id, tasks) else {
            continue;
        };
        if stage.deliverable != deliv {
            continue;
        }
        let entry = (run.accepted_at.unwrap_or(0), stage.layer.rank());
        if stage.layer.facts().defers_doc_lints {
            latest_deferred = Some(latest_deferred.map_or(entry, |prev| prev.max(entry)));
        } else {
            strict_accepted.push(entry);
        }
    }
    let docs_still_open = tasks.open().any(|(id, open_run)| {
        open_run.entry().audit().is_none()
            && change
                .stage_of(id, tasks)
                .is_some_and(|s| s.deliverable == deliv && s.layer.facts().runs_docs)
    });
    if docs_still_open {
        return true;
    }
    let Some((deferred_at, deferred_rank)) = latest_deferred else {
        return false;
    };
    !strict_accepted
        .into_iter()
        .any(|(strict_at, strict_rank)| strict_rank > deferred_rank && strict_at >= deferred_at)
}

/// Other deliverables overlapped by a task's write grant, split into open, closed, and closed doc-deferring crates, with those its own outputs are in.
#[derive(Default)]
struct CoveredGrant {
    writes: Vec<NodeKey>,
    open: Vec<NodeKey>,
    closed: Vec<NodeKey>,
    deferred_docs: Vec<NodeKey>,
}

impl CoveredGrant {
    /// Each deliverable in the order a worker's crate is picked from when its own is none: those
    /// its outputs are in, then the open, then the closed.
    fn picked_first(&self) -> impl Iterator<Item = NodeKey> + '_ {
        (self.writes.iter())
            .chain(&self.open)
            .chain(&self.closed)
            .copied()
    }
}

/// Splits other deliverables overlapped by `grant` into open, closed, and closed doc-deferring crates for `asking_task`, and names those `outputs`, the grant's own part, are in.
fn covered_for_grant(
    change: &crate::change::Change<Plan>,
    tasks: &Tasks,
    asking_task: TaskId,
    deliverables: &fair_lang::Deliverables,
    own_deliverable: NodeKey,
    own_defers_docs: bool,
    (grant, outputs): (&[RepoEntry], &[RepoEntry]),
) -> CoveredGrant {
    let mut covered = CoveredGrant::default();
    for deliv in deliverables.iter() {
        if deliv.key == own_deliverable || !grant_overlaps_deliverable(grant, deliv) {
            continue;
        }
        if grant_overlaps_deliverable(outputs, deliv) {
            covered.writes.push(deliv.key);
        }
        let is_open = tasks.open().any(|(id, open_run)| {
            change.stage_of(id, tasks).is_some_and(|s| {
                s.deliverable == deliv.key
                    && open_task_defers_covered_checks(tasks, id, s, open_run, asking_task)
            })
        });
        if is_open {
            covered.open.push(deliv.key);
        } else {
            covered.closed.push(deliv.key);
            if own_defers_docs || deliverable_defers_docs(change, tasks, deliv.key) {
                covered.deferred_docs.push(deliv.key);
            }
        }
    }
    covered
}

/// Returns true when any `.rs` file under `<crate_dir>/src/` in `snapshot` contains a live `todo!(...)` macro call outside comments and string literals.
fn crate_has_todo_stubs(
    snapshot: &fair_project::Snapshot<'_>,
    crate_dir: &fair_base::RepoDir,
) -> bool {
    use fair_base::Files as _;
    let src_dir = crate_dir.below(&fair_base::fixed!(fair_base::RepoDir, "src"));
    let Ok(paths) = snapshot.paths(&src_dir) else {
        return false;
    };
    for path in paths {
        if path.extension() != Some("rs") {
            continue;
        }
        if let Ok(Some(text)) = snapshot.read_text(&path)
            && rust_source_has_todo_macro(&text)
        {
            return true;
        }
    }
    false
}

/// Advances past ASCII whitespace, `//` line comments, and nested `/* ... */` block comments.
fn skip_rust_ws_and_comments(bytes: &[u8], mut idx: usize) -> usize {
    let len = bytes.len();
    while idx < len {
        let b = bytes[idx];
        if b.is_ascii_whitespace() {
            idx += 1;
        } else if b == b'/' && bytes.get(idx + 1) == Some(&b'/') {
            idx += 2;
            while idx < len && bytes[idx] != b'\n' {
                idx += 1;
            }
        } else if b == b'/' && bytes.get(idx + 1) == Some(&b'*') {
            idx += 2;
            let mut depth = 1usize;
            while idx < len && depth > 0 {
                if bytes[idx] == b'/' && bytes.get(idx + 1) == Some(&b'*') {
                    depth += 1;
                    idx += 2;
                } else if bytes[idx] == b'*' && bytes.get(idx + 1) == Some(&b'/') {
                    depth -= 1;
                    idx += 2;
                } else {
                    idx += 1;
                }
            }
        } else {
            break;
        }
    }
    idx
}

/// If `bytes[i..]` starts a Rust raw string (`r"..."`, `r#"..."#`, `br#...`, `cr#...`), returns the index after its closing delimiter.
fn skip_rust_raw_string(bytes: &[u8], i: usize) -> Option<usize> {
    let b = bytes[i];
    let mut j = if b == b'r' {
        i + 1
    } else if (b == b'b' || b == b'c') && bytes.get(i + 1) == Some(&b'r') {
        i + 2
    } else {
        return None;
    };
    let mut hashes = 0usize;
    while bytes.get(j) == Some(&b'#') {
        hashes += 1;
        j += 1;
    }
    if bytes.get(j) != Some(&b'"') {
        return None;
    }
    j += 1;
    while j < bytes.len() {
        if bytes[j] == b'"' {
            let mut matched = 0usize;
            while matched < hashes && bytes.get(j + 1 + matched) == Some(&b'#') {
                matched += 1;
            }
            if matched == hashes {
                return Some(j + 1 + hashes);
            }
        }
        j += 1;
    }
    Some(bytes.len())
}

/// Scans Rust source text for a `todo!` macro invocation, skipping line/block comments, strings, raw strings, and character literals.
fn rust_source_has_todo_macro(src: &str) -> bool {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut prev_punct = b' ';
    while i < len {
        i = skip_rust_ws_and_comments(bytes, i);
        if i >= len {
            break;
        }
        let b = bytes[i];
        if let Some(next) = skip_rust_raw_string(bytes, i) {
            i = next;
            prev_punct = b'"';
            continue;
        }
        if b == b'"' || ((b == b'b' || b == b'c') && bytes.get(i + 1) == Some(&b'"')) {
            i += if b == b'"' { 1 } else { 2 };
            while i < len {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(len);
                } else if bytes[i] == b'"' {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
            prev_punct = b'"';
            continue;
        }
        if b == b'\'' {
            if bytes.get(i + 1) == Some(&b'\\') {
                i += 2;
                while i < len && bytes[i] != b'\'' {
                    i += 1;
                }
                i = (i + 1).min(len);
            } else if i + 2 < len && bytes[i + 2] == b'\'' {
                i += 3;
            } else {
                i += 1;
            }
            prev_punct = b'\'';
            continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            i += 1;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            if &bytes[start..i] == b"todo" && prev_punct != b'.' {
                let bang = skip_rust_ws_and_comments(bytes, i);
                if bytes.get(bang) == Some(&b'!') {
                    let open = skip_rust_ws_and_comments(bytes, bang + 1);
                    if matches!(bytes.get(open), Some(b'(' | b'[' | b'{')) {
                        return true;
                    }
                }
            }
            prev_punct = b'a';
            continue;
        }
        prev_punct = b;
        i += 1;
    }
    false
}

impl StateRead<'_> {
    /// The result that waits to be judged of `task`: its worker's, or what its transforms settled, handed back as no worker's, its files at the commit they left and no changes over it.
    fn waiting_result(&self, repository: &Repository, task: TaskId) -> Result<Handed, CarryError> {
        let slot = self
            .in_slot_for(task)
            .map_err(|why| CarryError(Carried::Nothing(why)))?;
        let run = slot
            .run(task)
            .map_err(|why| CarryError(Carried::Nothing(why)))?;
        if let Some(handed) = run.handed() {
            return Ok(handed.clone());
        }
        let TaskState::Settled { current } = run.state() else {
            return Err(CarryError(Carried::Nothing(StateFound(
                StateFoundKind::Task(run.state().clone()),
            ))));
        };
        Ok(Handed {
            on: CheckOn::over(repository, current, &slot.change.parent)?,
            diff: Diff::new(),
            originals: Diff::new(),
            kept: None,
            submitted: Submitted::default(),
        })
    }

    /// Runs `task`'s steps off the owner: whether it has a question, then its transforms on commits built from its input, which holds each kind's derived files over the change's input and the results accepted before it, each result judged by its layer's rules, then whether they settle it.
    pub(crate) fn step(
        &self,
        engine: &Engine,
        repository: &Repository,
        task: TaskId,
    ) -> Result<Stepped, CarryError> {
        let (context, slot) = Context::of(self, repository, task)?;
        let (change, accepted) = (slot.change, slot.accepted);
        let tree = repository.at(accepted)?;
        let plan = &change.plan;
        let tasks = slot.tasks;
        let (follows, direction, stage) = match (tasks.task(task), change.stage_of(task, tasks)) {
            (Some(one), Some(stage)) => (one.follows(), one.direction(), stage.clone()),
            _ => {
                return Err(CarryError(Carried::Nothing(StateFound(
                    StateFoundKind::NoTask,
                ))));
            }
        };
        let stepped = |outcome| Stepped {
            task,
            outcome,
            base: accepted.clone(),
        };
        let message = NewMessage::new(&format!("fair: steps of task {task}"));
        let run = slot
            .run(task)
            .map_err(|why| CarryError(Carried::Nothing(why)))?;
        // Kept edits are its worker's to finish, so the task asks a worker whatever its steps say.
        let kept = (run.base.as_ref().map(|base| &base.steps)).zip(run.kept.as_ref());
        if let Some(audit) = run.entry().audit() {
            let current = repository.commit_of(&tree, &[accepted], &message)?;
            let (grant, by) = (audit_grant(audit), WrittenBy::Stage(&stage));
            let kept = KeptOver::of(repository, kept, &current, &grant, by)?;
            return Ok(stepped(StepOutcome::NeedsWorker {
                current,
                kept,
                tier: None,
            }));
        }
        if follows && kept.is_none() {
            let input = repository.at(&change.input)?;
            let moved: BTreeSet<RepoPath> = trees::since(&tree, &input)?.into_keys().collect();
            let rows = trees::rows_since(&tree, &input)?;
            if !plan.upstream_changed(task, &moved, &rows, tasks) {
                let staged = engine.read(tree.at()?, self.found());
                let units = plan.units_of(task, tasks);
                let carried = carried_units(&staged, &stage, direction, &units)?;
                return Ok(stepped(StepOutcome::NoQuestion { carried }));
            }
        }
        let outcome = with_input(
            engine,
            (plan, tasks),
            &context,
            &tree,
            task,
            |layer, seen, input_at| {
                if kept.is_none() && layered(layer, layer.no_question(&seen.facts))? {
                    let carried = carried_units(input_at, &stage, direction, seen.facts.units)?;
                    return Ok(StepOutcome::NoQuestion { carried });
                }
                let grant = effective_grant(seen, run);
                let (transforms, judged) = layer.steps(seen.facts.direction);
                let upstream_hints = if transforms.is_empty() {
                    fair_layer::UpstreamHints::default()
                } else {
                    crate::input::collect_upstream_hints(plan, tasks, &stage, input_at)
                };
                let mut step_facts = seen.facts;
                step_facts.upstream_hints = &upstream_hints;
                let (left, wrote_any) =
                    match run_transforms(layer, &stage, &tree, &transforms, &step_facts, &grant)? {
                        Ok(ran) => ran,
                        Err((step, found)) => return Ok(StepOutcome::Broke { step, found }),
                    };
                let settles =
                    !judged || (wrote_any && layered(layer, layer.tools_settle(&step_facts))?);
                let current = match left {
                    Some(over) if wrote_any => {
                        let written = trees::since(&over, &tree)?;
                        let wrote = trees::derived_over(engine.layers(), over, written.keys())?;
                        repository.commit_of(&wrote, &[accepted], &message)?
                    }
                    _ => repository.commit_of(&tree, &[accepted], &message)?,
                };
                let by = WrittenBy::Stage(&stage);
                let kept = KeptOver::of(repository, kept, &current, &grant, by)?;
                Ok(if settles && kept.is_none() {
                    StepOutcome::Settled { current }
                } else {
                    let tier = layered(layer, layer.tier(&step_facts))?;
                    StepOutcome::NeedsWorker {
                        current,
                        kept,
                        tier,
                    }
                })
            },
        )?;
        Ok(stepped(outcome))
    }
}

/// Runs `transforms` sequentially over `tree`, checking every written path against `grant`.
type TransformRun<'a> = Result<
    (Option<fair_project::Snapshot<'a>>, bool),
    (fair_layer::StepName, Vec<crate::LayerWords>),
>;

fn run_transforms<'a>(
    layer: &dyn fair_layer::engine::StageAt,
    stage: &Stage,
    tree: &fair_project::Snapshot<'a>,
    transforms: &[Box<dyn fair_layer::engine::StageTransform + '_>],
    step_facts: &fair_layer::TaskFacts<'_>,
    grant: &[RepoEntry],
) -> Result<TransformRun<'a>, CarryError> {
    let mut left: Option<fair_project::Snapshot<'a>> = None;
    let mut wrote_any = false;
    for step in transforms {
        let over = left.as_ref().unwrap_or(tree);
        let by = WrittenBy::Stage(stage);
        let (next, found) = trees::wrote(over, by, |rows| {
            let wrote = step_writes(layer, stage, step.as_ref(), step_facts, grant, rows)?;
            Ok(match wrote {
                Ok(files) => (files, Vec::new()),
                Err(found) => (fair_layer::Writes::new(), found),
            })
        })?;
        if !found.is_empty() {
            return Ok(Err((step.name().clone(), found)));
        }
        wrote_any |= next.tree() != over.tree();
        left = Some(next);
    }
    Ok(Ok((left, wrote_any)))
}

/// The files the transform `step` writes for a task of `stage`, its rows written into `rows`; or what refuses them: the layer's rules, or a path outside `grant`.
pub(crate) fn step_writes(
    layer: &dyn fair_layer::engine::StageAt,
    stage: &Stage,
    step: &dyn fair_layer::engine::StageTransform,
    facts: &fair_layer::TaskFacts<'_>,
    grant: &[RepoEntry],
    rows: &mut fair_ties::TiesEditing<'_>,
) -> Result<Result<fair_layer::Writes, Vec<crate::LayerWords>>, CarryError> {
    let kept_dir = stage.kept();
    let grant_scopes_kept = grant.iter().any(|entry| entry.lies_in(&kept_dir));
    let wrote = layered(layer, step.run(facts, rows))?;
    let mut refused = wrote.refused().to_vec();
    for path in wrote.files().keys() {
        let allowed_unscoped_kept = !grant_scopes_kept && kept_dir.holds(path).is_some();
        if !allowed_unscoped_kept && !grant.iter().any(|entry| entry.covers(path)) {
            refused.push(fair_base::said!(
                fair_base::CitedText::new()
                    .cite(fair_base::Cited::from(path.clone()))
                    .text(" lies outside this task's write grant; a transform may write only granted paths.")
            ));
        }
    }
    Ok(if refused.is_empty() {
        Ok(wrote.files().clone())
    } else {
        Err(refused)
    })
}

impl Carrying {
    /// Takes what a task's steps came to, read over the state as it stands: it settles, waits for a seat, has no question, or is stuck on what its steps broke.
    pub(crate) fn stepped(&mut self, stepped: Stepped, next: &mut crate::slot::Next) {
        let Stepped {
            task,
            outcome,
            base,
        } = stepped;
        let change = self.in_slot().map(|slot| slot.change.id);
        let (state, carried, kept, tier) = match outcome {
            StepOutcome::NoQuestion { carried } => (TaskState::Accepted, Some(carried), None, None),
            StepOutcome::Settled { current } => (TaskState::Settled { current }, None, None, None),
            StepOutcome::NeedsWorker {
                current,
                kept,
                tier,
            } => (
                TaskState::NeedsSeat {
                    current,
                    kept: false,
                },
                None,
                kept,
                tier,
            ),
            StepOutcome::Broke { step, found } => (
                TaskState::Stuck(crate::StuckOn(StuckOnKind::Broke { step, found })),
                None,
                None,
                None,
            ),
        };
        let state_part = &mut self.state;
        state_part.tasks.update(task, &mut state_part.clock, |run| {
            run.base = (state.current()).map(|steps| TaskBase {
                base,
                steps: steps.clone(),
            });
            run.tier = tier;
            match kept {
                // The worker starts from its kept edits over the steps, which the base keeps as what they left.
                Some(kept) => {
                    run.enter(TaskState::NeedsSeat {
                        current: kept.commit().clone(),
                        kept: true,
                    });
                    run.kept = Some(kept.commit().clone());
                    run.kept_met = Some(kept.met().to_vec());
                }
                None => run.enter(state),
            }
            said_stuck(change, task, run, next);
            if let Some(carried) = carried {
                run.carried = carried;
            }
        });
        self.advance_audit();
    }

    /// The moves that seat the tasks waiting for a seat within `room`, beside the reader while it is open; none unless the change's tasks run.
    pub(crate) fn schedule(&mut self, room: Room) -> Vec<Assignment> {
        let outside = self.outside();
        let (crate::slot::Slot::Running(change), false) =
            (&*self.state.slot, self.state.lands.lands_change())
        else {
            return Vec::new();
        };
        let needing: Vec<Needing> = (self.state.tasks.needs_seat_ids().into_iter())
            .filter_map(|id| {
                let tile = change.plan.tile_of(id, &self.state.tasks)?;
                let slot = self.in_slot()?;
                let run = slot.run(id).ok()?;
                Some(Needing {
                    task: id,
                    tile: tile.key().clone(),
                    model: self.model_of(id)?,
                    // A worker who corrected a node does not judge its own correction.
                    fresh: run.entry().audit().is_some() || run.design_work().is_some(),
                    again: run.held_seat,
                })
            })
            .collect();
        if needing.is_empty() {
            return Vec::new();
        }
        let state = &mut self.state;
        (state.seats).schedule(&needing, room, outside, &mut state.clock)
    }

    /// The tier `run` starts on before any named-model override: an escalated tier, a per-task
    /// tier, else the layer's `critic_tier` on critic audit tasks, else the layer's default `tier`.
    fn effective_tier(run: &TaskRun, stage: &Stage) -> Option<Tier> {
        let facts = stage.layer.facts();
        let layer_tier = if matches!(run.entry().audit(), Some(AuditTask::Critic { .. })) {
            facts.critic_tier.or(facts.tier)
        } else {
            facts.tier
        };
        (run.escalated_tier).or(run.tier).or(layer_tier)
    }

    /// The model `task`, a task of the running change, runs on: the one the run or the project names for its layer, else its tier's.
    fn model_of(&self, task: TaskId) -> Option<Model> {
        let slot = self.in_slot()?;
        let change = slot.change;
        let run = slot.run(task).ok()?;
        let stage = change.stage_of(task, slot.tasks)?;
        let named = (change.model.as_ref()).or_else(|| change.models.get(stage.layer.name()));
        let tier = Self::effective_tier(run, stage);
        Some(Model::of(named, tier))
    }

    /// Room for one session that holds no seat and runs while no task does, such as the reader, within `room`.
    pub(crate) fn make_room(&mut self, room: Room) -> RoomMade {
        let outside = self.outside();
        self.state.seats.room_for_one(room, outside)
    }

    /// Room for one session that holds no seat and may run beside busy seats, such as a reviewer, within `room`.
    pub(crate) fn make_room_beside(&mut self, room: Room) -> RoomMade {
        let outside = self.outside();
        self.state.seats.room_beside(room, outside)
    }

    /// What the session of `seat` needs to take `task` from the commit its run names: its tools and model; none unless the change has such a task.
    pub(crate) fn start_of(&self, task: TaskId, seat: SeatId) -> Option<TaskStart> {
        let slot = self.in_slot()?;
        let run = slot.run(task).ok()?;
        let (input, kept) = match run.state() {
            TaskState::NeedsSeat { current, kept } | TaskState::Working { current, kept, .. } => {
                (current.clone(), *kept)
            }
            _ => return None,
        };
        let direction = run.entry().direction();
        let stage = slot.change.stage_of(task, slot.tasks)?;
        let model = self.model_of(task)?;
        // Every layer's worker hands its result back with `done`, and only a carry back and the work that writes the design edit it.
        let design = match run.design_work() {
            Some(work) if !work.writes() => Some(DesignAccess::Reads),
            Some(_) => Some(DesignAccess::Edits),
            None => (direction == Direction::Back).then_some(DesignAccess::Edits),
        };
        Some(TaskStart {
            task,
            seat,
            input,
            kept,
            model,
            design,
            omit_project_instructions: stage.layer.facts().omit_project_instructions,
        })
    }

    /// The next model tier `task` may escalate to on hitting [`TASK_SEND_BACKS`]: `None` when it has already escalated [`MODEL_ESCALATIONS`] times, runs on a pinned named model, or is at the strongest tier.
    fn next_escalation_tier(&self, task: TaskId) -> Option<Tier> {
        let slot = self.in_slot()?;
        let change = slot.change;
        let run = slot.run(task).ok()?;
        if run.escalations >= MODEL_ESCALATIONS {
            return None;
        }
        let stage = change.stage_of(task, slot.tasks)?;
        if change.model.is_some() || change.models.contains_key(stage.layer.name()) {
            return None;
        }
        Self::effective_tier(run, stage).and_then(Tier::next)
    }

    /// The seat the schedule named for `task`, a task that needs a seat, takes it in the same move: what its session needs.
    pub(crate) fn seated(&mut self, task: TaskId, seat: SeatId) -> TaskStart {
        let start = self.start_of(task, seat);
        let state = &mut self.state;
        let Some(start) = start else {
            unreachable!("the schedule seats only a task of the running change that needs a seat");
        };
        let briefed_rows: BTreeSet<(TaskId, RowId)> = state
            .tasks
            .reported_rows()
            .filter(|&(reporter, _)| reporter != task)
            .map(|(reporter, row)| (reporter, row.id()))
            .collect();
        let updated = state.tasks.update(task, &mut state.clock, |run| {
            let kept = start.kept;
            run.enter(TaskState::Working {
                seat,
                current: start.input.clone(),
                kept,
            });
            run.briefed_rows = briefed_rows;
            run.held_seat = true;
        });
        let Some(()) = updated else {
            unreachable!("the schedule seats only a task of the running change that needs a seat");
        };
        start
    }

    /// The change's part of `task`'s brief, read off the owner: the edits, intents, open rows and findings it carries, the batch it decides, and its layer's brief.
    ///
    /// # Errors
    /// The project or the layer fails.
    pub fn brief(
        &self,
        engine: &Engine,
        repository: &Repository,
        task: TaskId,
    ) -> Result<BriefText, CarryError> {
        let read = StateRead::new(&self.state);
        let (context, slot) = Context::of(&read, repository, task)?;
        let change = slot.change;
        let run = slot
            .run(task)
            .map_err(|why| CarryError(Carried::Nothing(why)))?;
        let tree = repository.at(run.state().current().unwrap_or(slot.accepted))?;
        let one = run.entry();
        if let Some(audit) = one.audit() {
            let mut brief = audit_brief(engine, &slot, &context, &tree, task, run, audit)?;
            run.mention_draft(&mut brief);
            run.mention_sent_back(&mut brief);
            return Ok(brief);
        }
        let note = change.ask().rerun().and_then(|rerun| rerun.note.clone());
        let blocked_note = run.blocked_note.clone();
        let kept_met = run.kept_met.clone();
        let intents: Vec<&fair_base::SentWords> = if change.ask().carries_edit() {
            self.state.edit.editing.intents()
        } else {
            Vec::new()
        };
        let batch = one.batch().map(|batch| batch.text().clone());
        let extended = self.extended_lines(repository)?;
        let open = change.open_rows(repository)?;
        let kinds = engine.row_kinds();
        let patches = edit_patches(repository, change.ask().edits())?;
        with_input(
            engine,
            (&change.plan, slot.tasks),
            &context,
            &tree,
            task,
            |layer, seen, staged| {
                let mut brief = layered(layer, layer.brief(&seen.facts))?;
                if let crate::Ask::Discovery(found) = change.ask() {
                    append_discovery(&mut brief, repository, found)?;
                }
                run.mention_draft(&mut brief);
                append_brief_notes(&mut brief, note.as_ref(), &blocked_note, &intents);
                if let Some(met) = &kept_met {
                    brief.push_own(crate::kept::kept_words(met));
                }
                let mut part = fair_base::CitedText::<fair_lang::FindingCites>::from(&extended);
                part = append_edit_patches(part, seen.facts.edits.as_slice(), &patches);
                if !seen.ties_edited.is_empty() {
                    let rendered = bounded_lines(
                        &seen.ties_edited.to_string(),
                        MAX_TIES_LINES,
                        "moved tie rows",
                    );
                    part = part.text(&format!(
                        "\nThese rows of the ties table, of this task's nodes, moved in this change's edit:\n{rendered}"
                    ));
                }
                if seen.facts.why.contains(&TaskWhy::Forced) {
                    part = part.text("\nThis task was asked for again: carry every node of its units against their files, not only what changed.\n");
                }
                brief.push_own(fair_base::said!(part));
                let (judged, kept): (Vec<&Row>, Vec<&Row>) =
                    (seen.rows.iter()).partition(|row| open.worker_judges(&row.id(), &kinds));
                let (then_judged, then_kept) = then_rows(run);
                list_rows(
                    &mut brief,
                    (
                        "you judge, one per line: its id, which `finding` closes it by,",
                        then_judged,
                    ),
                    &judged,
                );
                list_rows(
                    &mut brief,
                    (
                        "a recheck or a person closes, one per line: its id,",
                        then_kept,
                    ),
                    &kept,
                );
                if let Some(batch) = &batch {
                    brief.push_own(fair_base::said!("\n"));
                    brief.push_own(batch.clone());
                    brief.push_own(fair_base::said!("\n"));
                }
                append_worker_checks_brief(
                    &mut brief, engine, change, slot.tasks, staged, &tree, task, layer, seen, run,
                );
                run.mention_sent_back(&mut brief);
                Ok(brief)
            },
        )
    }
}

impl StateRead<'_> {
    /// Reads the first report on `task` that waits in the state, off the owner: the row's place named against the task's design, the hold whose node it names, the rows the task's brief lists for a close, and for a row that asks an edit of an output, the unit it wakes with what each waiting task's units give and need; a refusal goes back to the worker.
    pub(crate) fn read_report(
        &self,
        engine: &Engine,
        repository: &Repository,
        task: TaskId,
    ) -> Result<Result<ReportRead, ReportRefused>, CarryError> {
        let (change, tasks) = self
            .change_for_task(task)
            .map_err(|why| CarryError(Carried::Nothing(why)))?;
        let context = Context::of_change(self, repository, change)?;
        let run = tasks
            .get(task)
            .ok_or(CarryError(Carried::Nothing(StateFound(
                StateFoundKind::NoTask,
            ))))?;
        let (Some(current), Some(report)) = (run.state().current(), run.report()) else {
            return Err(CarryError(Carried::Nothing(StateFound(
                StateFoundKind::Task(run.state().clone()),
            ))));
        };
        let tree = repository.at(current)?;
        let at = engine.read(tree.at()?, self.found());
        let mut report = match report.clone() {
            Report::Diagnostic { evidence, text } => {
                let row = match run.diagnostic_row(&evidence, text.into()) {
                    Ok(row) => row,
                    Err(why) => return Ok(Err(why)),
                };
                ReportedAs::Opens(row)
            }
            Report::Close { key, reason } => {
                let listed = with_input(
                    engine,
                    (&change.plan, tasks),
                    &context,
                    &tree,
                    task,
                    |_, seen, _| Ok(seen.rows.iter().any(|row| row.id() == key)),
                )?;
                let open = change.open_rows(repository)?;
                if !listed || !open.worker_judges(&key, &engine.row_kinds()) {
                    return Ok(Err(ReportRefused(ReportRefusedKind::NotListed(key))));
                }
                ReportedAs::Closes(key, reason.into())
            }
            Report::Open {
                at: place,
                targets,
                kind,
                text,
                suggested,
            } => {
                // A worker who writes the design speaks of it as its result leaves it, with the nodes it added. Text that the language does not take sends the result back by itself.
                let left = match run.handed() {
                    Some(handed) if run.design_work().is_some_and(DesignWork::writes) => {
                        trees::brought(&tree, WrittenBy::Moved, &handed.diff)?.ok()
                    }
                    _ => None,
                };
                let spoken_over = left.as_ref().unwrap_or(&tree);
                let place = match name_place(&spoken_over.at()?, place.place(), kind, &targets)? {
                    Ok(place) => place,
                    Err(refused) => return Ok(Err(refused)),
                };
                let suggested = fair_base::CitedText::from(&fair_base::WordsOf::<
                    fair_lang::FindingCites,
                    fair_base::Sent,
                >::from(suggested));
                ReportedAs::Opens(
                    reported(spoken_over, place, kind, (text.into(), suggested))?
                        .targeting(targets),
                )
            }
        };
        let mut placed = Growth::default();
        // What a critic finds wakes no other work: it goes to the worker who takes it up.
        let is_critic = matches!(run.entry().audit(), Some(AuditTask::Critic { .. }))
            || run.design_work() == Some(DesignWork::Critique);
        if !is_critic
            && let ReportedAs::Opens(row) = &report
            && row.kind().disagrees()
            && let Some(node) = row.at().node()
        {
            match placed_report(change, tasks, &at, &tree, task, node)? {
                PlacedReport::Opens => {}
                PlacedReport::Wakes(grown) => {
                    report = ReportedAs::Wakes;
                    placed = grown;
                }
                PlacedReport::Refused(why) => return Ok(Err(why)),
            }
        }
        let growth = if is_critic {
            Growth::default()
        } else if matches!(report, ReportedAs::Wakes) {
            placed
        } else if let ReportedAs::Opens(row) = &report
            && (row.kind().concrete_edit() || row.kind().unsatisfiable())
        {
            report_finding_growth(engine, change, tasks, &context, &tree, &at, task, run, row)?
        } else {
            Growth::default()
        };
        Ok(Ok(ReportRead {
            task,
            report,
            growth,
        }))
    }
}

/// Computes `finding_growth` for a `CONCRETE_EDIT_NEEDED` or `UNSATISFIABLE` worker report,
/// omitting same-deliverable unowned sibling paths on forward-carry `CONCRETE_EDIT_NEEDED` reports
/// so `judge` negotiates them as park-and-wake blocks (ordering the owner BEFORE the requester).
#[expect(
    clippy::too_many_arguments,
    reason = "reads task context and revision already opened by read_report"
)]
fn report_finding_growth(
    engine: &Engine,
    change: &crate::change::Change<Plan>,
    tasks: &Tasks,
    context: &Context,
    tree: &fair_project::Snapshot<'_>,
    at: &Revision<'_>,
    task: TaskId,
    run: &TaskRun,
    row: &Row,
) -> Result<Growth, CarryError> {
    let project = tree.at()?;
    let ties = project.ties_at().map_err(trees::unreadable)?;
    let stage = change.stage_of(task, tasks);
    let resolver = crate::input::RowPathResolver::for_stage(project.design(), stage);
    let mut paths = resolver.resolve(ties, stage, row, row.targets().is_some());
    if row.kind().concrete_edit() && run.entry().direction().is_carry() {
        let grant = with_input(
            engine,
            (&change.plan, tasks),
            context,
            tree,
            task,
            |_, seen, _| Ok(effective_grant(seen, run)),
        )?;
        let sibling_paths = change
            .plan
            .same_deliverable_sibling_paths(&paths, task, &grant, tasks);
        paths.retain(|p| {
            !resolver.path_in_set(p, |candidate| {
                sibling_paths.contains(candidate)
                    || grant.iter().any(|entry| entry.covers(candidate))
            })
        });
    }
    if paths.is_empty() {
        Ok(Growth::default())
    } else {
        Ok(change
            .plan
            .finding_growth(at, &paths, &[], task, tasks)
            .map_err(CarryError::from_schedule)?
            .0)
    }
}

/// Maximum bytes of an individual file diff inlined in a worker brief.
const MAX_PATCH_BYTES: usize = 4_000;
/// Maximum total bytes of file diffs inlined across all edited files in a single worker brief.
const MAX_TOTAL_PATCH_BYTES: usize = 16_000;
/// Maximum hunk header lines included when summarizing an oversized file diff.
const MAX_HUNK_HEADERS: usize = 15;
/// Maximum moved tie rows listed inline in a worker brief.
const MAX_TIES_LINES: usize = 40;
/// Maximum open rows listed inline per group in a worker brief.
const MAX_LISTED_ROWS: usize = 40;

/// Renders `patch` inline when it fits within `MAX_PATCH_BYTES` and `*budget`, or summarizes it by added/removed line counts and hunk headers so large refactors do not overflow MCP tool output limits.
fn bounded_patch(patch: &str, budget: &mut usize) -> String {
    let limit = (*budget).min(MAX_PATCH_BYTES);
    if patch.len() <= limit {
        *budget = budget.saturating_sub(patch.len());
        return format!("```diff\n{patch}```\n");
    }
    let mut added = 0usize;
    let mut removed = 0usize;
    let mut hunks = Vec::new();
    for line in patch.lines() {
        if line.starts_with("@@") {
            if hunks.len() < MAX_HUNK_HEADERS {
                hunks.push(line);
            }
        } else if line.starts_with('+') && !line.starts_with("+++") {
            added += 1;
        } else if line.starts_with('-') && !line.starts_with("---") {
            removed += 1;
        }
    }
    let mut out = format!(
        "(diff omitted for brevity: +{added}/-{removed} lines, {} bytes; read the file directly in your worktree)\n",
        patch.len()
    );
    if !hunks.is_empty() {
        out.push_str("```diff\n");
        for hunk in &hunks {
            out.push_str(hunk);
            out.push('\n');
        }
        out.push_str("```\n");
    }
    out
}

/// Appends hand-edited file notices and bounded diffs to `part`.
fn append_edit_patches(
    mut part: fair_base::CitedText<fair_lang::FindingCites>,
    edits: &[fair_layer::HandEdit<'_>],
    patches: &BTreeMap<RepoPath, fair_project::DiffText>,
) -> fair_base::CitedText<fair_lang::FindingCites> {
    let mut patch_budget = MAX_TOTAL_PATCH_BYTES;
    for edit in edits {
        let done = if edit.added() {
            "added"
        } else if edit.removed() {
            "removed"
        } else {
            "edited"
        };
        part = (part.text(&format!("\nA person {done} ")))
            .cite(fair_base::Cited::from(edit.path().clone()))
            .text(" in this change's edit.\n");
        if let Some(patch) = patches.get(edit.path()) {
            part = part.text(&bounded_patch(&patch.to_string(), &mut patch_budget));
        }
    }
    part
}

/// Truncates multi-line text to `max_lines`, appending a count of omitted lines.
fn bounded_lines(text: &str, max_lines: usize, label: &str) -> String {
    use std::fmt::Write as _;

    let total = text.lines().count();
    if total <= max_lines {
        return text.to_owned();
    }
    let mut out = String::new();
    for line in text.lines().take(max_lines) {
        out.push_str(line);
        out.push('\n');
    }
    let omitted = total - max_lines;
    let _ = writeln!(out, "... ({omitted} more {label} omitted for brevity)");
    out
}

/// What a brief says to do with the open rows that the worker of `run` judges, and with those that it does not.
fn then_rows(run: &TaskRun) -> (&'static str, &'static str) {
    if run.design_work().is_none_or(DesignWork::writes) {
        (
            "Where a row is right, change this task's output so it no longer holds, and close the row by its id, saying what changed. Where it is wrong, close it saying why. Otherwise leave it open: nothing waits on it.\n",
            "Where one of these is right, change this task's output so it no longer holds. Do not close them yourself.\n",
        )
    } else {
        (
            "These are known, so do not report one again. Close one by its id only where it no longer holds, saying which line answers it.\n",
            "These are known too. Do not report one again, and do not close them yourself.\n",
        )
    }
}

/// Adds to `brief` the open rows `rows` on a task's work that `head` says who closes, one per line, each by its id with what it says and the edit it suggests where it has one, then `then`; nothing for no rows.
fn list_rows(brief: &mut BriefText, (head, then): (&str, &str), rows: &[&Row]) {
    if rows.is_empty() {
        return;
    }
    brief.push_own(fair_base::said!(&format!(
        "\nOpen rows on this task's work that {head} what it says, and the edit it suggests where it has one.\n"
    )));
    for row in rows.iter().take(MAX_LISTED_ROWS) {
        brief.push_own(fair_base::said!(&format!("- row `{}`: ", row.id())));
        brief.push_own(row.text().clone());
        if let Some(targets) = row.targets() {
            for path in targets {
                brief.push_own(fair_base::said!(&format!(" Additional file `{path}`.")));
            }
        }
        if !row.suggested().text().is_empty() {
            brief.push_own(fair_base::said!(" Suggested edit: "));
            brief.push_own(row.suggested().clone());
        }
        brief.push_own(fair_base::said!("\n"));
    }
    if rows.len() > MAX_LISTED_ROWS {
        let omitted = rows.len() - MAX_LISTED_ROWS;
        brief.push_own(fair_base::said!(&format!(
            "- ... ({omitted} more open rows omitted for brevity; fixing the underlying files or design closes them on recheck)\n"
        )));
    }
    brief.push_own(fair_base::said!(then));
}

/// The row a worker's report of `kind` at `place`, saying `text` and suggesting `suggested`, opens over `tree`: an `unchanged` answer on a node keeps the node's fold it was given at, which a person's agreement stamps at, and any other report keeps its kind and a record of its place, which its land takes again of the tree it lands ([`fair_propagate::Row::landed_at`]).
fn reported(
    tree: &fair_project::Snapshot<'_>,
    place: fair_layer::RowAt,
    kind: fair_base::ReportKind,
    (text, suggested): (
        fair_base::SentWords,
        fair_base::CitedText<fair_lang::FindingCites>,
    ),
) -> Result<fair_propagate::Row, CarryError> {
    let fold = match place.node().filter(|_| kind.unchanged()) {
        Some(node) => (tree.at()?.ties_at().map_err(trees::unreadable)?).fold(node),
        None => None,
    };
    if let Some(fold) = fold {
        let noted = Noted::new(&kinds::UNCHANGED, place, kind.into(), text.into());
        return Ok(fair_propagate::row_of_noted(
            &noted.detailed(&fold).suggesting(suggested),
        ));
    }
    let noted = Noted::new(&kinds::REPORTED, place, kind.into(), text.into());
    let row = fair_propagate::row_of_noted(&noted.detailed(&kind).suggesting(suggested));
    Ok(row.spoken_at(tree)?)
}

/// What a disagreement report on a node comes to when the node is placed in files no item realizes it in.
enum PlacedReport {
    /// It is not so placed, or nothing that takes findings writes those files: the row opens.
    Opens,
    /// The tasks that write those files carry the node: no row opens.
    Wakes(Growth),
    /// The reporting task writes those files itself.
    Refused(ReportRefused),
}

/// What the report on `node` from `task` comes to, over `at`, the revision of `tree`: the files of each unit that reads the node and whose layer finds the node unrealized there ([`StageAt::unrealized`]).
fn placed_report(
    change: &crate::change::Change<Plan>,
    tasks: &Tasks,
    at: &Revision<'_>,
    tree: &fair_project::Snapshot<'_>,
    task: TaskId,
    node: NodeKey,
) -> Result<PlacedReport, CarryError> {
    let project = tree.at()?;
    let mut paths: Vec<RepoPath> = Vec::new();
    for stage_at in at.stages() {
        let (_, units) = layered(stage_at.as_ref(), stage_at.units())?;
        for (key, unit) in units {
            if !unit.nodes().any(|read| read == node) {
                continue;
            }
            let lacks = layered(stage_at.as_ref(), stage_at.unrealized(key))?;
            if lacks.nodes.contains(&node) {
                paths
                    .extend((unit.outputs().iter()).filter_map(|output| output.as_file().cloned()));
            }
        }
    }
    if paths.is_empty() {
        return Ok(PlacedReport::Opens);
    }
    if let Some(AuditTask::Consolidate { files, .. }) = tasks.task(task).and_then(|t| t.audit())
        && let Some(label) = project.design().label(node)
        && let Some(path) = paths.iter().find(|path| files.contains(path))
    {
        return Ok(PlacedReport::Refused(ReportRefused(
            ReportRefusedKind::Placed {
                node: label.clone(),
                path: path.clone(),
            },
        )));
    }
    let changed = [fair_base::PartKey::Section(node)];
    let growth = |paths: &[RepoPath]| {
        (change.plan)
            .finding_growth(at, paths, &changed, task, tasks)
            .map_err(CarryError::from_schedule)
    };
    let (grown, own) = growth(&paths)?;
    if own && let Some(label) = project.design().label(node) {
        for path in &paths {
            if growth(std::slice::from_ref(path))?.1 {
                return Ok(PlacedReport::Refused(ReportRefused(
                    ReportRefusedKind::Placed {
                        node: label.clone(),
                        path: path.clone(),
                    },
                )));
            }
        }
    }
    Ok(if grown.is_empty() {
        PlacedReport::Opens
    } else {
        PlacedReport::Wakes(grown)
    })
}

impl Carrying {
    /// The first report on `task` that waits in the state is taken, read over the state as it stands: the row waits for the change's end, its wake joins the plan in order, or the close waits for the land; or, as `read` gives none, it was refused.
    pub(crate) fn report_taken(
        &mut self,
        task: TaskId,
        read: Option<ReportRead>,
    ) -> Option<ReportTaken> {
        let state = &mut self.state;
        let outcome = state.tasks.update(task, &mut state.clock, |run| {
            if !run.reports.is_empty() {
                run.reports.remove(0);
                run.reports_read = run.reports_read.saturating_add(1);
            }
            let ReportRead { report, growth, .. } = read?;
            Some(match report {
                ReportedAs::Closes(key, reason) => {
                    run.closes.insert(key, reason);
                    (ReportTaken::Closes, Growth::default())
                }
                ReportedAs::Wakes => (ReportTaken::Woke, growth),
                ReportedAs::Opens(row) => {
                    run.rows.push(row.clone());
                    (
                        ReportTaken::Opened {
                            row,
                            woke: Vec::new(),
                        },
                        growth,
                    )
                }
            })
        })?;
        let (mut taken, growth) = outcome?;
        match &mut taken {
            ReportTaken::Opened { woke, .. } => *woke = self.grow(growth),
            ReportTaken::Woke => {
                self.grow(growth);
            }
            ReportTaken::Closes => {}
        }
        Some(taken)
    }

    /// The report `of` on `task` was refused for `why`. Where its worker handed a result in already, that result goes back with the refusal.
    pub(crate) fn report_sends_back(
        &mut self,
        task: TaskId,
        of: FindingNumber,
        why: &ReportRefused,
    ) {
        let state = &mut self.state;
        state.tasks.update(task, &mut state.clock, |run| {
            if run.handed.is_some() {
                run.reports_refused.push(fair_base::said!(
                    fair_base::CitedText::new()
                        .text(&format!("Your finding {of} was refused: "))
                        .then(why)
                        .text(". Report it again if it still holds, then submit again.")
                ));
            }
        });
    }

    /// The running change's plan takes `growth`, each new task a part of its own that waits: the tasks woken. It moves the tasks it joins, adds or makes wait, and the plan's tiles and reads, which the slot holds and saves none of.
    fn grow(&mut self, growth: Growth) -> Vec<TaskId> {
        if growth.is_empty() {
            return Vec::new();
        }
        let state = &mut self.state;
        let crate::slot::Slot::Running(change) = state.slot.edit(&mut state.clock) else {
            return Vec::new();
        };
        let woke = change
            .plan
            .grow(growth, &mut state.tasks.moving(&mut state.clock));
        if !state.accepts.audited.is_empty() {
            let reopen: Vec<StageKey> = state
                .accepts
                .audited
                .iter()
                .filter_map(|(stage, progress)| {
                    (*progress == AuditProgress::Done
                        && state.accepts.audit_cycle(stage) < crate::audit::MAX_AUDIT_CYCLES
                        && !change.plan.stage_ready_for_audit(stage, &state.tasks))
                    .then_some(stage.clone())
                })
                .collect();
            if !reopen.is_empty() {
                let accepts = state.accepts.edit(&mut state.clock);
                for stage in reopen {
                    let cycle = accepts.audit_cycle(&stage).max(1);
                    accepts.audit_cycles.insert(stage.clone(), cycle);
                    accepts.audited.remove(&stage);
                    accepts.audit_candidates.insert(stage);
                }
            }
        }
        woke
    }
}

/// Formats a cycle diagnostic naming every task in `cycle`.
fn cycle_stuck_words(cycle: &[TaskId]) -> crate::LayerWords {
    let chain: Vec<String> = cycle.iter().map(ToString::to_string).collect();
    fair_base::said!(&format!(
        "Cross-tile seam request would form a dependency cycle ({}); resolve the mutual dependency manually.",
        chain.join(" -> ")
    ))
}

/// Formats a cycle note for a `SentBack` refusal when a cyclic sibling seam can still wake after
/// the submitting task fixes its own errors and lands first.
fn deferred_cycle_send_back_words(cycle: &[TaskId]) -> crate::LayerWords {
    let chain: Vec<String> = cycle.iter().map(ToString::to_string).collect();
    fair_base::said!(&format!(
        "Cross-tile seam request would form a dependency cycle ({}) before this task lands; fix the errors below so your edits can land first and wake the sibling afterward.",
        chain.join(" -> ")
    ))
}

/// Whether `tile` may be woken by a finding once more: its tasks a finding woke, accepted or
/// open, are fewer than `UPSTREAM_BLOCKS`.
fn takes_found(tasks: &Tasks, tile: &TileKey) -> bool {
    let found = |run: &TaskRun| run.entry().why().contains(&TaskWhy::Found);
    let accepted = tasks
        .accepted_on(tile)
        .filter(|(_, run)| found(run))
        .count();
    let open = (tasks.open())
        .filter(|(_, run)| run.entry().tile_key() == tile && found(run))
        .count();
    accepted + open < UPSTREAM_BLOCKS as usize
}

/// Queues post-accept `Found` wakes for downstream sibling tiles when `upstream_growth` hit a
/// dependency cycle on `other_paths`, every failing path resolves to a sibling tile below the
/// `UPSTREAM_BLOCKS` wake cap, and records `unowned` diagnostics for the woken tiles.
fn defer_cyclic_unowned_siblings(
    slot: &crate::change::InSlot<'_>,
    task: TaskId,
    other_paths: &[RepoPath],
    unowned: &[crate::LayerWords],
    grows: &mut fair_schedule::Grows,
    woke_notes: &mut Vec<(TileKey, crate::LayerWords)>,
) -> bool {
    let Some(tiles) = slot.change.plan.add_all_downstream_sibling_wakes(
        other_paths,
        task,
        slot.tasks,
        |tile| takes_found(slot.tasks, tile),
        grows,
    ) else {
        return false;
    };
    for tile in tiles {
        for line in unowned {
            woke_notes.push((tile.clone(), line.clone()));
        }
    }
    true
}

/// Builds a `JudgeOut::Verdict` with `Verdict::Stuck { refused }`.
fn stuck_verdict(task: TaskId, refused: Vec<crate::LayerWords>) -> JudgeOut {
    JudgeOut::Verdict(Box::new(Judged {
        task,
        discoveries: Vec::new(),
        verdict: Verdict::Stuck { refused },
        merged: None,
        written: Vec::new(),
        carried: BTreeMap::new(),
        overlaps: Vec::new(),
        summary: fair_base::SentWords::default(),
        woken: Woken::default(),
        growth: Growth::default(),
        audit: AuditOutcome::None,
        pending_seam_rows: BTreeMap::new(),
        accept_writes: Vec::new(),
        acceptor_runs_docs: false,
        woke_notes: Vec::new(),
    }))
}

/// Sibling seam request whose pre-accept wake would form a dependency cycle because the cited
/// sibling structurally depends on the submitting task.
struct DeferredSeamCycle {
    target_paths: Vec<RepoPath>,
    cycle_refused: Vec<crate::LayerWords>,
    send_back_refused: Vec<crate::LayerWords>,
    pending_seam_rows: BTreeMap<RowId, BTreeSet<RepoPath>>,
}

/// Outcome of checking `run.rows` for same-deliverable sibling `CONCRETE_EDIT_NEEDED` findings.
enum SeamCheck {
    /// Immediate pre-accept decision: park & wake owner (`Blocked`), or `Verdict::Stuck` when
    /// `UPSTREAM_BLOCKS` is exceeded.
    Stop(JudgeOut),
    /// Waking the cited sibling before `task` would close a dependency cycle. `judge` checks the
    /// built result: an empty non-consolidator result sticks immediately on `cycle_refused`, a
    /// failing worker result sends back with `send_back_refused` prepended (while a failing
    /// workerless result sticks on `cycle_refused`), and a passing result (including an empty
    /// consolidator result) lands first and wakes `target_paths` afterward.
    DeferredCycle(DeferredSeamCycle),
    /// Every cited sibling owner already waits on `task`, so a passing result holds and records
    /// `pending_seam_rows`, pure sibling seam rows to clear once those waiting owners accept, while
    /// a refused one parks as `ahead` says: behind the cited units, woken as tasks of the owners'
    /// tiles that run ahead of it with the asks in their briefs.
    WaitingOwners {
        pending_seam_rows: BTreeMap<RowId, BTreeSet<RepoPath>>,
        ahead: Option<Box<BlockedUpstream>>,
    },
}

/// Formats a cross-tile seam note handed to a parked sibling's owner in `blocked_note`.
fn format_seam_note(task: TaskId, sibling_paths: &[RepoPath], row: &Row) -> crate::LayerWords {
    let mut note =
        fair_base::CitedText::new().text(&format!("Cross-tile seam requested by {task} in "));
    for (idx, path) in sibling_paths.iter().enumerate() {
        if idx > 0 {
            note = note.text(", ");
        }
        note = note.cite(fair_base::Cited::from(path.clone()));
    }
    note = note.text(": ").then(row.text());
    if !row.suggested().text().is_empty() {
        note = note.text(" Suggested edit: ").then(row.suggested());
    }
    fair_base::said!(note)
}

/// One `CONCRETE_EDIT_NEEDED` row that cited unowned sibling paths, with its resolved sibling
/// targets and formatted seam note.
struct SiblingSeamRow {
    row: Row,
    sibling_paths: Vec<RepoPath>,
    note: crate::LayerWords,
}

/// Collected sibling seam targets, per-row metadata, and pure-seam tracking rows for a task's
/// reported rows.
struct SiblingSeams {
    target_paths: Vec<RepoPath>,
    rows: Vec<SiblingSeamRow>,
    pending_seam_rows: BTreeMap<RowId, BTreeSet<RepoPath>>,
}

/// Scans `rows` for `CONCRETE_EDIT_NEEDED` findings citing unowned sibling paths.
fn collect_sibling_seams(
    slot: &crate::change::InSlot<'_>,
    context: &Context<'_>,
    input_at: &Revision<'_>,
    task: TaskId,
    grant: &[RepoEntry],
    rows: &[Row],
) -> Result<SiblingSeams, CarryError> {
    let (change, tasks) = (slot.change, slot.tasks);
    let ties = input_at.at().ties_at().map_err(trees::unreadable)?;
    let stage = change.stage_of(task, tasks);
    let resolver = crate::input::RowPathResolver::for_stage(input_at.at().design(), stage);
    let mut out = SiblingSeams {
        target_paths: Vec::new(),
        rows: Vec::new(),
        pending_seam_rows: BTreeMap::new(),
    };
    let mut impure_row_ids: BTreeSet<RowId> = BTreeSet::new();
    for row in rows {
        if !row.kind().concrete_edit() {
            continue;
        }
        let cited = resolver.resolve(ties, stage, row, true);
        let sibling_paths = change
            .plan
            .same_deliverable_sibling_paths(&cited, task, grant, tasks);
        let row_id = row.id();
        if sibling_paths.is_empty() {
            impure_row_ids.insert(row_id.clone());
            out.pending_seam_rows.remove(&row_id);
            continue;
        }
        let all_written = sibling_paths
            .iter()
            .all(|p| change.plan.has_written_seam_owner(p, task, tasks));
        let pure = all_written
            && !impure_row_ids.contains(&row_id)
            && context.open.get(&row_id).is_none()
            && stage.is_some_and(|stage| {
                let direct = resolver.resolve(ties, Some(stage), row, false);
                resolver.is_pure_sibling_seam(change.plan.works(), stage, &direct, &cited, |p| {
                    sibling_paths.contains(p) || grant.iter().any(|entry| entry.covers(p))
                })
            });
        if pure {
            out.pending_seam_rows
                .entry(row_id.clone())
                .or_default()
                .extend(sibling_paths.iter().cloned());
        } else {
            impure_row_ids.insert(row_id.clone());
            out.pending_seam_rows.remove(&row_id);
        }
        for path in &sibling_paths {
            if !out.target_paths.contains(path) {
                out.target_paths.push(path.clone());
            }
        }
        let note = format_seam_note(task, &sibling_paths, row);
        out.rows.push(SiblingSeamRow {
            row: row.clone(),
            sibling_paths,
            note,
        });
    }
    Ok(out)
}

/// Extends `pending_seam_rows` at accept time with pure intra-change `CONCRETE_EDIT_NEEDED` rows
/// whose cited paths are all written by unstarted follow-up tasks in this change (waiting tasks
/// or tasks woken / born in accept-time `growth`, such as cross-stage same-deliverable tasks,
/// `skeleton` -> `bodies`, or downstream cross-kind `adapters`), leaving rows already tracked by
/// `sibling_seam_block` untouched.
fn collect_followup_seam_rows(
    slot: &crate::change::InSlot<'_>,
    context: &Context<'_>,
    input_at: &Revision<'_>,
    task: TaskId,
    grant: &[RepoEntry],
    growth: &Growth,
    pending_seam_rows: &mut BTreeMap<RowId, BTreeSet<RepoPath>>,
) -> Result<(), CarryError> {
    let (change, tasks) = (slot.change, slot.tasks);
    let Some(stage) = change.stage_of(task, tasks) else {
        return Ok(());
    };
    let Some(rows) = tasks.get(task).map(|run| run.rows.as_slice()) else {
        return Ok(());
    };
    let ties = input_at.at().ties_at().map_err(trees::unreadable)?;
    let resolver = crate::input::RowPathResolver::for_stage(input_at.at().design(), Some(stage));
    let mut additions: BTreeMap<RowId, BTreeSet<RepoPath>> = BTreeMap::new();
    let mut impure_row_ids: BTreeSet<RowId> = BTreeSet::new();
    for row in rows {
        if !row.kind().concrete_edit() {
            continue;
        }
        let row_id = row.id();
        if pending_seam_rows.contains_key(&row_id) {
            continue;
        }
        let cited = resolver.resolve(ties, Some(stage), row, true);
        let followup_paths = change
            .plan
            .intra_change_followup_paths(&cited, task, grant, growth, tasks);
        if followup_paths.is_empty() {
            impure_row_ids.insert(row_id.clone());
            additions.remove(&row_id);
            continue;
        }
        let pure = !impure_row_ids.contains(&row_id) && context.open.get(&row_id).is_none() && {
            let direct = resolver.resolve(ties, Some(stage), row, false);
            resolver.is_pure_sibling_seam(change.plan.works(), stage, &direct, &cited, |p| {
                followup_paths.contains(p) || grant.iter().any(|entry| entry.covers(p))
            })
        };
        if pure {
            additions.entry(row_id).or_default().extend(followup_paths);
        } else {
            impure_row_ids.insert(row_id.clone());
            additions.remove(&row_id);
        }
    }
    pending_seam_rows.extend(additions);
    Ok(())
}

/// Consumed rows and note deliveries partitioned out of blocking sibling seam rows.
struct RoutedBlockingSeams {
    consumed_rows: Vec<Row>,
    seam_notes: Vec<crate::LayerWords>,
    dep_tile_notes: Vec<(TileKey, crate::LayerWords)>,
    extra_notes: Vec<(TaskId, crate::LayerWords)>,
}

/// Routes sibling seam rows touching `grew_tiles` into consumed rows, per-dep tile notes, and
/// direct `extra_notes` for any waiting sibling tiles co-cited by the same consumed row.
fn route_blocking_seam_rows(
    plan: &fair_schedule::Plan,
    tasks: &Tasks,
    task: TaskId,
    grew_tiles: Vec<TileKey>,
    seam_rows: Vec<SiblingSeamRow>,
) -> RoutedBlockingSeams {
    let grew_set: BTreeSet<TileKey> = grew_tiles.into_iter().collect();
    let mut consumed_rows = Vec::new();
    let mut seam_notes = Vec::new();
    let mut dep_tile_notes = Vec::new();
    let mut extra_notes = Vec::new();
    for seam_row in seam_rows {
        let row_tiles = plan.candidate_tiles_for_paths(&seam_row.sibling_paths, task, tasks);
        let (blocking_tiles, waiting_tiles): (Vec<_>, Vec<_>) = row_tiles
            .into_iter()
            .partition(|tile| grew_set.contains(tile));
        if blocking_tiles.is_empty() {
            continue;
        }
        consumed_rows.push(seam_row.row);
        seam_notes.push(seam_row.note.clone());
        for tile in blocking_tiles {
            dep_tile_notes.push((tile, seam_row.note.clone()));
        }
        for tile in waiting_tiles {
            for waiting_id in tasks.graph().waiting_on_tile(&tile) {
                if waiting_id != task {
                    extra_notes.push((waiting_id, seam_row.note.clone()));
                }
            }
        }
    }
    RoutedBlockingSeams {
        consumed_rows,
        seam_notes,
        dep_tile_notes,
        extra_notes,
    }
}

/// `task` parked behind the tasks `growth` wakes on `grew_tiles` and the open `existing_deps`, for the asks of `seam_rows`: each row whose owner it waits on is consumed, its note given to that owner.
fn blocked_behind(
    plan: &Plan,
    tasks: &Tasks,
    task: TaskId,
    (growth, grew_tiles, existing_deps): (Growth, Vec<TileKey>, Vec<TaskId>),
    seam_rows: Vec<SiblingSeamRow>,
) -> BlockedUpstream {
    let routed = route_blocking_seam_rows(plan, tasks, task, grew_tiles, seam_rows);
    BlockedUpstream {
        task,
        growth,
        grew_tiles: Vec::new(),
        existing_deps,
        refused: routed.seam_notes,
        dep_tile_notes: routed.dep_tile_notes,
        extra_notes: routed.extra_notes,
        consumed_rows: routed.consumed_rows,
    }
}

/// Where a refused result of `task` goes while every owner of `target_paths`, which `seam_rows` ask edits of, waits on it, over `at`: the result fails without the edits, so the owners cannot take them after it, and `task` parks behind the cited units, woken as tasks of the owners' tiles that run ahead of it with the asks in their briefs. None when nothing can run ahead of it.
fn owners_ahead(
    slot: &crate::change::InSlot<'_>,
    at: &Revision<'_>,
    target_paths: &[RepoPath],
    task: TaskId,
    seam_rows: Vec<SiblingSeamRow>,
) -> Result<Option<Box<BlockedUpstream>>, CarryError> {
    let (plan, tasks) = (&slot.change.plan, slot.tasks);
    let fair_schedule::UpstreamPlan::Ready {
        growth,
        grew_tiles,
        existing_deps,
    } = plan
        .upstream_growth(
            at,
            target_paths,
            task,
            fair_schedule::OwnerTurn::Ahead,
            &BTreeSet::new(),
            tasks,
        )
        .map_err(CarryError::from_schedule)?
    else {
        return Ok(None);
    };
    Ok((!growth.is_empty()).then(|| {
        Box::new(blocked_behind(
            plan,
            tasks,
            task,
            (growth, grew_tiles, existing_deps),
            seam_rows,
        ))
    }))
}

/// Inspects `run.rows` for `ReportKind::CONCRETE_EDIT_NEEDED` findings targeting unowned sibling
/// files inside the same deliverable (crate). When present, returns `SeamCheck::Stop(Blocked)` to
/// park `task` with its worker's edits kept, and wake the owning sibling tile (including an
/// already-settled one), `Verdict::Stuck` if `UPSTREAM_BLOCKS` is exceeded,
/// `SeamCheck::DeferredCycle` if waking the sibling before `task` would close a dependency cycle,
/// or `SeamCheck::WaitingOwners` when every cited owner already waits on `task`.
fn sibling_seam_block(
    engine: &Engine,
    context: &Context<'_>,
    accepted: &fair_project::Snapshot<'_>,
    slot: &crate::change::InSlot<'_>,
    input_at: &Revision<'_>,
    task: TaskId,
    grant: &[RepoEntry],
) -> Result<Option<SeamCheck>, CarryError> {
    let (change, tasks) = (slot.change, slot.tasks);
    let Some(run) = tasks.get(task) else {
        return Ok(None);
    };
    if !run.entry().direction().is_carry() || run.rows.is_empty() {
        return Ok(None);
    }
    let SiblingSeams {
        target_paths,
        rows: seam_rows,
        pending_seam_rows,
    } = collect_sibling_seams(slot, context, input_at, task, grant, &run.rows)?;
    if target_paths.is_empty() {
        return Ok(None);
    }
    let all_notes = || seam_rows.iter().map(|r| r.note.clone());
    if run.reblocks >= UPSTREAM_BLOCKS {
        let mut asked =
            fair_base::CitedText::new().text(&format!("The edits task {task} asked of "));
        for (at, path) in target_paths.iter().enumerate() {
            if at > 0 {
                asked = asked.text(", ");
            }
            asked = asked.cite(fair_base::Cited::from(path.clone()));
        }
        asked = asked.text(&format!(
            " are still open after {UPSTREAM_BLOCKS} rounds. The design decides which side changes, the asker's or the owner's. Each ask, in its asker's words:"
        ));
        let mut refused = vec![fair_base::said!(asked)];
        refused.extend(all_notes());
        return Ok(Some(SeamCheck::Stop(stuck_verdict(task, refused))));
    }
    let empty_grew = BTreeSet::new();
    let accepted_at = engine.read(accepted.at()?, context.found);
    match change
        .plan
        .upstream_growth(
            &accepted_at,
            &target_paths,
            task,
            fair_schedule::OwnerTurn::After,
            &empty_grew,
            tasks,
        )
        .map_err(CarryError::from_schedule)?
    {
        fair_schedule::UpstreamPlan::Cycle(cycle) => {
            let mut refused = vec![cycle_stuck_words(&cycle)];
            refused.extend(all_notes());
            let mut send_back_refused = vec![deferred_cycle_send_back_words(&cycle)];
            send_back_refused.extend(all_notes());
            Ok(Some(SeamCheck::DeferredCycle(DeferredSeamCycle {
                target_paths,
                cycle_refused: refused,
                send_back_refused,
                pending_seam_rows,
            })))
        }
        fair_schedule::UpstreamPlan::Ready {
            growth,
            grew_tiles,
            existing_deps,
        } => {
            if !growth.is_empty() || !existing_deps.is_empty() {
                let blocked = blocked_behind(
                    &change.plan,
                    tasks,
                    task,
                    (growth, grew_tiles, existing_deps),
                    seam_rows,
                );
                return Ok(Some(SeamCheck::Stop(JudgeOut::Blocked(Box::new(blocked)))));
            }
            Ok(Some(SeamCheck::WaitingOwners {
                pending_seam_rows,
                ahead: owners_ahead(slot, &accepted_at, &target_paths, task, seam_rows)?,
            }))
        }
    }
}

/// What a worker wrote in `diff` that `grant` covers, but the tables no worker writes.
fn granted_edits(diff: &Diff, grant: &[fair_base::RepoEntry]) -> Diff {
    let tables = [
        fair_propagate::Rows::path(),
        RepoPath::from(&fair_base::DesignFile::Ties),
    ];
    (diff.iter())
        .filter(|(path, _)| !tables.contains(path))
        .filter(|(path, _)| grant.iter().any(|output| output.covers(path)))
        .map(|(path, file)| (path.clone(), file.clone()))
        .collect()
}

impl StateRead<'_> {
    /// Judges the result of `task` that waits in the state off the owner, its worker's handed workspace or what its transforms settled: merged with what the change accepted since it started, with each kind's derived files written over the merged tree, settled by its layer, granted, validated, its holds tested by direction but those a lift answered while the change ran, its stated rows written by its layer's `stated`, the results of its deliverable's checks on its tree read from the task's own record, owing those it holds none of, and what it wakes read, with each layer's work over the merged files and what each waiting task's units give and need.
    #[expect(
        clippy::too_many_lines,
        reason = "a result is judged in the one order its contract states, step after step"
    )]
    pub(crate) fn judge(
        &self,
        engine: &Engine,
        repository: &Repository,
        task: TaskId,
    ) -> Result<JudgeOut, CarryError> {
        let handed = self.waiting_result(repository, task)?;
        let (context, slot) = Context::of(self, repository, task)?;
        let change = slot.change;
        let run = slot
            .run(task)
            .map_err(|why| CarryError(Carried::Nothing(why)))?;
        let Some(current) = run.state().current() else {
            return Err(CarryError(Carried::Nothing(StateFound(
                StateFoundKind::Task(run.state().clone()),
            ))));
        };
        let stage = change
            .stage_of(task, slot.tasks)
            .cloned()
            .ok_or(CarryError(Carried::Nothing(StateFound(
                StateFoundKind::NoTask,
            ))))?;
        let index = self.index_of(repository, &stage.layer)?;
        let input_tree = repository.at(current)?;
        let accepted = repository.at(slot.accepted)?;
        // The result is what the task's steps wrote over their base, with what its workers wrote over that: kept edits, then the workspace's changes.
        let (base, steps) = match &run.base {
            Some(TaskBase { base, steps }) => (repository.at(base)?, repository.at(steps)?),
            None => (repository.at(current)?, repository.at(current)?),
        };
        let mut worked: Diff = input_tree.since(&steps)?;
        for (path, after) in &handed.diff {
            if steps.file(path)? == *after {
                worked.remove(path);
            } else {
                worked.insert(path.clone(), after.clone());
            }
        }
        // A result its transforms settled has no worker to send it back to.
        let workerless = matches!(run.state(), TaskState::Settled { .. });
        let judged = with_input(
            engine,
            (&change.plan, slot.tasks),
            &context,
            &steps,
            task,
            |layer, seen, input_at| {
                let grant = effective_grant(seen, run);
                let is_consolidate =
                    matches!(run.entry().audit(), Some(AuditTask::Consolidate { .. }));
                let is_critic = matches!(run.entry().audit(), Some(AuditTask::Critic { .. }));
                let mut deferred_seam_cycle: Option<DeferredSeamCycle> = None;
                let mut pending_seam_rows: BTreeMap<RowId, BTreeSet<RepoPath>> = BTreeMap::new();
                let owners_ahead: std::cell::Cell<Option<Box<BlockedUpstream>>> =
                    std::cell::Cell::new(None);
                let by = WrittenBy::Stage(&stage);
                if !is_critic
                    && let Some(seam_check) = sibling_seam_block(
                        engine, &context, &accepted, &slot, input_at, task, &grant,
                    )?
                {
                    match seam_check {
                        SeamCheck::Stop(seam_out) => return Ok(seam_out),
                        SeamCheck::DeferredCycle(deferred) => {
                            deferred_seam_cycle = Some(deferred);
                        }
                        SeamCheck::WaitingOwners {
                            pending_seam_rows: pending,
                            ahead,
                        } => {
                            pending_seam_rows = pending;
                            owners_ahead.set(ahead);
                        }
                    }
                }
                let sent_back =
                    |mut refused: Vec<crate::LayerWords>| -> Result<JudgeOut, CarryError> {
                        if !workerless && let Some(mut blocked) = owners_ahead.take() {
                            blocked.refused.extend(refused);
                            return Ok(JudgeOut::Blocked(blocked));
                        }
                        if let Some(deferred) = &deferred_seam_cycle {
                            let mut combined = if workerless {
                                deferred.cycle_refused.clone()
                            } else {
                                deferred.send_back_refused.clone()
                            };
                            combined.extend(refused);
                            refused = combined;
                        }
                        Ok(JudgeOut::Verdict(Box::new(Judged {
                            task,
                            discoveries: Vec::new(),
                            verdict: if workerless {
                                Verdict::Stuck { refused }
                            } else {
                                Verdict::SentBack { refused }
                            },
                            merged: None,
                            written: Vec::new(),
                            carried: BTreeMap::new(),
                            overlaps: Vec::new(),
                            summary: fair_base::SentWords::default(),
                            woken: Woken::default(),
                            growth: Growth::default(),
                            audit: AuditOutcome::None,
                            pending_seam_rows: BTreeMap::new(),
                            accept_writes: Vec::new(),
                            acceptor_runs_docs: false,
                            woke_notes: Vec::new(),
                        })))
                    };
                if !run.reports_refused.is_empty() {
                    return sent_back(run.reports_refused.clone());
                }
                if !workerless
                    && let Some((path, tool)) = [
                        (RepoPath::from(&fair_base::DesignFile::Ties), "ties"),
                        (fair_propagate::Rows::path(), "finding"),
                    ]
                    .into_iter()
                    .find(|(path, _)| handed.diff.contains_key(path))
                {
                    return sent_back(vec![fair_base::said!(
                        fair_base::CitedText::new()
                            .text("Only the host writes ")
                            .cite(fair_base::Cited::from(path))
                            .text(&format!(". Use the {tool} tool."))
                    )]);
                }
                let outside: Vec<crate::LayerWords> = (worked.keys())
                    .filter(|path| !grant.iter().any(|output| output.covers(path)))
                    .map(|path| {
                        fair_base::said!(
                            fair_base::CitedText::new()
                                .cite(fair_base::Cited::from(path.clone()))
                                .text(" lies outside what your task may write; the host reverted it in your worktree.")
                        )
                    })
                    .collect();
                // A stray edit still refuses the whole submission. Only its granted
                // portion may reach a layer that can identify discoveries.
                let scoped;
                let offered = if outside.is_empty() {
                    &handed.diff
                } else {
                    if workerless
                        || !run.entry().direction().is_carry()
                        || run.entry().audit().is_some()
                        || !layer.layer().carries_back()
                    {
                        return sent_back(outside);
                    }
                    scoped = granted_edits(&handed.diff, &grant);
                    if scoped.is_empty() {
                        return sent_back(outside);
                    }
                    &scoped
                };
                if matches!(change.ask(), crate::Ask::Discovery(_))
                    && (handed.submitted.summary.is_blank()
                        || !handed.submitted.ties.add.is_empty()
                        || !handed.submitted.ties.remove.is_empty()
                        || worked.keys().any(|path| {
                            fair_base::DesignFile::in_repo(path)
                                .and_then(fair_base::DesignFile::into_text)
                                .is_none()
                        }))
                {
                    return sent_back(vec![fair_base::said!(
                        "Explain your discovery decision in the summary. Only design text may change, with no test or tie edits."
                    )]);
                }
                if let Some(AuditTask::Critic {
                    consolidator_passes,
                    ..
                }) = run.entry().audit()
                {
                    if !handed.submitted.ties.add.is_empty()
                        || !handed.submitted.ties.remove.is_empty()
                    {
                        return sent_back(vec![fair_base::said!(
                            "Read-only critic may not submit tie edits; report blocking findings with `finding` instead."
                        )]);
                    }
                    let can_consolidate = layer
                        .layer()
                        .audit_policy()
                        .is_some_and(|policy| policy.spawns_consolidators(*consolidator_passes));
                    let audit = if run.rows.is_empty() || !can_consolidate {
                        AuditOutcome::CriticDone(stage.key())
                    } else {
                        let resolver = crate::input::RowPathResolver::for_stage(
                            input_at.at().design(),
                            Some(&stage),
                        );
                        let ties = input_at.at().ties_at().map_err(trees::unreadable)?;
                        let mut routable = Vec::new();
                        for row in &run.rows {
                            let mut files = BTreeSet::new();
                            for path in resolver.resolve(ties, Some(&stage), row, true) {
                                if layered(layer, layer.consolidator_path(&path))? {
                                    files.insert(path);
                                }
                            }
                            if !files.is_empty() {
                                routable.push((
                                    row.id(),
                                    fair_layer::CriticFinding {
                                        files: files.into_iter().collect(),
                                        text: row.text().clone(),
                                        suggested: row.suggested().clone(),
                                    },
                                ));
                            }
                        }
                        let (clusters, consumed_rows) = crate::audit::cluster_findings(routable);
                        if clusters.is_empty() {
                            AuditOutcome::CriticDone(stage.key())
                        } else {
                            AuditOutcome::SpawnConsolidators {
                                stage: stage.key(),
                                next_pass: consolidator_passes.saturating_add(1),
                                clusters,
                                consumed_rows,
                            }
                        }
                    };
                    return Ok(JudgeOut::Verdict(Box::new(Judged {
                        task,
                        discoveries: Vec::new(),
                        verdict: Verdict::Holds { advice: Vec::new() },
                        merged: None,
                        written: Vec::new(),
                        carried: BTreeMap::new(),
                        overlaps: Vec::new(),
                        summary: handed.submitted.summary.clone(),
                        woken: Woken::default(),
                        growth: Growth::default(),
                        audit,
                        pending_seam_rows: BTreeMap::new(),
                        accept_writes: Vec::new(),
                        acceptor_runs_docs: false,
                        woke_notes: Vec::new(),
                    })));
                }
                // A carry back's design text reaches the tree only as the language takes it.
                let built = || {
                    let to = match trees::brought(&input_tree, by, offered)? {
                        Ok(to) => to,
                        Err(why) => return Ok(Err(why)),
                    };
                    let result = trees::since(&to, &base)?;
                    // Over the base itself the replay is `to`, whose design text the language took once already.
                    if accepted.tree() == base.tree() {
                        return Ok(Ok((result, (to, TiesEdit::new()))));
                    }
                    let tied = match trees::replayed(&accepted, WrittenBy::Moved, &base, &to)? {
                        Ok(tied) => tied,
                        Err(why) => return Ok(Err(why)),
                    };
                    // A result accepted earlier keeps its row of a link both wrote, and the later one's opens a row.
                    let met = match &tied {
                        Tied::Met(met) => met.rows().clone(),
                        Tied::Rows(_) => TiesEdit::new(),
                    };
                    Ok(Ok((result, (tied.standing(MergeSide::Ours)?, met))))
                };
                let (result, (merged, rows_met)) = match built() {
                    Ok(Ok(built)) => built,
                    Ok(Err(why)) => {
                        let design_tool = !workerless && run.entry().direction() == Direction::Back;
                        let refused = why
                            .refusal_words(design_tool)
                            .into_iter()
                            .map(fair_base::WordsOf::widen)
                            .collect();
                        return sent_back(refused);
                    }
                    Err(CarryError(Carried::Kept(paths))) => {
                        let kept = (paths.into_iter()).map(|path| {
                            fair_base::said!(
                                fair_base::CitedText::new()
                                    .cite(fair_base::Cited::from(path))
                                    .text(" lies in another deliverable's kept folder.")
                            )
                        });
                        return sent_back(kept.collect());
                    }
                    Err(error) => return Err(error),
                };
                let has_submitted_changes = !result.is_empty()
                    || !handed.submitted.ties.add.is_empty()
                    || !handed.submitted.ties.remove.is_empty();
                if !is_consolidate
                    && let Some(deferred) = &deferred_seam_cycle
                    && !has_submitted_changes
                {
                    return Ok(stuck_verdict(task, deferred.cycle_refused.clone()));
                }
                let paths: BTreeSet<RepoPath> = result.keys().cloned().collect();
                let result_tree = trees::derived_over(engine.layers(), merged, &paths)?;
                if layer.layer().facts().checks_written
                    && !workerless
                    && run.entry().direction().runs_checks()
                {
                    let check_on = handed.on.with_tree(&result_tree)?;
                    let deliverables = input_at.at().design().deliverables();
                    let defer_docs = layer.layer().facts().defers_doc_lints;
                    let (mut heard, mut owed) = (Vec::new(), Vec::new());
                    let written = (deliverables.iter())
                        .filter(|deliv| input_at.works_on(deliv.key))
                        .filter(|deliv| offered.keys().any(|path| deliv.entry().covers(path)));
                    for deliv in written {
                        let defer_deliv =
                            defer_docs || deliverable_defers_docs(change, slot.tasks, deliv.key);
                        for ask in check_on.checks_of(deliv.key) {
                            let ask = if defer_deliv {
                                ask.deferring_docs()
                            } else {
                                ask
                            };
                            match run.check_answer(&ask) {
                                Some(result) => heard.push(result.clone()),
                                None => owed.push(ask),
                            }
                        }
                    }
                    if !owed.is_empty() {
                        return Ok(JudgeOut::OweChecks { task, asks: owed });
                    }
                    let outputs: Vec<&RepoEntry> = seen.outputs().collect();
                    let owns = |path: &RepoPath| {
                        offered.contains_key(path) || outputs.iter().any(|out| out.covers(path))
                    };
                    let failing = CheckResult::failing(&heard, owns, |_| false);
                    let refusals = failing.refusals();
                    if !refusals.is_empty() {
                        return sent_back(refusals);
                    }
                }
                let changed = ChangedFiles::new(&result_tree, &paths);
                // The items the result adds or changes, read once for the item-test check and the wake.
                let shapes: Shapes = layered(layer, layer.shapes(changed));
                let (mut merged, wrote) = trees::wrote_at(&result_tree, by, |at, rows| {
                    let submitted = &handed.submitted;
                    let wrote = layer.accept(
                        &seen.facts,
                        at.design(),
                        &result_tree,
                        changed,
                        submitted,
                        rows,
                    );
                    let wrote = layered(layer, wrote)?;
                    Ok((wrote.files().clone(), wrote))
                })?;
                if !outside.is_empty() || !wrote.refused().is_empty() {
                    let mut reasons = outside;
                    reasons.extend_from_slice(wrote.refused());
                    let mut answer = sent_back(reasons)?;
                    let JudgeOut::Verdict(judged) = &mut answer else {
                        return Ok(answer);
                    };
                    let (Some(kept), Verdict::SentBack { refused }) =
                        (&handed.kept, &mut judged.verdict)
                    else {
                        return Ok(answer);
                    };
                    if !run.entry().direction().is_carry() || wrote.discoveries().next().is_none() {
                        return Ok(answer);
                    }
                    let revision = engine.read(result_tree.at()?, self.found());
                    let Some(writer) = revision.stage(&stage) else {
                        return Ok(answer);
                    };
                    for path in wrote.discoveries() {
                        let Some(Some(file)) = worked.get(path) else {
                            continue;
                        };
                        if file.mode.is_symlink() {
                            continue;
                        }
                        for unit in seen.facts.units {
                            if !layered(writer.as_ref(), writer.addition_carries_back(unit, path))?
                            {
                                continue;
                            }
                            let discovery = Discovery {
                                owner: LayerUnit::of(&stage, unit.clone()),
                                path: path.clone(),
                                blob: file.blob.clone(),
                                source: change.parent.clone(),
                                kept: handed.witness(engine, repository, kept, by, path)?,
                                observation: handed.submitted.summary.clone(),
                                additions: Vec::new(),
                                through: None,
                            };
                            let repeated = self
                                .job()
                                .discoveries
                                .iter()
                                .find(|known| discovery.repeats(known));
                            if let Some(earlier) = repeated {
                                refused.push(fair_base::said!(&format!("{} This repeats the saved reproducer. No second review is queued.", earlier.citation())));
                            } else {
                                refused.push(fair_base::said!(&format!("{} Saved for backward review. Remove the untied test on retry.", discovery.citation())));
                            }
                            judged.discoveries.push(discovery);
                            break;
                        }
                    }
                    return Ok(answer);
                }
                if is_consolidate {
                    let own_dir = input_at
                        .at()
                        .design()
                        .deliverables()
                        .get(&stage.deliverable)
                        .and_then(|deliv| match deliv.entry() {
                            RepoEntry::Dir(dir) => Some(dir.to_string()),
                            RepoEntry::File(_) => None,
                        });
                    let is_own_src_rs = |path: &RepoPath| {
                        own_dir.as_ref().is_some_and(|prefix| {
                            path.as_str().strip_prefix(prefix).is_some_and(|rel| {
                                rel.starts_with("src/")
                                    && std::path::Path::new(rel)
                                        .extension()
                                        .is_some_and(|ext| ext.eq_ignore_ascii_case("rs"))
                            })
                        })
                    };
                    let unowned: BTreeSet<RepoPath> = paths
                        .iter()
                        .filter(|path| {
                            !seen.work.units().values().any(|unit| unit.writes(path))
                                && !is_own_src_rs(path)
                        })
                        .cloned()
                        .collect();
                    if !unowned.is_empty() {
                        let empty_submitted = Submitted::default();
                        for (other_stage, other_work) in change.plan.works().iter() {
                            if other_stage == &stage {
                                continue;
                            }
                            let matching_paths: BTreeSet<RepoPath> = unowned
                                .iter()
                                .filter(|path| {
                                    other_work.units().values().any(|unit| unit.writes(path))
                                })
                                .cloned()
                                .collect();
                            if matching_paths.is_empty() {
                                continue;
                            }
                            let matching_units: Vec<fair_layer::UnitKey> = other_work
                                .units()
                                .iter()
                                .filter(|(_, unit)| {
                                    matching_paths.iter().any(|path| unit.writes(path))
                                })
                                .map(|(key, _)| key.clone())
                                .collect();
                            let (next_merged, other_refused) = {
                                let merged_rev = engine.read(merged.at()?, self.found());
                                let Some(other_layer) = merged_rev.stage(other_stage) else {
                                    continue;
                                };
                                let mut other_facts = fair_layer::TaskFacts::made((
                                    matching_units.as_slice(),
                                    Direction::Carry,
                                ));
                                other_facts.stale = matching_units.as_slice();
                                other_facts.why = &[TaskWhy::Consolidate];
                                let other_changed = ChangedFiles::new(&merged, &matching_paths);
                                let (next_merged, other_wrote) = trees::wrote_at(
                                    &merged,
                                    WrittenBy::Stage(other_stage),
                                    |at, rows| {
                                        let res = other_layer.accept(
                                            &other_facts,
                                            at.design(),
                                            &merged,
                                            other_changed,
                                            &empty_submitted,
                                            rows,
                                        );
                                        let res = layered(other_layer.as_ref(), res)?;
                                        Ok((res.files().clone(), res))
                                    },
                                )?;
                                (next_merged, other_wrote.refused().to_vec())
                            };
                            if !other_refused.is_empty() {
                                return sent_back(other_refused);
                            }
                            merged = next_merged;
                        }
                    }
                }
                if let Some(work) = run.design_work() {
                    let refused;
                    (merged, refused) =
                        designing::written(work, &accepted, merged, seen.facts.compares)?;
                    if !refused.is_empty() {
                        return sent_back(refused);
                    }
                    if paths
                        .iter()
                        .any(|path| fair_base::DesignFile::in_repo(path).is_some())
                    {
                        let on = handed.on.with_tree(&merged)?.since(&accepted);
                        let ask = on.design_check();
                        let Some(result) = run.check_answer(&ask) else {
                            let asks = vec![ask];
                            return Ok(JudgeOut::OweChecks { task, asks });
                        };
                        if !result.outcome().passed() {
                            return sent_back(vec![fair_base::said!(&format!(
                                "The check `design` does not pass with your design and its ties. Correct them, or leave the design as it was:\n{}",
                                result.excerpt()
                            ))]);
                        }
                    }
                }
                merged = trees::kept_current(merged, accepted.ties()?)?;
                let rows_moved = trees::rows_since(&merged, &accepted)?;
                let mut deferred_verify_grows = change.plan.empty_grows();
                let mut woke_notes: Vec<(TileKey, crate::LayerWords)> = Vec::new();
                // One read of the stages over the result as it would land, so each shape is read once.
                let merged_at = engine.read(merged.at()?, self.found());
                let runs_full = runs_checks(layer, run.entry());
                let runs_compile_only = !runs_full
                    && layer.layer().facts().runs_compile
                    && run.entry().direction().runs_checks();
                if runs_full || runs_compile_only {
                    let check_on = handed.on.with_tree(&merged)?;
                    let (mut defer_deliverable_checks, _, upstream_open) = compile_checks_deferred(
                        change,
                        slot.tasks,
                        input_at,
                        &stage,
                        task,
                        is_consolidate,
                    );
                    let mut owed = Vec::new();
                    let mut answered = Vec::new();
                    let mut downstream_dirs: Vec<RepoEntry> = Vec::new();
                    let mut take_ask = |ask: fair_run::CheckAsk| match run.check_answer(&ask) {
                        Some(result) => answered.push(result.clone()),
                        None => owed.push(ask),
                    };
                    let ask_downstream =
                        |take: &mut dyn FnMut(fair_run::CheckAsk), dirs: &mut Vec<RepoEntry>| {
                            let deliverables = input_at.at().design().deliverables();
                            for consumer in check_on.all_downstream_of(stage.deliverable) {
                                if input_at.works_on(consumer)
                                    && let Some(deliv) = deliverables.get(&consumer)
                                {
                                    dirs.push(deliv.entry().clone());
                                }
                            }
                            for (consumer, ask) in
                                check_on.downstream_compiles_of(stage.deliverable)
                            {
                                let consumer_open = slot.tasks.open().any(|(id, _)| {
                                    change
                                        .stage_of(id, slot.tasks)
                                        .is_some_and(|s| s.deliverable == consumer)
                                });
                                if consumer_open || !input_at.works_on(consumer) {
                                    continue;
                                }
                                take(ask);
                            }
                        };
                    let own_outputs: Vec<&RepoEntry> = seen.outputs().collect();
                    if runs_compile_only {
                        if !defer_deliverable_checks
                            && !wrote.files().is_empty()
                            && let Some(ask) = check_on.compile_of(stage.deliverable)
                        {
                            take_ask(ask);
                            ask_downstream(&mut take_ask, &mut downstream_dirs);
                        }
                    } else if defer_deliverable_checks {
                        if layer.layer().facts().runs_compile
                            && !upstream_open
                            && let Some(ask) = check_on.compile_of(stage.deliverable)
                        {
                            take_ask(ask);
                        }
                    } else {
                        let defer_docs = layer.layer().facts().defers_doc_lints;
                        let declared_asks = check_on.checks_of(stage.deliverable);
                        if declared_asks.is_empty() {
                            if layer.layer().facts().runs_compile
                                && let Some(ask) = check_on.compile_of(stage.deliverable)
                            {
                                take_ask(ask);
                            }
                        } else {
                            for ask in declared_asks {
                                take_ask(if defer_docs {
                                    ask.deferring_docs()
                                } else {
                                    ask
                                });
                            }
                        }
                        if layer.layer().facts().runs_docs {
                            if let Some(ask) = check_on.doc_of(stage.deliverable) {
                                take_ask(ask);
                            }
                            if let Some(ask) = check_on.doctest_of(stage.deliverable) {
                                take_ask(ask);
                            }
                        }
                        // Defer covered deliverable and verification checks while the covered deliverable has open implementation tasks or a parked consolidator waiting on this task.
                        let deliverables = input_at.at().design().deliverables();
                        let mut open_delivs: BTreeSet<NodeKey> = BTreeSet::new();
                        let mut waiting_delivs: BTreeSet<NodeKey> = BTreeSet::new();
                        for (id, open_run) in slot.tasks.open() {
                            if let Some(open_stage) = change.stage_of(id, slot.tasks)
                                && open_stage.deliverable != stage.deliverable
                                && open_task_defers_covered_checks(
                                    slot.tasks, id, open_stage, open_run, task,
                                )
                            {
                                open_delivs.insert(open_stage.deliverable);
                                if slot.tasks.0.graph.waits_on(id, task) {
                                    waiting_delivs.insert(open_stage.deliverable);
                                }
                            }
                        }
                        let mut covered_open = false;
                        for deliv in deliverables.iter() {
                            if deliv.key == stage.deliverable || !input_at.works_on(deliv.key) {
                                continue;
                            }
                            let diff_touches = handed.diff.keys().any(|p| deliv.entry().covers(p));
                            let deliv_open = open_delivs.contains(&deliv.key);
                            let outputs_touch = deliv_open
                                && own_outputs.iter().any(|out| match out {
                                    RepoEntry::File(p) => deliv.entry().covers(p),
                                    RepoEntry::Dir(d) => {
                                        matches!(deliv.entry(), RepoEntry::Dir(ed) if d.lies_in(&ed))
                                    }
                                });
                            let waits_on_us =
                                layer.is_program_runner() && waiting_delivs.contains(&deliv.key);
                            if diff_touches || outputs_touch || waits_on_us {
                                if deliv_open {
                                    covered_open = true;
                                    if diff_touches
                                        && let Some(ask) = check_on.compile_of(deliv.key)
                                    {
                                        take_ask(ask);
                                    }
                                } else {
                                    let asks = check_on.checks_of(deliv.key);
                                    if !asks.is_empty() {
                                        let defer_deliv = defer_docs
                                            || deliverable_defers_docs(
                                                change, slot.tasks, deliv.key,
                                            );
                                        for ask in asks {
                                            take_ask(if defer_deliv {
                                                ask.deferring_docs()
                                            } else {
                                                ask
                                            });
                                        }
                                    }
                                }
                            }
                        }
                        if layer.layer().facts().runs_compile && !upstream_open {
                            ask_downstream(&mut take_ask, &mut downstream_dirs);
                        }
                        if covered_open && !is_consolidate {
                            defer_deliverable_checks = true;
                        }
                    }
                    // The discovery changes only design. Its forward carry first brings the checks and bodies up to date.
                    if matches!(change.ask(), crate::Ask::Discovery(_)) {
                        defer_deliverable_checks = true;
                    }
                    let mut ran = Vec::new();
                    let mut inherited: Vec<(CheckResult, Option<Unmet>)> = Vec::new();
                    if runs_full && defer_deliverable_checks && layer.is_program_runner() {
                        // A test-first stage still runs its own host-judged verification programs,
                        // so its tests compile-check before `bodies` starts.
                        let stage_key = stage.key();
                        if let Some(own) = merged_at.stage_of(&stage_key) {
                            let programs = own.programs().map_err(|e| {
                                CarryError(Carried::Layer(stage_key.layer.clone(), e))
                            })?;
                            if programs.iter().any(fair_layer::StageProgram::is_host) {
                                let ask = check_on.compile_run_of(stage_key);
                                match run.check_answer(&ask) {
                                    Some(result) => ran.push(result.clone()),
                                    None => owed.push(ask),
                                }
                            }
                        }
                    } else if runs_full && !defer_deliverable_checks {
                        let mut touched: BTreeSet<NodeKey> = run.entry().changed_nodes().collect();
                        touched.insert(stage.deliverable);
                        if is_consolidate && seen.facts.units.is_empty() {
                            for unit in seen.work.units().values() {
                                touched.extend(unit.stated().nodes());
                            }
                        } else {
                            for key in seen.facts.units {
                                if let Some(unit) = seen.work.units().get(key) {
                                    touched.extend(unit.stated().nodes());
                                }
                            }
                        }
                        let direction = run.entry().direction();
                        let mut reached = (merged_at.runs_reached(&touched, direction))
                            .map_err(|(layer, e)| CarryError(Carried::Layer(layer, e)))?;
                        let stage_key = stage.key();
                        if !reached.contains(&stage_key)
                            && let Some(own) = merged_at.stage_of(&stage_key)
                        {
                            let programs = own.programs().map_err(|e| {
                                CarryError(Carried::Layer(stage_key.layer.clone(), e))
                            })?;
                            if !programs.is_empty() {
                                reached.push(stage_key);
                            }
                        }
                        for key in reached {
                            let ask = check_on.run_of(key.clone());
                            let Some(result) = run.check_answer(&ask) else {
                                owed.push(ask);
                                continue;
                            };
                            // The settle asks what is wrong where this task's own recording departs.
                            let result = if key == stage.key() {
                                result.less_mismatches()
                            } else {
                                result.clone()
                            };
                            if result.only_unsupported() {
                                continue;
                            }
                            // Where accepted results of this stage never met the run, the run on
                            // the change's accepted tree tells which failures came before this
                            // task, and the run on the tree each such result left tells which
                            // result first shows them.
                            let unmet = if result.outcome().passed() {
                                Vec::new()
                            } else {
                                unmet_runs(change, slot.tasks, &stage, &result.check())
                            };
                            if unmet.is_empty() {
                                ran.push(result);
                                continue;
                            }
                            let before = handed.on.with_tree(&accepted)?.run_of(key.clone());
                            let Some(earlier) = run.check_answer(&before) else {
                                owed.push(before);
                                continue;
                            };
                            let (own, theirs) = result.less_inherited(earlier);
                            ran.push(own);
                            let Some(theirs) = theirs else {
                                continue;
                            };
                            let mut runs = Vec::new();
                            for (_, _, left) in unmet.iter().filter(|_| unmet.len() > 1) {
                                let Some(left) = left else {
                                    runs.push(None);
                                    continue;
                                };
                                let ask = (handed.on.with_tree(&repository.at(left)?)?)
                                    .run_of(key.clone());
                                match run.check_answer(&ask) {
                                    Some(its) => runs.push(Some(its)),
                                    None => owed.push(ask),
                                }
                            }
                            if unmet.len() > 1 && runs.len() < unmet.len() {
                                continue;
                            }
                            let broke = if unmet.len() == 1 {
                                unmet.into_iter().next()
                            } else {
                                (unmet.into_iter().zip(runs)).find_map(|(first, its)| {
                                    its.is_some_and(|its| theirs.less_inherited(its).1.is_some())
                                        .then_some(first)
                                })
                            };
                            inherited.push((theirs, broke));
                        }
                    }
                    if !owed.is_empty() {
                        return Ok(JudgeOut::OweChecks { task, asks: owed });
                    }
                    let heard: Vec<CheckResult> = answered.iter().chain(&ran).cloned().collect();
                    let pending_run = |run_stage: &StageKey| {
                        *run_stage != stage.key()
                            && slot.tasks.open().any(|(id, _)| {
                                change.stage_of(id, slot.tasks).map(Stage::key).as_ref()
                                    == Some(run_stage)
                            })
                    };
                    let owns_check_path = |path: &RepoPath| {
                        own_outputs.iter().any(|o| o.covers(path))
                            || grant.iter().any(|g| g.covers(path))
                            || paths.contains(path)
                            || wrote.files().contains_key(path)
                            || handed.diff.contains_key(path)
                            || downstream_dirs.iter().any(|d| d.covers(path))
                            || ((runs_compile_only
                                || (is_consolidate && !defer_deliverable_checks))
                                && input_at
                                    .at()
                                    .design()
                                    .deliverables()
                                    .get(&stage.deliverable)
                                    .is_some_and(|d| d.entry().covers(path)))
                    };
                    let deliverable_entry = input_at
                        .at()
                        .design()
                        .deliverables()
                        .get(&stage.deliverable)
                        .map(fair_lang::Deliverable::entry);
                    let mut missing_coverage_stages: BTreeSet<StageKey> = BTreeSet::new();
                    for result in &heard {
                        if let Some((run_stage, missing_lines)) = result.missing_coverage()
                            && *run_stage != stage.key()
                            && !pending_run(run_stage)
                            && change.plan.add_stage_missing_coverage_wakes(
                                run_stage,
                                deliverable_entry.as_ref(),
                                missing_lines,
                                task,
                                &mut deferred_verify_grows,
                            )
                        {
                            missing_coverage_stages.insert(run_stage.clone());
                        }
                    }
                    let failing = CheckResult::failing(&heard, owns_check_path, |run_stage| {
                        pending_run(run_stage) || missing_coverage_stages.contains(run_stage)
                    });
                    let mut refusals = failing.refusals();
                    // Each failure an earlier accepted result left goes back to that result's
                    // tile, woken after this task; one no tile takes is this task's to fix.
                    for (theirs, broke) in inherited {
                        let told = CheckResult::failing(&[theirs], |_| false, |_| false).refusals();
                        let woke = broke.as_ref().is_some_and(|(tile, written, _)| {
                            (written.iter()).any(|path| {
                                (change.plan)
                                    .add_all_downstream_sibling_wakes(
                                        std::slice::from_ref(path),
                                        task,
                                        slot.tasks,
                                        |woken| woken == tile && takes_found(slot.tasks, woken),
                                        &mut deferred_verify_grows,
                                    )
                                    .is_some()
                            })
                        });
                        match broke {
                            Some((tile, _, _)) if woke => {
                                woke_notes
                                    .extend(told.into_iter().map(|line| (tile.clone(), line)));
                            }
                            _ => refusals.extend(told),
                        }
                    }
                    if is_consolidate
                        && let Some(detail) = consolidated_design_regressions(
                            engine,
                            self.found(),
                            &accepted,
                            &merged,
                            stage.deliverable,
                            handed.diff.keys().chain(wrote.files().keys()),
                        )?
                    {
                        refusals.push(fair_base::said!(&detail));
                    }
                    if !refusals.is_empty() {
                        return sent_back(refusals);
                    }
                    let unowned = failing.unowned_refusals();
                    if !unowned.is_empty() {
                        let other_paths = failing.other_paths();
                        let probe = Reach {
                            slot,
                            task,
                            stage: &stage,
                            own_units: seen.facts.units,
                            before: input_at,
                            after: &merged_at,
                            index,
                        };
                        let woken_by_shape = !is_consolidate
                            && probe.shapes_wake_all(
                                &shapes,
                                seen.facts.stands.whole,
                                other_paths,
                            )?;
                        let deferred_to_later_open = defer_deliverable_checks
                            && !other_paths.is_empty()
                            && other_paths.iter().all(|path| {
                                slot.tasks.open().any(|(other_id, _)| {
                                    other_id != task
                                        && change.stage_of(other_id, slot.tasks) == Some(&stage)
                                        && slot.tasks.0.graph.waits_on(other_id, task)
                                        && change
                                            .plan
                                            .units_of(other_id, slot.tasks)
                                            .iter()
                                            .filter_map(|u| seen.work.units().get(u))
                                            .any(|u| u.may_edit(path))
                                })
                            });
                        let deferred_to_verify_after = !woken_by_shape
                            && !deferred_to_later_open
                            && stage.layer.facts().runs_compile
                            && changed.paths().next().is_some()
                            && change.plan.add_cross_kind_finding_wakes(
                                other_paths,
                                &stage,
                                task,
                                &mut deferred_verify_grows,
                            );
                        if !woken_by_shape && !deferred_to_later_open && !deferred_to_verify_after {
                            let mut deferred_to_sibling_after = false;
                            if !other_paths.is_empty() && run.reblocks < UPSTREAM_BLOCKS {
                                let accepted_at = engine.read(accepted.at()?, self.found());
                                match change
                                    .plan
                                    .upstream_growth(
                                        &accepted_at,
                                        other_paths,
                                        task,
                                        fair_schedule::OwnerTurn::After,
                                        &run.upstream_grew,
                                        slot.tasks,
                                    )
                                    .map_err(CarryError::from_schedule)?
                                {
                                    fair_schedule::UpstreamPlan::Cycle(cycle) => {
                                        if (is_consolidate
                                            || has_submitted_changes
                                            || !wrote.files().is_empty())
                                            && defer_cyclic_unowned_siblings(
                                                &slot,
                                                task,
                                                other_paths,
                                                &unowned,
                                                &mut deferred_verify_grows,
                                                &mut woke_notes,
                                            )
                                        {
                                            deferred_to_sibling_after = true;
                                        } else {
                                            let mut refused = deferred_seam_cycle
                                                .as_ref()
                                                .map_or_else(Vec::new, |d| d.cycle_refused.clone());
                                            refused.push(cycle_stuck_words(&cycle));
                                            refused.extend(unowned);
                                            return Ok(stuck_verdict(task, refused));
                                        }
                                    }
                                    fair_schedule::UpstreamPlan::Ready {
                                        growth,
                                        grew_tiles,
                                        existing_deps,
                                    } => {
                                        if !growth.is_empty() || !existing_deps.is_empty() {
                                            return Ok(JudgeOut::Blocked(Box::new(
                                                BlockedUpstream {
                                                    task,
                                                    growth,
                                                    grew_tiles,
                                                    existing_deps,
                                                    refused: unowned,
                                                    dep_tile_notes: Vec::new(),
                                                    extra_notes: Vec::new(),
                                                    consumed_rows: Vec::new(),
                                                },
                                            )));
                                        }
                                    }
                                }
                            }
                            if !deferred_to_sibling_after {
                                let mut refused = deferred_seam_cycle
                                    .as_ref()
                                    .map_or_else(Vec::new, |d| d.cycle_refused.clone());
                                refused.extend(unowned);
                                return Ok(stuck_verdict(task, refused));
                            }
                        }
                    }
                }
                if run.entry().direction().is_carry()
                    && let Some(landing) = merged_at.stage_of(&stage.key())
                {
                    let owed = layered(landing.as_ref(), landing.owes(&seen.facts))?;
                    if !owed.is_empty() {
                        return sent_back(owed);
                    }
                }
                let advice: Vec<Row> = (wrote.advice().iter())
                    .map(|line| {
                        let import = &kinds::IMPORT;
                        let at = fair_layer::RowAt::Nothing;
                        let noted = (Noted::new(
                            import,
                            at,
                            FindingKind::from(fair_base::ReportKind::DISAGREEMENT),
                            line.clone(),
                        ))
                        .detailed(&fair_base::Digest::of_saved(&fair_base::SavedText::of(
                            &fair_base::MarkedWords(line),
                        )));
                        fair_propagate::row_of_noted(&noted)
                    })
                    .collect();
                let mut overlaps = if is_consolidate {
                    Vec::new()
                } else {
                    overlaps(slot, task, &accepted, &merged, changed)?
                };
                overlaps.extend(rows_overlap(slot, task, &rows_met));
                let carried = if run.entry().direction() == Direction::Back {
                    BTreeMap::new()
                } else if rows_moved.is_empty() {
                    carried_units(input_at, &stage, run.entry().direction(), seen.facts.units)?
                } else {
                    let own_rows = crate::TiesEdited::between(&accepted, &merged)?;
                    let own_tree = trees::tied(repository.at(current)?, &own_rows)??
                        .standing(MergeSide::Theirs)?;
                    let own_at = engine.read(own_tree.at()?, self.found());
                    carried_units(&own_at, &stage, run.entry().direction(), seen.facts.units)?
                };
                let merged_commit = repository.commit_of(
                    &merged,
                    &[slot.accepted],
                    &NewMessage::new(&format!("fair: result of task {task}")),
                )?;
                let (woken, growth) = if is_consolidate {
                    add_downstream_input_wakes(
                        &change.plan,
                        slot.tasks,
                        &merged_at,
                        &stage,
                        task,
                        changed,
                        &rows_moved,
                        &mut deferred_verify_grows,
                    )?;
                    if let Some(deferred) = &deferred_seam_cycle {
                        change.plan.add_downstream_sibling_wakes(
                            &deferred.target_paths,
                            task,
                            slot.tasks,
                            &mut deferred_verify_grows,
                        );
                    }
                    let growth = if deferred_verify_grows.is_empty() {
                        Growth::default()
                    } else {
                        change
                            .plan
                            .grown(&merged_at, deferred_verify_grows, slot.tasks)
                            .map_err(CarryError::from_schedule)?
                    };
                    (Woken::default(), growth)
                } else {
                    let reach = Reach {
                        slot,
                        task,
                        stage: &stage,
                        own_units: seen.facts.units,
                        before: input_at,
                        after: &merged_at,
                        index,
                    };
                    let standing = seen.facts.stands.whole;
                    let (woken, mut grows) = match reach.woken(&shapes, &rows_moved, standing) {
                        Ok(out) => out,
                        Err(error) => (
                            Woken {
                                notices: vec![Notice(NoticeKind::Unreached(
                                    fair_base::SaidFailure::of(&error),
                                ))],
                                ..Woken::default()
                            },
                            change.plan.empty_grows(),
                        ),
                    };
                    grows.extend_from(deferred_verify_grows);
                    if run.entry().direction().is_carry() {
                        add_downstream_input_wakes(
                            &change.plan,
                            slot.tasks,
                            &merged_at,
                            &stage,
                            task,
                            changed,
                            &rows_moved,
                            &mut grows,
                        )?;
                        if stage.layer.facts().steps_in_change
                            && let Some(work) = Work::at(&merged_at, &stage)?
                        {
                            (change.plan)
                                .add_step_wakes(
                                    &mut grows,
                                    (&stage, work),
                                    seen.facts.units,
                                    (task, &merged_at),
                                    slot.tasks,
                                )
                                .map_err(CarryError::from_schedule)?;
                        }
                    }
                    if changed.paths().next().is_some() {
                        grows.extend_from(change.plan.reorder_grows(stage.deliverable));
                    }
                    if let Some(deferred) = &deferred_seam_cycle {
                        change.plan.add_downstream_sibling_wakes(
                            &deferred.target_paths,
                            task,
                            slot.tasks,
                            &mut grows,
                        );
                    }
                    let growth = change
                        .plan
                        .grown(&merged_at, grows, slot.tasks)
                        .map_err(CarryError::from_schedule)?;
                    (woken, growth)
                };
                let audit = if run.entry().earns_audit(changed.paths().next().is_some())
                    && layer.layer().has_audits()
                    && layered(layer, layer.audits())?
                {
                    AuditOutcome::Candidate(stage.key())
                } else {
                    AuditOutcome::None
                };
                if let Some(deferred) = deferred_seam_cycle {
                    pending_seam_rows = deferred.pending_seam_rows;
                }
                if run.entry().direction().is_carry() && !run.rows.is_empty() {
                    collect_followup_seam_rows(
                        &slot,
                        &context,
                        input_at,
                        task,
                        &grant,
                        &growth,
                        &mut pending_seam_rows,
                    )?;
                }
                let accept_writes = if workerless || run.entry().audit().is_some() {
                    Vec::new()
                } else {
                    grant_of(seen, run.entry().batch())
                };
                Ok(JudgeOut::Verdict(Box::new(Judged {
                    task,
                    discoveries: Vec::new(),
                    verdict: Verdict::Holds { advice },
                    merged: Some(merged_commit),
                    written: changed.paths().cloned().collect(),
                    carried,
                    overlaps,
                    summary: handed.submitted.summary.clone(),
                    woken,
                    growth,
                    audit,
                    pending_seam_rows,
                    accept_writes,
                    acceptor_runs_docs: stage.layer.facts().runs_docs,
                    woke_notes,
                })))
            },
        )?;
        Ok(judged)
    }
}

impl Carrying {
    /// The tell that sent back the last result the task `seat` holds handed back, while the task is back with its worker and not handed back again; none otherwise.
    #[must_use]
    pub fn sent_back(&self, seat: SeatId) -> Option<crate::Tell> {
        let run = self.state.tasks.get(self.state.seats.get(seat)?.task()?)?;
        let (of, refused) = run.sent_back.as_deref()?;
        Some(crate::Tell::Judged {
            of: *of,
            verdict: Verdict::SentBack {
                refused: refused.clone(),
            },
        })
    }

    /// Rows to open, which wait for a rows commit.
    pub(crate) fn owe_rows(&mut self, notes: Vec<crate::waiting::RowNote>) {
        let state = &mut self.state;
        state.waiting.edit(&mut state.clock).note(notes);
    }

    /// Open rows to close, each with why, which wait for a rows commit.
    pub(crate) fn owe_closes(&mut self, closes: Vec<(RowId, fair_base::SentWords)>) {
        if !closes.is_empty() {
            let state = &mut self.state;
            state.waiting.edit(&mut state.clock).close(closes);
        }
    }

    /// Takes the judged result of `task`, read over the state as it stands, which takes the result that waited: it holds and joins the change, it goes back to its worker, who works on, it is stuck, or holds hold it. Gives the seat whose worker hears the verdict and what to raise.
    pub(crate) fn accept(&mut self, judged: Judged, next: &mut crate::slot::Next) -> Accepted {
        let task = judged.task;
        let change = self.in_slot().map(|slot| slot.change.id);
        let seat = (self.state.tasks.state(task)).and_then(TaskState::seat);
        let held_seat = seat.filter(|seat| self.state.seats.of_task(task) == Some(*seat));
        // The hand-back the waiting result is, when a worker handed it back.
        let of = (self.state.tasks.get(task))
            .and_then(|run| run.handed.as_ref().and(run.last_hand_back));
        let mut accepted = Accepted {
            seat: held_seat,
            of,
            notices: Vec::new(),
        };
        self.live.checks_asked.remove(&task);
        let next_tier = matches!(judged.verdict, Verdict::SentBack { .. })
            .then(|| self.next_escalation_tier(task))
            .flatten();
        if self.state.tasks.get(task).is_none() {
            return accepted;
        }
        if matches!(judged.verdict, Verdict::Holds { .. }) {
            accepted.notices = self.accept_holds(task, judged);
            return accepted;
        }
        match judged.verdict {
            Verdict::Holds { .. } => unreachable!(),
            Verdict::SentBack { refused } => {
                let state = &mut self.state;
                for discovery in judged.discoveries {
                    if state
                        .job
                        .discoveries
                        .iter()
                        .any(|prior| discovery.repeats(prior))
                    {
                        state.edit_owed().supplement(discovery);
                        continue;
                    }
                    state
                        .job
                        .edit(&mut state.clock)
                        .discoveries
                        .push(discovery.clone());
                    state
                        .edit_owed()
                        .look(crate::Ask::Discovery(Box::new(discovery)));
                }
                let mut free_seat = false;
                state.tasks.update(task, &mut state.clock, |run| {
                    match run.send_back(refused, held_seat, of, next_tier) {
                        SendBackOutcome::Retry => {}
                        SendBackOutcome::Escalated => {
                            free_seat = true;
                        }
                        SendBackOutcome::Stuck => {
                            said_stuck(change, task, run, next);
                            free_seat = true;
                        }
                    }
                });
                if free_seat {
                    let _ = state.seats.free_task(task, &mut state.clock);
                }
            }
            Verdict::Stuck { refused } => {
                let state = &mut self.state;
                state.tasks.update(task, &mut state.clock, |run| {
                    run.stick(crate::StuckOn(StuckOnKind::Judged(refused)));
                    said_stuck(change, task, run, next);
                });
                let _ = state.seats.free_task(task, &mut state.clock);
            }
        }
        accepted
    }

    /// Commits a `Verdict::Holds` judgement into state, settles pending seam rows, applies growth
    /// and audit transitions, and returns any notices woken by the result.
    fn accept_holds(&mut self, task: TaskId, judged: Judged) -> Vec<Notice> {
        let Verdict::Holds { advice } = judged.verdict else {
            return Vec::new();
        };
        let state = &mut self.state;
        let acceptor_briefed = state
            .tasks
            .get(task)
            .map_or_default(|run| run.briefed_rows.clone());
        state.tasks.update(task, &mut state.clock, |run| {
            run.handed = None;
            run.enter(TaskState::Accepted);
            run.base = None;
            run.summary = judged.summary;
            run.written = judged.written;
            run.left.clone_from(&judged.merged);
            run.carried = judged.carried;
            run.rows.extend(advice);
            run.rows.extend(judged.overlaps);
            run.pending_seam_rows = judged.pending_seam_rows;
        });
        let accepts = state.accepts.edit(&mut state.clock);
        if let Some(merged) = judged.merged {
            accepts.accepted = Some(merged);
        }
        accepts.shapes_seen.extend(judged.woken.seen);
        accepts.chained.extend(judged.woken.chained);
        let _ = state.seats.free_task(task, &mut state.clock);
        self.settle_pending_seam_rows(
            task,
            &judged.accept_writes,
            judged.acceptor_runs_docs,
            &acceptor_briefed,
        );
        self.apply_audit_outcome(task, judged.audit);
        let woke = self.grow(judged.growth);
        self.deliver_woke_notes(&woke, &judged.woke_notes);
        self.advance_audit();
        judged.woken.notices
    }

    /// Appends deferred unowned-check diagnostics onto newly woken downstream sibling tasks.
    fn deliver_woke_notes(&mut self, woke: &[TaskId], woke_notes: &[(TileKey, crate::LayerWords)]) {
        if woke.is_empty() || woke_notes.is_empty() {
            return;
        }
        let mut seen = BTreeSet::new();
        for &id in woke {
            if !seen.insert(id) {
                continue;
            }
            let Some((tile, existing)) = self
                .state
                .tasks
                .get(id)
                .map(|run| (run.entry().tile_key().clone(), run.blocked_note.clone()))
            else {
                continue;
            };
            let mut missing = Vec::new();
            for (note_tile, line) in woke_notes {
                if *note_tile == tile && !existing.contains(line) && !missing.contains(line) {
                    missing.push(line.clone());
                }
            }
            if missing.is_empty() {
                continue;
            }
            self.state.tasks.update(id, &mut self.state.clock, |run| {
                run.blocked_note.extend(missing);
            });
        }
    }

    /// Removes paths covered by `accept_writes` (owned unit outputs excluding `extra_grants`) from
    /// other accepted tasks' pending seam rows when the row already existed before `acceptor` was
    /// seated (`acceptor_briefed`), deleting each row once every addressed target path has
    /// accepted. A `runs_docs` (comments) stage never settles pending code seam rows reported by a
    /// non-doc stage.
    fn settle_pending_seam_rows(
        &mut self,
        acceptor: TaskId,
        accept_writes: &[RepoEntry],
        acceptor_runs_docs: bool,
        acceptor_briefed: &BTreeSet<(TaskId, RowId)>,
    ) {
        if accept_writes.is_empty() || acceptor_briefed.is_empty() {
            return;
        }
        let state = &mut self.state;
        let running_change = match &*state.slot {
            crate::slot::Slot::Running(change) => Some(change),
            _ => None,
        };
        let matching: Vec<TaskId> = state
            .tasks
            .0
            .with_rows
            .iter()
            .copied()
            .filter(|&id| {
                if id == acceptor {
                    return false;
                }
                if acceptor_runs_docs {
                    let reporter_runs_docs = running_change
                        .and_then(|change| change.stage_of(id, &state.tasks))
                        .is_some_and(|stage| stage.layer.facts().runs_docs);
                    if !reporter_runs_docs {
                        return false;
                    }
                }
                state.tasks.get(id).is_some_and(|run| {
                    run.pending_seam_rows.iter().any(|(row_id, paths)| {
                        acceptor_briefed.contains(&(id, row_id.clone()))
                            && paths
                                .iter()
                                .any(|path| accept_writes.iter().any(|entry| entry.covers(path)))
                    })
                })
            })
            .collect();
        for reporter in matching {
            state.tasks.update(reporter, &mut state.clock, |run| {
                let mut cleared = BTreeSet::new();
                run.pending_seam_rows.retain(|row_id, paths| {
                    if !acceptor_briefed.contains(&(reporter, row_id.clone())) {
                        return true;
                    }
                    paths.retain(|path| !accept_writes.iter().any(|entry| entry.covers(path)));
                    if paths.is_empty() {
                        cleared.insert(row_id.clone());
                        false
                    } else {
                        true
                    }
                });
                if !cleared.is_empty() {
                    run.rows.retain(|row| !cleared.contains(&row.id()));
                }
            });
        }
    }

    /// Marks `stage_key` as `AuditProgress::Done` when no non-back open or deciding task blocks
    /// its audit (or its cycle cap is reached), otherwise re-opens it for a fresh audit cycle once
    /// the newly grown tasks finish.
    fn finish_or_reopen_stage_audit(&mut self, stage_key: StageKey) {
        let state = &mut self.state;
        let ready_to_finish = match &*state.slot {
            crate::slot::Slot::Running(change) => {
                let deciding_blocks = state.tasks.has_deciding()
                    && state.tasks.deciding_ids().into_iter().any(|id| {
                        change
                            .plan
                            .task_blocks_stage_audit(id, &stage_key, &state.tasks)
                    });
                !deciding_blocks && change.plan.stage_ready_for_audit(&stage_key, &state.tasks)
            }
            _ => true,
        };
        let accepts = state.accepts.edit(&mut state.clock);
        if ready_to_finish || accepts.audit_cycle(&stage_key) >= crate::audit::MAX_AUDIT_CYCLES {
            accepts.audited.insert(stage_key, AuditProgress::Done);
        } else {
            let cycle = accepts.audit_cycle(&stage_key).max(1);
            accepts.audit_cycles.insert(stage_key.clone(), cycle);
            accepts.audited.remove(&stage_key);
        }
    }

    /// Applies the post-carry adversarial audit transition decided by an accepted task's judgement.
    fn apply_audit_outcome(&mut self, task: TaskId, audit: AuditOutcome) {
        match audit {
            AuditOutcome::None => {}
            AuditOutcome::Candidate(stage_key) => {
                let state = &mut self.state;
                state
                    .accepts
                    .edit(&mut state.clock)
                    .audit_candidates
                    .insert(stage_key);
            }
            AuditOutcome::CriticDone(stage_key) => {
                self.finish_or_reopen_stage_audit(stage_key);
            }
            AuditOutcome::SpawnConsolidators {
                stage,
                next_pass,
                clusters,
                consumed_rows,
            } => {
                let state = &mut self.state;
                let mut cycle = state.accepts.audit_cycle(&stage).max(1);
                let mut empty_added = false;
                if let crate::slot::Slot::Running(running_change) =
                    state.slot.edit(&mut state.clock)
                {
                    let tag = format!("c{}", running_change.id);
                    let (free, added) = in_free_cycle(cycle, |cycle| {
                        running_change.plan.add_audit_consolidators(
                            &stage,
                            &tag,
                            cycle,
                            next_pass,
                            &clusters,
                            &mut state.tasks.moving(&mut state.clock),
                        )
                    });
                    cycle = free;
                    empty_added = added.is_empty();
                }
                let accepts = state.accepts.edit(&mut state.clock);
                accepts.audit_cycles.insert(stage.clone(), cycle);
                accepts.audited.insert(
                    stage.clone(),
                    AuditProgress::Consolidating { pass: next_pass },
                );
                if !consumed_rows.is_empty() {
                    state.tasks.update(task, &mut state.clock, |run| {
                        run.rows.retain(|row| !consumed_rows.contains(&row.id()));
                    });
                }
                if empty_added {
                    self.finish_or_reopen_stage_audit(stage);
                }
            }
        }
    }

    /// Stages in `AuditProgress::Consolidating` whose consolidators have closed and whose
    /// [`fair_layer::AuditPolicy`] does not run another critic round after this pass.
    fn consolidations_finished_without_verify(&self) -> Vec<StageKey> {
        let state = &self.state;
        if state.accepts.audit_candidates.is_empty() {
            return Vec::new();
        }
        let crate::slot::Slot::Running(change) = &*state.slot else {
            return Vec::new();
        };
        state
            .accepts
            .audit_candidates
            .iter()
            .filter_map(|stage| {
                let Some(AuditProgress::Consolidating { pass }) = state.accepts.audited.get(stage)
                else {
                    return None;
                };
                let verifies = change
                    .plan
                    .works()
                    .stage_of(stage)
                    .and_then(|resolved| resolved.layer.audit_policy())
                    .is_some_and(|policy| policy.verifies_after(*pass));
                if verifies {
                    return None;
                }
                let consolidator_open = state.tasks.graph().open_ids().iter().any(|&id| {
                    state.tasks.task(id).is_some_and(|task| {
                        matches!(task.audit(), Some(AuditTask::Consolidate { .. }))
                    }) && change
                        .plan
                        .tile_of(id, &state.tasks)
                        .is_some_and(|tile| tile.stage().key() == *stage)
                });
                (!consolidator_open).then(|| stage.clone())
            })
            .collect()
    }

    /// Advances post-carry adversarial audits for eligible stages whose tasks (and earlier-rank
    /// stages of the same deliverable and kind) are all closed and not waiting on a decision:
    /// finishes (or re-opens on post-audit wakes) stages whose final consolidator pass skips
    /// verification, and spawns the next read-only critic round for every other ready stage,
    /// without waiting for unrelated open or waiting downstream stages.
    pub(crate) fn advance_audit(&mut self) {
        for stage in self.consolidations_finished_without_verify() {
            self.finish_or_reopen_stage_audit(stage);
        }
        let state = &mut self.state;
        if state.accepts.audit_candidates.is_empty() {
            return;
        }
        let crate::slot::Slot::Running(change) = &*state.slot else {
            return;
        };
        let eligible: Vec<(StageKey, u32, u32, u32)> = state
            .accepts
            .audit_candidates
            .iter()
            .filter_map(|stage| match state.accepts.audited.get(stage) {
                None => {
                    let next_cycle = state.accepts.audit_cycle(stage).saturating_add(1);
                    Some((stage.clone(), next_cycle, 1, 0))
                }
                Some(AuditProgress::Consolidating { pass }) => {
                    let cycle = state.accepts.audit_cycle(stage).max(1);
                    Some((stage.clone(), cycle, pass.saturating_add(1), *pass))
                }
                Some(AuditProgress::Critic { .. } | AuditProgress::Done) => None,
            })
            .collect();
        if eligible.is_empty() {
            return;
        }
        let deciding: Vec<TaskId> = if state.tasks.has_deciding() {
            state.tasks.deciding_ids()
        } else {
            Vec::new()
        };
        let to_spawn: Vec<(StageKey, u32, u32, u32)> = eligible
            .into_iter()
            .filter(|(stage, ..)| {
                !deciding
                    .iter()
                    .any(|&id| change.plan.task_blocks_stage_audit(id, stage, &state.tasks))
                    && change.plan.stage_ready_for_audit(stage, &state.tasks)
            })
            .collect();
        if to_spawn.is_empty() {
            return;
        }
        let crate::slot::Slot::Running(change) = state.slot.edit(&mut state.clock) else {
            return;
        };
        let tag = format!("c{}", change.id);
        let mut updates = Vec::with_capacity(to_spawn.len());
        for (stage, cycle, pass, consolidator_passes) in to_spawn {
            let (cycle, added) = in_free_cycle(cycle, |cycle| {
                change.plan.add_audit_critic(
                    &stage,
                    &tag,
                    cycle,
                    pass,
                    consolidator_passes,
                    &mut state.tasks.moving(&mut state.clock),
                )
            });
            let progress = if added.is_some() {
                AuditProgress::Critic {
                    pass,
                    consolidator_passes,
                }
            } else {
                AuditProgress::Done
            };
            updates.push((stage, cycle, progress));
        }
        let accepts = state.accepts.edit(&mut state.clock);
        for (stage, cycle, progress) in updates {
            accepts.audit_cycles.insert(stage.clone(), cycle);
            accepts.audited.insert(stage, progress);
        }
    }

    /// Parks `task` back in waiting behind grown/existing upstream or sibling tiles with its
    /// worker's edits kept, which its next steps bring over what landed, attaching `refused` to
    /// each owning tile's `blocked_note`, and adding wait edges after checking for cycles. Returns
    /// `(seat, hand_back, cycle_stuck_words)` where `Some(words)` means a post-grow cycle was
    /// detected and `task` was escalated to `Stuck` instead of deadlocking.
    pub(crate) fn block_on_upstream(
        &mut self,
        blocked: BlockedUpstream,
        next: &mut crate::slot::Next,
    ) -> (Option<SeatId>, Option<HandBack>, Option<crate::LayerWords>) {
        let BlockedUpstream {
            task,
            growth,
            grew_tiles,
            existing_deps,
            refused,
            dep_tile_notes,
            extra_notes,
            consumed_rows,
        } = blocked;
        let change_id = self.in_slot().map(|slot| slot.change.id);
        self.live.checks_asked.remove(&task);
        let seat = (self.state.tasks.state(task)).and_then(TaskState::seat);
        let held_seat = seat.filter(|seat| self.state.seats.of_task(task) == Some(*seat));
        let of = (self.state.tasks.get(task))
            .and_then(|run| run.handed.as_ref().and(run.last_hand_back));
        let mut deps = self.grow(growth);
        deps.extend(existing_deps);
        let state = &mut self.state;
        for &dep in &deps {
            let dep_tile = state
                .tasks
                .get(dep)
                .map(|run| run.entry().tile_key().clone());
            state.tasks.update(dep, &mut state.clock, |run| {
                if dep_tile_notes.is_empty() {
                    for line in &refused {
                        if !run.blocked_note.contains(line) {
                            run.blocked_note.push(line.clone());
                        }
                    }
                } else if let Some(tile) = dep_tile.as_ref() {
                    for (note_tile, line) in &dep_tile_notes {
                        if note_tile == tile && !run.blocked_note.contains(line) {
                            run.blocked_note.push(line.clone());
                        }
                    }
                }
            });
        }
        for (waiting_id, line) in extra_notes {
            state.tasks.update(waiting_id, &mut state.clock, |run| {
                if !run.blocked_note.contains(&line) {
                    run.blocked_note.push(line);
                }
            });
        }
        state.tasks.update(task, &mut state.clock, |run| {
            let held = run.held_edits();
            run.sent_back = None;
            run.checks.clear();
            for consumed in &consumed_rows {
                if let Some(pos) = run.rows.iter().position(|row| row == consumed) {
                    run.rows.remove(pos);
                }
            }
            run.upstream_grew.extend(grew_tiles);
            run.reblocks = run.reblocks.saturating_add(1);
            run.wait_with(held);
        });
        let mut cycle_stuck = None;
        if let crate::slot::Slot::Running(change) = state.slot.edit(&mut state.clock)
            && let Err(cycle) =
                change
                    .plan
                    .wait_on(task, &deps, &mut state.tasks.moving(&mut state.clock))
        {
            let words = cycle_stuck_words(&cycle);
            state.tasks.update(task, &mut state.clock, |run| {
                let stuck =
                    TaskState::Stuck(crate::StuckOn(StuckOnKind::Judged(vec![words.clone()])));
                run.enter(stuck);
                said_stuck(change_id, task, run, next);
            });
            cycle_stuck = Some(words);
        }
        let _ = state.seats.free_task(task, &mut state.clock);
        (held_seat, of, cycle_stuck)
    }

    /// A worker handed back `task`'s workspace, which waits in the task's part until a judge's readout takes it. Refused unless the change's tasks run and the task works.
    pub(crate) fn hand(
        &mut self,
        task: TaskId,
        handed: Handed,
    ) -> Result<HandBack, Refused<Handed>> {
        if let Err(found) = self.running() {
            return Err(Refused::of(handed, found));
        }
        let state = &mut self.state;
        if !matches!(state.tasks.state(task), Some(TaskState::Working { .. })) {
            let found = (state.tasks.state(task))
                .map_or(StateFound(StateFoundKind::NoTask), |run| {
                    StateFound(StateFoundKind::Task(run.clone()))
                });
            return Err(Refused::of(handed, found));
        }
        let mut of = HandBack::FIRST;
        state.tasks.update(task, &mut state.clock, |run| {
            of = run.hand(handed);
        });
        Ok(of)
    }

    /// A worker reported on `task`, which waits in the task's part until a report's readout takes it. Refused unless the change's tasks run and the task's worker holds it.
    pub(crate) fn note_report(
        &mut self,
        task: TaskId,
        report: Report<RowId>,
    ) -> Result<FindingNumber, Refused<Report<RowId>>> {
        if let Err(found) = self.running() {
            return Err(Refused::of(report, found));
        }
        let state = &mut self.state;
        if (state.tasks.state(task))
            .and_then(TaskState::seat)
            .is_none()
        {
            let found = (state.tasks.state(task))
                .map_or(StateFound(StateFoundKind::NoTask), |run| {
                    StateFound(StateFoundKind::Task(run.clone()))
                });
            return Err(Refused::of(report, found));
        }
        let mut of = FindingNumber::FIRST;
        state.tasks.update(task, &mut state.clock, |run| {
            of = run.note(report);
        });
        Ok(of)
    }

    /// Whether a read of `task` that failed is asked again: its first failure on the machine's fault since its result changed, recorded on its run so a second sticks it.
    pub(crate) fn retries_read(&mut self, task: TaskId, files_at_fault: bool) -> bool {
        let state = &mut self.state;
        let Some(run) = state.tasks.get(task) else {
            return false;
        };
        if files_at_fault || run.read_failed || !run.state().can_stick() {
            return false;
        }
        state
            .tasks
            .update(task, &mut state.clock, |run| run.read_failed = true);
        true
    }

    /// Marks `task` stuck on `on`, a failure a person decides, and frees the seat that held it; whether it stuck, which a task absent, closed or stuck already does not.
    pub(crate) fn stick(
        &mut self,
        task: TaskId,
        on: crate::StuckOn,
        next: &mut crate::slot::Next,
    ) -> bool {
        let change = self.in_slot().map(|slot| slot.change.id);
        self.live.checks_asked.remove(&task);
        let state = &mut self.state;
        let Some(was) = state.tasks.state(task) else {
            return false;
        };
        if !was.can_stick() {
            return false;
        }
        state.tasks.update(task, &mut state.clock, |run| {
            run.stick(on);
            said_stuck(change, task, run, next);
        });
        let _ = state.seats.free_task(task, &mut state.clock);
        true
    }

    /// Runs a stuck `task` again with `model` in place of its own when given. Refused unless the change's tasks run and the task is stuck.
    pub(crate) fn retry(
        &mut self,
        task: TaskId,
        from: RetryFrom,
        model: Option<fair_base::ModelName>,
    ) -> Result<(), StateFound> {
        let accepted = self.running()?.accepted.clone();
        let state = &mut self.state;
        let prior_refused = match state.tasks.state(task) {
            Some(TaskState::Stuck(stuck)) => match &stuck.0 {
                StuckOnKind::Repeats(refused) if !refused.is_empty() => Some(refused.clone()),
                _ => None,
            },
            _ => return Err(StateFound(StateFoundKind::NoTaskDecision)),
        };
        self.live.checks_asked.remove(&task);
        state.tasks.update(task, &mut state.clock, |run| {
            // A retry counts its send-backs, upstream re-blocks, check retries, and host relaunches afresh.
            run.send_backs = 0;
            run.reblocks = 0;
            run.relaunches = 0;
            run.check_retries.clear();
            // The sessions that ended without a submit count on while it runs on the same input: its saved edits over the same accepted tip.
            run.handed_by = None;
            let moved = (run.base.as_ref()).is_some_and(|base| base.base != accepted);
            if matches!(from, RetryFrom::Steps) || moved {
                run.unsubmitted = crate::slot::Unsubmitted::default();
            }
            if matches!(from, RetryFrom::SavedEdits)
                && let Some(commit) = run.kept.clone()
            {
                run.base.get_or_insert_with(|| TaskBase {
                    base: accepted.clone(),
                    steps: accepted.clone(),
                });
                run.wait_with(Some(commit));
                if let Some(refused) = prior_refused
                    && let Some(of) = run.last_hand_back
                {
                    run.sent_back = Some(Box::new((of, refused)));
                }
            } else {
                if matches!(from, RetryFrom::Steps) {
                    run.draft = fair_project::StatedTies::default();
                }
                run.wait_with(None);
            }
        });
        if model.is_some()
            && let crate::slot::Slot::Running(change) = state.slot.edit(&mut state.clock)
        {
            change.model = model;
        }
        Ok(())
    }

    /// Whether `decided` retries a task stuck on a reason only a person decides.
    pub(crate) fn retries_for_person(&self, decided: &crate::Decided) -> bool {
        let crate::Decided::Retry { task, .. } = decided else {
            return false;
        };
        matches!(self.state.tasks.state(*task), Some(TaskState::Stuck(on)) if on.person_decides())
    }
}

/// What happens to a task whose seat closed: it sticks on a reason its session never ran for, it sticks as its session ended with why, or it relaunches on a fresh seat (`by` none for the host, some for a person) after its session closed with why, or after no session ran on it when not `ran`.
pub(crate) enum SeatClose {
    Stick(crate::StuckOn),
    Ended(Option<crate::LayerWords>),
    Relaunch {
        by: Option<fair_base::Speaker>,
        why: Option<crate::LayerWords>,
        ran: bool,
    },
}

impl Carrying {
    /// The session of `seat` is gone or retired, leaving its worktree's edits at `kept` when it held a task: the seat goes, and the task sticks or waits for a seat again from `kept`. A host relaunch advances the task's relaunch count; a person's relaunch resets it. A session that ran and made no submit of its own counts on the task's run of such sessions, and one that ends as the [`crate::slot::UNSUBMITTED_SESSIONS`]th sticks the task on them. A task whose result waits to be judged keeps it.
    pub(crate) fn seat_closed(
        &mut self,
        seat: SeatId,
        kept: Option<ReadCommit>,
        close: SeatClose,
        said: &mut crate::slot::Next,
    ) {
        let change = self.in_slot().map(|slot| slot.change.id);
        let accepted = self.in_slot().map(|slot| slot.accepted.clone());
        let state = &mut self.state;
        let Some(task) = state.seats.closed(seat) else {
            return;
        };
        let Some(TaskState::Working {
            current,
            kept: was_kept,
            ..
        }) = state.tasks.state(task).cloned()
        else {
            return;
        };
        let kept_commit = kept.or_else(|| was_kept.then(|| current.clone()));
        let refreshed = matches!(close, SeatClose::Relaunch { .. }) && kept_commit.is_none();
        let has_transform_steps = state
            .tasks
            .get(task)
            .and_then(|run| run.base.as_ref())
            .is_some_and(|b| b.base != b.steps);
        let run = state.tasks.get(task);
        let unsubmitted = match &close {
            SeatClose::Stick(_) | SeatClose::Relaunch { ran: false, .. } => None,
            SeatClose::Ended(why) | SeatClose::Relaunch { why, .. } => {
                run.and_then(|run| run.closed_unsubmitted(seat, why.clone()))
            }
        };
        let at_bound = run.is_some_and(|run| run.unsubmitted_at_bound(seat));
        // A relaunch with kept edits waits, so its steps bring them over what landed, inside its grant.
        let (next, relaunched_by) = match close {
            SeatClose::Stick(on) => (TaskState::Stuck(on), None),
            SeatClose::Ended(why) => {
                let on = match unsubmitted.clone().filter(|_| at_bound) {
                    Some(streak) => StuckOnKind::Unsubmitted(streak),
                    None => StuckOnKind::Ended { why },
                };
                (TaskState::Stuck(crate::StuckOn(on)), None)
            }
            SeatClose::Relaunch { by, .. } if !refreshed || has_transform_steps => {
                (TaskState::Waiting, Some(by))
            }
            SeatClose::Relaunch { by, .. } => (
                TaskState::NeedsSeat {
                    kept: false,
                    current: accepted.clone().unwrap_or(current),
                },
                Some(by),
            ),
        };
        state.tasks.update(task, &mut state.clock, |run| {
            if refreshed {
                if has_transform_steps {
                    run.base = None;
                } else if let Some(tip) = accepted {
                    run.base = Some(TaskBase {
                        base: tip.clone(),
                        steps: tip,
                    });
                }
            }
            if let Some(by) = relaunched_by {
                run.relaunches = if by.is_some() {
                    0
                } else {
                    run.relaunches.saturating_add(1)
                };
            }
            if let Some(streak) = unsubmitted {
                run.unsubmitted = streak;
            }
            if matches!(next, TaskState::Waiting) {
                run.wait_with(kept_commit);
            } else {
                if let Some(commit) = kept_commit {
                    run.kept = Some(commit);
                }
                run.enter(next);
            }
            said_stuck(change, task, run, said);
        });
    }
}

/// The first audit cycle from `cycle` on whose tasks `add` adds to the plan, with what it added. `add` refuses only a cycle whose tiles' keys other tiles have, and each cycle names its tiles anew.
fn in_free_cycle<T>(
    mut cycle: u32,
    mut add: impl FnMut(u32) -> Result<T, ScheduleError>,
) -> (u32, T) {
    loop {
        match add(cycle) {
            Ok(added) => return (cycle, added),
            Err(_taken) => cycle = cycle.saturating_add(1),
        }
    }
}

/// Says that the task `task` of `change` got stuck: the one fact every method that sticks a task says as it applies it.
fn said_stuck(
    change: Option<crate::ChangeId>,
    task: TaskId,
    run: &mut TaskRun,
    next: &mut crate::slot::Next,
) {
    if let (Some(change), TaskState::Stuck(on)) = (change, run.state()) {
        next.say(crate::Said::Stuck {
            change,
            task,
            on: on.clone(),
        });
    }
    if let (Some(why), Some(batch)) = (run.unfinished.take(), run.entry.batch()) {
        let of = (batch.grant().iter())
            .filter(|entry| **entry != RepoEntry::File(RepoPath::from(&fair_base::DesignFile::IDS)))
            .cloned()
            .collect();
        let unfinished = NoticeKind::DesignUnfinished { of, why };
        next.say(crate::Said::Notice(crate::Notice(unfinished)));
    }
}

/// The rows of each file of `changed` the result of `task` writes over what another accepted task of the change in `slot` wrote there, the two tasks waiting on neither: the later result, `merged`, stands. The ids table is no such file, since the rows of both reach it.
fn overlaps(
    slot: InSlot<'_>,
    task: TaskId,
    accepted: &fair_project::Snapshot<'_>,
    merged: &fair_project::Snapshot<'_>,
    changed: ChangedFiles<'_>,
) -> Result<Vec<Row>, CarryError> {
    let named = |id: TaskId| task_named(slot.change, slot.tasks, id);
    let mut rows = Vec::new();
    for path in (changed.paths()).filter(|path| !fair_project::merges_as_rows(path)) {
        let Some(earlier) = slot.written_by(path) else {
            continue;
        };
        if earlier == task
            || slot.tasks.0.graph.waits_on(task, earlier)
            || slot.tasks.0.graph.waits_on(earlier, task)
            || accepted.blob(path)? == merged.blob(path)?
        {
            continue;
        }
        let (earlier, later) = (named(earlier), named(task));
        let text = format!(
            "{earlier} and {later} both wrote {path}, and neither waits on the other. The later result, from {later}, stands."
        );
        let at = fair_layer::RowAt::Path(path.clone());
        let noted = Noted::new(
            &kinds::OVERLAP,
            at,
            FindingKind::from(fair_base::ReportKind::DISAGREEMENT),
            fair_base::said!(&text),
        );
        rows.push(fair_propagate::row_of_noted(&noted));
    }
    Ok(rows)
}

/// The stage and units of `id`, a task of `change` among `tasks`, as a row names it: a task's id is the change's own.
fn task_named(change: &crate::change::Change<Plan>, tasks: &Tasks, id: TaskId) -> String {
    let units: Vec<String> = (change.plan.units_of(id, tasks).iter())
        .map(ToString::to_string)
        .collect();
    let stage = change.stage_of(id, tasks).map(ToString::to_string);
    format!("{} {}", stage.unwrap_or_default(), units.join(", "))
}

/// The row of each of `met`, the rows the result of `task` wrote of links of the ties table a result accepted since its base also wrote, which the earlier result's word keeps.
fn rows_overlap(slot: InSlot<'_>, task: TaskId, met: &TiesEdit) -> Vec<Row> {
    let later = task_named(slot.change, slot.tasks, task);
    (met.rows())
        .map(|tie| {
            let at = tie.node().map_or(fair_layer::RowAt::Nothing, fair_layer::RowAt::Node);
            let text = format!(
                "{later} and a result accepted before it both wrote the link of this row of the ties table, and neither waits on the other. The earlier row stands: {}",
                fair_base::Word::word(tie)
            );
            let noted = (Noted::new(
                &kinds::OVERLAP,
                at,
                FindingKind::from(fair_base::ReportKind::DISAGREEMENT),
                fair_base::said!(&text),
            ))
            .detailed(&crate::reading::tie_digest(tie));
            fair_propagate::row_of_noted(&noted)
        })
        .collect()
}

/// The work over `at` of each stage of `works`, a plan's, that a row of `rows`, the rows a result wrote and removed, wakes: either by [`RowUse::Wakes`] (the stage reads the role and does not write or judge it), or for a strictly downstream non-judging reader of the same deliverable and kind when `writer` is given (allowing a downstream layer such as `skeleton` to refine `places` rows without breaking upstream `module_map` -> `skeleton` wakes or creating a reverse cycle), or any reading stage on restore (`writer.is_none()`).
pub(crate) fn waking_works(
    at: &Revision<'_>,
    works: &Works,
    rows: &TiesEdit,
    writer: Option<&Stage>,
) -> Result<Works, CarryError> {
    let mut now = Works::default();
    if rows.is_empty() {
        return Ok(now);
    }
    for (stage, work) in works.iter() {
        let touched = (rows.rows()).any(|tie| {
            let role = tie.role();
            let role_wakes = RowUse::Wakes.takes(work.rows(), role)
                || match writer {
                    Some(from) => {
                        stage.deliverable == from.deliverable
                            && stage.layer.kind() == from.layer.kind()
                            && stage.layer.rank() > from.layer.rank()
                            && work.rows().reads.contains(&role)
                            && !work.rows().judges.contains(&role)
                    }
                    None => RowUse::Reads.takes(work.rows(), role),
                };
            role_wakes
                && (tie.is_of(stage.deliverable)
                    || tie
                        .node()
                        .is_some_and(|node| !work.units_reaching(node).is_empty()))
        });
        if !touched {
            continue;
        }
        if let Some(work) = Work::at(at, stage)? {
            now.insert(stage.clone(), work);
        }
    }
    Ok(now)
}

/// Re-evaluates stages whose deliverable covers a path written by `task` (including
/// cross-deliverable mutations into another deliverable's folder) or had tie rows moved in
/// `rows_moved`, excluding `stage` itself and same-(deliverable, kind) stages at rank `<= stage`,
/// and wakes any non-held units whose `stale_on` inputs changed (or newly appeared).
#[expect(
    clippy::too_many_arguments,
    reason = "re-evaluates downstream stage work from already-open judge state"
)]
fn add_downstream_input_wakes(
    plan: &Plan,
    tasks: &Tasks,
    merged_at: &Revision<'_>,
    stage: &Stage,
    task: TaskId,
    changed: ChangedFiles<'_>,
    rows_moved: &TiesEdit,
    grows: &mut Grows,
) -> Result<(), CarryError> {
    if changed.paths().next().is_none() && rows_moved.is_empty() {
        return Ok(());
    }
    let design = merged_at.at().design();
    let deliverables = design.deliverables();
    let source_deliv = deliverables.get(&stage.deliverable);
    let source_touched = source_deliv.is_some_and(|deliv| {
        changed
            .paths()
            .any(|path| fair_base::KeptFolder::of(path).is_none() && deliv.entry().covers(path))
            || rows_moved.rows().any(|tie| tie.is_of(stage.deliverable))
    });
    let targets: Vec<Stage> = plan
        .works()
        .iter()
        .map(|(other, _)| other)
        .filter(|other| {
            if *other == stage {
                return false;
            }
            if other.deliverable == stage.deliverable
                && other.layer.kind() == stage.layer.kind()
                && other.layer.rank() <= stage.layer.rank()
            {
                return false;
            }
            let other_deliv = deliverables.get(&other.deliverable);
            let file_touches = other_deliv.is_some_and(|deliv| {
                changed.paths().any(|path| {
                    fair_base::KeptFolder::of(path).is_none() && deliv.entry().covers(path)
                })
            });
            let ties_touch =
                !rows_moved.is_empty() && rows_moved.rows().any(|tie| tie.is_of(other.deliverable));
            let shares_covered_nodes = source_touched
                && other.layer.facts().reads_covered_inputs
                && other.deliverable != stage.deliverable
                && other.layer.kind() != stage.layer.kind()
                && source_deliv.zip(other_deliv).is_some_and(|(src, dst)| {
                    design.parts().iter().any(|part| {
                        part.as_node().is_some()
                            && design.holds_part(src, part)
                            && design.holds_part(dst, part)
                    })
                });
            file_touches || ties_touch || shares_covered_nodes
        })
        .cloned()
        .collect();
    for other in targets {
        if let Some(work) = Work::at(merged_at, &other)? {
            plan.add_input_change_wakes(grows, &other, work, task, tasks);
        }
    }
    Ok(())
}

/// The items a result added or changed, as its layer read them over the task's input.
type Shapes = Result<Vec<fair_layer::ShapeMoved>, CarryError>;

/// What one accepted result of a change reaches: the change in the slot, its task and stage, the project at the task's input and with the result merged, each with its stages, and the tip's code index.
struct Reach<'a> {
    slot: InSlot<'a>,
    task: TaskId,
    stage: &'a Stage,
    own_units: &'a [fair_layer::UnitKey],
    before: &'a Revision<'a>,
    after: &'a Revision<'a>,
    index: Option<&'a fair_layer::Index>,
}

impl Reach<'_> {
    /// What the result, which added or changed the items `shapes` and wrote and removed the rows `rows_moved` of the ties table, wakes, unless its layer wakes nothing or wakes nothing while the change's edits all stand, as `standing` says they do: the units sure to refer to an item whose shape it moved, each once in the change, and when it moved rows, the units those rows reach by the rows they read, by the one rule.
    fn woken(
        &self,
        shapes: &Shapes,
        rows_moved: &TiesEdit,
        standing: bool,
    ) -> Result<(Woken, Grows), CarryError> {
        let mut woken = Woken::default();
        let mut grows = self.slot.change.plan.empty_grows();
        let layer = &self.stage.layer;
        if !layer.facts().result_wakes.wakes(standing) {
            return Ok((woken, grows));
        }
        self.shapes(shapes, &mut woken, &mut grows)?;
        if !rows_moved.is_empty() {
            self.rows(layer, rows_moved, &mut grows)?;
        }
        Ok((woken, grows))
    }

    /// Whether every failing path in `other_paths` is an output of a downstream unit that this
    /// result's moved signatures will wake once accepted, so accepting this task first unblocks
    /// those callers instead of deadlocking them against the pre-change signature.
    fn shapes_wake_all(
        &self,
        shapes: &Shapes,
        standing: bool,
        other_paths: &[RepoPath],
    ) -> Result<bool, CarryError> {
        if other_paths.is_empty() || !self.stage.layer.facts().result_wakes.wakes(standing) {
            return Ok(false);
        }
        let shapes: Vec<fair_layer::ShapeMoved> = (shapes.clone()?.into_iter())
            .filter(|shape| !self.slot.accepts.shapes_seen.contains(shape))
            .collect();
        if shapes.is_empty() {
            return Ok(false);
        }
        let own_units: BTreeSet<&fair_layer::UnitKey> = self.own_units.iter().collect();
        let mut woken_outputs = Vec::new();
        for (other, work) in self.slot.change.plan.works().iter() {
            if other.layer.kind() != self.stage.layer.kind() || !other.layer.tracks_referrers() {
                continue;
            }
            let Some(referring) = self.after.stage(other).or_else(|| self.before.stage(other))
            else {
                continue;
            };
            let referrers = layered(referring.as_ref(), referring.referrers(&shapes, self.index))?;
            for (unit, _) in referrers.sure {
                if other == self.stage && own_units.contains(&unit) {
                    continue;
                }
                let at = LayerUnit::of(other, unit.clone());
                if self.slot.accepts.chained.contains(&at) {
                    continue;
                }
                if let Some(u) = work.units().get(&unit) {
                    woken_outputs.extend(u.stated().outputs().iter().cloned());
                }
            }
        }
        Ok(other_paths
            .iter()
            .all(|path| woken_outputs.iter().any(|entry| entry.covers(path))))
    }

    /// The units sure to refer to an item whose shape the result moved and no earlier result of the change moved, each woken once in the change.
    fn shapes(
        &self,
        shapes: &Shapes,
        woken: &mut Woken,
        grows: &mut Grows,
    ) -> Result<(), CarryError> {
        let (plan, accepts) = (&self.slot.change.plan, self.slot.accepts);
        let shapes: Vec<fair_layer::ShapeMoved> = (shapes.clone()?.into_iter())
            .filter(|shape| !accepts.shapes_seen.contains(shape))
            .collect();
        if shapes.is_empty() {
            return Ok(());
        }
        if self.index.is_none() {
            woken.notices.push(Notice(NoticeKind::Unindexed));
        }
        let own_units: BTreeSet<&fair_layer::UnitKey> = self.own_units.iter().collect();
        let mut again = Vec::new();
        for (other, work) in plan.works().iter() {
            if other.layer.kind() != self.stage.layer.kind() || !other.layer.tracks_referrers() {
                continue;
            }
            let Some(referring) = self.after.stage(other).or_else(|| self.before.stage(other))
            else {
                continue;
            };
            let referrers = layered(referring.as_ref(), referring.referrers(&shapes, self.index))?;
            for (unit, moved) in referrers.sure {
                if other == self.stage && own_units.contains(&unit) {
                    continue;
                }
                let at = LayerUnit::of(other, unit.clone());
                if accepts.chained.contains(&at) || woken.chained.contains(&at) {
                    again.extend(
                        work.units()
                            .get(&unit)
                            .into_iter()
                            .flat_map(|unit| unit.stated().outputs().iter().cloned()),
                    );
                    continue;
                }
                if plan.add_shape_wake(grows, other, &unit, &moved, self.task) {
                    woken.chained.push(at);
                }
            }
        }
        if !again.is_empty() {
            woken.notices.push(Notice(NoticeKind::ShapesAgain(again)));
        }
        woken.seen = shapes;
        Ok(())
    }

    /// The works `rows`, the rows the result wrote and removed, wake by the one wake rule, read again over the merged result, which the accept moves the plan to, and the units of them that gained a part the change carries.
    fn rows(
        &self,
        layer: &LayerInUse,
        rows: &TiesEdit,
        grows: &mut Grows,
    ) -> Result<(), CarryError> {
        let plan = &self.slot.change.plan;
        let now = waking_works(self.after, plan.works(), rows, Some(self.stage))?;
        let why = layer.facts().rows_wake_as;
        // The result's own units read the rows it stated, so they are carried at the inputs the rows give.
        let own = if now.get(self.stage).is_none() {
            Work::at(self.after, self.stage)?.map(|work| (self.stage, work))
        } else {
            None
        };
        plan.add_rereads(
            grows,
            (&now, self.after),
            own,
            (why, self.task),
            self.slot.tasks,
        )
        .map_err(CarryError::from_schedule)
    }
}

/// The place a worker or a reviewer named, read against the design and the files at `at`: none for neither, a node by the language's one rule, or a file's path: words that are no node's name, or a file `at` holds; a folder's path is refused.
pub(crate) fn name_place(
    at: &fair_project::ProjectAt<'_>,
    place: Option<&fair_project::NamedPlace>,
    kind: fair_base::ReportKind,
    targets: &[RepoPath],
) -> Result<Result<fair_layer::RowAt, ReportRefused>, CarryError> {
    if kind.concrete_edit() && place.is_none() && targets.is_empty() {
        return Ok(Err(ReportRefused(ReportRefusedKind::NoTarget)));
    }
    if !kind.concrete_edit() && !targets.is_empty() {
        return Ok(Err(ReportRefused(ReportRefusedKind::UnexpectedTargets)));
    }
    for path in targets {
        if let FoundPath::Dir(dir) = fair_base::NamedPath::from(path.clone())
            .among(at.files())
            .map_err(ProjectError::from)?
        {
            return Ok(Err(ReportRefused(ReportRefusedKind::Folder(dir))));
        }
    }
    let Some(place) = place else {
        return Ok(Ok(fair_layer::RowAt::Nothing));
    };
    if let Some(Ok(key)) = place.node().map(|name| at.design().resolve(name)) {
        return Ok(Ok(fair_layer::RowAt::Node(key)));
    }
    let Some(named) = place.path() else {
        return Ok(Err(ReportRefused(ReportRefusedKind::NoPlace)));
    };
    let files = at.files();
    let nameless = place.node().is_none();
    match named.clone().among(files).map_err(ProjectError::from)? {
        FoundPath::File(path) => Ok(Ok(fair_layer::RowAt::Path(path))),
        FoundPath::Dir(dir) => Ok(Err(ReportRefused(ReportRefusedKind::Folder(dir)))),
        FoundPath::Absent(path) => Ok(if nameless {
            Ok(fair_layer::RowAt::Path(path))
        } else {
            Err(ReportRefused(ReportRefusedKind::NoPlace))
        }),
    }
}

/// Collects all failing design-check findings (errors and warnings) emitted by `revision`'s
/// project check and every stage covering a deliverable in `deliverables`.
fn deliverable_design_findings(
    revision: &Revision<'_>,
    deliverables: &BTreeSet<NodeKey>,
) -> Result<Vec<fair_lang::Finding>, CarryError> {
    let at = revision.at();
    let mut stated = at.findings()?;
    for stage_at in revision.stages() {
        let st = stage_at.stage();
        if !deliverables.contains(&st.deliverable) {
            continue;
        }
        match stage_at.findings() {
            Ok(found) => stated.extend(found),
            Err(error) if error.failure().of_the_files() => {
                stated.push(at.unread(st.deliverable, st.layer.name(), &error));
            }
            Err(error) => {
                return Err(CarryError(Carried::Layer(st.layer.name().clone(), error)));
            }
        }
    }
    Ok(at
        .design()
        .placed(stated)
        .into_iter()
        .filter(|finding| finding.severity().fails())
        .collect())
}

/// Checks a consolidator's `merged` snapshot against `accepted` for newly introduced failing
/// design-check findings across `deliverable` and any deliverable covering `touched`,
/// ignoring unrelated crates and pre-existing findings the consolidator cannot edit (even when
/// tie edits shift their line numbers in shared files such as `meta/ties.tsv`).
fn consolidated_design_regressions<'p>(
    engine: &Engine,
    found: &fair_layer::Found,
    accepted: &fair_project::Snapshot<'_>,
    merged: &fair_project::Snapshot<'_>,
    deliverable: NodeKey,
    touched: impl IntoIterator<Item = &'p RepoPath>,
) -> Result<Option<String>, CarryError> {
    let merged_at = match merged.at() {
        Ok(at) => at,
        Err(error) if error.failure().of_the_files() => {
            return Ok(Some(format!(
                "Design check failed on consolidated result:\n{error}"
            )));
        }
        Err(error) => return Err(error.into()),
    };
    let touched: Vec<&RepoPath> = touched.into_iter().collect();
    let mut deliverables = BTreeSet::from([deliverable]);
    for deliv in merged_at.design().deliverables().iter() {
        let entry = deliv.entry();
        if touched.iter().any(|p| entry.covers(p)) {
            deliverables.insert(deliv.key);
        }
    }
    let mut before_counts: BTreeMap<(fair_lang::FindingKey, String), usize> = BTreeMap::new();
    match accepted.at() {
        Ok(before_at) => {
            let before_rev = engine.read(before_at, found);
            for finding in deliverable_design_findings(&before_rev, &deliverables)? {
                let key = (finding.key().without_line(), finding.unplaced());
                *before_counts.entry(key).or_insert(0) += 1;
            }
        }
        Err(error) if error.failure().of_the_files() => {}
        Err(error) => return Err(error.into()),
    }
    let merged_rev = engine.read(merged_at, found);
    let mut regressions = Vec::new();
    for finding in deliverable_design_findings(&merged_rev, &deliverables)? {
        let key = (finding.key().without_line(), finding.unplaced());
        if let Some(count) = before_counts.get_mut(&key)
            && *count > 0
        {
            *count -= 1;
            continue;
        }
        regressions.push(finding.to_string());
    }
    if regressions.is_empty() {
        Ok(None)
    } else {
        Ok(Some(format!(
            "Design check failed on consolidated result:\n{}",
            regressions.join("\n")
        )))
    }
}

/// Quote the original file and the worker's account separately from the engine's instructions.
fn append_discovery(
    brief: &mut BriefText,
    repository: &Repository,
    found: &Discovery,
) -> Result<(), CarryError> {
    let original = repository.at(&found.kept)?.read_text(&found.path)?;
    let example = match original {
        Some(text) if text.len() <= MAX_PATCH_BYTES => text,
        Some(_) => "Large reproducer. Read the complete file from the cited commit.".to_owned(),
        None => "Reproducer unavailable as text. Defer the decision.".to_owned(),
    };
    brief.push_own(fair_base::said!(&format!(
        "\n{}\nWorker reports (unverified):\n",
        found.citation()
    )));
    for report in found.reports() {
        brief.push_own(report.clone().into());
        brief.push_own(fair_base::said!("\n"));
    }
    brief.push_own(fair_base::said!(&format!(
        "\nRefused reproducer, outside the managed suite:\n```rust\n{example}\n```\nCheck existing rules first. For stated behavior report the implementation or verification gap. Otherwise identify the caller, competing behavior and evidence of intent. Accept only by editing the design. To decline or defer, leave it unchanged. Explain your decision in the summary. Do not write tests or ties.\n"
    )));
    Ok(())
}

/// Appends rerun notes, downstream-blocked diagnostics, and edit intents onto `brief`.
fn append_brief_notes(
    brief: &mut BriefText,
    note: Option<&crate::RunNote>,
    blocked_note: &[crate::LayerWords],
    intents: &[&fair_base::SentWords],
) {
    if let Some(note) = note {
        brief.push_own(fair_base::said!("\n"));
        for words in note.words() {
            brief.push_own(words);
        }
        brief.push_own(fair_base::said!("\n"));
    }
    if !blocked_note.is_empty() {
        brief.push_own(fair_base::said!(
            "\nA downstream tile's check failed in files this tile writes. Fix these errors:\n"
        ));
        for words in blocked_note {
            brief.push_own(words.clone());
        }
        brief.push_own(fair_base::said!("\n"));
    }
    for intent in intents {
        brief.push_own(fair_base::said!("\nIt means: "));
        brief.push_own(fair_layer::LayerWords::from((*intent).clone()));
        brief.push_own(fair_base::said!("\n"));
    }
}

/// Appends a concise line listing the `check` tool names available to `task` (compile, targeted
/// tests, verify overlay, direct downstream consumer checks, and declared checks).
#[expect(
    clippy::too_many_arguments,
    reason = "reads task brief context across engine, change plan, revision, tree, and layer"
)]
fn append_worker_checks_brief(
    brief: &mut BriefText,
    engine: &Engine,
    change: &crate::change::Change<Plan>,
    tasks: &Tasks,
    revision: &Revision<'_>,
    tree: &fair_project::Snapshot<'_>,
    task: TaskId,
    layer: &dyn StageAt,
    seen: &crate::input::TaskSeen<'_>,
    run: &TaskRun,
) {
    let runs_full = runs_checks(layer, run.entry());
    let runs_compile_only =
        !runs_full && layer.layer().facts().runs_compile && run.entry().direction().runs_checks();
    if !runs_full && !runs_compile_only {
        return;
    }
    let Some(stage) = change.stage_of(task, tasks) else {
        return;
    };
    let Ok(at) = tree.at() else {
        return;
    };
    let design = at.design();
    let deliverables = design.deliverables();
    let cargo_toml = fair_base::fixed!(RepoPath, "Cargo.toml");
    let cargo_dir_at = |key: NodeKey| -> Option<fair_base::RepoDir> {
        match deliverables.get(&key)?.entry() {
            RepoEntry::Dir(dir) if tree.file(&dir.join(&cargo_toml)).ok().flatten().is_some() => {
                Some(dir)
            }
            _ => None,
        }
    };
    let grant = effective_grant(seen, run);
    let outputs = grant_of(seen, run.entry().batch());
    let covered = covered_for_grant(
        change,
        tasks,
        task,
        deliverables,
        stage.deliverable,
        layer.layer().facts().defers_doc_lints,
        (&grant, &outputs),
    );
    let cargo_dir =
        cargo_dir_at(stage.deliverable).or_else(|| covered.picked_first().find_map(&cargo_dir_at));
    let has_cargo = cargo_dir.is_some()
        || (runs_compile_only
            && matches!(
                deliverables
                    .get(&stage.deliverable)
                    .map(fair_lang::Deliverable::entry),
                Some(RepoEntry::Dir(_))
            ));

    let mut entries: Vec<String> = Vec::new();
    if has_cargo {
        push_cargo_check_entries(
            tree,
            cargo_dir.as_ref(),
            runs_compile_only,
            layer.layer().facts().runs_docs,
            &mut entries,
        );
    }
    if !runs_compile_only {
        let revision = engine.layers().in_use().read(at);
        let has_verify = if layer.is_program_runner() {
            revision
                .stage_of(&stage.key())
                .is_some_and(|own| own.programs().is_ok_and(|progs| !progs.is_empty()))
        } else {
            let touched = touched_nodes_of(stage.deliverable, seen, run);
            revision
                .runs_reached(&touched, run.entry().direction())
                .is_ok_and(|reached| !reached.is_empty())
        };
        if has_verify {
            entries.push("`verify`".to_owned());
        }
    }
    if layer.layer().facts().runs_compile
        && let Ok(consumers) =
            fair_run::cargo_consumer_checks(tree, deliverables, stage.deliverable)
    {
        let worked = consumers
            .into_iter()
            .filter(|(key, _)| revision.works_on(*key));
        for (consumer_key, check_name) in worked {
            let label = design.shown(consumer_key).cited();
            entries.push(format!("`{check_name}` ({label})"));
        }
    }
    if runs_full && !layer.is_program_runner() {
        push_declared_check_names(deliverables, stage.deliverable, &mut entries);
    }
    if !entries.is_empty() {
        let line = format!("\nAvailable `check` calls: {}.\n", entries.join(", "));
        brief.push_own(fair_base::said!(&line));
    }
    if runs_compile_only {
        append_deferred_compile_note(brief, change, tasks, revision, stage, task, run);
    }
}

/// Appends the compile-only deferred-check guidance when sibling or upstream tasks remain open.
fn append_deferred_compile_note(
    brief: &mut BriefText,
    change: &crate::change::Change<Plan>,
    tasks: &Tasks,
    revision: &Revision<'_>,
    stage: &fair_layer::engine::Stage,
    task: TaskId,
    run: &TaskRun,
) {
    let is_consolidate = matches!(
        run.entry().audit(),
        Some(fair_schedule::AuditTask::Consolidate { .. })
    );
    let (deferred, same_stage_defers, upstream_open) =
        compile_checks_deferred(change, tasks, revision, stage, task, is_consolidate);
    if !deferred {
        return;
    }
    let reason = if same_stage_defers {
        "Sibling tiles in this stage are still open, so `compile` and downstream checks are deferred at submit until the last sibling tile submits."
    } else if upstream_open {
        "Upstream tasks for this deliverable are still open, so `compile` and downstream checks are deferred at submit until they finish."
    } else {
        return;
    };
    let note = format!(
        "\n{reason} Write only your tile's copies and do not draft sibling files. If a sibling tile needs specific signatures, record them in a `concrete edit needed` finding with the first repository path in `node` and additional repository paths in `targets`.\n"
    );
    brief.push_own(fair_base::said!(&note));
}

/// An accepted task's tile, the paths its result wrote and the change's accepted commit it left.
type Unmet = (TileKey, Vec<RepoPath>, Option<ReadCommit>);

/// The accepted tasks of `stage` in `change` whose results wrote files and that `check`, a run,
/// never passed on, in the order they were accepted: results accepted while their deliverable's
/// checks waited on another task of the stage.
fn unmet_runs(
    change: &crate::change::Change<Plan>,
    tasks: &Tasks,
    stage: &fair_layer::engine::Stage,
    check: &fair_run::CheckId,
) -> Vec<Unmet> {
    let check = check.to_string();
    let passed = |outcome: &StoredVerifyOutcome| match outcome {
        StoredVerifyOutcome::Structured {
            check: ran, passed, ..
        } => *passed && *ran == check,
        StoredVerifyOutcome::Legacy(_) => false,
    };
    let mut unmet: Vec<(Option<u64>, Unmet)> = (tasks.iter())
        .filter(|(id, run)| {
            matches!(run.state(), TaskState::Accepted)
                && change.stage_of(*id, tasks) == Some(stage)
                && !run.written.is_empty()
                && !run.verify_outcomes.iter().any(passed)
        })
        .map(|(_, run)| {
            let tile = run.entry().tile_key().clone();
            (
                run.accepted_at,
                (tile, run.written.clone(), run.left.clone()),
            )
        })
        .collect();
    unmet.sort_by_key(|(at, _)| *at);
    unmet.into_iter().map(|(_, unmet)| unmet).collect()
}

/// Reports `(defer_deliverable_checks, same_stage_defers, upstream_open)` for `judge` and
/// `append_worker_checks_brief`.
///
/// Non-consolidator tasks defer deliverable checks while another same-stage or upstream task for
/// the same deliverable is open. Consolidators defer while a non-audit same-stage or upstream task
/// is open. Carry and consolidator tasks ignore open `Direction::Back` tasks (matching the audit
/// barrier), while `Direction::Back` tasks still defer for later serialized `Direction::Back` tasks.
fn compile_checks_deferred(
    change: &crate::change::Change<Plan>,
    tasks: &Tasks,
    at: &Revision<'_>,
    stage: &fair_layer::engine::Stage,
    task: TaskId,
    is_consolidate: bool,
) -> (bool, bool, bool) {
    let upstream = upstream_layers(at, stage);
    let task_is_back = tasks.task(task).is_some_and(|t| t.direction().is_back());
    let mut same_stage_defers = false;
    let mut upstream_open = false;
    for (id, open_run) in tasks.open() {
        if id == task || (!task_is_back && open_run.entry().direction().is_back()) {
            continue;
        }
        if let Some(other_stage) = change.stage_of(id, tasks)
            && other_stage.deliverable == stage.deliverable
        {
            if other_stage.layer.name() == stage.layer.name() {
                if !is_consolidate || open_run.entry().audit().is_none() {
                    same_stage_defers = true;
                }
            } else if upstream.contains(other_stage.layer.name()) {
                upstream_open = true;
            }
        }
    }
    (
        same_stage_defers || upstream_open,
        same_stage_defers,
        upstream_open,
    )
}

/// Appends built-in Cargo check shorthands for a worker brief.
fn push_cargo_check_entries(
    tree: &fair_project::Snapshot<'_>,
    cargo_dir: Option<&fair_base::RepoDir>,
    runs_compile_only: bool,
    runs_docs: bool,
    entries: &mut Vec<String>,
) {
    if runs_compile_only {
        entries.push(
            "`compile` (checks your `.fair/layers/` skeleton copies projected onto the crate)"
                .to_owned(),
        );
        return;
    }
    entries.push("`compile`".to_owned());
    entries.push(
        "`test` (lint-capped while `todo!()` stubs remain; accepts `target` args like `[\"--lib\"]` or `[\"--test\", \"<name>\"]`)"
            .to_owned(),
    );
    if runs_docs {
        entries.push(
            "`doc` (strict `cargo doc --no-deps` with `-D warnings` and zero unresolved `[<code>` HTML links)"
                .to_owned(),
        );
        let has_doctest =
            cargo_dir.is_some_and(|dir| fair_run::cargo_has_doctest(tree, dir).unwrap_or(false));
        if has_doctest {
            entries.push("`doctest` (`cargo test --doc`)".to_owned());
        }
    } else {
        entries.push("`doc`".to_owned());
    }
}

/// Appends declared checks targeting `deliverable` to `entries`.
fn push_declared_check_names(
    deliverables: &fair_lang::Deliverables,
    deliverable: NodeKey,
    entries: &mut Vec<String>,
) {
    for name in fair_run::declared_checks_for(deliverables, deliverable) {
        entries.push(format!("`{name}`"));
    }
}

impl TaskRun {
    fn check_draft(
        &self,
        layer: &dyn StageAt,
        seen: &crate::input::TaskSeen<'_>,
        working: &fair_project::Snapshot<'_>,
        grant: &[RepoEntry],
        mut edit: crate::toolbox::Ties,
        report: &mut Vec<String>,
    ) -> Result<Result<fair_project::StatedTies, String>, CarryError> {
        let design = working.design()?;
        let paths = std::mem::take(&mut edit.files);
        let draft = match edit.edit(
            design,
            layer.stage().deliverable,
            grant,
            working,
            self.draft.clone(),
            report,
        ) {
            Ok(draft) => draft,
            Err(why) => return Ok(Err(why)),
        };
        let refused = layered(
            layer,
            layer.preview_ties(&seen.facts, design, working, &draft, &paths, report),
        )?;
        Ok(if refused.is_empty() {
            Ok(draft)
        } else {
            Err(refused.join("\n"))
        })
    }

    // Use the same path resolution and owner candidates as the scheduler. A
    // downstream owner must not be presented as someone this task can wait for.
    fn pending_edits(
        &self,
        slot: &InSlot<'_>,
        task: TaskId,
        input: &Revision<'_>,
        report: &mut Vec<String>,
    ) -> Result<(), CarryError> {
        if self.rows.is_empty() {
            return Ok(());
        }
        let (change, tasks) = (slot.change, slot.tasks);
        let stage = change.stage_of(task, tasks);
        let resolver = crate::input::RowPathResolver::for_stage(input.at().design(), stage);
        let ties = input.at().ties_at().map_err(trees::unreadable)?;
        let mut requests = BTreeSet::new();
        for row in self.rows.iter().filter(|row| row.kind().concrete_edit()) {
            let paths = resolver.resolve(ties, stage, row, true);
            let candidates = change.plan.candidate_tiles_for_paths(&paths, task, tasks);
            let mut owners = Vec::new();
            for (id, owner) in tasks.open() {
                if id == task || !candidates.contains(owner.entry().tile_key()) {
                    continue;
                }
                if let Some(chain) = tasks.graph().cycle_path(task, id) {
                    let waits = chain
                        .iter()
                        .skip(1)
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(" -> ");
                    owners.push(format!("{id} waits on this task ({waits})"));
                } else {
                    owners.push(id.to_string());
                }
            }
            let status = if owners.is_empty() {
                "no open candidate owner".to_owned()
            } else {
                format!("candidate owners {}", owners.join(", "))
            };
            let files = paths
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            requests.insert(format!("Requested edit {} [{files}] {status}", row.id()));
        }
        report.extend(requests);
        Ok(())
    }

    fn pending_work(&self, seen: &crate::input::TaskSeen<'_>, report: &mut Vec<String>) {
        report.push(format!(
            "{} stale units. Saved draft has {} additions and {} removals.",
            seen.facts.stale.len(),
            self.draft.add.len(),
            self.draft.remove.len()
        ));
        for row in &seen.rows {
            report.push(format!(
                "Open {} {}",
                row.id(),
                fair_base::Plainly(row.text())
            ));
        }
        if let Some(previous) = &self.sent_back {
            for reason in &previous.1 {
                report.push(format!("Last refusal {}", fair_base::Plainly(reason)));
            }
        }
        for result in &self.checks {
            report.push(format!(
                "Last check {} {}",
                result.check(),
                result.outcome()
            ));
            for (evidence, path) in result.diagnostics() {
                report.push(format!("{path} evidence {evidence}"));
            }
        }
    }

    /// The check of the `standing` files of a worker of `task` that does design work of `stage`: of what its hand-back would land over `input`, where its design reads, and only for what the work adds.
    fn design_check_plan(
        &self,
        engine: &Engine,
        (context, slot, stage, task): (&Context<'_>, &InSlot<'_>, &Stage, TaskId),
        input: &fair_project::Snapshot<'_>,
        (mut on, standing): (CheckOn, fair_project::Snapshot<'_>),
    ) -> Result<WorkerCheckPlan, CarryError> {
        if design_reads(&standing)? {
            let paths = standing.since(input)?.into_keys().collect();
            let tree = trees::derived_over(engine.layers(), standing, &paths)?;
            let seat = (&slot.change.plan, slot.tasks);
            let (landing, _) = with_input(engine, seat, context, input, task, |layer, seen, _| {
                self.accepted(layer, seen, input, (&tree, &paths), &self.draft)
            })?;
            on = on.with_tree(&landing)?;
        }
        let defers = stage.layer.facts().defers_doc_lints;
        Ok(WorkerCheckPlan {
            on: on.since(input),
            context: fallback_worker_context(stage.deliverable, defers),
        })
    }

    /// `tree`, the worker's files over `input` with `paths` changed, as its layer accepts them with the rows `draft` states, and why it refuses them.
    fn accepted<'r>(
        &self,
        layer: &dyn StageAt,
        seen: &crate::input::TaskSeen<'_>,
        input: &fair_project::Snapshot<'_>,
        (tree, paths): (&fair_project::Snapshot<'r>, &BTreeSet<RepoPath>),
        draft: &fair_project::StatedTies,
    ) -> Result<(fair_project::Snapshot<'r>, Vec<crate::LayerWords>), CarryError> {
        let submitted = Submitted {
            ties: draft.clone(),
            summary: fair_base::SentWords::default(),
            departures: fair_project::Departures::default(),
        };
        let by = WrittenBy::Stage(layer.stage());
        let (landing, wrote) = trees::wrote_at(tree, by, |at, rows| {
            let wrote = layered(
                layer,
                layer.accept(
                    &seen.facts,
                    at.design(),
                    tree,
                    ChangedFiles::new(tree, paths),
                    &submitted,
                    rows,
                ),
            )?;
            Ok((wrote.files().clone(), wrote))
        })?;
        let landing = trees::kept_current(landing, input.ties()?)?;
        let mut refused = wrote.refused().to_vec();
        let Some(work) = self.design_work() else {
            return Ok((landing, refused));
        };
        let (landing, more) = designing::written(work, input, landing, seen.facts.compares)?;
        refused.extend(more);
        Ok((landing, refused))
    }

    // Reuse the layer's acceptance transaction, but keep all files and links in
    // memory. The final judge still merges, runs programs and checks the result.
    fn preflight(
        &self,
        engine: &Engine,
        layer: &dyn StageAt,
        seen: &crate::input::TaskSeen<'_>,
        input: &fair_project::Snapshot<'_>,
        working: fair_project::Snapshot<'_>,
        draft: &fair_project::StatedTies,
    ) -> Result<Result<String, String>, CarryError> {
        use fair_base::Word as _;
        use fair_ties::TieRows as _;

        let mut report = Vec::new();
        let grant = effective_grant(seen, self);
        let paths: BTreeSet<_> = working.since(input)?.into_keys().collect();
        let table = RepoPath::from(&fair_base::DesignFile::Ties);
        let findings = fair_propagate::Rows::path();
        for path in &paths {
            if path == &table || path == &findings {
                report.push(format!(
                    "Only the host may edit {path}. Undo the manual edit."
                ));
                return Ok(Err(report.join("\n")));
            }
            if !grant.iter().any(|entry| entry.covers(path)) {
                report.push(format!("Outside the task grant: {path}"));
                return Ok(Err(report.join("\n")));
            }
        }
        let tree = trees::derived_over(engine.layers(), working, &paths)?;
        let (landing, mut refused) = self.accepted(layer, seen, input, (&tree, &paths), draft)?;
        if refused.is_empty() && self.entry().direction().is_carry() {
            let revision = engine.layers().in_use().read(landing.at()?);
            if let Some(landed) = revision.stage_of(&layer.stage().key()) {
                refused = layered(landed.as_ref(), landed.owes(&seen.facts))?;
            }
        }
        if !refused.is_empty() {
            report.extend(
                refused
                    .iter()
                    .map(|why| fair_base::Plainly(why).to_string()),
            );
            return Ok(Err(report.join("\n")));
        }
        let rows_of =
            |snapshot: &fair_project::Snapshot<'_>| -> Result<BTreeSet<String>, CarryError> {
                Ok((snapshot.at()?.ties().rows())
                    .map(|tie| tie.word().to_string())
                    .collect())
            };
        let (prior, after) = (rows_of(&tree)?, rows_of(&landing)?);
        report.extend(
            after
                .difference(&prior)
                .map(|tie| format!("Would add {tie}")),
        );
        report.extend(
            prior
                .difference(&after)
                .map(|tie| format!("Would remove {tie}")),
        );
        report.push(format!("Layer preflight passed for {} changed files. Submit still checks the merged tree and runs required programs.", paths.len()));
        Ok(Ok(report.join("\n")))
    }
}

/// Saved work a person would lose by starting a stuck task over.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Recovery {
    /// The affected task.
    pub task: TaskId,
    /// Files written or removed since the task's own steps.
    pub changed_files: usize,
    /// Links staged for addition.
    pub pending_additions: usize,
    /// Links staged for removal.
    pub pending_removals: usize,
    /// Confirmation for this exact saved work. Retry requires no confirmation.
    pub discard: String,
}

impl Carrying {
    /// Confirmation for discarding the task's saved work. It changes when the input,
    /// saved edits or draft changes and is never issued for an active task.
    #[must_use]
    pub fn discard_token(&self, task: TaskId) -> Option<String> {
        let run = self.state.tasks.get(task)?;
        if !matches!(run.state(), TaskState::Stuck(_)) {
            return None;
        }
        let input = run.base.as_ref().map(|b| b.steps.id());
        let saved = run.kept.as_ref().map(ReadCommit::id);
        let snapshot = format!("{task:?} {input:?} {saved:?} {:?}", run.draft);
        Some(fair_base::Digest::of(snapshot.as_bytes()).to_string())
    }

    /// Show precisely what a destructive restart of this stuck task would discard.
    ///
    /// # Errors
    /// The saved trees or their difference could not be read.
    pub fn recovery(
        &self,
        repository: &Repository,
        task: TaskId,
    ) -> Result<Option<Recovery>, ProjectError> {
        let Some(discard) = self.discard_token(task) else {
            return Ok(None);
        };
        let Some(run) = self.state.tasks.get(task) else {
            return Ok(None);
        };
        let changed_files = if let Some((base, saved)) = run.base.as_ref().zip(run.kept.as_ref()) {
            let from = repository.at(&base.steps)?;
            let to = repository.at(saved)?;
            repository.checkout().changed(from.tree(), to.tree())?.len()
        } else {
            0
        };
        Ok(Some(Recovery {
            task,
            changed_files,
            pending_additions: run.draft.add.len(),
            pending_removals: run.draft.remove.len(),
            discard,
        }))
    }
}

#[cfg(test)]
mod brief_budget_tests {
    use super::{
        MAX_PATCH_BYTES, MAX_TIES_LINES, bounded_lines, bounded_patch, rust_source_has_todo_macro,
    };

    #[test]
    fn rust_source_has_todo_macro_ignores_comments_and_strings() {
        assert!(!rust_source_has_todo_macro("pub fn ok() -> usize { 1 }\n"));
        assert!(!rust_source_has_todo_macro(
            "// todo!() in line comment\n/* nested /* todo!() */ comment */\npub const S: &str = \"todo!()\";\npub const R: &str = r#\"todo!()\"#;\n"
        ));
        assert!(!rust_source_has_todo_macro(
            "pub fn f<'a>(x: &'a str) -> char { let _ = '\\''; let _ = x.todo(); 'a' }\n"
        ));
        assert!(rust_source_has_todo_macro(
            "pub fn f() -> usize { todo!() }\n"
        ));
        assert!(rust_source_has_todo_macro(
            "pub fn f() -> usize { std::todo!(\"pending\") }\n"
        ));
        assert!(rust_source_has_todo_macro(
            "pub fn iter() -> impl Iterator<Item = i32> { std::iter::from_fn(|| todo!()) }\n"
        ));
    }

    #[test]
    fn bounded_patch_inlines_small_and_summarizes_oversized_diffs() {
        use std::fmt::Write as _;

        let small = "@@ -1,2 +1,2 @@\n-old\n+new\n";
        let mut budget = MAX_PATCH_BYTES;
        let out = bounded_patch(small, &mut budget);
        assert!(out.contains("+new"), "{out}");
        assert_eq!(budget, MAX_PATCH_BYTES - small.len());

        let mut big = String::from("@@ -1,500 +1,500 @@\n");
        for i in 0..400 {
            let _ = writeln!(big, "+pub fn item_{i}() -> usize {{ {i} }}");
        }
        let mut budget = 16_000;
        let out = bounded_patch(&big, &mut budget);
        assert!(
            out.contains("diff omitted for brevity: +400/-0 lines"),
            "{out}"
        );
        assert!(out.contains("@@ -1,500 +1,500 @@"), "{out}");
        assert!(
            out.len() < 512,
            "summary must be compact, got {} bytes",
            out.len()
        );
    }

    #[test]
    fn bounded_lines_caps_excess_rows() {
        use std::fmt::Write as _;

        let mut many = String::new();
        for i in 0..(MAX_TIES_LINES + 12) {
            let _ = writeln!(many, "row_{i}");
        }
        let out = bounded_lines(&many, MAX_TIES_LINES, "moved tie rows");
        assert!(out.contains("12 more moved tie rows omitted"), "{out}");
    }

    struct AlwaysOkRunner;

    impl fair_os::Runner for AlwaysOkRunner {
        fn wait(&self, run: fair_os::Run) -> Result<fair_os::End, fair_os::OsError> {
            use fair_os::WholeFile as _;
            let args: Vec<&std::ffi::OsStr> = run.command().get_args().collect();
            if args.first().copied() == Some(std::ffi::OsStr::new("doc"))
                && let Some(target_dir) = run
                    .command()
                    .get_envs()
                    .find_map(|(k, v)| (k == "CARGO_TARGET_DIR").then_some(v).flatten())
            {
                let pkg = args
                    .windows(2)
                    .find_map(|w| {
                        (w[0] == "-p")
                            .then(|| {
                                <fair_form::Whole as fair_form::Format>::read_os(w[1])
                                    .ok()
                                    .map(|p| p.0.replace('-', "_"))
                            })
                            .flatten()
                    })
                    .unwrap_or_else(|| "pkg".to_owned());
                let idx = std::path::Path::new(target_dir)
                    .join("doc")
                    .join(pkg)
                    .join("index.html");
                if let Some(parent) = idx.parent() {
                    let _ = fair_os::Disk::make_dir(parent);
                }
                let _ = idx.write_whole(&fair_form::Whole("<html>ok</html>".to_owned()));
            }
            Ok(fair_os::End::fake(
                fair_os::By::Exit(fair_os::Exit::Code(0)),
                fair_os::Printed::fake(
                    fair_os::Emitted::whole(&fair_form::Whole("ok".to_owned())),
                    fair_os::Emitted::empty(),
                ),
            ))
        }

        fn detach(&self, _run: fair_os::Run) -> Result<(), fair_os::OsError> {
            Ok(())
        }
    }

    fn handed_keeps_fixture() -> (
        fair_os::Scratch,
        fair_base::NodeKey,
        fair_run::CheckOn,
        fair_run::Checks,
    ) {
        use std::process::Command;
        use std::sync::Arc;
        use std::time::Duration;

        use fair_base::Name;
        use fair_form::Whole;
        use fair_lang::{Covering, KindDecl, KindName, PlainFolder};
        use fair_layer::{TargetKind, engine::InUse};
        use fair_os::{Disk, Processes, Run, Runner as _, Scratch, WholeFile as _};
        use fair_project::{CheckLimits, GitCaller, Identity, Opening, ReadCommit, Repository};
        use fair_run::{CheckOn, Checks, DesignCheck};

        static PKG: KindDecl<PlainFolder, Covering> = KindDecl {
            name: fair_base::fixed!(KindName, "pkg"),
            about: "test package deliverable",
            fields: &[],
            scope: Covering,
            form: PlainFolder,
            codes: &[],
        };

        let scratch = Scratch::new().unwrap();
        let dir = scratch.path();
        for (rel, body) in [
            (
                "design/project.fair",
                "# fair 1.0\ndeliver.check code_lint { program = \"cargo\", args = [\"clippy\", \"--manifest-path\", \"crates/pkg/Cargo.toml\", \"--\", \"-D\", \"warnings\"] }\n",
            ),
            (
                "design/pkg/pkg.fair",
                "# fair\nvia deliver.pkg { path = \"../crates/pkg\" }\npub enum role = one\n",
            ),
            (
                "crates/pkg/Cargo.toml",
                "[package]\nname = \"pkg\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            ("crates/pkg/src/lib.rs", "pub fn f() {}\n"),
        ] {
            let at = dir.join(rel);
            Disk::make_dir(at.parent().unwrap()).unwrap();
            at.write_whole(&Whole(body.to_owned())).unwrap();
        }
        let kind = TargetKind {
            decl: &PKG,
            layers: Vec::new(),
            rows: Vec::new(),
            indexer: None,
            kept: fair_base::fixed!(Name, "pkg"),
        }
        .into_any();
        let in_use = Arc::new(InUse::new(vec![kind], Vec::new(), &[], &[]).unwrap());
        let caller = GitCaller {
            mark: fair_base::fixed!(fair_project::EnvMark, "FAIR_CARRY_TEST"),
            identity: fair_base::fixed!(Identity, "Ann <ann@example.com>"),
            leaves_out: Vec::new(),
            bound: Duration::from_secs(30),
        };
        let opening = Opening::over(in_use.language().clone(), caller).unwrap();
        fair_project::Folder::read(&dir.join("design"), &opening)
            .unwrap()
            .normalized()
            .unwrap()
            .write(&dir.join("design"))
            .unwrap();
        for args in [
            &["init", "--quiet", "-b", "main"][..],
            &["add", "--all"][..],
            &["commit", "--quiet", "-m", "Start"][..],
        ] {
            let mut cmd = Command::new("git");
            cmd.arg("-C").arg(dir).args(args);
            for (k, v) in [("NAME", "Ann"), ("EMAIL", "ann@example.com")] {
                cmd.env(format!("GIT_AUTHOR_{k}"), v)
                    .env(format!("GIT_COMMITTER_{k}"), v);
            }
            assert!(
                Processes
                    .wait(Run::new(cmd, Duration::from_secs(30)))
                    .unwrap()
                    .succeeded()
            );
        }
        let repo = Repository::open(dir, &opening).unwrap();
        let head = repo.head().unwrap();
        let snap = repo.at(&ReadCommit::from(head.clone())).unwrap();
        let pkg = snap
            .design()
            .unwrap()
            .deliverables()
            .iter()
            .next()
            .unwrap()
            .key;
        let on = CheckOn::commit(&repo, &head).unwrap();
        let checks = Checks::of(
            DesignCheck::over(in_use),
            &repo,
            CheckLimits::default(),
            Arc::new(AlwaysOkRunner),
        );
        (scratch, pkg, on, checks)
    }

    #[test]
    fn handed_keeps_retains_whole_doc_and_deferred_clippy_results() {
        use std::collections::BTreeMap;
        use std::sync::mpsc;
        use std::time::Duration;

        use fair_project::Submitted;
        use fair_run::{CheckCall, Hear, RunNumber};

        let (_scratch, pkg, on, checks) = handed_keeps_fixture();
        let run_one = |ask: &fair_run::CheckAsk, n: u64| {
            let (tx, rx) = mpsc::channel();
            checks.start(
                ask,
                RunNumber::from(n),
                Hear::new(move |r| {
                    let _ = tx.send(r);
                }),
            );
            rx.recv_timeout(Duration::from_secs(10)).unwrap()
        };

        let doc_ctx = fair_run::WorkerCheckContext {
            own_deliverable: Some(pkg),
            ..fair_run::WorkerCheckContext::default()
        };
        let doc_ask = on
            .ask_for_worker(CheckCall::read("doc", Vec::new()).unwrap(), &doc_ctx)
            .unwrap();
        let doc_res = run_one(&doc_ask, 1);
        let deferred_clippy_res = run_one(
            &on.ask(CheckCall::read("code_lint", Vec::new()).unwrap())
                .unwrap()
                .deferring_docs(),
            2,
        );
        let targeted_clippy_res = run_one(
            &on.ask(CheckCall::read("code_lint", vec!["--lib".to_owned()]).unwrap())
                .unwrap()
                .deferring_docs(),
            3,
        );
        let _ = checks.end();

        let handed = super::Handed {
            on,
            diff: BTreeMap::new(),
            originals: BTreeMap::new(),
            kept: None,
            submitted: Submitted::default(),
        };
        assert!(handed.keeps(&doc_res));
        assert!(handed.keeps(&deferred_clippy_res));
        assert!(!handed.keeps(&targeted_clippy_res));
    }
}
