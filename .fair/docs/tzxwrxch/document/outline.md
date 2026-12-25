## A journal of each land

```fair
machine land_journal over Entry.state on JournalEvent initial clear
  clear, begun, landed on begin { @commit, @onto, @head, @moved }
    | (
          moved = Moved.unbegun { restored = true }
          ∧ state = EntryState.begun
          ∧ at_commit = commit
          ∧ at_onto = onto
        ) → clear do forget
    | moved is Moved.unbegun → stay
    | moved ∈ { Moved.unrestored, Moved.cut_short } → begun do point_refs(commit, onto)
    | moved = Moved.unmoved ∨ head ≠ onto → clear do point_refs(commit, onto), forget
    | moved = Moved.half_moved { finished = false } → begun do point_refs(
          commit,
          onto
        ), move_branch(commit)
    | else → landed do point_refs(commit, onto), move_branch(commit), mark_landed(commit)
  begun on find { @commit, @onto, @restored, @finished }
    | at_commit ≠ commit ∨ at_onto ≠ onto → stay
    | branch = landed_as(commit) ∧ finished → landed do mark_landed(commit)
    | branch ≠ landed_as(commit) ∧ restored → clear do forget
    | else → stay
  clear, landed on find → stay
  landed on end
    | own → clear do drop_all
    | else → stay
  clear, begun on end → stay
  begun on drop_begun → clear do forget
  landed on drop_begun
    | own → landed do forget
    | else → stay
  clear on drop_begun → stay
  rule r_a_land_is_told_as_its_refs_say must when Writer.run_land then (
      match (step, answer)
      | (JournalStep.find { @entry, @commit, @onto }, @told ∈ LandRun) → (
        ∃ job ∈ JobHash
        · ∃ refused ∈ Refusal? · told = found(entry, held_refs(job, entry), commit, onto, refused)
      )
      | (
        JournalStep.begin { @commit, @onto, etc },
        LandRun.land { landing = Landing.landed { @land } }
      ) → files_of(land.landed.id) = files_of(commit.id) ∧ land.onto = onto
      | _ → true
    )
  rule r_a_mark_says_the_branch_moved must then at_landed ≠ none ⇒ branch = at_landed
  rule r_a_restart_reads_a_land_cut_short_at_any_step must when process_event.crashed then (
      at_landed' ≠ none ⇒ branch' = at_landed'
    )
  rule r_a_branch_moves_only_from_the_view_a_land_was_built_on must when begin {
      @commit,
      @onto,
      @head,
      @moved
    } then (
      match moved
      | Moved.landed when head = onto → at_landed' = landed_as(commit) ∧ branch' = landed_as(commit)
      | Moved.half_moved { etc } when head = onto → branch' = landed_as(commit)
      | _ → branch' = branch
    )
  rule r_a_land_that_moved_is_found_again_and_never_landed_twice must when begin {
      @commit,
      @onto,
      @moved
    } then (
      ¬ (moved is Moved.unbegun) ∧ state' = landed
      ⇒ at_commit' = commit ∧ at_onto' = onto ∧ at_landed' ≠ none
    )
  rule r_a_begun_land_names_its_commit_and_its_base must then (
      state = begun ⇒ at_commit ≠ none ∧ at_onto ≠ none
    )
  rule r_a_land_that_did_not_move_is_forgotten must when begin { @onto, @head, @moved } then (
      moved = Moved.unmoved ∨ (moved = Moved.landed ∧ head ≠ onto)
      ⇒ at_commit' = none ∧ at_onto' = none ∧ at_landed' = none
    )
  rule r_a_branch_that_moved_is_never_taken_back must when find { @commit, @onto, @finished } then (
      state = begun ∧ at_commit = commit ∧ at_onto = onto ∧ branch = landed_as(commit)
      ⇒ (
        state' ≠ clear
        ∧ at_commit' = commit
        ∧ at_onto' = onto
        ∧ (finished ⇒ state' = landed ∧ at_landed' = branch)
      )
    )
  rule r_a_begin_git_refused_keeps_the_land_before_unless_it_was_taken_back must when begin {
      @commit,
      @onto,
      @moved
    } then (
      moved is Moved.unbegun
      ⇒ (
        at_landed' = at_landed
        ∧ (
          (at_commit' = at_commit ∧ at_onto' = at_onto)
          ∨ (state = begun ∧ at_commit = commit ∧ at_onto = onto)
        )
      )
    )
  rule r_a_find_forgets_only_the_land_it_names must when find { @commit, @onto, @restored } then (
      match (
        state = begun ∧ restored ∧ at_commit = commit ∧ at_onto = onto ∧ branch ≠ landed_as(commit)
      )
      | true → at_commit' = none ∧ at_onto' = none
      | false → (
        at_commit' = at_commit
        ∧ at_onto' = at_onto
        ∧ (at_landed' = at_landed ∨ (state = begun ∧ at_landed' = branch))
      )
    )
  rule r_a_start_with_no_record_forgets_what_never_moved must when drop_begun then (
      state = begun ⇒ at_commit' = none ∧ at_onto' = none
    )
  rule r_only_a_begin_moves_the_branch must when find ∨ end ∨ drop_begun then branch' = branch
  rule r_a_changes_land_stays_found_until_its_next_one must when find ∨ end ∨ drop_begun then (
      ¬ own ∧ state ≠ begun ⇒ at_commit' = at_commit ∧ at_onto' = at_onto ∧ at_landed' = at_landed
    )
```
tie: carries zhes04n6:src/journal.rs Writer::land
tie: carries zhes04n6:src/journal.rs Writer::moved_after_all
tie: carries zhes04n6:src/journal.rs Writer::moved_already
tie: carries zhes04n6:src/layouts/tooled.rs Local::rest_moved
tie: tests zhes04n6:src/tests.rs a_land_whose_host_ended_between_its_refs_is_read_back_as_landed_with_the_rest_moved

## A land that can be undone

```fair
machine land_steps over LandWrites.step on LandEvent initial checking terminal landed, refused, stale, failed, undone otherwise stay
  checking on checked { @on_branch, @in_the_way, @edited }
    | ¬ on_branch → stale
    | in_the_way ∨ edited → refused
    | else → moving_tracked
  checking on check_failed → failed
  moving_tracked on step_ended { @end }
    | end = StepEnd.done → moving_untracked do write_tracked
    | end = StepEnd.refused → refused
    | else → restoring do cut_tracked, fail_for(Unmoved.git_failed)
  moving_untracked on step_ended { @end }
    | end = StepEnd.done → hiding do write_files
    | else → restoring do write_files, fail_for(Unmoved.git_failed)
  hiding on step_ended { @end }
    | end = StepEnd.done → moving_refs do write_lines
    | else → restoring do fail_for(Unmoved.git_failed)
  moving_refs on refs_answered { @moved, @lost_race, @went_back, @branch_stays }
    | moved → landed do write_refs
    | lost_race → restoring do fail_for(Unmoved.lost_race)
    | went_back → restoring do fail_for(Unmoved.git_failed)
    | branch_stays → begun do cut_refs
    | else → restoring do cut_refs, fail_for(Unmoved.git_failed)
  restoring on step_ended { @end }
    | end = StepEnd.done ∧ why = Unmoved.lost_race → stale do take_back_files, take_back_lines
    | end = StepEnd.done → failed do take_back_files, take_back_lines
    | end = StepEnd.refused → unrestored do cut_tracked
    | else → begun do cut_restore
  moving_refs on process_ended { @refs_moved }
    | refs_moved → landed do write_refs
    | else → begun do cut_refs
  checking on process_ended → begun
  moving_tracked, restoring on process_ended → begun do cut_restore
  moving_untracked on process_ended → begun do write_files
  hiding on process_ended → begun do write_lines
  waits_for_undo on undo_asked { @end }
    | end = StepEnd.done → undone do take_back_what_is_known
    | else → stay do cut_restore
```
tie: carries w79wcdya:src/land.rs GitWriter::moving
tie: carries w79wcdya:src/land.rs GitWriter::restore

