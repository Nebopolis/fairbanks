# Getting started with fairbanks

In this tutorial you write an eight-line design of a queue of names, and a fairbanks job turns it into a tested Rust crate. Then you change one number in the design, and the job changes the code to match. A **job** is the work fairbanks does on one git branch, and to **carry** a change is to write it into the code.

## Before you start

You need four things:

- the `fairbanks` binary on your `PATH`
- git, with your name and email address set
- Rust 1.85 or later, with `cargo`
- Claude Code, with the fairbanks plugin

The [README](../README.md#install) shows how to install the binary and the plugin. The job runs Claude Code subagents, which count against your Claude usage. On this small project, each of the two changes below took under three minutes.

You take these steps:

1. Write a design.
2. Commit it and check it.
3. Make a worktree on a feature branch.
4. Start a job there and watch it settle.
5. Read what landed.
6. Change the design and let the job carry the change.
7. Finish the job and merge the branch.

## Write a design

Make an empty Rust project with a folder for the design:

```sh
mkdir first
cd first
git init -q -b main
mkdir design src
touch src/lib.rs
```

`src/lib.rs` stays empty. Cargo needs the file to exist, and the job fills it.

Now create four files. The first is `Cargo.toml`, which makes the folder a crate named `queue`:

```toml
[package]
name = "queue"
version = "0.1.0"
edition = "2024"
```

The second is `.gitignore`. It keeps cargo's build output and the job's own state out of git:

```text
/target
/.fairbanks
```

The third is `design/project.fair`. It says what the design turns into:

```fair
# fair 1.0
via deliver.code { path = "..", lang = rust }
deliver.check test { program = "cargo", args = ["test"] }
```

- `via deliver.code` asks for Rust code. The path starts from the `design` folder, so `..` is the crate you just made.
- `deliver.check` declares a check named `test`, which runs `cargo test`. The job runs it on the code it writes.

The fourth is `design/queue.fair`, the design itself:

```fair
# fair
pub const capacity: int = 8
pub record queue { waiting: list[text] } where length(waiting) ≤ capacity
pub fn has_room(q: queue) = length(q.waiting) < capacity
pub fn joined(q: queue, name: text) → queue
  | @q, @name when has_room(q) → queue { waiting = q.waiting ++ [name] }
  | @q, _ → q
  rule nobody_is_lost must then ∀ w ∈ q.waiting · w ∈ result.waiting
```

Copy the symbols as they stand. This is what each part says:

- The first line marks a `.fair` file. `# fair` and `# fair 1.0` both do.
- `pub const` names a value. The `pub` makes it part of the crate's public interface.
- `pub record` is a type with fields. The `where` part is a condition that every queue meets: it holds at most `capacity` names.
- `pub fn` is a function. `has_room` says whether one more name fits.
- `joined` has two cases, one on each line that starts with `|`. The inputs stand before the `→` and the result after it. The first case that fits applies.
  - `@q` and `@name` give the two inputs a name in that case.
  - The guard `when has_room(q)` limits the first case to a queue with room. There the name goes to the end of the list, because `++` joins two lists.
  - In the second case the queue comes back unchanged. The `_` stands for a name that the case does not use.
- `rule` is a statement about the function. `must` makes it binding, and `then` says that it speaks of the `result`. Read `∀ w ∈ q.waiting ·` as "for every `w` in `q.waiting`". So each name that waited before still waits afterwards.

The design does not say how to write the Rust code. The job decides that.

## Commit and check the design

Format the design, then commit everything:

```console
$ fairbanks design fmt design
read 2 .fair files, 1 files written
$ git add -A
$ git commit -q -m "Design the queue"
```

The file that `fmt` writes is a table in `design/meta`. It gives each part of the design a fixed id, which links that part to its code.

Now check the design. `fairbanks check` takes the name of a check. The check named `design` is built in, and it needs at least one commit in the repository. That is why you commit first.

```console
$ fairbanks check design
design: passed
gap[verify.unverified_crate] project.fair:2: the crate ``: 10 statements, none held: no `deliver.verify` covers the crate, ...
Read 2 .fair files.
0 errors, 0 warnings and 1 gaps. A warning fails this check, as it fails the CI's, and a gap fails nothing.
```

The checker found no input for which `joined` returns too long a queue or loses a name. A **gap** is something the design leaves unchecked, and it never fails the check. This one says that the project asks for no verification suite, a separate set of checks on the code. The tutorial does not need one. The name between the backticks is empty because the crate belongs to the top folder of the design, which has no name.

### Break it on purpose

Take the guard out of the first case of `joined` in `design/queue.fair`, so that the line reads:

```fair
  | @q, @name → queue { waiting = q.waiting ++ [name] }
```

Check the design again. You need no commit, because the check reads the files as they stand.

```console
$ fairbanks check design
design: failed
error[types.refinement] queue.fair:6: queue { queue.waiting = ["", "", "", "", "", "", "", "", ""] } where joined.name = "" breaks the refinement queue states, which every queue asks
warning[matches.shadowed] queue.fair:7: no value reaches this case: the cases above it take every value it takes
...
1 errors, 1 warnings and 1 gaps. A warning fails this check, as it fails the CI's, and a gap fails nothing.
```

The error names line 6 and a queue that breaks the condition. A full queue took one more name, so the result holds nine, and `capacity` is 8. The names are empty because their text does not matter here. The warning says that nothing reaches the second case any more.

The checker found this mistake before any code existed. Put the guard back:

```sh
git restore design/queue.fair
```

Run `fairbanks check design` once more. It passes again.

### How a check ends

| End | Exit code | Meaning |
|---|---|---|
| `passed` | 0 | The check holds. A gap may remain. |
| `failed` | 1 | The design check found an error or a warning, the command of a declared check failed, or a check that runs `cargo` names a `Cargo.toml` that your project does not hold. |
| what happened | 2 | The check neither passed nor failed. It says what happened, for example `ran out of time and was killed`. |

## Make a worktree on a feature branch

A job commits to the branch it runs on, so give it a branch and a folder of its own:

```console
$ git worktree add --no-track -b first-carry ../first-queue main
Preparing worktree (new branch 'first-carry')
HEAD is now at cc12955 Design the queue
```

Your commits have other ids than the ones on this page. The folder `first` stays on `main`, and the job works in `first-queue`. Do not start a job on `main` itself: fairbanks would switch that folder to another branch, `fair/scratch`.

## Start a job

Open Claude Code in the worktree:

```sh
cd ../first-queue
claude
```

Claude Code may ask whether you trust the folder, and later for permission to use the fairbanks tools. Allow both. Then type this command in the session:

```text
/fairbanks:work-subagents
```

The command starts a **host**, the process that watches your branch for commits and plans the work each one needs. It also starts an agent named `fair-driver` in the background, which gives each task to a subagent, its **worker**.

Claude Code says in one line that the host and the driver run. You can go on using the conversation. Each worker has a worktree of its own below `.fairbanks`. Your files change only when finished work **lands**, which means that the host commits it to your branch.

For this project the host runs four **layers**, the steps from the design to the code:

| Layer | What it does here |
|---|---|
| `module_map` | Decides which file holds each part of the design. |
| `skeleton` | Writes the types and the function signatures, with stub bodies. |
| `bodies` | Writes the function bodies and the tests. |
| `comments` | Writes the documentation comments, with an example. |

This command starts the host in `external` mode, in which the driver hands out the work. A host also has the modes `background` and `in_session`, which you do not need here. [Host modes](api.md#host-modes) compares them.

## Watch the job settle

A job has **settled** when all its work has landed. You need not watch it. The driver returns to your session when the job settles or needs a decision, with one of these statuses:

| Status | What happens |
|---|---|
| `SETTLED` | Claude Code names what landed, with any failed check and the number of open findings. A **finding** is a problem that a worker or a check reports. |
| `OPEN_EVENTS` | Claude Code answers the question, or picks an option and gives its reason. The job then goes on. Tell it when you want another answer, or when you want to decide such things yourself. |
| `WAITING` | Claude Code clears the reason, or names it when only you can. The job may be paused, for example, or your worktree may be on another branch. |
| `FALLBACK_MAIN_DISPATCH` | The driver cannot start subagents, so your session hands out the work itself. |

A project as small as this one can settle without a question. In a larger job one of these may come up:

| Decision | What happened | The choices |
|---|---|---|
| `conflict` | Finished work meets your own edit of the same files. | Build it again on top of your edit, or set it aside. The host plans work that is set aside again. |
| `stuck` | A task cannot finish. | Try again and keep the worker's edits, start over without them, or drop the whole change. You may also be offered to land the finished part, or to reverse your edit. |
| `uncarried` | A worker found that your edit cannot be met. | Let the worker go on without the part that cannot be met, or reverse the edit. |
| `blast` | Your edit of the code changed the design, and more work follows from that. | Continue, or reverse the edit. |
| `departs` | A file you edited still differs from the design. | Let the design follow the file, or reverse the edit. |
| `unchanged` | A worker says that the code already fits a changed design. | Agree, or refuse and have the code carried again. |
| `outdated` | Code, pages or parts of the design changed after findings about them were reported. | Close those findings, or leave them open. The job does not wait. |
| `mismatch` | The code was seen to take a step that the design does not have, and a review says the design is wrong or cannot tell. | Edit the design, have it investigated again, or let it stand until the design changes there. |

To see whether a decision, a question or a finding waits on you, you can also ask from a shell. Open a second terminal in `first-queue`, and keep it for the next sections:

```console
$ fairbanks attention
Nothing waits on you.
```

## Read what landed

The rest of this page shows one real run. Agents write the code, so yours may differ in its wording and its tests.

In the second terminal, look at the log:

```console
$ git log --oneline
09e4bcb Carry design change c1
cc12955 Design the queue
```

The job made one commit. This is the main part of `src/lib.rs`, without the text at its top and the tests at its end:

```rust
/// The number of names at which a queue is full.
pub const CAPACITY: usize = 8;

/// Names waiting in line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Queue {
    /// The names, front first.
    ///
    /// Writing this field directly can exceed [`CAPACITY`].
    pub waiting: Vec<String>,
}

/// Whether another name can join `q`.
pub fn has_room(q: &Queue) -> bool {
    q.waiting.len() < CAPACITY
}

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

You can find each part of the design in it. The two cases of `joined` became one `if`, and the names follow Rust's own style.

### Run the tests

Run the check you declared in `project.fair`:

```console
$ fairbanks check test
test: passed
running 2 tests
test tests::a_full_queue_stays_as_it_is ... ok
test tests::a_name_joins_at_the_back_while_there_is_room ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
...
```

The first test covers the full queue, the case you broke earlier. The second adds a name and compares the whole list, so it also covers the rule `nobody_is_lost`. The text at the top of the file holds an example, which cargo runs as a third test. Its output is cut here.

### Ask why a line exists

`fairbanks why` takes a file and a line, and says where the line comes from. Line 1 is the start of the text at the top of the file:

```console
$ fairbanks why src/lib.rs:1
src/lib.rs:1 `//! A bounded waiting line of names.` comes from code:09e4b Carry design change c1.

- xdca5nxq/module_map (carry): Placed capacity, queue, has_room and joined in src/lib.rs; the crate is small enough for one module.
...
- xdca5nxq/bodies (carry): Implemented has_room and joined in src/lib.rs, added two tests, and staged carries and tests ties. test passed (2 tests).
...
```

Each entry is one layer's account of its work. `xdca5nxq` is the id of the `via deliver.code` line in your design. A **tie**, which the `bodies` entry mentions, links a part of the design to the code or the test that belongs to it.

The commit also holds the ties, in `design/meta`, and the job's records, in the folder `.fair`. The job keeps both up to date, so do not edit them by hand. Leave the folder `.fairbanks` alone too.

## Change the design

Now make the queue smaller. You can edit `design/queue.fair` by hand, or let `fairbanks design set` write the value. It takes the design folder, the name and the new value:

```console
$ fairbanks design set design capacity 3
wrote first-queue/design/queue.fair
...
```

The program prints full paths, which are cut here. It writes two files: the design, and the table of ids in `design/meta`. Check the design and commit them:

```console
$ fairbanks check design
design: passed
...
0 errors, 0 warnings and 2 gaps. A warning fails this check, as it fails the CI's, and a gap fails nothing.
$ git commit -q -am "Hold three names at most"
```

The second gap counts the ties that no person has confirmed. You can leave it.

The host still runs and reads your commit, but the driver ended when the job settled. Go back to Claude Code and run `/fairbanks:work-subagents` again. It starts a new driver for the same host. When the job has settled, look at the log and at the new commit:

```console
$ git log --oneline
89b36ba Carry design change c2
ddb1aac Hold three names at most
09e4bcb Carry design change c1
cc12955 Design the queue
$ git show --format=%s HEAD -- src/lib.rs
Carry design change c2

...
 /// The number of names at which a queue is full.
-pub const CAPACITY: usize = 8;
+pub const CAPACITY: usize = 3;
...
```

One line of the code changed. The tests use `CAPACITY` and not the number 8, so they needed no change, and `fairbanks check test` still passes.

### Edit the code instead

You can also edit `src/lib.rs`, commit that, and run `/fairbanks:work-subagents` again. The job completes what your edit leaves undone, runs your checks, and carries the meaning of the edit back into the design. Then it updates whatever else depends on that part of the design.

## Finish the job

The host of a settled job runs until you end the job. When you want no more changes, do that from the Claude Code session:

```text
Finish the job.
```

Claude Code calls the tool `finish`, which stops the host and removes the worktrees of the workers. Your commits stay on the branch.

Leave Claude Code. Then go back to `first` in the second terminal, merge the branch, and remove the worktree and the branch:

```console
$ cd ../first
$ git merge first-carry
Updating cc12955..89b36ba
Fast-forward
...
$ git worktree remove ../first-queue
$ git branch -d first-carry
Deleted branch first-carry (was 89b36ba).
```

In a shared repository, open a pull request from the branch instead, and finish the job once the pull request has merged.

`main` now holds the design, the code and the tests. For the next change, make a new worktree and start a new job.

## Where the design is kept

This project commits its design next to the code. A project can choose otherwise with the `mode` key in `design/meta/settings.toml`:

| Mode | Where the design lives | How you commit it |
|---|---|---|
| `native` (default) | On the same branch as the code | `git commit` |
| `tooled` | On a local design branch, while git ignores the design files on the code branch | `fairbanks commit` |

Use `native` unless the code's repository must not hold the design. [Project settings](usage.md#project-settings) lists the other keys.

## Where to go next

- [Using the fairbanks command](usage.md) covers every command, its exit codes and the settings.
- [The todo example](../examples/todo/README.md) carries a larger design, with a state machine and a verification suite.
- [The language reference](../plugin/skills/fair-compact/LANGUAGE.md) explains all of `.fair`.
- [Putting fairbanks into other tools](integration.md) covers CI, your own orchestrator, and [a crate you already have](integration.md#adopt-an-existing-crate).
- [How a change travels](architecture.md#how-a-change-travels) follows a commit through the host.
