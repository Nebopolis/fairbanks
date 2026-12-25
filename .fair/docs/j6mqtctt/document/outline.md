## Adopt an existing crate

```fair
pub record CrateDecl {
  path: path,
  lang: CodeLang = CodeLang.rust,
  ties_only: bool = false,
  adopted: bool = false,
  params: set[text] = {},
  owns: set[text] = {}
}
  pub op carried(self) → bool = ¬ self.ties_only
  pub op audited(self) → bool = self.adopted ∧ self.carried() ∧ self.lang = CodeLang.rust
```
tie: carries 8jcq4knb:src/krate.rs Crate::adopted
tie: carries 8jcq4knb:src/krate.rs Crate::carried
tie: carries 8jcq4knb:src/krate.rs Crate::lang
tie: carries 8jcq4knb:src/krate.rs Crate::params
tie: carries 8jcq4knb:src/target.rs ADOPTED
tie: carries 8jcq4knb:src/target.rs CRATE
tie: carries 8jcq4knb:src/target.rs CRATE_KEPT
tie: carries 8jcq4knb:src/target.rs OWNS
tie: carries 8jcq4knb:src/target.rs PARAMS
tie: carries 8jcq4knb:src/target.rs TIES_ONLY

## Answer what the driver brings back

```fair
const left_to_the_person: set[Call] = { Call.answer, Call.decide, Call.undo, Call.finish }
```
tie: carries j1tpgcw1:skills/work-subagents/SKILL.md
```fair
rule r_the_driver_decides_nothing must then driver_calls ∩ left_to_the_person = {}
```
```fair
enum JobStands =
| checking
| working
| queued
| no_task_ready
| settled
| paused
| finished
| off_branch
| refused
| decides
| owing
```
```fair
enum DriverStatus = open_events | settled | waiting | fallback_main_dispatch
```
tie: carries j1tpgcw1:skills/work-subagents/SKILL.md
```fair
fn driver_returns(
  open_events: bool,
  no_agent_tool: bool,
  slots_or_checks: bool,
  stands: JobStands
) → DriverStatus?
  | true, _, _, _ → DriverStatus.open_events
  | _, true, true, _ → DriverStatus.fallback_main_dispatch
  | _, _, true, _ → none
  | _, _, _, { JobStands.checking, JobStands.working, JobStands.queued } → none
  | _, _, _, JobStands.no_task_ready → unsaid_when_no_task_is_ready
  | _, _, _, JobStands.settled → DriverStatus.settled
  | _, _, _, _ → DriverStatus.waiting
  rule a_running_job_is_polled_again must then (
      result = none
      ⇒ (
        ¬ open_events
        ∧ (
          slots_or_checks
          ∨ (
            stands
            ∈ { JobStands.checking, JobStands.working, JobStands.queued, JobStands.no_task_ready }
          )
        )
      )
    )
```
Provisional: `krr5tyg9`: provisional: rests on claude_plugin.unsaid_when_no_task_is_ready (hole)
tie: carries j1tpgcw1:agents/fair-driver.md

## Bind a slot and start its agent

```fair
pub record Bind { slot: SlotId, worker: SessionId? = none, include_brief: bool = false }
```
tie: carries fyqyefp0:src/calls.rs Bind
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
```fair
pub const SESSION_ID_ENV: text = "FAIR_AGENT_SESSION_ID"
```
tie: carries q5t6hh3c:src/env.rs SESSION_ID_ENV
```fair
pub const SESSION_NAME_ENV: text = "FAIR_AGENT_SESSION_NAME"
```
tie: carries q5t6hh3c:src/env.rs SESSION_NAME_ENV

## Find code with no tie

```fair
pub fn audit_dangling(krate: CrateDecl, tree: SourceTree) → CrateDangling ∈ CrateDangling where (
  self.folder = krate.path
  ∧ self.adopted = krate.adopted
  ∧ self.checked = (count i ∈ tree.items · owes_a_tie(i))
  ∧ (
    self.dangling
    = (each i ∈ dangling(tree.items, tree.rows) · DanglingItem { path = i.file, symbol = i.symbol })
  )
)
```
tie: carries 8jcq4knb:src/dangling.rs audit_dangling

## Install the Claude Code plugin

```fair
const FAIRBANKS_PLUGIN_PROTOCOL: int = 12
```
tie: carries j1tpgcw1:bin/fairbanks
```fair
rule r_the_plugin_speaks_the_protocol_of_the_build_it_ships_with must then (
  FAIRBANKS_PLUGIN_PROTOCOL = PROTOCOL_VERSION
)
```
```fair
record Candidate { path: path, runs: bool, is_the_launcher: bool }
```
```fair
fn binary_of(on_path: list[Candidate]) → path? = (
  match on_path
  | [] → none
  | [@here, ...@rest] → (
    match here.runs ∧ ¬ here.is_the_launcher | true → here.path | false → binary_of(rest)
  )
)
  rule the_launcher_never_runs_itself must then (
      result ≠ none ⇒ (∃ c ∈ on_path · c.path = result ∧ c.runs ∧ ¬ c.is_the_launcher)
    )
```
tie: carries j1tpgcw1:bin/fairbanks

## Let a session start your orchestrator

