//! The job's sessions as the host oversees them: the end of a worker's turn,
//! each observe pass over the runtime's list, a wake that fails, and the
//! stall event each raises, which a person decides by waking the worker,
//! relaunching its task on a new seat, or retiring a worker with no task. A
//! session holds one stall event at a time, which closes once it no longer
//! applies. A reviewer's stall offers nothing: it ends the review.

use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use fair_agent::{Observed, SessionId, SessionState, Usage};
use fair_carry::{Relaunch, ReviewerId, SeatId, SessionEnd, TaskHolder};
use fair_project::ReadCommit;
use fair_protocol::EventId;
use fair_protocol::events::{EventChoice, Fact, HostOp, Ruled, Stall, Told};

use super::Job;
use super::crew::{Stalled, Turn};
use super::edge::Seated;
use super::lanes::Lane;
use super::owner::{Owner, Then};
use crate::Error;
use crate::events::asked_on_task_of;
use crate::ids::Who;

/// The edits the worktree of the session of `who` holds over `input`, committed through the engine.
pub(super) fn kept(job: &Job, who: Who, input: &ReadCommit) -> Result<ReadCommit, Error> {
    if job.worktree(who).is_none() {
        return Err(Error::from(fair_protocol::CallRefused::NoCheckout(
            job.root.to_path_buf(),
        )));
    }
    let worktree = job.checkout_of(who)?;
    let local = job.repo.local_files()?;
    let standing = worktree.standing(&local)?;
    Ok(job.engine.keep_edits(&job.repo, &standing, input)?)
}

/// Whether the session `id` runs as the pass that read `observed` and found `hung` sees it: listed, not ended, and not hung.
pub(super) fn runs(observed: &[Observed], hung: &[SessionId], id: &SessionId) -> bool {
    !hung.contains(id) && (observed.iter()).any(|seen| seen.id == *id && !seen.state.ended())
}

/// The observe passes in a row a worker idle on its task takes before its stall is raised.
const IDLE_PASSES: u8 = 2;

/// `stall` rendered as engine words, used as the reason when the host stops relaunching a stalled seat or reader.
fn stall_words(stall: Stall) -> fair_carry::LayerWords {
    fair_base::WordsOf::<fair_lang::FindingCites, _>::new(
        fair_base::this_crate!(),
        fair_base::CitedText::default().then(&stall),
    )
    .widen()
}

/// Why a seat's worktree edits could not be kept, paired with `why` when the session also had a reason to close.
fn unkept_words(err: &Error, why: Option<&fair_carry::LayerWords>) -> fair_carry::LayerWords {
    let text = fair_base::CitedText::from("worktree edits could not be read: ").then(err);
    let text = match why {
        Some(why) => text.text("; ").then(why),
        None => text,
    };
    fair_base::WordsOf::<fair_lang::FindingCites, _>::new(fair_base::this_crate!(), text).widen()
}

/// What reading a seat's worktree edits produced before closing its session.
enum Kept {
    /// The seat held no working task (for example `Handed`), so no edits were read and the session and its worktree may retire.
    NoTask,
    /// The session's worktree was never reset to this task, so it holds no edits of it and the session may retire.
    Unbegun,
    /// The worktree's standing edits were committed over the task's input.
    Saved(ReadCommit),
    /// The worktree's edits could not be read; the session stops while its worktree stays on disk, and the task sticks with the reason.
    Failed(Error),
}

/// How closing a holder's session reports to the engine once any seat edits are read.
enum CloseAction {
    Relaunch {
        model: Option<fair_base::ModelName>,
        by: Option<fair_base::Speaker>,
        why: Option<fair_carry::LayerWords>,
        ran: bool,
    },
    End {
        why: Option<fair_carry::LayerWords>,
    },
}

impl CloseAction {
    /// The reason this close carries, if any.
    fn why(self) -> Option<fair_carry::LayerWords> {
        match self {
            CloseAction::Relaunch { why, .. } | CloseAction::End { why } => why,
        }
    }

    /// The end the engine hears of this close, with the edits `kept`.
    fn end(self, kept: Option<ReadCommit>) -> SessionEnd {
        match self {
            CloseAction::Relaunch {
                model,
                by,
                why,
                ran,
            } => SessionEnd::Relaunched {
                kept,
                model,
                by,
                why,
                ran,
            },
            CloseAction::End { why } => SessionEnd::Ended { kept, why },
        }
    }
}

/// A session's usage as an observe pass last read it, whatever the session works for, and the measure of how long it has shown no progress, which begins again as it is woken or given a task, a check it waits on ends, or a stall about it opens.
pub(super) struct Progress {
    usage: Option<Usage>,
    quiet: Option<Quiet>,
}

/// Whether a session read as working at the last pass, with when its usage last moved, or when the measure began again.
struct Quiet {
    working: bool,
    since: Instant,
}

