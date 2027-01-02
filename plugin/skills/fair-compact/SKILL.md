---
name: fair-compact
description: Write and check designs in compact symbolic .fair (types, interfaces, data flow, state machines, graded rules, constraints, what is not yet known) with fairbanks, whose checks and step check find unhandled state/event pairs, rules a transition can break, flow and contract mismatches, and ties whose code is gone. Use when the user asks to symbolize, model, formalize or analyze a codebase or subsystem in .fair, to design a new system in compact .fair before its code exists, to write or edit a `.fair` file whose first line is `# fair`, or to read and triage the findings of `fairbanks check design`.
license: MIT OR Apache-2.0
---

# Fair Compact

## Purpose

The compact symbolic .fair states a design as a model that a checker can read: one fact per line, in the form the checker reads for its kind of claim. Writing a design in it makes the design's gaps and contradictions show up as checker findings instead of review comments. It works in two directions: symbolize an existing repository, or design a new system in the model first and grow the code against it.

fairbanks is the checker. This skill holds:

- `LANGUAGE.md`: the core language, section by section, bundled from `fair-lang`'s core language specification. `fairbanks design reference grammar` and the MCP `design` tool's `reference` op print the grammar it states, and `reference std.NAME` prints a std module's source.
- `examples/todo/` (in the `fairbanks` repository): a runnable todo list project with `design/project.fair`, `vocab.fair`, `items.fair`, `world.fair`, `design/meta/ids.tsv`, `verify/traces/todo.jsonl`, and `verify/probes/01_cargo_version.toml`. Use it as a starting template for a project layout.

## The fairbanks binary

Use the `fairbanks` binary in this plugin's `bin/` directory, or a `fairbanks` on the PATH. Every op but `reference` takes the project's `design/` folder as `DIR`, and names a node by its name qualified from `design/`, such as `jobs.job_state`. An op fails when `DIR` is the project's folder or holds no `.fair` file, so write the first file before you run one.

| Task | Command |
|---|---|
| Print the index of the reference, the grammar, or one std module's source | `fairbanks design reference [TOPIC]`, such as `reference grammar` or `reference std.deliver` |
| Store each file in its one spelling, and give every node a row in `meta/ids.tsv` | `fairbanks design fmt DIR` |
| Name each file fmt would change, and write nothing | `fairbanks design fmt --check DIR` |
| Print every finding | `fairbanks check [-C DIR] design [SCOPE]` |
| Print the first and last few KiB of the findings of the folder or node you changed, as an agent | `fairbanks check --cut design SCOPE` |
| Show a node with its attributes in effect, its referrers, its ties, or what its code states | `fairbanks design show`, `refs`, `ties`, `facts` |
| Follow a node from rule to code to test | `fairbanks design trace DIR NODE` |
| Tie a node to the code that carries, places or tests it, or remove its ties to a file | `fairbanks design tie DIR NODE FILE [ITEM] [--role ROLE]`, `tie DIR --from ROWS` (`-` reads standard input), `untie DIR NODE FILE [ITEM]` |
| After you rework a design, list which changed nodes still say what they said, which are still to compare with their code, and which code lost its tie | `fairbanks design same DIR [--base DIR]` |
| After code changes, list the nodes to look at again, and say that a node still holds | `fairbanks design stale DIR [--json]`, `fairbanks design confirm DIR NODE [FILE [ITEM]]`, `confirm DIR --from FILE` for a list, or `confirm DIR --all` |
| List every hole, debt and question, the most reached first | `fairbanks design open DIR` |
| List the small changes of a design, a folder or a node that no rule or type notices | `fairbanks design poke DIR [SCOPE]` |
| After you edit a design, list the small changes that went noticed before the edit and do not now, or stand in what it added | `fairbanks design poke DIR --changed [--base DIR]` |
| Read a design from its entrypoints down, or one node with its rules, what it trusts and what to open next | `fairbanks design walk DIR [SCOPE]` |
| Write a copy with opaque names and no comments, to see what the lines say alone | `fairbanks design blind DIR OUT` |
| Show what the step check said of a rule | `fairbanks design explain DIR RULE` |
| Show a node as a code tile, a reviewer or a page receives it | `fairbanks design render DIR NODE... --view design\|annotated\|tile\|doc`, `fairbanks design review DIR NODE... --base BEFORE_DIR`, or `fairbanks design render_interface DIR FOLDER...` |
| Rename, move, export, add a member, fill a hole, set a const's value, split or merge a file or section, with every reference followed | `fairbanks design rename`, `move`, `export`, `unexport`, `add`, `resolve`, `set`, `split_file`, `split_at`, `merge_files`, `merge_sections` |
| Count how connected the design is and how much is prose, or what the typer gives no type | `fairbanks design shape`, `fairbanks design untyped` |
| List every budgeted command costliest first, with its grade, worst product, factor count and regimes | `fairbanks design costs DIR [--scope NODE\|FOLDER] [--json]` |
| Check a command's output against the layout of the view at that command | `fairbanks design view DIR VIEW OUTPUT` (`-` reads standard input) |
| After a hand edit, such as of a world fact, list what rested on it and the findings it adds and clears | `fairbanks design reach DIR --base BEFORE_DIR` |

Run `fairbanks design --help` for this build's ops (the MCP `design` tool exposes the same ops). An edit writes only when the check finds no error it adds, and `--preview` prints its diff and writes nothing. Prefer an edit op to a hand edit where one fits, since it follows every reference.

## When to Use

- Symbolize a repository or one subsystem of it.
- Design a new service in the model before writing its code.
- Analyze a state machine, a lifecycle or a protocol.
- Tie a design to the code that implements it.
- Write or edit a `.fair` file, whose first line is `# fair`.
- Read and triage `fairbanks check design` output.
- Add a layer to a design: more detail under one part, or a view above the detail for a reader.

