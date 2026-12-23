# Todo list example

A minimal runnable project for [fairbanks](../../README.md). The design states a todo list whose items move through a lifecycle, paired with an empty starter Rust crate (`src/lib.rs`) ready for `fairbanks` to carry into code and tests.

## What is in this example

- `design/project.fair` declares the Rust crate at the repository root (`via deliver.code { path = ".." }`), two host checks (`stubs` and `test`), and `deliver.verify spec`.
- `design/vocab.fair` declares the types, state enum, subsets, and event enum.
- `design/items.fair` declares the limits, effects, `item_lifecycle` machine, graded rules, and `next_item` query.
- `design/world.fair` declares the observed `toolchain` component.
- `design/meta/ids.tsv` holds each node's key minted by `fairbanks design fmt design`.
- `verify/traces/todo.jsonl` holds a `# fair-trace 1` trace checked by `fairbanks design verify design --traces verify/traces/todo.jsonl`.
- `verify/probes/01_cargo_version.toml` probes `cargo --version` (`fairbanks design verify design --probes`).
- `local.toml.example` holds optional machine limits you can copy to `.fairbanks/local.toml`.

## Walkthrough

### 1. Create a standalone git repository

`fairbanks` requires a git repository with an initial commit so it can track commits, open worker worktrees, and land changes cleanly. Copy `examples/todo` into a fresh directory and commit it on `main`:

```sh
cp -R examples/todo /tmp/fairbanks-todo
cd /tmp/fairbanks-todo
git init -b main
git add .
git commit -m "Initial todo design"
```

### 2. Run the baseline checks

Before starting a carry job, run the design check, trace verifier, probe runner, and starter crate test check:

```sh
fairbanks design fmt --check design
fairbanks check design
fairbanks design verify design --traces verify/traces/todo.jsonl
fairbanks design verify design --probes
fairbanks check test
```

Notice that `design/project.fair` also declares `deliver.check stubs`, which builds `.fair/layers/dqc0522h/skeleton/Cargo.toml`. That skeleton manifest does not exist yet in the starter directory. The host writes it during the initial `skeleton` layer pass and runs `stubs` automatically once that layer lands.

### 3. Open a feature worktree and start the first carry

Leave the main checkout on `main` and create a sibling worktree on a feature branch:

```sh
git worktree add --no-track -b carry-todo ../fairbanks-todo-carry main
mkdir -p ../fairbanks-todo-carry/.fairbanks
cp local.toml.example ../fairbanks-todo-carry/.fairbanks/local.toml
```

The default `local.toml.example` needs no `systemd-run` or OS-specific wrapper and works on both Linux and macOS.

Open Claude Code in `/tmp/fairbanks-todo-carry` and run:

```text
/fairbanks:work-subagents
```

The skill starts the host in `mode: "external"` and launches the background `fair-driver` subagent. On this first run, the host carries the design through `module_map`, `skeleton`, `bodies`, `comments`, and `verify`, runs `stubs` and `test`, and commits the generated Rust implementation, tests, and ties onto `carry-todo`. Answer any open events if `fair-driver` returns `STATUS: OPEN_EVENTS`, and wait until it reports `STATUS: SETTLED`.

### 4. Make a design change and carry it

Edit `design/items.fair` in `/tmp/fairbanks-todo-carry` (for example, change `const max_reopens: int = 3` to `const max_reopens: int = 5`, or add a new rule), check it, and commit it on `carry-todo`:

```sh
fairbanks design fmt design
fairbanks check design
git add design/
git commit -m "Allow five reopens per todo item"
```

Resume `/fairbanks:work-subagents` in Claude Code. The host detects your commit, plans only the layers and tiles reached by the change, updates the Rust code and tests, runs `stubs` and `test`, and settles again.

### 5. Inspect provenance and finish

Inspect how design nodes trace to code and tests, where any line came from, and whether anything awaits attention:

```sh
fairbanks design trace design item_lifecycle
fairbanks why src/lib.rs:1
fairbanks attention
```

When you are satisfied with the branch:

1. Merge `carry-todo` into `main` in `/tmp/fairbanks-todo`.
2. Ask Claude Code in `/tmp/fairbanks-todo-carry` to call `finish` so the host cleans up worker worktrees and shuts down.
3. Remove the feature worktree (`git worktree remove ../fairbanks-todo-carry`) and delete the merged branch.