## Calls into a host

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

## How a change travels

```fair
enum ChangeStep = committed | read | planned | worked | judged | checked | landed | settled
```
```fair
const a_change_travels: list[ChangeStep] = [
  committed,
  read,
  planned,
  worked,
  judged,
  checked,
  landed,
  settled
]
```

## One change at a time

```fair
machine slot_moves over slot.phase on SlotEvent initial free otherwise stay
  free on span_read { @overridden }
    | ¬ overridden ∧ begun(flight) = none → reading do read_span(ReadingSpan {})
    | else → stay
  free on planned { @ask }
    | ended → stay
    | else → running do begin(ask)
  reading on reader_started { @room }
    | room ∧ ¬ span.opened ∧ ¬ span.given → stay do read_span(
          ReadingSpan { ...span, opened = true }
        )
    | else → stay
  reading on host_reads { @seen }
    | span.opened ∨ ¬ needs_no_reader(seen) → stay
    | else → free
  reading on reading_given → stay do read_span(ReadingSpan { ...span, given = true })
  reading on reading_checked { @holds }
    | ¬ span.given → stay
    | holds → free
    | else → stay do read_span(ReadingSpan { ...span, given = false })
  reading on reader_closed { @relaunched, @by_person }
    | span.given → stay do read_span(ReadingSpan { ...span, opened = false })
    | ¬ relaunched → free
    | by_person → stay do read_span(ReadingSpan {})
    | else → stay do read_span(ReadingSpan { relaunches = span.relaunches + 1 })
  reading on cancelled, overlapped → free
  reading on restarted → free do start_again
  running, dropped, conflicted on cancelled, overlapped
    | refuses(SlotChoice.set_aside, phase, flight) = none → free do owe_again
    | else → stay
  running, dropped, conflicted on input_lost
    | lands_change(flight) → free do move_flight(Flight.free), owe_again
    | else → free do owe_again
  free, running, dropped, conflicted on restarted → stay do start_again
  running on tasks_moved { @at }
    | lands_change(flight) ∨ tasks_done → stay
    | else → stay do note_tasks(tasks_are_done(at))
  free, reading, running, dropped, conflicted on built { @kind, @unchanged }
    | begun(flight) ≠ none ∨ (flight = Flight.refused_at ∧ kind ∉ JobCommitKind.of_slot) → stay
    | ¬ builds(kind, phase, tasks_done, paused) → stay
    | ¬ unchanged → stay do move_flight(Flight.under_way { begun = kind })
    | (
          kind ∈ JobCommitKind.of_slot
          ∨ (kind = JobCommitKind.revert ∧ phase ∈ PhaseKind.holding ∧ carries_edit)
        ) → free
    | else → stay
  free, reading, running, dropped, conflicted on land_ran { @end, @in_flight }
    | begun(flight) = none ∨ ¬ in_flight → stay
    | end ∈ { LandEnd.unrestored, LandEnd.failed } → stay do keep_begun
    | end ∈ { LandEnd.stale, LandEnd.unmoved } → stay do move_flight(Flight.free)
    | (
          end = LandEnd.landed
          ∧ (
            lands_change(flight)
            ∨ (begun(flight) = JobCommitKind.revert ∧ phase ∈ PhaseKind.holding ∧ carries_edit)
          )
        ) → free do move_flight(Flight.free)
    | end = LandEnd.landed → stay do move_flight(Flight.free)
    | lands_change(flight) → conflicted do note_dropped(phase = PhaseKind.dropped), move_flight(
          Flight.free
        )
    | else → stay do move_flight(Flight.refused_at)
  free, reading, running, dropped, conflicted on head_seen
    | flight = Flight.refused_at → stay do move_flight(Flight.free)
    | else → stay
  conflicted on chose { choice = rebuild, etc }
    | was_dropped → dropped
    | else → running
  running on chose { choice = drop, etc }
    | refuses(SlotChoice.drop, phase, flight) = none → dropped
    | else → stay
  running on chose { choice = land_accepted, @any_accepted }
    | (
          lands_part ∧ any_accepted ∧ refuses(SlotChoice.land_accepted, phase, flight) = none
        ) → stay do note_tasks(true)
    | else → stay
  running, dropped, conflicted on chose { choice = set_aside, etc }
    | refuses(SlotChoice.set_aside, phase, flight) = none → free do owe_again
    | else → stay
  free, reading, running, dropped, conflicted on held_work { @held } → stay do hold_work(held)
  free, reading, running, dropped, conflicted on finished
    | begun(flight) ≠ none → stay
    | else → free do end_job
  rule r_a_change_lands_from_its_own_phase must then (
      (begun(flight) = JobCommitKind.change ⇒ phase = PhaseKind.running ∧ tasks_done)
      ∧ (begun(flight) = JobCommitKind.drop ⇒ phase = PhaseKind.dropped)
    )
  rule r_one_land_runs must when begun(flight) ≠ none ∧ begun(flight') ≠ none then (
      begun(flight') = begun(flight)
    )
  rule r_a_landing_change_stays must when lands_change(flight) ∧ lands_change(flight') then (
      phase' = phase
    )
  rule r_a_dropped_change_never_writes_files must when (
      phase = PhaseKind.dropped ∨ (phase = PhaseKind.conflicted ∧ was_dropped)
    ) then phase' ≠ PhaseKind.running
  rule r_a_refused_change_waits_for_a_person must when (
      lands_change(flight) ∧ land_ran { end = refused, in_flight = true }
    ) then phase' = PhaseKind.conflicted ∧ flight' = Flight.free
  rule r_a_pause_lands_no_change must when (
      paused ∧ paused' ∧ ¬ lands_change(flight)
    ) then ¬ lands_change(flight')
  rule r_a_job_never_ends_mid_land must when ended' ∧ ¬ ended then begun(flight) = none
  rule r_a_given_reading_goes_only_to_its_check must when (
      reading_given ∨ reader_closed ∨ reader_started
    ) then phase = PhaseKind.reading ∧ span.given ⇒ phase' = PhaseKind.reading ∧ span'.given
  rule r_an_aside_owes_its_ask_again must when cancelled ∨ overlapped ∨ input_lost ∨ chose then (
      phase ∈ PhaseKind.holding ∧ phase' = PhaseKind.free ⇒ ask_owed'
    )
  rule r_a_reader_starts_on_unread_commits must when (
      phase' = PhaseKind.reading ∧ phase ≠ phase'
    ) then span' = ReadingSpan {} ∧ begun(flight) = none
  rule r_overridden_commits_need_no_reader must when (
      span_read { @overridden } ∧ phase = PhaseKind.free
    ) then phase' = PhaseKind.reading ⇔ ¬ overridden ∧ begun(flight) = none
  rule r_one_reader_opens must when reader_started { @room } ∧ phase = PhaseKind.reading then (
      span'.opened ⇔ span.opened ∨ (room ∧ ¬ span.given)
    )
  rule r_a_reading_waits_to_be_checked must when (
      reading_given ∧ phase = PhaseKind.reading
    ) then span'.given
  rule r_a_refused_reading_is_given_again must when (
      reading_checked { @holds } ∧ phase = PhaseKind.reading ∧ span.given
    ) then (
      match holds
      | true → phase' = PhaseKind.free
      | false → phase' = PhaseKind.reading ∧ ¬ span'.given ∧ span'.opened = span.opened
    )
  rule r_a_lost_reader_is_counted must when (
      reader_closed { @relaunched, @by_person } ∧ phase = PhaseKind.reading
    ) then (
      match (span.given, relaunched, by_person)
      | (true, _, _) → span'.given ∧ ¬ span'.opened
      | (_, false, _) → phase' = PhaseKind.free
      | (_, _, true) → ¬ span'.opened ∧ span'.relaunches = 0
      | _ → ¬ span'.opened ∧ span'.relaunches = span.relaunches + 1
    )
  rule r_what_is_built_lands must when (
      built { @kind, unchanged = false }
      ∧ (flight = Flight.free ∨ (flight = Flight.refused_at ∧ kind ∈ JobCommitKind.of_slot))
      ∧ builds(kind, phase, tasks_done, paused)
    ) then flight' = Flight.under_way { begun = kind }
  rule r_a_build_that_changes_nothing_ends_the_change must when (
      built { @kind, unchanged = true }
      ∧ (flight = Flight.free ∨ (flight = Flight.refused_at ∧ kind ∈ JobCommitKind.of_slot))
      ∧ builds(kind, phase, tasks_done, paused)
    ) then (
      flight' = flight
      ∧ (
        match (
          kind ∈ JobCommitKind.of_slot
          ∨ (kind = JobCommitKind.revert ∧ phase ∈ PhaseKind.holding ∧ carries_edit)
        )
        | true → phase' = PhaseKind.free
        | false → phase' = phase
      )
    )
  rule r_a_refused_own_land_waits_for_head must when (
      flight = Flight.refused_at ∧ begun(flight') ≠ none
    ) then lands_change(flight')
  rule r_a_build_that_changes_nothing_ends_no_refusal must when (
      built { unchanged = true } ∨ chose ∨ cancelled ∨ overlapped ∨ input_lost
    ) then flight = Flight.refused_at ⇒ flight' = flight
  rule r_a_new_head_ends_a_refusal must when head_seen then flight' ≠ Flight.refused_at
  rule r_a_land_that_ran_is_over must when (
      land_ran { @end, in_flight = true } ∧ begun(flight) ≠ none
    ) then (
      (begun(flight') ≠ none ⇔ end ∈ { LandEnd.unrestored, LandEnd.failed })
      ∧ (flight' = Flight.refused_at ⇔ end = LandEnd.refused ∧ ¬ lands_change(flight))
    )
  rule r_a_word_on_another_land_moves_nothing must when land_ran { in_flight = false } then (
      flight' = flight ∧ phase' = phase
    )
  rule r_a_landed_change_leaves_the_slot must when (
      land_ran { end = landed, in_flight = true } ∧ begun(flight) ≠ none ∧ phase ∈ PhaseKind.holding
    ) then (
      phase' = PhaseKind.free
      ⇔ lands_change(flight) ∨ (begun(flight) = JobCommitKind.revert ∧ carries_edit)
    )
  rule r_a_conflict_remembers_a_drop must when phase' = PhaseKind.conflicted ∧ phase ≠ phase' then (
      was_dropped' ⇔ phase = PhaseKind.dropped
    )
  rule r_a_change_is_done_when_its_tasks_say must when (
      tasks_moved { @at } ∧ phase = PhaseKind.running ∧ ¬ lands_change(flight) ∧ ¬ tasks_done
    ) then tasks_done' ⇔ tasks_are_done(at)
  rule r_a_person_may_land_what_is_accepted must when (
      chose { choice = land_accepted, @any_accepted }
      ∧ phase = PhaseKind.running
      ∧ ¬ lands_change(flight)
    ) then tasks_done' ⇔ tasks_done ∨ (lands_part ∧ any_accepted)
  rule r_an_ended_job_begins_no_change must when ended ∧ phase = PhaseKind.free then (
      phase' ≠ PhaseKind.running
    )
  rule r_the_host_reads_only_what_no_reader_has must when (
      host_reads { @seen } ∧ phase = PhaseKind.reading
    ) then (
      (phase' = PhaseKind.free ⇒ ¬ span.opened ∧ seen.only_design_text ∧ seen.both_ends_read)
      ∧ (needs_no_reader(seen) ∧ ¬ span.opened ⇒ phase' = PhaseKind.free)
    )
```
tie: carries 8gcqzn8f:src/change.rs Carrying::begin
tie: carries 8gcqzn8f:src/change.rs Carrying::change_landing
tie: carries 8gcqzn8f:src/change.rs Carrying::in_slot
tie: carries 8gcqzn8f:src/change.rs Carrying::running
tie: carries 8gcqzn8f:src/change.rs Carrying::slot_change
tie: carries 8gcqzn8f:src/job.rs Lands::change_lost
tie: carries 8gcqzn8f:src/land.rs Carrying::aside
tie: carries 8gcqzn8f:src/land.rs Carrying::change_landed
tie: carries 8gcqzn8f:src/land.rs Carrying::conflicted
tie: carries 8gcqzn8f:src/land.rs Carrying::free_seats
tie: carries 8gcqzn8f:src/look.rs Carrying::open_reader
tie: carries 8gcqzn8f:src/look.rs Carrying::take_span
tie: carries 8gcqzn8f:src/own.rs Carrying::begin_land
tie: carries 8gcqzn8f:src/own.rs Carrying::land_ran
tie: carries 8gcqzn8f:src/own.rs Carrying::record_moved
tie: carries 8gcqzn8f:src/reading.rs Carrying::drop_reading
tie: carries 8gcqzn8f:src/reading.rs Carrying::drop_reading_for_person
tie: carries 8gcqzn8f:src/reading.rs Carrying::read_span
tie: carries 8gcqzn8f:src/reading.rs Carrying::reading_refused
tie: carries 8gcqzn8f:src/reading.rs Carrying::relaunch_reading
tie: carries 8gcqzn8f:src/reading.rs SpanNext
tie: carries 8gcqzn8f:src/slot.rs Carrying::clear_slot
tie: carries 8gcqzn8f:src/slot.rs Move::cancel
tie: carries 8gcqzn8f:src/slot.rs Move::finish
tie: carries 8gcqzn8f:src/slot.rs Move::landed
tie: carries 8gcqzn8f:src/slot.rs Move::pause
tie: carries 8gcqzn8f:src/slot.rs Move::reading
tie: carries 8gcqzn8f:src/slot.rs Move::seen
tie: carries 8gcqzn8f:src/slot.rs Move::session_ended
tie: carries 8gcqzn8f:src/slot.rs Move::started
tie: carries 8gcqzn8f:src/state.rs SavedCarrying::restore
tie: tests 8gcqzn8f:src/stories/mod.rs a_dropped_change_discards_its_results_and_lands_only_its_rows_and_a_refused_land_waits_on_a_person
tie: tests 8gcqzn8f:src/stories/mod.rs relaunch_reading_leaves_free_slot_unmoved_and_ended_reader_keeps_returned_reading
tie: tests 8gcqzn8f:src/stories/mod.rs a_land_of_the_ids_rows_git_refuses_waits_until_the_person_puts_their_edit_of_the_table_back
tie: tests 8gcqzn8f:src/stories/mod.rs a_change_ended_landing_what_it_accepted_lands_those_results_and_leaves_the_unfinished_task_owed
tie: tests 8gcqzn8f:src/stories/mod.rs move_started_after_finish_resumes_cleanly_by_the_one_ended_flag

