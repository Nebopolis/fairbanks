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
use fair_protocol::calls::{
    self, Call, CallReader, Connection, EachCall, HostCall, Served, ServedCall,
};
use fair_protocol::{HOLDS_WAIT, Returns, Role};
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
        Outcome {
            text,
            is_error: false,
        }
    }

    /// What the plugin tells a session of `role`.
    pub(crate) fn said(told: &impl Renders, role: Role) -> Outcome {
        Outcome::answered(rendered(told, role))
    }

    /// Why a call of a session of `role` was not made, or failed.
    pub(crate) fn refused(told: &impl Renders, role: Role) -> Outcome {
        Outcome {
            text: rendered(told, role),
            is_error: true,
        }
    }

    /// A call the plugin could not make: the host's refusal, or the plugin's own words of what failed under it.
    pub(crate) fn broke(error: &Error, role: Role) -> Outcome {
        match error {
            Error::Host(error) => Outcome::refused(error, role),
            other => Outcome {
                text: other.to_string(),
                is_error: true,
            },
        }
    }

    /// The MCP tool result.
    pub(crate) fn result(&self) -> ToolResult<'_> {
        ToolResult {
            content: [TextContent {
                kind: "text",
                text: &self.text,
            }],
            is_error: self.is_error,
        }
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
    !role.is_worker()
}

/// The first role of `roles` that may call `C`, preferring [`Role::Orchestrates`] for worker-scoped calls when present.
fn admitting<C: Call>(roles: &[Role]) -> Option<Role> {
    if C::WORKER_SCOPED && roles.contains(&Role::Orchestrates) {
        return Some(Role::Orchestrates);
    }
    (roles.iter().copied()).find(|role| C::ROLES.admit(std::slice::from_ref(role)))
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
        let Some(role) = admitting::<C>(self.roles) else {
            return;
        };
        let worker_scoped = C::WORKER_SCOPED && role.orchestrates();
        let input_schema = if worker_scoped {
            input_schema::<OnWorkerJob<C>>()
        } else if routes(role) && C::ROUTED {
            input_schema::<OnJob<C>>()
        } else {
            input_schema::<C>()
        };
        let meta = (self.inline_result_chars)
            .filter(|_| C::LONG_RESULT)
            .map(|chars| LongResult { chars });
        let mut description = String::new();
        C::describe(role, self.arms_feed, &mut description);
        self.tools.push(Definition {
            name: C::NAME,
            description,
            input_schema,
            meta,
        });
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
    let mut generator = SchemaSettings::draft2020_12()
        .with(|settings| {
            settings.inline_subschemas = true;
            settings.meta_schema = None;
        })
        .into_generator();
    let mut schema = A::json_schema(&mut generator);
    RecursiveTransform(one_line).transform(&mut schema);
    let definitions = generator.take_definitions(true);
    schema.remove("title");
    schema.remove("description");
    one_object(&mut schema);
    // A field of one of several shapes is no field of the root's own.
    if schema.get("anyOf").is_none() && schema.get("oneOf").is_none() {
        schema.insert("additionalProperties".to_owned(), false.into());
    }
    if !definitions.is_empty() {
        schema.insert("$defs".to_owned(), definitions.into());
    }
    schema
}

