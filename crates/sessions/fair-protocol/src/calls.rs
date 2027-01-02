//! The one list of a session's actions: each action is its call type, which
//! states on its [`Call`] impl its name, the roles that may call it and its
//! reply, and holds its arguments, the owners' types. A session's tools are
//! the calls whose roles include one of its own; a call with no role is
//! plumbing fair-mcp makes itself. A call the host answers also implements
//! [`HostCall`], which runs it on a [`Service`]; [`Request`], the socket's
//! line, is generated from the same rows, so none is left out of either.
//! `jobs` and `start` are answered by the plugin's server. A call holds its
//! arguments only: the connection it is made on says who makes it.

use std::sync::Arc;
use std::sync::mpsc::Receiver;

use fair_base::{FieldsSchema, NamedPath};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::events::{Event, EventChoice, FeedItem, Told};
use crate::statements::{ReviewEnd, ReviewOf, ScopedRun, Why};
use crate::views::{
    self, BoundReply, CheckReply, Details, Finished, HostStatus, JobsInReach, PollReply, Ran,
    ReviewReply, StepReply,
};
use crate::{Caller, Crosses, Error, EventId, HostClient, HostMode, Role, Roles, Service, SlotId};

/// A call's name as an MCP tool word a launched runtime allows.
#[derive(Debug)]
struct ToolWord(&'static str);

impl fair_agent::McpTool for ToolWord {
    fn word(&self) -> &'static str {
        self.0
    }
}

/// Reads a call's wire arguments `A` out of an edge's framing (such as MCP's `tools/call` envelope), carrying any framing field `Carry` beside it.
pub trait CallReader: Sized {
    /// What the edge carries beside the call's own arguments.
    type Carry;

    /// Deserializes `A` from the edge's framing.
    ///
    /// # Errors
    /// When the framing or `A` does not parse.
    fn read<A: serde::de::DeserializeOwned>(self) -> Result<(A, Self::Carry), fair_form::Fault>;
}

/// One action, or one call fair-mcp makes itself: its name, the roles that may call it, its arguments, which are the type itself, and what it gives back. Only this crate's calls are calls.
///
/// `fair_base::FieldsSchema` supports function-local and generic types with
/// `where` clauses:
///
/// ```
/// use fair_base::FieldsSchema;
/// use schemars::JsonSchema as _;
///
/// #[derive(FieldsSchema)]
/// struct LocalNamed<T>
/// where
///     T: Copy,
/// {
///     item: T,
/// }
///
/// #[derive(FieldsSchema)]
/// enum LocalEnum<T>
/// where
///     T: Copy,
/// {
///     One(T),
///     None,
/// }
///
/// let _ = LocalNamed { item: 1_u32 }.item;
/// let _ = (LocalEnum::One(1_u32), LocalEnum::<u32>::None);
/// let mut generator = schemars::SchemaGenerator::default();
/// let _ = LocalNamed::<u32>::json_schema(&mut generator);
/// let _ = LocalEnum::<u32>::json_schema(&mut generator);
/// assert!(LocalNamed::<u32>::schema_name().contains("LocalNamed"));
/// assert!(LocalEnum::<u32>::schema_name().contains("LocalEnum"));
/// ```
pub trait Call: Crosses + JsonSchema + seal::Sealed {
    /// The name a session calls it by and the socket's line tags it with.
    const NAME: &'static str;
    /// The call's name as an MCP tool word a launched runtime allows.
    const TOOL: &'static dyn fair_agent::McpTool;
    /// The roles that may call it as a tool; none for plumbing.
    const ROLES: Roles;
    /// Whether a person's tool listing wraps this call's arguments with a `job` routing target.
    const ROUTED: bool = true;
    /// Whether an external orchestrator's MCP listing wraps this worker call with an optional `worker` routing target.
    const WORKER_SCOPED: bool = false;
    /// Whether this call's result can run long enough to ask the runtime for a higher inline limit.
    const LONG_RESULT: bool = false;
    /// What it gives its caller.
    type Reply: Replies;

    /// Reads this call through `reader`, applying the call's own semantic rules after JSON parsing so typed refusals are not wrapped as parse errors.
    ///
    /// # Errors
    /// When the input does not parse or fails this call's own rules.
    fn read_from<R: CallReader>(reader: R) -> Result<(Self, R::Carry), Error> {
        let (call, carry) = reader
            .read::<Self>()
            .map_err(|fault| Error::misnamed(&fault))?;
        Ok((call, carry))
    }
}