impl Owner {
    /// The answer to the end of the turn of the session `seated`: sent back once when it owes what it did not hand back, waits on neither its login's usage limit, a question of its own nor a queued check, and was told no line that wakes it during the turn, with [`Owner::owed`]'s line, or let go; a session sent back that stops again raises a stall. A session whose server has not listed its tools hears nothing yet.
    pub(super) fn turn_ended(&mut self, seated: &Seated) -> Option<Told> {
        let id = seated.id();
        let (who, seated, turn, limited) = {
            let member = self.state.host.crew.get(id)?;
            (member.who, member.seated, member.turn, member.limited)
        };
        let holds = !limited && self.pushed_on(id, who);
        let owed = holds.then(|| self.owed(id, who)).flatten();
        if seated && holds && turn == Turn::Working {
            self.recheck_failed_reading(who);
        }
        let told = match turn {
            _ if !seated || owed.is_none() => None,
            Turn::Working => owed,
            Turn::SentBack => {
                // Only a seat keeps whether its session read its task.
                let briefed = matches!(who, Who::Reviewer(_)) || self.briefed(id, who);
                let stall = if briefed {
                    Stall::Undone
                } else {
                    Stall::Unbriefed
                };
                self.stalled_holder(id, who, stall);
                None
            }
            Turn::Told | Turn::Returned | Turn::Idle => None,
        };
        let member = self.state.host.crew.get_mut(id)?;
        member.turn = match told {
            Some(_) => Turn::SentBack,
            None if turn == Turn::Told => Turn::Working,
            None => Turn::Idle,
        };
        told
    }

    /// The session `id`'s server listed its tools: its feed carries lines from now on, and a task it holds is told.
    pub(super) fn seated(&mut self, id: &SessionId) {
        let Some(member) = self.state.host.crew.get_mut(id) else {
            return;
        };
        if member.seated {
            return;
        }
        member.seated = true;
        let who = member.who;
        if self.holds_task(who) {
            self.say_to(id, Told::NewTask);
            if let Some(seat) = who.seat(&self.state.carrying) {
                self.tell_sent_back(id, seat);
            }
        }
    }

    /// Looks at every check asked for and not yet heard: opens an event offering `stop` for each that [`fair_run::Checks::stuck`] finds to stand still, and closes the event of each that ended or gets on again. One that stands still for another reason by now gets an event anew, so an open event says what is so.
    pub(super) fn observe_checks(&mut self, now: Instant) {
        let mut stuck = self.job.checks.stuck(now);
        self.standstills.retain(|event, told| {
            let same = stuck.iter().position(|found| found.is_same(told));
            if let Some(at) = same {
                stuck.remove(at);
            } else {
                self.state.events.close(*event);
            }
            same.is_some()
        });
        for found in stuck {
            let event = self.state.events.record(
                Fact::Faulted {
                    op: HostOp::Check { run: found.run() },
                    error: fair_base::SaidFailure::of(found.why()),
                },
                vec![EventChoice::Stop],
            );
            self.standstills.insert(event, found);
        }
    }

    /// One observe pass over the runtime's list as of `now`: a job that owes work with nothing running raises its fault; a session that waits on its login's usage limit is left be, and launches held for the limit run once none waits; each session's progress is measured, whatever it works for; each worker's session as it reads now moves its idle count, raises its stall or closes the stall it got over; a reader whose session is gone ends as the engine hears, and one hung on its reading raises its stall; a reviewer or the supervisor hung reads as lost.
    pub(super) fn observed(&mut self, observed: &[Observed], now: Instant) {
        self.raise_idle();
        self.observe_checks(now);
        let members: Vec<(SessionId, Who)> = (self.state.host.crew.iter())
            .map(|(id, member)| (id.clone(), member.who))
            .collect();
        let crew = &self.state.host.crew;
        self.progress.retain(|id, _| crew.get(id).is_some());
        let measures = self.job.backend.longest_quiet().is_some();
        let mut hung = Vec::new();
        let wall = SystemTime::now();
        for (id, who) in members {
            let seen = observed.iter().find(|seen| seen.id == id);
            if self.waits_on_limit(&id, who, seen, wall) {
                continue;
            }
            let state = seen.map(|seen| seen.state);
            let quiet = seen.and_then(|seen| self.quiet_for(&id, seen, measures, now));
            let is_hung = self.hung(&id, state, quiet);
            if is_hung {
                hung.push(id.clone());
            }
            match who.holder() {
                Some(TaskHolder::Seat(seat)) => {
                    self.seat_observed(&id, seat, state, quiet, is_hung);
                }
                Some(TaskHolder::Reader) => {
                    self.unseated_observed(&id, who, state, quiet, is_hung);
                }
                None if matches!(who, Who::Reviewer(_)) => {
                    self.unseated_observed(&id, who, state, quiet, is_hung);
                }
                None => {}
            }
        }
        self.reviewer_seen(observed, &hung);
        self.supervise(observed, &hung);
        self.release_held();
    }