## Before You Start

1. Read `LANGUAGE.md` in full before you write any `.fair` line, and inspect `examples/todo/design/` if you need a project template. Read a std module's source with `fairbanks design reference std.NAME` before you use it.
2. Settle three things from the task: the scope, where the project goes, and what the result is (a model, a findings report, or both). Ask only when the task leaves the scope open and somebody is there to answer. Without another wish, the project goes to `design/` at the repository root, with a `project.fair` that declares the crate on the top folder, `via deliver.code { path = ".." }`.

## Method

Work in this order. Run `fairbanks design fmt design` and `fairbanks check --cut design SCOPE` after each step, not only at the end, with SCOPE the folder or node the step changed. When you symbolize existing code, steps 1 and 10 read the code. When you design a new system, they read the user's intent and the contracts of the systems it talks to.

### 1. Read for intent, then for behaviour

Read the public contract first (a .proto, OpenAPI, GraphQL schema, CLI or library API). Then read the domain types, especially state enums, and every place that assigns the state. Read the tests and the docs last. Tests, docs and names state intent. Code states behaviour. The design is the intent. Where code and intent disagree, that is a finding or a hole. Do not settle it silently by copying the code.

### 2. Lay out the project

The project is every `.fair` file under `design/` and the tables under `design/meta/` (`LANGUAGE.md` section 2). No line lists the files. A folder is a module, and a file is organization only. Declare what the project ships on the folder it belongs to (`LANGUAGE.md` section 5), with no `use`: a `via deliver.code { path = "..." }` line in a file of the folder whose design a crate carries, a `via deliver.workspace { path = "...", public = { ... } }` line on the folder that groups crates, a `deliver.check NAME { program = "...", args = [...] }` per command the host runs, such as the tests, in the folder of what it checks, and a `deliver.page NAME { path = "...", about = "...", covers = { ... } }` per Markdown file or multi-page docs folder (supporting `kind`, `coverage`, `index`, `indexes`, `exclude`, `diagrams`, `polish`, and `findings`). Give a directory that only ties name, such as one of scripts, a crate with `ties_only = true`, so no layer writes there. The tool's settings, such as tooled mode and each layer's model, go in `design/meta/settings.toml`, not in a `.fair` line.

Make a folder for each part of the system that others reach through an interface. Inside a folder a name is bare. From outside it is qualified by its folder path, and only exports are reachable. Export a node with `fairbanks design export design NODE`, which marks it `pub`. A rule or guard reads another folder's machine state through the machine's qualified name, `launch.plan.launch_planning.plan` or `launch.launcher.launch_route.state` for a component's machine, with no `use`: export the machine with its record and event type, a component's machine with `fairbanks design export design launch.launcher.launch_route` after its component, and the read adds no import edge, so it may point against the import order. Use `section` lines to split a file by design decision. Do not mirror the code's module layout.

Ids live in `meta/ids.tsv`, and nothing in a `.fair` file is an id. Run `fairbanks design fmt design` after you add a node, so it has a row before anything ties it. After an edit that rewrites several nodes at once, fmt may not know which node takes which old row. It mints new rows where no file names the old ones, such as a tie. Else it reports `names.row_ambiguous` and fails. Then say which node takes which row with `fairbanks design settle`.

### 3. Write the contracts