/// A root of several shapes as one object, since a runtime refuses a tool list whose input schema is no object at its top: the field every shape fixes to a constant becomes the choice among them, each choice with its shape's description and the fields it takes beside the root's own; every shape's fields become the root's own, a field the shapes state differently as any of its forms; and only what every shape needs is required. A root with no such field stays as it is.
fn one_object(root: &mut schemars::Schema) {
    let own = field_names(root);
    let mut shapes = Vec::new();
    spread(root.clone(), &mut shapes);
    let Some(first) = shapes.first().filter(|_| shapes.len() > 1) else {
        return;
    };
    let choice = (field_names(first).into_iter()).find(|name| {
        (shapes.iter()).all(|shape| field(shape, name).is_some_and(|f| f.get("const").is_some()))
    });
    let Some(choice) = choice else {
        return;
    };
    let mut fields: Vec<(String, Vec<schemars::Schema>)> = Vec::new();
    let mut choices = Vec::new();
    for shape in &shapes {
        let required = required_of(shape);
        let mut takes = Vec::new();
        for name in field_names(shape) {
            let Some(form) = field(shape, &name) else {
                continue;
            };
            if name == choice {
                continue;
            }
            if !own.contains(&name) {
                takes.push(if required.contains(&name) {
                    name.clone()
                } else {
                    format!("{name} (optional)")
                });
            }
            match fields.iter_mut().find(|(known, _)| *known == name) {
                Some((_, forms)) if forms.contains(&form) => {}
                Some((_, forms)) => forms.push(form),
                None => fields.push((name, vec![form])),
            }
        }
        let Some(mut picked) = field(shape, &choice) else {
            continue;
        };
        let said = (shape.get("description").and_then(|text| text.as_str())).unwrap_or_default();
        let described = if takes.is_empty() {
            said.to_owned()
        } else {
            format!("{said} Fields: {}.", takes.join(", "))
                .trim_start()
                .to_owned()
        };
        picked.insert("description".to_owned(), described.into());
        choices.push(picked.to_value());
    }
    let required: Vec<String> = (required_of(first).into_iter())
        .filter(|name| (shapes.iter()).all(|shape| required_of(shape).contains(name)))
        .collect();
    let mut properties = serde_json::Map::new();
    let mut picks = serde_json::Map::new();
    picks.insert("type".to_owned(), "string".into());
    picks.insert("anyOf".to_owned(), choices.into());
    properties.insert(choice, picks.into());
    for (name, forms) in fields {
        let form = match <[schemars::Schema; 1]>::try_from(forms) {
            Ok([form]) => form.to_value(),
            Err(forms) => {
                let mut any = serde_json::Map::new();
                let forms: Vec<_> = forms.into_iter().map(schemars::Schema::to_value).collect();
                any.insert("anyOf".to_owned(), forms.into());
                any.into()
            }
        };
        properties.insert(name, form);
    }
    for combined in ["anyOf", "oneOf"] {
        root.remove(combined);
    }
    root.insert("type".to_owned(), "object".into());
    root.insert("properties".to_owned(), properties.into());
    root.insert("required".to_owned(), required.into());
}

/// The shapes `schema` takes, each a plain object: its own, or one per shape it is any of, each with the fields and needs of `schema` itself.
fn spread(mut schema: schemars::Schema, shapes: &mut Vec<schemars::Schema>) {
    let combined = ["anyOf", "oneOf"].map(|key| schema.remove(key));
    let subs: Vec<schemars::Schema> = (combined.into_iter().flatten())
        .flat_map(|list| list.as_array().cloned().unwrap_or_default())
        .filter_map(|sub| schemars::Schema::try_from(sub).ok())
        .collect();
    if subs.is_empty() {
        shapes.push(schema);
        return;
    }
    for mut sub in subs {
        for name in field_names(&schema) {
            if field(&sub, &name).is_none()
                && let Some(form) = field(&schema, &name)
            {
                let properties = sub
                    .ensure_object()
                    .entry("properties")
                    .or_insert_with(|| serde_json::Map::new().into());
                if let Some(properties) = properties.as_object_mut() {
                    properties.insert(name, form.to_value());
                }
            }
        }
        let mut required = required_of(&sub);
        required.extend(required_of(&schema));
        if !required.is_empty() {
            sub.insert("required".to_owned(), required.into());
        }
        spread(sub, shapes);
    }
}

/// The names of the fields `schema` states.
fn field_names(schema: &schemars::Schema) -> Vec<String> {
    (schema
        .get("properties")
        .and_then(|fields| fields.as_object()))
    .map_or_else(Vec::new, |fields| fields.keys().cloned().collect())
}