    /// Whether the session `id` of `who`, which reads as `seen` at `now`, waits on its login's usage limit, so this pass leaves it be: a turn that ended on a limit that still holds records the limit once, whether or not the session still runs, and the pass that finds the limit lifted on a running session that a turn's end would push on wakes it to go on, as a person's wake would. A session its runtime no longer lists, such as one of another login, waits on no limit, and once a limit lifted the pass reads an ended session as any other.
    fn waits_on_limit(
        &mut self,
        id: &SessionId,
        who: Who,
        seen: Option<&Observed>,
        now: SystemTime,
    ) -> bool {
        let running = seen.filter(|seen| !seen.state.ended());
        let holds = (seen.and_then(|seen| seen.limit.as_ref())).filter(|limit| limit.holds(now));
        let Some(member) = self.state.host.crew.get_mut(id) else {
            return false;
        };
        let was = std::mem::replace(&mut member.limited, holds.is_some());
        if let Some(limit) = holds {
            member.idle = 0;
            if !was {
                self.unstall(id);
                let worker = id.clone();
                let limit = limit.clone();
                (self.state.events).record(Fact::Limited { worker, limit }, Vec::new());
            }
            self.restart_quiet(id);
            return true;
        }
        let lifted = was && running.is_some() && self.pushed_on(id, who);
        if lifted {
            self.recheck_failed_reading(who);
            if let Some(owed) = self.owed(id, who) {
                self.wake_to(id, owed);
            }
        }
        lifted
    }

    /// Whether the session `id`, which reads as `state` and has shown no progress for `quiet`, is hung: working, waiting on no check of its own, with no progress for as long as its runtime lets a healthy one show none. The one measure of a hung session, whatever it works for.
    fn hung(&self, id: &SessionId, state: Option<SessionState>, quiet: Option<Duration>) -> bool {
        let past = |bound| quiet.is_some_and(|quiet| quiet >= bound);
        state == Some(SessionState::Working)
            && !self.waits_on_check(id)
            && self.job.backend.longest_quiet().is_some_and(past)
    }

    /// The one decision of whether the host relaunches `holder`, worked by the session `id`, none when its launch gave none, or leaves it to a person: `WaitsOnPerson` while that session waits on a question or an `Uncarried` decision stands on the task, `Allowed` while it holds unreturned work under the host relaunch bound, and `Exhausted` otherwise.
    pub(super) fn host_relaunch(&self, id: Option<&SessionId>, holder: TaskHolder) -> Relaunch {
        if self.waits_on_question(id, holder) {
            return Relaunch::WaitsOnPerson;
        }
        self.state.carrying.relaunch(holder)
    }

    /// Handles a silent, blocked, idle, undone, unbriefed, unwoken, or unlisted session `id` of `who`: a reviewer's goes to `stalled_reviewer`; any other raises the stall for a person when it holds no unreturned work (such as a `Handed` task), leaves it alone while it waits on a person, relaunches it through the shared relaunch path while under the host relaunch bound, or ends it for a person with `stall` as the reason.
    fn stalled_holder(&mut self, id: &SessionId, who: Who, stall: Stall) {
        let holder = match (who, who.holder()) {
            (_, Some(holder)) => holder,
            (Who::Reviewer(review), None) => {
                self.stalled_reviewer(id, review, stall);
                return;
            }
            (_, None) => {
                self.stall(id, stall, false);
                return;
            }
        };
        if !self.holds_unreturned(who) {
            self.stall(id, stall, self.on_task(who));
            return;
        }
        let why = Some(stall_words(stall));
        match self.host_relaunch(Some(id), holder) {
            Relaunch::WaitsOnPerson => {}
            Relaunch::Allowed => self.relaunch_session(id.clone(), who, None, None, why),
            Relaunch::Exhausted => self.end_holder(id.clone(), who, why),
        }
    }

    /// The session `id` stalled with `review` unfinished: one let go between turns with nothing said, as a pause leaves it, is first told what it owes; any other ends its review, so the next one reads the range again, and an event says why.
    fn stalled_reviewer(&mut self, id: &SessionId, review: ReviewerId, stall: Stall) {
        let let_go = (self.state.host.crew.get(id)).is_some_and(|member| member.turn == Turn::Idle);
        if let_go
            && stall == Stall::Idle
            && let Some(owed) = self.owed(id, Who::Reviewer(review))
        {
            self.wake_to(id, owed);
            if let Some(member) = self.state.host.crew.get_mut(id) {
                member.turn = Turn::SentBack;
            }
            return;
        }
        self.raise_stall(id, stall, Vec::new());
        // An engine that refuses the end keeps the reviewer, and the next pass asks again.
        let _ = self.review_ended(review, None);
    }