/// A call the host answers, on a [`Service`] in this process or over its socket.
pub trait HostCall: Call + Into<Request> {
    /// Answers the call of `caller` on `service`.
    fn run(self, service: &dyn Service, caller: &Caller) -> Self::Reply;

    /// Makes the call on `host`, in this process or over its socket.
    fn on(self, host: &Connection) -> Self::Reply {
        match host {
            Connection::Local(service, caller) => self.run(service.as_ref(), caller),
            Connection::Socket(client) => client.exchange(self.into()),
        }
    }

    /// Makes the call on `host` and returns its typed reply in [`Answered`].
    ///
    /// # Errors
    /// The host refused the call or could not be reached.
    fn answer(self, host: &Connection) -> Result<Answered, Error>;
}

/// A call the plugin's server answers itself, in [`Served`].
pub trait ServedCall: Call + Into<Served> {}

/// The seal of [`Call`], in a module no other crate reaches.
#[expect(unnameable_types, reason = "the seal of the calls")]
mod seal {
    /// Only this crate's calls are calls.
    pub trait Sealed {}
}

/// What a call gives back, and how it crosses the socket.
pub trait Replies: Sized {
    /// What the socket carries when the call succeeds.
    type Value: Crosses;

    /// The value to send, or the error the call failed with.
    ///
    /// # Errors
    /// The call failed.
    fn into_reply(self) -> Result<Self::Value, Error>;

    /// What a client gives its caller for the host's reply.
    fn from_reply(reply: Result<Self::Value, Error>) -> Self;
}

impl<T: Crosses> Replies for Result<T, Error> {
    type Value = T;

    fn into_reply(self) -> Result<T, Error> {
        self
    }

    fn from_reply(reply: Result<T, Error>) -> Self {
        reply
    }
}

/// The reply of a call a host always answers, or why it did not reach the caller: the host ended, restarts, or did not answer in time. Each caller decides what an unreachable host means for it.
#[derive(Debug)]
pub enum Reached<T> {
    /// The host answered.
    Answered(T),
    /// The host did not answer, and why.
    Unreachable(Error),
}

impl<T> Reached<T> {
    /// The answer, or none when the host gave none.
    pub fn answered(self) -> Option<T> {
        match self {
            Self::Answered(answer) => Some(answer),
            Self::Unreachable(_) => None,
        }
    }
}

impl<T: Crosses> Replies for Reached<T> {
    type Value = T;

    fn into_reply(self) -> Result<T, Error> {
        match self {
            Self::Answered(answer) => Ok(answer),
            Self::Unreachable(why) => Err(why),
        }
    }

    fn from_reply(reply: Result<T, Error>) -> Self {
        match reply {
            Ok(answer) => Self::Answered(answer),
            Err(why) => Self::Unreachable(why),
        }
    }
}

/// A host as a caller reaches it, bound to the caller it speaks for.
#[derive(Clone)]
pub enum Connection {
    /// The host this process serves.
    Local(Arc<dyn Service>, Caller),
    /// A host another process serves, over its socket.
    Socket(HostClient),
}

impl Connection {
    /// Rebinds this connection to speak as `caller`.
    #[must_use]
    pub fn with_caller(&self, caller: Caller) -> Connection {
        match self {
            Self::Local(service, _) => Self::Local(Arc::clone(service), caller),
            Self::Socket(client) => Self::Socket(client.with_caller(caller)),
        }
    }

    /// What the caller's feed carries.
    #[must_use]
    pub fn feed(&self) -> Receiver<FeedItem> {
        match self {
            Self::Local(service, caller) => service.feed(caller),
            Self::Socket(client) => client.feed(),
        }
    }

    /// Runs `then` while the host has no work a restart would cut off; a host in another process holds no restart of this one, so `then` runs at once.
    pub fn quiet(&self, then: &mut dyn FnMut()) -> bool {
        match self {
            Self::Local(service, _) => service.quiet(then),
            Self::Socket(_) => {
                then();
                true
            }
        }
    }
}

/// [`Service::holds`].
#[derive(Debug, Serialize, Deserialize, FieldsSchema)]
pub struct Holds {}

