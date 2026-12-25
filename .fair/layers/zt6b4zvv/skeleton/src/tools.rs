//! MCP's framing of the tools a session calls: a session's tool list, the
//! calls of the protocol's one listing whose roles admit one of the
//! session's, each with the input schema of the type its arguments read
//! into; a tool call, which picks its call type by name and reads its
//! arguments straight into it; and a tool's result with its `isError` flag.
//! A person's tool takes the job it acts on beside its own arguments, which
//! the plugin reads to route it.

use std::fmt;
use std::num::NonZeroU64;
use std::path::PathBuf;

use fair_agent::SessionId;
use fair_base::{CrateWords, JobHash};
use fair_form::{Fault, Format as _, Json};
use fair_protocol::Role;
use fair_protocol::calls::{
    self, Call, CallReader, Connection, EachCall, HostCall, Served, ServedCall,
};
use schemars::JsonSchema;
use schemars::generate::SchemaSettings;
use schemars::transform::{RecursiveTransform, Transform as _};
use serde::{Deserialize, Serialize};

use crate::Error;
use crate::words::{self, Renders, ServerTold, rendered};

/// One tool result of any session, worker's or person's, in the plugin's words.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Outcome {
    text: String,
    is_error: bool,
}

impl Outcome {
    /// What the host answered, as rendered.
    pub(crate) fn answered(text: String) -> Outcome {
        todo!()
    }

    /// What the plugin tells a session of `role`.
    pub(crate) fn said(told: &impl Renders, role: Role) -> Outcome {
        todo!()
    }

    /// Why a call of a session of `role` was not made, or failed.
    pub(crate) fn refused(told: &impl Renders, role: Role) -> Outcome {
        todo!()
    }

    /// A call the plugin could not make: the host's refusal, or the plugin's own words of what failed under it.
    pub(crate) fn broke(error: &Error, role: Role) -> Outcome {
        todo!()
    }

    /// The MCP tool result.
    pub(crate) fn result(&self) -> ToolResult<'_> {
        todo!()
    }
}

/// A tool's result as MCP writes it: one text, and whether it is an error.
#[derive(Serialize)]
pub(crate) struct ToolResult<'a> {
    content: [TextContent<'a>; 1],
    #[serde(rename = "isError")]
    is_error: bool,
}

/// A text of a tool's result.
#[derive(Serialize)]
struct TextContent<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    text: &'a str,
}

/// One tool's MCP definition, as `tools/list` writes it.
#[derive(Serialize)]
pub(crate) struct Definition {
    name: &'static str,
    description: String,
    #[serde(rename = "inputSchema")]
    input_schema: schemars::Schema,
    #[serde(rename = "_meta", skip_serializing_if = "Option::is_none")]
    meta: Option<LongResult>,
}

/// The runtime's metadata on the listing of a tool whose result runs long.
#[derive(Serialize)]
struct LongResult {
    #[serde(rename = "anthropic/maxResultSizeChars")]
    chars: NonZeroU64,
}

/// Whether a session of `role` routes its calls by the job each names, as a person's tools do, where a worker's go to its own job's host.
pub(crate) fn routes(role: Role) -> bool {
    todo!()
}

/// The first role of `roles` that may call `C`, preferring [`Role::Orchestrates`] for worker-scoped calls when present.
fn admitting<C: Call>(roles: &[Role]) -> Option<Role> {
    todo!()
}

/// The tool-list writer: each call the session's roles admit, its input schema rendered from the type its arguments read into. The one place a schema exists.
struct ToolList<'l> {
    roles: &'l [Role],
    arms_feed: &'l CrateWords,
    /// The longest result the runtime keeps inline, which the brief's listing asks for.
    inline_result_chars: Option<NonZeroU64>,
    tools: Vec<Definition>,
}

impl ToolList<'_> {
    /// Lists the call `C` when one of the session's roles admits it.
    fn list<C: words::Describe>(&mut self) {
        todo!()
    }
}

/// The tool list of a session of `roles`: each call of the listing one of them may make, in the listing's order, with the inline limit on the brief's listing. `arms_feed` is how a person's session arms its feed, which `start` says.
pub(crate) fn list(
    roles: &[Role],
    arms_feed: &CrateWords,
    inline_result_chars: Option<NonZeroU64>,
) -> Vec<Definition> {
    let mut list = ToolList {
        roles,
        arms_feed,
        inline_result_chars,
        tools: Vec::new(),
    };
    macro_rules! list_all {
        ($($call:ty,)*) => {
            $(list.list::<$call>();)*
        };
    }
    fair_protocol::for_each_call!(list_all);
    list.tools
}

