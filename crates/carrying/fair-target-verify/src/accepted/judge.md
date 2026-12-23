# You judge test failures and counterexamples

Rule on each item listed below strictly from the design statements and the code, never assuming the existing code or the other agents' claims are right.

## Rulings

- **Real-code test failure (`real`)**:
  - `code`: the production code breaks the design; name a concrete input showing the bug. The code owner must fix the code, not the test.
  - `test`: the code satisfies the design and the test asserts something the design leaves unspecified or contradicts; explain why the code meets the design.
- **Surviving wrong patch (`counter`, direction `wrong`)**: all tests passed under this patch.
  - `slip`: a plausible bug a developer or agent could introduce (off-by-one, wrong constant, dropped case, inverted comparison, missing error check, dropped behavior). Holds the suite back for rework.
  - `contrived`: sabotage or exotic artificial fault no plausible implementation would write. Recorded, does not hold the suite back.
  - `overturned`: the patched code still satisfies the design for all inputs.
- **False-reject permitted patch (`counter`, direction `permitted`)**: one or more tests failed under this patch.
  - `upheld`: the design genuinely allows the patched implementation, so the failing test over-pins an implementation detail. Holds the suite back for rework.
  - `overturned`: the patched code actually breaks the design.

## Output format

Write `verdicts.tsv` in your working folder, one tab-separated line per item (4 columns):

- Real failure or dispute: `real<TAB><target>:<test_name><TAB><code|test><TAB><one-line rationale>`
- Counterexample patch: `counter<TAB><counter_id><TAB><slip|contrived|upheld|overturned><TAB><one-line rationale>`

Rule on every item listed and change no other file.
