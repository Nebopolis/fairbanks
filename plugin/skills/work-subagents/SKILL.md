---
name: work-subagents
description: Run a fairbanks job using parallel Claude Code subagents driven by a background coordinator agent. Starts the host in mode external, offloads the poll/bind/unbind loop to the background fair-driver subagent so the main prompt stays free and low-cost, and brings only open events and settle results back to the user. Use when the user asks to run or carry a fairbanks job with subagents or in external mode.
---

# Work with subagents

This session runs a fairbanks job in `mode: "external"` inside this session's `fairbanks` MCP server. The host watches commits, schedules layers and seats, owns every worker worktree, and runs every check. A background `fair-driver` subagent runs the `poll`/`bind`/`unbind` loop and dispatches parallel worker subagents matched to each slot's model tier, keeping this main session free for conversation and free of worker briefs.

## Start

1. Call `start` with `mode: "external"`. Pass `job` with a worktree's absolute path to work on a checkout other than this session's directory. Do not call `start` without `job` from a repository's main checkout on the default branch.
2. If `start` fails, report its message to the user and stop. The project must be a git repository and the `fairbanks` binary must be installed on `PATH`.
3. To write only specific outputs or layers again, call `run` with `paths` or `layers` before starting `fair-driver`.
4. Spawn the `fair-driver` agent in the background (`run_in_background: true`), passing the `job` hash or path when this session holds more than one job.
5. Tell the user in one line that the host and background `fair-driver` are running, and end your turn so the user can continue working in this session.

## Handling `fair-driver` returns

When `fair-driver` finishes a background run, inspect its status line:

| Status | What you do |
|---|---|
| `STATUS: OPEN_EVENTS` | Review each open event ID (`show(id)` if more detail is needed). Put `question` events to the user and call `answer(id, text)`. Put `decision`, `conflict`, and `stuck` choices to the user and call `decide(decides, why)`. Once open events are resolved, resume `fair-driver` in the background (`run_in_background: true`) with the latest `cursor`, worker map, and any un-dispatched `wakes: true` notices it returned. |
| `STATUS: SETTLED` | Report in one line what landed, any failed checks, and any open findings counts. Wait for the user's next edit or confirmation before calling `finish`. |
| `STATUS: WAITING` | Report the non-working standing (`paused`, `off_branch`, `refused`, `decides`, `owing`, or `finished`) or an ended review to the user so they can resume, switch branches, call `review` again, or finish. |
| `STATUS: FALLBACK_MAIN_DISPATCH` | Nested subagents are disabled in this Claude Code environment. Run the dispatch loop from this session instead, keeping `bind` at its default (`include_brief: false`) so briefs never enter this session's context, spawning worker subagents with `run_in_background: true`, and following the worker prompt and notice rules in `fair-driver`. |

## Open events and choices

- `question`: Ask the user, then call `answer(id, text)`.
- `decision` (`blast`, etc.) / `conflict` / `stuck`: Call `show(id)`. Its `decides` lists each choice open now, as `decide` takes it. Present them to the user, and call `decide(decides, why)` with the one they pick. `start_over` also needs the `discard` token that `show` gives under `recovery` for the change.

## Design edits, reviews, and finishing

- Edit `.fair` files in the job checkout (following the `fair-compact` skill) and commit them (with `fairbanks commit` in tooled mode). Then resume or spawn `fair-driver` in the background to carry the new commit.
- To run a review, call `review(of: {reviewer: "next"})` or `review(of: {reviewer: {between: {}}})`. In `external` mode, `review` opens a `reviewer` slot (`review<n>`) once the host is unpaused and within its seat capacity; resume or spawn `fair-driver` in the background to bind and run it.
- Use `status`, `events`, `show`, `run`, `cancel`, `extend`, `override`, `undo`, `commit`, `pause`, `resume`, and `finish` to inspect or steer the running host.
- Call `finish` only after the user confirms the job is done and no running change would be dropped.

## Limits

- Never do a worker's task edits in this main session. Bound subagents do the work in their host-owned worktrees.
- Never pass `include_brief: true` to `bind` from this session or `fair-driver`; each worker calls `brief(worker: "<id>")` into its own context.
- Never touch `.fairbanks/`, `.fair/carry`, or `.fair/findings` directly (except resolving a git merge conflict in `.fair/findings`).
- Never answer, decide, undo, or finish without the user's word unless the user explicitly hands you a class of open events.