/// [`Service::status`].
#[derive(Debug, Serialize, Deserialize, FieldsSchema)]
pub struct Status {}

/// [`Service::events`].
#[derive(Debug, Serialize, Deserialize, FieldsSchema)]
pub struct Events {
    /// Return events after this one, such as e12. Default: every event.
    #[serde(default)]
    pub since: Option<EventId>,
}

/// [`Service::show`].
#[derive(Debug, Serialize, Deserialize, FieldsSchema)]
pub struct Show {
    /// The event, change or worker id, or rows.
    pub id: crate::ShowOf,
    /// With the id rows: the row to start at. Default 0.
    #[serde(default)]
    pub from: usize,
}

/// [`Service::answer`].
#[derive(Debug, Serialize, Deserialize, FieldsSchema)]
pub struct Answer {
    /// The question event's id, such as e12.
    pub id: EventId,
    /// The answer.
    pub text: fair_base::SentWords,
    /// The id of an earlier ruling's event this one reverses, when a later word overrules it.
    #[serde(default)]
    pub reverses: Option<EventId>,
}

/// [`Service::decide`]: a choice on one of the engine's decisions, as the engine's own value, or on one of the host's own events.
#[derive(Debug, Serialize, Deserialize, FieldsSchema)]
pub struct Decide {
    /// What is decided.
    pub decides: Decides,
    /// Why this choice, in a sentence the user and the reviewer read later.
    pub why: Why,
    /// The id of an earlier ruling's event this one reverses, when a later word overrules it.
    #[serde(default)]
    pub reverses: Option<EventId>,
}

/// What a `decide` decides.
#[derive(Debug, PartialEq, Serialize, Deserialize, FieldsSchema)]
#[serde(rename_all = "snake_case")]
pub enum Decides {
    /// One of the engine's open decisions, as one of the choices it offers names its subject.
    Engine(fair_carry::Decided),
    /// One of the host's own events: a question or a stall.
    Event {
        /// The event.
        id: EventId,
        /// The choice.
        choice: EventChoice,
    },
}

/// [`Service::run`].
#[derive(Debug, Serialize, Deserialize, FieldsSchema)]
pub struct RunCarry {
    /// What to run.
    #[serde(flatten)]
    pub ask: ScopedRun,
}

/// [`Service::undo`].
#[derive(Debug, Serialize, Deserialize, FieldsSchema)]
pub struct Undo {
    /// The change id, such as c3.
    pub change: fair_carry::ChangeId,
}

/// [`Service::cancel`].
#[derive(Debug, Serialize, Deserialize, FieldsSchema)]
pub struct Cancel {}

/// [`Service::extend`].
#[derive(Debug, Serialize, Deserialize, FieldsSchema)]
pub struct Extend {}

/// [`Service::override_reading`].
#[derive(Debug, Serialize, Deserialize, FieldsSchema)]
pub struct Override {
    /// The commit. Default: each commit of the running edit.
    #[serde(default)]
    pub commit: Option<fair_project::Rev>,
    /// The reading.
    pub reading: fair_project::Given<fair_project::NamedLine>,
}

/// [`Service::commit`].
#[derive(Clone, Debug, Serialize, Deserialize, FieldsSchema)]
pub struct Commit {
    /// What the edit means. Default: it names the files.
    #[serde(default)]
    pub message: Option<fair_project::CommitMessage>,
    /// Local files to commit, as repository paths of files or folders. Default: every one that differs.
    #[serde(default)]
    pub paths: Vec<NamedPath>,
}

/// [`Service::review`].
#[derive(Debug, Serialize, Deserialize, FieldsSchema)]
pub struct Review {
    /// What the review reads: rev, diff or reviewer.
    pub of: ReviewOf,
}

/// [`Service::pause`].
#[derive(Debug, Serialize, Deserialize, FieldsSchema)]
pub struct Pause {}

/// [`Service::resume`].
#[derive(Debug, Serialize, Deserialize, FieldsSchema)]
pub struct Resume {}

/// [`Service::finish`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, FieldsSchema)]
pub struct Finish {
    /// Tooled mode only: merge (the default) or drop the job's design.
    #[serde(default)]
    pub design: fair_project::DesignAtFinish,
}