    /// One pass over the session `id` of `who`, which holds no seat, a reader or a reviewer: a working, blocked, or idle one goes through the shared stall decision; a gone reader relaunches or drops the reading, and a gone reviewer is `reviewer_seen`'s.
    fn unseated_observed(
        &mut self,
        id: &SessionId,
        who: Who,
        state: Option<SessionState>,
        quiet: Option<Duration>,
        hung: bool,
    ) {
        match state {
            None | Some(SessionState::Stopped | SessionState::Failed) => {
                let Some(holder) = who.holder() else {
                    return;
                };
                self.unstall(id);
                self.state.host.crew.remove(id);
                self.retire(id.clone(), who);
                let end = match self.host_relaunch(Some(id), holder) {
                    Relaunch::Allowed => SessionEnd::Relaunched {
                        kept: None,
                        model: None,
                        by: None,
                        why: None,
                        ran: true,
                    },
                    Relaunch::WaitsOnPerson | Relaunch::Exhausted => SessionEnd::Ended {
                        kept: None,
                        why: None,
                    },
                };
                self.moved(|mover| mover.session_ended(holder, end));
            }
            Some(SessionState::Working) => self.working_observed(id, who, quiet, hung),
            Some(SessionState::Blocked) => {
                if self.holds_unreturned(who) {
                    self.stalled_holder(id, who, Stall::Blocked);
                }
            }
            Some(SessionState::Idle) => {
                if !self.holds_unreturned(who) {
                    self.unstall(id);
                    // Passes before a pause count for nothing after it.
                    if let Some(member) = self.state.host.crew.get_mut(id) {
                        member.idle = 0;
                    }
                    return;
                }
                if self.waits_on_check(id) {
                    return;
                }
                self.idle_pass(id, who, false);
            }
        }
    }

    /// A pass found the session `id` of `who` working, with no progress for `quiet`, none when it moved or its runtime measures none: once it moved, its idle count starts again and a stall about it closes, and when `hung` while it holds work it has not handed back, it asks the shared stall decision. A reading of working with no progress keeps the idle count, so a session its runtime lists now idle, now working, while it does nothing still counts as idle.
    fn working_observed(&mut self, id: &SessionId, who: Who, quiet: Option<Duration>, hung: bool) {
        if quiet.is_none() {
            if let Some(member) = self.state.host.crew.get_mut(id) {
                member.idle = 0;
            }
            self.unstall(id);
        } else if hung && self.holds_unreturned(who) {
            self.stalled_holder(id, who, Stall::Hung);
        }
    }

    /// Keeps the session `id`'s reading `seen` as of `now`, and says how long it has shown no progress, a reading that is absent included, when its runtime `measures` progress: none when its reading moved since the last pass or its runtime measures none. The measure begins at the first pass after it began again, and at a pass that finds it working after any other state.
    fn quiet_for(
        &mut self,
        id: &SessionId,
        seen: &Observed,
        measures: bool,
        now: Instant,
    ) -> Option<Duration> {
        let (usage, working) = (seen.usage, seen.state == SessionState::Working);
        let last = (self.progress.entry(id.clone())).or_insert(Progress { usage, quiet: None });
        let moved = std::mem::replace(&mut last.usage, usage) != usage;
        if !measures {
            return None;
        }
        match &mut last.quiet {
            Some(quiet) if quiet.working || !working => {
                quiet.working = working;
                if !moved {
                    return Some(now.saturating_duration_since(quiet.since));
                }
                quiet.since = now;
                None
            }
            quiet => {
                let begun = quiet.is_some();
                *quiet = Some(Quiet {
                    working,
                    since: now,
                });
                (!(begun && moved)).then_some(Duration::ZERO)
            }
        }
    }

    /// Begins the measure of the session `id`'s progress again from the next pass, as it is woken or given a task or a stall about it opens, so what it did before counts for none of them.
    pub(super) fn restart_quiet(&mut self, id: &SessionId) {
        if let Some(progress) = self.progress.get_mut(id) {
            progress.quiet = None;
        }
    }

    /// Whether the session `id`'s context, as the last observe pass read it, is past the fullest its runtime lets a session take a new task with: never with no reading or no bound.
    pub(super) fn context_full(&self, id: &SessionId) -> bool {
        (self.progress.get(id))
            .and_then(|progress| progress.usage)
            .is_some_and(|usage| self.job.backend.too_full(usage))
    }