/// The input schema of a tool that takes `A`: each field inline, its doc comment as one line, and no field beyond its own.
fn input_schema<A: JsonSchema>() -> schemars::Schema {
    todo!()
}

/// A root of several shapes as one object, since a runtime refuses a tool list whose input schema is no object at its top: the field every shape fixes to a constant becomes the choice among them, each choice with its shape's description and the fields it takes beside the root's own; every shape's fields become the root's own, a field the shapes state differently as any of its forms; and only what every shape needs is required. A root with no such field stays as it is.
fn one_object(root: &mut schemars::Schema) {
    todo!()
}

/// The shapes `schema` takes, each a plain object: its own, or one per shape it is any of, each with the fields and needs of `schema` itself.
fn spread(mut schema: schemars::Schema, shapes: &mut Vec<schemars::Schema>) {
    todo!()
}

/// The names of the fields `schema` states.
fn field_names(schema: &schemars::Schema) -> Vec<String> {
    todo!()
}

/// The form `schema` states of its field `name`.
fn field(schema: &schemars::Schema, name: &str) -> Option<schemars::Schema> {
    todo!()
}

/// The fields `schema` requires.
fn required_of(schema: &schemars::Schema) -> Vec<String> {
    todo!()
}

/// A description's wrapped doc lines as one line, its paragraphs kept apart.
fn one_line(schema: &mut schemars::Schema) {
    todo!()
}

/// A person's tool's arguments, with the job it acts on, which every such tool takes beside its own; a worker's call holds none.
#[derive(Debug, Deserialize, fair_base::FieldsSchema)]
#[serde(bound(deserialize = "A: Deserialize<'de>"))]
pub(crate) struct OnJob<A> {
    /// The tool's own arguments.
    #[serde(flatten, deserialize_with = "tool_arguments")]
    #[schemars(with = "A")]
    pub(crate) args: A,
    /// The job: its checkout's path, or the job hash that the list of jobs and the feed name.
    /// Default: the one job this session holds, or to start a job, this session's checkout.
    #[serde(default)]
    pub(crate) job: Option<JobRef>,
}

/// A worker tool's arguments when invoked through an external orchestrator's shared MCP server,
/// carrying optional `worker` and `job` routing targets beside the tool's own arguments.
#[derive(Debug, Deserialize, fair_base::FieldsSchema)]
#[serde(bound(deserialize = "A: Deserialize<'de>"))]
pub(crate) struct OnWorkerJob<A> {
    /// The tool's own arguments.
    #[serde(flatten, deserialize_with = "tool_arguments")]
    #[schemars(with = "A")]
    pub(crate) args: A,
    /// The bound worker session id to act as (from `bind` or `poll`). Optional when one worker is active.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub(crate) worker: Option<SessionId>,
    /// The job: its checkout's path, or the job hash that the list of jobs and the feed name.
    /// Default: the one job this session holds.
    #[serde(default)]
    pub(crate) job: Option<JobRef>,
}

/// Routing targets carried beside a decoded MCP tool call.
#[derive(Clone, Debug, Default)]
pub(crate) struct CallTarget {
    /// The target job, if named.
    pub(crate) job: Option<JobRef>,
    /// The target bound worker session id, if named.
    pub(crate) worker: Option<SessionId>,
    /// Whether this call is a worker-scoped call dispatched through an external orchestrator.
    pub(crate) worker_scoped: bool,
}

/// Pass every field left after routing to the call's own reader. Serde's
/// flattened struct reader otherwise filters out unknown fields before even
/// a strict tool can reject them.
fn tool_arguments<'de, A: Deserialize<'de>, D: serde::Deserializer<'de>>(
    reader: D,
) -> Result<A, D::Error> {
    todo!()
}

/// The job a person's tool names: by the hash the list of jobs and the feed name it by, or by a path in its checkout. A word that reads as a job hash names a hash.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, fair_base::TextSchema)]
#[serde(from = "String")]
pub(crate) enum JobRef {
    /// The job's hash.
    Hash(JobHash),
    /// A path in the job's checkout, relative to the session's directory or whole.
    Path(PathBuf),
}

