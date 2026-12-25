## Before you start

```fair
enum FirstSteps =
| install
| write_a_design
| check_it
| commit_on_a_branch_in_a_worktree
| start_a_job
| watch_it_settle
| finish_the_job
```
```fair
const first_steps: list[FirstSteps] = [
  install,
  write_a_design,
  check_it,
  commit_on_a_branch_in_a_worktree,
  start_a_job,
  watch_it_settle,
  finish_the_job
]
```

## How a check ends

```fair
pub enum CheckEnd = passed | failed | no_verdict { why: NoVerdict }
```

## Start a job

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

## Watch the job settle

```fair
pub enum Decision =
| conflict { change: ChangeId, paths: list[RepoPath] }
| stuck {
    change: ChangeId,
    task: TaskId,
    on_why: StuckOn,
    reverts: OnLine?,
    lands_accepted: bool
  }
| uncarried { change: ChangeId, task: TaskId, row: RowId }
| blast { commits: list[OnLine] }
| departs { path: RepoPath, commits: list[OnLine] }
| unchanged { row: RowId }
| outdated { rows: (list[RowId] where self ≠ []) }
  pub op offers(self) → list[Decided]
    rule r_each_decision_can_be_answered must then (
          match self
          | conflict { @change, etc } → (
            Decided.rebuild { change } ∈ result ∧ Decided.set_aside { change } ∈ result
          )
          | stuck { @change, @task, etc } → Decided.retry { change, task, model = none } ∈ result
          | uncarried { @change, @task, etc } → Decided.go_on { change, task } ∈ result
          | blast { @commits } → (
            match first(commits) | none → true | @commit → Decided.continue { commit } ∈ result
          )
          | departs { @path, etc } → Decided.follow_again { path } ∈ result
          | unchanged { @row } → (∃ d ∈ result · d is agree { row = row })
          | outdated { @rows } → (∃ d ∈ result · d is close_outdated { rows = rows })
        )
```
tie: carries 8gcqzn8f:src/change.rs Carrying::go_on
tie: carries 8gcqzn8f:src/slot.rs Carrying::decisions
tie: carries 8gcqzn8f:src/slot.rs Decision
tie: carries 8gcqzn8f:src/slot.rs Decision::offers

## Where the design is kept

```fair
pub enum Mode = native | tooled
```
tie: carries zhes04n6:src/lib.rs Mode