## One claim on a checkout

```fair
machine claim_lifecycle over ClaimFile.phase on ClaimEvent initial unclaimed for c ∈ claims
  open on take { @taker, @written, @cleared }
    | written → held do take_lock(c, taker), write_ignore(c), write_mark(c, false)
    | cleared → unclaimed do write_ignore(c), clear_record(c)
    | else → stay do cut_mark(c)
  locked on take → stay
  locked on mark { @restarting, @written }
    | written ∧ restarting → restarting do write_mark(c, true)
    | written → held do write_mark(c, false)
    | else → stay do cut_mark(c)
  locked on release { @cleared }
    | cleared → unclaimed do clear_record(c), unlock(c)
    | else → stale do unlock(c)
  locked on holder_exits_or_execs { @writing }
    | writing → stale do stop_in_a_mark(c), unlock(c)
    | else → stale do unlock(c)
  open on mark, release → refuse
  open on holder_exits_or_execs → stay
```
tie: carries gca7t70w:src/claim.rs <Claim as Drop>::drop
tie: tests gca7t70w:tests/checkout.rs one_process_holds_a_checkouts_claim_which_says_when_it_restarts_and_frees_on_drop

## One owner of the state

```fair
machine owner_turn over Owner.state on OwnerEvent initial serving terminal stopped
  serving on input → serving do apply, save, publish, append_log, carry_events, start_work, reply
  serving on finished → stopped do apply, publish, reply
  serving on work_panicked → stopped do apply, save, publish, append_log, reply
  serving on dropped → stopped
  rule r_work_starts_after_the_save_of_the_move_that_asked_for_it must then started ≤ saved
  rule r_a_crash_leaves_no_unknown_work must when process_event.crashed then started' ≤ saved'
  rule r_work_whose_save_failed_starts_with_the_next_that_holds must when input then (
      ¬ save_failed' ⇒ started' = moved'
    )
  rule r_work_that_panicked_leaves_no_job_waiting_on_it must when work_panicked then (
      state' = stopped
    )
  rule r_a_failed_save_is_said must then save_failed ⇒ said_unsaved
  rule r_the_last_call_is_answered must when finished ∧ state = serving then replied' = moved + 1
  rule r_a_caller_reads_what_its_call_moved_unless_a_save_failed must when input then (
      save_failed' ∨ replied' ≤ shown'
    )
  rule r_an_event_is_heard_once_it_is_kept must then heard ≤ logged
```
tie: carries 2j0w16be:src/error.rs <WorkPanicked as Fails>::failure
tie: carries 2j0w16be:src/error.rs WorkPanicked
tie: carries 2j0w16be:src/error.rs WorkPanicked::of
tie: carries 2j0w16be:src/host/lanes.rs Lane::op
tie: carries 2j0w16be:src/host/mod.rs Host::drained
tie: carries 2j0w16be:src/host/mod.rs Host::poke
tie: carries 2j0w16be:src/host/mod.rs Host::poke_sent
tie: carries 2j0w16be:src/host/owner.rs <Calls as Drop>::drop
tie: carries 2j0w16be:src/host/owner.rs Calls::drained
tie: carries 2j0w16be:src/host/owner.rs Calls::observe
tie: carries 2j0w16be:src/host/owner.rs Calls::observe_checks_at
tie: carries 2j0w16be:src/host/owner.rs Owner::run
tie: carries 2j0w16be:src/host/owner.rs Owner::settled
tie: carries 2j0w16be:src/host/owner.rs Owner::spawn
tie: carries 2j0w16be:src/host/owner.rs Owner::when_drained