    /// One pass over the session `id` of `seat`, which reads as `state`, or is unlisted, and has shown no progress for `quiet`, none when it moved or its runtime measures no progress, and is `hung` or not.
    fn seat_observed(
        &mut self,
        id: &SessionId,
        seat: SeatId,
        state: Option<SessionState>,
        quiet: Option<Duration>,
        hung: bool,
    ) {
        let who = Who::Seat(seat);
        let task = self.holds_task(who);
        let working = self.holds_unreturned(who);
        // A blocked free seat offered only retirement. A full idle session
        // cannot take another task. Keep warm sessions and all held work.
        if !task
            && !working
            && !self.waits_on_check(id)
            && !self.waits_on_person(id)
            && (matches!(
                state,
                Some(SessionState::Blocked | SessionState::Stopped | SessionState::Failed)
            ) || (state == Some(SessionState::Idle) && self.context_full(id)))
        {
            self.unstall(id);
            self.state.host.crew.remove(id);
            self.retire(id.clone(), who);
            return;
        }
        match state {
            Some(SessionState::Working) => self.working_observed(id, who, quiet, hung),
            Some(SessionState::Blocked) => self.stalled_holder(id, who, Stall::Blocked),
            Some(SessionState::Idle) => {
                if !working {
                    self.unstall(id);
                    return;
                }
                if self.waits_on_check(id)
                    || self.host_relaunch(Some(id), TaskHolder::Seat(seat))
                        == Relaunch::WaitsOnPerson
                {
                    return;
                }
                self.idle_pass(id, who, false);
            }
            Some(SessionState::Stopped | SessionState::Failed) => {
                if task {
                    self.seat_ended(id, seat);
                }
            }
            None if task => {
                if self.host_relaunch(Some(id), TaskHolder::Seat(seat)) == Relaunch::WaitsOnPerson {
                    return;
                }
                self.idle_pass(id, who, true);
            }
            None => {}
        }
    }

    /// One more pass found the session `id` of `who` out of work on its task or reading: the second in a row asks the shared stall decision, unfed when lines wait for its feed, or ended when `gone`.
    fn idle_pass(&mut self, id: &SessionId, who: Who, gone: bool) {
        let Some(member) = self.state.host.crew.get_mut(id) else {
            return;
        };
        member.idle = member.idle.saturating_add(1);
        if member.idle < IDLE_PASSES {
            return;
        }
        let stall = if gone {
            Stall::Ended
        } else if !member.undelivered.is_empty() {
            Stall::Unfed
        } else {
            Stall::Idle
        };
        self.stalled_holder(id, who, stall);
    }

    /// The session `id` of `seat` ended while it held a task: its record goes and any open stall closes; once its edits are read on its seat's lane, the shared relaunch decision either relaunches it with its kept edits or leaves it stuck for a person with its runtime's reason. Edits that cannot be read stop the session while leaving its worktree on disk and stick the task with the reason.
    fn seat_ended(&mut self, id: &SessionId, seat: SeatId) {
        self.unstall(id);
        let member = self.state.host.crew.remove(id);
        let begun = self.begun(seat, member.as_ref());
        self.forget_checks(id);
        let id = id.clone();
        let asked = id.clone();
        // The runtime says why on the seat's lane too, once, as the session is found ended.
        self.keep_and(
            seat,
            begun,
            move |job| job.backend.why_ended(&asked),
            Box::new(
                move |owner, (kept, why): (_, Result<_, fair_agent::AgentError>)| {
                    // A runtime that cannot say why leaves the task stuck with no reason.
                    let why = why.unwrap_or_else(|err| {
                        let err = Error::from(err);
                        owner.fault(HostOp::Session, fair_base::SaidFailure::of(&err));
                        None
                    });
                    let why = why.map(fair_base::WordsOf::widen);
                    let holder = TaskHolder::Seat(seat);
                    let action = match owner.host_relaunch(Some(&id), holder) {
                        Relaunch::Allowed => CloseAction::Relaunch {
                            model: None,
                            by: None,
                            why,
                            ran: true,
                        },
                        Relaunch::WaitsOnPerson | Relaunch::Exhausted => CloseAction::End { why },
                    };
                    owner.finish_seat_close(id, seat, kept, action);
                },
            ),
        );
    }

    /// Whether the worktree of `seat`'s session `member` was reset to the input of the task the seat holds, so what it holds over that input is that task's edits: before the reset it holds what the session's last task left.
    fn begun(&self, seat: SeatId, member: Option<&super::crew::Member>) -> bool {
        let Some(start) = self.state.carrying.task_start(seat) else {
            return false;
        };
        let task = self.task_ref(start.task);
        member.is_some_and(|member| {
            task.is_some()
                && member.reset_to == task
                && member.reset_input.as_ref() == Some(&start.input)
        })
    }