/// The form `schema` states of its field `name`.
fn field(schema: &schemars::Schema, name: &str) -> Option<schemars::Schema> {
    let form = schema.get("properties")?.get(name)?.clone();
    schemars::Schema::try_from(form).ok()
}

/// The fields `schema` requires.
fn required_of(schema: &schemars::Schema) -> Vec<String> {
    (schema.get("required").and_then(|names| names.as_array())).map_or_else(Vec::new, |names| {
        (names.iter())
            .filter_map(|name| name.as_str().map(str::to_owned))
            .collect()
    })
}

/// A description's wrapped doc lines as one line, its paragraphs kept apart.
fn one_line(schema: &mut schemars::Schema) {
    let joined = (schema.get("description").and_then(|text| text.as_str())).map(|text| {
        (text.split("\n\n"))
            .map(|paragraph| paragraph.replace('\n', " "))
            .collect::<Vec<_>>()
            .join("\n\n")
    });
    if let Some(joined) = joined {
        schema.insert("description".to_owned(), joined.into());
    }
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

/// The routing targets of a tool call, read apart from the tool's own arguments.
#[derive(Deserialize)]
struct Routing {
    worker: Option<SessionId>,
    job: Option<JobRef>,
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
    use serde::de::{MapAccess, Visitor, value::MapAccessDeserializer};
    struct Arguments<A>(std::marker::PhantomData<A>);
    impl<'de, A: Deserialize<'de>> Visitor<'de> for Arguments<A> {
        type Value = A;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("tool arguments")
        }

        fn visit_map<M: MapAccess<'de>>(self, fields: M) -> Result<A, M::Error> {
            A::deserialize(MapAccessDeserializer::new(fields))
        }
    }
    reader.deserialize_map(Arguments(std::marker::PhantomData))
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
        word.parse()
            .map_or_else(|_| JobRef::Path(PathBuf::from(word)), JobRef::Hash)
    }
}

impl fmt::Display for JobRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            JobRef::Hash(hash) => hash.fmt(f),
            JobRef::Path(path) => path.display().fmt(f),
        }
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
        if self.worker_scoped {
            let OnWorkerJob { args, worker, job } = self.called.arguments::<OnWorkerJob<A>>()?;
            Ok((
                args,
                CallTarget {
                    job,
                    worker,
                    worker_scoped: true,
                },
            ))
        } else if self.routed {
            let OnJob { args, job } = self.called.arguments::<OnJob<A>>()?;
            Ok((
                args,
                CallTarget {
                    job,
                    worker: None,
                    worker_scoped: false,
                },
            ))
        } else {
            let args = self.called.arguments::<A>()?;
            Ok((args, CallTarget::default()))
        }
    }
}

impl Called {
    /// The call of the tool `name` that the request line `line` holds.
    pub(crate) fn new(name: String, line: Vec<u8>) -> Called {
        Called { name, line }
    }

    /// The tool's name, as the caller gave it.
    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    /// The call `C` with the role of `roles` that may make it, when the call names `C` and one of `roles` admits it, its arguments read into it, with any routing target.
    pub(crate) fn read_as<C: Call>(
        &self,
        roles: &[Role],
    ) -> Option<Result<(Role, C, CallTarget), fair_protocol::Error>> {
        if self.name != C::NAME {
            return None;
        }
        let role = admitting::<C>(roles)?;
        let worker_scoped = C::WORKER_SCOPED && role.orchestrates();
        let read = C::read_from(CallArguments {
            called: self,
            routed: routes(role),
            worker_scoped,
        });
        Some(read.map(|(args, target)| (role, args, target)))
    }

    /// The routing targets the call names, whatever its own arguments hold, none when they do not read.
    fn target(&self, worker_scoped: bool) -> Option<CallTarget> {
        let Routing { worker, job } = self.arguments().ok()?;
        Some(CallTarget {
            job,
            worker,
            worker_scoped,
        })
    }