/// [`Service::step`].
#[derive(Debug, Serialize, Deserialize, FieldsSchema)]
pub struct Step {}

/// [`Service::poll`].
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, FieldsSchema)]
pub struct Poll {
    /// Return events after this id, such as e12. Default: every event.
    #[serde(default)]
    pub since: Option<EventId>,
    /// Seconds to wait for open slots, notices, or state changes (clamped to 60). Default: 0.
    #[serde(default)]
    pub wait_secs: Option<u64>,
}

/// [`Service::bind`].
#[derive(Clone, Debug, Serialize, Deserialize, FieldsSchema)]
pub struct Bind {
    /// The open slot to bind, such as s0, reader1, or review1.
    pub slot: SlotId,
    /// Optional worker session id to bind; when omitted, the host mints one.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub worker: Option<fair_agent::SessionId>,
    /// Return the full initial brief inline instead of having the worker call `brief` first. Default: false.
    #[serde(default)]
    pub include_brief: bool,
}

/// [`Service::unbind`].
#[derive(Clone, Debug, Serialize, Deserialize, FieldsSchema)]
pub struct Unbind {
    /// The bound worker session id to unbind.
    #[schemars(with = "String")]
    pub worker: fair_agent::SessionId,
    /// Save uncommitted worktree edits so the next worker on this slot resumes from them.
    #[serde(default)]
    pub keep_edits: bool,
    /// Why the worker was unbound.
    #[serde(default)]
    pub reason: Option<fair_base::SentWords>,
}

/// [`Service::roles`]: the roles the host gives the caller, plumbing fair-mcp asks.
#[derive(Debug, Serialize, Deserialize, FieldsSchema)]
pub struct Tools {}

/// [`Service::brief`].
#[derive(Debug, Serialize, Deserialize, FieldsSchema)]
pub struct Brief {}

/// [`Service::check`]: the owner's check call directly.
pub type Check = fair_run::CheckCall;

/// [`Service::submit`]: the workspace handed back with what the worker states beside it.
#[derive(Clone, Debug, Default, Serialize, Deserialize, FieldsSchema)]
#[serde(deny_unknown_fields)]
pub struct Submit {
    /// What changed. Use the ties tool for relationships before submitting.
    pub summary: fair_base::SentWords,
    /// Only when finishing a person's edit.
    #[serde(default)]
    pub departures: fair_project::Departures,
}

/// A task's incremental tie edits and current inventory.
pub type Ties = fair_carry::toolbox::Ties;

/// [`Service::reading`].
#[derive(Debug, Serialize, Deserialize, FieldsSchema)]
#[serde(transparent)]
pub struct Reading {
    /// What the reader says of the edit.
    pub given: fair_project::Given<fair_project::NamedLine>,
}

/// [`Service::ask`].
#[derive(Debug, Serialize, Deserialize, FieldsSchema)]
pub struct Ask {
    /// The question, with the options your own task can carry out.
    pub question: fair_base::SentWords,
}

/// [`Service::finding`].
#[derive(Debug, Serialize, Deserialize, FieldsSchema)]
#[serde(transparent)]
pub struct Finding {
    /// What it reports.
    pub report: fair_project::Report<fair_carry::RowId>,
}

/// [`Service::reviewed`].
#[derive(Debug, Serialize, Deserialize, FieldsSchema)]
#[serde(transparent)]
pub struct Reviewed {
    /// What the review found.
    pub end: ReviewEnd,
}

/// [`Service::design`].
#[derive(Debug, Serialize, Deserialize, FieldsSchema)]
#[serde(transparent)]
pub struct Design {
    /// The design tool's call, as its worker stated it.
    pub call: fair_project::ToolCall,
}

/// [`Service::turn_ends`]: the caller's turn ends, as its runtime's hook reports.
#[derive(Debug, Serialize, Deserialize, FieldsSchema)]
pub struct TurnEnds {}

/// [`Service::hand_in_refused`]: a hand-in call the caller's server answered with no host, as its arguments did not read.
#[derive(Debug, Serialize, Deserialize, FieldsSchema)]
pub struct HandInRefused {
    /// The way of handing back whose call it is.
    #[schemars(with = "String")]
    pub returns: crate::Returns,
    /// What the session was answered with.
    #[schemars(with = "String")]
    pub why: Error,
}