    /// Reads, on `seat`'s lane, the edits its session's worktree holds over its task's input, committed, where the session's worktree was `begun` on the task, and runs `also` there after, and gives both to `then` on the owner.
    fn keep_and<T: Send + 'static>(
        &mut self,
        seat: SeatId,
        begun: bool,
        also: impl FnOnce(&Job) -> T + Send + 'static,
        then: Then<(Kept, T)>,
    ) {
        let input = (self.state.carrying.task_start(seat)).map(|start| start.input);
        let job = Arc::clone(&self.job);
        self.lane(Lane::Seat(seat), None, move || {
            let kept = match input {
                None => Kept::NoTask,
                Some(_) if !begun => Kept::Unbegun,
                Some(input) => match kept(&job, Who::Seat(seat), &input) {
                    Ok(commit) => Kept::Saved(commit),
                    Err(err) => Kept::Failed(err),
                },
            };
            let extra = also(&job);
            Box::new(move |owner: &mut Owner| then(owner, (kept, extra)))
        });
    }

    /// A wake of the session `id` failed: one that was to take a task or go on with it goes with its edits kept, so its holder's task takes a new session, whose relaunch counts only where this one had begun the task; one that was to hear a line routes through the shared stall decision when on a task or reading, or raises a retire notice with no task. A session that stands for no task holder is left as it is.
    pub(super) fn unwoken(&mut self, id: &SessionId, who: Who, for_task: bool) {
        match (who.holder(), for_task) {
            (Some(holder), true) => {
                let why = Some(stall_words(Stall::Unwoken));
                let ran = match holder {
                    TaskHolder::Seat(seat) => self.begun(seat, self.state.host.crew.get(id)),
                    TaskHolder::Reader => false,
                };
                let action = match self.host_relaunch(Some(id), holder) {
                    Relaunch::Allowed => CloseAction::Relaunch {
                        model: None,
                        by: None,
                        why,
                        ran,
                    },
                    Relaunch::WaitsOnPerson | Relaunch::Exhausted => CloseAction::End { why },
                };
                self.close_holder(id.clone(), who, action);
            }
            (Some(_), false) => {
                if self.on_task(who) {
                    self.stalled_holder(id, who, Stall::Unwoken);
                } else {
                    self.stall(id, Stall::Unwoken, false);
                }
            }
            (None, _) => {}
        }
    }

    /// Raises `stall` about the session `id`, unless a stall about it is open: on a task it offers a wake when its session can hear one, and a relaunch; with no task, a retire.
    pub(super) fn stall(&mut self, id: &SessionId, stall: Stall, on_task: bool) {
        let Some(member) = self.state.host.crew.get(id) else {
            return;
        };
        if member.stalled.is_some() {
            return;
        }
        let event = self.raise_stall(id, stall, stall.offers(on_task));
        if let Some(member) = self.state.host.crew.get_mut(id) {
            member.stalled = Some(Stalled { event, on_task });
        }
        self.restart_quiet(id);
    }

    /// Records the stall event `stall` about the session `id`, offering `offers`.
    fn raise_stall(&mut self, id: &SessionId, stall: Stall, offers: Vec<EventChoice>) -> EventId {
        let worker = id.clone();
        self.state
            .events
            .record(Fact::Stalled { worker, stall }, offers)
    }

    /// Closes the stall event open about the session `id`.
    pub(super) fn unstall(&mut self, id: &SessionId) {
        let Some(member) = self.state.host.crew.get_mut(id) else {
            return;
        };
        if let Some(stalled) = member.stalled.take() {
            self.state.events.close(stalled.event);
        }
    }

    /// Closes each stall event that no longer applies after a move: one about a task or a reading whose session no longer works on it, and one about a session with no task that took one.
    pub(super) fn stalls_moved(&mut self) {
        let open: Vec<(SessionId, Who, Stalled)> = (self.state.host.crew.iter())
            .filter_map(|(id, member)| Some((id.clone(), member.who, member.stalled?)))
            .collect();
        for (id, who, stalled) in open {
            if self.on_task(who) != stalled.on_task {
                self.unstall(&id);
            }
        }
    }

    /// Finishes closing `seat`'s session `id` once `keep_and` read its edits: always stops the session, removes the worktree and runtime record when edits were kept or there were none to lose, and keeps the worktree on disk while sticking the task when edits could not be read.
    fn finish_seat_close(&mut self, id: SessionId, seat: SeatId, kept: Kept, action: CloseAction) {
        let who = Who::Seat(seat);
        let end = match kept {
            Kept::Saved(commit) => {
                self.retire(id, who);
                action.end(Some(commit))
            }
            Kept::Unbegun | Kept::NoTask => {
                self.retire(id, who);
                action.end(None)
            }
            Kept::Failed(err) => {
                self.stop_session(id, who);
                let why = action.why();
                SessionEnd::Ended {
                    kept: None,
                    why: Some(unkept_words(&err, why.as_ref())),
                }
            }
        };
        self.moved(|mover| mover.session_ended(TaskHolder::Seat(seat), end));
    }

    /// Closes `id` of `who`, closing any open stall about it, keeps its edits when it holds a seat, always stops the session, removes the worktree only when its edits were kept (or for a reader, a worktree never reset to the task, or a seat with no working task), and notifies the engine per `action`.
    fn close_holder(&mut self, id: SessionId, who: Who, action: CloseAction) {
        self.unstall(&id);
        self.forget_checks(&id);
        match who {
            Who::Seat(seat) => {
                let member = self.state.host.crew.remove(&id);
                let begun = self.begun(seat, member.as_ref());
                self.keep_and(
                    seat,
                    begun,
                    |_| (),
                    Box::new(move |owner, (kept, ())| {
                        owner.finish_seat_close(id, seat, kept, action);
                    }),
                );
            }
            // A reader keeps no edits to carry to the next.
            Who::Reader(_) => {
                self.state.host.crew.remove(&id);
                self.retire(id, who);
                let end = action.end(None);
                self.moved(|mover| mover.session_ended(TaskHolder::Reader, end));
            }
            Who::Reviewer(_) | Who::Supervisor | Who::Serving => {}
        }
    }

    /// Closes `id` of `who`, closing any open stall about it, and hands its task or reading to a new session with any kept edits and `model`. `by` is `Some` when a person chose relaunch and `None` when the host relaunched automatically.
    fn relaunch_session(
        &mut self,
        id: SessionId,
        who: Who,
        model: Option<fair_base::ModelName>,
        by: Option<fair_base::Speaker>,
        why: Option<fair_carry::LayerWords>,
    ) {
        let action = CloseAction::Relaunch {
            model,
            by,
            why,
            ran: true,
        };
        self.close_holder(id, who, action);
    }

    /// Closes `id` of `who`, closing any open stall about it, keeps its edits when it holds a seat, and ends its seat or reading for a person with `why`.
    fn end_holder(&mut self, id: SessionId, who: Who, why: Option<fair_carry::LayerWords>) {
        self.close_holder(id, who, CloseAction::End { why });
    }

    /// Stops the check that `event` was raised for, recording `ruled` and closing `event`.
    ///
    /// # Errors
    /// When `event` is not an open stuck-check event.
    pub(super) fn check_stopped(&mut self, event: EventId, ruled: Ruled) -> Result<(), Error> {
        if !self.standstills.contains_key(&event) {
            return Err(Error::from(fair_protocol::Unfound::Event(event)));
        }
        self.state.events.ruled(ruled)?;
        self.state.events.close(event);
        if let Some(found) = self.standstills.remove(&event) {
            let _ = self.job.checks.stop(&found);
        }
        Ok(())
    }

    /// A person's choice on the stall event `event`, recorded as `ruled` once its session is found: a wake wakes the session and tells it what it still owes, a relaunch gives its task to a new seat with the edits it kept and `model`, and a retire lets a worker with no task go.
    ///
    /// # Errors
    /// When the event is about no session the host holds.
    pub(super) fn stall_decided(
        &mut self,
        event: EventId,
        ruled: Ruled,
        choice: &EventChoice,
    ) -> Result<(), Error> {
        let found = (self.state.host.crew.iter())
            .find(|(_, member)| member.stalled.is_some_and(|stalled| stalled.event == event))
            .map(|(id, member)| (id.clone(), member.who));
        let Some((id, who)) = found else {
            return Err(Error::from(fair_protocol::Unfound::Event(event)));
        };
        let by = ruled.by;
        self.state.events.ruled(ruled)?;
        self.unstall(&id);
        match choice {
            EventChoice::Wake => {
                if who.returns().is_some() {
                    self.recheck_failed_reading(who);
                    match self.owed(&id, who) {
                        Some(owed) => self.wake_to(&id, owed),
                        None => self.rouse(&id, who),
                    }
                }
            }
            EventChoice::Relaunch { model } => {
                self.relaunch_session(id, who, model.clone(), Some(by), None);
            }
            EventChoice::Retire => {
                self.state.host.crew.remove(&id);
                self.retire(id, who);
                if let Some(holder) = who.holder() {
                    self.moved(|mover| {
                        mover.session_ended(
                            holder,
                            SessionEnd::Ended {
                                kept: None,
                                why: None,
                            },
                        )
                    });
                }
            }
            EventChoice::Wait | EventChoice::Stop => {}
        }
        Ok(())
    }

    /// What the session `id` of `who` still owes and why: the newest refusal of what it handed in, else how to hand it in; none while it owes nothing or its reading waits to be checked.
    fn owed(&self, id: &SessionId, who: Who) -> Option<Told> {
        let returns = who.returns()?;
        let carrying = &self.state.carrying;
        let holder = who.holder();
        let read = holder == Some(TaskHolder::Reader) && carrying.reading_given();
        if read || !self.holds_unreturned(who) {
            return None;
        }
        if let Some(why) = self.state.host.crew.get(id)?.refused_call.clone() {
            return Some(Told::CallRefused { returns, why });
        }
        let sent_back = match holder {
            Some(TaskHolder::Seat(seat)) => carrying.sent_back(seat),
            Some(TaskHolder::Reader) => carrying.reading_sent_back(),
            None => None,
        };
        Some(sent_back.map_or(Told::Unreturned(returns), Told::Engine))
    }

    /// Asks again a reading's check that failed on the machine, for the reader `who` that waits on it: it did its part, so it is told nothing.
    fn recheck_failed_reading(&mut self, who: Who) {
        let carrying = &self.state.carrying;
        let failed = carrying.reading_given() && !carrying.reading_judged();
        if failed && who.holder() == Some(TaskHolder::Reader) {
            #[expect(
                clippy::redundant_closure_for_method_calls,
                reason = "the method's own lifetime does not take the mover the closure is handed"
            )]
            self.moved(|mover| mover.recheck_reading());
        }
    }

    /// Whether the session `id` of `who` is told to go on with its work when it stops: it holds work it has not handed back, and waits on neither a person nor a queued check of its own.
    fn pushed_on(&self, id: &SessionId, who: Who) -> bool {
        self.holds_unreturned(who) && !self.waits_on_person(id) && !self.waits_on_check(id)
    }

    /// Whether the session `id` waits on a queued check run of its own that has not ended yet.
    fn waits_on_check(&self, id: &SessionId) -> bool {
        (self.state.host.worker_checks.iter()).any(|awaited| awaited.worker == *id)
    }

    /// Whether the session `id` waits on an open question of the task `holder` holds: one it asked itself, or one logged without its asker. A session that took the task over asked none of them.
    fn waits_on_question(&self, id: Option<&SessionId>, holder: TaskHolder) -> bool {
        let TaskHolder::Seat(seat) = holder else {
            return false;
        };
        self.state.events.open_questions().any(|(_, question)| {
            asked_on_task_of(question, &self.state.carrying, seat)
                && (question.asker.as_ref()).is_none_or(|asker| Some(&asker.session) == id)
        })
    }

    /// Closes each open question whose task is over, whether or not a seat still holds it. One logged without its task closes when the engine tells its seat the task ended.
    pub(super) fn close_finished_questions(&mut self) {
        let slot = self.state.carrying.slot();
        let over: Vec<EventId> = (self.state.events.open_questions())
            .filter(|(_, question)| {
                (question.asker.as_ref())
                    .is_some_and(|asker| !slot.task_open(asker.change, asker.task))
            })
            .map(|(id, _)| id)
            .collect();
        for id in over {
            self.state.events.close(id);
        }
    }

    /// Whether the session `id` waits on a person: an open question of its own or an `Uncarried` decision on its task.
    fn waits_on_person(&self, id: &SessionId) -> bool {
        let Some(member) = self.state.host.crew.get(id) else {
            return false;
        };
        let Some(seat) = member.who.seat(&self.state.carrying) else {
            return false;
        };
        self.host_relaunch(Some(id), TaskHolder::Seat(seat)) == Relaunch::WaitsOnPerson
    }

    /// Whether the session of `who` holds a task the change in the slot runs.
    pub(super) fn holds_task(&self, who: Who) -> bool {
        self.holding(who).is_some()
    }

    /// Whether the session of `who` holds work a stall about it is on: a task the change in the slot runs, or the edit's reading.
    fn on_task(&self, who: Who) -> bool {
        self.holds_task(who) || who.reads(&self.state.carrying)
    }

    /// Whether the session of `who` holds work it has not handed back: the edit it reads until a reading of it waits on its check, the review it runs, or its seat's working task. A paused job takes no review's end, so a reviewer then owes none until the resume.
    pub(super) fn holds_unreturned(&self, who: Who) -> bool {
        match who {
            Who::Reviewer(review) => {
                let slot = self.state.carrying.slot();
                !slot.paused() && slot.reviews().of(review).is_some()
            }
            Who::Seat(_) | Who::Reader(_) | Who::Supervisor | Who::Serving => {
                let carrying = &self.state.carrying;
                (who.reads(carrying) && !carrying.reading_judged())
                    || self.holding(who).is_some_and(|working| working)
            }
        }
    }

    /// Whether the session `id` read its current task with `brief`.
    fn briefed(&self, id: &SessionId, who: Who) -> bool {
        who.seat(&self.state.carrying)
            .and_then(|seat| self.state.carrying.task_of(seat))
            .is_some_and(|task| self.briefed_on(id, task))
    }

    /// Whether the session `id` read `task` with `brief`, so it holds that task.
    pub(super) fn briefed_on(&self, id: &SessionId, task: fair_carry::TaskId) -> bool {
        let Some(member) = self.state.host.crew.get(id) else {
            return false;
        };
        (self.task_ref(task)).is_some_and(|task| member.briefed == Some(task))
    }
}
