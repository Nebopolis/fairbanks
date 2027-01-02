# How fairbanks is built

This page is for contributors to `fairbanks`. It shows how the crates fit together and how a commit becomes landed code and pages. To use the program, read [Getting started](getting-started.md) and [Using the fairbanks command](usage.md).

## The one idea

A `.fair` design is the source. A long-running process, the host, watches one checkout and carries each committed change of the design to the project's code, pages and verification files.

The work a host does for one branch is a **job**, and that branch is the **job branch**. The last commit of the branch is the **tip**.

The path runs both ways. When a person edits an output by hand, the host carries what the edit means back to the design. Both directions use the same plan, tasks and landing.

- A **deliverable** is something the design ships, such as a crate or a page.
- A **target** is the code that carries a design to one sort of output: Rust code, pages or verification files.
- A **layer** is one stage of a target's work on a deliverable, such as writing the function bodies of a crate.
- A **unit** is the smallest piece of a layer's work. It is stale when its inputs differ from those it was last carried from. The [carry record](#the-carry-record) holds those inputs.
- A **change** is a planned set of tasks that lands as one. To land is to commit the accepted results on the job branch.
- A **seat** is a place for one worker session. A task that needs a worker waits for a seat.

Decisions and effects are kept apart. `fair-carry` holds the state of the job and decides the next move. A move only changes that state and returns the work to do, such as a read or a land. `fair-host` saves the state and then runs the work on other threads. The code of a read or a land is in `fair-carry` too, but only the host starts it.

## The crates in layers

