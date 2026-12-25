## Work on a design folder

```fair
pub enum DesignOp =
| fmt { dir: path via cli.positional, check: bool }
| surface { dir: path via cli.positional, deliverable: text?, with_ties: bool }
| obligations { dir: path via cli.positional, ...ObligationsAsked }
| poke { dir: path via cli.positional, scope: text? via cli.positional }
| walk { dir: path via cli.positional, scope: text? via cli.positional }
| blind { dir: path via cli.positional, out: path via cli.positional }
| audit { dir: path via cli.positional, dangling: bool, crate: text? }
| verify { dir: path via cli.positional, options: VerifyOptions via cli.group }
| view {
    dir: path via cli.positional,
    view: text via cli.positional,
    output: OutputFrom via cli.positional
  }
| reference { topic: text? via cli.positional }
| tool { dir: path via cli.positional, call: text via cli.positional, json: bool }
via cli.program { name = "fairbanks design" }
```
tie: carries x72v04bd:src/cli.rs DesignArgs
tie: carries x72v04bd:src/cli.rs DesignOp

## Follow a job from the shell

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

## Documentation page fields

```fair
record DocConfig {
  about: text = "",
  kind: DocKind = guide,
  coverage: DocCoverage = complete,
  index_name: RepoPath = default_index,
  index_refused: text? = none,
  indexes: set[NodeKey] = {},
  exclude: set[PartKey] = {},
  diagrams: DocDiagramsMode = auto,
  polish: bool = true,
  findings: set[text] = {}
}
```
tie: carries hbbf71wb:src/page.rs DocConfig
tie: carries hbbf71wb:src/page.rs DocConfig::digest_key
tie: carries hbbf71wb:src/page.rs DocConfig::of
tie: carries hbbf71wb:src/target.rs ABOUT
tie: carries hbbf71wb:src/target.rs COVERAGE
tie: carries hbbf71wb:src/target.rs DIAGRAMS
tie: carries hbbf71wb:src/target.rs EXCLUDE
tie: carries hbbf71wb:src/target.rs FINDINGS
tie: carries hbbf71wb:src/target.rs INDEX
tie: carries hbbf71wb:src/target.rs INDEXES
tie: carries hbbf71wb:src/target.rs KIND
tie: carries hbbf71wb:src/target.rs POLISH

## Exit codes

```fair
pub fn main(line: Line, found: Found) → ExitCode
  | Line.asks { command = Command.check { etc } }, Found { protocol_agrees = false, etc } → 2
  | _, Found { protocol_agrees = false, etc } → 1
  | { Line.empty, Line.misread }, _ → 2
  | { Line.asks_help, Line.asks_version }, _ → (match found.failed | none → 0 | _ → 1)
  | Line.asks { @command }, _ → run(command, found)
  rule the_plugins_version_is_read_first_then_the_line must then (
      match found.protocol_agrees
      | false → result ≠ 0 ∧ (result = 2 ⇔ line is asks { @command } ∧ command is check)
      | true → (
        (line ∈ { Line.empty, Line.misread } ⇒ result = 2)
        ∧ (
          line ∈ { Line.asks_help, Line.asks_version }
          ⇒ result ≠ 2 ∧ (result = 0 ⇔ found.failed = none)
        )
      )
    )
  rule no_design_never_passes must then (
      line is asks { @command } ∧ reads_design(command) ∧ found.design = none ⇒ result ≠ 0
    )
  rule a_serve_that_served_nothing_fails must then (
      line is asks { @command } ∧ command is serve ∧ found.served = ServeState.failed ⇒ result = 1
    )
  rule a_job_not_read_whole_never_passes must then (
      line is asks { @command } ∧ (command is attention ∨ command is why) ∧ ¬ found.job_read
      ⇒ result = 1
    )
  rule two_is_a_line_that_asks_nothing_or_a_check_with_no_verdict must then (
      result = 2
      ⇒ line ∈ { Line.empty, Line.misread } ∨ (line is asks { @command } ∧ command is check)
    )
  rule a_command_that_reads_no_design_passes_without_one must when (
      found.protocol_agrees
      ∧ found.topic_known
      ∧ found.failed = none
      ∧ found.carried ≠ Carried.unread
      ∧ found.served = ServeState.finished
      ∧ found.job_read
    ) then (
      line is asks { @command } ∧ ¬ reads_design(command) ∧ found.lifted is ok { @value } ∧ value ≠ {}
      ⇒ result = 0
    )
```
tie: carries x72v04bd:src/app/run.rs answer_line
tie: carries x72v04bd:src/app/run.rs main
tie: carries x72v04bd:src/main.rs ALLOCATOR
tie: carries x72v04bd:src/main.rs main
tie: tests x72v04bd:tests/check.rs plugin_protocol_mismatch_refuses_to_run
tie: tests x72v04bd:tests/no_design.rs an_output_that_cannot_be_written_fails_with_its_own_code
tie: tests x72v04bd:tests/no_design.rs every_command_that_reads_a_design_refuses_a_folder_that_holds_none
```fair
pub enum NoVerdict = stopped | timed_out | unrun | pool_stopped | `machine` | unheard | no_scope
```
```fair
pub enum CheckEnd = passed | failed | no_verdict { why: NoVerdict }
```

