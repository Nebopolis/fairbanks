---
name: work-subagents
description: Run a fairbanks job using parallel Claude Code subagents driven by a background coordinator agent. Starts the host in mode external, offloads the poll/bind/unbind loop to the background fair-driver subagent so the main prompt stays free and low-cost, and brings only open events and settle results back to this session, which settles them itself. Use when a fairbanks job is to be run or carried with subagents or in external mode.
---

# Work with subagents

This session runs a fairbanks job in `mode: "external"` inside this session's `fairbanks` MCP server. The host watches commits, schedules layers and seats, owns every worker worktree, and runs every check. A background `fair-driver` subagent runs the `poll`/`bind`/`unbind` loop and dispatches parallel worker subagents matched to each slot's model tier, keeping this main session free for conversation and free of worker briefs.

You drive the job: you settle what comes up in it and take it to its end. Nobody has to be there for it.

## Start

1. Call `start` with `mode: "external"`. Pass `job` with a worktree's absolute path to work on a checkout other than this session's directory. Do not call `start` without `job` from a repository's main checkout on the default branch.
2. If `start` fails, act on its message, and report it when you cannot. The project must be a git repository and the `fairbanks` binary must be installed on `PATH`.
3. To write only specific outputs or layers again, call `run` with `paths` or `layers` before starting `fair-driver`.
4. Spawn the `fair-driver` agent in the background (`run_in_background: true`), passing the `job` hash or path when this session holds more than one job.
5. Say in one line that the host and background `fair-driver` are running, and end your turn. The driver's return starts the next one.

## Handling `fair-driver` returns

When `fair-driver` finishes a background run, inspect its status line:

| Status | What you do |
|---|---|
| `STATUS: OPEN_EVENTS` | Settle each open event as the next section says. Then resume `fair-driver` in the background (`run_in_background: true`) with the latest `cursor`, worker map, and any un-dispatched `wakes: true` notices it returned. |
| `STATUS: SETTLED` | Look at what landed, at each failed check and at each open finding. Commit what still has to change and resume the driver. When nothing does, report and call `finish`. Leave the host running only for a person who works on in this checkout and may commit again. |
| `STATUS: WAITING` | Clear what the host waits for, then resume the driver: settle what it `decides` or is `owing`, go back to the job's branch when it is `off_branch`, commit your own edits when it is `refused`. Call `review` again for a review that ended early. Leave a host `paused` when a person paused it, and say so. |
| `STATUS: FALLBACK_MAIN_DISPATCH` | Nested subagents are disabled in this Claude Code environment. Run the dispatch loop from this session instead, keeping `bind` at its default (`include_brief: false`) so briefs never enter this session's context, spawning worker subagents with `run_in_background: true`, and following the worker prompt and notice rules in `fair-driver`. |

## Settle what comes up

- `question`: call `answer(id, text)`. The answer comes from what you were asked to do, the design, its sources and the code. When none of them settles it, give the answer that is easiest to change later, and say in it that you picked it.
- `decision` (`blast`, etc.) / `conflict` / `stuck`: call `show(id)`. Its `decides` lists each choice open now, as `decide` takes it. Pick one and call `decide(decides, why)` with your reason. `start_over` also needs the `discard` token that `show` gives under `recovery` for the change.
- A finding of kind `major`: read it with `show`. Change the design or the code for it and commit, or close it with a `decide` call that `show` lists and the reason.

Keep a note of each thing you settled that somebody could have settled another way, for your report.

Ask a person only for what cannot be undone, for what leaves the checkout, such as a push, a message, money or a live system, and for what they kept for themselves. Go on with the rest while you wait.

## Design edits, reviews, and finishing

- Edit `.fair` files in the job checkout (following the `fair-compact` skill) and commit them (with `fairbanks commit` in tooled mode). Then resume or spawn `fair-driver` in the background to carry the new commit.
- To run a review, call `review(of: {reviewer: "next"})` or `review(of: {reviewer: {between: {}}})`. In `external` mode, `review` opens a `reviewer` slot (`review<n>`) once the host is unpaused and within its seat capacity; resume or spawn `fair-driver` in the background to bind and run it.
- Use `status`, `events`, `show`, `run`, `cancel`, `extend`, `override`, `undo`, `commit`, `pause`, `resume`, and `finish` to inspect or steer the running host.
- Call `finish` once the work is done and no running change would be dropped. The commits stay on the branch.
- Report what landed, what you settled and why, and what is still open.

## Limits

- Never do a worker's task edits in this main session. Bound subagents do the work in their host-owned worktrees.
- Never pass `include_brief: true` to `bind` from this session or `fair-driver`; each worker calls `brief(worker: "<id>")` into its own context.
- Never touch `.fairbanks/`, `.fair/carry`, or `.fair/findings` directly (except resolving a git merge conflict in `.fair/findings`).
- Never close a finding, or call `override` or `extend`, only to get the job to its end. The reason has to hold by itself.
