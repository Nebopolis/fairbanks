# The fairbanks API

This page is a reference for programs that build on `fairbanks` through a host's socket, the MCP tools or the Rust crates. A host is the process that runs one job in one checkout. For the commands, see [Using the fairbanks command](usage.md).

## Choose a way in

| Way in | Use it when |
|---|---|
| The host's socket | You drive a job from your own program, in any language. |
| The MCP tools | An agent session drives a job or works on a task. The client runs `fairbanks mcp`. |
| The Rust crates | You add a kind of output or an agent runtime, or you embed a part. |

A call has the same name and arguments on the socket and as a tool.

## Connect to the host socket

`fairbanks serve` prints the path of its socket on its first line. Connect to the printed path. It is not always `.fairbanks/host.sock`, since a path too long for a Unix socket is bound elsewhere.

Each connection carries one call. Write one JSON object on one line, and read one line back. The request holds `protocol`, `call` and the call's arguments, side by side. The reply holds `ok` with the value, or `err` with an [error](#errors).

```text
-> {"protocol":13,"call":"poll","wait_secs":0,"since":"e5"}
<- {"ok":{"stands":{"stands":"working"},"open_slots":[],"active_slots":[{"slot":"s0","worker":"ext-1","kind":"task","working":true,...}],"events":[],"open_events":[],"cursor":"e5","checks_running":0,...}}
-> {"protocol":13,"call":"show","id":"e4"}
<- {"ok":{"event":{"event":{"id":"e4","fact":{"engine":{"accepted":"t4"}}},"waits":"nothing"}}}
-> {"protocol":13,"call":"holds"}
<- {"ok":false}
```

The protocol version is 13, and it must match exactly. A request with another version, or with none, is refused:

```text
-> {"protocol":12,"call":"status"}
<- {"err":{"invalid":{"protocol_version":{"found":12,"expected":13}}}}
```

An optional `caller` field says whom the call speaks for. Without it, the caller is a person. To act for a worker you bound, such as to read its brief, send `"caller":{"session":"ext-1"}`.

> [!WARNING]
> The socket checks no role. It accepts only processes of the user that runs the host, and any such process may make any call and name any caller.

The call `feed` keeps the connection open and writes one item a line, with no `ok` around it: `raised` with an event, `worker` with a notice for that worker, or `unsaved` when the host could not save its state.

Text that the host writes, such as an error's `words` or a brief's `body`, comes as `{"by":SOURCE,"said":[PART,...]}`. A part is `{"text":"..."}` or a `ref` that names a thing, such as `{"ref":{"check":"unit"}}`. Join the parts in order to show the text.

## Host modes

A host runs its tasks in one of three modes. `fairbanks serve` starts one in `external`.

| Mode | Who does the tasks | Calls that need it |
|---|---|---|
| `background` (default) | Workers the host launches | None |
| `in_session` | The session that serves the host, one task at a time | `step` |
| `external` | Workers that your orchestrator starts | `poll`, `bind`, `unbind` |

## Calls

An argument with no default is required. "Nothing" as an answer means `{"ok":null}`. `jobs` and `start` exist only as MCP tools.