Write each contract the design talks through with `use std.proto` (`LANGUAGE.md` section 12, and std's `proto.fair`). For a contract another system owns, transcribe it from its .proto: an interface per service with a `via proto.source` attribute naming the file and package, an op per rpc, a record per message and an enum per enum. Transcribe it mechanically, and change it only to follow its source. A contract from another system is vendored into the repository first, so its tie paths sit under a crate's folder.

A gRPC contract the project owns can be authored directly: each field and value carries `via proto.number { n = N }`, and a removed number goes in `via proto.reserved`.

### 4. Write the vocabulary

- Enums for the state, the events and every closed set of values. Add a subset for each set the code or docs name, such as the ended states, and use the subset by name.
- Records for the state the design reads. The record a machine moves holds its state in a field of the state enum.
- A `var` for state a component holds.
- A `const` for each value a rule or function depends on, with the value the code uses, and a tie to the item that carries it. No check compares the two values.
- Every user-visible string and every value the code compares against, as a node. A worker writes only what the nodes say. If a pane title lists the keys of `tui_key`, state that by a function or rule over `tui_key`, so a new key reaches the title. A rule that reads only consts and functions, such as `∀ k ∈ tui_key · hinted(k)` or `stop_wait < stop_hook_timeout`, sits at the top level, and the check computes it once. If code compares a path against the default config directory, name the `default_config_dir` const, not the literal `"~/.claude"`.
- Names in your own spelling, and the wire's as attributes: `via wire { case = camel }` on a record or enum, `via wire_name { name = "check_timeout_secs" }` on one member that no case spells. Where code compares a text with a member's name, such as a tool name, a hook event or a JSON key, use `name_of(m)`, or `each t ∈ worker_tool where ... · name_of(t)` for a set of them, not the literal. Read a value an attribute states, such as the version on `via observed.outside`, with `attr_of(node, R).field`, not a second const with the same literal.
- A template's holes are the fields of a record, `template[change_at]`. Join templates that share a prefix with `++`, and apply one to values with `t { job = j, change = c }`. An empty map is `{}`.

### 5. Write the components and flows

A component is a process, service or module that calls another. A flow says which ops, values or events go from one component to another. An access scope on a flow comes from the authorization code or the design's own allow-list.

A person, or a program, library or service the design does not build, is a component that carries `via observed.outside`, with `{ version = ... }` for the version the design assumes where it has one. Any other component is part of the system, and the checker asks about what its flows carry that nothing serves or brings. Describe what you call of it from the calling side with the std surface modules: an interface `via cli.program` whose ops carry `via cli.word` and whose input fields are the command's arguments, or `via http.service` with `http.route`. Mark an op the code makes by replacing its own process `via process.exec`.

### 5a. Write the world facts

Use the std pieces for what the world decides, and define your functions over them, rather than leaving a function with no definition. std.store has `kind`, `modified`, `size` and `entries` over a path or a declared `file` or `dir`, the write modes `once` (create-new) and `atomic`, `aside` for a file moved aside when it does not parse, the effect `move`, a rename with no replace, `nearest_at_or_above(dir, name)`, and `content(f)`, which an effect's rule sets as `store.write(f) ∧ store.content(f') = x`. Write a file or dir that lies in a declared dir as `under` it, `store.file state { path = "state.json", under = state_dir }`, and read a file's or dir's whole path as `store.path_of(f)`, rather than repeating the dir's path or keeping a const of the path beside the file. For a numbered log, put `via store.sequenced { number = ... }` and `via store.bound { compacted_by = ..., keeps = ... }` on its file, and keep a reader's place as a `store.cursor` that `store.advance` moves and `store.unread` reads. std.slot has `pool` with the effects `claim` and `free`: guard a claim with `slot.room`, and use `most` 1 for a mutex. std.core's `path_text(p)` reads a path as text, and `join_path(p, q)`, `parent(p)`, `base_name(p)`, `stem(p)` and `extension(p)` build and take apart paths. std.clock has `passed(deadline)`, `live(until)` and `elapsed(last, d)`, whose optional none reads as passed, live and elapsed; the checker knows a passed deadline stays passed as now advances. std.clock's `limit { most }` on an op, effect or flow gives up a call after most, and `local_day(t)` is a local calendar day. std.process has `own_exe`, `started`, `start_ticks`, and the effect `run(program)`, so a rule can state that a machine runs no given program, `¬process.run("systemctl")`, `wrapped` and `shell_quote` for a command's words, and the attributes `own_group`, `detached` and `holds_pipes` for how a program runs. std.git has git's model: object ids, refs, commits, `merge_base`, `ancestor`, `commit_on` its parents, `heads_of` a set, `commits_past`, `first_parents` and `patch_id`, the names `takes_branch` allows and `dashed` joins, the facts `switch_keeps_edits` and `two_way_checkout_keeps_edits`, the worktree root, a linked worktree's common dir and the main worktree's root, `update_ref` with an expected old value, a two-ref transaction, and `trailers(message)`. Use it rather than declaring a git component of your own. std.formats has the refined text types `uuid` and `iso_time`, which a const of either type is checked against, `utf8_bytes` and `utf8_text` between a text and its bytes, and `stored` and `read_stored` between any value and the bytes a program keeps it as. std.latch has a latched notice, `notice` with `raise(n, about)` and `close(n)`, and `counted` with `count(c, most)` and `reset(c)`: keep one as a field of the machine's record and call `latch.raise` with no `¬open` guard, since a raise that finds the notice open raises none. std.lock has an advisory file lock, `lock` with the effects `acquire` and `release`, and the machine `locking`, which a design's lock machine `refines lock.locking`, plus `via lock.owned` for a runtime file its process holds a lock beside. std.digest has the type `hex`, `via digest.derived` for a field that holds its record's inputs digest, the functions `parse_hex`, `hex_text` and `digits`, and the contracts `short`, `strong`, `spread` and `prefix`. std.tables writes a table of texts: `line_of` joins cells that hold no tab and no line end, `row` escapes cells that hold any text, and `table` puts lines under a header. `cell_of` writes a value with parts, such as a map, as one cell and leaves its layout to the code. Name their rules, such as `tables.line_of.cuts_back_into_its_cells`, to show that a table reads back. std.strings names the `carriage_return`. std.store's format `rows` is a line table that merges line by line, with `tolerant` for a reader that reads past a line it cannot read. A std effect called in a `do`, or named as a conjunct of an effect's rule's `then` or what it implies, applies its rules. Rules give no order, so under an effect with no `do` a named call is made where the rule's `when` and any antecedent hold, and a `do` is the form for calls made in an order. Under an effect with a `do`, a rule names only calls the list makes. A value an outside component answers is a function `via observed { of = COMPONENT }`, or `of = Interface.Op`. State what the design takes on trust about it as the function's contract with `via observed.fact { of = COMPONENT, source = "...", since = "..." }`, so the checker reads it at each call. A fact no contract can state is a rule with the same attribute, which the checker takes as so. Give it a `deliver.verify` probe whose `rule` field names it wherever a probe can observe it: the probe is the rule's evidence and does not replace it. When the world changes, edit the fact or the component's version and run `fairbanks design reach DIR --base BEFORE_DIR`: it lists every node that rested on the fact and the findings that change.

### 6. Write each machine

Start from the state enum and every assignment to the state. Write one transition per move the intent endorses: its states (or subsets), its event, its cases with their guards, and its effects after `do` (`LANGUAGE.md` section 11). Write `otherwise refuse` when the code rejects every op it does not name, `→ stay` for a pair the code ignores, and `otherwise stay` when it ignores every event it does not name. Indent the machine under its component, or write `machine NAME of COMPONENT` when it sits in another file. A machine with neither belongs to its folder's implicit component. Leave out moves that are only an accident of the code, and record them as findings.

### 7. Write the functions, inherent ops and effects

Define a function over the declared state when its condition matters to correctness. Give a function over values of any type a type parameter, `fn first[T](l: list[T]) → T?`, so each call's result keeps its argument's type. When an operation belongs directly to a `record`, `enum`, or opaque `type` (not a transparent `type Alias = Target` alias), declare it as an inherent `op` indented under that type instead of a free `fn`: `[pub] op NAME[TPARAMS](params) [→ TYPE]` supports all five forms (`= EXPR`, pattern-matching `| PAT → EXPR` cases, `∈ TYPE where PRED` postconditions, stateful `reads ... writes ... [undo ...] [do ...]` frames, and nested `rule` and `via` lines). A leading bare `self` parameter has the enclosing type implicitly and makes the op callable as `val.op(args...)` or `Type.op(val, args...)`. An inherent `op` without `self` is an associated constructor or helper callable as `Type.op(args...)`. Inside `∈ TYPE where PRED`, `self` refers to the return value; use a nested `rule` under the op (where `result` is the return value and `self` is the receiver) to relate the return value to the receiver. Inherent `op`s keep `Type.op` node paths under their owning type, cannot collide with a record's fields, an enum's variants, or a `provides` interface op of the same name, check `reads`/`writes` paths against the enclosing record's fields, and must not expose private types from a `pub op` on a `pub` type. Choose between a body and a contract as the next paragraphs say. The checker takes a contract as settled and checks that contracts compose at each call. A design relies on std's arithmetic laws (`std.num`, `LANGUAGE.md` section 19) and does not restate them in a contract, such as `u ≥ 0 ⇒ self ≥ 0` beside `self ≥ u - 0.5` on an int. Use `num.round`, `num.percent_of` and `num.micros` rather than declaring your own. Use `std.sets` for set and list tools, such as `sets.ordered_union`, `sets.dedupe`, `sets.distinct`, `sets.disjoint` and `sets.fresh`, and write a group or a partition as set builders (`LANGUAGE.md` section 19). Its laws state the facts of `∪`, `∩`, `∖`, `⊆` and `length`, so a contract does not restate them. Use `std.strings` for text tools (`strings.head`, `strings.tail`, `strings.trim_end`, `strings.words`, `strings.join`, `strings.split`, `strings.cut_at`, `strings.split_last`, `strings.first_line`, `strings.contains`, `strings.ends_with`, `strings.lower`, `strings.decimal`, `strings.parse_decimal`), `num.median`, and `std.graph` for reach, shortest paths, cycles, the members that no other one reaches (`heads`) and dependency order over a set of `graph.edge`. Write `x ∈ T` to say x meets the refined type T. Write `?` where nobody has decided. Give each effect its `reads` and `writes`, and state what it guarantees as a rule under it. A conjunct of that rule with no prime that names no call is what the effect needs of the state it is called in, and the step check holds each caller to it. When an effect makes other calls, a std effect such as `latch.close`, `lock.acquire` or `store.write` included, list them after `do` on its line in the order the code makes them, `effect hold_result writes result_held, stuck.open do take_result, latch.close(stuck)`. Their rules apply only through the `do`, and a crash can stop after any of them, which a rule `when process_event.crashed` states.

**Say what the answer is.** Ask of each function whether two different answers could both be right.

- If one answer is right, define it, `= EXPR` or by cases. A definition says what the answer is, not how to compute it, so the code may still compute it any other way. Conditions that only describe the one answer often say less than you mean. `fn widest(rows: list[list[text]], column: int) → int ∈ int where (self ≥ 0 ∧ (∀ row ∈ rows · match nth(row, column) | none → true | @cell → length(cell) ≤ self))` lets the code answer 1000. `max width ∈ { 0 } ∪ (each row ∈ rows · (match nth(row, column) | none → 0 | @cell → length(cell))) · width` is the width of the widest cell.
- If the answer is a part of what a value holds, such as what a parser read in a file or what a check found, give the record of that value a field for it and define the function over the field. Several functions with no body that ask about one value are one record that is not written yet.
- If several answers are right, write a contract, `∈ T where P` or `∈ SET`, and say in it only what others rely on.
- State what else has to be so of the answer as a rule under the definition. The check then proves it, where a contract would only assume it.
- Write what reads back the text of another function, or looks one thing up, as `the s ∈ slot_id where word(s) = raw`. The check then asks what matters, whether two can be so.
- Write a map as the map it is, `each k ∈ S · (k, V)`, and not as a condition on `lookup` at each key.
- List a set in order with `each x ∈ S by k · x`, and not as a condition on which member comes before which.
- State a text made of parts, such as a path, a dotted name or a line of cells, by its parts, `∀ step ∈ strings.cut_at(raw, "/") · is_step(step)`, and not by what the whole text may start with, hold and end in.
- A function whose answer the outside world gives, and a step may change, is `via observed`. One whose answer never changes, such as the bytes a text is written as, carries its facts alone. Do not describe the world's algorithm.
- A fact that is no project's own, such as what git takes for a branch name, is std's to state. Use std's function, and state no copy of the fact.

### 8. Write the rules

Take rules from test assertions, documented guarantees, invariants in comments, assertions and error paths, or from the user's stated intent. Grade them: `must` for what a test or a doc requires, `should` for a preference, `may` for allowed behaviour. Prefer rules over fields, values and defined functions, because the step check reads them against every step. Name every rule. State each claim in the form the checker or a tool reads, never in prose. `LANGUAGE.md` section 13 pairs each claim with its form, and says which of them `check design` runs.

A rule over a machine's record reads in that machine's scope only when it sits under the machine or is written `rule NAME for MACHINE`, and only then does the step check hold the machine to it. A rule, function or effect indented under a component reads that component's vars by their bare names, as its machines do, and the step check holds the component's machines to its rules. What sits under the component names its functions and effects bare, and anything else names them `component.name`. Any other rule reads its folder's names alone.

Use the form that lets the checker rule out the design that breaks each guarantee:

- "Writes nothing else": list every place in the effect's `writes`, and put `via store.frame { writes = { ... } }` on the component. The checks then report any write the frame omits.
- "Never blocks", "answers while X stalls": put `via clock.responsive` on the component, and move the waiting calls to a component of their own. Mark an effect that may wait without bound `via clock.blocking`.
- "Within d", "never hangs": give each waiting state a timeout arm on an event `via clock.timer { after = ... }`, and write `when EVENT then ◇≤d · STATE ∈ { ... }` `by check`. A call of another component's op in a step counts its wait before the state's timer; where the receiver has no bound, give the op a `clock.limit { most = ... }`, which its server must prove, or the rule breaks naming the receiver.
- "No log or error holds a token": mark the field `via secret { stays = C, to = { ... } }`, and declare the program's log as a std.store `log` value, whose entry enum names what a line holds.
- "Both paths give the same answer": have both call one function, and state it as a step rule.
- "On failure, nothing changes": read the outcome as a field `via observed`, give the machine a case for it, and state the step rule.
- "The command takes these arguments and options": give the command's variant, or its op's input, one field per argument, with the type and default that command has. Mark an argument written by its place `via cli.positional`. Hold a group of options as a field of their record `via cli.group`, written flat, or `via cli.group { prefixed = true }` for options such as `--from-host`; an unmarked field of a record type is one option that takes a record's value. Name the options every command takes in `cli.program { options = R }`. Mark an argument that falls back to an environment variable `via cli.env { name = ... }`, the name a text or a const. The `surface` check reports two arguments written as one option, a positional argument after an optional one, a list, set or map that reads a variable, and two arguments of one command that read one variable.
- "This field goes in the query string", "the body is a bare string", "a 204 has no body": mark a query parameter `via http.query`, a request header `via http.header`, and a field that is the whole body `via http.body`, and write the route's path with holes that are fields of the op's input. State headers every call carries once, as the fields of the record `via http.headers { from = R }` names: on the interface `via http.service` for the service's own, and on the caller's flow to it for the headers that caller sends, such as its `User-Agent`. Fix a header's value with a refinement, `agent: (text where self = tool_agent)`. A result variant `via http.status` answers with its fields as the body, `{}` where it has none, and no body at 204. An enum is written externally tagged, `{"Variant": {...}}`; a variant that carries a record's fields in place, as serde's newtype variant over a struct does, spreads it: `| boxed { ...parcel }`.
- "The command prints a table", "one record prints as `key: value` lines": give the `view.view` at the command a `layout`, `view.line_layout.table` or `view.line_layout.fields`, and list the members it `shows`, `shows = [title, words]`, in the order the command writes them, each once and under a name of its own, a path such as `keeper.name` under its last field's. A table's columns stand two spaces past the widest cell before them. Check a real run's output against it with `fairbanks design view DIR VIEW OUTPUT`, from the program's tests or a `deliver.check`.

### 9. Write what is not known

- A hole, `?`, where intent and code disagree or nobody has decided. Over a finite set, give it an `interim` that names what the code does today, or the safest value for a new design. The checks run every world the hole opens.
- A plain rule is the design speaking. Where it speaks directly of a function or an op with no body, it is part of what that function is, and `explain` answers `given`. Every other plain rule is a claim, which the check proves, such as a timeout that must stay shorter than a deadline.
- A rule `via observed.fact { of = COMPONENT, source = "..." }` is the outside world speaking, assumed before every step. It is no open item, and neither is the contract of a function `via observed`. On something the design defines itself it is an error. A false one gives no finding: a probe whose `rule` names it observes it. To choose between the two, ask what you would fix if the rule turned out false. The code or the design: a plain rule. Your picture of the world: a fact.
- The check asks whether each given rule and each fact conflicts with the other rules, contracts and bodies. A conflict is an error, and so is a question it cannot answer.

Fill a hole with `fairbanks design set DIR NODE VALUE`. It keeps the const, so that a tie can name it and a later `set` can change it. `fairbanks design resolve DIR NODE VALUE` inlines a const that only held the hole, so it refuses a hole that another folder names through a `use` line, since no value can stand there. Both refuse a value that the hole rules out. No decision node records either.

### 10. Tie the model to the code

A tie says that a change of the node needs a change of that item. Write ties with `fairbanks design tie`, not by hand. The role is `carries` (the default), `places` or `tests`.

```bash
fairbanks design tie design jobs.job_state src/lib.rs JobState
fairbanks design tie design jobs.job src/job.rs --role places
```

`ROWS` holds one row a line: node, file, optional item and optional role, split by tabs. All its rows are written, or none. A `none` row says that a crate holds no code of the node, and a `page` row ties a node to a page heading. `LANGUAGE.md` section 16 states both.

`tie` records each tied item as it stands, in `meta/confirmed.tsv`. When a tied item's code changes, the check notes it as `ties.stale`, a gap that fails nothing, and `design stale` lists the nodes to look at again with the rules that rest on each, those declared inside it among them. It also lists the nodes whose own text changed since someone compared them with their code or a host carried them, and those with a tie to code that is gone, which the check reports as `ties.gone`. It fails, naming the findings, when a deliverable does not read, since it compares nothing there. Read the node against the code, fix the model where it no longer holds, and then say so with `confirm`. `confirm DIR NODE` also says that you compared the whole node with its code. A running host then starts no code worker for it until its text, its ties or its code change, so confirm a node only after you read both. A node with no tie of its own is confirmed the same way. `confirm DIR --all` records every tie of a model you have just built, and fails when every tie is already recorded. It says nothing of a comparison, so the host still asks. A confirmation is no proof that the design matches the code.

```bash
fairbanks design stale design
fairbanks design confirm design jobs.job_state
```

The check reports a tie whose node, file or item is gone, and never compares a node with its code. Tie each enum, constant and interface to the item that carries it, and each machine and section to the file that places it. Tie a test that runs the code, such as one that writes a `# fair-trace 1` trace, to the node it exercises. For a new design whose code does not exist yet, add each tie when its code lands.