/// The jobs in reach, which the plugin's server answers.
#[derive(Debug, Serialize, Deserialize, FieldsSchema)]
pub struct Jobs {}

/// Start or join a job's host in this session, which the plugin's server answers.
#[derive(Clone, Debug, Serialize, Deserialize, FieldsSchema)]
pub struct Start {
    /// How the host runs its tasks. Omit to use a configured orchestrator, or background when none is configured.
    #[serde(default)]
    pub mode: Option<HostMode>,
    /// The deliverables the host works on, each word a kind (`code`, `workspace`, `page`, `design`, `verify`), the design folder whose `via` line declares one (`hosting/layers/code`) or the path of its named value (`docs.oncall_page`). Omit to work on all, or on those the job already has.
    #[serde(default)]
    #[schemars(with = "Option<Vec<String>>")]
    pub deliverables: Option<crate::Active>,
}

/// The roles of a session that drives or supervises a job.
const JOB: Roles = Roles::of(&[Role::Drives, Role::Supervises]);
/// The roles of a session that hands back a result.
const RESULT: Role = Role::Works(crate::Returns::Result);
/// The roles of the reader.
const READ: Role = Role::Works(crate::Returns::Read);
/// The roles of a reviewer.
const REVIEW: Role = Role::Works(crate::Returns::Review);

/// Raw form of [`RunCarry`] read off JSON before [`ScopedRun::try_from`] checks its scope.
#[derive(Deserialize)]
struct RunCarryRead {
    #[serde(flatten)]
    ask: crate::statements::RunRead,
}

fn read_run<R: CallReader>(reader: R) -> Result<(RunCarry, R::Carry), Error> {
    let (read, carry) = reader
        .read::<RunCarryRead>()
        .map_err(|fault| Error::misnamed(&fault))?;
    Ok((
        RunCarry {
            ask: ScopedRun::try_from(read.ask)?,
        },
        carry,
    ))
}

/// Raw form of [`Review`] read off JSON before [`ReviewOf::try_from`] checks `rev` vs `diff`.
#[derive(Deserialize)]
struct ReviewRead {
    of: crate::statements::ReviewOfRead,
}

fn read_review<R: CallReader>(reader: R) -> Result<(Review, R::Carry), Error> {
    let (read, carry) = reader
        .read::<ReviewRead>()
        .map_err(|fault| Error::misnamed(&fault))?;
    Ok((
        Review {
            of: ReviewOf::try_from(read.of)?,
        },
        carry,
    ))
}

/// Raw form of [`Decide`] read off JSON before [`Why::try_from`] checks `why`.
#[derive(Deserialize)]
struct DecideRead {
    decides: Decides,
    why: String,
    #[serde(default)]
    reverses: Option<EventId>,
}

fn read_decide<R: CallReader>(reader: R) -> Result<(Decide, R::Carry), Error> {
    let (read, carry) = reader
        .read::<DecideRead>()
        .map_err(|fault| Error::misnamed(&fault))?;
    Ok((
        Decide {
            decides: read.decides,
            why: Why::try_from(read.why)?,
            reverses: read.reverses,
        },
        carry,
    ))
}

