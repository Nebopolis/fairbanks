# fairbanks

`fairbanks` is the harness, host, and output-driver suite built on [fair-lang](https://github.com/Nebopolis/fair-lang). It carries compact `.fair` designs to code, documentation, and verification suites, runs checks in isolated worktrees, and tracks bidirectional ties between design nodes and implementation items.

New to `fairbanks`? Read [docs/getting-started.md](docs/getting-started.md) and walk through [examples/todo/README.md](examples/todo/README.md). If you are new to `.fair` itself, start with the [fair-lang getting started guide](https://github.com/Nebopolis/fair-lang/blob/main/docs/getting-started.md).

## What it does

A person edits a compact `.fair` design and commits the change. The `fairbanks` host watches the checkout, plans a change across affected deliverables (`deliver.code`, `deliver.workspace`, `deliver.page`, `deliver.verify`), opens bounded work slots in isolated worktrees, runs declared checks, and lands accepted outputs on the job branch.

`fairbanks` ships two execution surfaces:

1. **Claude Code subagents (`/fairbanks:work-subagents`)**: starts the host in `mode: "external"` inside the session's MCP server and delegates the `poll`/`bind`/`unbind` loop to the background `fair-driver` subagent, which dispatches parallel worker subagents matched to each slot's model tier.
2. **External orchestrator integration (`fairbanks serve` + `orchestrator` hook)**: runs a standalone work-slot host on a Unix socket (protocol v11) for an external runner that polls open slots, binds workers with `FAIR_AGENT_SESSION_ID`, and collects verdicts.

## Install

### Prebuilt binaries (Linux and macOS)

Prebuilt release archives for Linux (`x86_64-unknown-linux-gnu`) and macOS Apple Silicon (`aarch64-apple-darwin`) are published on [GitHub Releases](https://github.com/Nebopolis/fairbanks/releases) for each `v*` tag.

On Linux (`x86_64`), download the release archive and its checksum file, verify the digest, and install `fairbanks` on your `PATH`:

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

On macOS (`arm64`), download and verify with `shasum`, install `fairbanks`, and clear the download quarantine flag if Gatekeeper blocks an unsigned binary:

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

Ensure `${HOME}/.local/bin` is on your `PATH`, then run `fairbanks version` to verify installation.

### Build from source

Building from source requires Rust 1.95 or later (see `rust-toolchain.toml`) and a C compiler (for example `gcc` or `clang` on Linux, or Xcode Command Line Tools on macOS):

```sh
cargo install --locked --git https://github.com/Nebopolis/fairbanks fairbanks
```

Or install from a local checkout:

```sh
cargo install --locked --path crates/host/fairbanks
```

### Claude Code plugin

This repository is its own Claude Code plugin marketplace (`fairbanks`). Install it in user scope so the MCP server, `fair-driver` agent, and skills are available in any repository:

```sh
claude plugin marketplace add Nebopolis/fairbanks
claude plugin install fairbanks@fairbanks
```

To update the plugin after a new release:

```sh
claude plugin marketplace update fairbanks
claude plugin update fairbanks@fairbanks
```

The plugin registers the `fairbanks` MCP server (`plugin/bin/fairbanks`), the background `fair-driver` agent, and three skills:

- `work-subagents`: runs a `fairbanks` job in `mode: "external"` with parallel worker subagents.
- `fair-compact`: writes, formats, and checks compact `.fair` designs.
- `model`: finds a fault or settles a change in a small `.fair` model of how the parts act on each other, before the code changes. The model stays in `design/`, and the next problem starts from it.
- `reason`: models a problem, decision, or conceptual space as a checked `.fair` reasoning library tied to quoted sources.

## Quick start

Check this repository's adopted `fair-ties` design or verify the included todo example:

```sh
fairbanks check design
fairbanks design verify examples/todo/design --traces examples/todo/verify/traces/todo.jsonl
fairbanks design verify examples/todo/design --probes
```

To carry the todo example end to end:

1. Copy `examples/todo` into a new git repository and commit it on `main`.
2. Create a feature branch worktree beside that repository (`git worktree add --no-track -b carry-todo ../todo-carry main`).
3. Copy `local.toml.example` to `../todo-carry/.fairbanks/local.toml`. Default settings work on both macOS and Linux with no `systemd-run` or OS-specific wrapper.
4. Open Claude Code in `../todo-carry` and run `/fairbanks:work-subagents`.

See [examples/todo/README.md](examples/todo/README.md) for the complete walkthrough, [docs/getting-started.md](docs/getting-started.md) for the workflow and crate-adoption guide, and [docs/usage.md](docs/usage.md) for CLI commands, configuration, `fairbanks serve`, and external orchestrator integration.

## Repository layout

- `crates/code/`: multi-language source index (`fair-code`) and bidirectional tie tables (`fair-ties`)
- `crates/facts/`: lift call/mention/write index format (`fair-facts`) and optional `rustc-dev` driver (`fair-facts-driver`)
- `crates/repository/`: git worktrees (`fair-git`, `fair-checkout`), Rust-to-`.fair` lifting (`fair-lift`), and project store (`fair-project`)
- `crates/agents/`: runtime-neutral agent contract and environment-bound session identity (`fair-agent`)
- `crates/carrying/`: layer engine (`fair-carry`, `fair-layer`, `fair-schedule`, `fair-run`, `fair-propagate`, `fair-tiles`, `fair-accept`, `fair-rust-tests`) and targets (`fair-target-code`, `fair-target-docs`, `fair-target-verify`)
- `crates/sessions/`: wire protocol v11 (`fair-protocol`) and MCP server (`fair-mcp`)
- `crates/host/`: host state machine (`fair-host`) and `fairbanks` CLI binary (`crates/host/fairbanks`)
- `design/`: adopted `fair-ties` design (`design/language/ties/`) and `design/meta/` tables
- `examples/todo/`: runnable todo example with `.fair` design, JSONL trace, and TOML probe
- `plugin/`: Claude Code plugin (`work-subagents`, `fair-compact`, `model`, `reason`, `fair-driver`, `breaker`, `expert`, `questioner`, `.mcp.json`)

## License

The code, facts, and lift crates (`fair-code`, `fair-ties`, `fair-facts`, `fair-facts-driver`, and `fair-lift`), the `fair-compact` skill, and the examples are dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE). The harness, agent contract, protocol, MCP server, output targets, host, and `fairbanks` binary are licensed under [AGPL-3.0-or-later](LICENSE-AGPL) with an [additional permission](LICENSE-AGPL-EXCEPTION) that leaves generated outputs and design files under terms of the user's choice.