### 11. Check, and triage every finding

```bash
fairbanks check --cut design SCOPE
```

SCOPE is the folder or node you changed, such as `jobs` or `jobs.job`, and the check gives the findings and verdict on it and what it reads. `--cut` keeps the first and last few KiB of the findings and counts what it leaves out between them, so the output fits your context. When it leaves findings out, check a narrower scope. Without `--cut` the check prints every finding, which is what a person reads. Every kind of check runs on every run, and a kind skips only what an earlier error leaves unreadable. Fix the errors first, and run it again until there are none. Then take each warning in turn. It is either a gap in the model, which you fix in the model, or a finding about the design or the code, which you record. Never silence a warning by weakening a rule you have evidence for. Notes list what is open: holes, debts and provisional nodes.

When a step may break a rule and the counterexample does not show why, run `fairbanks design explain DIR RULE`, and read the clauses and the model. A finding and the explain rows name the rule, not the step. The counterexample's values give the state before the step. To find the step, check a copy of the design with the rule scoped to one state at a time, `when state = S`.

An edit can leave a rule or a function undecided at the solver's work limit, such as a stricter text type or a new field on a record it reads. Read first whether the edit makes it false, and change the design where it does. Where it is true, state under each function it turns on a `must` rule of what that function gives, in terms of its own arguments and `result`, and name those rules by `via holds_by { rules = { f.keeps_each, g.is_short } }` under the one left undecided. The check then reads each named rule in place of its function's body, and checks each on its own. A named rule says what its function is for, such as `sets.set_of(result) = sets.set_of(xs)`, and would belong there with no hint. For what a provider's definition has to keep, write the hint under that definition and never under the interface's rule, which says nothing of how one provider works. Do not reshape the design to chase the verdict. When the machine runs per element, `for c ∈ queue.commands`, check a copy that runs it over one var, `over cur.state` with `var cur: command`. A verdict the copy decides, where the per-element machine runs out of work, is the checker's limit, not the design's.