## Follow a job from the shell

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

## Lift Rust code into a design

```fair
pub enum LiftWhat =
| normalize
| workspace { path: RepoDir }
| crate { path: RepoDir }
| module { path: RepoDir, module: text }
| file { path: RepoPath }
```
tie: carries x72v04bd:src/app/lift.rs scope
tie: carries x72v04bd:src/app/values.rs repo_dir
tie: carries x72v04bd:src/app/values.rs repo_file
tie: carries x72v04bd:src/cli.rs LiftWhat
```fair
pub record LiftArgs {
  design: path via cli.positional,
  what: LiftWhat via cli.positional,
  scip: path?,
  rustc: path?,
  inside: bool
} where scip = none ∨ rustc = none
```
tie: carries x72v04bd:src/cli.rs LiftArgs

## Machine settings

```fair
pub record WrittenMachine {
  worker_cap: Count? = none,
  check_concurrency: Count? = none,
  check_timeout_secs: Count? = none,
  target_cap_gib: Count? = none,
  check_wrapper: list[text] = [],
  cache_env: map[text, text] = {},
  orchestrator: list[text]? = none
}
```
tie: carries zhes04n6:src/machine.rs Written
```fair
pub record Machine { worker_cap: Count = 4, checks: CheckLimits = CheckLimits {} }
  pub op read(checkout: WrittenMachine?, main: WrittenMachine?) → Machine = (
      match checkout
      | none → (match main | none → Machine {} | @file → machine_of(file))
      | @file → machine_of(file)
    )
  pub op orchestrator(checkout: WrittenMachine?, main: WrittenMachine?, user: list[text]?) → Result[
      OrchestratorCommand?,
      ProjectError
    ] = (
      match (
        orchestrator_of(match checkout | none → none | @file → file.orchestrator),
        orchestrator_of(match main | none → none | @file → file.orchestrator),
        orchestrator_of(user)
      )
      | (@own, @wider, @last) → (
        match nameless(own, wider, last)
        | none → Result.ok { value = orchestrator(own, wider, last) }
        | @why → Result.err { error = ProjectError { why } }
      )
    )
    rule orchestrator_of_a_blank_program_falls_through_to_no_wider_file must then (
          match checkout
          | none → true
          | @file → orchestrator_of(file.orchestrator) = Orchestrator.blank ⇒ result is err
        )
```
tie: carries zhes04n6:src/lib.rs Machine
tie: carries zhes04n6:src/machine.rs Written
tie: carries zhes04n6:src/machine.rs defaults
tie: carries zhes04n6:src/machine.rs parse
tie: carries zhes04n6:src/machine.rs Machine::read
tie: tests zhes04n6:src/tests.rs machine_settings_come_from_the_checkout_then_the_main_checkout_then_the_defaults
tie: carries zhes04n6:src/machine.rs Machine::orchestrator
tie: tests zhes04n6:src/machine.rs tests::orchestrator_falls_back_from_checkout_to_main_to_user_config_and_honors_empty_opt_out
```fair
pub opaque record CheckLimits {
  concurrency: Count = 2,
  wrapper: list[text] = [],
  env: map[text, text] = {},
  timeout_secs: Count = 1200,
  target_cap_gib: Count = 20
}
```
tie: carries zhes04n6:src/lib.rs CheckLimits
tie: carries zhes04n6:src/machine.rs <CheckLimits as Default>::default
tie: carries zhes04n6:src/machine.rs CheckLimits::concurrency
tie: carries zhes04n6:src/machine.rs CheckLimits::env
tie: carries zhes04n6:src/machine.rs CheckLimits::target_cap
tie: carries zhes04n6:src/machine.rs CheckLimits::timeout
tie: carries zhes04n6:src/machine.rs CheckLimits::wrapper
tie: carries zhes04n6:src/machine.rs GIB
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

