//! What a call gives its caller when it fails, typed on the wire as in the
//! process: the protocol's own refusals, the engine's refusal as it found
//! the state, and another party's failure as its kind and its words.

use std::path::PathBuf;

use fair_agent::SessionId;
use fair_base::{CallAgain, Fails, Failure, JobHash, SaidFailure};
use fair_lang::FindingCites;
use serde::{Deserialize, Serialize};

use crate::events::EventChoice;
use crate::{EventId, HostMode, SlotId};

/// Every error a call gives its caller, as the socket carries it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Error {
    /// No event, change, worker, row or job has this name.
    NotFound(Unfound),
    /// What a caller asked is not allowed in the host's, the engine's or the checkout's state.
    Refused(CallRefused),
    /// The host stopped, is stopping or does not answer.
    Stopped(Halted),
    /// What a person or a worker gave does not read as it must, in its owner's parse's words.
    Invalid(Unread),
    /// A runtime refused to park these sessions, each with its failure.
    Unparked(Vec<(SessionId, SaidFailure<FindingCites>)>),
    /// Another party failed: a file, git, a setting, a process or a worker, as its kind and its words.
    Failed(SaidFailure<FindingCites>),
}

impl Error {
    /// Another party's failure, as its kind and its words.
    #[must_use]
    pub fn failed<E: Fails>(error: &E) -> Error
    where
        FindingCites: From<E::Ref>,
    {
        Error::Failed(SaidFailure::of(error))
    }

    /// An argument or value that did not read as its form, in its parse's words.
    #[must_use]
    pub fn misnamed(fault: &fair_form::Fault) -> Error {
        Error::Invalid(Unread::Misnamed(form_failure(fault, fault)))
    }

    /// A wire line on the host socket that did not decode as its form.
    #[must_use]
    pub(crate) fn wire(fault: &fair_form::Fault) -> Error {
        Error::Invalid(Unread::Wire(form_failure(fault, &fault.summary())))
    }
}

/// Each kind's failure: the protocol's own by its kind, another party's as that party's error said it.
impl Fails for Error {
    fn failure(&self) -> Failure {
        match self {
            Error::NotFound(_) => Failure::NOT_FOUND,
            Error::Refused(_) => Failure::REFUSED,
            Error::Stopped(_) => Failure::STOPPED,
            Error::Invalid(_) => Failure::INVALID,
            Error::Unparked(_) => Failure::PROCESS,
            Error::Failed(said) => said.kind(),
        }
    }
}

/// What has no such name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unfound {
    /// An event.
    Event(EventId),
    /// A change.
    Change(fair_carry::ChangeId),
    /// A worker, by its session.
    Worker(SessionId),
    /// An open row.
    Row(fair_carry::RowId),
    /// Anything a job left once it ended without its finish.
    Leftovers(JobHash),
    /// An event that is no longer open.
    OpenEvent(EventId),
    /// An open external work slot.
    Slot(SlotId),
}

/// How the host stopped, or why it did not answer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Halted {
    /// The host stopped.
    Host,
    /// The job finished.
    Finished,
    /// The reviewer did not launch.
    Unlaunched,
    /// A check ended with no result.
    Unended,
    /// The host does not answer, as the socket failed.
    Unanswered(SaidFailure<FindingCites>),
    /// The host no longer listens on its socket.
    Unlistened,
    /// The host closed the connection.
    Closed,
}

/// What does not read as what it must be.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unread {
    /// What a person or a worker wrote, refused by its owner's parse, in that parse's words.
    Misnamed(SaidFailure<FindingCites>),
    /// A wire line on the host socket that did not decode as its form.
    Wire(SaidFailure<FindingCites>),
    /// A wire request or plugin call whose protocol version does not match this build.
    ProtocolVersion {
        /// The version received, or none if omitted.
        found: Option<u32>,
        /// The exact version this build requires.
        expected: u32,
    },
}

