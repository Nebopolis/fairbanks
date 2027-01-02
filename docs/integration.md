# Putting fairbanks into other tools

Use this page to run `fairbanks` from Claude Code, from an orchestrator of your own, or in CI, and to adopt a crate you already have. Each part stands alone. For every command and option, see [Using the fairbanks command](usage.md).

| You want to | Read |
|---|---|
| Carry a design from a Claude Code session | [Install the Claude Code plugin](#install-the-claude-code-plugin) |
| Start the agents yourself | [Serve a host to your orchestrator](#serve-a-host-to-your-orchestrator) |
| Work on several changes at once | [Give each job its own worktree](#give-each-job-its-own-worktree) |
| Check the design on every change | [Check the design in CI](#check-the-design-in-ci) |
| Bring in code that has no design | [Adopt an existing crate](#adopt-an-existing-crate) |

A few words recur here. A *host* is the process that reads your commits, plans the work and lands the results. A *job* is one checkout and its branch under one host. A *slot* is one place for a worker, and a *worker* is the agent that fills it. A *node* is one named item of a design, and a *tie* links a node to the code or page that realizes it. To *carry* a design change is to bring the code and pages in line with it. A *gap* is something the design check reports but does not fail.

## Install the Claude Code plugin

First [install the `fairbanks` binary](../README.md#install) on your `PATH`. Then add the plugin:

```sh
claude plugin marketplace add Nebopolis/fairbanks
claude plugin install fairbanks@fairbanks
```

The plugin holds no binary. Its launcher runs the first executable `fairbanks` on your `PATH` that is not the launcher itself. If it finds none, it prints the install command and exits 1.

The launcher also states the plugin's protocol version, which is 12. This is not the release that `fairbanks --version` prints. The binary refuses to run when its own protocol version differs. If you see a protocol version error, update the binary and the plugin together. These commands update the plugin:

```sh
claude plugin marketplace update fairbanks
claude plugin update fairbanks@fairbanks
```

## Run a job with subagents

1. Create a worktree on a feature branch, as [Give each job its own worktree](#give-each-job-its-own-worktree) shows.
2. Open Claude Code in that worktree.
3. Run `/fairbanks:work-subagents`.

The skill calls `start` with `mode: "external"`, so the host runs inside your session's MCP server. It then starts the `fair-driver` agent in the background, and your conversation stays free.

The driver makes four calls: `poll`, `bind`, `unbind` and `show`. For each open slot it binds a worker and starts a subagent in the worktree the host prepared. It picks the subagent's model from the slot:

| Tier of the slot | Claude model |
|---|---|
| `light` | `haiku` |
| `standard` | `sonnet` |
| `strong` | `opus` |

Each subagent loads its own brief, so no brief enters your conversation. It names itself with `worker` on each of its calls: `brief`, `ties`, `check`, `submit`, `reading`, `ask`, `finding`, `reviewed` and `design`.

After you commit another edit in the worktree, run the skill again to carry it.

## Answer what the driver brings back

The driver decides nothing. It leaves `answer`, `decide`, `undo` and `finish` to your session, which settles what comes up, gives its reason with each call, and reports what it chose. It asks you only for what cannot be undone, what leaves the checkout, and what you told it to leave to you. The driver returns with one of these statuses:

| Status | When | What your session does |
|---|---|---|
| `OPEN_EVENTS` | A question or a decision waits. | It answers, or picks one of the choices shown, and resumes the driver. |
| `SETTLED` | The work has landed and nothing is left to run. | It reads what landed, the check results and the open findings, and finishes the job when nothing is left to change. |
| `WAITING` | The host is at rest for another reason. | It clears the reason in the next table. |
| `FALLBACK_MAIN_DISPATCH` | The driver cannot start subagents here. | It runs the loop itself. |

An open event always brings the driver back with `OPEN_EVENTS`, whatever the job's standing. Without one, it returns `FALLBACK_MAIN_DISPATCH` if a slot needs a subagent and it cannot start one. Otherwise it keeps polling while a slot is open, a check runs, or the job is `checking`, `working` or `queued`. At `no_task_ready`, a change is under way and waits for something else, such as a verdict on a result. Your session has nothing to do, and an orchestrator of your own polls again. When none of these holds, a settled job makes it return `SETTLED`, and these standings make it return `WAITING`:

| Standing | Meaning |
|---|---|
| `paused` | Work is held until you resume the host. |
| `off_branch` | The checkout is not on the job's branch, so nothing lands. |
| `refused` | Git refused to land a commit over your uncommitted edits. |
| `decides` | The job waits on a decision, and no event is open for it. |
| `owing` | Major findings stand on parts the job added or changed. |
| `finished` | The job has ended. |

A settled job keeps its host until the session calls `finish`. Tell the session to leave the host running when you mean to commit more edits. For what each call takes and answers, see [Calls](api.md#calls). For how work reaches the settled state, see [How a change travels](architecture.md#how-a-change-travels).

## Serve a host to your orchestrator

`fairbanks serve` runs a host that starts no agents. Your program connects to its Unix socket, sees which slots are open, and starts an agent for each.

> [!WARNING]
> Serve a worktree on a feature branch. On a default branch, `serve` first switches the checkout to a scratch branch, also with `--paused`.

This Python program shows the whole exchange, except that it starts no agent. It binds each open slot, gives it back, and finishes the job, which drops the change. Try it in a spare worktree on a feature branch, with a design edit committed there. With nothing to carry, no slot opens and the program polls until you stop it. Pass it the path of that worktree:

```python
import json
import socket
import subprocess
import sys
import time

host = subprocess.Popen(["fairbanks", "serve", "-C", sys.argv[1]], stdout=subprocess.PIPE, text=True)
path = host.stdout.readline().strip()


def call(name, **fields):
    line = json.dumps({"protocol": 13, "call": name, **fields}) + "\n"
    with socket.socket(socket.AF_UNIX) as link:
        link.connect(path)
        link.sendall(line.encode())
        reply = json.loads(link.makefile().readline())
    if "err" in reply:
        raise RuntimeError(reply["err"])
    return reply["ok"]


cursor = None
slots = []
while not slots:
    reply = call("poll", since=cursor, wait_secs=30)
    cursor = reply.get("cursor", cursor)
    slots = reply["open_slots"]
    if not slots:
        time.sleep(1)
for slot in slots:
    bound = call("bind", slot=slot["slot"])
    print("bound", bound["slot"], "to", bound["worker"], "for a", slot["kind"], "of", slot["model"])
    # Start your agent here, in bound["worktree"], with FAIR_AGENT_SESSION_ID set to bound["worker"].
    call("unbind", worker=bound["worker"], keep_edits=False)
print("finished:", call("finish", design="merge"))
host.wait()
```

It prints lines like these. The slot, the tier and the change depend on your project:

```text
bound s0 to ext-1 for a task of {'tier': 'standard'}
finished: {'retired': [], 'dropped': 'c1', 'design': None}
```

`dropped` names the change that was still running. Nothing of that change lands. In a project with an [adopted crate](#adopt-an-existing-crate), a new job may first commit its record of the existing code to your branch, and that commit stays.

In a real orchestrator, call `finish` only when the job is done, because it drops unfinished work. Its `design` argument matters only in a [tooled project](usage.md#project-settings), where it says whether to merge or drop the job's design.

`serve` takes these options:

| Option | Default | Meaning |
|---|---|---|
| `-C`, `--dir <DIR>` | `.` | The checkout to serve |
| `--socket <PATH>` | `.fairbanks/host.sock` in the checkout | The socket to bind. Each worker then needs [`FAIRBANKS_HOST_SOCKET`](#bind-a-slot-and-start-its-agent). |
| `--paused` | off | Starts the host paused until you call `resume` |
| `--deliverables <WORD>…` | what the job has, else all | What the host [works on](usage.md#choose-what-a-host-works-on), separated by commas |

- Read the socket's path from the first line `serve` prints. A path too long for a Unix socket is bound elsewhere, and the printed path is the real one.
- `serve` prints the path only after the socket is bound, so you can connect at once.
- `serve` runs until the job finishes, then exits 0. It exits 1 if the host ends before that, or if it cannot start, for example when another host holds the checkout.

## Poll for open slots

Call `poll` in a loop. It takes `since`, the last event id you saw, and `wait_secs`, how long to wait for news. The default wait is 0 and the longest is 60 seconds. Pass the reply's `cursor` as the next `since`. A reply has no `cursor` before the job's first event.

Handle these parts of each reply:

| Field | What to do with it |
|---|---|
| `open_slots` | Bind each one and start an agent. |
| `active_slots` | Read `told`, the new notices for each bound worker. |
| `retired` | Forget these workers. The host has already let them go. When it could not read a worker's edits, that worker's worktree stays on disk. The field is absent when there are none. |
| `events` | Log them. They are the events after `since`, oldest first. |
| `open_events` | Look each up with `show`, then settle it with `answer` or `decide`. |
| `checks_running` | Do not treat the job as at rest until this is 0. |
| `stands` | Read where the job stands. |

> [!IMPORTANT]
> A reply gives each notice in `told` and each entry in `retired` once. Act on all of them before you poll again.

A notice with `wakes: true` needs its worker to act, so resume that agent and pass the notice on. Examples are a new task, a result sent back and an answered question. A notice with `wakes: false` needs nothing, such as a result that holds.

An open slot tells you how to start its agent:

| Field | Meaning |
|---|---|
| `slot` | The name to bind, such as `s0`, `reader1` or `review1` |
| `kind` | `task`, `reader` or `reviewer` |
| `tile` | The piece of work, for a `task` only |
| `model` | The tier or the model asked for |
| `access` | What the agent may touch, such as `edits_worktree` or `reads_worktree` |
| `tools` | The MCP tools the agent may call |
| `worktree` | The folder the host makes ready when you bind |
| `project_instructions` | Whether the agent loads the project's instruction files |
| `kept` | Whether the slot starts from edits an earlier worker left |

`poll` waits only while there is nothing to report. It returns at once, whatever `wait_secs` says, in these cases:

- A slot is open and not bound.
- An event in `open_events` is not settled.
- A notice, a retired worker or a new event is ready.
- The job is at rest: `stands` is `settled`, `paused`, `finished`, `off_branch`, `refused`, `decides` or `owing`, and no check runs.

Pause between calls when a reply brings nothing new, or your loop spins while it waits for a person. For every other call, see [Calls](api.md#calls).

## Bind a slot and start its agent

1. Call `bind` with the `slot`. The host makes up a worker id, unless you pass your own as `worker`.
2. Start your agent in the `worktree` from the reply. The host has already created and reset it.
3. Set `FAIR_AGENT_SESSION_ID` to the `worker` from the reply in the agent's environment. If you gave `serve` a `--socket`, also set `FAIRBANKS_HOST_SOCKET` to the path `serve` printed. Without it the agent's MCP server looks only at the checkout's default socket.
4. Give the agent `fairbanks mcp` as an MCP server on standard input and output.
5. Tell the agent to call `brief` first, and to end with `submit` for a task, `reading` for a reader or `reviewed` for a reviewer.

`FAIR_AGENT_SESSION_ID` ties the MCP server to one worker. That server lists only the worker's tools and refuses calls such as `poll` and `finish`. A malformed id is an error. `FAIR_AGENT_SESSION_NAME` can add a session name, but it binds no worker on its own.

Leave `include_brief` at `false`, its default, when the agent fetches its own brief. Set it to `true` to get the brief in the reply to `bind`.

How a session starts decides its role, and the MCP server offers it the tools of that role. An agent you start with `FAIR_AGENT_SESSION_ID` always `works`:

| Role | Who holds it |
|---|---|
| `works` | A worker with one task, reading or review |
| `drives` | A person's session |
| `supervises` | The session a background host starts to watch its workers |
| `serves` | A person's session that serves a host and does its tasks itself |
| `orchestrates` | A person's session that serves a host in `external` mode |

For the tools of each role, see [MCP tools and roles](api.md#mcp-tools-and-roles). The socket checks no role. Any process of the user that runs the host can make any call.

## Replace a worker that stops

Call `unbind` with the `worker` when an agent crashes or cannot go on. What happens next depends on the slot:

| Slot | Call | Result |
|---|---|---|
| `task`, with work to save | `unbind` with `keep_edits: true` and a `reason` | The uncommitted edits to the task's files are saved, and the slot opens again with `kept: true`. A task that only writes ties has no files of its own, so none are kept. |
| `task`, to start clean | `unbind` with `keep_edits: false`, the default | The next worker starts from the task's input. |
| `reader` | `unbind` with `keep_edits: false` | Another worker can take the reading. |
| `reviewer` | `unbind` | The review ends. Call `review` to run it again. |

Watch the next `poll` for the slot of a task or a reading to open again. The host reopens the same work at most twice on its own. After that, or while the worker waits on a question, the slot stays closed until a person decides, so look in `open_events`. A worker you unbind does not appear in `retired`.

## Let a session start your orchestrator

The `orchestrator` setting names a launcher: a command that starts your orchestrator and its host in the background, then exits. Put it in `.fairbanks/local.toml`:

```toml
orchestrator = ["my-orchestrator", "ensure"]
```

A session runs the launcher when it calls `start` with no `mode` and no host serves the job. A `start` that names a mode never runs it. The session does this:

1. It runs the command with the checkout's path as an argument. When `start` names deliverables, `--deliverables` and the words follow the path, so your launcher passes them to `serve`.
2. It waits at most 30 seconds for the command to exit with code 0.
3. It joins the host as a client, at `.fairbanks/host.sock` in the checkout. It tries for about 3 seconds, then `start` fails.

So the command must start `fairbanks serve` in the background, wait until `serve` prints its socket path, and then exit 0. Do not name your long-running orchestrator itself, because the session waits for the command to exit. Do not give `serve` another `--socket` path, because the session looks only at the default one.

The first of these that sets `orchestrator` decides:

1. The environment variable `FAIRBANKS_ORCHESTRATOR`, split at spaces
2. `.fairbanks/local.toml` in the checkout
3. `.fairbanks/local.toml` in the main checkout
4. `~/.config/fairbanks/local.toml`

To use none, set `orchestrator = []` in a checkout, or set the variable to a blank value. Either one ends the search.

## Give each job its own worktree

One job has one branch, one worktree and one host. Create a worktree for each piece of work:

```sh
git fetch origin
git worktree add --no-track -b my-feature ../my-repo-feature origin/main
```

The host commits on that branch. It keeps refs under `refs/fair/jobs/` and its state in `.fairbanks/`, where each worker also gets a worktree of its own. A second host cannot take the same checkout.

A host never works on a default branch. These count as default: the branch `origin/HEAD` names, git's `init.defaultBranch`, `main` and `master`. A host started on one of them switches the checkout to `fair/scratch`, or to the `scratch_branch` in your [project settings](usage.md#project-settings). It refuses to start when another worktree has that branch checked out.

## Reason beside a project that fairbanks carries

In a project that fairbanks carries in full, an edit of its design becomes code and documents by itself. Put thinking that should ship nothing in a [scratch space](usage.md#scratch-spaces) beside it. `fairbanks scratch new idea ~/code/app` makes a design project of its own that imports the project's design and holds its code at `code/app`.

The check gives it feedback as it gives any design, and a host runs on it as on any project, except that a worker's worktree holds no file of `code/app`. No layer writes code from it.

Nothing moves into the project by itself. `fairbanks scratch promote` says what taking named nodes would do, and takes them with `--write`.

## Check the design in CI

Run two commands on every change:

| Command | Exit 0 | Exit 1 | Exit 2 |
|---|---|---|---|
| `fairbanks design fmt --check design` | Every file is in its stored form. | A file would change, `fmt` cannot tell which id a node has, or the folder or a file in it does not read. For a file that would change, run `fairbanks design fmt design` and commit. For an id, run `fairbanks design settle design NODE ROW` and commit. `ROW` is one of the ids that `fmt` prints, or `fresh`. | The command line is not valid. |
| `fairbanks check design` | The design passes. | It has an error or a warning. | It could not finish and says why, for example when the folder holds no design. |

A warning fails the design check. A gap does not.

This GitHub Actions job installs a release binary, so it builds nothing:

```yaml
name: Design

on:
  pull_request:

permissions:
  contents: read

jobs:
  design:
    runs-on: ubuntu-latest
    env:
      VERSION: v1.0.0
      TARGET: x86_64-unknown-linux-gnu
    steps:
      - uses: actions/checkout@v4
      - name: Install fairbanks
        run: |
          name="fairbanks-${VERSION}-${TARGET}"
          base="https://github.com/Nebopolis/fairbanks/releases/download/${VERSION}"
          cd "$RUNNER_TEMP"
          curl -fsSLO "${base}/${name}.tar.gz"
          curl -fsSLO "${base}/${name}.tar.gz.sha256"
          sha256sum -c "${name}.tar.gz.sha256"
          tar -xzf "${name}.tar.gz"
          echo "$RUNNER_TEMP/${name}" >> "$GITHUB_PATH"
      - name: Check the format
        run: fairbanks design fmt --check design
      - name: Check the design
        run: fairbanks check design
```

Set `VERSION` to the release you use. To run a [check your project declares](usage.md#run-a-check), add a step such as `fairbanks check test`, with the tools that check needs.

## Adopt an existing crate

Adopting a crate gives it a design that `fairbanks` carries. This example adopts a small queue crate at the top of its repository.

**1. Commit the crate.** In a repository that has no commit yet, the design check in step 3 cannot run:

```console
$ fairbanks check design
fairbanks: no commit is named `HEAD`
```

**2. Lift the code.** Name the design folder, then the crate:

```console
$ fairbanks lift design crate .
fairbanks lift: 4 files written
```

The lift writes the public items as a design and ties each one to its code:

```fair
# fair
use std.world
via deliver.code { path = "..", ties_only = true }
pub const capacity: int = 8
pub enum refused = full
pub record Queue { etc }
  via world.below
pub effect Queue_push(own: Queue, job: text) → outside.std.outcome[none, refused] writes own
pub fn Queue_len(own: Queue) → int
```

`etc` stands for the private field, which the lift leaves out. `via world.below` says that the code holds more than the record states.

**3. Check it.** The lifted design passes. The gap says that nobody has compared the design with the code yet:

```console
$ fairbanks check design
design: passed
gap[ties.unconfirmed] meta/ties.tsv: 5 ties never confirmed, so a change of the code there goes unsaid: `design confirm` records one
Read 2 .fair files.
0 errors, 0 warnings and 1 gaps. A warning fails this check, as it fails the CI's, and a gap fails nothing.
```

**4. Confirm the ties.** Compare each node with its code first, because `confirm` does not compare them for you. `fairbanks design facts` prints what the code of a node holds:

```console
$ fairbanks design facts design queue.capacity
const queue.capacity e7p0yajx queue/queue.fair:4
carries 8qcr2sqp:src/lib.rs CAPACITY: pub const CAPACITY: usize; value 8
```

Then record how the code of every tie stands now:

```console
$ fairbanks design confirm design --all
confirmed queue.refused src/lib.rs Refused
confirmed queue.capacity src/lib.rs CAPACITY
confirmed queue.Queue src/lib.rs Queue
confirmed queue.Queue_len src/lib.rs Queue::len
confirmed queue.Queue_push src/lib.rs Queue::push
```

**5. Follow a change of the code.** In this example someone now raises `CAPACITY` in `src/lib.rs` from 8 to 32. `stale` names the node to look at again:

```console
$ fairbanks design stale design
queue.capacity: 0 rules rest on it
  changed src/lib.rs:4 CAPACITY
1 node to look at again; 5 ties confirmed, 0 never confirmed, 0 gone
```

Set the new value in the design, then confirm that node:

```sh
fairbanks design set design queue.capacity 32
fairbanks design confirm design queue.capacity
```

**6. Replace `ties_only` with `adopted`.** In `design/queue/queue.fair`, change the `via` line to this:

```fair
via deliver.code { path = "..", adopted = true, lang = rust }
```

These fields say how `fairbanks` treats the crate:

| Field | Default | Meaning |
|---|---|---|
| `path` | none | The crate's folder, from the design folder |
| `lang` | `rust` | The language of the code |
| `ties_only` | `false` | Only ties read the crate, and no worker writes there. |
| `adopted` | `false` | Every item outside the tests needs a tie. |
| `params` | empty | Extra `key=value` settings for the language |
| `owns` | empty | Outside symbols or dependencies that only this crate may use |

> [!NOTE]
> Without `ties_only`, a host's workers can write to the crate. If you do not want that yet, skip this step and keep `ties_only`. The ties still tell you when the code changes, and the design passes its check as it stands. You can then skip step 7 too.

**7. State what the lift left open.** Here that is the queue's field with its limit, and what `Queue_len` returns. Replace `{ etc }` with the field and its limit, `{ jobs: list[text] } where length(jobs) ≤ capacity`. Then delete the line `via world.below`, because the record now states every field, and `use std.world`, because nothing else uses it. If you do not say what `Queue_len` returns, the check of an adopted crate fails:

```console
$ fairbanks check design
design: failed
error[code.prose_logic] queue/queue.fair:2: fn queue.Queue_len n1kkmgkj queue/queue.fair:7 is stated only in prose; model its logic or rule formally
...
```

The finished design states both, with the capacity of 32 from step 5:

```fair
# fair
via deliver.code { path = "..", adopted = true, lang = rust }
pub const capacity: int = 32
pub enum refused = full
pub record Queue { jobs: list[text] } where length(jobs) ≤ capacity
pub effect Queue_push(own: Queue, job: text) → outside.std.outcome[none, refused] writes own
pub fn Queue_len(own: Queue) → int = length(own.jobs)
```

Run `fairbanks design fmt design` after each edit by hand.

**8. Check again and commit.** The finished design passes, with one gap:

```console
$ fairbanks check design
design: passed
gap[verify.unverified_crate] queue/queue.fair:2: the crate ``: 5 statements, none held: no `deliver.verify` covers the crate, so no carry writes or runs a check of it; a `deliver.verify` whose `covers` reaches the crate would check it
Read 2 .fair files.
0 errors, 0 warnings and 1 gaps. A warning fails this check, as it fails the CI's, and a gap fails nothing.
```

Commit the `design` folder with the code. The [language guide](../plugin/skills/fair-compact/LANGUAGE.md) explains the forms the design uses.

## Find code with no tie

In an adopted crate, an item with no tie fails `fairbanks check design`. To see how much is left, count the items of every crate after you lift the code and before you set `adopted`:

```sh
fairbanks design audit design --dangling
```

For each crate it prints how many items have no tie, out of how many it checked. It names the items of adopted crates only. To name them for another crate, add `--crate TEXT`, where the text is part of the crate's path from the top of the repository. A crate at the top has an empty path, so use `--crate ""`.

The audit reads the Rust files under `src/` and `build.rs`, and leaves out tests and code that macros generate.

The audit exits 1 while an adopted crate has such an item, when a rule of the design fails, or when a design file does not read. An untied item in a crate that is not adopted does not fail it.
