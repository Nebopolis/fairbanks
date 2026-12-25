## Calls

```fair
pub enum Call =
| holds
| status
| events
| show
| answer
| decide
| run
| `undo`
| cancel
| extend
| override
| commit
| review
| pause
| resume
| finish
| step
| poll
| bind
| unbind
| tools
| brief
| check
| ties
| submit
| reading
| ask
| finding
| reviewed
| design
| turn_ends
| jobs
| start
subset plumbing = holds | tools | turn_ends
subset served = jobs | start
subset always_replies = holds | status | events | pause | resume | turn_ends
subset about_every_job = jobs
subset long_answers = bind | brief | ties
subset steers = status | events | show | answer | decide | run | `undo` | cancel | extend | override | commit | review | pause | resume | finish | jobs | start
subset slots = poll | bind | unbind
subset for_a_worker = brief | check | ties | submit | reading | ask | finding | reviewed | design
subset says_who_calls = holds | answer | decide | run | tools | brief | check | ties | submit | reading | ask | finding | reviewed | design | turn_ends
  pub op roles(self) → set[Role] = call_roles(self)
  pub op worker_scoped(self) → bool = self ∈ Call.for_a_worker
```
tie: carries fyqyefp0:src/calls.rs <ToolWord as fair_agent::McpTool>::word
tie: carries fyqyefp0:src/calls.rs Call
tie: carries fyqyefp0:src/calls.rs Call::LONG_RESULT
tie: carries fyqyefp0:src/calls.rs Call::NAME
tie: carries fyqyefp0:src/calls.rs Call::ROUTED
tie: carries fyqyefp0:src/calls.rs Call::Reply
tie: carries fyqyefp0:src/calls.rs Call::TOOL
tie: carries fyqyefp0:src/calls.rs Call::read_from
tie: carries fyqyefp0:src/calls.rs CallReader
tie: carries fyqyefp0:src/calls.rs CallReader::Carry
tie: carries fyqyefp0:src/calls.rs CallReader::read
tie: carries fyqyefp0:src/calls.rs EachCall
tie: carries fyqyefp0:src/calls.rs EachCall::answered
tie: carries fyqyefp0:src/calls.rs EachCall::served
tie: carries fyqyefp0:src/calls.rs ToolWord
tie: carries fyqyefp0:src/calls.rs calls::LONG_RESULT
tie: carries fyqyefp0:src/calls.rs calls::NAME
tie: carries fyqyefp0:src/calls.rs calls::ROUTED
tie: carries fyqyefp0:src/calls.rs calls::TOOL
tie: carries fyqyefp0:src/calls.rs calls::each_call
tie: carries fyqyefp0:src/calls.rs calls::from
tie: carries fyqyefp0:src/calls.rs calls::read_from
tie: carries fyqyefp0:src/calls.rs seal::Sealed
tie: carries fyqyefp0:src/service.rs Service
tie: carries fyqyefp0:src/who.rs Roles
tie: carries fyqyefp0:src/who.rs Roles::NONE
tie: carries fyqyefp0:src/who.rs Roles::of
tie: carries fyqyefp0:src/calls.rs Call::WORKER_SCOPED
tie: carries fyqyefp0:src/calls.rs calls::WORKER_SCOPED
```fair
pub interface Service
  op holds(caller: Caller) → bool reads this
  via clock.limit { most = HOLDS_WAIT }
  op status() → HostStatus reads this
  op events(since: EventId?) → list[Event] reads this
  op show(id: ShowOf, from: NonNeg) → Result[Details, Error] reads this
  op answer(caller: Caller, id: EventId, words: SentWords, reverses: EventId?) → Error? writes this
  op decide(caller: Caller, call: Decide) → Error? writes this
  op run(caller: Caller, ask: ScopedRun) → Result[Ran, Error] writes this
  op `undo`(change: ChangeId) → Error? writes this
  op review(`of`: ReviewOf) → Result[ReviewReply, Error] writes this
  op cancel() → Result[list[Said], Error] writes this
  op extend() → Result[list[Said], Error] writes this
  op override_reading(call: Override) → Result[list[Said], Error] writes this
  op commit(call: Commit) → Result[OnLine, Error] writes this
  op pause() writes this
  op resume() writes this
  op finish(design: DesignAtFinish) → Result[Finished, Error] writes this
  op step() → Result[StepReply, Error] writes this
  op poll(call: Poll) → Result[PollReply, Error] writes this
  op bind(call: Bind) → Result[BoundReply, Error] writes this
  op unbind(call: Unbind) → Error? writes this
  op roles(caller: Caller) → Result[WorkerRoles, Error] writes this
  op brief(caller: Caller) → Result[Brief, Error] writes this
  op check(caller: Caller, call: CheckCall) → Result[CheckReply, Error] writes this
  op ties(caller: Caller, draft: Ties) → Result[text, Error] writes this
  op submit(caller: Caller, summary: SentWords, departures: Departures) → Result[
      HandBack,
      Error
    ] writes this
  op reading(caller: Caller, `given`: Given[NamedLine]) → Error? writes this
  op ask(caller: Caller, question: SentWords) → Result[EventId, Error] writes this
  op finding(caller: Caller, report: Report[RowId]) → Error? writes this
  op reviewed(caller: Caller, end: ReviewEnd) → Error? writes this
  op design(caller: Caller, call: ToolCall) → Result[text, Error] writes this
  op turn_ends(caller: Caller) → Told? writes this
  op feed(caller: Caller) → list[FeedItem] writes this
  op feed_closed(caller: Caller, feed: list[FeedItem], unsent: FeedItem?) writes this
  op quiet() → bool writes this
```
tie: carries fyqyefp0:src/calls.rs HostCall::answer
tie: carries fyqyefp0:src/calls.rs HostCall::run
tie: carries fyqyefp0:src/calls.rs calls::answer
tie: carries fyqyefp0:src/calls.rs calls::run
tie: carries fyqyefp0:src/fake.rs <FakeService as Service>::answer
tie: carries fyqyefp0:src/fake.rs <FakeService as Service>::ask
tie: carries fyqyefp0:src/fake.rs <FakeService as Service>::bind
tie: carries fyqyefp0:src/fake.rs <FakeService as Service>::brief
tie: carries fyqyefp0:src/fake.rs <FakeService as Service>::cancel
tie: carries fyqyefp0:src/fake.rs <FakeService as Service>::check
tie: carries fyqyefp0:src/fake.rs <FakeService as Service>::commit
tie: carries fyqyefp0:src/fake.rs <FakeService as Service>::decide
tie: carries fyqyefp0:src/fake.rs <FakeService as Service>::design
tie: carries fyqyefp0:src/fake.rs <FakeService as Service>::events
tie: carries fyqyefp0:src/fake.rs <FakeService as Service>::extend
tie: carries fyqyefp0:src/fake.rs <FakeService as Service>::feed
tie: carries fyqyefp0:src/fake.rs <FakeService as Service>::feed_closed
tie: carries fyqyefp0:src/fake.rs <FakeService as Service>::finding
tie: carries fyqyefp0:src/fake.rs <FakeService as Service>::finish
tie: carries fyqyefp0:src/fake.rs <FakeService as Service>::holds
tie: carries fyqyefp0:src/fake.rs <FakeService as Service>::on_end
tie: carries fyqyefp0:src/fake.rs <FakeService as Service>::override_reading
tie: carries fyqyefp0:src/fake.rs <FakeService as Service>::pause
tie: carries fyqyefp0:src/fake.rs <FakeService as Service>::poll
tie: carries fyqyefp0:src/fake.rs <FakeService as Service>::quiet
tie: carries fyqyefp0:src/fake.rs <FakeService as Service>::reading
tie: carries fyqyefp0:src/fake.rs <FakeService as Service>::resume
tie: carries fyqyefp0:src/fake.rs <FakeService as Service>::review
tie: carries fyqyefp0:src/fake.rs <FakeService as Service>::reviewed
tie: carries fyqyefp0:src/fake.rs <FakeService as Service>::roles
tie: carries fyqyefp0:src/fake.rs <FakeService as Service>::run
tie: carries fyqyefp0:src/fake.rs <FakeService as Service>::show
tie: carries fyqyefp0:src/fake.rs <FakeService as Service>::status
tie: carries fyqyefp0:src/fake.rs <FakeService as Service>::step
tie: carries fyqyefp0:src/fake.rs <FakeService as Service>::submit
tie: carries fyqyefp0:src/fake.rs <FakeService as Service>::ties
tie: carries fyqyefp0:src/fake.rs <FakeService as Service>::turn_ends
tie: carries fyqyefp0:src/fake.rs <FakeService as Service>::unbind
tie: carries fyqyefp0:src/fake.rs <FakeService as Service>::undo
tie: carries fyqyefp0:src/fake.rs <HeldWorker as ListedSession>::kind
tie: carries fyqyefp0:src/fake.rs <HeldWorker as ListedSession>::launched_as
tie: carries fyqyefp0:src/fake.rs <HeldWorker as ListedSession>::runtime_id
tie: carries fyqyefp0:src/fake.rs FakeService
tie: carries fyqyefp0:src/fake.rs FakeService::WORKER
tie: carries fyqyefp0:src/fake.rs FakeService::acting
tie: carries fyqyefp0:src/fake.rs FakeService::calls
tie: carries fyqyefp0:src/fake.rs FakeService::change
tie: carries fyqyefp0:src/fake.rs FakeService::forget_worker
tie: carries fyqyefp0:src/fake.rs FakeService::hold_feed
tie: carries fyqyefp0:src/fake.rs FakeService::hold_review
tie: carries fyqyefp0:src/fake.rs FakeService::hold_supervisor
tie: carries fyqyefp0:src/fake.rs FakeService::is_seat_of
tie: carries fyqyefp0:src/fake.rs FakeService::is_worker
tie: carries fyqyefp0:src/fake.rs FakeService::launch_under_way
tie: carries fyqyefp0:src/fake.rs FakeService::log
tie: carries fyqyefp0:src/fake.rs FakeService::notify_feed_connected
tie: carries fyqyefp0:src/fake.rs FakeService::queue_feed
tie: carries fyqyefp0:src/fake.rs FakeService::record
tie: carries fyqyefp0:src/fake.rs FakeService::refuse_finish
tie: carries fyqyefp0:src/fake.rs FakeService::refuse_seat
tie: carries fyqyefp0:src/fake.rs FakeService::set_active_slots
tie: carries fyqyefp0:src/fake.rs FakeService::set_busy
tie: carries fyqyefp0:src/fake.rs FakeService::set_events
tie: carries fyqyefp0:src/fake.rs FakeService::set_mode
tie: carries fyqyefp0:src/fake.rs FakeService::set_open_slots
tie: carries fyqyefp0:src/fake.rs HeldWorker
tie: carries fyqyefp0:src/fake.rs brief
tie: carries fyqyefp0:src/fake.rs lock
tie: carries fyqyefp0:src/service.rs Service
tie: carries fyqyefp0:src/service.rs Service::on_end
tie: carries fyqyefp0:src/calls.rs Holds
tie: carries fyqyefp0:src/service.rs Service::holds
tie: carries fyqyefp0:src/calls.rs Status
tie: carries fyqyefp0:src/service.rs Service::status
tie: carries fyqyefp0:src/calls.rs Events
tie: carries fyqyefp0:src/service.rs Service::events
tie: carries fyqyefp0:src/calls.rs Show
tie: carries fyqyefp0:src/service.rs Service::show
tie: carries fyqyefp0:src/calls.rs Answer
tie: carries fyqyefp0:src/service.rs Service::answer
tie: carries fyqyefp0:src/service.rs Service::decide
tie: carries fyqyefp0:src/service.rs Service::run
tie: carries fyqyefp0:src/calls.rs Undo
tie: carries fyqyefp0:src/service.rs Service::undo
tie: carries fyqyefp0:src/service.rs Service::review
tie: carries fyqyefp0:src/calls.rs Cancel
tie: carries fyqyefp0:src/service.rs Service::cancel
tie: carries fyqyefp0:src/calls.rs Extend
tie: carries fyqyefp0:src/service.rs Service::extend
tie: carries fyqyefp0:src/service.rs Service::override_reading
tie: carries fyqyefp0:src/service.rs Service::commit
tie: carries fyqyefp0:src/calls.rs Pause
tie: carries fyqyefp0:src/service.rs Service::pause
tie: carries fyqyefp0:src/calls.rs Resume
tie: carries fyqyefp0:src/service.rs Service::resume
tie: carries fyqyefp0:src/calls.rs Finish
tie: carries fyqyefp0:src/service.rs Service::finish
tie: carries fyqyefp0:src/calls.rs Step
tie: carries fyqyefp0:src/service.rs Service::step
tie: carries fyqyefp0:src/service.rs Service::poll
tie: carries fyqyefp0:src/service.rs Service::bind
tie: carries fyqyefp0:src/service.rs Service::unbind
tie: carries fyqyefp0:src/calls.rs Tools
tie: carries fyqyefp0:src/service.rs Service::roles
tie: carries fyqyefp0:src/calls.rs Brief
tie: carries fyqyefp0:src/service.rs Service::brief
tie: carries fyqyefp0:src/calls.rs Check
tie: carries fyqyefp0:src/service.rs Service::check
tie: carries fyqyefp0:src/calls.rs Ties
tie: carries fyqyefp0:src/service.rs Service::ties
tie: carries fyqyefp0:src/calls.rs Submit
tie: carries fyqyefp0:src/service.rs Service::submit
tie: carries fyqyefp0:src/calls.rs Reading
tie: carries fyqyefp0:src/service.rs Service::reading
tie: carries fyqyefp0:src/calls.rs Ask
tie: carries fyqyefp0:src/service.rs Service::ask
tie: carries fyqyefp0:src/calls.rs Finding
tie: carries fyqyefp0:src/service.rs Service::finding
tie: carries fyqyefp0:src/calls.rs Reviewed
tie: carries fyqyefp0:src/service.rs Service::reviewed
tie: carries fyqyefp0:src/calls.rs Design
tie: carries fyqyefp0:src/service.rs Service::design
tie: carries fyqyefp0:src/calls.rs TurnEnds
tie: carries fyqyefp0:src/service.rs Service::turn_ends
tie: carries fyqyefp0:src/calls.rs Connection::feed
tie: carries fyqyefp0:src/service.rs Service::feed
tie: carries fyqyefp0:src/service.rs Service::feed_closed
tie: carries fyqyefp0:src/service.rs Service::quiet