/// Why a call was not run in the state the host, the engine or the checkout is in. The engine's refusal crosses as the engine found the state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CallRefused {
    /// The engine refused the move over the state it found.
    State(fair_carry::StateFound),
    /// The engine refused a worker's report.
    Report(fair_carry::ReportRefused),
    /// The calling session holds no task.
    Unheld,
    /// The call acts for a worker, and the host holds no such session.
    NoWorker,
    /// The calling session is a worker the host holds in a seat, which speaks for no one in a choice, an answer or a run.
    WorkerSpeaks,
    /// The calling session reads no edit.
    NotReader,
    /// The caller's task has no design tool.
    NoDesignTool,
    /// The task handed back is not the one the worker last read.
    NotBriefed,
    /// The proposed edits failed preflight.
    InvalidDraft(String),
    /// A start-over decision did not confirm the saved work it would discard.
    ConfirmDiscard,
    /// Evidence was not from the current workspace.
    StaleEvidence,
    /// A worker that holds no task asked for a check.
    CheckUnheld,
    /// The calling session reviews nothing.
    NotReviewer,
    /// The engine did not take the reviewer's finding or end, as this says.
    Review(fair_carry::ReviewRefused),
    /// The host is paused, so a review's end waits.
    ReviewPaused,
    /// The job has no tip yet.
    NoTip,
    /// The revision shares no history with the job branch tip.
    Unrelated,
    /// The job's work forked from no default branch.
    Unforked,
    /// The event is no open question.
    NotQuestion(EventId),
    /// The host's event does not offer the choice.
    NotOffered {
        /// The event.
        event: EventId,
        /// The choice.
        choice: EventChoice,
    },
    /// Only a person may make this choice on the event.
    PersonChoice {
        /// The event.
        event: EventId,
        /// The choice.
        choice: EventChoice,
    },
    /// The event has no choice or answer on record to reverse.
    NothingToReverse(EventId),
    /// Nothing runs to cancel.
    NothingRuns,
    /// The host does not run in mode `in_session`.
    NotInSession(HostMode),
    /// A worker's folder is no checkout.
    NoCheckout(PathBuf),
    /// A folder lies inside a checkout and is not its root, so no job's claim is taken there.
    NotCheckoutRoot(PathBuf),
    /// A design check found no design.
    NoDesign {
        /// The folder it looked in.
        looked: PathBuf,
        /// The folder it was given.
        given: PathBuf,
    },
    /// A declared check was asked of a project below the checkout's top.
    NestedProject {
        /// The project's folder.
        project: PathBuf,
        /// The checkout's top.
        top: PathBuf,
    },
    /// The job ran in another mode.
    ModeRan(HostMode),
    /// The job works on other deliverables than a start names: on these, all where none.
    DeliverablesRan(Option<crate::Active>),
    /// A start names a word that names no deliverable of the design, by its kind or by its own name.
    NamesNoDeliverable {
        /// The word.
        word: String,
        /// The kinds of the design's deliverables.
        kinds: Vec<String>,
        /// The design's deliverables that a word names alone.
        deliverables: Vec<String>,
    },
    /// A start names this word for a deliverable whose line has no row in the ids table yet.
    LacksRow(String),
    /// The checkout refused, in the repository's words, with the call a person makes again once they act on it.
    Checkout {
        /// The repository's refusal.
        said: SaidFailure<FindingCites>,
        /// The call made again, none when the refusal is no start's or finish's.
        again: Option<CallAgain>,
    },
    /// A checkout holds the job.
    JobCheckedOut(JobHash),
    /// A host holds the checkout a removal claims: the main checkout, or for a bare repository the one it runs in.
    MainHeld,
    /// A host holds the job and serves no socket.
    NoSocket,
    /// No layer in use applies the row.
    NoLayerApplies(fair_carry::RowId),
    /// The change has not landed.
    NotLanded(fair_carry::ChangeId),
    /// The host's claim stayed held.
    ClaimHeld,
    /// The feed is a stream, which no call answers.
    Stream,
    /// A run's apply names a layer or a path too.
    ApplyAlone,
    /// A run names no layer, path or row.
    RunUnscoped,
    /// The layers or paths a run names reach no unit of the project, as the engine says.
    Unscoped(fair_carry::Unscoped),
    /// A run names a layer that works on the design with another layer, a revision, a note or a model, none of which that work takes.
    DesignAlone(fair_lang::LayerName),
    /// A review takes both a rev and a diff, or neither.
    ReviewOf,
    /// A choice gives no why.
    NoWhy,
    /// The slot is already bound to a worker.
    SlotAlreadyBound(SlotId),
    /// The worker session id is already bound to a slot.
    WorkerAlreadyBound(SessionId),
    /// The host does not run in mode external.
    NotExternal,
    /// More than one worker is active and the caller did not specify which worker.
    AmbiguousWorker(Vec<SessionId>),
}

fair_base::error!(Error: FindingCites {
    Error::NotFound(what) => ["not found: ", then(what)],
    Error::Refused(why) => ["refused: ", then(why)],
    Error::Stopped(why) => ["stopped: ", then(why)],
    Error::Invalid(why) => ["invalid: ", then(why)],
    Error::Unparked(sessions) => [
        "the runtime refused to park ",
        each(sessions, ", ", |(session, why)| [text(session.as_str()), " (", then(why), ")"]),
    ],
    Error::Failed(said) => [then(said)],
});