An arrow means "depends on". The diagram leaves out a dependency that a longer path already shows, and the crates of [fair-lang](https://github.com/Nebopolis/fair-lang), which supply the language and its prover.

```mermaid
flowchart TD
    subgraph host ["host"]
        fairbanks["fairbanks (the binary)"]
        fair_host["fair-host"]
    end
    subgraph sessions ["sessions and agents"]
        fair_mcp["fair-mcp"]
        fair_protocol["fair-protocol"]
        fair_agent["fair-agent"]
    end
    subgraph targets ["targets"]
        target_code["fair-target-code"]
        target_docs["fair-target-docs"]
        target_design["fair-target-design"]
        target_verify["fair-target-verify"]
        rust_tests["fair-rust-tests"]
        accept["fair-accept"]
    end
    subgraph engine ["engine"]
        carry["fair-carry"]
        schedule["fair-schedule"]
        run["fair-run"]
        propagate["fair-propagate"]
        tiles["fair-tiles"]
        layer["fair-layer"]
    end
    subgraph repo ["repository"]
        project["fair-project"]
        git["fair-git"]
        checkout["fair-checkout"]
        lift["fair-lift"]
    end
    subgraph code ["code and facts"]
        ties["fair-ties"]
        fcode["fair-code"]
        facts["fair-facts"]
        driver["fair-facts-driver"]
    end
    fairbanks --> fair_mcp
    fairbanks --> fair_host
    fairbanks --> target_code
    fairbanks --> target_docs
    fairbanks --> target_design
    fairbanks --> target_verify
    fair_mcp --> fair_protocol
    fair_host --> fair_protocol
    fair_protocol --> fair_agent
    fair_protocol --> carry
    carry --> schedule
    carry --> run
    schedule --> propagate
    propagate --> tiles
    propagate --> layer
    run --> layer
    target_code --> rust_tests
    target_verify --> rust_tests
    target_verify --> accept
    rust_tests --> layer
    target_docs --> layer
    target_design --> layer
    layer --> project
    project --> git
    project --> lift
    git --> checkout
    lift --> ties
    ties --> fcode
    accept --> fcode
    fcode --> facts
    driver --> facts
```

The engine, which is `fair-carry` and the crates it builds on in that box, never names a target. The binary hands the four targets, `fair-target-code`, `fair-target-docs`, `fair-target-design` and `fair-target-verify`, to the host, and `fair-carry` reaches them only through the contract in `fair-layer`.

### What each crate promises and trusts

| Crate | Promises | Trusts |
|---|---|---|
| `fairbanks` | Reads the command line, and hands the agent runtime and the four targets to the host. | `fair-host` to run the job, and each target to declare the kinds of deliverable it carries. |
| `fair-host` | Saves each move, then starts its work. | `fair-carry` to decide. |
| `fair-mcp` | Gives a session the tools of its role. | The agent runtime to say who the session is. |
| `fair-protocol` | Defines every call, its reply and the roles that may make it. | Every process of the user that runs the host, since only those can call it. Roles are no access control. |
| `fair-agent` | Gives one contract to start, wake, park and retire sessions. | The runtime behind it to run them. |
| `fair-carry` | Decides every move of a job, and starts no work itself. | The host to save a move before it acts on it. |
| `fair-schedule` | Cuts a change into ordered tasks and says which start now. | The engine to hold the tasks. |
| `fair-propagate` | Says which units of work are stale, and keeps the carry record. | Each layer to state its units. |
| `fair-tiles` | Cuts a tree of sized parts into pieces that fit a limit. | The caller for the sizes and for unique keys. |
| `fair-run` | Gives everyone who asks for a check exactly one result. | A declared program to judge the tree. |
| `fair-layer` | Defines what a target implements, and checks that the kinds of deliverable in use fit together. | A layer to judge its own results. |
| `fair-target-code` | Carries a design to Rust crates and workspaces. | The host to run the workers. |
| `fair-target-docs` | Carries a design to Markdown pages. | A worker to write the prose. |
| `fair-target-design` | Says what workers do who question a design or build on it. | The engine to cut that work and to judge it. |
| `fair-target-verify` | Carries a design to verification files, and checks the code with them. | The adapters to run the code and report what it did. |
| `fair-accept` | Runs named tests in a scratch copy of the code. | The caller for the scope of each patch. |
| `fair-rust-tests` | Says who writes a crate's tests and where accepted ones live. | The design's declarations. |
| `fair-project` | Reads a project at a revision, and writes the land journal. | `fair-git` for git, and a claim before any write. |
| `fair-git` | Reads git objects as values, and lands or restores a checkout. | The claim as proof that this process is the only writer. |
| `fair-checkout` | Lets one process at a time claim a checkout. | The system to release a file lock when its process ends. |
| `fair-lift` | Adds existing Rust code to a design, and rewrites nothing there. | The caller to place the lines it returns. |
| `fair-ties` | Reads, merges and edits the ties table, with no I/O. | The caller to supply the files and apply the moves it finds. |
| `fair-code` | Reads each source file of a revision once, with no I/O. | The caller to supply the files. |
| `fair-facts` | Defines the index that the compiler driver writes and the lift reads. | The driver for its contents. |
| `fair-facts-driver` | Writes the calls, mentions and writes that `rustc` knows. | `rustc`. |

## Calls into a host

Everything outside a host reaches it through one interface, `Service` in `fair-protocol`. `fair-host` implements it, and `FakeService` stands in for it in tests. A caller in another process sends each call over the host's Unix socket, with the client in `fair-protocol`. `fair-mcp` is such a caller: it is the MCP server that gives an agent session its tools, and it turns each tool use into a call. That is why `fair-mcp` and `fair-host` both depend on `fair-protocol` and not on each other.

- **Look**: `status`, `events` and `show`.
- **Steer**: `answer`, `decide`, `run`, `pause`, `finish` and others, for a person or for the supervisor, a session that watches the workers.
- **Drive**: `step` for a session that does the job's tasks itself, or `poll`, `bind` and `unbind` for an orchestrator, a program or session that starts the workers.
- **Work**: `brief`, `check`, `ties`, `submit` and others, for a worker, for a reader of new commits, or for a reviewer of results.

Each call's type in [`calls.rs`](../crates/sessions/fair-protocol/src/calls.rs) states its roles. [MCP tools and roles](api.md#mcp-tools-and-roles) lists them all.

## How a change travels

A design edit passes through eight steps, in this order:

| Step | What happens | Where |
|---|---|---|
| `committed` | A person commits on the job branch. The host sees `HEAD` move. | `fair-host` |
| `read` | The host learns what the new commits mean, such as an instruction to carry on or a mere rewording. This is the reading. A reader session gives it, unless the host can tell by itself or a person states it with `override`. | `fair-carry` |
| `planned` | The stale units become a plan of ordered tasks. | `fair-propagate`, `fair-schedule` |
| `worked` | A layer's own steps, or a worker in a seat, produce each result. | `fair-carry` runs the steps on a thread of the host. `fair-host` and `fair-agent` run the worker. |
| `judged` | The layer accepts the result or sends it back with reasons. | A target, through `fair-layer` |
| `checked` | The checks that the result owes run on it. When they pass, the task is accepted. | `fair-run` |
| `landed` | The accepted results become a commit on the job branch. | `fair-carry`, `fair-project`, `fair-git` |
| `settled` | No work is owed, and the design check and the declared checks have run (on a host limited to some deliverables, [only some](usage.md#choose-what-a-host-works-on)) on the tip. | `fair-carry`, `fair-run` |

The layer of accepted tests in `fair-target-verify` turns two steps round. Its checks run first, and it judges only a result that passes them. Any layer can also refuse a result after its checks pass.

Checks run before a land to guard one result, and again at the end to judge the whole tip. A failed check on the tip can start another change that writes the outputs named in the failure again. If there is nothing new to try, the job settles as failed.

A check that passed on a commit does not run again while nothing it can read changes. The host keeps each pass in the `fair-passes` folder of the clone's git directory, so it also stands for the next job in any worktree of that clone. A pass stands for 24 hours, and only for the same check, command and Rust toolchain.

A hand edit of an output takes the same road. A task first brings the edit up to the design's standard, and another carries it back to the design. A later change then updates the other outputs that the new design reaches.

## One change at a time

A job has one change slot. While it is taken, later work waits.

```mermaid
stateDiagram-v2
    [*] --> free
    free --> reading : new commits
    reading --> free : reading accepted
    free --> running : change planned
    running --> free : landed or set aside
    running --> dropped : a person drops it
    dropped --> free : landed or set aside
    running --> conflicted : land refused
    dropped --> conflicted : land refused
    conflicted --> running : rebuild
    conflicted --> dropped : rebuild a dropped change
    conflicted --> free : set aside
```

The diagram shows the usual moves. These rules hold:

- A change lands from `running` when all its tasks are closed. A person can close it early with the `land_accepted` choice, once a result is accepted. Only a change that carries the design to outputs, a `run` or a repair after a failed check may land in part. The other tasks become `unfinished`, and their work stays owed.
- A pause does not stop a land that has started.
- A `dropped` change discards every file its tasks wrote. It still lands, because it records its findings, the problems its workers and layers reported, and the carry record.
- A `conflicted` change met a person's own edits in the checkout. It waits for that person to rebuild it or set it aside.
- A change that is set aside leaves its work owed, so the host plans it again on the new tip.

## Work on the design itself

Most layers write an output from the design. Two layers of the crate target write the design instead: `rework`, which writes a crate's design again in fewer lines, and `compare`, which finds where a node and its code disagree. They run when a person's `run` names them, and by themselves in a project whose settings say `tend_design = true`. Two layers of the design target do it for a design that may have no code: `critique`, which leaves findings on the design and writes nothing, and `build_on`, which changes the design so that they no longer hold. Only a person's `run` starts those.

A host that tends the design picks one crate each time the job is settled and owes nothing. A crate whose nodes or code changed since somebody compared them gets a comparison. When there is none, a crate that no worker wrote again gets a rework. The land of a rework records the crate in `design/meta/confirmed.tsv`, so it is asked for once. What no worker finishes is not asked again in the job until the design or its code changes.

This work never holds up an edit. The host keeps the crates a run named in a queue, and takes the first one only when the tip owes nothing else, before the checks that settle the job. Each round is an ordinary change with a few tasks. A commit that changes the design or an output sets the round aside, and a new round is cut once that commit's work is done. A rework has one round, and comparisons of the same crate follow it, done by sessions that did not write the new text. A comparison asks about each node three times at most, so two workers who disagree come to an end.

The engine cuts these batches, not the layer, and it judges what they hand back. A batch of comparisons holds whole design files, as many as one worker can read together with their code. The first worker that compares a node also looks for what the node leaves open. When a correction changes the node, the next worker says only whether the new text is true, so the rounds come to an end. The design check runs on the result as it would land, for the worker that asks it and for the judge. It fails only on an error or a warning that the design did not have when the work began. The nodes that a worker compared are recorded in `design/meta/confirmed.tsv`, so they are compared again only when their text or their code changes.

A critique is two batches with no grant, so its workers cannot write a file. One reads the design as somebody who has to rely on it. The other reads it as somebody who builds the wrong thing from it. Neither sees what the other finds. A round of `build_on` is one batch with the grant of a rework, and its brief lists every finding that is open on the design. A critique follows each such round. What it finds starts the next round, at most two of them in a run, so a run always ends with a critique and what that one found stays open. Unlike a rework, `build_on` does not write the design to the code as it stands. Code of that design is carried on after it lands, as after a person's edit.

## Plans and tasks

`Plan` in `fair-schedule` cuts the stale work of each stage into tiles. A tile is a piece small enough for one task. The plan then orders the tasks by what each one gives and needs. A plan can grow: when a result changes what another task reads, that task wakes or a new one is added.

Tasks that write the same output take turns, and a wait that would close a cycle is left out.

| State | Meaning | Usual next state |
|---|---|---|
| `waiting` | It waits for other tasks or for its first step. | `needs_seat`, `settled` or `accepted` |
| `needs_seat` | It needs a worker. | `working` |
| `working` | A worker in a seat has it. | `handed` |
| `settled` | The layer's own steps answered it with no worker. | `accepted` |
| `handed` | A worker submitted a result. | `accepted`, or back to `working` |
| `stuck` | It cannot go on without a choice. | `waiting`, after a retry |
| `accepted` | Its result will land. | None |
| `unfinished` | A person landed what the change had accepted before this task was done. | None |

No result is accepted unjudged. A task goes straight from `waiting` to `accepted` only when the layer has nothing to do for it, so no step runs.

Every retry of a task has a bound:

| Bound | Value | What happens there |
|---|---|---|
| Results sent back | 3 | The task moves to a stronger model. It gets stuck instead when there is none or when a person named the model. |
| Moves to a stronger model | 1 | The move starts the count of results sent back again. When that count is full once more, the task gets stuck. |
| Times it is blocked on upstream work | 6 | The next block makes the task stuck. |
| Sessions in a row that end with nothing submitted | 3 | The task gets stuck, and a person decides. |
| Sessions the host starts again on its own | 2 | The task gets stuck, and a person decides. |
| Retries of a check that ended without passing or failing | 1 | The task gets stuck when the result is lost again. |

A worker's edits survive these failures, submitted or not, and the next worker of the task starts from them. When the host cannot read the edits, the task gets stuck and the worktree stays on disk.

## The contract of a target

To carry a design to a new kind of output, implement `Target` and one `Layer` for each stage. The `Layer` trait in `fair-layer` asks these questions:

| Question | Methods |
|---|---|
| What are you, and how do you read this deliverable? | `facts`, `shape` |
| What are your units of work, and which are not yet real? | `units`, `unrealized` |
| How is a task done? | `steps`, `brief` |
| Is this result good? | `refuses_first`, `accept`, `owes` |
| What do you write when a change lands? | `at_land`, `after_land`, `removed` |
| What is wrong with the project as it stands? | `check`, `check_design`, `noted` |
| Which optional abilities do you have? | `edits`, `decides`, `tasks`, `runs`, `audits`, `outline` |

You must write only the methods `facts`, `shape`, `units`, `steps` and `brief`, and name the three types `Shape`, `Form` and `Rule`. The other methods have defaults.

A layer is handed one deliverable at a time, always of its own kind. It can read the whole design and every file of the revision. It can wait only on layers upstream of its own. The host writes the rows a layer accepts into the [shared records](#the-shared-records), so a worker never edits those files.

## The shared records

Two records travel with the project, so a new host knows what is already done.

### The carry record

The carry record states the inputs each unit was last carried from, and what each output held then. A unit is stale when its present inputs differ, so a commit wakes only the work it reaches.

A land updates the parts it carried and no others. A unit leaves the record only when it is proved gone.

### The ties table

The ties table links design nodes to the code, test, page heading or verifying file that carries it. A row can also say that a node has no code, or that a code item has no node. `TiesTable` in `fair-ties` reads and merges it.

A merge works row by row over a common base, and a change of a row's freshness stamp alone never conflicts. A row that cannot be read stays in the table and is reported. A merge keeps such rows of its own side and drops those of the other side. A second table holds the hash of each tied item when somebody last confirmed the tie. It also holds a hash of what somebody saw when they last compared a node with its code.

Git merges both tables and the ids table by the same rows, through the merge driver `fairbanks merge driver`. It writes a table only when every line of the three versions reads. Otherwise git merges the lines, and the merge is a conflict.

## What keeps work safe

A host can crash at any step, and a person can edit the same checkout at any time.

### One owner of the state

One thread in the host owns the state. Calls, finished work and moves of `HEAD` reach it through a queue. An input usually asks for one move, and the owner takes these steps in order for each move:

1. Apply the move.
2. Save the state and the new events.
3. Publish the state, so every reader sees it.
4. Append the event log and tell the sessions.
5. Start the work the move asked for.

The caller gets its answer last.

Work starts only after the save, so a crash leaves no running work that the saved state does not know.

> [!NOTE]
> When a save fails, the host reports it on every open feed but the workers', and tries again on its next turn. The new state is not published and its work does not start until a save succeeds. The caller still gets its answer.

### One claim on a checkout

A host takes a file lock on its checkout before it writes. Every git writer needs that claim, so two hosts cannot write one checkout. `scratch new` takes none: it fills a folder it has just made.

If the holder exits or crashes, the system releases the lock and the next host takes it. A host that restarts on a new build marks its claim as restarting, so callers know to try again.

### A worktree for each worker

A worker works in its own git worktree. The host or the agent runtime makes it, and it is reset to the task's input before the worker starts on the task. Only the host lands its result. The exception is a session that does the job's tasks itself, which works in the checkout.

### A land that can be undone

A land changes the checkout and the branch together. It runs these steps in `fair-git`:

1. Check that the checkout is on the branch, at the commit the land was built on. Check that no untracked or newly staged file of a person is in the way, and that no person edited an untracked file the land writes.
2. Move the tracked files. The land is refused here when a person has edited or deleted one of them.
3. Write the files git does not track.
4. Add the lines that hide those files to the local exclude file.
5. Move the branch and the journal's refs in one transaction.

If a step after the first fails, the land restores the files it wrote and keeps the person's edits. It also restores what git had written when git was killed part way through step 2.

| End | Meaning |
|---|---|
| `landed` | The branch moved. |
| `refused` | A person's file, edit or deletion is in the way. The refusal names each path. |
| `stale` | The branch moved first, or the checkout is on another branch. The land must be built again. |
| `unrestored` | The restore met a person's file or edit, or a file that git may have half written. The land stays begun, and the host tries the restore again. |

If git or a file fails, the land gives an error instead of an end, and the checkout is back at the files from before the land. When the branch moved and cannot go back, the change's files stay beside it, and the error names the branch. After an error the host reads the [journal](#a-journal-of-each-land), as it does after a crash. If the restore fails too, the land stays begun, as it does after `unrestored`.

When the journal says that the branch did not move, the host restores the checkout from what the files hold now. It does the same when it tries a restore again. This decides what happens to each file that git tracks:

| The file holds | What the restore does |
|---|---|
| What the land writes, or the file is gone | Puts the old file back, also when a person had made the same change. |
| What it held before the land | Leaves it. |
| Something else, while git's index or another tracked file shows that the land moved files | Stops, puts no file back and leaves the land begun, because the file is a person's edit or half written by git. |
| Something else, and nothing shows that the land moved files | Keeps the file as a person's edit and forgets the land. A file that git had half written then stays that way. |

A file that git does not track goes back only while it holds what the land wrote.

> [!NOTE]
> A killed git can leave the file `index.lock` in the checkout's git folder. The land then stays begun until you remove that file.

### A journal of each land

Before a land moves the branch, `fair-project` records its commit and its base as git refs. When the branch moves, a `landed` mark moves with it in the same transaction. The branch moves first, so a mark always means that the branch moved.

After a crash, the next host reads the journal. A land with the mark is finished. For a land without it, the host looks at the branch. If the branch holds the land's commit, the host moves the refs that were left and counts the land as landed. In a [tooled project](usage.md#project-settings), a land that changes no code moves only the design branch, so the host looks at that one. If the commit is not there, the host restores the checkout and forgets the land. If a person's edits stop the restore, the land stays begun, and the host tries again later.

> [!NOTE]
> Git writes the refs of a transaction one after another. A crash between the branch and the mark leaves a branch that moved with no mark. The host then finishes the land.

### One result for each check

`fair-run` queues declared checks and runs each in a slot of a pool of separate checkouts. The design check runs inside the process and needs no slot.

- Slots go out in the order of the asks.
- A second ask for the same check on the same commit and the same files joins the first run, unless a person stopped that run. For a declared check, the ignored files it copies in must be the same too.
- Each asker hears once. A lost thread says that the check crashed, never that it passed. A declared check that ends because the pool stops says so.
- When a person stops a run, those who wait hear of it within 6 seconds, even if the program goes on. The run keeps its slot until the program ends.

## Where to start reading

| To change this | Start here |
|---|---|
| How the host orders its work | [`owner.rs`](../crates/host/fair-host/src/host/owner.rs) |
| What the engine does next | [`look.rs`](../crates/carrying/fair-carry/src/look.rs) and [`slot.rs`](../crates/carrying/fair-carry/src/slot.rs) |
| How a task moves | [`task.rs`](../crates/carrying/fair-carry/src/task.rs) |
| How work is cut and ordered | [`plan.rs`](../crates/carrying/fair-schedule/src/plan.rs) |
| What a target must do | [`layer.rs`](../crates/carrying/fair-layer/src/layer.rs) |
| How a land works | [`land.rs`](../crates/repository/fair-git/src/land.rs) and [`journal.rs`](../crates/repository/fair-project/src/journal.rs) |
| How a call reaches a host | [`service.rs`](../crates/sessions/fair-protocol/src/service.rs) |

The tests in `crates/carrying/fair-carry/src/stories/` play jobs against the engine.

### How the repository checks its own design

The `design/` folder describes this repository in `.fair`, which the [language guide](../plugin/skills/fair-compact/LANGUAGE.md) explains. A crate's design folder names the crate with `deliver.code`. Every crate in the workspace is declared `adopted = true`, so each of its items outside the tests needs a `carries` tie to a design node. The `plugin` folder is declared `ties_only = true` instead, so no layer writes there.

When you add an item to a crate, state it in the design and tie it with `fairbanks design tie design NODE FILE ITEM`. `fairbanks check design` reports each item with no tie as a `code.dangling` error.

Before you commit a change to a crate, run these commands:

```sh
fairbanks design fmt design
fairbanks check design
fairbanks design stale design
```

`stale` lists each node whose text or tied code changed since someone compared them. Compare the node with the code, correct the design if it no longer holds, and then run `fairbanks design confirm design NODE`. CI checks the format and runs `fairbanks check design`, where a warning fails as an error does.
