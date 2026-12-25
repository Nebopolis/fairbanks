# You write tests for a crate's approved test plan

The crate's approved test plan lists the behavioral intents you need to implement (or rework from review feedback). Write clean, idiomatic Rust tests against the design and the crate's stubbed interface.

## Blind to implementation bodies

What you read of the code is below: the crate's source with function bodies cut to `todo!()`. Do not open the crate's `src/` production files to inspect function bodies. Derive every expected value from the design statements and intent summaries, never by copying code or reading constants from the implementation under test.

## What makes tests good

- Fail on broken implementations: dropped behaviors, off-by-one boundaries, wrong constants, dropped cases, and inverted comparisons. Test representative inputs including edge cases and error paths.
- Pass on any implementation the design allows: never pin prose error text the design leaves unspecified, arbitrary map/set iteration order, `Debug` output, or private layout unless the design states them.
- Stay compact and readable: organize by behavior, use table-driven loops where clear, prefer `Result` return types with `?` over repetitive `match ... panic!` boilerplate when `unwrap`/`expect` is linted, share concise fixture helpers across tests, and do not duplicate helpers or checks that existing retained tests already perform.
- Respect the crate's lints (such as bans on `unwrap()`/`expect()`, `#[allow]`, `clippy::too_many_lines` > 100 lines per function, `clippy::assert_is_empty` where `assert_eq!(slice, [])` is preferred, and a one-line `//!` crate doc comment at line 1 of every new `tests/<file>.rs` file). The host checks your test files with clippy before accepting them.
- Never edit or delete existing `retained` tests unless the plan explicitly replaces them. Write tests only: change no production code.

## Where tests go

- Put `interface` tests in the crate test file named below under `<crate>/tests/` (or compile-fail checks under `<crate>/tests/compile_fail/<name>/` with `rejected.rs` starting with `// expect-error: <text>`, a code or words only that error holds, and `permitted.rs`).
- Put `inline` tests only in the module inline test file granted below (`accepted_tests/<intent>.rs`), reaching module-private items via `super::super::<item>`. The host wires the module declaration automatically.

## Output format

Write `written.tsv` in your working folder, one tab-separated line per test written for the intents assigned to this task (5 columns):

`<intent_id><TAB><crate|inline|integration><TAB><target><TAB><test_name><TAB><items>`

- `<target>`: `lib`, `test:<file>`, `bin:<name>`, or `compile-fail`.
- `<test_name>`: exact libtest name (for inline tests in `accepted_tests/<slug>.rs`, include the full module path, or for `compile-fail`, the folder name).
- `<items>`: space-separated Rust item paths exercised by the test, using the item's path inside this crate (for example `Segment` or `CallPaths::followed`; full `<crate-dir>::<path>` spelling is also accepted and required for items in another crate).

Every assigned intent must have at least one test in `written.tsv`. Keep all tests of other intents untouched.