impl From<String> for JobRef {
    fn from(word: String) -> JobRef {
        todo!()
    }
}

impl fmt::Display for JobRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

/// One tool call as MCP's `tools/call` names it: the tool's name, and the line that holds its arguments, which read straight into the call's type once the name picks it.
pub(crate) struct Called {
    name: String,
    line: Vec<u8>,
}

/// A `tools/call` line, its arguments read into `A`.
#[derive(Deserialize)]
struct CallLine<A> {
    params: CallParams<A>,
}

/// A `tools/call`'s parameters, its arguments read into `A`; a call with no arguments gives none.
#[derive(Deserialize)]
struct CallParams<A> {
    arguments: Option<A>,
}

/// Reads a call's wire form from an MCP `tools/call` line, carrying any routed `job` and `worker` targets beside it.
struct CallArguments<'a> {
    called: &'a Called,
    routed: bool,
    worker_scoped: bool,
}

impl CallReader for CallArguments<'_> {
    type Carry = CallTarget;

    fn read<A: serde::de::DeserializeOwned>(self) -> Result<(A, CallTarget), Fault> {
        todo!()
    }
}

impl Called {
    /// The call of the tool `name` that the request line `line` holds.
    pub(crate) fn new(name: String, line: Vec<u8>) -> Called {
        todo!()
    }

    /// The tool's name, as the caller gave it.
    pub(crate) fn name(&self) -> &str {
        todo!()
    }

    /// The call `C` with the role of `roles` that may make it, when the call names `C` and one of `roles` admits it, its arguments read into it, with any routing target.
    pub(crate) fn read_as<C: Call>(
        &self,
        roles: &[Role],
    ) -> Option<Result<(Role, C, CallTarget), fair_protocol::Error>> {
        todo!()
    }

    /// The arguments, read into `A`; none read as an empty object.
    fn arguments<A: serde::de::DeserializeOwned>(&self) -> Result<A, Fault> {
        todo!()
    }
}

/// What became of a tool call the protocol's listing picked by name.
pub(crate) enum Dispatched {
    /// No tool of the session has the name.
    Unknown,
    /// The arguments do not read as the tool's, or failed the call's own rules.
    Unread(fair_protocol::Error),
    /// Handled directly by the plugin's server, or no host takes the call.
    Outcome(Outcome),
    /// The host's reply, or its refusal, for the session's role that made it.
    Ran(Role, Result<String, fair_protocol::Error>),
}

impl Dispatched {
    /// The tool's result.
    pub(crate) fn outcome(self, called: &Called, role: Role) -> Outcome {
        todo!()
    }
}

/// The host a call goes to, by the routing target a tool names, or the plugin's answer when none takes it.
pub(crate) type HostOf<'h> = dyn FnMut(&CallTarget) -> Result<Connection, Outcome> + 'h;

/// Handles a call the plugin's server answers itself (`jobs`, `start`).
pub(crate) type ServedBy<'s> = dyn FnMut(Role, Served, Option<&JobRef>) -> Outcome + 's;

/// The reader of a tool call: the one call of the listing the name picks, read and made on the host `host` gives or answered by `served`.
struct Dispatch<'d, 'h, 's> {
    called: &'d Called,
    roles: &'d [Role],
    host: &'d mut HostOf<'h>,
    served: &'d mut ServedBy<'s>,
    dispatched: Option<Dispatched>,
}

impl EachCall for Dispatch<'_, '_, '_> {
    fn served<C: ServedCall + 'static>(&mut self) {
        todo!()
    }

    fn answered<C: HostCall + 'static>(&mut self) {
        todo!()
    }
}

/// Picks the call `called` names among those `roles` admit, reads its arguments, and answers it through `served` or makes it on the host `host` gives.
pub(crate) fn dispatch(
    called: &Called,
    roles: &[Role],
    host: &mut HostOf<'_>,
    served: &mut ServedBy<'_>,
) -> Dispatched {
    todo!()
}

/// Makes `call` on `host` and renders its reply for a session of `role`.
fn run<C: HostCall>(
    call: C,
    host: &Connection,
    role: Role,
) -> Result<String, fair_protocol::Error> {
    todo!()
}