| Call | What it does | Arguments | Answer |
|---|---|---|---|
| `status` | Shows the state of the host and its job. | None | `mode`, `deliverables` (the words the host was started with, absent when it works on all), `slot` (where the job stands, its change and open decisions), `crew` (workers), `checks`, `open` (ids of questions and stalls that wait), `asked` (the question somebody chose to wait on, or `null`), `reading` and `reviewer` (who reads or reviews now), `layers`, `unread` (commits not read yet) and `findings` (counts, and the keys of the `major` ones) |
| `events` | Lists events, oldest first. | `since`: an event id, default every event | A list of events |
| `show` | Shows one thing in detail. | `id`: `e4`, `c1`, `worker:ext-1` or `rows`. `from`: the first row for `rows`, default 0 | The event, change, worker or page of findings |
| `answer` | Answers a question. | `id`, `text`. `reverses`: an earlier ruling's event, default none | Nothing |
| `decide` | Makes a choice on an open event. | `decides`, `why`. `reverses`: default none | Nothing |
| `run` | Runs layers or outputs again. | See [Start a run](#start-a-run) | `{"began":"c3"}`, or `"waits"` when no change began yet |
| `undo` | Reverts a landed change on the job branch. | `change` | Nothing. An `unbuilt` event says when it cannot. |
| `cancel` | Sets the running edit or change aside. | None | A list of what the host did, such as `[{"set_aside":"c2"}]` |
| `extend` | Adds commits that arrived under the running change to its later briefs. | None | A list of what the host did |
| `override` | Replaces the reading of a commit. | `reading`. `commit`: default each commit of the running edit | A list of what the host did |
| `commit` | Commits a tooled job's local design files. | `message`: default names the files. `paths`: default every file that differs | The commit |
| `review` | Tries an import without writing, or asks for a reviewer. | `of`: `{"rev":REV}`, `{"diff":TEXT}` or `{"reviewer":RANGE}` | `dry_run` or `reviewer`, with its state |
| `pause` | Holds new changes. | None | Nothing |
| `resume` | Releases held changes. | None | Nothing |
| `finish` | Ends the job and stops the host. A running change does not land. | `design`: `merge` (default) or `drop`, for a tooled job. A native job refuses `drop`. | `retired`, `dropped`, `design` |
| `step` | Gives the serving session its next task, or says where the job stands. | None | `next`, `events`, `told`, `open` |
| `poll` | Reports open and active work slots. | `since`: default every event. `wait_secs`: default 0, at most 60 | See [Drive work slots](#drive-work-slots) |
| `bind` | Binds a worker to an open slot and prepares its worktree. | `slot`. `worker`: default a new id. `include_brief`: default `false` | `slot`, `worker`, `worktree`, and `brief` when asked |
| `unbind` | Frees a worker's slot. | `worker`. `keep_edits`: default `false`. `reason`: default none | Nothing |
| `brief` | Gives the worker its task or review. | None | A `task` or a `review`, see [Drive work slots](#drive-work-slots) |
| `check` | Runs a check on the worker's worktree, or on the checkout when the call acts for no worker. | `name`. `scope`: for `design`, default the whole design. `target`: a list of words to add to a declared check's command, default empty | `ran` with the result, or `queued` |
| `ties` | Inspects or edits the draft links between the design and the worker's output. | All optional, such as `pending`, `put`, `remove` and `preflight` | A text |
| `submit` | Hands the worker's result back. | `summary`. `departures`: default none | The number of this hand-back |
| `reading` | Hands back what an edit means. | `intent`. `kinds`, `polish`, `parts`, `origins`: default empty | Nothing |
| `ask` | Asks a question about the task. | `question` | The event's id |
| `finding` | Reports a problem, or closes one the brief lists. | `node`, `kind` and `text`, with optional `targets`, `suggested`. To close: `closes` and `text`. For a failed check: `evidence` and `text` | Nothing. A notice says what came of it. |
| `reviewed` | Ends a review. | `closes`: findings that no longer hold, each with why, default none. `mismatches`: what is wrong at each mismatch the brief asks about | Nothing |
| `design` | Runs a design operation for the task. | `op`, with that operation's own fields, such as `{"op":"show","node":NAME}` | Text in parts |
| `holds` | Says whether the host holds the caller in a seat. | None | `true` or `false` |
| `tools` | Gives the roles of a worker the host holds. | None | A list of [roles](#mcp-tools-and-roles) |
| `turn_ends` | Reports that the caller's turn ended. | None | `null`, or what the caller must still hand back, such as `{"unreturned":"result"}` |
| `jobs` | Lists the jobs in reach of the session. | None | Each job's hash, checkout and host state |
| `start` | Starts a host or joins a running one. | `mode` and `deliverables`: see [below](#mcp-tools-and-roles) | What it did |

- In `review`, `rev` tries the commits up to a git revision, and `diff` tries a patch as `git diff` prints it, with its `diff --git` lines, on the job branch's tip. A `reviewer` range is `"next"`, for the work since the last finished review, or `{"between":{"from":REV,"to":REV}}`. `from` defaults to the job's fork, and `to` defaults to the job's work now. A reviewer needs a default branch that the job forked from, else the call is refused as `unforked`.
- In `ties`, `pending` set to `true` lists the nodes to link. `put` takes a list of links. For a page a link is `{"role":"page","node":NAME,"heading":TEXT}`, and for code it is `{"role":"carries","node":NAME,"file":PATH,"item":NAME}`. `remove` names a link by `node`, `place`, `item` and `role`, where `place` is the file or the heading. `preflight` set to `true` tries the draft before you `submit`.
- `kind` in `finding` is `disagreement`, `major`, `unsatisfiable`, `kept statement`, `concrete edit needed` or `unchanged`.
- Call `brief` before `ties` or `submit`, and again after a `new_task` notice. `include_brief` in `bind` counts as the first call. `submit` answers before the host judges the result. The [verdict](#drive-work-slots) comes on the worker's feed or in a `poll`.
- `check` answers when the run ends or stands still, so allow for a long wait. Only a background worker gets `queued`, and then the result comes on its feed.
- In `reading`, `kinds` maps each changed file to `instructions`, `technical_change` or `rewording`. `polish` is a text on how far the edit reaches and how finished it is, and `parts` is a list of texts. `origins` maps a commit, as the brief names it, to `upstream` or `here`. `override` takes the same object as its `reading` argument.
- In `submit`, `departures` is `{"list":[{"node":NAME,"what":TEXT,"mark":"direction"}],"unfinished":false}`. `mark` is `direction` when the person's edit brought the departure, and `finished` when the worker added it. Send it only for a task that finishes a person's edit.
- In `reviewed`, `closes` maps each finding's key to the reason it no longer holds. In `finding`, `closes` is one key. A key is the finding's place and its cause, with a space between. `row`, `rows` and `apply` take the same key.
- A mismatch is a step that a `deliver.verify` program saw the code take and that the design does not have. When the job settles, the host asks a review what is wrong. In `reviewed`, `mismatches` maps each id in the brief, such as `mismatch1`, to one answer. `{"rewrite":{"wrong":"code","files":[PATH],"why":TEXT}}` has the files written again. `wrong` is `code`, or `recording` when the program recorded the step wrongly. `{"design":{"edit":TEXT,"why":TEXT}}` proposes an edit of the design, and `{"unknown":{"why":TEXT}}` names no side. A person decides on these two, and on a mismatch that is there again after its files were written again.
- `decides` is `{"event":{"id":"e4","choice":"wake"}}` for an event whose `waits` holds `choices`, or `{"engine":{"retry":{"change":"c3","task":"t22"}}}` for one whose `waits` holds a `decision`. `show` gives `waits`, and beside it `decides`, a list of each value you can send now. An event's choices are `wait`, `wake`, `retire`, `stop` and `{"relaunch":{"model":"NAME"}}`, whose `model` is optional.

An engine choice depends on the decision that `show` gives:

| Decision in `show` | Engine choices | Arguments of the choice |
|---|---|---|
| `conflict` | `rebuild`, `set_aside` | `change` |
| `stuck` | `retry`, `start_over` | `change`, `task`, optional `model`. `start_over` also needs `discard`, the token under `recovery` when you `show` the change. |
| `stuck` | `drop`, and `land_accepted` when `lands_accepted` is `true` | `change` |
| `uncarried` | `go_on` | `change`, `task` |
| `blast` | `continue` | `commit`: the first of the decision's `commits` |
| `departs` | `follow_again` | `path` |
| `unchanged` | `agree`, `refuse` | `row`, optional `why` |
| `outdated` | `close_outdated` | `rows`, optional `why` |
| `mismatch` | `investigate`, `let_stand` | `mismatch`: the decision's `id` |

`uncarried`, `blast` and `departs` also offer `revert_edit` with `commit`, the first of the decision's `commits`. `stuck` offers it when `reverts` names a commit.

### Start a run

`run` needs a scope: at least one layer or path, or one finding to apply.

| Argument | Default | Meaning |
|---|---|---|
| `layers` | empty | Layer names, as `status` lists them. |
| `paths` | empty | Files or folders to write again, from the top of the repository. |
| `apply` | none | The key of a finding whose suggested edit to apply. Give no layer or path with it. |
| `at` | the job branch's tip | The git revision to run at. |
| `note` | none | A direction for the workers. |
| `model` | the project's settings | The model for every task of this run. |

The layers `rework`, `compare`, `critique` and `build_on` work on the design itself and write no code. Name one of them, with the folders of the design in `paths` and no other argument. With no path it takes each design that the layer works on. The answer is `"waits"`, since the work starts once the job owes nothing else.

- `rework` writes the design of each crate under `paths` again, so that it says the same in fewer lines. Comparisons of the new text with the code follow it.
- `compare` checks nodes against the code tied to them, and looks for what the nodes together leave open and a caller relies on. It corrects the design where the design is wrong, and reports a finding where the code is.
- `critique` has two workers question the design of a [`deliver.design`](usage.md#a-design-that-workers-question-and-build-on). They change nothing. What they find stays open, and `show` with the id `rows` gives it.
- `build_on` has a worker change that design so that the open findings no longer hold. New workers question it after that. The run ends when they find nothing, or after two such changes. A design with no finding to take up is questioned first.

A result changes the design only when it adds no error and no warning to the check `design`. A reworked design must also have no more lines than before. Each code item that had a node must still have one, and each node must name the code that does what it says, or say why none does. Otherwise the design stays as it was, an event says why, and nobody is asked. A round in which no worker finishes ends the run. A crate that owes other work is left out, and an event names it.

### Drive work slots

A slot is one place for a worker. Its id says what the worker does: `s0` is a task, `reader1` reads commits, and `review1` reviews a range. A task that opens again gets a new slot id, so take the id from the latest `poll`.

| Field of the `poll` answer | Meaning |
|---|---|
| `stands` | Where the job stands, as an object: `{"stands":"working"}`. The other values are listed below. |
| `open_slots` | Slots to bind. Each has `slot`, `kind`, `model`, `access`, `tools`, `worktree`, `project_instructions` and `kept`, and a task has `tile`. `model` is `{"tier":TIER}`, with `light`, `standard` or `strong` as the tier, or `{"named":NAME}`, or `"default"`. |
| `active_slots` | Bound slots. Each has `slot`, `worker`, `kind`, `working` and `worktree`, a task has `tile`, and new notices are in `told`. |
| `retired` | Workers the host retired since the last poll. A worker whose edits the host could not read is among them, and its worktree stays on disk. Absent when there are none. |
| `events` | Events after `since`, oldest first. |
| `open_events` | Ids of events that wait for an answer or a decision. |
| `cursor` | The newest event id. Pass it as `since` in the next poll. Absent before the first event. |
| `checks_running` | How many checks run or wait. |
| `findings` | The open findings: `total`, a count for each kind in `kinds`, and the keys of the `major` ones. |

| `stands` | Meaning |
|---|---|
| `working` | A task is ready or runs, or a change lands. |
| `queued` | New commits wait to be read. |
| `no_task_ready` | The running change, in `change`, has no task ready yet. |
| `checking` | The last checks run on the job branch's tip. |
| `settled` | Nothing runs and no work is left. |
| `owing` | Nothing runs, but major findings are open on what the job changed. See `findings`. |
| `paused` | New work waits for `resume`. |
| `decides` | A person must decide. Its `kind` names the decision, and `open_events` holds the event. |
| `refused` | Git refused to land over uncommitted edits of the files in `paths`. |
| `off_branch` | The checkout is not on the job branch. |
| `finished` | The job ended. |

After a `run` that answers `"waits"`, a poll can still say `settled`. Wait for the `began` event before you take the run for done.

`wait_secs` holds the reply until there is something to do, for at most 60 seconds. The reply comes at once while a slot or an event is open, when a notice or a retired worker is new, or when an event is newer than `since`. It also comes at once while the job is at rest with no check running, such as `settled` or `paused`. Pause between polls yourself while an event stays open or the job is at rest.

A notice has `told`, what the host says, and `wakes`. When `wakes` is `true`, wake the worker or send it the message. The host gives each notice once. These are the main ones:

| `told` | Meaning |
|---|---|
| `"new_task"` | The worker has a new task and calls `brief` again. |
| `{"engine":{"judged":{"of":2,"verdict":{"holds":{"advice":[]}}}}}` | The host accepted hand-back 2. |
| `{"engine":{"judged":{"of":1,"verdict":{"sent_back":{"refused":[...]}}}}}` | The host refused hand-back 1. The worker corrects what `refused` says and calls `submit` again. |
| `{"engine":{"reported":{"opened":KEY}}}` | The host took the worker's `finding`. |
| `{"engine":{"reported":{"refused":"no_place"}}}` | The host refused the worker's `finding`, for the reason given. |
| `{"engine":{"ended":"set_aside"}}` | The task ended with its change set aside. Other values are `done`, `dropped`, `lands_accepted` and `finished`. |
| `{"ruled":{"answered":{"event":"e3","text":"..."}}}` | A person answered the worker's question. |

Start the agent in the `worktree` that `bind` returns, with `FAIR_AGENT_SESSION_ID` set to its `worker` id. For an agent without the MCP tools, build its prompt from the brief. A `task` brief has `returns` (`result` or `read`), the `workspace`, the instructions in `task`, and the `questions` asked so far. In `task`, `body` holds the instructions and `appendices` holds titled extra parts.

A task worker stays bound after the host accepts its result. `working` is then `false`, its `brief`, `submit` and `ask` are refused as `unheld`, and it may get another task with a `new_task` notice. Call `unbind` when you want to let it go. The host lets readers and reviewers go itself, and can let a task worker go too. It names each of them in `retired`.

Set `keep_edits` in `unbind` to save a worker's uncommitted edits to the files of its task. The task opens again in a new slot with `kept` set to `true`, and the next worker goes on from those edits. After the worker's `submit`, `keep_edits` has no effect. The task opens no slot while it waits on a question, or when the host has already opened it again twice. A person decides then, so look in `open_events`.

## MCP tools and roles

`fairbanks mcp` lists only the tools that the session's roles allow. Roles are not access control.

| Tools | Roles that may use them |
|---|---|
| `jobs`, `start`, `status`, `events`, `show`, `answer`, `decide`, `run`, `undo`, `cancel`, `extend`, `override`, `commit`, `review`, `pause`, `resume`, `finish` | `drives`, `supervises` |
| `step` | `serves` |
| `poll`, `bind`, `unbind` | `orchestrates` |
| `brief` | worker (`result`, `read`, `review`), `orchestrates` |
| `check` | worker (`result`), `drives`, `supervises`, `serves`, `orchestrates` |
| `ties`, `submit` | worker (`result`), `serves`, `orchestrates` |
| `reading` | worker (`read`), `serves`, `orchestrates` |
| `ask` | worker (`result`), `orchestrates` |
| `finding` | worker (`result`, `review`), `serves`, `orchestrates` |
| `reviewed` | worker (`review`), `orchestrates` |
| `design` | worker (`result`, `read`), `serves`, `orchestrates` |
| `holds`, `tools`, `turn_ends` | None. The MCP server makes these calls itself. |

| Role | Who holds it |
|---|---|
| `works` | A worker its host holds in a seat. It is written with what the worker hands back: `{"works":"result"}`, `{"works":"read"}` or `{"works":"review"}`. |
| `drives` | A person's session. |
| `supervises` | The session the job launched as its supervisor. |
| `serves` | Added while a session that is no worker serves a host in mode `in_session`. |
| `orchestrates` | Added while a session that is no worker serves a host in mode `external`. |

A session that joins a host served elsewhere gets neither of the last two. A session started with `FAIR_AGENT_SESSION_ID` is always a worker. A worker that its host no longer holds has no tools.

The tools take a few arguments more than the socket:

- Every tool but `jobs` takes `job`, a checkout's path or a job's hash, except when a worker uses it. Leave it out while the session holds one job.
- With `orchestrates`, each tool that a worker can use also takes `worker`, the id from `bind`. Leave it out while one worker is active. `check` is the exception: without `worker` it runs on the job's checkout, so name the worker to check its worktree.
- `start` with no `mode` joins a running host, else runs the [configured orchestrator](usage.md), else serves a host in mode `background`.
- `start` takes `deliverables`, a list of words that name what the host [works on](usage.md#choose-what-a-host-works-on), such as `["design","page"]`. Leave it out to work on all, or on what the job already has. An empty list is refused. Joining a host that works on another set warns you.

A tool answers with text. A refusal has `isError` set.

## Errors

An error on the socket is `{"err":{KIND:DETAIL}}`. In `refused` and `stopped`, the detail is a string when the reason carries no data, as in `{"err":{"refused":"not_external"}}`. It is an object with one key when the reason carries data, as in `{"err":{"refused":{"not_question":"e1"}}}`. Handle both forms.

| Kind | Meaning | Detail |
|---|---|---|
| `not_found` | Nothing has this name. | `event`, `change`, `worker`, `row`, `leftovers`, `open_event` or `slot`, with the id |
| `refused` | The call is not allowed in the present state. | The reason, as below |
| `stopped` | The host stopped, or does not answer. | `host`, `finished`, `unlaunched`, `unended`, `unanswered`, `unlistened` or `closed` |
| `invalid` | The request is not valid. | `protocol_version`, `wire` or `misnamed` |
| `unparked` | The agent runtime refused to park some sessions. | A list of sessions, each with its failure |
| `failed` | A file, git, a setting, a process or a worker failed. | A `kind`, such as `io` or `git`, and `words`, a [text in parts](#connect-to-the-host-socket) |

```text
-> {"protocol":13,"call":"answer","id":"e1","text":"yes"}
<- {"err":{"refused":{"not_question":"e1"}}}
-> {"protocol":13,"call":"bind","slot":"s9"}
<- {"err":{"not_found":{"slot":"s9"}}}
-> {"protocol":13,"call":"dance"}
<- {"err":{"invalid":{"wire":{"kind":"invalid","words":{"by":"fair_protocol","said":[{"text":"its JSON holds no value of the form asked, at line 1 column 30"}]}}}}}
```

Common reasons in `refused`:

| Reason | What to do |
|---|---|
| `not_external`, `not_in_session` | Use the call only with a host in that [mode](#host-modes). |
| `slot_already_bound`, `worker_already_bound` | Poll again, or bind another worker id. |
| `no_worker` | Name a bound worker in `caller`. |
| `not_briefed` | Call `brief`, then hand back the task it gives. |
| `unheld` | The worker holds no task now. Wait for a `new_task` notice, or unbind the worker. When `bind` gives this, the slot has no task any more, so poll again. |
| `unforked` | Create the default branch that the job's work forks from, then ask for the review again. |
| `worker_speaks` | Make `answer`, `decide` and `run` as a person, not as a worker. |
| `checkout` | Clear what `said` names. It holds a `kind` and `words`, a [text in parts](#connect-to-the-host-socket). When `again` is `start` or `finish`, then make that call again. When it is `finish_or_drop`, call `finish` again, or call it with `design` set to `drop` to end the job and lose its design edits. When it is `null`, there is no call to make again. |
| `not_question`, `not_offered` | Call `show` with the event's id to see what it waits on. |
| `state` | Read `status` and choose again, since the job moved on. |

In a tooled job, `finish` with `merge` is refused as `checkout` when the design gains a commit while the job ends. The workers are gone by then and a running change is dropped. Call `finish` again, and it takes that commit.

On the socket, arguments that break a call's own rule, such as a `run` with no scope, give `invalid` with `wire`.

## Rust crates

The crates are not on a registry. Depend on them by git from `https://github.com/Nebopolis/fairbanks`, and pin one revision for all of them. The language's own crates, such as `fair-lang`, are in `https://github.com/Nebopolis/fair-lang`. Pin them at the revision that the fairbanks `Cargo.toml` names, so that both use the same types.

| Crate | Use it to | Main types |
|---|---|---|
| `fair-protocol` | Call a host, or implement one. | `HostClient`, `Service`, `OnDisk`, `Caller`, `Role`, `Error`, and the types in `calls` and `views` |
| `fair-mcp` | Serve the MCP tools, the feed and the hooks. | `Plugin`, `Carry`, `FeedMarks` |
| `fair-host` | Run a job's host in your process. | `Jobs` |
| `fair-agent` | Connect an agent runtime. | `Backend`, `Launcher`, `Backends`, `SessionSide`, `Launch` |
| `fair-layer` | Write a new kind of output. | `Target`, `TargetKind`, `Layer`, `LayerFacts` |
| `fair-target-code`, `fair-target-docs`, `fair-target-verify` | Carry a design to Rust code, Markdown pages, and tests. | `Code`, `Docs`, `Verify` |
| `fair-target-design` | Have workers question a design and build on it. | `Design` |
| `fair-carry` | Decide what a job does next, with no input or output of its own. | `Engine`, `Carrying`, `SlotView`, `Decided` |
| `fair-schedule`, `fair-propagate`, `fair-tiles` | Plan work, find what is stale, and cut it to size. | `Plan`, `TaskGraph`, `Works`, `Rows`, `Part`, `Cut` |
| `fair-run`, `fair-accept`, `fair-rust-tests` | Run checks, try tests in a scratch copy, and find a crate's tests. | `Checks`, `CheckOn`, `RunOutcome` |
| `fair-project` | Read and write a project in a git repository. | `Repository`, `Snapshot`, `Writer`, `Folder` |
| `fair-git`, `fair-checkout` | Use git, and claim a checkout for one process. | `Git`, `GitWriter`, `Checkout`, `Claim` |
| `fair-code`, `fair-ties` | Read source code, and link it to a design. | `CodeFiles`, `CodeIndex`, `Manifest`, `TiesTable` |
| `fair-lift`, `fair-facts` | Lift Rust code into a design, and read the compiler's index. | `LiftScope`, `Lifted`, `LiftIndex` |

### Reach or serve a host

`OnDisk::standing` takes a checkout and a `Caller`, and gives a `JobStanding`. That is `Served` with a `HostClient` when a host answers. `OnDisk::standing_at` does the same for a socket path. Each call is a type in `calls`. Its `on` method, from the trait `HostCall`, makes the call through a `Connection`, such as `Connection::Socket(client)`. `HostClient::with_timeout` bounds how long each reply may take, which has no bound by default. `with_caller` gives a client that speaks for another caller.

`HostLock` holds the claim on one checkout and its bound socket. `OnDisk::claim_checkout` takes the claim. `HostLock::bind` gives none while another live process holds the socket. `HostLock::serve` answers calls with your `Service` until you drop the `HostSocket` it returns, a client's `finish` succeeds, or the service ends by itself. `serve` hands your service a closure through `Service::on_end`. Call it once when the service ends, with `true` if the job finished. When serving stops, the socket closes and gives up its claim. The checkout is free once nothing else in your program holds that claim.

To run the real host in your process, make a `Jobs` with `Jobs::new`, which takes your runtime as `Backends` and a list of targets. Then start a host with `OnDisk::serve`, which takes the `Jobs`.

### Connect an agent runtime

A host manages its sessions through `Backend`. A runtime that also starts sessions implements `Launcher`.

- `sessions` and `model` say where sessions work and which model a tier runs on.
- `wake`, `park`, `retire`, `remove` and `forget` control a session. `park` keeps its conversation for a later `wake`, and `retire` stops it for good.
- `observe`, `longest_quiet` and `why_ended` say how sessions are, how long a healthy one may show no progress, and why one ended.
- `usage`, `fullest_context` and `too_full` say whether a session has room for a new task.

### Write an output target

A `Target` lists its kinds of deliverable with `kinds`, and each kind lists its layers in the order they run. `derived` names files that follow wholly from the design, such as a Cargo manifest. The engine writes those with no worker.

A `Layer` is one stage of the work. This one, from the tests of `fair-layer`, has only the parts with no default. `CodeFolder` and `Covering` come from `fair_lang`:

```rust
struct StubLayer(LayerFacts);

impl Layer for StubLayer {
    type Shape = ();
    type Form = CodeFolder;
    type Rule = Covering;

    fn facts(&self) -> &LayerFacts {
        &self.0
    }

    fn shape(
        &self,
        _: &Over<'_>,
        _: fair_lang::DeliverableOf<'_, CodeFolder, Covering>,
    ) -> Result<(), LayerError> {
        Ok(())
    }

    fn units(&self, _: &Over<'_>, (): &(), _: &mut Units) {}

    fn steps(&self, _: Direction) -> Steps<'_, ()> {
        Steps::none()
    }

    fn brief(&self, task: &TaskOver<'_, ()>) -> Result<BriefText, LayerError> {
        Ok(task.new_brief())
    }
}
```

The other methods have defaults that do nothing:

- `refuses_first`, `accept`, `owes` and `unrealized` judge a result and say what is still missing.
- `at_land`, `after_land` and `removed` act when a change lands.
- `check`, `check_design`, `noted` and `outline` report what the layer finds and keeps.
- `edits`, `decides`, `tasks`, `runs` and `audits` return optional abilities.

### Read a repository

`Repository::open` reads the repository that holds a folder and takes no claim. `Repository::start` prepares a checkout that you claimed for a host.

`head` gives the commit at HEAD, with the job's design in it for a [tooled](usage.md#project-settings) job, and `at` gives that commit's files as a `Snapshot`. `commit_of` builds a commit from files, `blame` names the commit a line comes from, and `decide_finish` says whether the job may finish.

Only a `Writer` moves the branch. `Repository::writer` gives one to the holder of the checkout's claim.