## One result for each check

```fair
machine asked_run over AskedRun.stand on RunEvent initial queued terminal done
  queued on begins
    | in_process → reading
    | else → stay
  queued on slot_free { @is_first }
    | pool_stopped ∧ ¬ in_process → done do tell(stopped_end(in_process, pool_stopped))
    | is_first ∧ ¬ in_process ∧ slot.room(slots) → placed do slot.claim(slots)
    | else → stay
  queued on unset { @why } → done do tell(CheckEnd.no_verdict { why })
  placed on staged
    | ¬ builds → running
    | else → stay
  placed on target_ready
    | builds → running do hold_target
    | else → stay
  placed on unset { @why } → done do leave_slot, tell(CheckEnd.no_verdict { why })
  running on target_left → stay do leave_target
  reading on ends { @end } → done do tell(end)
  running on ends { @end } → done do leave_slot, tell(end)
  queued, reading on asked_again
    | ¬ pool_stopped → stay do one_more_asks
    | else → done do tell(stopped_end(in_process, pool_stopped))
  placed, running on asked_again
    | ¬ pool_stopped → stay do one_more_asks
    | else → abandoned do tell(stopped_end(in_process, pool_stopped))
  queued, reading on stopped_by_a_person → withdrawn
  placed, running on stopped_by_a_person → stopping
  joinable on pool_stop → stay do stop_pool
  withdrawn, stopping on pool_stop → stay do stop_pool
  withdrawn on ends { @end } → done do tell(end)
  stopping on ends { @end } → done do leave_slot, tell(end)
  withdrawn on unset { @why } → done do tell(CheckEnd.no_verdict { why })
  stopping on unset { @why } → done do leave_slot, tell(CheckEnd.no_verdict { why })
  stopping on target_left → stay do leave_target
  withdrawn on asked_again, stop_wait_over → done do tell(stopped_end(in_process, pool_stopped))
  stopping on asked_again, stop_wait_over → abandoned do tell(stopped_end(in_process, pool_stopped))
  queued, reading, withdrawn on thread_lost → done do tell(
      CheckEnd.no_verdict { why = NoVerdict.unheard }
    )
  placed, running, stopping on thread_lost → done do leave_slot, tell(
      CheckEnd.no_verdict { why = NoVerdict.unheard }
    )
  abandoned on ends, unset, thread_lost → done do leave_slot
  abandoned on target_left → stay do leave_target
  queued on staged, target_ready, target_left, ends, stop_wait_over → stay
  reading on begins, slot_free, staged, target_ready, target_left, unset, stop_wait_over → stay
  running on begins, slot_free, staged, target_ready, unset, stop_wait_over → stay
  placed on begins, slot_free, target_left, ends, stop_wait_over → stay
  withdrawn on begins, slot_free, staged, target_ready, target_left, stopped_by_a_person → stay
  stopping, abandoned on target_ready
    | builds → stay do hold_target
    | else → stay
  stopping on begins, slot_free, staged, stopped_by_a_person → stay
  abandoned on begins, slot_free, staged, stop_wait_over → stay
  abandoned on asked_again, stopped_by_a_person, pool_stop → stay
  rule every_asker_hears_exactly_once must then told = 1 ⇔ stand ∈ Stand.told_of
  rule what_is_told_is_kept must then told = 1 ⇔ heard ≠ none
  rule a_program_runs_only_in_a_slot_it_holds must then stand ∈ Stand.in_a_slot ⇒ slots.held ≥ 1
  rule a_slot_is_given_back_once must when stand ∈ Stand.in_a_slot ∧ ends then (
      stand' = done ⇒ slots.held' = slots.held - 1
    )
  rule a_build_starts_only_with_the_target must when staged then (
      stand' = running ∧ stand = placed ⇒ ¬ builds
    )
  rule the_target_is_held_only_in_a_slot must then holds_target ⇒ stand ∈ Stand.in_a_slot
  rule slots_go_in_the_order_of_the_asks must when slot_free { @is_first } then (
      stand' = placed ∧ stand = queued ⇒ is_first
    )
  rule a_stopped_pool_gives_no_slot must then slots.held' > slots.held ⇒ ¬ pool_stopped
  rule nobody_joins_a_stopped_run must when asked_again then (
      askers' ≠ askers ⇒ stand ∈ Stand.joinable ∧ ¬ pool_stopped
    )
  rule a_stop_is_heard_in_time must when stopped_by_a_person then (
      ◇≤ stop_heard_by · stand ∈ { abandoned, done }
    )
```
tie: carries 860n9f0w:src/checks.rs <Running as Drop>::drop
tie: carries 860n9f0w:src/checks.rs Checks::design_of
tie: carries 860n9f0w:src/checks.rs Checks::end_stopped
tie: carries 860n9f0w:src/checks.rs Checks::ended
tie: carries 860n9f0w:src/checks.rs Checks::free_slot
tie: carries 860n9f0w:src/checks.rs Checks::in_slot
tie: carries 860n9f0w:src/checks.rs Checks::run
tie: carries 860n9f0w:src/checks.rs Checks::run_declared
tie: carries 860n9f0w:src/checks.rs Checks::run_programs
tie: carries 860n9f0w:src/checks.rs Checks::start
tie: carries 860n9f0w:src/checks.rs Checks::stop
tie: carries 860n9f0w:src/checks.rs Checks::stop_all
tie: carries 860n9f0w:src/checks.rs Checks::take_slot
tie: carries 860n9f0w:src/checks.rs Checks::tell_stopped
tie: carries 860n9f0w:src/checks.rs Checks::wait_unread
tie: carries 860n9f0w:src/checks.rs Queue::last_in_line
tie: carries 860n9f0w:src/checks.rs Running
tie: carries 860n9f0w:src/checks.rs Running::run
tie: carries 860n9f0w:src/checks.rs on_thread
tie: tests 860n9f0w:src/checks.rs tests::a_stopped_check_whose_program_goes_on_still_ends_for_who_waits_on_it
tie: tests 860n9f0w:src/checks.rs tests::checks_take_a_slot_in_the_order_they_asked_and_one_that_waits_for_it_can_be_stopped
tie: tests 860n9f0w:src/checks.rs tests::reasking_a_check_between_ended_and_running_drop_keeps_the_new_run_and_its_verdict
tie: tests 860n9f0w:src/checks.rs tests::a_hearer_that_fails_takes_no_verdict_from_who_asks_after_a_stop

