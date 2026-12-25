# Using fairbanks

This guide covers CLI commands, subagent execution, external orchestrator integration, and machine configuration for `fairbanks`. For an end-to-end walkthrough of jobs, modes, worktrees, and adopting an existing Rust crate, see [docs/getting-started.md](getting-started.md).

## Command-line interface

| Command | Purpose |
|---|---|
| `fairbanks check [-C DIR] design [SCOPE]` | Run the full design check (syntax, types, flows, costs, proofs, ties, and adopted-crate rules). Supports `--json`, `--cut`, `--work-limit`, and `--timeline-limit`. Exits 0 on pass, 1 on error or warning, and 2 with no verdict, as when `DIR` has no design or `SCOPE` names nothing. |
| `fairbanks check [-C DIR] <NAME> [WORDS...]` | Run a declared `deliver.check` command through a running host's check queue (or locally when no host is running). |
| `fairbanks design fmt [--check] DIR` | Format `.fair` files into canonical spelling and mint `design/meta/ids.tsv` keys. |
| `fairbanks design tie DIR NODE FILE [ITEM] [--role ROLE]`, `tie DIR --from ROWS`, `untie DIR NODE FILE [ITEM]` | Add or remove the code ties of a node in `design/meta/ties.tsv`. `untie` also takes the key of a node the design no longer holds, which its rows name. `ROWS` holds one tab-separated row a line, `-` reads standard input, and all rows are written or none. `tie` records each new tied item as it stands in `design/meta/confirmed.tsv`. |
| `fairbanks design confirm DIR NODE [FILE [ITEM]]`, `confirm DIR --all` | Say that someone compared the node with its code and it still holds. Records each tied item as it stands now and prints it. `confirm DIR NODE` also records that someone compared the whole node, with or without ties, so a running host starts no code worker for it until its text, its ties or its code change. `--all` and a FILE record only what the code looks like, and the host still asks. Fails when it records nothing. |
| `fairbanks design stale DIR [--json]` | List each node whose tied item changed since its tie was confirmed or is gone, with the item and the rules that rest on the node, those declared inside it among them, most rested-on first. `check design` notes the changed ones as gaps, which fail nothing, and the gone ones as the error `ties.gone`. It fails, naming the findings, when a deliverable does not read: the design leaves it out, or its code folder is missing and rows tie to it. |
| `fairbanks design same DIR [--base DIR] [--json]` | List each node changed since the design in `--base`, or since the branch forked. A node is `same` where only names in it changed, or where the check shows old and new equal for every input. It is `look`, with the reason, where they differ or the check cannot tell, and `new` or `gone` where one side lacks it. The host keeps the ties of a `same` node current, and asks a worker about the rest. A commit that changes the design's text alone and leaves every changed node `same` starts no reader and no worker. That holds beside a new or gone `helper` too: a private function or const with a body, which had no tie. A node someone confirmed since is `compared`, and the host asks nothing about it. The command also lists each code item that is `moved` to another node, each new node with no code, and each item that is `lost`: it still stands and no row ties it. It fails while an item is lost. |
| `fairbanks design poke DIR [SCOPE]` | Make each small change of the design, or of one folder or node, and check it again. List the changes that no rule or type notices, and the nodes no goal reads. A change drops a condition, a negation, a guard or a list of calls, or swaps an operator, a quantifier, a truth, a number or an answer. Rules and attributes are not changed. |
| `fairbanks design walk DIR [SCOPE]` | Read the design from its entrypoints down. A folder, or the whole design, prints its nodes by layer: first the entrypoints, then what each layer reads. A node prints its lines, the rules it is held to, what it trusts, and what to open next. |
| `fairbanks design blind DIR OUT` | Write a copy of the design into an empty folder with opaque names, other letters in each text and no comments. Print what each name of the copy stands for. The copy checks as the design does, except where a rule rests on the letters of a text. |
| `fairbanks design verify DIR [FLAGS]` | Run explicit-state BFS/TLC model checking (`--emit`, `--witnesses`, `--traces`, `--product`, `--tlc`) and TOML probes (`--probes`, `--probes-dir`, `--write-probes`, `--require-coverage`). |
| `fairbanks design surface\|obligations\|audit\|trace\|view\|reference\|<TOOL>` | Inspect derived surfaces, statement obligations, formality audits, end-to-end node traces, view layouts, language reference topics, or run checked design edits (`rename`, `move`, `export`, `resolve`, `set`, `compare`, `reach`). |
| `fairbanks lift DESIGN <workspace\|crate\|module\|file\|normalize>` | Lift existing Rust code into `.fair` files and ties tables (optionally with `--scip` or `--rustc` call indices). |
| `fairbanks commit [-m MSG] [PATHS...]` | Commit local design files on a tooled job's design branch. |
| `fairbanks attention` / `fairbanks why FILE:LINE` / `fairbanks orphans [--remove JOB]` | Inspect saved job status, commit provenance, or clean up orphaned job refs. |
| `fairbanks serve [-C DIR] [--socket PATH] [--paused]` | Serve an external work-slot host on a Unix socket (protocol v11) and print the bound socket path to stdout. |
| `fairbanks mcp` | Run the MCP server on stdio (invoked by `plugin/bin/fairbanks`). |
| `fairbanks version` | Print the installed version and, for a release build, the commit it was built from. |

A command that reads a design fails when the folder holds none. The error names the folder, and the `design/` below it when you give a project's folder. Only `lift` starts a design in an empty folder. A scope, node, code file, filter, trace file or probe folder that matches nothing also fails. When a file of the design does not parse, a command answers from the other files, names the one it left out, and fails.

In a project below the repository's top, `check design` and the MCP `check` tool's `design` check read that project's own `design/`.