/// The one listing of the calls: each call's name, its roles and its reply, and for a call the host answers the method that answers it. It makes each call [`Crosses`] and a [`Call`], each answered call [`HostCall`] and a line of [`Request`] tagged by the same name, and writes [`each_call`] over every row, so no call is listed twice.
macro_rules! calls {
    (
        $d:tt
        answered {
            $($call:ident: $name:literal, $roles:expr, $reply:ty, $(long $long:literal,)? $(worker $worker:literal,)? $(read $reader:ident,)? |$service:ident, $caller:ident, $this:ident| $answer:expr;)*
        }
        served {
            $($served:ident: $served_name:literal, $served_roles:expr, $served_reply:ty $(, routed $routed:literal)?;)*
        }
    ) => {
        /// Invokes `$mac!` with every call type in the protocol's one listing, served calls first, then host-answered calls.
        #[macro_export]
        macro_rules! for_each_call {
            ($d mac:path) => {
                $d mac!($($crate::calls::$served,)* $($crate::calls::$call,)*);
            };
        }

        $(
            impl crate::seal::Sealed for $call {}
            impl Crosses for $call {}
            impl seal::Sealed for $call {}

            impl Call for $call {
                const NAME: &'static str = $name;
                const TOOL: &'static dyn fair_agent::McpTool = &ToolWord($name);
                const ROLES: Roles = $roles;
                $(const LONG_RESULT: bool = $long;)?
                $(const WORKER_SCOPED: bool = $worker;)?
                type Reply = $reply;
                $(
                    fn read_from<R: CallReader>(reader: R) -> Result<(Self, R::Carry), Error> {
                        $reader(reader)
                    }
                )?
            }

            impl HostCall for $call {
                fn run(self, $service: &dyn Service, $caller: &Caller) -> $reply {
                    let $this = self;
                    let _ = &$caller;
                    $answer
                }

                fn answer(self, host: &Connection) -> Result<Answered, Error> {
                    self.on(host).into_reply().map(Answered::$call)
                }
            }

            impl From<$call> for Request {
                fn from(call: $call) -> Request {
                    Request::$call(call)
                }
            }
        )*

        $(
            impl crate::seal::Sealed for $served {}
            impl Crosses for $served {}
            impl seal::Sealed for $served {}

            impl Call for $served {
                const NAME: &'static str = $served_name;
                const TOOL: &'static dyn fair_agent::McpTool = &ToolWord($served_name);
                const ROLES: Roles = $served_roles;
                $(const ROUTED: bool = $routed;)?
                type Reply = $served_reply;
            }

            impl From<$served> for Served {
                fn from(call: $served) -> Served {
                    Served::$served(call)
                }
            }

            impl ServedCall for $served {}
        )*

        /// One line on the host socket: a call the host answers, tagged by the call's own name, or a feed to stream.
        #[derive(Debug, Serialize, Deserialize)]
        #[serde(tag = "call")]
        pub enum Request {
            /// The caller's feed.
            #[serde(rename = "feed")]
            Feed,
            $(
                #[doc = concat!("`", $name, "`.")]
                #[serde(rename = $name)]
                $call($call),
            )*
        }

        /// The typed reply of any call the host answers, generated from the one listing alongside [`Request`].
        #[derive(Debug)]
        pub enum Answered {
            $(
                #[doc = concat!("Reply of `", $name, "`.")]
                $call(<$reply as Replies>::Value),
            )*
        }

        /// A call the plugin's server answers itself, generated from the one listing alongside [`Request`].
        #[derive(Debug)]
        pub enum Served {
            $(
                #[doc = concat!("`", $served_name, "`.")]
                $served($served),
            )*
        }

        /// Hands each call to `each`, in the listing's order: each the plugin's server answers as served, then each the host answers as answered.
        pub fn each_call(each: &mut impl EachCall) {
            $(each.served::<$served>();)*
            $(each.answered::<$call>();)*
        }

        /// The request a line read off the socket names, answered on `service` for `caller`; the feed is a stream, which no call answers.
        pub(crate) fn dispatch(
            request: Request,
            service: &dyn Service,
            caller: &Caller,
        ) -> crate::socket::ReplyLine {
            match request {
                Request::Feed => crate::socket::ReplyLine::of::<()>(Err(
                    crate::CallRefused::Stream.into(),
                )),
                $(Request::$call(call) => {
                    crate::socket::ReplyLine::of(call.run(service, caller).into_reply())
                })*
            }
        }
    };
}