## Project settings

```fair
pub record Settings {
  mode: Mode = native,
  scratch_branch: BranchName = scratch,
  models: map[Name, ModelName] = {},
  reader_model: ModelName? = none via wire_name { name = "model_reader" },
  imports: map[Name, ProjectImport] = {}
}
```
tie: carries zhes04n6:src/lib.rs Settings
tie: carries zhes04n6:src/settings.rs File
tie: carries zhes04n6:src/settings.rs Settings::read

## Run a check

```fair
pub record CheckArgs {
  dir: path = ".",
  json: bool,
  cut: bool,
  work_limit: Limit?,
  timeline_limit: Limit?,
  name: text via cli.positional,
  words: list[text] via cli.positional
}
```
tie: tests x72v04bd:tests/check.rs a_person_reads_every_finding_in_text_and_in_json
tie: tests x72v04bd:tests/check.rs cut_prints_the_head_and_tail_of_the_findings_with_what_it_left_out
```fair
const default_limits: ProverLimits = ProverLimits { work = 20_000_000, points = 2048 }
```

## Serve a host

```fair
pub record ServeArgs { dir: path = ".", socket: path?, paused: bool }
```

## Verify machines, traces and probes

```fair
pub record VerifyOptions {
  emit: path?,
  traces: path?,
  witnesses: path?,
  require_coverage: bool,
  product: bool,
  tlc: bool,
  probes: bool,
  probes_dir: path?,
  write_probes: bool
}
```
tie: carries x72v04bd:src/app/design.rs ProbeOptions
tie: carries x72v04bd:src/app/design.rs VerifyOptions
tie: tests x72v04bd:tests/world_probes.rs explicit_directory_replaces_the_declared_directories

## Work on a design folder

```fair
pub enum DesignOp =
| fmt { dir: path via cli.positional, check: bool }
| surface { dir: path via cli.positional, deliverable: text?, with_ties: bool }
| obligations { dir: path via cli.positional, ...ObligationsAsked }
| poke { dir: path via cli.positional, scope: text? via cli.positional }
| walk { dir: path via cli.positional, scope: text? via cli.positional }
| blind { dir: path via cli.positional, out: path via cli.positional }
| audit { dir: path via cli.positional, dangling: bool, crate: text? }
| verify { dir: path via cli.positional, options: VerifyOptions via cli.group }
| view {
    dir: path via cli.positional,
    view: text via cli.positional,
    output: OutputFrom via cli.positional
  }
| reference { topic: text? via cli.positional }
| tool { dir: path via cli.positional, call: text via cli.positional, json: bool }
via cli.program { name = "fairbanks design" }
```
tie: carries x72v04bd:src/cli.rs DesignArgs
tie: carries x72v04bd:src/cli.rs DesignOp
```fair
pub record ObligationsAsked { deliverable: text?, json: bool, against: path? } where (
  deliverable = none ⇒ ¬ json ∧ against = none
)
```