A design folder below the repository's top, such as `models/design/`, ties to code anywhere in its repository. Each deliverable's `path` is read from the design folder. Findings name the folder's files, and ties name code files, from the repository's top, and so does the path you give `lift`. Outside a git repository, the folder that holds the design folder is the top.

## Claude Code plugin and skills

Install or update the plugin in user scope:

```sh
claude plugin marketplace add Nebopolis/fairbanks
claude plugin install fairbanks@fairbanks
```

To pull updates after a new release:

```sh
claude plugin marketplace update fairbanks
claude plugin update fairbanks@fairbanks
```

The plugin bundles three skills (`work-subagents`, `fair-compact`, `reason`), the background `fair-driver` agent, and the `fairbanks` MCP server.

## Subagents workflow (`/fairbanks:work-subagents`)

1. Open Claude Code in a feature-branch git worktree (not the repository's main checkout on the default branch).
2. Run `/fairbanks:work-subagents`.
3. The skill calls `start(mode: "external")` and spawns the background `fair-driver` agent.
4. `fair-driver` loops on `poll`/`bind`/`unbind`, spawning parallel worker subagents in host-owned worktrees and passing each worker its `worker` ID so it loads its own brief with `brief(worker: "<id>")`.
5. When open events require user input (`question`, `decision`, `conflict`, or `stuck`) or when the job settles, `fair-driver` returns to the main session.

## External orchestrator integration

`fairbanks` exposes a stable Unix socket and MCP integration surface (wire protocol v11) for external orchestrators:

- **Start a standalone host**: run `fairbanks serve -C <checkout> [--socket <path>] [--paused]`. The process prints the bound Unix socket path on stdout (default `<checkout>/.fairbanks/host.sock`) and serves until finished.
- **Orchestrator hook**: configure `orchestrator = ["<program>", "<arg>", ...]` in `~/.config/fairbanks/local.toml`, `<checkout>/.fairbanks/local.toml`, or the `FAIRBANKS_ORCHESTRATOR` environment variable. When MCP `start` is called with `mode` omitted and no host is running, `fairbanks` invokes the orchestrator command with the resolved checkout path appended as its final argument and then joins the started socket as a supervising client.
- **Slot lifecycle**: external runners coordinate via `poll(since, wait_secs)`, `bind(slot, include_brief)`, and `unbind(worker, keep_edits, reason)`.
- **Worker identity**: bind worker MCP processes explicitly with `FAIR_AGENT_SESSION_ID=<worker-id>` (and optional `FAIR_AGENT_SESSION_NAME` and `FAIRBANKS_HOST_SOCKET`). Processes with `FAIR_AGENT_SESSION_ID` set are locked strictly to worker tools (`brief`, `ties`, `check`, `submit`, `reading`, `ask`, `finding`, `reviewed`, `design`).

## Configuration

Checkout-local settings live in `<checkout>/.fairbanks/local.toml`. Default settings run checks directly and work on both macOS and Linux with no `systemd-run` or OS-specific wrapper:

```toml
worker_cap = 4
check_concurrency = 2
check_timeout_secs = 600
# target_cap_gib = 20
# orchestrator = ["my-orchestrator", "ensure"]
```

User-wide orchestrator settings live in `~/.config/fairbanks/local.toml`, which accepts only `orchestrator` (overridden by `<checkout>/.fairbanks/local.toml` when set):

```toml
orchestrator = ["my-orchestrator", "ensure"]
```

Project-shared settings (such as tooled mode or per-layer model tiers) live in `design/meta/settings.toml`.

## Documentation deliverable (`deliver.page`) reference

`deliver.page` accepts either a `.md` file path or a folder path (relative to `design/`) and runs `doc_map` (for folders) followed by `document`.

| Field | Type / default | Purpose |
|---|---|---|
| `path` | `.md` file or folder | Output Markdown file or multi-page folder relative to `design/`. |
| `covers` | `set[NAME]` | Folders, sections, or `.fair` items documented by this deliverable. |
| `exclude` | `set[NAME]` (default empty) | Specific folders, sections, or items omitted from `covers`. |
| `reach` | `public` \| `internals` (default `public`) | Visibility bound for covered items. |
| `about` | `text` | Audience and purpose statement included in drafting and polish briefs. |
| `kind` | `guide` \| `reference` \| `architecture` \| `tutorial` \| `overview` \| `index` (default `guide`) | Documentation genre guiding structure, tone, and hub ordering. |
| `coverage` | `complete` \| `selective` (default `complete`) | `complete` maps every covered item; `selective` documents a focused subset while still tying every section to `.fair` items. |
| `index` | `text` (default `"README.md"`) | Root index filename for folder deliverables. |
| `indexes` | `set[NAME]` (default empty) | Sibling `deliver.page` deliverables indexed by this page or folder, ordering this deliverable after them. |
| `diagrams` | `auto` \| `none` (default `auto`) | Enables deterministic Mermaid scaffolds (`stateDiagram-v2`, `classDiagram`, `flowchart`) and diagram guidance. |
| `polish` | `bool` (default `true`) | Runs the post-generation editorial critic and whole-document consolidator pass. |
| `findings` | `set[check]` (default empty) | Check kinds or codes whose findings on covered nodes appear in prose. |

Code deliverables (`deliver.code`) also run `cli_docs` automatically before `comments` on Rust crates declaring clap CLI derives, polishing `--help` text while forbidding edits to flags, types, defaults, or logic.

## Optional `fair-facts-driver`

`crates/facts/fair-facts-driver` is an optional standalone crate excluded from the root workspace because it links against `rustc-dev`. It builds with the current stable Rust. To build it for rustc-backed `fairbanks lift --rustc` indices:

```sh
rustup component add rustc-dev
cd crates/facts/fair-facts-driver && cargo build --release
```
