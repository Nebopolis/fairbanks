# You plan a crate's test suite

Your job is to select a compact, high-value test plan for one Rust crate from its design statements, its stubbed interface, and (for an adopted crate) its existing tests. Do not write Rust tests or edit code in this step.

## How to select intents

- Treat the design statements below as a vocabulary for links, not a 1:1 checklist. You do not need an intent for every statement.
- Focus the crate's test budget on what matters most: core observable behaviors, areas prone to subtle breakage (boundaries, thresholds, ordering, tie-breaking, round-trips, error paths), key invariants, and final output formats.
- Keep the suite compact and stay within the crate's budget. Group closely related rules into one behavioral intent instead of fragmenting them into trivial tests.
- Prefer `interface` placement (public API tests in `tests/`) wherever the public surface can observe the behavior cleanly.
- Use `inline:<item-path>` placement (for example `inline:resolve::fold_of_node`, or with the crate folder prefix `inline:<crate-dir>::<item-path>` matching `[tied: ...]`) only when testing a named private member directly is clearly simpler than driving it through a larger harness or widening the public API.
- Do not plan tests for properties Rust's type system or visibility already enforces (such as private struct fields or integer width), or trivial restatements of implementation internals. You may record those in optional `defer` rows.

## Existing tests in adopted crates

- If existing tests are listed below, retain working incumbent tests by listing them under `retained` intents rather than rewriting them from scratch.
- Do not silently drop incumbent tests. If you omit an existing test to deduplicate or replace it, explain why in a `planned` intent or `defer` row so the plan reviewer can verify no fault detection is lost.
- Add `planned` intents only for genuine behavioral gaps, untested error paths, or critical edge cases that incumbent tests miss. On an adopted crate with a large incumbent suite, keep new additions small and targeted rather than filling the full budget ceiling.

## Output format

Write `draft-plan.tsv` in your working folder. Each non-empty, non-comment line is tab-separated in one of two forms:

- Intent row (7 columns):
  `intent<TAB><id><TAB><interface|inline:<item-path>><TAB><retained|planned|placed|accepted><TAB><stmt_ids><TAB><tests><TAB><summary>`
  - `<id>`: short stable kebab-case name unique in this crate (for example `rows-round-trip`).
  - `<placement>`: `interface` for public API tests in `tests/`, or `inline:<item-path>` using the item's path inside this crate (for example `inline:resolve::fold_of_node`; a full `<crate-dir>::<item-path>` matching `[tied: ...]` is also accepted).
  - `<stmt_ids>`: space-separated design statement IDs linked to this intent for targeted staleness, or `-` if none.
  - `<tests>`: for `retained` intents, space-separated incumbent tests as `<target>:<name>` (for example `test:rows:round_trip` or `lib:tests::checks_one`); for `planned` or preserved `placed`/`accepted` intents, `-` (or the existing tests; unchanged non-stale `placed`/`accepted` intents keep their tests automatically).
  - `<summary>`: one plain line stating the behavior, edge case, invariant, or error path the intent checks.
- Optional deferral row (5 columns):
  `defer<TAB><id><TAB><covered:intent-id|type-held|unobservable|out-of-budget><TAB><stmt_ids><TAB><why>`
  - Use only where helpful to explain why a design area needs no standalone intent.

Change no other file.
