# Using the fairbanks command

`fairbanks` checks a `.fair` design, reads and edits it, lifts Rust code into it, and runs the checks a project declares. This page covers each command, its exit codes and the settings it reads. To install it, see the [README](../README.md#install). To run a whole job, see [Getting started](getting-started.md).

## Commands at a glance

| Command | What it does | What it changes |
|---|---|---|
| `fairbanks check [OPTIONS] <NAME> [WORDS]...` | Runs the design check, or another check in the list `fairbanks checks` gives. | Nothing in your files |
| `fairbanks checks [-C DIR]` | Lists the checks that `fairbanks check` runs by name. | Nothing |
| `fairbanks design <OP> <DIR> ...` | Formats, reads, checks or edits a design folder. | Design files, for `fmt`, the tie ops and the edits |
| `fairbanks lift [OPTIONS] <DESIGN> <WHAT>` | Lifts Rust code into a design folder. | Design files |
| `fairbanks scratch <OP>` | Makes, lists and promotes from [scratch spaces](#scratch-spaces). | A new folder, or another project's design with `promote --write` |
| `fairbanks merge setup [DIR]` | Has git [merge a design's tables by row](#merge-two-branches). | The repository's git config |
| `fairbanks commit [-m MESSAGE] [PATHS]...` | Commits the design files a tooled project keeps out of the code branch. | The job's design branch |
| `fairbanks attention` | Lists what waits on you in this checkout's job. | Nothing |
| `fairbanks why <FILE:LINE>` | Names the commit, cause and decision a line comes from. | Nothing |
| `fairbanks orphans [--remove JOB]` | Lists the jobs no checkout has. | Nothing, or that job's refs with `--remove` |
| `fairbanks serve [OPTIONS]` | Runs a host for an external orchestrator. | [Your branch, refs and `.fairbanks/`](#serve-a-host) |
| `fairbanks mcp` | Serves the MCP server on standard input and output. The plugin starts it. | What the session asks for |
| `fairbanks version` | Prints the version. | Nothing |

Add `--help` to any command or `design` op to print its arguments.

Words used here:

- A **node** is one named thing in a design, such as a type, a rule or a state machine.
- A **tie** links a node to the code that carries it.
- A **scope** is the one folder or node you limit a command to.
- A **finding** is one line that a check reports.
- A **host** is the process that carries design changes into code and pages.
- A **job** is the work of one host on one branch, in one checkout.
- A **layer** is one step of a job, such as writing the pages.
- An **event** is something in a job that needs an answer.
- **Refs** are the names git gives to commits. A host keeps some for each job.

## Run a check

Run `fairbanks check design` in your checkout before you commit. It checks the files as they stand, committed or not.

```console
$ fairbanks check design
design: failed
error[steps.breaks] items.fair:42 item_lifecycle.r_reopens_bounded: step item_state.done on item_event.reopen → item_state.active (case 1) of item_lifecycle breaks item_lifecycle.r_reopens_bounded when ...
...
2 errors, 0 warnings and 0 gaps. A warning fails this check, as it fails the CI's, and a gap fails nothing.
```

A finding gives its severity and code, then the file and the line. Most findings also name the node.

| Severity | Meaning | What to do |
|---|---|---|
| `error` | The design is wrong or contradicts itself. Fails the check. | Correct the design. |
| `warning` | The design is doubtful. Fails the check. | Correct it too. |
| `note` | The design leaves a question open. | Answer it when you can. |
| `gap` | Something is not confirmed or not checked. | Look at it. For a stale tie, see [A normal day](#a-normal-day). |

A function with no body states what its answer has to meet. The check asks whether some answer meets all of it for every input. Where it finds an input for which none does, that is an error. Where it cannot tell, that is an error too, `steps.undecided`. Either the design leaves something out, or the check cannot find the answer, and `via met_by` under the function states one.

For a rule that fails, run `fairbanks design explain DIR RULE`. For the meaning of each code, run `fairbanks design reference kinds`.

To check one part, add a scope, as in `fairbanks check design item`. Use `.` for the design folder itself. The check of one part gives the findings the whole check gives there, in less time. It also fails while a design file anywhere else does not read.

On a large design, a long check, edit or `fairbanks design poke` says on standard error how far it is. You can stop it at any time, since an edit writes its files only at the end.

### Run a declared check

A project declares its own checks in the design:

```fair
deliver.check test { program = "cargo", args = ["test"] }
```

Run it with `fairbanks check test`. Words after the name are added to its command, before any `--`. Use them to run less of it, as in `fairbanks check test --test host`.

### List the checks

`fairbanks checks` lists the name of each check, then a tab and the command it runs. Besides `design` and the checks a project declares, the list holds a docs check and a doctest check of each Cargo package the design ships, such as `cargo_doc_zhes04n6`. The docs check builds the pages of that package alone. It fails on a warning, and on a link in the docs that leads nowhere.

A host runs every check in the list before its job settles. A host [limited to some deliverables](#choose-what-a-host-works-on) runs only some. Run them in your CI too, so that a host never starts work on a fault that `main` already has.

### Check options

| Option | Default | Meaning |
|---|---|---|
| `-C <DIR>` | `.` | Runs as if started in `DIR`. |
| `--json` | off | Prints the run as JSON. |
| `--cut` | off | Prints only the first and last few KiB, with a line that counts what is left out. |
| `--work-limit <N>` | 20000000 | Sets the prover's work budget for each goal. |
| `--timeline-limit <N>` | 2048 | Sets the prover's budget of timeline points for each start. |
| `--part <NTH/COUNT>` | off | Asks one part of the design's goals, such as `1/4` for the first of four. The design passes its check where each of the four passes, so four machines can share one check. It takes no node or folder. |

The two limits and `--part` apply only to the design check. Raising the limits helps only when a rule is reported undecided.

> [!NOTE]
> Write every option before the name of the check. After the name, `fairbanks` still takes the options of this table as its own. To pass such a word to the check, write `--` in front of it, as in `fairbanks check NAME -- --json`.

A running host puts the check in its queue. With no host, the command runs it. Outside any repository, and in a project below the repository's top that holds its own `design/`, only `design` runs.

## A normal day

1. Edit the design, the code or both.
2. Run `fairbanks design fmt design`. A node you added by hand needs the id that `fmt` gives it.
3. Run `fairbanks check design`.
4. Run `fairbanks design stale design` to list the nodes whose text or code changed.
5. Compare each listed node with its code. Correct the one that is wrong. Leave a node as it is where a host is to write its code.
6. Run `fairbanks design confirm design NODE` for each node that now holds.
7. Commit with `git commit`. In a [tooled project](#project-settings), commit the design with `fairbanks commit`.

Here a constant changed in the code, so `stale` names its node:

```console
$ fairbanks design stale design
queue.capacity: 0 rules rest on it
  changed src/lib.rs:4 CAPACITY
1 node to look at again; 5 ties confirmed, 0 never confirmed, 0 gone
```

After you correct the design, confirm the node:

```console
$ fairbanks design confirm design queue.capacity
confirmed queue.capacity src/lib.rs CAPACITY
compared queue.capacity with its code
```

## Work on a design folder

`DIR` is the design folder. Name a node by its path from that folder, such as `jobs.job`, or by its id. The [language guide](../plugin/skills/fair-compact/LANGUAGE.md) explains the language.

### Format and test a design

| Op | What it does |
|---|---|
| `fmt DIR` | Writes each file in its stored spelling and gives every node an id. Writes nothing while a file does not parse. |
| `fmt DIR --check` | Names each file `fmt` would change and each node whose id it cannot tell, and writes nothing. Fails when there is one of either. |
| `audit DIR` | Counts the rules by how they are shown, and the Rust items with no tie. `--dangling` lists those items by crate. |
| `poke DIR [SCOPE]` | Makes each small change of the design in turn, and lists those that no rule or type notices. |
| `poke DIR --changed` | Does so only where an edit of the design can have left a change unnoticed, and leaves out what went unnoticed before the edit. It compares with the design where your branch forked, or in the folder you name with `--base`. |
| `obligations DIR` | Prints each statement the design makes, with its id, kind and input condition. |
| `view DIR VIEW OUTPUT` | Prints each line of a command's output that departs from the layout in the design. `OUTPUT` is a file, or `-` for standard input. |
| `blind DIR OUT` | Writes a copy with opaque names and no comments into an empty folder, to test whether the design explains itself. |

`obligations` and `surface` can show one code deliverable. Their `--help` has the options.

### Read a design

| Op | What it does |
|---|---|
| `walk DIR [SCOPE]` | Reads the design from its entrypoints down, one level at a time. |
| `show DIR NODE` | Prints a node with its id and attributes. |
| `refs DIR NODE` | Lists every place that names the node. |
| `trace DIR NODE` | Follows a node from intent to rule, code, test and evidence, and marks each break. |
| `facts DIR NODE` | Prints what the tied code says at each of the node's ties. |
| `interface DIR FOLDER` | Lists what a folder exports. |
| `render_interface DIR FOLDER...` | Prints the exports of folders as one view. |
| `grants DIR COMPONENT` | Lists the operations a component may call. |
| `surface DIR` | Prints a short outline of the whole design. |
| `map DIR [--unproved]` | Prints the whole design as JSON for a program that shows it. The [`fair` usage page](https://github.com/Nebopolis/fair-lang/blob/main/docs/usage.md#fair-map-dir) has its fields. `--unproved` asks the prover nothing. |
| `open DIR` | Lists every open value, debt and question, the most reached first. |
| `untyped DIR` | Counts the expressions that have no type. |
| `shape DIR` | Counts how connected the design is and how much of it is prose. |
| `costs DIR` | Lists the functions that have a cost budget, the costliest first. |
| `explain DIR RULE` | Shows why a rule fails or stays undecided. |
| `profile DIR [FILTER]` | Shows where the prover spends its work. `--undecided` keeps the goals it could not decide. |
| `diff DIR AFTER` | Lists what differs in the design in another folder. |
| `same DIR [--base OLD]` | Says which changed nodes still say what they said. Fails when a code item has lost its last tie. |
| `review DIR --base OLD [NAMES]...` | Prints nodes compared with an earlier design, as a reviewer receives them. |
| `render DIR NAMES... --view design\|annotated\|tile\|doc` | Prints nodes as one reader receives them. |
| `reference [TOPIC]` | Prints the language reference and takes no `DIR`. `TOPIC` is `grammar`, `kinds`, `std` or `std.NAME`. |

### Keep ties current

| Op | What it does |
|---|---|
| `ties DIR NODE` | Lists the node's ties. |
| `code_ties DIR FILE [ITEM]` | Lists the nodes tied to a code file or to one item. |
| `tie DIR NODE FILE [ITEM]` | Adds a tie and records the item as confirmed. `--role` is `carries` (the default), `places` or `tests`. |
| `tie DIR --from FILE` | Adds a file of rows, all or none. A row is node, file, item and role, split by tabs, and the last two may be left out. `-` reads standard input. |
| `untie DIR NODE FILE [ITEM]` | Removes a node's ties to a file, or to one item of it. |
| `stale DIR` | Lists each node that changed since someone compared it with its code or a host carried it, and each whose tied item changed since its tie was confirmed or is gone. |
| `confirm DIR NODE` | Records that you compared the whole node with its code. Use this one after `stale`. |
| `confirm DIR NODE FILE [ITEM]` | Records only how the tied items of that file stand now. |
| `confirm DIR --from FILE` | Does the same for each line of a file, all or none: a node, an optional file and an optional item, split by tabs. `-` reads standard input. |
| `confirm DIR --all` | Records only how every tied item stands now, as for a design you have just built. |

Name a code file from the project, such as `src/lib.rs`. `confirm` fails when everything you asked it to record is already recorded.

### Edit a design

| Op | What it does |
|---|---|
| `rename DIR NODE TO` | Renames the node and every reference to it. |
| `set DIR NODE VALUE` | Writes a new value for a constant and keeps the constant. |
| `resolve DIR NODE VALUE` | Gives a value to a constant left open. It writes the value in every place that uses the constant, and removes the constant when no other folder names it. |
| `add DIR NODE MEMBER` | Adds a field or a variant, and lists what reads the node. |
| `export DIR NODE` | Marks the node `pub`, so other folders can use it. |
| `unexport DIR NODE` | Takes the mark away, and lists the importers it breaks. |
| `move DIR NODE TO` | Moves a top-level node to the end of a file. |
| `split_file DIR SECTION TO` | Moves a section and its nodes to a file. |
| `split_at DIR SECTION AT NAME` | Starts the new section `NAME` at the node `AT`. |
| `merge_files DIR FROM INTO` | Moves every node of one file to the end of another, and removes the first. |
| `merge_sections DIR FROM INTO` | Moves one section's nodes after another's. |
| `settle DIR NODE ROW` | Gives a node its id when `fmt` cannot tell which it had. `ROW` is that id, or `fresh` for a new one. |
| `reach DIR EDIT` | Lists the nodes, rules, ties and code an edit touches, and writes nothing. |
| `compare DIR EDIT --or EDIT` | Does the same for several edits. |

Name a design file from the design folder, such as `queue/queue.fair`. An edit that would add an error is refused and writes nothing. Add `--preview` to print the diff without writing it.

`reach` and `compare` take the folder once, then the edit without it:

```sh
fairbanks design reach design rename queue.capacity limit
fairbanks design compare design set queue.capacity 5 --or set queue.capacity 200
```

Each prints `checked` for an edit that can stand and `refused` for one that adds an error. The command exits with code 1 when it refuses any of them.

The ops in the last three tables take `--json`, except `walk`, `surface`, `map` and `reference`. For `reach` and `compare`, write it before `DIR`.

### Merge two branches

Three tables under `meta/` hold one row for each node, tie or confirmation: `ids.tsv`, `ties.tsv` and `confirmed.tsv`. Git merges a file by its lines, so two branches that each add a row conflict, or leave a table that `fairbanks` refuses to read. The merge driver of `fairbanks` merges the rows.

Commit these lines in `.gitattributes`:

```text
**/design/meta/ids.tsv merge=fair-table
**/design/meta/ties.tsv merge=fair-table
**/design/meta/confirmed.tsv merge=fair-table
```

Git runs a driver only when the repository's config states it. `fairbanks design fmt`, and each op that writes a table, add it to the config when `.gitattributes` names it. In a clone where you have run none of them, run `fairbanks merge setup`. One run serves every worktree of the clone.

| The two branches | What the merge gives |
|---|---|
| Changed different rows, or a row alike | Every change |
| Changed one tie, or the place or name of one node, in two ways | A conflict that names the row |
| Gave one new node two ids | A conflict that names both rows |
| Confirmed one item over different code | No confirmation, and a line that names the node to compare again |
| Changed the text of one node | One row for it. Run `fairbanks design fmt` to bring it up to date. |

After a merge, run `fairbanks design fmt design` and `fairbanks check design`.

When git has already left a conflict of lines, run `fairbanks merge setup` and then `git checkout --merge design/meta`. Git then merges the tables again by row, over anything you changed in them since.

> [!NOTE]
> The merge button and the merge queue of GitHub run no driver. Merge the main branch into yours on your machine first, so that GitHub has no table left to merge.

## Compare a design with traces and probes

`fairbanks check design` judges the design alone. With `--traces` or a probe option it also compares the design with the real program and the real world. It holds a recorded trace of the program to the state machines, and it runs probes.

```console
$ fairbanks check --traces verify/traces/todo.jsonl design
design: passed
Read 4 .fair files.
0 errors, 0 warnings and 0 gaps. A warning fails this check, as it fails the CI's, and a gap fails nothing.
[trace] verify/traces/todo.jsonl: no mismatch, but not all is checked (10 events, states 3/5, transitions 4/25)
[trace] item_lifecycle: not checked at 9 steps: the trace leaves out `blocker`
...
[trace] item_lifecycle: not checked at 9 steps: a trace has no way to record `finished`
  item_lifecycle: states 3/5, transitions 4/25
[trace] item_lifecycle: no trace covers the transition `active --(item_event.block)--> blocked`
...
```

What departs is no finding of the design, because the code, the trace, the world or the design may be what is wrong. `fairbanks` prints it after the check, and the command exits 1. Find out which one is wrong before you change any of them.

`conformant` in the line of the trace file means that the check judged the whole trace and found no mismatch. `no mismatch, but not all is checked` means that the trace leaves out values that a step reads or writes, and that the design allows the step for some value of them. A `not checked` line names each such value. It does not fail the command, so read these lines before you rely on a trace.

| Option | Meaning |
|---|---|
| `--traces <FILE>` | Holds the steps of a JSONL execution trace to the machines. |
| `--probes` | Runs the commands that test what the design says of the outside world, from each `deliver.verify` folder. With none declared, it reads `verify/probes` beside the design folder. |
| `--probes-dir <DIR>` | Runs the `*.toml` probes of this one folder instead. |
| `--write-probes` | Runs the probes and writes what they observed into the design's `meta/probes.tsv` and `meta/sizes.tsv`. |
| `--require-coverage` | Fails when a trace or a probe leaves something uncovered. Without it, missing coverage passes. Needs `--traces` or a probe option. |

These options apply only to the design check, and not together with `--json`. They read the design as its files stand. While the design has an error that hides what it says, such as a line that does not parse, a name that stands for nothing or a type that does not fit, `fairbanks` compares nothing and the command exits 1. It exits 2 when it finds no event in the trace file, no probe to run, or no state machine for `--traces`.

## Write traces and suites from a design

| Op | What it writes |
|---|---|
| `design write-traces DIR OUT` | Traces that together take each transition of the state machines, into the file `OUT`. Fails when no run is found to take one, and names it. |
| `design write-suites DIR OUT` | What the design asks of its code, into the folder `OUT`: `obligations.jsonl`, `vectors.jsonl`, `negative.jsonl` and `boundaries.tsv`. |

## Lift Rust code into a design

`lift` reads Rust code and writes a design of it, with ties. It makes the design folder if it is missing.

```sh
fairbanks lift design crate crates/parser
```

Give each path of code from the top of the repository.

| What | What it lifts |
|---|---|
| `workspace PATH` | The members of the workspace whose manifest is in `PATH`, or the package there when no workspace holds it |
| `crate PATH` | The package whose manifest is in `PATH` |
| `module PATH MODULE` | One module of that package, such as `reader::index` |
| `file PATH` | One Rust file |
| `normalize` | No code. It rewrites the design files so that a later lift adds to them. It takes none of the options below. |

| Option | Meaning |
|---|---|
| `--scip <FILE>` | Reads a SCIP index, such as `rust-analyzer scip` writes, so that each lifted effect states the effects it calls. |
| `--rustc <FILE>` | Reads the rustc driver's index, which also tells calls always made from calls that may be made. |
| `--inside` | Lifts private items too. |

Give `--scip` or `--rustc`, never both. Without either, no lifted effect states its calls.

The index for `--rustc` comes from `fair-facts-driver`, a program in this repository that you build yourself. It links to the compiler, so build it with the newest stable Rust, in a checkout of this repository:

```sh
rustup component add rustc-dev
cd crates/facts/fair-facts-driver
cargo build --release
```

Then write the index of your own project and lift with it. The project needs a `Cargo.lock`:

```sh
path/to/fair-facts-driver index . --out calls.idx
fairbanks lift design --rustc calls.idx crate .
```

Keep the checkout of this repository, because the program first tests itself on an example there.

Lift again after the code gained items. If you edited the design by hand since the last lift, run `fairbanks lift design normalize` first, because a lift adds nothing to files in another form. A later lift adds a node for each new item and changes no node that the design holds. It names each new variant, field or trait method that such a node does not state, and still exits 0. Here the enum `Refused` gained a variant:

```console
$ fairbanks lift design crate .
fairbanks lift: 0 files written
left out, since a lift adds nodes and changes none: state these in the design
  `jobs.refused` states no `Closed` of `Refused` in src/lib.rs
```

State each one in the design by hand. A lift adds nodes only to a crate whose `via deliver.code` line in the design says `ties_only = true`, as a lift writes it. For any other crate it fails when there is an item to add.

## Scratch spaces

A scratch space is a design project that ships nothing. It is a folder and a git repository of its own, on the branch `scratch`. Use one to reason once, try something, or keep a design that ships nothing, beside the projects it is about.

It holds each codebase as a submodule at `code/NAME`. Its design declares `deliver.design` for itself, and `deliver.code` with `ties_only = true` for each codebase, so no layer writes code. It imports the design of each codebase that has one, so your design reads it with `use extra.NAME.FOLDER { … }` and ties to its code as `code/NAME/...`. A `use extra.NAME` with no braces clashes with the space's own folder `NAME`, so name the members or a folder under it.

### Make one

```sh
fairbanks scratch new idea ~/code/app ~/code/lib --about "Can the queue drop a lock?"
```

| Option | Default | Meaning |
|---|---|---|
| `CHECKOUT...` | The checkout around the current directory | A folder in a git checkout of each codebase |
| `--about <TEXT>` | A line that says the question is still to be written | The question the space is for |
| `--in <DIR>` | `fairbanks/scratch` in your data folder, `XDG_DATA_HOME` when it is an absolute path, else `~/.local/share` | The folder to make the space in |

The name of a codebase is the last step of its origin's address without `.git`, or else the name of its main checkout's folder. A character that a design name cannot hold is written `_` in the design. The submodule is at the commit `origin/HEAD` names, or else the tip of the default branch. This needs no network. A design that does not read is left out of the imports, and the command says why. The imports name absolute paths, so a worker's worktree reads them.

Two limits follow from the submodules. A worker's worktree holds `code/NAME` as an empty folder, so a worker reads the design of a codebase and not its files. Each submodule borrows its objects from the repository it was cloned from, so moving or deleting that repository breaks it.

Then check it with `fairbanks check -C <DIR> design`, and run a host on it with `fairbanks serve` or `start`, as on any project.

### List them

`fairbanks scratch list` shows each space in your data folder: its question, the commit of each codebase and how many commits the landed one is ahead as this machine knows, which it does not for a codebase cloned from a bare or shallow repository, how many nodes it has, and whether a host runs. A folder that does not read is listed with the reason. `--json` prints the same.

### Promote nodes into a project

```sh
cd ~/.local/share/fairbanks/scratch/idea
fairbanks scratch promote ideas.queue ideas.drop --into ~/code/app --file queue.fair
```

Name each node at the top of a file that you take. `--into` is a folder of the project, and `--file` is a file under its `design/`. `-C` names a folder of the space, and is the current directory without it.

Without `--write` nothing changes. The command prints the text it would add, the findings of the design check it adds and clears, the ties it brings or leaves out, and what a host working on all deliverables would then write. These findings are the design's. The ties and the code are checked by `fairbanks check design` in the project, such as a node that nothing reaches in an adopted crate.

With `--write` it writes the same into the project's working tree. It commits nothing and starts nothing. The nodes stay in the space, and they get new ids in the project.

- A name of `extra.NAME.` for the project's own codebase becomes the project's own: written bare, with the `use` line that brings it from another folder, or with its folder, such as `paint.shade`, where two folders hold that name.
- A name of another import stays only where the project has an import of that name.
- A node that names another node of the space is refused unless you name that one too. The message lists each.
- A tie into `code/NAME` becomes a tie of the project's deliverable that holds the file. A tie with no such deliverable, whose item the project no longer holds, or that names no file, is left out and said.
- A promote is refused where a name would mean something else in the project, such as a bare name that the target folder has for another node.

A promote is also refused when a name is taken in the target folder, when a design does not parse, or when the project is no codebase of the space. Where the change adds an error, `--write` writes nothing, and the command exits 1 with or without `--write`.

## Follow a job from the shell

These commands need no host. Run them in the job's checkout.

- `fairbanks attention` lists findings that need an edit, open events, and what holds the job from finishing.
- `fairbanks why design/items.fair:3` names the commit that last changed the line, the cause the host recorded, and the decisions made on that change.
- `fairbanks commit` takes every local design file that differs, or only the paths you name. A native project refuses it, because `git commit` commits its design.
- `fairbanks orphans` lists each job whose checkout is gone. `--remove JOB` deletes that job's refs, and takes the job's hash of eight hex digits.

When a part of the job does not read, `attention` and `why` name that part, print the rest and exit with code 1. Something in the part they could not read may still wait on you.

To answer an event with `fairbanks commit`, put the trailer `Fair-Answer: <event> <choice>` in the message. Such a commit needs no changed file.

> [!WARNING]
> A checkout that you moved also shows in `fairbanks orphans`. Check the job before you remove it.

## Serve a host

`fairbanks serve` starts a host for an external orchestrator, prints the path of its socket, and runs until the job finishes. It exits 1 if the host ends before that.

> [!WARNING]
> Run `serve` in a worktree on a feature branch. On a checkout of a default branch it first switches the checkout to the branch `fair/scratch`, also with `--paused`. The host then commits on the job's branch, keeps refs under `refs/fair/jobs/` and writes its state in `.fairbanks/`.

| Option | Default | Meaning |
|---|---|---|
| `-C`, `--dir <DIR>` | `.` | The checkout to serve |
| `--socket <PATH>` | `.fairbanks/host.sock` in the checkout | The socket to bind |
| `--paused` | off | Starts the host paused until it is resumed |
| `--deliverables <WORD>…` | what the job has, else all | The [deliverables](#choose-what-a-host-works-on) the host works on, separated by commas |

The [README](../README.md#what-it-does) introduces external orchestrators and the Claude Code plugin.

### Choose what a host works on

A host works on every deliverable your design declares. Name some when you start it, and it plans, carries, reads and settles for those alone. Each word is one of these:

| Word | Names |
|---|---|
| `code`, `workspace`, `page`, `design`, `verify` | Every deliverable of that kind |
| A design folder, such as `hosting/layers/code` | The deliverables that the folder's `via` lines declare |
| The path of a named value, such as `docs.oncall_page` | That deliverable |

For example, `--deliverables design,page` works on the design and the documents and leaves the code alone.

- A new crate is added to its workspace only by a host that also works on that `workspace`. Name both where your design declares one.
- Removing a declaration from the design still removes what it shipped.
- A `via` line on the top folder of the design has no word of its own. Name its kind.
- A word that names nothing is refused at the start, also a kind that your design declares no deliverable of. To have the design itself questioned, it needs a [`deliver.design`](#a-design-that-workers-question-and-build-on). After you add one, run `fairbanks design fmt` and commit what it writes.
- The job keeps its choice until it finishes. A later start that names none takes it. A start that names another set is refused.
- What the host leaves out keeps its outputs and its record. The next host that has it still owes the work.
- The host settles on the design check and on the declared checks of its deliverables. It also runs the checks that belong to no deliverable when it works on one whose work runs checks, such as `code`. A check that a `workspace` declares runs only when you name that workspace too. Its design check reads the findings of its deliverables alone and says so.
- A hand edit of what it leaves out is recorded as a `left-out-edit` row that names the deliverable: an edit of a carried output, a file added to a folder that the deliverable fills, or an edit of its ties. The next host that works on that deliverable reads from before the edit and takes it. An edit that you take back leaves no row.
- A word that a rename leaves naming nothing fails the design check. Finish the job and start it with the new word.
- An edit of a file that none of its deliverables writes or watches needs no reader, unless it changes what the design says.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | The command did its work, or the check passed. |
| 1 | The command failed or was refused, the check failed, or the command could not write its output. |
| 2 | The command line is not valid, or `fairbanks check` could not finish or could not write its result. |

Some commands print what they have and still exit 1, because the answer is not whole or not good:

| Command | When it exits 1 |
|---|---|
| `fairbanks attention`, `fairbanks why` | A part of the job does not read. The output names it. |
| `fairbanks design fmt` | It cannot tell which id a node has. It names the node and the ids. Run `fairbanks design settle DIR NODE ROW` for that node. |
| `fairbanks design surface`, `fairbanks design audit` | A design file does not read. |
| `fairbanks design reach`, `fairbanks design compare` | An edit you gave is refused. |
| `fairbanks scratch promote` | The change adds an error. The output says what it would write. |

A check that could not finish says what happened. You do not know yet whether the tree is good:

| What happened | What to do |
|---|---|
| The scope names nothing in the design. | Name one real folder or node. |
| The folder holds no design, or the project declares no check of that name. | Correct `-C` or the name. The message lists the declared checks. |
| A declared check ran outside a repository, or in a project below the repository's top. | Run it in a project at the top of its repository. Only `design` runs elsewhere. |
| An imported project is missing or has another version. | Correct its entry in the [project settings](#project-settings). |
| The settings file for this machine is not valid. | Correct the line of `.fairbanks/local.toml` that the message names. |
| The plugin and the binary speak different protocol versions. | [Update both together](integration.md#install-the-claude-code-plugin). |
| The check ran out of time. | Raise `check_timeout_secs` in the [machine settings](#machine-settings). |
| The run was stopped, could not start or lost its result. | Run it again. |

Other commands fail when the folder holds no design, or when a node, filter or file you name matches nothing. Only `lift` can start a design in an empty folder.

`fairbanks` compares the protocol versions before it runs a command. When they differ, every command line except a valid `fairbanks check` exits with code 1, also `--help` and a line that is not valid. The merge driver, which git runs, compares none.

## Project settings

Settings that every clone shares live in `design/meta/settings.toml`. Every key is optional.

| Key | Default | Meaning |
|---|---|---|
| `mode` | `"native"` | `"native"` commits the design with the code. `"tooled"` keeps the design out of the code branch, on a local design branch. Git must ignore the design files, and `check design` refuses a design committed on the job branch. |
| `scratch_branch` | `"fair/scratch"` | The branch a host commits on when the checkout is on a default branch. |
| `tend_design` | `false` | Whether a settled host goes on to work on the design, one crate at a time. It writes each crate's design again once, compares it with the code, and compares each part again after a change. This uses the login of your workers with nobody asking. |
| `checks_read_design` | `true` | Whether a program that your checks run may read the `design` folder. When you set it to `false`, each check runs in a checkout without that folder, and a check that passed does not run again after a change of the design alone. |
| `models` | empty | The model for each layer, by the layer's name. |
| `model_reader` | unset | The model that reads a person's edit. |
| `imports` | empty | Other projects this design reads, each under a name you choose. |

```toml
model_reader = "sonnet"

[models]
document = "sonnet"

[imports.people]
path = "../../people/design"
version = "1.0"
```

An import needs both keys. `path` is the other project's design folder, absolute or from this design folder. `version` is the language version on the first line of that project's `project.fair`. In the design, write `use extra.people`, then name a node as `people.role`.

An unknown key, an unknown layer or a value of the wrong type is an error that names the line.

## Machine settings

Settings for one machine live in `.fairbanks/local.toml` in the checkout. Every key is optional, and every number is at least 1.

| Key | Default | Meaning |
|---|---|---|
| `worker_cap` | 4 | The most agents a host gives a task at once. |
| `check_concurrency` | 2 | The most checks that run at once. |
| `check_timeout_secs` | 1200 | How many seconds one check may run. |
| `target_cap_gib` | 20 | How many GiB the shared build folder may hold. Past that, the builds of older lockfiles go first, the longest unused before the rest. |
| `check_wrapper` | `[]` | The command each declared check runs under, as a list of words. The design check does not use it. |
| `cache_env` | empty | Environment variables for the declared checks. |
| `orchestrator` | unset | The command that starts a host through your external orchestrator, as a list of words. |

```toml
check_timeout_secs = 600
check_wrapper = ["nice", "-n", "10"]

[cache_env]
CARGO_TERM_COLOR = "never"
```

`fairbanks` reads one file whole: the checkout's, else the main checkout's, else the defaults. Two files are never merged. A key your worktree's file leaves out takes its default, not the main checkout's value.

The plugin runs `orchestrator` when a session starts a job without naming a mode and no host serves that job. It adds the checkout's path as an argument. When `start` names deliverables, it then adds `--deliverables` and the words, separated by commas. The command must start a host on the checkout's `.fairbanks/host.sock` and exit with code 0 within 30 seconds, while the host keeps running.

`orchestrator` is looked up on its own. The first file that sets it decides: the checkout's, the main checkout's, then your own `~/.config/fairbanks/local.toml`, which accepts no other key. An empty list in a checkout stops the search. A list whose first word is blank, such as `[""]`, is an error, and no wider file is tried. The environment variable `FAIRBANKS_ORCHESTRATOR` overrides all three. Write it as words split by spaces. A blank value turns the orchestrator off.

## Documentation page fields

A `deliver.page` declares documentation that `fairbanks` writes from the design. This one, in a project's `design/project.fair`, asks for a guide to a small queue crate:

```fair
deliver.page queue_guide {
  path = "../docs/queue.md",
  about = "Somebody who puts names in the queue from Rust.",
  covers = { capacity, queue, has_room, joined }
}
```

Commit the declaration, and the running job writes `docs/queue.md`. The job writes the page again when a covered node changes.

You can add sections of your own to a page, and pages of your own to a folder that a `deliver.page` names. The job keeps both as you wrote them. The job plans which pages such a folder holds. When a page that the job wrote is no longer planned, the job deletes it, unless you edited it.

| Field | Default | Meaning |
|---|---|---|
| `path` | required | A `.md` file, or a folder of them, from the design folder. |
| `covers` | required | The folders, sections and nodes the page documents. |
| `reach` | `public` | `public` covers only what the page's folder sees. `internals` also covers private nodes. |
| `exclude` | empty | Parts of `covers` to leave out. |
| `about` | empty | Whom the page is for and what it covers. |
| `kind` | `guide` | The genre: `guide`, `reference`, `architecture`, `tutorial`, `overview`, `index` or [`summary`](#a-summary-of-the-project). For `index`, write `doc_kind.index` and add the line `use std.deliver { doc_kind }` to the file, because the language also has a function named `index`. |
| `coverage` | `complete` | `complete` needs every covered node on the page. `selective` documents a chosen subset. |
| `index` | `README.md` | The index file, when `path` is a folder. Name a `.md` file inside that folder. Any other name fails `check design` with `docs.index`. |
| `indexes` | empty | Other `deliver.page` declarations this one indexes. They are written first. |
| `diagrams` | `auto` | `auto` offers Mermaid diagrams drawn from the design. `none` leaves them out. Write it in backticks, as in ``diagrams = `none` ``, because `none` alone is an empty value. |
| `polish` | `true` | Runs an editorial review of the finished pages. |
| `findings` | empty | The check kinds and codes whose findings the page shows. |

### A summary of the project

A page with `kind = summary` says what the project is, for a person who has a minute or for a program that shows it, such as a dashboard:

```fair
deliver.page about_the_queue {
  path = "../docs/summary.md",
  kind = summary,
  about = "Somebody who has to decide whether to use the queue.",
  covers = { queue, has_room }
}
```

The page says what the project does and for whom, how its main parts work together, and what it depends on. It has at most 250 words, and the job refuses a longer one. It picks what matters from `covers`, need not state each value and has no diagrams, whatever `coverage` and `diagrams` say. A program finds the file in [`design map`](#read-a-design), where the `choices` of the page have `kind` as `summary`.

## A design that workers question and build on

A `deliver.design` names a design that workers can question and build on. It ships nothing, so the design can be of something that has no code yet, or of a problem you think through:

```fair
via deliver.design {
  path = "..",
  about = "How the queue hands out work when a worker dies. How it does so now is in src/queue.rs."
}
```

| Field | Default | Meaning |
|---|---|---|
| `path` | required | The folder that the design is about, from the design folder. |
| `about` | empty | What the design is for, and the files or addresses that say how things really are. Each worker is told this. |

It brings two layers, `critique` and `build_on`, which [a run](api.md#start-a-run) names. The job does neither by itself. What a run finds is a finding on a node of the design. A choice that only you can make is a finding of kind `major`. Write your answer in the design and commit it, and the job offers to close the finding.