## Connect an agent runtime

```fair
pub interface Backend
  op sessions() → Sessions
  op model(tier: Tier) → ModelName?
  op wake(session: SessionId) → AgentError? writes this
  op park(session: SessionId) → AgentError? writes this
  op observe() → Result[list[Observed], AgentError]
  op longest_quiet() → duration?
  op fullest_context() → NonNeg?
  op too_full(usage: Usage) → bool
  op retire(session: SessionId) → AgentError? writes this
  op remove(session: SessionId) → AgentError? writes this
  op forget(dir: path) → AgentError? writes this
  op usage(session: SessionId) → Usage?
  op why_ended(session: SessionId) → Result[RuntimeReason?, AgentError]
```
tie: carries q5t6hh3c:src/runtime.rs Backend
tie: carries q5t6hh3c:src/runtime.rs Backend::sessions
tie: carries q5t6hh3c:src/runtime.rs Backend::model
tie: carries q5t6hh3c:src/runtime.rs Backend::wake
tie: carries q5t6hh3c:src/runtime.rs Backend::park
tie: carries q5t6hh3c:src/runtime.rs Backend::observe
tie: carries q5t6hh3c:src/runtime.rs Backend::longest_quiet
tie: carries q5t6hh3c:src/runtime.rs Backend::fullest_context
tie: carries q5t6hh3c:src/runtime.rs Backend::too_full
tie: carries q5t6hh3c:src/runtime.rs Backend::retire
tie: carries q5t6hh3c:src/runtime.rs Backend::remove
tie: carries q5t6hh3c:src/runtime.rs Backend::forget
tie: carries q5t6hh3c:src/runtime.rs Backend::usage
tie: carries q5t6hh3c:src/runtime.rs Backend::why_ended

