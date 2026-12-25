//! The calls a host answers.

use std::sync::mpsc::Receiver;

use crate::events::{Event, FeedItem, Told};
use crate::views::{
    BoundReply, Brief, CheckReply, Details, Finished, HostStatus, PollReply, Ran, ReviewReply,
    StepReply,
};
use crate::{Caller, Error, EventId, Role, calls};

/// The calls a host answers, over the owners' types. A caller reaches them through one call type each, in this process or over the host socket, whose connection gives the [`Caller`]. A call that acts for a worker acts for the caller when the caller is a worker, for the bound worker when an external orchestrator targets it, and for the task `step` gave when a session that serves an in-session host calls. The host implements each as the edge in front of the state's owner, and decides nothing itself.
pub trait Service: Send + Sync {
    /// Has `then` hear, once, that the host ended by itself or by a client's finish, and whether the job finished; `then` may let the host go.
    fn on_end(&self, then: Box<dyn FnOnce(bool) + Send>);

    /// Whether the host holds the caller's session in a seat now.
    fn holds(&self, caller: &Caller) -> bool;

    /// The host's status: the engine's, with the host's own beside it.
    fn status(&self, call: calls::Status) -> HostStatus;
    /// Events after the call's `since`, oldest first.
    fn events(&self, call: calls::Events) -> Vec<Event>;
    /// The detail of an event, change or worker, or one page of the open rows.
    ///
    /// # Errors
    /// When no such id exists, or the rows do not read.
    fn show(&self, call: calls::Show) -> Result<Details, Error>;
    /// Answers a question event, and records the ruling as an event.
    ///
    /// # Errors
    /// When the id is not an open question, or the call reverses an event with no ruling.
    fn answer(&self, caller: &Caller, call: calls::Answer) -> Result<(), Error>;
    /// Applies a choice: the engine's `Decided` to the engine, which refuses it when the thing is no longer in that state, or a choice on one of the host's own events; records the ruling as an event.
    ///
    /// # Errors
    /// The engine's refusal, or the host's event does not offer the choice.
    fn decide(&self, caller: &Caller, call: calls::Decide) -> Result<(), Error>;
    /// Owes the run the call asks.
    ///
    /// # Errors
    /// When a layer, the revision or the row is unknown, or the engine refuses it.
    fn run(&self, caller: &Caller, call: calls::RunCarry) -> Result<Ran, Error>;
    /// Reverts a landed change on the job branch.
    ///
    /// # Errors
    /// The engine's refusal.
    fn undo(&self, call: calls::Undo) -> Result<(), Error>;
    /// A dry run, or a fresh reviewer of a range.
    ///
    /// # Errors
    /// When a revision is unknown or shares no history with the tip, the diff does not apply, the host serves in place, or the launch fails.
    fn review(&self, call: calls::Review) -> Result<ReviewReply, Error>;
    /// Sets the edit or the change under way aside, and gives what the engine said of it.
    ///
    /// # Errors
    /// The engine's refusal, or nothing runs.
    fn cancel(&self, call: calls::Cancel) -> Result<Vec<fair_carry::Said>, Error>;
    /// Puts the commits that moved the job branch under the running change in its later briefs, and gives what the engine said of it.
    ///
    /// # Errors
    /// The engine's refusal.
    fn extend(&self, call: calls::Extend) -> Result<Vec<fair_carry::Said>, Error>;
    /// Replaces the reading of the call's commit, or of each commit of the edit under way, and gives what the engine said of it.
    ///
    /// # Errors
    /// The engine's refusal.
    fn override_reading(&self, call: calls::Override) -> Result<Vec<fair_carry::Said>, Error>;
    /// Commits a tooled job's local files on its design branch, and gives the commit.
    ///
    /// # Errors
    /// When the project is native, or nothing differs.
    fn commit(&self, call: calls::Commit) -> Result<fair_project::OnLine, Error>;
    /// Holds new changes until `resume`.
    fn pause(&self, call: calls::Pause);
    /// Releases held changes.
    fn resume(&self, call: calls::Resume);
    /// Ends the job.
    ///
    /// # Errors
    /// When a worker cannot be retired, or the tooled design cannot merge.
    fn finish(&self, call: calls::Finish) -> Result<Finished, Error>;
    /// For a host its session serves in place: reads what was committed, starts the next work, and gives the serving seat's task or where the job stands.
    ///
    /// # Errors
    /// When the host does not run in mode `in_session`, or a brief cannot be built.
    fn step(&self, call: calls::Step) -> Result<StepReply, Error>;
    /// For an external host: returns open work slots, active slots with working/idle state and newly drained notices, host-retired workers, events, open events, and job standing, optionally waiting up to `wait_secs`.
    ///
    /// # Errors
    /// When the host does not run in mode external.
    fn poll(&self, call: calls::Poll) -> Result<PollReply, Error>;
    /// For an external host: binds a worker session to an open slot, prepares its worktree, and optionally returns its initial brief when `include_brief` is true.
    ///
    /// # Errors
    /// When the host does not run in mode external, the slot is unknown or already bound, the worker id is already bound, or the worktree or brief cannot be prepared.
    fn bind(&self, call: calls::Bind) -> Result<BoundReply, Error>;
    /// For an external host: unbinds a worker from its slot, optionally saving uncommitted edits for a replacement worker.
    ///
    /// # Errors
    /// When the host does not run in mode external or the worker is unknown.
    fn unbind(&self, call: calls::Unbind) -> Result<(), Error>;