fair_base::words!(Unfound: FindingCites {
    Unfound::Event(event) => [text(event)],
    Unfound::Change(change) => [text(change)],
    Unfound::Worker(session) => [text(session.as_str())],
    Unfound::Row(row) => ["open row ", text(row)],
    Unfound::Leftovers(job) => ["anything job ", text(job), " left"],
    Unfound::OpenEvent(event) => ["an open event ", text(event)],
    Unfound::Slot(slot) => ["slot ", text(slot)],
});

fair_base::words!(Halted: FindingCites {
    Halted::Host => ["the host stopped"],
    Halted::Finished => ["the job finished"],
    Halted::Unlaunched => ["the reviewer did not launch"],
    Halted::Unended => ["the check ended with no result"],
    Halted::Unanswered(why) => ["the host does not answer: ", then(why)],
    Halted::Unlistened => ["the host no longer listens on its socket"],
    Halted::Closed => ["the host closed the connection"],
});

fair_base::words!(Unread: FindingCites {
    Unread::Misnamed(why) => [then(why)],
    Unread::Wire(why) => ["wire line did not decode: ", then(why)],
    Unread::ProtocolVersion {
        found: Some(found),
        expected,
    } => [
        "protocol version ",
        text(found),
        " does not match expected version ",
        text(expected),
    ],
    Unread::ProtocolVersion {
        found: None,
        expected,
    } => ["missing protocol version (expected ", text(expected), ")"],
});

fair_base::words!(CallRefused: FindingCites {
    CallRefused::State(found) => [then(found)],
    CallRefused::Report(refused) => [then(refused)],
    CallRefused::Unheld => ["this session holds no task"],
    CallRefused::NoWorker => ["this call acts for a worker, and the host holds no such session"],
    CallRefused::WorkerSpeaks => ["a worker makes no choice, answers no question and asks no run: it hands its task back"],
    CallRefused::NotReader => ["this session reads no edit"],
    CallRefused::NoDesignTool => ["your task has no design tool"],
    CallRefused::StaleEvidence => ["The current workspace has no matching failed check. Run check again."],
    CallRefused::InvalidDraft(why) => [text(why)],
    CallRefused::ConfirmDiscard => ["Show the change and review recovery. Use retry to keep the work or copy its current discard token into start_over."],
    CallRefused::NotBriefed => ["your task is not the one you last read. Call brief now, and hand back that task"],
    CallRefused::CheckUnheld => ["you hold no task, so a check runs on nothing of yours"],
    CallRefused::NotReviewer => ["this session reviews nothing"],
    CallRefused::Review(refused) => [then(refused)],
    CallRefused::ReviewPaused => ["the host is paused. Call reviewed again once it resumes"],
    CallRefused::NoTip => ["the job has no tip yet"],
    CallRefused::Unrelated => ["the revision shares no history with the job branch tip"],
    CallRefused::Unforked => ["the job's work forked from no default branch"],
    CallRefused::NotQuestion(event) => [text(event), " is no open question"],
    CallRefused::NotOffered { event, choice } => [text(event), " does not offer ", then(choice)],
    CallRefused::PersonChoice { event, choice } => [text(event), ": only a person may choose ", then(choice)],
    CallRefused::NothingToReverse(event) => [text(event), " has no choice or answer on record to reverse"],
    CallRefused::NothingRuns => ["nothing runs to cancel"],
    CallRefused::NotInSession(mode) => ["this host runs its tasks ", text(mode), ". Call start with mode in_session to do them in the session"],
    CallRefused::NoCheckout(dir) => [text(dir.display()), " is no checkout. Call brief to make it"],
    CallRefused::NotCheckoutRoot(dir) => [text(dir.display()), " lies inside a checkout and is not its root"],
    CallRefused::NoDesign { looked, given } => ["no design in ", text(looked.display()), ": no .fair file is there, looked for from ", text(given.display())],
    CallRefused::NestedProject { project, top } => [text(project.display()), " is a project below the top of ", text(top.display()), ", where only check design runs. Run another check from that top, or name its job"],
    CallRefused::ModeRan(mode) => ["the job ran ", text(mode), ". Start it that way, or finish it first"],
    CallRefused::DeliverablesRan(works) => ["the job works on ", text(crate::Active::said(works.as_ref())), ". Start it that way, or finish it first"],
    CallRefused::NamesNoDeliverable { word, kinds, deliverables } => [text(word), " names no deliverable of this design. It declares deliverables of the kinds ", text(kinds.join(", ")), ", and these by name: ", text(deliverables.join(", "))],
    CallRefused::LacksRow(word) => ["the line that declares ", text(word), " has no row in meta/ids.tsv yet. Run `fairbanks design fmt` on the design folder, commit what it writes, and start again"],
    CallRefused::Checkout { said, again: None } => [then(said)],
    CallRefused::Checkout { said, again: Some(CallAgain::Start) } => [then(said), "\nThen call start again"],
    CallRefused::Checkout { said, again: Some(CallAgain::FinishOrDrop) } => [
        then(said),
        "\nThen call finish again. To end the job and drop its design edits, call finish with design drop",
    ],
    CallRefused::Checkout { said, again: Some(CallAgain::Finish) } => [
        then(said),
        "\nThen call finish again",
    ],
    CallRefused::JobCheckedOut(job) => ["a checkout has job ", text(job), ". Its own finish ends it"],
    CallRefused::MainHeld => ["a host holds the checkout the removal claims: the main checkout, or for a bare repository the one it runs in"],
    CallRefused::NoSocket => ["a host holds the job and serves no socket"],
    CallRefused::NoLayerApplies(row) => ["no layer in use applies the row ", text(row)],
    CallRefused::NotLanded(change) => [text(change), " has not landed"],
    CallRefused::ClaimHeld => ["the host's claim stayed held"],
    CallRefused::Stream => ["the feed is a stream"],
    CallRefused::ApplyAlone => ["apply runs a row's suggested edit alone, with no layer or path"],
    CallRefused::RunUnscoped => ["run needs at least one layer, one path or a row to apply"],
    CallRefused::Unscoped(why) => ["the run has no scope: ", text(why)],
    CallRefused::DesignAlone(layer) => ["layer ", cite(layer), " works on the design. A run of it takes design folders in paths, and nothing else"],
    CallRefused::ReviewOf => ["review takes a rev or a diff, and not both"],
    CallRefused::NoWhy => ["a choice needs a why"],
    CallRefused::SlotAlreadyBound(slot) => ["slot ", text(slot), " is already bound"],
    CallRefused::WorkerAlreadyBound(worker) => ["worker ", text(worker.as_str()), " is already bound"],
    CallRefused::NotExternal => ["this host does not run in mode external. Call start with mode external to drive slots"],
    CallRefused::AmbiguousWorker(workers) => [
        "more than one worker is active (",
        each(workers, ", ", |worker| [text(worker.as_str())]),
        "). Pass the worker argument to pick one",
    ],
});