## Connect to the host socket

```fair
pub const PROTOCOL_VERSION: int = 12
```
tie: carries fyqyefp0:src/socket.rs PROTOCOL_VERSION

## Drive work slots

```fair
pub enum SlotId = seat { id: SeatId } | reader { number: NonNeg } | reviewer { id: ReviewerId }
  pub op word(self) → text
    | SlotId.seat { @id } → "s" ++ strings.decimal(id.number)
    | SlotId.reader { @number } → "reader" ++ strings.decimal(number)
    | SlotId.reviewer { @id } → "review" ++ strings.decimal(id.number)
  pub op parse(raw: text) → SlotId? ∈ SlotId? where ∀ s ∈ SlotId · self = s ⇔ raw = s.word()
  pub op kind(self) → SlotKind
    | SlotId.seat { etc } → SlotKind.task
    | SlotId.reader { etc } → SlotKind.reader
    | SlotId.reviewer { etc } → SlotKind.reviewer
```
tie: carries fyqyefp0:src/ids.rs SlotId
tie: tests fyqyefp0:src/socket.rs served::bind_at_and_connect_at_roundtrip_external_slot_calls
tie: carries fyqyefp0:src/ids.rs <SlotId as fmt::Display>::fmt
tie: carries fyqyefp0:src/ids.rs <String as From<SlotId>>::from
tie: carries fyqyefp0:src/ids.rs <SlotId as FromStr>::Err
tie: carries fyqyefp0:src/ids.rs <SlotId as FromStr>::from_str
tie: carries fyqyefp0:src/ids.rs <SlotId as TryFrom<String>>::Error
tie: carries fyqyefp0:src/ids.rs <SlotId as TryFrom<String>>::try_from
tie: tests fyqyefp0:src/ids.rs tests::slot_id_round_trips_and_rejects_invalid_words
tie: carries fyqyefp0:src/ids.rs SlotId::kind
```fair
pub record Poll { since: EventId? = none, wait_secs: NonNeg? = none }
```
tie: carries fyqyefp0:src/calls.rs Poll
```fair
pub record Bind { slot: SlotId, worker: SessionId? = none, include_brief: bool = false }
```
tie: carries fyqyefp0:src/calls.rs Bind
```fair
pub record Unbind { worker: SessionId, keep_edits: bool = false, reason: SentWords? = none }
```
tie: carries fyqyefp0:src/calls.rs Unbind
```fair
pub record PollReply {
  open_slots: list[OpenSlot],
  active_slots: list[ActiveSlot],
  retired: list[RetiredSlot],
  events: list[Event],
  open_events: list[EventId],
  cursor: EventId?,
  checks_running: NonNeg,
  etc
}
via wire { case = snake }
```
tie: carries fyqyefp0:src/views.rs PollReply
```fair
pub record BoundReply { slot: SlotId, worker: SessionId, worktree: path, brief: Brief? = none }
```
tie: carries fyqyefp0:src/views.rs BoundReply