calls! {
    $
    answered {
    Holds: "holds", Roles::NONE, Reached<bool>, |service, caller, this| { let Holds {} = this; Reached::Answered(service.holds(caller)) };
    Status: "status", JOB, Reached<HostStatus>, |service, caller, this| Reached::Answered(service.status(this));
    Events: "events", JOB, Reached<Vec<Event>>, |service, caller, this| Reached::Answered(service.events(this));
    Show: "show", JOB, Result<Details, Error>, |service, caller, this| service.show(this);
    Answer: "answer", JOB, Result<(), Error>, |service, caller, this| service.answer(caller, this);
    Decide: "decide", JOB, Result<(), Error>, read read_decide, |service, caller, this| service.decide(caller, this);
    RunCarry: "run", JOB, Result<Ran, Error>, read read_run, |service, caller, this| service.run(caller, this);
    Undo: "undo", JOB, Result<(), Error>, |service, caller, this| service.undo(this);
    Cancel: "cancel", JOB, Result<Vec<fair_carry::Said>, Error>, |service, caller, this| service.cancel(this);
    Extend: "extend", JOB, Result<Vec<fair_carry::Said>, Error>, |service, caller, this| service.extend(this);
    Override: "override", JOB, Result<Vec<fair_carry::Said>, Error>, |service, caller, this| service.override_reading(this);
    Commit: "commit", JOB, Result<fair_project::OnLine, Error>, |service, caller, this| service.commit(this);
    Review: "review", JOB, Result<ReviewReply, Error>, read read_review, |service, caller, this| service.review(this);
    Pause: "pause", JOB, Reached<()>, |service, caller, this| { service.pause(this); Reached::Answered(()) };
    Resume: "resume", JOB, Reached<()>, |service, caller, this| { service.resume(this); Reached::Answered(()) };
    Finish: "finish", JOB, Result<Finished, Error>, |service, caller, this| service.finish(this);
    Step: "step", Roles::of(&[Role::Serves]), Result<StepReply, Error>, |service, caller, this| service.step(this);
    Poll: "poll", Roles::of(&[Role::Orchestrates]), Result<PollReply, Error>, |service, caller, this| service.poll(this);
    Bind: "bind", Roles::of(&[Role::Orchestrates]), Result<BoundReply, Error>, long true, |service, caller, this| service.bind(this);
    Unbind: "unbind", Roles::of(&[Role::Orchestrates]), Result<(), Error>, |service, caller, this| service.unbind(this);
    Tools: "tools", Roles::NONE, Result<Vec<Role>, Error>, |service, caller, this| service.roles(caller, this);
    Brief: "brief", Roles::of(&[RESULT, READ, REVIEW, Role::Orchestrates]), Result<views::Brief, Error>, long true, worker true, |service, caller, this| service.brief(caller, this);
    Check: "check", Roles::of(&[RESULT, Role::Serves, Role::Drives, Role::Supervises, Role::Orchestrates]), Result<CheckReply, Error>, worker true, |service, caller, this| service.check(caller, this);
    Ties: "ties", Roles::of(&[RESULT, Role::Serves, Role::Orchestrates]), Result<String, Error>, long true, worker true, |service, caller, this| service.ties(caller, this);
    Submit: "submit", Roles::of(&[RESULT, Role::Serves, Role::Orchestrates]), Result<fair_carry::HandBack, Error>, worker true, |service, caller, this| service.submit(caller, this);
    Reading: "reading", Roles::of(&[READ, Role::Serves, Role::Orchestrates]), Result<fair_carry::HandBack, Error>, worker true, |service, caller, this| service.reading(caller, this);
    Ask: "ask", Roles::of(&[RESULT, Role::Orchestrates]), Result<EventId, Error>, worker true, |service, caller, this| service.ask(caller, this);
    Finding: "finding", Roles::of(&[RESULT, REVIEW, Role::Serves, Role::Orchestrates]), Result<Option<fair_carry::FindingNumber>, Error>, worker true, |service, caller, this| service.finding(caller, this);
    Reviewed: "reviewed", Roles::of(&[REVIEW, Role::Orchestrates]), Result<(), Error>, worker true, |service, caller, this| service.reviewed(caller, this);
    Design: "design", Roles::of(&[RESULT, READ, Role::Serves, Role::Orchestrates]), Result<fair_lang::FindingWords, Error>, worker true, |service, caller, this| service.design(caller, this);
    TurnEnds: "turn_ends", Roles::NONE, Reached<Option<Told>>, |service, caller, this| Reached::Answered(service.turn_ends(caller, this));
    HandInRefused: "hand_in_refused", Roles::NONE, Reached<()>, |service, caller, this| { service.hand_in_refused(caller, this); Reached::Answered(()) };
    }
    served {
    Jobs: "jobs", JOB, Result<JobsInReach, Error>, routed false;
    Start: "start", JOB, Result<(), Error>;
    }
}

/// What takes each call of the listing in turn: a server's tool list keeps those whose roles admit one of a session's roles, and its reader picks a call by its name and makes it on its host.
pub trait EachCall {
    /// Takes the call `C`, which a host answers.
    fn answered<C: HostCall + 'static>(&mut self);
    /// Takes the call `C`, which the plugin's server answers itself.
    fn served<C: ServedCall + 'static>(&mut self);
}
