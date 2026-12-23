# Getting started with fairbanks

`fairbanks` carries compact `.fair` designs into Rust code, documentation pages, and verification suites. If you have not read `.fair` before, start with the [fair-lang getting started guide](https://github.com/Nebopolis/fair-lang/blob/main/docs/getting-started.md).

## The carry loop

A `fairbanks` project declares its deliverables in `design/` with `via deliver.code`, `via deliver.workspace`, `deliver.page`, `deliver.verify`, and `deliver.check`.

A host process watches commits on a job branch and runs a loop:

1. You edit `.fair` files (or code), check them locally with `fairbanks check design`, and commit on the job branch.
2. The host reads the commit and plans work across every affected deliverable and layer (`module_map`, `skeleton`, `bodies`, `cli_docs`, `comments`, `oracle`, `accepted_tests`, `doc_map`, `document`).
3. Workers run in isolated host-owned git worktrees, stage ties through the `ties` tool, and submit results.
4. The host runs declared `deliver.check` commands on the job's tip, records provenance in `.fair/carry` and `design/meta/ties.tsv`, and lands accepted changes onto the job branch.
5. When nothing remains to carry, the host settles (`STATUS: SETTLED`) and reports check results and any open findings.

Direct code edits work in reverse: if you commit a code fix directly, the host finishes the edit against declared checks, carries the intent back up into `design/`, and cascades any downstream updates.

## Native mode vs tooled mode

Project mode is set in `design/meta/settings.toml`:

- **Native mode** (the default when `mode` is omitted): `design/`, generated outputs, `.fair/carry`, and `.fair/findings` all live on the job branch alongside the code.
- **Tooled mode** (`mode = "tooled"`): the `.fair` design stays local on `refs/fair/design/main`, git ignores design files on the code branch, and the job branch holds only code. Use `fairbanks commit -m "..."` to commit design edits on the job's local design branch.

## Why jobs run in a worktree

Every job owns one git worktree, one feature branch, and one host. Keep your main checkout on `main` and create a sibling worktree for each piece of work:

```sh
git fetch origin
git worktree add --no-track -b my-feature ../my-repo-feature origin/main
```

Never call `start` without `job` from the main checkout on the default branch. A host started on the default branch moves that checkout onto a scratch branch so it never writes directly to `main`.

## Running a job with Claude Code subagents

1. Install the `fairbanks` binary and the Claude Code plugin (see [README.md](../README.md#install)).
2. Copy or create `.fairbanks/local.toml` in the checkout if you want custom concurrency or timeouts. Default settings work on both Linux and macOS with no `systemd-run` or OS-specific wrapper.
3. Open Claude Code in the feature worktree and run `/fairbanks:work-subagents`.
4. The skill calls `start(mode: "external")` and spawns the background `fair-driver` subagent.
5. `fair-driver` loops on `poll`, `bind`, and `unbind`, dispatching parallel worker subagents matched to each slot's model tier. Your main conversation stays free and never loads worker briefs.

When you make another commit in the worktree, resume `/fairbanks:work-subagents` so `fair-driver` carries the new commit.

## Handling open events and findings

`fair-driver` returns to the main session whenever the host settles or needs human input:

- `STATUS: OPEN_EVENTS`: inspect each event with `show(id)`. For `question`, ask the user and call `answer(id, text)`. For `decision`, `conflict`, or `stuck`, present the choices listed by `show(id)` and call `decide(decides, why)`. Then resume `fair-driver`.
- `STATUS: SETTLED`: review what landed, declared check results, and any open findings count.
- `STATUS: WAITING`: the host is paused, off its job branch, waiting on `.fair/findings`, or finished. Resolve the condition listed in `status` and continue.

Never edit `.fairbanks/` or `.fair/carry` by hand, and never do a worker's task edits in the main session. Inspect open findings through `show("rows")`. If a finding stands on purpose, remove its line from `.fair/findings` and commit that file alone (using `fairbanks commit` in tooled mode).

## Checking, reviewing, and finishing

Use the CLI at any point in the job worktree:

```sh
fairbanks check design
fairbanks check test
fairbanks design fmt --check design
fairbanks design trace design <NODE>
fairbanks why src/lib.rs:1
fairbanks attention
```

To review a diff or branch against the design before opening a pull request, call the MCP `review` tool and let `fair-driver` run the reviewer slot.

Once the job settles and your pull request merges into `main`:

1. Fetch and fast-forward your main checkout on `main`.
2. Ask Claude Code to call `finish` on the job. `finish` retires worker worktrees, removes check checkouts, merges the local design branch in tooled mode, and stops the host.
3. Remove the feature worktree and delete its branch. Run `fairbanks orphans` to list or prune stale refs from abandoned jobs.

## Adopting an existing Rust crate

You can adopt an existing Rust crate incrementally instead of starting from scratch. `design/language/ties/` in this repository is a live reference for an adopted crate (`crates/code/fair-ties`).

1. **Declare the crate boundary**: Run `fairbanks lift design crate <path>` for a starting draft or write the design folder directly. Mark the crate's design folder with `via deliver.code { path = "../path/to/crate", adopted = true, lang = rust }` and include it in a `deliver.verify` block in `design/project.fair` (`accepted_tests = false` if you want `bodies` workers to write tests directly, or leave accepted tests enabled so verification workers write and defend tests from the spec).
2. **Model the domain, not Rust internals**: Put the public API (`pub` types, `pub op` methods, `pub fn`, `pub interface`) in the deliverable's main `.fair` file, with internal helpers and cross-op rules in sibling files. Model real algorithms, state machines, structured error payloads, and complexity contracts (`via cost.table`, `via cost.budget`) rather than boolean-flag wrappers or private Rust control-flow enums. Leave zero `#` comments outside line 1.
3. **Audit the design before carrying**: Run `fairbanks design fmt design`, `fairbanks check design`, `fairbanks design untyped design` (target zero untyped expressions), and `fairbanks design audit design`.
4. **Respect layer and tie ownership**: Let `module_map`, `skeleton`, `bodies`, `cli_docs`, `comments`, `doc_map`, `document`, and `deliver.verify` own their layers. Never hand-edit `design/meta/ties.tsv`, `design/meta/ids.tsv`, or `.fair/carry` during live work. When generated code misses a requirement, fix the `.fair` design and re-carry instead of hand-patching generated output.

## Documenting a project with `deliver.page`

A single `deliver.page` deliverable handles both standalone Markdown files (such as `../README.md` or `../docs/guide.md`) and multi-page Markdown folders (such as `../docs`).

```fair
deliver.page handbook {
  path = "../docs",
  kind = architecture,
  coverage = complete,
  about = "Architecture and usage handbook for operators.",
  covers = { core, api },
  exclude = { core.internal_helper },
  diagrams = auto,
  polish = true
}

deliver.page readme {
  path = "../README.md",
  kind = overview,
  coverage = selective,
  indexes = { handbook },
  covers = { core, api }
}
```

- **Opaque item-level ties**: Every documentation section ties back to real `.fair` items in `design/meta/ties.tsv` (`Heading` for single files, `file.md#Heading` for folders). Headings stay reader-facing and never need `.fair` section names or identifiers.
- **Multi-page folders and indexes**: Folder deliverables run a `doc_map` layer that plans topic pages and a root index (`README.md` by default, configurable with `index`), followed by `document` writing topic pages before the index. Setting `indexes = { ... }` orders hub or overview pages after the sibling docs they index.
- **Diagrams and links**: When `diagrams = auto`, the host generates deterministic Mermaid scaffolds (`stateDiagram-v2`, `classDiagram`, `flowchart LR`) from `.fair` machines, types, and flows. Submission checks and `fairbanks check design` validate every Mermaid block and every `#anchor` or relative cross-page link.
- **Post-generation polish**: With `polish = true` (the default), a read-only editorial critic reviews the completed documentation and hands any concrete prose, diagram, or cross-reference findings to a whole-document consolidator pass.
- **Carry-back**: Hand edits to generated Markdown files carry back to the tied `.fair` items. Pure prose rewording keeps the person's wording without changing `.fair`, while behavioral edits update `.fair` and cascade only to affected sections.
- **Rustdoc and CLI `--help`**: For Rust crates, `cli_docs` activates automatically on crates declaring clap derives (`Parser`, `Subcommand`, `Args`, `ValueEnum`) to polish `--help` summaries and usage examples without altering flags or logic, and `comments` writes `std`-style Rustdoc aligned with overlapping `deliver.page` docs.

## Next steps

- Work through the runnable todo example in [examples/todo/README.md](../examples/todo/README.md).
- Read [docs/usage.md](usage.md) for the full CLI table, `fairbanks serve`, and external orchestrator integration.