impl From<CallRefused> for Error {
    fn from(refused: CallRefused) -> Error {
        Error::Refused(refused)
    }
}

impl From<Unfound> for Error {
    fn from(what: Unfound) -> Error {
        Error::NotFound(what)
    }
}

impl From<Halted> for Error {
    fn from(halted: Halted) -> Error {
        Error::Stopped(halted)
    }
}

impl From<Unread> for Error {
    fn from(unread: Unread) -> Error {
        Error::Invalid(unread)
    }
}

impl From<fair_carry::StateFound> for Error {
    fn from(found: fair_carry::StateFound) -> Error {
        Error::Refused(CallRefused::State(found))
    }
}

impl From<fair_carry::ReportRefused> for Error {
    fn from(refused: fair_carry::ReportRefused) -> Error {
        Error::Refused(CallRefused::Report(refused))
    }
}

impl From<fair_os::OsError> for Error {
    fn from(err: fair_os::OsError) -> Error {
        Error::failed(&err)
    }
}

impl From<fair_checkout::CheckoutError> for Error {
    fn from(err: fair_checkout::CheckoutError) -> Error {
        Error::failed(&err)
    }
}

impl From<fair_base::Unparsed> for Error {
    fn from(err: fair_base::Unparsed) -> Error {
        Error::Invalid(Unread::Misnamed(SaidFailure::of(&err)))
    }
}

/// A failure note carried into [`SaidFailure`] without introducing a separate error type.
struct FailureNote {
    kind: Failure,
    words: String,
}

fair_base::words!(FailureNote: fair_base::Uncited {
    note => [text(&note.words)],
});

impl Fails for FailureNote {
    fn failure(&self) -> Failure {
        self.kind
    }
}

/// The failure of `fault`, which `says` puts in words.
fn form_failure(
    fault: &fair_form::Fault,
    says: &dyn std::fmt::Display,
) -> SaidFailure<FindingCites> {
    let kind = if fault.is_io() {
        Failure::IO
    } else {
        Failure::INVALID
    };
    SaidFailure::of(&FailureNote {
        kind,
        words: says.to_string(),
    })
}

impl From<std::io::Error> for Error {
    fn from(err: std::io::Error) -> Error {
        Error::from(err.kind())
    }
}

impl From<std::io::ErrorKind> for Error {
    fn from(kind: std::io::ErrorKind) -> Error {
        Error::Failed(SaidFailure::of(&FailureNote {
            kind: Failure::IO,
            words: kind.to_string(),
        }))
    }
}
