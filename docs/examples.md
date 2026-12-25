# Worked examples

These four small projects show what `fairbanks` does, and you can repeat each one. All of them need the `fairbanks` command and git. The two that run a job also need a Rust toolchain and Claude Code with the [fairbanks plugin](../README.md#install).

## Choose an example

| Example | What it teaches | Runs a job |
|---|---|---|
| [Find a fault before there is code](#find-a-fault-before-there-is-code) | The design check names the exact case that breaks a rule. | No |
| [Write a page from a design](#write-a-page-from-a-design) | One declaration gives a design a documentation page that follows it. | Yes |
| [Give an existing crate a design](#give-an-existing-crate-a-design) | `lift` drafts a design from Rust code, and `stale` tells you when the code changes. | No |
| [Carry the todo example to tested code](#carry-the-todo-example-to-tested-code) | A job turns a design into a crate with tests, and each line can be traced back. | Yes |

To start the agents from a program of your own in place of Claude Code, see [Serve a host to your orchestrator](integration.md#serve-a-host-to-your-orchestrator). It shows a whole Python program of about 30 lines and what it prints.

A few words recur in the examples:

- A *design* is a folder of `.fair` files. Each declaration in it, such as a constant or a function, is a *node*.
- A *tie* records which code or which page heading stands for a node.
- A *job* carries a design: agents write the code and the pages it asks for, on the branch you open for it.
- A *change* is one round of that work. The job commits its result to that branch.
- A *gap* in a check's output is something in the design that is not covered or not confirmed yet. It never fails the check.

Long output is cut with `...`. Ids and commit hashes differ in your copy.

## Find a fault before there is code

This example teaches how the design check reports a broken rule. The todo example describes items that move through a lifecycle. Its crate has no code yet, so the check reads only the design.

Start in your clone of this repository. Copy the example out of it, and make the copy a repository of its own:

```sh
cp -R examples/todo ../todo
cd ../todo
git init -b main
git add .
git commit -m "Add the todo example"
```

The design passes:

```console
$ fairbanks check design
design: passed
Read 4 .fair files.
0 errors, 0 warnings and 0 gaps. A warning fails this check, as it fails the CI's, and a gap fails nothing.
```

An item moves between five states:

```mermaid
stateDiagram-v2
    [*] --> open
    open --> active: start
    active --> blocked: block
    blocked --> active: unblock
    active --> done: finish
    done --> active: reopen, at most 3 times
    open --> dropped: drop
    active --> dropped: drop
    blocked --> dropped: drop
```

These lines of `design/items.fair` hold the limit on reopening. `may_reopen` guards the step from `done` to `active`. The two rules say what must hold after any step:

```fair
pub const max_reopens: int = 3
...
fn may_reopen = reopens < max_reopens
...
  done on reopen
    | may_reopen → active do count_reopen
    | else → stay
...
  rule r_reopens_bounded must then reopens ≤ max_reopens
  rule r_reopen_limit must when item_event.reopen ∧ state = done ∧ reopens = max_reopens then (
    state' = done
  )
```

Read `| may_reopen → active do count_reopen` as: if the guard holds, go to `active` and count the reopening. Otherwise the item stays `done`. A name with a `'` is the value after the step. The [language guide](../plugin/skills/fair-compact/LANGUAGE.md) explains the rest of the notation.

Now make a common mistake. Change `<` to `≤` in the guard:

```diff
-fn may_reopen = reopens < max_reopens
+fn may_reopen = reopens ≤ max_reopens
```

Check again. The command exits 1 and reports both rules:

```console
$ fairbanks check design
design: failed
error[steps.breaks] items.fair:42 item_lifecycle.r_reopens_bounded: step item_state.done on item_event.reopen → item_state.active (case 1) of item_lifecycle breaks item_lifecycle.r_reopens_bounded when item.state = item_state.done, item.reopens = 3, ... item.reopens' = 4
error[steps.breaks] items.fair:43 item_lifecycle.r_reopen_limit: step item_state.done on item_event.reopen → item_state.active (case 1) of item_lifecycle breaks item_lifecycle.r_reopen_limit when item.state = item_state.done, item.reopens = 3, ... item.state' = item_state.active
Read 4 .fair files.
2 errors, 0 warnings and 0 gaps. A warning fails this check, as it fails the CI's, and a gap fails nothing.
```

Read the first error from left to right:

- `items.fair:42` is the line of the rule that breaks.
- `item_state.done on item_event.reopen → item_state.active (case 1)` is the step that breaks it, here through the first case of `done on reopen`.
- `item.reopens = 3` is the count before the step, and `item.reopens' = 4` is the count after it.

A done item that was reopened three times is reopened a fourth time. The second error is the same step seen from the other rule: at the limit, the item must stay `done`.

Undo the change, and the check passes again:

```sh
git restore design
fairbanks check design
```

## Write a page from a design

This example teaches how to declare a documentation page and what a job does with it. The project is a crate named `queue`, which holds at most three names.

Make an empty folder with these four files. `Cargo.toml`:

```toml
[package]
name = "queue"
version = "0.1.0"
edition = "2024"
```

`.gitignore`:

```text
/target
/.fairbanks
```

`design/queue.fair` says what the queue does:

```fair
# fair
pub const capacity: int = 3
pub record queue { waiting: list[text] } where length(waiting) ≤ capacity
pub fn has_room(q: queue) = length(q.waiting) < capacity
pub fn joined(q: queue, name: text) → queue
  | @q, @name when has_room(q) → queue { waiting = q.waiting ++ [name] }
  | @q, _ → q
  rule nobody_is_lost must then ∀ w ∈ q.waiting · w ∈ result.waiting
```

`design/project.fair` says what to make from it. `deliver.code` asks for a Rust crate, and `deliver.check test` names a command that tests it. The `deliver.page` block is the subject of this example:

```fair
# fair 1.0
via deliver.code { path = "..", lang = rust }
deliver.check test { program = "cargo", args = ["test"] }
deliver.page queue_guide {
  path = "../docs/queue.md",
  about = "Somebody who puts names in the queue from Rust.",
  covers = { capacity, queue, has_room, joined }
}
```

- `path` is the file to write, from the design folder.
- `about` names the reader. The writer of the page gets this text.
- `covers` lists the parts of the design that the page documents.

All other fields have defaults. By default a page is a guide, and it must document everything it covers. See [Documentation page fields](usage.md#documentation-page-fields).

`fmt` puts the files in their stored form and gives each node a lasting id. Run it, commit, and check:

```console
$ fairbanks design fmt design
read 2 .fair files, 1 files written
$ git init -q -b main
$ git add .
$ git commit -q -m "Design the queue and its guide"
$ fairbanks check design
design: passed
gap[verify.unverified_crate] project.fair:2: the crate ``: 10 statements, none held: no `deliver.verify` covers the crate, ...
Read 2 .fair files.
0 errors, 0 warnings and 1 gaps. A warning fails this check, as it fails the CI's, and a gap fails nothing.
```

The gap says that the design asks for no separate check of the crate with `deliver.verify`. This example leaves it.

Create a worktree on a feature branch:

```sh
git worktree add --no-track -b queue-guide ../queue-guide main
```

Open Claude Code in `../queue-guide` and run:

```text
/fairbanks:work-subagents
```

The job writes the crate and the page. [Answer any question it asks](integration.md#answer-what-the-driver-brings-back), and wait until the session reports `SETTLED`. Then look at the commits in `../queue-guide`.

In the run shown here, an earlier change had already written the crate, so this commit adds only the page. The other files are the job's own records:

```console
$ git show --stat --format=%s HEAD
Carry design change c3

...
 docs/queue.md                                      | 36 ++++++++++++++++++++
 6 files changed, 113 insertions(+), 6 deletions(-)
```

The page opens like this. An agent writes the words, so yours differ:

```markdown
# Put names in a queue

The `queue` crate keeps a short waiting line of names. You create a queue, add names to the back, and check whether another one fits.

## How many names fit

A queue has room for 3 names. The crate exports this limit as the constant `CAPACITY`.
```

The job also ties each covered part of the design to the heading it stands under, such as `capacity` to "How many names fit". If you change `capacity` and commit, the next change plans the code and this page again. To see why a line is there, ask for the commit behind it, in the same folder:

```console
$ fairbanks why docs/queue.md:7
docs/queue.md:7 `A queue has room for 3 names. The crate exports this limit as the constant `CAPACITY`.` comes from code:e274d Carry design change c3.
...
```

## Give an existing crate a design

This example teaches how to draft a design from code you already have, and how to notice when that code changes. No agent runs. For the meaning of each setting and the choices at each step, see [Adopt an existing crate](integration.md#adopt-an-existing-crate).

Make an empty folder with these three files. `Cargo.toml`:

```toml
[package]
name = "jobs"
version = "0.1.0"
edition = "2024"
```

`.gitignore`:

```text
/target
/.fairbanks
```

`src/lib.rs`:

```rust
//! A queue that holds at most `CAPACITY` jobs.

/// The most jobs a queue holds.
pub const CAPACITY: usize = 8;

/// Why a job was not taken.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// The queue holds `CAPACITY` jobs.
    Full,
}

/// Jobs in the order they came.
#[derive(Debug, Default)]
pub struct Queue {
    jobs: Vec<String>,
}

impl Queue {
    /// Adds a job at the end.
    pub fn push(&mut self, job: String) -> Result<(), Refused> {
        if self.jobs.len() == CAPACITY {
            return Err(Refused::Full);
        }
        self.jobs.push(job);
        Ok(())
    }

    /// How many jobs wait.
    pub fn len(&self) -> usize {
        self.jobs.len()
    }
}
```

Commit the crate, because the design check needs a repository with a commit. Then let `lift` read the code and write a first design:

```console
$ git init -q -b main
$ git add .
$ git commit -q -m "Add the queue"
$ fairbanks lift design crate .
fairbanks lift: 4 files written
```

The design file has the name of the crate. `design/jobs/jobs.fair` holds the public items, and each one is tied to its code:

```fair
# fair
use std.world
via deliver.code { path = "..", ties_only = true }
pub const capacity: int = 8
pub enum refused = full
pub record queue { etc }
  via world.below
pub effect queue_push(this: queue, job: text) → outside.std.result[none, refused] writes this
pub fn queue_len(this: queue) → int
```

`etc` stands for the private field, which `lift` leaves out. The mark `via world.below` says that the code holds more than the record states. So the draft passes the check as it is:

```console
$ fairbanks check design
design: passed
gap[ties.unconfirmed] meta/ties.tsv: 5 ties never confirmed, so a change of the code there goes unsaid: `design confirm` records one
Read 2 .fair files.
0 errors, 0 warnings and 1 gaps. A warning fails this check, as it fails the CI's, and a gap fails nothing.
```

Now state what the draft leaves out, in `design/jobs/jobs.fair`:

1. In the `via deliver.code` line, replace `ties_only = true` with `adopted = true, lang = rust`. Each item of the crate then needs a tie.
2. In `queue`, replace `{ etc }` with the field and its limit: `{ jobs: list[text] } where length(jobs) ≤ capacity`.
3. Delete the line `via world.below`, because the record now states every field. Delete `use std.world` too, because nothing else uses it.
4. Say what `queue_len` returns: add `= length(this.jobs)` at the end of its line.

The file then reads:

```fair
# fair
via deliver.code { path = "..", adopted = true, lang = rust }
pub const capacity: int = 8
pub enum refused = full
pub record queue { jobs: list[text] } where length(jobs) ≤ capacity
pub effect queue_push(this: queue, job: text) → outside.std.result[none, refused] writes this
pub fn queue_len(this: queue) → int = length(this.jobs)
```

Compare each node with its code. `confirm` records that they agree, so that a later change of the code shows. Then check again. The order of the `confirmed` lines can differ:

```console
$ fairbanks design fmt design
read 2 .fair files, 1 files written
$ fairbanks design confirm design --all
confirmed jobs.queue_len src/lib.rs Queue::len
confirmed jobs.queue src/lib.rs Queue
confirmed jobs.refused src/lib.rs Refused
confirmed jobs.capacity src/lib.rs CAPACITY
confirmed jobs.queue_push src/lib.rs Queue::push
$ fairbanks check design
design: passed
gap[verify.unverified_crate] jobs/jobs.fair:2: the crate ``: 5 statements, none held: no `deliver.verify` covers the crate, ...
Read 2 .fair files.
0 errors, 0 warnings and 1 gaps. A warning fails this check, as it fails the CI's, and a gap fails nothing.
$ git add design
$ git commit -q -m "Give the queue a design"
```

Now change the code. In `src/lib.rs`, raise `CAPACITY` from 8 to 32. `stale` names the node to look at:

```console
$ fairbanks design stale design
jobs.capacity: 0 rules rest on it
  changed src/lib.rs:4 CAPACITY
1 node to look at again; 5 ties confirmed, 0 never confirmed, 0 gone
```

No rule of this design uses the value, hence `0 rules rest on it`. `check design` reports the same place as a gap and still passes. A check that passes does not mean the design still matches the code, so run `stale` after you change code.

The new limit is intended, so put it in the design. `set` writes the value, and `confirm` records that you compared the two:

```sh
fairbanks design set design jobs.capacity 32
fairbanks design confirm design jobs.capacity
```

Nothing is left to look at:

```console
$ fairbanks design stale design
0 nodes to look at again; 5 ties confirmed, 0 never confirmed, 0 gone
```

Commit the code and the design together.

## Carry the todo example to tested code

This example teaches what a job gives you: a crate, its tests and the reason for each line. It starts from the todo repository you made in [the first example](#find-a-fault-before-there-is-code), with the design as it was committed.

Create a worktree on a feature branch, from the `todo` folder:

```sh
git worktree add --no-track -b carry-todo ../todo-carry main
```

Open Claude Code in `../todo-carry` and run:

```text
/fairbanks:work-subagents
```

[Answer any question the job asks](integration.md#answer-what-the-driver-brings-back), and wait until the session reports `SETTLED`. Run the commands below in `../todo-carry`.

> [!NOTE]
> The project also declares a check named `stubs`, which builds a skeleton of the crate: the same functions with empty bodies. If the job reports that `stubs` fails on unused functions, delete the line that starts with `#![deny(dead_code` from the skeleton file it names, and commit that in `../todo-carry`.

The first change holds the crate. Run `git log --oneline` to find the commit `Carry design change c1`, and pass its hash to `git show`. In the run shown here it was `HEAD~2`:

```console
$ git show --stat --format=%s HEAD~2
Carry design change c1

...
 src/lib.rs                                         | 353 ++++++++++++++++++++-
 verify/item_lifecycle.cfg                          |   3 +
 verify/item_lifecycle.tla                          | 189 +++++++++++
 verify/obligations.jsonl                           |  32 ++
 verify/vectors.jsonl                               |   3 +
 11 files changed, 961 insertions(+), 1 deletion(-)
```

`src/lib.rs` holds the types, the lifecycle and the unit tests. The files in `verify/` hold the lifecycle in a form that other tools can check. The guard from the first example is now Rust:

```rust
fn may_reopen(item: &Item) -> bool {
    item.reopens < MAX_REOPENS
}
```

Agents write the crate, so yours can have other names, files and tests. Run the check named `test`, which `design/project.fair` declares as `cargo test`:

```console
$ fairbanks check test
test: passed
running 5 tests
test tests::a_full_list_refuses_another_item ... ok
test tests::blocker_lasts_only_while_blocked ... ok
test tests::next_item_takes_the_highest_priority_then_the_lowest_id ... ok
test tests::reopening_stops_at_the_limit ... ok
test tests::dropping_a_blocked_item_clears_its_blocker_and_is_final ... ok

test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
...
```

Ask where a line came from:

```console
$ fairbanks why src/lib.rs:1
src/lib.rs:1 `//! A small in-memory todo list.` comes from code:2ceaf Carry design change c1.
...
- dqc0522h/bodies (carry): Implemented src/lib.rs with five unit tests and their ties. `test` passes with all 5; Cargo.toml already matched its copy.
...
The host landed it, and its cause is: start.
...
```

Go the other way, from a rule of the design to its test:

```console
$ fairbanks design trace design item_lifecycle.r_reopens_bounded
rule item_lifecycle.r_reopens_bounded 9hdzk98a items.fair:42
ok design item_lifecycle.r_reopens_bounded: rule r_reopens_bounded must then reopens ≤ max_reopens, by check: the step check decides it
ok ids item_lifecycle.r_reopens_bounded: it has a row in meta/ids.tsv
ok ties item_lifecycle.r_reopens_bounded: line 308: tests dqc0522h:src/lib.rs tests::reopening_stops_at_the_limit
break code item_lifecycle.r_reopens_bounded: no code carries it
```

The lines say that the design check proves the rule, that it has an id, that a test is tied to it, and that no code is. `break` marks a missing link. Here that is expected, because a rule has a test and no code of its own.

`fairbanks attention` lists the findings, which are the points the job left open. Here it lists six of one kind, one for each event:

```console
$ fairbanks attention
Open findings:
- ... note[flows.unbrought] items.fair:25 `item_lifecycle`: nothing brings `item_event.block`: no flow from the outside, send or timer raises it, and it carries no `via observed`
...
```

The design does not say who sends the events, because a caller of the crate does. You do not need to act on these findings.

To carry a change of the design and then finish the job, follow steps 4 and 5 of the [example's own README](../examples/todo/README.md). Use `../todo` and `../todo-carry` in place of the folders it names.
