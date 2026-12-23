## Statements of cost

A statement of cost below, one whose id begins `std.cost.`, bounds how the work of its items grows with their input, not wall-clock time. Never plan a timed benchmark (`Instant`, `elapsed`, or a deadline).

- Plan a cost intent only when the item's work goes through a deterministic countable hook the test can supply (such as a fake `Files` reader, a callback, or a custom key type whose comparisons or clones the test counts).
- When a `std.cost.*` statement applies to concrete in-memory operations with no countable hook (or `std.cost.table`, which the code layer checks structurally), record it as `defer ... unobservable` (or `type-held`), not as a `planned` intent.
