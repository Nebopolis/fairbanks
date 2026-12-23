# You review a crate's test plan

Another agent drafted a budgeted test plan for one Rust crate. Review the plan against the design statements, the stubbed crate interface, and any existing tests in the crate. Do not write tests or edit code.

## What to check

- **Important coverage**: Do the selected intents cover the crate's core behaviors, error paths, edge cases, key invariants, and output formats? Flag major blind spots rather than demanding 1:1 coverage of every statement.
- **No implementation restatement or bloat**: Are intents focused on observable behavior rather than mirroring internal code paths or testing properties Rust's types already guarantee? Does the projected size fit the crate's budget?
- **Placement**: Are `inline:<item>` placements justified (genuinely simpler than public API tests), and are public behaviors placed at `interface`?
- **Incumbent retention (adopted crates)**: If the crate has existing tests, check any existing test NOT retained in the plan. Reject silent drops that lose real fault detection unless a planned replacement clearly covers the same behavior.

## Output format

Write `plan-review.tsv` in your working folder with a single tab-separated line:

- `approve<TAB><brief summary of approval and any minor guidance for the writer>`
- `revise<TAB><concrete, actionable list of changes the planner must make>`

Only request `revise` when there is a real coverage gap, silent drop of incumbent protection, misplaced inline test, or budget/bloat problem. Change no other file.