## Errors

```fair
pub enum Error =
| not_found { what: Unfound }
| refused { why: CallRefused }
| stopped { how: Halted }
| invalid { unread: Unread }
| unparked { sessions: list[(SessionId, SaidFailure)] }
| failed { said: SaidFailure }
via wire { case = snake }
  provides Fails
    op failure = error_failure(this)
```
tie: carries fyqyefp0:src/error.rs <Error as From<fair_checkout::CheckoutError>>::from
tie: carries fyqyefp0:src/error.rs <Error as From<fair_os::OsError>>::from
tie: carries fyqyefp0:src/error.rs <Error as From<std::io::Error>>::from
tie: carries fyqyefp0:src/error.rs <Error as From<std::io::ErrorKind>>::from
tie: carries fyqyefp0:src/error.rs <FailureNote as Fails>::failure
tie: carries fyqyefp0:src/error.rs Error
tie: carries fyqyefp0:src/error.rs Error::failed
tie: carries fyqyefp0:src/error.rs FailureNote
tie: carries fyqyefp0:src/error.rs form_failure

## Host modes

```fair
pub enum HostMode = background | in_session | external
via wire { case = snake }
```
tie: carries fyqyefp0:src/mode.rs <HostMode as fair_base::Word>::word
tie: carries fyqyefp0:src/mode.rs <HostMode as std::fmt::Display>::fmt
tie: carries fyqyefp0:src/mode.rs <HostMode as std::str::FromStr>::Err
tie: carries fyqyefp0:src/mode.rs <HostMode as std::str::FromStr>::from_str
tie: carries fyqyefp0:src/mode.rs HostMode
tie: carries fyqyefp0:src/mode.rs HostMode::is_external
tie: carries fyqyefp0:src/mode.rs HostMode::name
tie: carries fyqyefp0:src/mode.rs HostMode::serves_step