    /// The roles the host gives the caller.
    ///
    /// # Errors
    /// When the call acts for no session the host holds.
    fn roles(&self, caller: &Caller, call: calls::Tools) -> Result<Vec<Role>, Error>;
    /// The caller's brief: a task's, or a reviewer's range and inputs.
    ///
    /// # Errors
    /// When the call acts for no worker, or the worker has no task.
    fn brief(&self, caller: &Caller, call: calls::Brief) -> Result<Brief, Error>;
    /// Runs a declared check or the design check on the worker's workspace, or with no worker on the job's worktree.
    ///
    /// # Errors
    /// When the check is unknown.
    fn check(&self, caller: &Caller, call: calls::Check) -> Result<CheckReply, Error>;
    /// Inspect or update the current task's draft.
    ///
    /// # Errors
    /// The caller has no briefed task or the workspace cannot be read.
    fn ties(&self, caller: &Caller, call: calls::Ties) -> Result<String, Error>;
    /// Hands back the worker's workspace with what it states, as the hand-back it returns; the verdict on that hand-back reaches the worker on its feed.
    ///
    /// # Errors
    /// When the call acts for no worker with a task.
    fn submit(&self, caller: &Caller, call: calls::Submit) -> Result<fair_carry::HandBack, Error>;
    /// Hands back the reader's reading of the edit's commits.
    ///
    /// # Errors
    /// When the caller reads no edit, or the engine refuses it.
    fn reading(&self, caller: &Caller, call: calls::Reading)
    -> Result<fair_carry::HandBack, Error>;
    /// Raises a question event; the answer arrives on the feed.
    ///
    /// # Errors
    /// When the call acts for no worker.
    fn ask(&self, caller: &Caller, call: calls::Ask) -> Result<EventId, Error>;
    /// Opens a row or closes one the brief lists, and numbers a worker's finding.
    ///
    /// # Errors
    /// When the call acts for no worker with a task, or the engine refuses it.
    fn finding(
        &self,
        caller: &Caller,
        call: calls::Finding,
    ) -> Result<Option<fair_carry::FindingNumber>, Error>;
    /// Ends the caller's review.
    ///
    /// # Errors
    /// When the caller reviews nothing.
    fn reviewed(&self, caller: &Caller, call: calls::Reviewed) -> Result<(), Error>;
    /// Calls the design tool for the worker's task, and gives the tool's own words.
    ///
    /// # Errors
    /// When the call acts for no worker, or the worker's task has no design tool.
    fn design(
        &self,
        caller: &Caller,
        call: calls::Design,
    ) -> Result<fair_lang::FindingWords, Error>;

    /// The answer to the end of the caller's turn, which keeps it in its turn: for a worker, the verdict that sent its last result back or how it must hand its task back; for the job supervisor, any supervisor-actionable open events it left unresolved; none when the turn may end.
    fn turn_ends(&self, caller: &Caller, call: calls::TurnEnds) -> Option<Told>;
    /// Keeps why a hand-in call of the caller's that never reached the host was refused.
    fn hand_in_refused(&self, caller: &Caller, call: calls::HandInRefused);
    /// What the caller's feed carries, one item per line its runtime delivers.
    fn feed(&self, caller: &Caller) -> Receiver<FeedItem>;
    /// Takes back a feed whose delivery stopped, with the item it could not deliver; a worker's lines, that one and those `feed` still holds, go to its session's next feed.
    fn feed_closed(&self, caller: &Caller, feed: Receiver<FeedItem>, unsent: Option<FeedItem>);
    /// Runs `then` while the host has no work under way that a restart would cut off; false without running it otherwise.
    fn quiet(&self, then: &mut dyn FnMut()) -> bool;
}