## Plans and tasks

```fair
machine task_moves over task_run.state on TaskEvent initial waiting terminal accepted, unfinished otherwise stay
  waiting on stepped { outcome = no_question } → accepted do close_task
  waiting on stepped { outcome = settled } → settled do note_read(false)
  waiting on stepped { outcome = needs_worker { @edits } } → needs_seat do leave_with(edits)
  waiting on stepped { outcome = broke } → stuck do stick_on(StuckOn.broke, false)
  needs_seat on seated { @seat } → working do take_seat(seat), note_read(false)
  working on handed_back { @edits } → handed do submit(edits)
  settled, handed on judged { verdict = holds } → accepted do close_task
  settled, handed on judged { verdict = stuck } → stuck do stick_on(StuckOn.judged, false)
  handed on judged { verdict = sent_back }
    | escalates(task_run) → needs_seat do escalate, leave_with(kept ∨ left)
    | send_backs + 1 ≥ TASK_SEND_BACKS → stuck do count_send_back, stick_on(StuckOn.repeats, false)
    | seat ≠ none → working do count_send_back, work_on
    | else → needs_seat do count_send_back, leave_with(kept ∨ left)
  settled, handed on blocked { @cycle }
    | reblocks ≥ UPSTREAM_BLOCKS → stuck do stick_on(StuckOn.judged, false)
    | cycle → stuck do count_reblock, stick_on(StuckOn.judged, false)
    | else → waiting do count_reblock, leave_with(kept ∨ left)
  can_stick on read_fails { @files_at_fault }
    | files_at_fault ∨ read_failed → stuck do stick_on(StuckOn.failed, false)
    | else → stay do note_read(true)
  handed on seat_closed → stay do take_seat(none)
  working on seat_closed { how = stick, @edits } → stuck do stick_on(StuckOn.unlaunched, edits)
  working on seat_closed { how = ended, @edits, @submitted }
    | ¬ submitted ∧ unsubmitted + 1 ≥ UNSUBMITTED_SESSIONS → stuck do count_session(
          false
        ), stick_on(StuckOn.unsubmitted, edits)
    | else → stuck do count_session(submitted), stick_on(StuckOn.ended, edits)
  working on seat_closed {
      how = relaunch { @by_person, @again_from_steps, @ran, @names_model },
      @edits,
      @submitted
    }
    | kept ∨ edits ∨ again_from_steps → waiting do count_session(submitted ∨ ¬ ran), count_relaunch(
          by_person
        ), leave_with(kept ∨ edits), pin_model(names_model)
    | else → needs_seat do count_session(submitted ∨ ¬ ran), count_relaunch(by_person), leave_with(
          false
        ), pin_model(names_model)
  stuck on retried { @from, @moved, @model } → waiting do start_afresh(from, moved), pin_model(
      model ≠ none
    )
  open on change_ends_with_accepted → unfinished do close_task
  rule r_a_seat_is_held_only_to_work must then (
      (seat ≠ none ⇒ state ∈ { TaskState.working, TaskState.handed })
      ∧ (state = TaskState.working ⇒ seat ≠ none)
    )
  rule r_no_result_enters_unjudged must when state' = TaskState.accepted ∧ state ≠ state' then (
      state ∈ TaskState.judged ∨ state = TaskState.waiting
    )
  rule r_a_worker_never_loops must then (
      send_backs ≤ TASK_SEND_BACKS
      ∧ escalations ≤ MODEL_ESCALATIONS
      ∧ reblocks ≤ UPSTREAM_BLOCKS
      ∧ (state ≠ TaskState.stuck ⇒ send_backs < TASK_SEND_BACKS)
    )
  rule r_a_send_back_is_counted must when (
      judged { verdict = sent_back } ∧ state = TaskState.handed
    ) then (
      match state'
      | TaskState.stuck → send_backs' = TASK_SEND_BACKS
      | _ → send_backs' = send_backs + 1 ∨ (send_backs' = 0 ∧ escalations' = escalations + 1)
    )
  rule r_only_a_result_that_waits_holds_what_its_worker_left must then (
      left ⇒ state = TaskState.handed
    )
  rule r_no_edit_a_worker_handed_back_is_lost must when (
      (left ∨ kept) ∧ state = TaskState.handed
    ) then (
      match state'
      | TaskState.handed → left' = left ∧ kept' = kept
      | TaskState.working → seat' = seat
      | TaskState.closed → true
      | _ → kept'
    )
  rule r_a_parked_worker_keeps_its_edits must when blocked ∧ state ∈ TaskState.judged then (
      kept' ⇔ kept ∨ left
    )
  rule r_a_changed_task_forgives_the_machine must when state' ≠ state then ¬ read_failed'
  rule r_a_sent_back_edit_is_kept must when (
      judged { verdict = sent_back } ∧ state = TaskState.handed
    ) then kept' ⇔ kept ∨ (left ∧ state' ≠ TaskState.working)
  rule r_a_relaunched_worker_starts_from_its_edits must when (
      seat_closed { @edits, @how } ∧ state = TaskState.working ∧ how is SeatClose.relaunch
    ) then (kept' ⇔ kept ∨ edits) ∧ (kept' ⇒ state' = TaskState.waiting)
  rule r_a_session_that_never_ran_is_not_counted must when (
      seat_closed { @how }
      ∧ state = TaskState.working
      ∧ how is SeatClose.relaunch { ran = false, etc }
    ) then unsubmitted' = unsubmitted
  rule r_a_model_a_person_names_is_never_escalated_past must when pinned_model then (
      pinned_model' ∧ escalations' = escalations
    )
  rule r_a_retry_on_a_named_model_pins_it must when (
      retried { @model } ∧ state = TaskState.stuck ∧ model ≠ none
    ) then pinned_model'
  rule r_a_worker_that_edits_starts_from_what_it_left must when (
      stepped { outcome = needs_worker { @edits } } ∧ state = TaskState.waiting
    ) then kept' ⇔ edits
  rule r_a_worked_seat_never_empties_a_result must when (
      seat_closed ∧ state = TaskState.handed
    ) then state' = TaskState.handed ∧ seat' = none
  rule r_a_machines_fault_is_forgiven_once must when (
      read_fails { @files_at_fault } ∧ state ∈ TaskState.can_stick
    ) then state' = TaskState.stuck ⇔ files_at_fault ∨ read_failed
  rule r_idle_sessions_come_to_a_person must when (
      seat_closed { how = ended, @submitted } ∧ state = TaskState.working
    ) then on_why' = StuckOn.unsubmitted ⇔ ¬ submitted ∧ unsubmitted + 1 ≥ UNSUBMITTED_SESSIONS
  rule r_a_stuck_task_says_why must then on_why ≠ none ⇔ state = TaskState.stuck
  rule r_edits_outlive_a_failure must when kept ∧ state' = TaskState.stuck then kept'
  rule r_a_task_stuck_on_its_result_keeps_what_the_worker_left must when (
      judged { verdict = stuck } ∧ state ∈ TaskState.judged
    ) then kept' ⇔ kept ∨ left
  rule r_a_task_stuck_on_its_session_keeps_what_the_worker_left must when (
      seat_closed { @edits } ∧ state = TaskState.working
    ) then kept' ⇔ kept ∨ edits
  rule r_a_stuck_task_waits_for_a_choice must when state = TaskState.stuck ∧ state' ≠ state then (
      state' ∈ { TaskState.waiting, TaskState.unfinished }
    )
```
tie: carries 8gcqzn8f:src/look.rs Carrying::read_failed
tie: carries 8gcqzn8f:src/look.rs Carrying::take_blocked
tie: carries 8gcqzn8f:src/look.rs Carrying::take_judged
tie: carries 8gcqzn8f:src/look.rs tell
tie: carries 8gcqzn8f:src/slot.rs Carrying::reopen
tie: carries 8gcqzn8f:src/slot.rs Carrying::seat_holding
tie: carries 8gcqzn8f:src/slot.rs Carrying::task_start
tie: carries 8gcqzn8f:src/slot.rs Move::handed
tie: carries 8gcqzn8f:src/slot.rs Move::reported
tie: carries 8gcqzn8f:src/slot.rs Move::stage_ties
tie: carries 8gcqzn8f:src/task.rs Carrying::accept
tie: carries 8gcqzn8f:src/task.rs Carrying::accept_holds
tie: carries 8gcqzn8f:src/task.rs Carrying::block_on_upstream
tie: carries 8gcqzn8f:src/task.rs Carrying::deliver_woke_notes
tie: carries 8gcqzn8f:src/task.rs Carrying::grow
tie: carries 8gcqzn8f:src/task.rs Carrying::hand
tie: carries 8gcqzn8f:src/task.rs Carrying::handed_edits
tie: carries 8gcqzn8f:src/task.rs Carrying::make_room
tie: carries 8gcqzn8f:src/task.rs Carrying::make_room_beside
tie: carries 8gcqzn8f:src/task.rs Carrying::ready
tie: carries 8gcqzn8f:src/task.rs Carrying::retries_for_person
tie: carries 8gcqzn8f:src/task.rs Carrying::retries_read
tie: carries 8gcqzn8f:src/task.rs Carrying::retry
tie: carries 8gcqzn8f:src/task.rs Carrying::schedule
tie: carries 8gcqzn8f:src/task.rs Carrying::seat_closed
tie: carries 8gcqzn8f:src/task.rs Carrying::seated
tie: carries 8gcqzn8f:src/task.rs Carrying::sent_back
tie: carries 8gcqzn8f:src/task.rs Carrying::stepped
tie: carries 8gcqzn8f:src/task.rs Carrying::stick
tie: carries 8gcqzn8f:src/task.rs TaskRun::closed_unsubmitted
tie: carries 8gcqzn8f:src/task.rs TaskRun::enter
tie: carries 8gcqzn8f:src/task.rs TaskRun::hand
tie: carries 8gcqzn8f:src/task.rs TaskRun::held_edits
tie: carries 8gcqzn8f:src/task.rs TaskRun::note
tie: carries 8gcqzn8f:src/task.rs TaskRun::reseat
tie: carries 8gcqzn8f:src/task.rs TaskRun::send_back
tie: carries 8gcqzn8f:src/task.rs TaskRun::state
tie: carries 8gcqzn8f:src/task.rs TaskRun::stick
tie: carries 8gcqzn8f:src/task.rs TaskRun::unsubmitted_at_bound
tie: carries 8gcqzn8f:src/task.rs TaskRun::wait_with
tie: carries 8gcqzn8f:src/task.rs TaskRun::waiting
tie: carries 8gcqzn8f:src/task.rs granted_edits
tie: carries 8gcqzn8f:src/task.rs said_stuck
tie: carries 8gcqzn8f:src/task.rs stuck_verdict
tie: tests 8gcqzn8f:src/stories/mod.rs a_result_sent_back_is_told_by_its_hand_back_and_kept_until_the_next_is_handed
tie: tests 8gcqzn8f:src/stories/mod.rs a_task_its_judge_leaves_stuck_steps_again_on_a_retry
```fair
pub opaque record Plan {
  stages: list[PlanStage],
  units: map[LayerUnit, WorkUnit],
  unrealized: map[LayerUnit, NonNeg] = {},
  carried: set[LayerUnit] = {},
  tiles: list[PlanTile],
  reads: map[LayerUnit, Reads],
  held: set[LayerUnit] = {},
  behind: set[LayerUnit] = {},
  rows_read: set[StageKey],
  reworks: list[RepoPath]
} where ∀ a, b ∈ tiles · a.key = b.key ⇒ a = b
  pub op `of`(ask: PlanAsk, works: Works) → Result[(Plan, NewTasks), ScheduleError]
    rule a_plan_fails_only_where_a_layer_does must then (
          result is Result.err ⇔ layer_fails(ask, works)
        )
    rule a_plan_reads_its_works must then (
          ∀ made ∈ made_by(result)
          · reads_works(ask, works, made.0) ∧ reads_orders(works, made.0, made.1)
        )
    rule a_plan_s_tiles_are_cut_by_the_one_rule must then (
          ∀ made ∈ made_by(result) · tiles_are_cut(ask, works, made.0)
        )
    rule every_unit_is_in_one_tile_and_earlier_layers_come_first must then (
          ∀ made ∈ made_by(result) · tiles_hold_the_work(works, made.0)
        )
    rule each_tile_has_the_tasks_its_units_owe must then (
          ∀ made ∈ made_by(result) · plans_its_tiles(ask, works, made.0, made.1)
        )
    rule each_stage_carries_its_hand_edits_back_once must then (
          ∀ made ∈ made_by(result) · plans_its_edits(ask, works, made.0, made.1)
        )
    rule tasks_are_linked_by_the_one_order must then (
          ∀ made ∈ made_by(result) · linked(made.0, made.1)
        )
    rule every_task_waits_to_start must then (
          ∀ made ∈ made_by(result) · ∀ n ∈ made.1.links.nodes · n.slot = TaskSlot.waiting
        )
  pub op tile_of(self, task: Task) → PlanTile? = first(
      each tile ∈ self.tiles where tile.key = task.tile · tile
    )
    rule a_key_names_one_tile must then ∀ tile ∈ self.tiles · tile.key = task.tile ⇒ result = tile
    via upto { size = 3 }
  pub op units_of(self, id: TaskId, tasks: PlanTasks) → set[LayerUnit] = (
      match (placed(self, id, tasks), tasks.task(id))
      | (@one, _) when one ≠ none → written_units(self, one)
      | (none, @task) when task ≠ none → (
        each u ∈ sets.set_of(task.stale) · LayerUnit { stage = task.tile.of, unit = u }
      )
      | (_, _) → {}
    )
  pub op has_work(self, id: TaskId, tasks: PlanTasks) → bool = (
      match tasks.task(id)
      | none → false
      | @task → task.audit ≠ none ∨ ((task.stale ≠ [] ∨ task.follows) ∧ self.units_of(id, tasks) ≠ {})
    )
  pub op upstream_changed(
      self,
      id: TaskId,
      changed: set[RepoPath],
      rows_wake: set[LayerUnit],
      tasks: PlanTasks
    ) → bool = follower_has_work(self, id, changed, rows_wake, tasks)
  pub op settled(self, last: list[SettledTile]) → list[SettledTile]
    rule settled_tiles_outlive_a_plan_that_cut_none_of_their_stage must then settles(
          self,
          last,
          result
        )
  pub op saved(self) → SavedPlan = SavedPlan { tiles = self.tiles }
  pub op candidate_tiles_for_paths(self, paths: list[RepoPath], own: PlanTile) → set[TileKey] = (
      each pair ∈ heard_on(self, own, paths) · pair.0
    )
  pub op has_written_seam_owner(self, path: RepoPath, own: PlanTile) → bool = (
      ∃ o ∈ owners(self) · written_seam(self, o, own, path)
    )
  pub op same_deliverable_sibling_paths(
      self,
      paths: list[RepoPath],
      own: Placed,
      grant: list[RepoEntry],
      g: TaskGraph
    ) → list[RepoPath] = sets.dedupe(
      each path ∈ paths
      where ¬ granted(grant, path) ∧ (∃ o ∈ owners(self) · answers_first(self, o, own, path, g))
      · path
    )
  pub op intra_change_followup_paths(
      self,
      paths: list[RepoPath],
      own: Placed,
      grant: list[RepoEntry],
      growth: Growth,
      g: TaskGraph
    ) → list[RepoPath] = sets.dedupe(
      each path ∈ paths
      where (
        ¬ granted(grant, path)
        ∧ (∃ o ∈ owners(self) · followed_up(self, o, own, path, scheduled(self, own, g, growth)))
      )
      · path
    )
  pub op finding_growth(
      self,
      paths: list[RepoPath],
      after: TaskId,
      own: PlanTile,
      tasks: PlanTasks
    ) → Growth
    rule finding_growth_wakes_each_writer_but_the_teller must then (
          finding_wakes(self, own, paths, after, queued(tasks), result.wakes)
          ∧ result.born = {}
          ∧ rereads_what_waits(self, result, tasks)
        )
  pub op add_all_downstream_sibling_wakes(
      self,
      paths: list[RepoPath],
      after: TaskId,
      own: PlanTile,
      allowed: set[TileKey]
    ) → Growth?
    rule siblings_wake_for_every_path_or_not_at_all must then (
          match result
          | none → ¬ all_heard(self, own, paths, allowed)
          | @growth → (
            all_heard(self, own, paths, allowed)
            ∧ wakes_alone(growth)
            ∧ wakes_after(
              growth.wakes,
              each pair ∈ heard_on(self, own, paths) where pair.0 ∈ allowed · pair,
              TaskWhy.found,
              after
            )
          )
        )
  pub op add_downstream_sibling_wakes(
      self,
      paths: list[RepoPath],
      after: TaskId,
      own: PlanTile
    ) → Growth
    rule a_sibling_is_woken_whatever_the_other_paths_find must then (
          wakes_alone(result)
          ∧ wakes_after(result.wakes, heard_on(self, own, paths), TaskWhy.found, after)
        )
  pub op add_cross_kind_finding_wakes(
      self,
      paths: list[RepoPath],
      after: TaskId,
      own: PlanTile
    ) → Growth?
    rule every_unit_of_another_kind_that_writes_a_path_wakes_or_none_does must then (
          match result
          | none → ¬ all_of_another_kind(self, own, paths)
          | @growth → (
            all_of_another_kind(self, own, paths)
            ∧ wakes_alone(growth)
            ∧ wakes_after(
              growth.wakes,
              on_tiles(self, writers_of_another_kind(self, own, paths), none),
              TaskWhy.found,
              after
            )
          )
        )
  pub op add_stage_missing_coverage_wakes(
      self,
      stage: StageKey,
      cited: set[LayerUnit],
      near: set[LayerUnit],
      after: TaskId
    ) → Growth?
    rule missing_coverage_wakes_the_tiles_it_cites_else_those_near must then (
          match result
          | none → covering(self, stage, cited, near) = {}
          | @growth → (
            covering(self, stage, cited, near) ≠ {}
            ∧ wakes_alone(growth)
            ∧ wakes_after(growth.wakes, covering(self, stage, cited, near), TaskWhy.found, after)
          )
        )
  pub op add_shape_wake(self, moved: LayerUnit, after: TaskId) → Growth?
    rule a_moved_shape_wakes_its_reader_unless_a_person_holds_it must then (
          match result
          | none → moved ∈ self.held
          | @growth → (
            moved ∉ self.held
            ∧ wakes_alone(growth)
            ∧ wakes_after(growth.wakes, on_tiles(self, { moved }, none), TaskWhy.shape, after)
          )
        )
  pub op add_step_wakes(
      self,
      now: map[LayerUnit, WorkUnit],
      carried: set[LayerUnit],
      owing: set[LayerUnit],
      after: TaskId,
      tasks: PlanTasks
    ) → Growth
    rule a_carried_unit_that_still_owes_work_takes_its_next_step must then (
          wakes_after(
            result.wakes,
            on_tiles(self, moved_units(self, now) ∩ carried ∩ owing, none) ∖ queued(tasks),
            TaskWhy.inputs_changed,
            after
          )
          ∧ result.born = {}
          ∧ (result.wakes ≠ [] ⇒ result.rereads = now)
        )
  pub op add_input_change_wakes(
      self,
      now: map[LayerUnit, WorkUnit],
      after: TaskId,
      tasks: PlanTasks
    ) → Growth
    rule add_input_change_wakes_wakes_what_reads_otherwise must then (
          wakes_after(
            result.wakes,
            on_tiles(self, moved_units(self, now), none) ∖ queued_behind(tasks, after),
            TaskWhy.inputs_changed,
            after
          )
          ∧ result.born = born_units(self, now)
          ∧ (result.born ≠ {} ⇒ result.born_after = [after])
          ∧ (result.wakes ≠ [] ∨ result.born ≠ {} ⇒ result.rereads = now)
        )
  pub op add_rereads(
      self,
      now: map[LayerUnit, WorkUnit],
      changed: set[StageKey],
      gained: set[LayerUnit],
      owing: set[LayerUnit],
      tasked: set[LayerUnit],
      why: TaskWhy,
      after: TaskId
    ) → Growth
    rule add_rereads_wakes_what_gained_a_part_or_owes_work must then rereads_right(
          self,
          Growth { ...result, rereads = {} },
          each u ∈ born_units(self, now) where u.stage ∈ changed · u,
          each u ∈ gained where u.stage ∈ changed ∧ u ∉ self.held · u,
          each u ∈ owing_units(self, owing, gained, tasked) where u.stage ∈ changed · u,
          why,
          after
        )
    rule add_rereads_moves_the_stages_that_read_otherwise must then (
          ∀ u ∈ sets.keys(now) ∪ sets.keys(result.rereads)
          · lookup(result.rereads, u) = (match u.stage ∈ changed | true → lookup(now, u) | false → none)
        )
  pub op upstream_growth(
      self,
      paths: list[RepoPath],
      blocked: TaskId,
      own: PlanTile,
      turn: OwnerTurn,
      already_grew: set[TileKey],
      tasks: PlanTasks
    ) → UpstreamPlan
    rule upstream_growth_asks_each_owner_that_can_go_first must then asks_owners(
          tasks.graph(),
          blocked,
          turn,
          each pair ∈ heard_on(self, own, paths) where pair.0 ∉ already_grew · pair,
          result
        )
    rule an_ask_reads_again_only_what_waits must then (
          match result
          | UpstreamPlan.cycle { etc } → true
          | UpstreamPlan.ready { @growth, etc } → rereads_what_waits(self, growth, tasks)
        )
  pub op stage_ready_for_audit(self, stage: PlanStage, tasks: PlanTasks) → bool = (
      ∀ id ∈ tasks.graph().open_ids()
      · match placed(self, id, tasks) | none → true | @one → ¬ blocks_audit(one, stage)
    )
  pub op unblocked_ready(
      self,
      ready: (list[TaskId] where ∀ pair ∈ zip(self, drop(self, 1)) · pair.0.no < pair.1.no),
      pending: list[PlanStage],
      tasks: PlanTasks
    ) → list[TaskId] = unblocked(
      ready,
      stage_waits(self, pending, tasks),
      waits_asked(self, ready, pending, tasks)
    )
```
tie: carries mcc138rk:src/plan.rs Plan
tie: carries mcc138rk:src/plan.rs Plan::begun
tie: carries mcc138rk:src/plan.rs Plan::layer_units_of
tie: carries mcc138rk:src/plan.rs Plan::of_works
tie: carries mcc138rk:src/plan.rs Plan::quiet
tie: carries mcc138rk:src/plan.rs Plan::stale_units
tie: carries mcc138rk:src/plan.rs Plan::take_tile_walks
tie: carries mcc138rk:src/plan.rs Plan::tiles
tie: carries mcc138rk:src/plan.rs Plan::tiles_at
tie: carries mcc138rk:src/plan.rs Plan::tiles_of
tie: carries mcc138rk:src/plan.rs Plan::works
tie: carries mcc138rk:src/plan.rs PlanRead
tie: carries mcc138rk:src/plan.rs PlanTiles
tie: carries mcc138rk:src/plan.rs build_tile_indices
tie: tests mcc138rk:src/plan.rs tests::of_works_populates_auditing_stages_and_consolidator_respects_upstream_audit
tie: carries mcc138rk:src/plan.rs Plan::of
tie: carries mcc138rk:src/plan.rs Plan::task_tile
tie: carries mcc138rk:src/plan.rs Plan::tile
tie: carries mcc138rk:src/plan.rs Plan::tile_of
tie: carries mcc138rk:src/plan.rs Plan::units_of
tie: carries mcc138rk:src/plan.rs Plan::has_work
tie: carries mcc138rk:src/plan.rs Plan::upstream_changed
tie: carries mcc138rk:src/plan.rs Plan::settled
tie: carries mcc138rk:src/plan.rs Plan::saved
tie: carries mcc138rk:src/plan.rs Plan::candidate_tiles_for_paths
tie: carries mcc138rk:src/plan.rs Plan::has_written_seam_owner
tie: carries mcc138rk:src/plan.rs Plan::same_deliverable_sibling_paths
tie: carries mcc138rk:src/plan.rs Plan::intra_change_followup_paths
tie: carries mcc138rk:src/plan.rs Plan::finding_growth
tie: carries mcc138rk:src/plan.rs Plan::add_all_downstream_sibling_wakes
tie: carries mcc138rk:src/plan.rs Plan::add_downstream_sibling_wakes
tie: carries mcc138rk:src/plan.rs Plan::add_cross_kind_finding_wakes
tie: carries mcc138rk:src/plan.rs Plan::add_stage_missing_coverage_wakes
tie: carries mcc138rk:src/plan.rs Plan::add_shape_wake
tie: carries mcc138rk:src/plan.rs Plan::add_step_wakes
tie: carries mcc138rk:src/plan.rs Plan::add_input_change_wakes
tie: carries mcc138rk:src/plan.rs Plan::add_rereads
tie: carries mcc138rk:src/plan.rs Plan::gained
tie: carries mcc138rk:src/plan.rs reread_in
tie: carries mcc138rk:src/plan.rs Plan::upstream_growth
tie: carries mcc138rk:src/plan.rs Plan::stage_ready_for_audit
tie: carries mcc138rk:src/plan.rs Plan::open_auditing_carry_stages
tie: carries mcc138rk:src/plan.rs Plan::unblocked_ready
tie: carries mcc138rk:src/plan.rs auditing_stages_of