## MCP tools and roles

```fair
fn call_roles(c: Call) → set[Role]
  | Call.plumbing → {}
  | Call.steers → { Role.drives, Role.supervises }
  | Call.step → { Role.serves }
  | Call.slots → { Role.orchestrates }
  | Call.brief → {
      Role.works { returns = Returns.result },
      Role.works { returns = Returns.read },
      Role.works { returns = Returns.review },
      Role.orchestrates
    }
  | Call.check → {
      Role.works { returns = Returns.result },
      Role.serves,
      Role.drives,
      Role.supervises,
      Role.orchestrates
    }
  | { Call.ties, Call.submit } → {
      Role.works { returns = Returns.result },
      Role.serves,
      Role.orchestrates
    }
  | Call.reading → { Role.works { returns = Returns.read }, Role.serves, Role.orchestrates }
  | Call.ask → { Role.works { returns = Returns.result }, Role.orchestrates }
  | Call.finding → {
      Role.works { returns = Returns.result },
      Role.works { returns = Returns.review },
      Role.serves,
      Role.orchestrates
    }
  | Call.reviewed → { Role.works { returns = Returns.review }, Role.orchestrates }
  | Call.design → {
      Role.works { returns = Returns.result },
      Role.works { returns = Returns.read },
      Role.serves,
      Role.orchestrates
    }
```
tie: carries fyqyefp0:src/calls.rs Call::ROLES
tie: carries fyqyefp0:src/calls.rs JOB
tie: carries fyqyefp0:src/calls.rs READ
tie: carries fyqyefp0:src/calls.rs RESULT
tie: carries fyqyefp0:src/calls.rs REVIEW
tie: carries fyqyefp0:src/calls.rs calls::ROLES
```fair
pub enum Role = works { returns: Returns } | drives | supervises | serves | orchestrates
via wire { case = snake }
  pub op of_speaker(speaker: Speaker) → Role
    | Speaker.supervisor → Role.supervises
    | Speaker.person → Role.drives
  pub op is_worker(self) → bool = self is works
  pub op tools(self) → set[Call] = each c ∈ Call where self ∈ c.roles() · c
```
tie: carries fyqyefp0:src/who.rs Role
tie: carries fyqyefp0:src/who.rs Role::orchestrates
tie: carries fyqyefp0:src/who.rs Role::serves_in_session
tie: carries fyqyefp0:src/who.rs Role::of_speaker
tie: carries fyqyefp0:src/who.rs Role::is_worker
tie: carries fyqyefp0:src/who.rs Role::tools
tie: carries fyqyefp0:src/who.rs Role::tools::<Collect as EachCall>::answered
tie: carries fyqyefp0:src/who.rs Role::tools::<Collect as EachCall>::served
tie: carries fyqyefp0:src/who.rs Role::tools::Collect
tie: carries fyqyefp0:src/who.rs Roles::admit

## Reach or serve a host