    /// The arguments, read into `A`; none read as an empty object.
    fn arguments<A: serde::de::DeserializeOwned>(&self) -> Result<A, Fault> {
        let Json(line) = Json::<CallLine<A>>::read_bytes(&self.line)?;
        match line.params.arguments {
            Some(args) => Ok(args),
            None => Json::<A>::read_bytes(b"{}").map(|Json(args)| args),
        }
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
        match self {
            Dispatched::Unknown => {
                Outcome::refused(&ServerTold::UnknownTool(called.name().to_owned()), role)
            }
            Dispatched::Unread(error) => Outcome::refused(&error, role),
            Dispatched::Outcome(outcome) => outcome,
            Dispatched::Ran(_, Ok(text)) => Outcome::answered(text),
            Dispatched::Ran(role, Err(error)) => Outcome::refused(&error, role),
        }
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

/// The way of handing back whose call is named `name`, none for any other call.
fn hands_back(name: &str) -> Option<Returns> {
    [
        (calls::Submit::NAME, Returns::Result),
        (calls::Reading::NAME, Returns::Read),
        (calls::Reviewed::NAME, Returns::Review),
    ]
    .into_iter()
    .find_map(|(call, returns)| (call == name).then_some(returns))
}

impl Dispatch<'_, '_, '_> {
    /// Tells the host that holds the session that its hand-in call `C` was answered `why` here; a host that does not answer is not told.
    fn tell_unread<C: Call>(&mut self, why: &fair_protocol::Error) {
        let Some(returns) = hands_back(C::NAME) else {
            return;
        };
        let worker_scoped = |role: Role| C::WORKER_SCOPED && role.orchestrates();
        let target =
            (admitting::<C>(self.roles)).and_then(|role| self.called.target(worker_scoped(role)));
        if let Some(target) = target
            && let Ok(host) = (self.host)(&target)
        {
            let why = why.clone();
            // The session's answer stands, whatever the host makes of this, and waits on it no longer than on `holds`.
            let host = match host {
                Connection::Socket(client) => Connection::Socket(client.with_timeout(HOLDS_WAIT)),
                local @ Connection::Local(..) => local,
            };
            let _ = calls::HandInRefused { returns, why }.on(&host);
        }
    }
}

impl EachCall for Dispatch<'_, '_, '_> {
    fn served<C: ServedCall + 'static>(&mut self) {
        if self.dispatched.is_some() {
            return;
        }
        let Some(read) = self.called.read_as::<C>(self.roles) else {
            return;
        };
        self.dispatched = Some(match read {
            Err(fault) => Dispatched::Unread(fault),
            Ok((role, args, target)) => {
                Dispatched::Outcome((self.served)(role, args.into(), target.job.as_ref()))
            }
        });
    }

    fn answered<C: HostCall + 'static>(&mut self) {
        if self.dispatched.is_some() {
            return;
        }
        let Some(read) = self.called.read_as::<C>(self.roles) else {
            return;
        };
        self.dispatched = Some(match read {
            Err(fault) => {
                self.tell_unread::<C>(&fault);
                Dispatched::Unread(fault)
            }
            Ok((role, args, target)) => match (self.host)(&target) {
                Err(outcome) => Dispatched::Outcome(outcome),
                Ok(host) => Dispatched::Ran(role, run(args, &host, role)),
            },
        });
    }
}

/// Picks the call `called` names among those `roles` admit, reads its arguments, and answers it through `served` or makes it on the host `host` gives.
pub(crate) fn dispatch(
    called: &Called,
    roles: &[Role],
    host: &mut HostOf<'_>,
    served: &mut ServedBy<'_>,
) -> Dispatched {
    let mut dispatch = Dispatch {
        called,
        roles,
        host,
        served,
        dispatched: None,
    };
    calls::each_call(&mut dispatch);
    dispatch.dispatched.unwrap_or(Dispatched::Unknown)
}

/// Makes `call` on `host` and renders its reply for a session of `role`.
fn run<C: HostCall>(
    call: C,
    host: &Connection,
    role: Role,
) -> Result<String, fair_protocol::Error> {
    let answered = call.answer(host)?;
    Ok(rendered(&answered, role))
}
