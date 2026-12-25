## From a design to code

```fair
pub enum Command =
| design { op: DesignOp via cli.positional }
| lift { ...LiftArgs }
| commit { message: text?, paths: list[NamedPath] via cli.positional }
| check { ...CheckArgs }
| attention
| why { at: FileLine via cli.positional }
| orphans { remove: JobHash? }
| mcp { carry: text?, check: bool }
| serve { ...ServeArgs }
| version
via cli.program { name = "fairbanks" }
```
tie: carries x72v04bd:src/app/values.rs job_hash
tie: carries x72v04bd:src/app/values.rs named_file
tie: carries x72v04bd:src/cli.rs Cli
tie: carries x72v04bd:src/cli.rs Command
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

## Install

```fair
enum Install = release_archive | from_source | claude_code_plugin
```