```fair
fn orchestrator(
  checkout: Orchestrator,
  main: Orchestrator,
  user: Orchestrator
) → OrchestratorCommand?
  | Orchestrator.set { @command }, _, _ → command
  | Orchestrator.absent, Orchestrator.set { @command }, _ → command
  | Orchestrator.absent, Orchestrator.absent, Orchestrator.set { @command } → command
  | _, _, _ → none
  rule r_an_empty_command_in_a_checkout_ends_the_search must then (
      checkout = Orchestrator.disabled
      ∨ (checkout = Orchestrator.absent ∧ main = Orchestrator.disabled)
      ⇒ result = none
    )
  rule r_the_narrowest_file_that_names_a_command_decides must then (
      (match checkout | Orchestrator.set { @command } → result = command | _ → true)
      ∧ (
        checkout = Orchestrator.absent
        ⇒ (
          (match main | Orchestrator.set { @command } → result = command | _ → true)
          ∧ (
            main = Orchestrator.absent
            ⇒ (match user | Orchestrator.set { @command } → result = command | _ → result = none)
          )
        )
      )
    )
```
tie: carries zhes04n6:src/machine.rs Machine::orchestrator

## Poll for open slots

```fair
pub record Poll { since: EventId? = none, wait_secs: NonNeg? = none }
```
tie: carries fyqyefp0:src/calls.rs Poll
```fair
pub record OpenSlot {
  slot: SlotId,
  kind: SlotKind,
  tile: text?,
  access: Access,
  tools: list[text],
  worktree: path,
  project_instructions: bool,
  kept: bool,
  etc
}
via wire { case = snake }
```
tie: carries fyqyefp0:src/views.rs OpenSlot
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

## Replace a worker that stops

```fair
pub record Unbind { worker: SessionId, keep_edits: bool = false, reason: SentWords? = none }
```
tie: carries fyqyefp0:src/calls.rs Unbind

## Run a job with subagents

```fair
const driver_calls: set[Call] = { Call.poll, Call.bind, Call.unbind, Call.show }
```
tie: carries j1tpgcw1:agents/fair-driver.md
```fair
const worker_calls: set[Call] = {
  Call.brief,
  Call.ties,
  Call.check,
  Call.submit,
  Call.reading,
  Call.ask,
  Call.finding,
  Call.reviewed,
  Call.design
}
```
tie: carries j1tpgcw1:agents/fair-driver.md
```fair
rule r_an_external_session_has_every_tool_the_instructions_name must then (
  ∀ c ∈ driver_calls ∪ left_to_the_person ∪ worker_calls
  · ∃ r ∈ { Role.drives, Role.orchestrates } · r ∈ c.roles()
)
```
```fair
rule r_a_worker_can_say_which_worker_it_is must then worker_calls = Call.for_a_worker
```
```fair
const unsaid_when_no_task_is_ready: DriverStatus? = ? interim none
```
Provisional: `claude_plugin.unsaid_when_no_task_is_ready`: provisional: rests on claude_plugin.unsaid_when_no_task_is_ready (hole)

## Serve a host to your orchestrator

```fair
pub record ServeArgs { dir: path = ".", socket: path?, paused: bool }
```
```fair
machine run_serve over serve_run.state on ServeEvent initial starting terminal finished, failed otherwise stay
  starting on host_started → ServeState.bound do start_host
  starting on claim_held, start_failed → failed
  ServeState.bound on client_finished_it → stay do note_end
  ServeState.bound on host_ended_unfinished → stay do note_loss
  ServeState.bound on socket_printed
    | ended → finished do print_socket
    | lost → failed do print_socket, stop_host
    | else → serving do print_socket
  ServeState.bound on print_failed → failed do stop_host
  serving on client_finished_it → finished
  serving on host_ended_unfinished → failed do stop_host
  rule a_serve_waits_only_on_a_host_that_stands must when (
      (client_finished_it ∨ host_ended_unfinished) ∧ state = serving
    ) then state' ∈ { finished, failed }
  rule a_host_that_ends_unfinished_is_a_failure must when (
      host_ended_unfinished ∧ state = serving
    ) then state' = failed
  rule a_host_lost_before_the_print_is_a_failure must when (
      socket_printed ∧ state = ServeState.bound ∧ lost ∧ ¬ ended
    ) then state' = failed
  rule a_printed_socket_was_bound_first must then (
      printed ≠ none ∧ state ≠ failed ⇒ printed = bound_at
    )
  rule a_served_host_answers_at_the_socket_asked must then (
      state ∈ { serving, finished } ⇒ printed ≠ none ∧ (fits_a_socket(asked) ⇒ printed = asked)
    )
  rule a_host_starts_paused_when_asked must then (
      state ∈ { ServeState.bound, serving } ⇒ starts_paused = asked_paused
    )
  rule a_serve_that_fails_leaves_no_host must then state ∈ { starting, failed } ⇒ bound_at = none
  rule an_end_before_the_print_is_not_waited_for must then state = serving ⇒ ¬ ended ∧ ¬ lost
  rule only_a_started_host_is_printed must then (
      state ∈ { starting, ServeState.bound } ⇒ printed = none
    )
  rule a_served_host_runs_in_a_mode_this_binary_has must then (
      state ∈ { ServeState.bound, serving }
      ⇒ starts_in(mode) ∧ bound_at ≠ none ∧ (fits_a_socket(asked) ⇒ bound_at = asked)
    )
```
tie: carries x72v04bd:src/app/run.rs run_serve
tie: tests x72v04bd:tests/external_slots.rs serve_subcommand_binds_custom_socket_and_exits_on_finish