```fair
pub opaque record HostClient { socket: path, timeout: duration? = none, caller: Caller }
  pub op with_caller(self, caller: Caller) → HostClient = HostClient { ...self, caller = caller }
  pub op with_timeout(self, timeout: duration) → HostClient = HostClient {
      ...self,
      timeout = timeout
    }
```
tie: carries fyqyefp0:src/socket.rs HostClient
tie: carries fyqyefp0:src/socket.rs HostClient::exchange
tie: carries fyqyefp0:src/socket.rs HostClient::reply
tie: carries fyqyefp0:src/socket.rs HostClient::with_caller
tie: carries fyqyefp0:src/socket.rs HostClient::with_timeout
```fair
pub opaque record HostLock { root: path, socket: path }
```
tie: carries fyqyefp0:src/socket.rs HostLock
tie: carries fyqyefp0:src/socket.rs HostLock::claim
tie: carries fyqyefp0:src/socket.rs HostSocket::at
tie: carries fyqyefp0:src/socket.rs HostSocket::at_path
tie: carries fyqyefp0:src/socket.rs SHORT_PREFIX
tie: carries fyqyefp0:src/socket.rs SOCKET
tie: tests fyqyefp0:src/socket.rs served::connect_via_symlinked_deep_checkout_reaches_short_socket

## Read a repository

```fair
pub opaque record Repository {
  job: JobHash,
  layout: Layout,
  head: CodeCommit,
  branch: BranchName?,
  defaults: list[Tip]
}
  pub op open(dir: path, opening: Opening) → Result[Repository, ProjectError] ∈ Result[
      Repository,
      ProjectError
    ] where (
      match (start_of(opened_at(dir)), self)
      | (_, Result.err { etc }) → true
      | (Result.err { etc }, _) → false
      | (Result.ok { value = @start }, Result.ok { @value }) → (
        layout_starts(start, value.layout) ∧ value.head.id = opened_at(dir).head
      )
    )
  pub op read_of(self, code: CodeCommit) → Result[ViewCommit, ProjectError] = (
      match viewed(self.layout, code)
      | none → refusal(ProjectRefused.no_design_branch)
      | @view → Result.ok { value = view }
    )
  pub op laid(self, read: ViewCommit) → Result[Laid, ProjectError] = (
      match split(self.layout, read)
      | none → Result.err { error = ProjectError { why = ProjectFailed.not_a_view } }
      | @laid → Result.ok { value = laid }
    )
  pub op line_of(self, commit: CommitId) → Result[OnLine, ProjectError] = placed(
      on_line(self, commit, none)
    )
  pub op read_line(self, named: NamedLine) → Result[OnLine, ProjectError] = placed(
      on_line(self, id_of(named.named), named.named)
    )
  pub op reach(self, commit: OnLine) → DefaultReach = reached(self.defaults, commit)
  pub op unread_since(self, tip: ViewCommit, head: ViewCommit) → Result[Unlanded, ProjectError] = (
      match (split(self.layout, tip), split(self.layout, head))
      | (@from, @to) when from ≠ none ∧ to ≠ none → Result.ok {
        value = Unlanded {
          commits = unread_between(self.layout, from, to),
          old = each one ∈ left_behind(from.code, to.code) · ProjectCommit { id = id_of(one.commit) },
          design_ahead = (
            self.layout is tooled
            ∧ reaches(from.code.id, to.code.id)
            ∧ ¬ reaches(to.code.id, from.code.id)
          )
        }
      }
      | _ → Result.err { error = ProjectError { why = ProjectFailed.not_a_view } }
    )
  pub op landed_point(self, first: Laid) → Laid = (
      match newest_landed(self)
      | none → past_host_run(self, first)
      | @mark → past_host_run(self, mark)
    )
  pub op fork(self, read: ViewCommit) → ViewCommit ∪ NoBase
    rule fork_is_the_newest_code_and_design_both_sides_share must then (
          match split(self.layout, read) | none → true | @laid → result = forked(self, laid)
        )
  pub op code_at(self, commit: CommitId) → Result[CodeCommit, ProjectError] = (
      match self.layout is tooled ∧ is_design_commit(commit)
      | true → Result.err { error = ProjectError { why = ProjectFailed.not_code } }
      | false → Result.ok { value = ProjectCommit { id = commit } }
    )
    rule code_at_takes_no_view_and_no_design_for_code must then (
          result is ok
          ⇔ (
            self.layout = Layout.native
            ∨ (message_of(commit).design = none ∧ ¬ (∃ tip ∈ design_tips · reaches(tip, commit)))
          )
        )
  pub op blame(self, path: RepoPath, line: int) → Blamed
    rule blame_names_the_land_of_the_change must then (
          result.landed = land_of(result.commit, design_line(self))
        )
  pub op reversed(self, commits: list[OnLine], onto: ViewCommit) → Reversed = (
      match first(each one ∈ commits where on_line(self, id_of(one), one) = none · one)
      | none → taken_back(newest_first(commits), snapshot_of(onto.id))
      | @commit → Reversed.gone { commit }
    )
  pub op marks(self) → Marks
    rule marks_are_the_refs_of_each_change must then (
          ∀ key ∈ LandKey
          · (
            lookup(result.landed, key) = held_refs(self.job, JournalEntry.land { key }).at_landed
            ∧ (key ∈ result.undone ⇔ held_refs(self.job, JournalEntry.revert { key }).at_landed ≠ none)
          )
        )
  pub op at(self, commit: ReadCommit) → Snapshot ∈ Snapshot where self = snapshot_of(commit.id)
  pub op commit_of(self, files: Snapshot, onto: ViewCommit, message: NewMessage) → ReadCommit
    rule commit_of_builds_the_files_on_the_view must then (
          files_of(result.id) = files.files
          ∧ parent_of(result.id) = onto.id
          ∧ message_of(result.id) = parse(written(message))
        )
  pub op decide_finish(self, facts: FinishFacts) → Result[DesignFinish?, ProjectError] = (
      match self.layout
      | Layout.native → native_finish(facts)
      | Layout.tooled { @design } → tooled_finish(facts, design)
    )
```
tie: carries zhes04n6:src/lib.rs Repository
tie: carries zhes04n6:src/read.rs Reader
tie: carries zhes04n6:src/read.rs Reader::checkout
tie: carries zhes04n6:src/read.rs Reader::code_read
tie: carries zhes04n6:src/read.rs Reader::open
tie: carries zhes04n6:src/read.rs Reader::prune_code
tie: carries zhes04n6:src/read.rs Reader::store
tie: carries zhes04n6:src/repository.rs Repository::checkout
tie: carries zhes04n6:src/repository.rs Repository::code_read
tie: carries zhes04n6:src/repository.rs Repository::common_dir
tie: carries zhes04n6:src/repository.rs Repository::designs_read
tie: carries zhes04n6:src/repository.rs Repository::file_patch
tie: carries zhes04n6:src/repository.rs Repository::holds
tie: carries zhes04n6:src/repository.rs Repository::job
tie: carries zhes04n6:src/repository.rs Repository::laid_head
tie: carries zhes04n6:src/repository.rs Repository::main_checkout
tie: carries zhes04n6:src/repository.rs Repository::put
tie: carries zhes04n6:src/repository.rs Repository::put_file
tie: carries zhes04n6:src/repository.rs Repository::read
tie: carries zhes04n6:src/repository.rs Repository::root
tie: carries zhes04n6:src/repository.rs Repository::store
tie: carries zhes04n6:src/repository.rs Repository::ties_of
tie: carries zhes04n6:src/repository.rs Repository::worktree
tie: carries zhes04n6:src/repository.rs Repository::of
tie: carries zhes04n6:src/repository.rs Repository::open
tie: carries zhes04n6:src/layouts/mod.rs Repository::read_of
tie: carries zhes04n6:src/lib.rs Blamed::read_commits
tie: carries zhes04n6:src/repository.rs Repository::head
tie: carries zhes04n6:src/repository.rs Repository::head_born
tie: carries zhes04n6:src/repository.rs Repository::head_of
tie: carries zhes04n6:src/repository.rs Repository::head_on
tie: carries zhes04n6:src/layouts/mod.rs Repository::laid
tie: carries zhes04n6:src/repository.rs Repository::line_of
tie: carries zhes04n6:src/repository.rs Repository::resolve
tie: carries zhes04n6:src/repository.rs Repository::read_line
tie: carries zhes04n6:src/repository.rs Repository::reach
tie: carries zhes04n6:src/layouts/mod.rs Repository::unread_since
tie: carries zhes04n6:src/layouts/mod.rs Repository::landed_point
tie: carries zhes04n6:src/layouts/mod.rs Repository::fork
tie: carries zhes04n6:src/layouts/mod.rs Repository::fork_status
tie: carries zhes04n6:src/repository.rs Repository::code_at
tie: carries zhes04n6:src/layouts/mod.rs Repository::blame
tie: carries zhes04n6:src/repository.rs Repository::reversed
tie: carries zhes04n6:src/journal.rs Repository::last_change
tie: carries zhes04n6:src/journal.rs Repository::marked
tie: carries zhes04n6:src/journal.rs Repository::marks
tie: carries zhes04n6:src/repository.rs Repository::at
tie: carries zhes04n6:src/repository.rs Repository::at_if
tie: carries zhes04n6:src/repository.rs Repository::at_tree
tie: carries zhes04n6:src/message.rs NewMessage::commit
tie: carries zhes04n6:src/message.rs NewMessage::commit_fixed
tie: carries zhes04n6:src/repository.rs Repository::commit_of
tie: carries zhes04n6:src/repository.rs Repository::decide_finish
tie: carries zhes04n6:src/repository.rs Repository::finish_design

