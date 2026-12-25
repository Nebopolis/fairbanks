//! `design obligations --deliverable` as a person runs it: each statement of a code
//! deliverable's set with its class and what it names, and with `--fates` each statement with
//! its fate, and the totals by fate.

#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers fail loudly"
)]

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use fair_form::Whole;
use fair_os::{Disk, Processes, Run, Runner as _, Scratch, WholeFile as _};

/// The longest a run of the binary takes.
const BOUND: Duration = Duration::from_secs(120);

/// `negated`, which the oracle holds; `unbounded`, which does not lower; and a rule over a
/// private const, which is of the design alone.
const ALPHA: &str = "# fair
pub fn negated(x: int) → int = 0 - x
pub fn unbounded(n: int) → bool = ∃ m ∈ int · m > n

const least: int = 1
rule r_least_positive must then least > 0
";

/// Writes `text` whole at `path`.
fn write(path: &Path, text: &str) {
    todo!()
}

/// What a run printed on stdout, what it printed in all, and whether it passed.
fn run(args: &[&str], dir: &Path) -> (bool, String, String) {
    todo!()
}

/// The project file of the code deliverable `alpha` and a `deliver.verify` that covers it.
const VERIFIED: &str = "# fair 1.0\n\
     deliver.code alpha_pkg { path = \"../crates/alpha\", lang = rust, covers = { alpha } }\n\
     deliver.verify spec { path = \"../verify\", covers = { alpha } }\n";

#[test]
fn changing_verify_scopes_assigns_the_same_ten_rules() {
    todo!()
}

#[test]
fn an_explicit_adapter_and_an_automatic_scope_leave_their_shared_helper_unassigned() {
    todo!()
}

#[test]
fn obligations_of_a_deliverable_print_each_statement_with_its_class_and_what_it_names() {
    todo!()
}

#[test]
fn the_design_check_names_a_crate_no_verify_covers_once_with_its_count() {
    todo!()
}

/// `rare`, which the generator builds inputs of; `rare_of_49`, whose premise no input it builds
/// meets; and `later` and `sooner`, of whose parameters' kind it builds no value.
const UNCASED: &str = "# fair
pub fn rare(n: int) → int
  | @x when x × 7 = 343 → 1
  | @x → 2
rule rare_of_49 must then ∀ n ∈ int · n × 7 = 343 ⇒ rare(n) = 1
pub fn later(t: time, u: time) → bool = (match t > u | true → true | false → false)
pub fn sooner(a: time, b: time) → bool = (match a < b | true → true | false → false)
";

/// No check states an `uncased` gap.
#[test]
fn a_verified_crate_has_no_uncased_gap() {
    todo!()
}

#[test]
fn a_law_over_ops_no_row_ties_is_a_finding_that_names_them() {
    todo!()
}

/// Two ops and a fn beside a const the fn compares with and an opaque record: the statements a
/// crate test is asked to name are `tag`'s two branches, `capped`'s body and its two sides of
/// `limit`, and `inc`'s rule.
const NAMED: &str = "# fair
pub const limit: int = 3
pub enum Mode = a | b
  pub op tag(self) → int
    | Mode.a → 1
    | Mode.b → 2
pub opaque record Store { count: int }
  pub op inc(self, n: int) → int writes self.count
    rule inc_pos must then self.count' = self.count + n ∧ result = self.count'
pub fn capped(n: int) → bool = n ≤ limit
";

/// The key the ids table of the design at `top` gives the declaration of `kind` named `name`.
fn id_of(top: &Path, kind: &str, name: &str) -> String {
    todo!()
}

#[test]
fn the_preview_reconciles_test_claims_even_outside_the_verify_scope() {
    todo!()
}

/// Compare the two neighboring trees in a single scratch directory.
fn compare_trees(top: &Path, more: &[&str]) -> String {
    todo!()
}

/// The trees start with identical declarations, keys and code.
fn matching_trees(top: &Path, source: &str, test: &str) -> String {
    todo!()
}

fn claim(top: &Path, node: &str, item: &str, id: &str) -> String {
    todo!()
}

#[test]
fn a_comparison_sees_attributes_and_paths_in_just_the_named_test() {
    todo!()
}

#[test]
fn a_comparison_tracks_just_the_branch_reading_a_changed_constant() {
    todo!()
}

#[test]
fn a_comparison_drops_a_replaced_rules_claim_even_when_its_op_stays_tied() {
    todo!()
}

#[test]
fn a_comparison_distinguishes_test_edits_losses_and_design_changes() {
    todo!()
}