State the named rules so that each follows from the one before it:

- Name a rule for each function whose body says more than the goal needs, and no other. Each named rule is read at every call of its function, so one that the goal does not need, above all one over every row of a table, costs work and shows nothing.
- Start from a member that the answer already has, `∀ one ∈ result · next(one) ∈ result`, and not from parts that the rule puts together again.
- Where one function builds on another, say under each what it holds in the same words, so the rule of the outer one is the rule of the inner one a step further.
- Where a third function compares two, give each of the two a rule with the same right side, `result = {} ⇔ P` under one and `result ⇔ P` under the other, and name both.
- Where a later rule turns on what the function has already been shown to give, name that earlier rule of the same function. In a function that calls itself, a rule that does so is not taken at the shorter value, so there state both in one rule.
- Take the members of one form by asking for it, `each one ∈ S where one is at · one.place`, and not as the union of a set for each member.
- Give the edges of a graph a function of their own, with a rule that says from what to what each one goes, and name that rule beside those of `graph.reach`.

A function with no body is right only where some value meets all that is stated of it. Where the check finds none, it reports the function as `steps.undecided`. Read it first as a question about the design: whether its contract and rules can hold together at every input. Where they can, state a value that meets them by `via met_by { answer = min p ∈ prices by p }` under the function, over its parameters. The value may be the plainest one that does, since the code may give another. The check then shows it for every input, or says that it does not meet the contract.

