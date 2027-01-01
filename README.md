# fairbanks

`fairbanks` lets you state how a program must behave in a small design, and has AI coding agents write the code from it. The design is a folder of text files with the types, the state machines and the rules that must always hold. `fairbanks` checks that the design keeps its own rules, so you find a wrong case before any code exists.

The design files are in the `.fair` language, which comes from [fair-lang](https://github.com/Nebopolis/fair-lang).

## What it does

When you commit a design, a process called the host plans the work and gives it to agents. They write Rust code, tests and documentation pages, and the host runs your project's checks on the result. This work on one branch is a job. Each function, type, test and page section stays linked to the part of the design it comes from. When you change the design later, the agents rewrite only what depends on the change.

The agents come from one of two places:

- The Claude Code plugin starts the host inside your session and runs the agents as subagents.
- An orchestrator is a program of your own. It starts the host with `fairbanks serve`, asks it for open work and runs an agent for each piece.

## What it looks like

This design file describes a waiting line that holds at most eight names:

```text
# fair
pub const capacity: int = 8
pub record queue { waiting: list[text] } where length(waiting) ≤ capacity
pub fn has_room(q: queue) = length(q.waiting) < capacity
pub fn joined(q: queue, name: text) → queue
  | @q, @name when has_room(q) → queue { waiting = q.waiting ++ [name] }
  | @q, _ → q
  rule nobody_is_lost must then ∀ w ∈ q.waiting · w ∈ result.waiting
```

The `where` clause says that no queue is ever longer than `capacity`. The function `joined` has two cases: a name joins when there is room, and a full queue stays as it is. The last line is a rule. For every (`∀`) name `w` that was waiting, `w` is still waiting in the `result`.

Suppose you forget the guard `when has_room(q)`. The check finds a queue that breaks the limit. It shows nine names, each an empty text:

```console
$ fairbanks check design
design: failed
error[types.refinement] queue.fair:6: queue { queue.waiting = ["", "", "", "", "", "", "", "", ""] } where joined.name = "" breaks the refinement queue states, which every queue asks
warning[matches.shadowed] queue.fair:7: no value reaches this case: the cases above it take every value it takes
...
1 errors, 1 warnings and 1 gaps. A warning fails this check, as it fails the CI's, and a gap fails nothing.
```

With the guard back in place, you commit the design and start a job. A second file, `design/project.fair`, says that the design is for a Rust crate. The job writes `src/lib.rs`, with documentation and two tests. This is the function in it:

```rust
/// Returns `q` with `name` at the back.
///
/// A full queue comes back unchanged and `name` is discarded.
/// No waiting name is ever removed.
pub fn joined(mut q: Queue, name: String) -> Queue {
    if has_room(&q) {
        q.waiting.push(name);
    }
    q
}
```

[Getting started](docs/getting-started.md) builds this example from an empty folder.

## Install

Install the binary from a release or from source. The plugin is for Claude Code and needs the binary.

### Prebuilt binaries (Linux and macOS)

[GitHub Releases](https://github.com/Nebopolis/fairbanks/releases) holds an archive of each version for Linux on `x86_64` and for macOS on Apple Silicon. Set `VERSION` to the release you want.

On Linux, download the archive and its checksum, verify it and install the binary:

```sh
VERSION=v1.0.0
TARGET=x86_64-unknown-linux-gnu
BASE="https://github.com/Nebopolis/fairbanks/releases/download/${VERSION}"
curl -fsSLO "${BASE}/fairbanks-${VERSION}-${TARGET}.tar.gz"
curl -fsSLO "${BASE}/fairbanks-${VERSION}-${TARGET}.tar.gz.sha256"
sha256sum -c "fairbanks-${VERSION}-${TARGET}.tar.gz.sha256"
tar -xzf "fairbanks-${VERSION}-${TARGET}.tar.gz"
install -Dm755 "fairbanks-${VERSION}-${TARGET}/fairbanks" "${HOME}/.local/bin/fairbanks"
```

On macOS, do the same with `shasum`. The last line clears the quarantine flag, so that Gatekeeper does not block the unsigned binary:

```sh
VERSION=v1.0.0
TARGET=aarch64-apple-darwin
BASE="https://github.com/Nebopolis/fairbanks/releases/download/${VERSION}"
curl -fsSLO "${BASE}/fairbanks-${VERSION}-${TARGET}.tar.gz"
curl -fsSLO "${BASE}/fairbanks-${VERSION}-${TARGET}.tar.gz.sha256"
shasum -a 256 -c "fairbanks-${VERSION}-${TARGET}.tar.gz.sha256"
tar -xzf "fairbanks-${VERSION}-${TARGET}.tar.gz"
mkdir -p "${HOME}/.local/bin"
cp "fairbanks-${VERSION}-${TARGET}/fairbanks" "${HOME}/.local/bin/fairbanks"
chmod +x "${HOME}/.local/bin/fairbanks"
xattr -d com.apple.quarantine "${HOME}/.local/bin/fairbanks" 2>/dev/null || true
```

Make sure that `${HOME}/.local/bin` is on your `PATH`. Then run `fairbanks version`, which prints the version you installed.

### Build from source

You need Rust 1.95 or later and a C compiler, such as `gcc` or `clang` on Linux or the Xcode Command Line Tools on macOS:

```sh
cargo install --locked --git https://github.com/Nebopolis/fairbanks fairbanks
```

To install from a checkout of this repository, run this at its top:

```sh
cargo install --locked --path crates/host/fairbanks
```

### Claude Code plugin

With the plugin, Claude Code can run jobs and work on designs. It runs the `fairbanks` binary it finds on your `PATH`. This repository is also the plugin's marketplace. These commands install the plugin for your user, in every repository:

```sh
claude plugin marketplace add Nebopolis/fairbanks
claude plugin install fairbanks@fairbanks
```

To update the plugin after a new release, run these and restart Claude Code:

```sh
claude plugin marketplace update fairbanks
claude plugin update fairbanks@fairbanks
```

The plugin has five agents, an MCP server through which a session controls a job, and four skills:

- `work-subagents` runs a job with parallel subagents.
- `fair-compact` writes and checks `.fair` designs.
- `model` writes a small design of how the parts of your system act on each other, to find a fault or settle a change before you edit code.
- `reason` works through a problem, a decision or an idea as a checked design, with each fact linked to its evidence.

## A first result in five minutes

Here you check a finished design, break it and read what the check finds. You need `git` and the `fairbanks` binary. No agent runs.

1. Copy the todo example into a repository of its own. A check needs a repository with at least one commit.

   ```sh
   git clone https://github.com/Nebopolis/fairbanks
   cp -R fairbanks/examples/todo todo
   cd todo
   git init -b main
   git add .
   git commit -m "Add the todo example"
   ```

2. Check the design:

   ```console
   $ fairbanks check design
   design: passed
   Read 4 .fair files.
   0 errors, 0 warnings and 0 gaps. A warning fails this check, as it fails the CI's, and a gap fails nothing.
   ```

3. Open `design/items.fair`. Find the line `blocked on unblock → active do clear_blocker` and delete ` do clear_blocker` from its end.

4. Check the design again:

   ```console
   $ fairbanks check design
   design: failed
   error[steps.breaks] items.fair:39 item_lifecycle.r_others_unblocked: step item_state.blocked on item_event.unblock → item_state.active of item_lifecycle breaks item_lifecycle.r_others_unblocked when item.state = item_state.blocked, item.state' = item_state.active, item.blocker = "", item.blocker' = ""
   Read 4 .fair files.
   1 errors, 0 warnings and 0 gaps. A warning fails this check, as it fails the CI's, and a gap fails nothing.
   ```

   The rule `r_others_unblocked` says that only a blocked item has a blocker. The finding names the step that breaks it: an item goes from `blocked` to `active` and keeps its blocker. A name with `'` is the value after the step. The blocker here is `""`, an empty text, which is not the same as `none`.

5. Put the line back with `git checkout design/items.fair`. The check passes again.

## From a design to code

With Claude Code, a job goes like this:

1. Install the `fairbanks` binary and the plugin.
2. Write a design, or change one.
3. Run `fairbanks check design` until it passes.
4. Commit the design. Then make a feature branch in a git worktree of its own, for example with `git worktree add --no-track -b my-feature ../my-feature main`. The job commits its results there. Commit later changes of the design there too.
5. Open Claude Code in the worktree and run `/fairbanks:work-subagents`. This starts the job.
6. Wait until the job settles, which means that nothing is left to write. Claude Code settles the decisions that come up, and tells you what it chose.
7. Merge the branch, and ask Claude Code to finish the job.

While a job runs, two commands tell you about it from the shell. `fairbanks attention` lists what waits on you, and `fairbanks why src/lib.rs:1` says which change a line comes from. [Commands at a glance](docs/usage.md#commands-at-a-glance) has the others.

To use an orchestrator of your own, see [Serve a host to your orchestrator](docs/integration.md#serve-a-host-to-your-orchestrator).

## Where to read on

| Page | Read it when you |
|---|---|
| [Getting started](docs/getting-started.md) | want to take a first design to a finished job |
| [Worked examples](docs/examples.md) | learn best from an example you can run |
| [Using the fairbanks command](docs/usage.md) | need a command, an option, an exit code or a setting |
| [Putting fairbanks into other tools](docs/integration.md) | use Claude Code, CI or your own orchestrator, or have a crate to adopt |
| [The fairbanks API](docs/api.md) | write a program that talks to a host or uses the crates |
| [How fairbanks is built](docs/architecture.md) | want to change `fairbanks` itself, or see what each crate does |
| [The language reference](plugin/skills/fair-compact/LANGUAGE.md) | write `.fair` files |

## License

The code, facts, and lift crates (`fair-code`, `fair-ties`, `fair-facts`, `fair-facts-driver`, and `fair-lift`), the `fair-compact` skill, and the examples are dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE). The harness, agent contract, protocol, MCP server, output targets, host, and `fairbanks` binary are licensed under [AGPL-3.0-or-later](LICENSE-AGPL) with an [additional permission](LICENSE-AGPL-EXCEPTION) that leaves generated outputs and design files under terms of the user's choice.