## The carry record

```fair
pub opaque record CarryRecord {
  parts: map[LayerUnit, Inputs] = {},
  outputs: map[RepoPath, CarriedOutput] = {},
  agreed: map[NodeKey, ShortHash] = {}
}
  pub op part(self, at: LayerUnit) → Inputs? = lookup(self.parts, at)
  pub op carried(self, land: Land) → CarryRecord
    rule a_land_moves_what_it_carried_and_nothing_else must then lands(self, land, result)
  pub op without(self, stage: StageKey) → CarryRecord
    rule a_lost_stage_leaves_nothing_and_takes_nothing_else must then leaves(self, stage, result)
  pub op pruned(self, works: Works) → CarryRecord
    rule only_a_unit_proved_gone_is_dropped must then prunes(self, works, result)
```
tie: carries jyb6kyhk:src/record.rs CarryRecord
tie: carries jyb6kyhk:src/record.rs CarryRecord::parts_of
tie: carries jyb6kyhk:src/record.rs CarryRecord::stages
tie: carries jyb6kyhk:src/record.rs CarryRecord::part
tie: carries jyb6kyhk:src/record.rs CarryRecord::carried
tie: carries jyb6kyhk:src/record.rs CarryRecord::without
tie: carries jyb6kyhk:src/record.rs CarryRecord::pruned