Answer every finding by changing the design.

### 12. Report the findings

Keep findings outside the model, in the tracker or a findings file the user asks for. The model holds the design only. Give each finding the nodes it concerns, the checker message or the reasoning, and the code location as `path:line`. Lead with the findings that the checks found and reading did not.

## Adopting a Crate

Mark a crate `via deliver.code { path = "...", adopted = true }` once its design carries its full behavior. For adopted crates, `check design` enforces five checks: every non-test Rust item has a `carries` tie (`code.dangling`), every leaf node is reached from a public interface, public function, machine, component, flow, or rule (`code.disconnected`), no function, effect, or rule is stated only in prose, a fact of the outside world aside (`code.prose_logic`), every `pub` item is part of the public boundary or used outside the crate (`code.unused_export`), and no `store.file` duplicates a path declared in another folder (`code.duplicate_store`).

Follow this layout and review sequence for each adopted crate:

1. Keep the main `<crate>.fair` file as a top-down overview matching `lib.rs` (crate declaration, public types, `pub fn` library entry points or `pub interface`s, and stateful `pub component` if any). Split large files into domain `section`s, delegate large `where` clauses out of the public-surface file, and place internal logic in private sibling `.fair` files by concern.
2. Export stateless library operations directly as `pub fn`s matching Rust signatures, reserve `pub interface` for service contracts and Rust traits, prefer algebraic `enum` variants over multi-`Option` records with synchronized `where` clauses, and add a `machine` and `component` only where real mutable or OS state exists.
3. Wire `flow`s from the actual calling components in the design matching the code's call graph instead of adding synthetic `via outside` caller components.
4. Declare each `store.file` once in its owning crate collocated with its format constants and owning type, and import it in other folders instead of repeating the path.
5. Check `std.*` (`std.strings`, `std.store`, `std.lock`, `std.git`, `std.sets`, `std.cost`) before inventing custom enums or wrapper types, and remove every unused import, unreachable match arm, and illegal field default.
6. Drive each machine's conformance trace by observing live crate state rather than hardcoding transition lists.
7. Audit the adopted folder with `fairbanks design fmt --check design`, `fairbanks design audit design`, `fairbanks design shape design`, `fairbanks design costs design`, `fairbanks design open design`, `fairbanks design untyped design`, and `fairbanks check design`, and read each `.fair` file side by side against the crate's public boundary and tests.

## Layers of a design