## Start a run

```fair
pub record ScopedRun {
  scope: RunScope,
  at: Rev? = none,
  note: SentWords? = none,
  model: ModelName? = none
}
```
tie: carries fyqyefp0:src/calls.rs RunCarry
tie: carries fyqyefp0:src/statements.rs ScopedRun

## Write an output target

```fair
pub interface Layer
  op facts() → LayerFacts
  op shape(`over`: Over) → Result[Shape, LayerError]
  op units(`over`: Over, shape: Shape) → Units
  op steps(direction: Direction) → Steps
  op brief(task: TaskOver) → Result[BriefText, LayerError]
  op refuses_first(task: TaskOver, rows: list[StatedTie]) → (set[NonNeg], CitedText)?
  op accept(task: TaskOver, offered: Offered) → Result[Judged, LayerError]
  op owes(task: TaskOver) → Result[list[CitedText], LayerError]
  op unrealized(`over`: Over, shape: Shape, `unit`: UnitKey) → Result[Unrealized, LayerError]
  op at_land(land: LandOver) → Result[Landed, LayerError]
  op after_land(land: LandOver) → Result[AfterLanded, LayerError]
  op removed(gone: Gone) → Result[list[Noted], LayerError]
  op check(`over`: Over, shape: Shape) → Result[list[StatedFinding], LayerError]
  op check_design(design: Design) → list[StatedFinding]
  op noted(`over`: Over, shape: Shape) → Result[list[Noted], LayerError]
  op outline(shape: Shape, parts: set[PartKey]) → Outlined?
  op edits() → ReadsEdits?
  op decides() → Decides?
  op tasks() → RunsTasks?
  op runs() → RunsPrograms?
  op audits() → Audits?
```
tie: carries tnxt17yg:src/layer.rs Layer
tie: carries tnxt17yg:src/layer.rs Layer::Form
tie: carries tnxt17yg:src/layer.rs Layer::Rule
tie: carries tnxt17yg:src/layer.rs Layer::Shape
tie: carries tnxt17yg:src/layer.rs Layer::facts
tie: carries tnxt17yg:src/layer.rs Layer::shape
tie: carries tnxt17yg:src/layer.rs Layer::units
tie: carries tnxt17yg:src/engine.rs <Shaped as StageAt>::steps
tie: carries tnxt17yg:src/engine.rs StageAt::steps
tie: carries tnxt17yg:src/layer.rs Layer::steps
tie: carries tnxt17yg:src/layer.rs Layer::brief
tie: carries tnxt17yg:src/layer.rs Layer::refuses_first
tie: carries tnxt17yg:src/stated.rs StatedCells
tie: carries tnxt17yg:src/stated.rs StatedCells::of
tie: carries tnxt17yg:src/layer.rs Layer::accept
tie: carries tnxt17yg:src/engine.rs <Shaped as StageAt>::owes
tie: carries tnxt17yg:src/engine.rs StageAt::owes
tie: carries tnxt17yg:src/layer.rs Layer::owes
tie: carries tnxt17yg:src/engine.rs <Shaped as StageAt>::unrealized
tie: carries tnxt17yg:src/engine.rs StageAt::unrealized
tie: carries tnxt17yg:src/layer.rs Layer::unrealized
tie: carries tnxt17yg:src/layer.rs Layer::at_land
tie: carries tnxt17yg:src/layer.rs Layer::after_land
tie: carries tnxt17yg:src/engine.rs <L as sealed::Sealed>::removed
tie: carries tnxt17yg:src/engine.rs sealed::Sealed::removed
tie: carries tnxt17yg:src/layer.rs Layer::removed
tie: carries tnxt17yg:src/engine.rs <Shaped as StageAt>::findings
tie: carries tnxt17yg:src/engine.rs StageAt::findings
tie: carries tnxt17yg:src/layer.rs Layer::check
tie: carries tnxt17yg:src/rows.rs Findings
tie: carries tnxt17yg:src/rows.rs Findings::finding
tie: carries tnxt17yg:src/rows.rs Findings::finding_at
tie: carries tnxt17yg:src/rows.rs Findings::finding_at_on
tie: carries tnxt17yg:src/rows.rs Findings::finding_on
tie: carries tnxt17yg:src/rows.rs Findings::into_found
tie: carries tnxt17yg:src/rows.rs Findings::new
tie: carries tnxt17yg:src/engine.rs <L as sealed::Sealed>::check_design
tie: carries tnxt17yg:src/engine.rs sealed::Sealed::check_design
tie: carries tnxt17yg:src/layer.rs Layer::check_design
tie: carries tnxt17yg:src/stage.rs LayerInUse::check_design
tie: carries tnxt17yg:src/engine.rs <Shaped as StageAt>::noted
tie: carries tnxt17yg:src/engine.rs StageAt::noted
tie: carries tnxt17yg:src/layer.rs Layer::noted
tie: carries tnxt17yg:src/engine.rs <Shaped as StageAt>::outline
tie: carries tnxt17yg:src/engine.rs StageAt::outline
tie: carries tnxt17yg:src/layer.rs Layer::outline
tie: carries tnxt17yg:src/layer.rs Layer::edits
tie: carries tnxt17yg:src/layer.rs Layer::decides
tie: carries tnxt17yg:src/layer.rs Layer::tasks
tie: carries tnxt17yg:src/layer.rs Layer::runs
tie: carries tnxt17yg:src/layer.rs Layer::audits
```fair
pub interface Target
  op kinds() → list[TargetKind]
  op derived() → list[Derives]
```
tie: carries tnxt17yg:src/target.rs Target
tie: carries tnxt17yg:src/target.rs Target::kinds
tie: carries tnxt17yg:src/target.rs Target::derived