## The contract of a target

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

## The ties table

```fair
pub opaque record TiesTable { entries: Rows, unread: list[UnreadRow] }
via cost.table
  provides TieRows
    op rows = each row ∈ rows_of(this.entries) · row.tie
    op of_node = table_of_node(rows_of(this.entries), input)
    op pages_of = table_pages_of(rows_of(this.entries), input)
  pub op merged(self, base: TiesTable, theirs: TiesTable) → TiesMerged
  via cost.uses {
        n = (
          length(rows_of(self.entries))
          + length(rows_of(base.entries))
          + length(rows_of(theirs.entries))
        )
      }
  via cost.budget { all = true }
    rule merged_matches_three_way must then merge_tables_matches(self, base, theirs, result)
  pub op design_notes(self) → set[(NodeKey, Link)] = sets.union_all(
      each row ∈ rows_of(self.entries)
      · (
        match row.tie.node_link()
        | (@key, @link) when link.role() ≠ role_page → { (key, link) }
        | _ → {}
      )
    )
  pub op first_code_in(self, node: NodeKey, roles: list[CodeRole]) → CodeAt?
    rule first_code_in_matches must then table_first_code_in_matches(
          rows_of(self.entries),
          node,
          roles,
          result
        )
  pub op test_tie_counts(self) → TestTieCounts = table_test_tie_counts(rows_of(self.entries))
```
tie: carries 8dwepmsg:src/ties/mod.rs <TiesTable as PartialEq>::eq
tie: carries 8dwepmsg:src/ties/mod.rs <TiesTable as TieRows>::of_node
tie: carries 8dwepmsg:src/ties/mod.rs <TiesTable as TieRows>::pages_of
tie: carries 8dwepmsg:src/ties/mod.rs <TiesTable as TieRows>::rows
tie: carries 8dwepmsg:src/ties/mod.rs TiesTable
tie: carries 8dwepmsg:src/ties/mod.rs TiesTable::entries
tie: carries 8dwepmsg:src/ties/mod.rs TiesTable::of_rows
tie: carries 8dwepmsg:src/ties/mod.rs TiesTable::page_rows
tie: carries 8dwepmsg:src/ties/mod.rs TiesTable::rows_at
tie: carries 8dwepmsg:src/ties/mod.rs TiesTable::unread
tie: carries 8dwepmsg:src/ties/mod.rs node_range
tie: places 8dwepmsg:src/ties/mod.rs
tie: tests 8dwepmsg:tests/ties/format.rs unread_and_repeated_rows_stay_anchored_and_report_exact_lines
tie: tests 8dwepmsg:tests/ties/format.rs table_queries_and_row_key_identity
tie: tests 8dwepmsg:tests/ties/format.rs table_queries_and_row_key_identity
tie: tests 8dwepmsg:tests/ties/format.rs table_queries_and_row_key_identity
tie: carries 8dwepmsg:src/ties/mod.rs TiesTable::merged
tie: tests 8dwepmsg:tests/ties/merge.rs fast_forward_identical_and_independent_merges
tie: tests 8dwepmsg:tests/ties/merge.rs stamp_only_changes_never_conflict_and_delete_beats_restamp
tie: carries 8dwepmsg:src/ties/mod.rs TiesTable::design_notes
tie: tests 8dwepmsg:tests/ties/format.rs table_queries_and_row_key_identity
tie: carries 8dwepmsg:src/ties/mod.rs TiesTable::first_code_in
tie: carries 8dwepmsg:src/ties/mod.rs TiesTable::first_code_in
tie: tests 8dwepmsg:tests/ties/format.rs table_queries_and_row_key_identity
tie: carries 8dwepmsg:src/ties/mod.rs TiesTable::test_tie_counts
tie: tests 8dwepmsg:tests/ties/format.rs test_reasons_statements_and_counts