A design has the layers its subject needs, and none is required. Folder and file names carry no meaning to the checker. A folder's `pub` nodes are its boundary: what another folder, layer or project may read and rely on. Split a folder when its boundary is much smaller than what it holds.

To add detail to one part, write a new folder that refines it:

- Mark each component of the detail that carries a share of the part `via world.part_of { of = PART }`, from `std.world`. The part's folder exports it, and the detail imports it.
- The checks hold the parts to the whole. Each op or event the part exchanges with an outside component is exchanged by one of its parts (`refinement.uncovered_ingress`, `refinement.uncovered_egress`), and a part exchanges nothing with the outside that the whole does not state (`refinement.unlisted_boundary`).
- The import runs from the detail up, so the summary never names the detail. State a guarantee in the layer whose terms it uses, and do not state it again in another.

These views help a reader of a large design. Write one where someone asks its question:

- **Outside systems.** Declare each system the project does not own as a `pub component` with `via observed.outside`, and `{ version = ... }` where the design assumes one, in one place that the others import. State there what the project takes on trust about it that its own documentation does not promise, or that a reader would not expect. A set, ``pub const outside: set[KIND[`component`]] = { ... }``, is held to every flow by a model rule: `∀ f ∈ flows · (attr_of(f.from, observed.outside) ≠ none ⇒ f.from ∈ outside) ∧ (attr_of(f.to, observed.outside) ≠ none ⇒ f.to ∈ outside)`.
- **Structure.** ``const parts: set[KIND[`component`]] = { ... }``, with a model rule that every flow to or from the outside meets one of them: `∀ f ∈ flows · (f.from ∈ outside ⇒ f.to ∈ parts) ∧ (f.to ∈ outside ⇒ f.from ∈ parts)`.
- **Journeys.** One function, ``fn hop(a: KIND[`component`], b: KIND[`component`], item: KIND[`op` ∪ variant]) = ∃ f ∈ flows · f.from = a ∧ f.to = b ∧ item ∈ f.items``, and one rule per journey, its hops in order: `rule j_deliver must then hop(dispatcher, receiver, Webhook.Post) ∧ hop(receiver, dispatcher, delivery_event.succeeded)`. The item is a reference to the op or variant, so a variant whose enum carries fields is named the same way. A journey that cannot be written as hops is a finding, such as a value that reaches a component when no flow carries it on. The check confirms that each hop's flow exists, not that its receiver acts on what arrives, and nothing checks timing across machines.

Test a layer by what breaks it. In a copy of the design, delete a flow that a journey uses, or remove a member of `outside` or `parts`, and check that its rule breaks. Then give a fresh agent the layer alone and ask it the questions the layer is for. What it gets wrong or cannot find is a gap. A layer that grows toward the size of the one below is restating it.

For each guarantee, run `fairbanks design trace design RULE`. A rule the trace marks provisional, which rests on a hole, is a guarantee nothing shows yet: state it `by check`, or in a model or probe.

### Import another project

`[imports.NAME]` in `design/meta/settings.toml` mounts another project's whole design under `extra.NAME`. Its folders keep their paths, and only their `pub` nodes are seen:

```
[imports.people]
path = "/home/me/people/design"
version = "1.0"
```

`use extra.people.oncall { rota }` then reads `rota` from its `oncall` folder. `path` is absolute or from this `design/`, and `version` is the one on line 1 of its `project.fair`. The projects it imports are mounted too, so a project has one name in every design that reads it, and imports form no cycle. The design check also proves, in the imported project, each node that a design names there and what that node reads. A failure is a `project.import` error here, with the finding. Failures elsewhere in that project are its own.

## Reading the Output

Each line is `severity[code] path:line name: message`, where the code is the finding's kind and what it is below it, such as `names.unresolved`. No worlds are enumerated: a hole is a choice the solver makes, and a break names the values of its counterexample.

| Kind | What it reports |
|---|---|
| `parse` | a line no form reads. The file's other findings come back once it parses |
| `names` | an id on two rows, a node with no row, a row that names no node, a name declared twice in a folder, an undeclared name, an import cycle, a non-export used from outside, a `pub` node that names a type its folder does not export |
| `types` | a value of the wrong type, a unit mismatch, a refinement a const breaks, an attribute off its `on` set or in conflict with another, an effect whose rules or `do` write a path its `writes` omits, a rule that names a call the `do` beside it does not make, a `do` that reaches its own effect again |
| `model` | a std module's rules, or the project's, broken |
| `matches` | a match or function by cases that leaves a value uncovered, or a shadowed case. It is an error too where the coverage rests on a case whose values the checker cannot list |
| `machines` | an unhandled pair, a shadowed case, an unreachable state, a dead end, a state a run comes to and can no longer end from. Where the check cannot tell, state by `via rests { at = { S } }` on the machine that a run may stay in S, or give S a case that leaves it whatever the machine holds |
| `flows` | a flow end that is no component, an event the receiver runs on nowhere, a `send` no flow carries. It asks an open question for an op a flow carries that the receiver serves nowhere, and for an event variant that no flow from the outside, send or timer brings and that carries no `via observed`. A view at an op serves it |
| `steps` | a rule a step may break, with a counterexample, `x'` for a value after the step, or a step that cannot happen; two calls that rules name and no `do` orders, where what they leave depends on which comes first; a rule over consts and functions that does not hold; a `◇≤d` rule with a path that ends, loops or waits with no timeout before its target, that waits on a receiver with no bound or a cycle of receivers, or whose waits add to more than d; an undecided rule, with the operator or terms that blocked it |
| `ties` | a tie to a node, deliverable, file, item or heading that is gone, a row of `meta/ties.tsv` that does not read |
| `code` | a crate folder that holds files and no manifest, a registry dependency the design's imports do not name, and on `adopted = true` crates: untied Rust items (`code.dangling`), disconnected design leaves (`code.disconnected`), prose-only logic (`code.prose_logic`), unused `pub` exports (`code.unused_export`), and duplicate `store.file` paths (`code.duplicate_store`) |
| `open` | holes, debts and questions, with what rests on each |
| `world` | a fact or observed value whose `of` is no outside component, a fact that holds from a later version than its component is assumed at |
| `process` | an op made by exec that another call follows, or whose step does not end the machine |
| `secrets` | a flow that carries a secret to a component it does not stay in and is not given to, or a log whose entries hold one |
| `frames` | a step of a component `via store.frame` that calls an effect writing a file, dir or log its frame omits |
| `waits` | a step of a component `via clock.responsive` that calls an op, or an effect `via clock.blocking`; `waits.late`: a call of an op whose `clock.limit` its server may answer after |
| `load` | a component `via load.capacity` whose flows bring more calls at once than it holds, each flow's rate × copies × tries × the op's `clock.limit` summed, or a flow to it whose load is not known. A flow takes its fan-out from the calls of the `cost.runs` functions of the ops that arrive at its sender, matched by each `cost.call`'s `to`; where they grow with a factor, `load.unbounded` names each capacity of its ends and each `cost.quota` the calls draw on, which a bounded number of calls upstream exhausts, with the chain of rates, copies, tries and calls, and a `load.fan_out` on that flow is a `load.conflict`. Calls a constant bounds take their number from `load.fan_out` |
| `cost` | a function or op `via cost.budget` that reads, in some state, a product of growth factors that multiplies one factor twice (`cost.blowup`), or has a factor past its budget's ceiling (`cost.over_budget`): `{ within = account.transactions }` allows that field's factors, `{ within = account }` the collections of one account and the records below it, `{ all = true }` any factor once, and a plain budget a constant number of rows. A factor is one owner's collection field, such as `account.cards`; `cost.union { over, of }` makes a table field the product of its owners' fields, and `cost.order { log10 }` hints at a field's size for the listing. Each finding names the product, the state and each regime: a limit a guard keeps for the state that a step breaks. One within its budget whose cost rests on a regime with an unbounded multiple (`cost.regime`); one that calls a function or op whose reads are not known. `cost.tolerate { regime = { account.cards_this_month }, why = "a monthly report" }` shows a known one as expected: its `blowup`, `over_budget` and `regime` name the fields whose factors it accepts in that breach, and a product with any breach it does not name still fires. It covers its function's or op's own command and each product a caller reads inside a call of it, and a named field that makes no such breach, or a tolerance that names none, is `cost.undecided`. Calls to other services are a second measure: a function `via cost.call { to = SERVICE, quota = QUOTA }` is one call, its body's own calls are the service's work, and the budget's `calls_within` or `calls_all` bounds them, a constant number where neither is in effect. A rate limit is a declared value `cost.quota NAME { of, scope, shared, source }`. Calls that grow with a factor and draw on a quota are `cost.rate`, under a `clock.limit` `cost.unfinished`, and under `clock.cancel { stops = false }` `cost.outlives`, each tolerated by the field of its name. `LANGUAGE.md` section 10 has a worked example |

## Layers

Layers run in the fairbanks host, not in this skill: the code layers, the document layer and the carry back. You start the host with this plugin's `work-subagents` skill. While it runs, each committed design edit that checks clean becomes a change that the layers carry forward. The `deliver.check` values name the commands a worker runs before it finishes, each a program and its arguments, and `design/meta/settings.toml` holds the tool's settings. Machine settings live in `.fairbanks/local.toml`. The host keeps its own state under `.fair/`, beside `design/`. Do not edit it.

## Edge Cases

- **Several machines.** Each machine moves its own record's state field, and a rule about another machine's state names it through its record. Write `over attempt.state` to run a machine over the var `attempt`, so the machine's fields and `attempt`'s are one place that effects and other machines read as `attempt.field`. `over launch_attempt.state`, over the record type, gives the machine an instance of its own. One folder may hold machines over different records: each rule names its machine with `for`, or sits under it.
- **Peers.** Nodes that pass work to each other, such as a replica that escalates a command to the master, are one component per role. Each role runs a machine per command, `for c ∈ commands`, and the events between them carry the command's id with `via key`, so each reaches that command's instance. A receiver reads an event's fields as any value of their types, not as what the sender put in them. So state what a reply can hold by the field's type, `type known_write = write_outcome where self ≠ unknown` with the field `write: known_write`: the check holds each send to the type, and the receiver's rules read the refined value. Write each fact under one role's machine, `for MACHINE`. A rule that relates one role's instance to the other role's copy of the same command is not checked yet.
- **No contract.** Leave out the contract and name no ops.
- **A large repository.** Give each subsystem its own folder, with its interface as its `pub` nodes, and split each file into sections.
- **An existing prose design.** Translate it into the formal model, and account for each source sentence: encoded by the model, or released as not design, with the reason.
- **A fact the form cannot say.** Look through the forms of step 8 first. When none fits, report the gap to the fairbanks project. Do not add syntax the parser cannot read.
- **The reference and the checker disagree.** Believe `check design`.

## Tips

- One fact per line. If a line needs "and", it may be two nodes.
- Use a subset's name wherever the model means that set.
- Write an event variant as `enum.variant`, as in `flow a → b { ev.take }`. A bare variant whose name std.core also declares, such as `take`, `first` or `lines`, resolves to std's.
- Give each outcome a caller can observe its own field. One flag for two outcomes, such as a reply's status and whether its write committed, makes the checker report breaks on paths that are normal.
- A contract, `∈`, is a decision, not an omission, and is settled once set. Mark an undecided value with `?`.
- Organize folders and sections by design decision, not by the code's layout.
- Render a node in the tile view to see what a code worker reads of it.
