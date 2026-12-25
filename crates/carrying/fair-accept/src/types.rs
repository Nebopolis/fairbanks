//! The values the acceptance loop shares between test runs, test plans, and orchestration.

use std::collections::BTreeMap;
use std::path::PathBuf;

/// One libtest case, or one compile-fail check: the crate that holds it, its test target and its
/// full name.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TestId {
    /// The crate's folder, relative to the workspace.
    pub krate: PathBuf,
    /// The test target that holds the case.
    pub target: TestTarget,
    /// The case's module-qualified name, as libtest lists it, or a compile-fail check's folder.
    pub name: String,
}

/// A crate's test target.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TestTarget {
    /// The library's own tests.
    Lib,
    /// The test target of `tests/<file>`, by its name.
    Test(String),
    /// A binary's own tests, by the binary's name.
    Bin(String),
    /// The compile-fail checks of `tests/compile_fail/<name>/`, each against the crate's public
    /// API: `rejected.rs` must not compile, with an error that holds the text its first line,
    /// `// expect-error: <text>`, states, and `permitted.rs` must. Cargo builds neither as a
    /// target of its own.
    CompileFail,
}

/// What a test observes, which bounds what a patch may change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TestKind {
    /// A test in the module's own test module, which sees private items.
    Inline,
    /// A test in one crate's `tests/`, which sees the crate's public API.
    Crate,
    /// A test across crates, or of the binary end to end.
    Integration,
}

/// A Rust item in a crate. Its text form is `<krate>::<path>`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ItemPath {
    /// The crate's folder, relative to the workspace.
    pub krate: PathBuf,
    /// The item's Rust path within the crate.
    pub path: String,
}

/// What a test claims to exercise: its kind and the items along it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scope {
    /// The test's kind.
    pub kind: TestKind,
    /// The items the test exercises; for an integration test, the interface items along its flow.
    pub items: Vec<ItemPath>,
}

/// Whether a patch breaks its statement or uses a freedom the design leaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Direction {
    /// An implementation that breaks the statement.
    Wrong,
    /// A different implementation the design allows.
    Permitted,
}

/// A reviewer's counterexample: a unified diff over the workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Patch {
    /// Whether it breaks the statement or uses a freedom.
    pub direction: Direction,
    /// The unified diff, with paths relative to the workspace.
    pub diff: String,
    /// The line naming the statement it breaks or the freedom it uses.
    pub claim: String,
}

/// How one claiming test ended in one run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunOutcome {
    /// The test did not build; `src` says whether the crate's own `src` built.
    Unbuilt {
        /// Whether the crate's `src` built.
        src: bool,
        /// The compiler's first error, or how the build ended.
        reason: String,
    },
    /// The built target lists no such test.
    Missing,
    /// The test passed.
    Passed,
    /// The test failed, at its panic site where the harness gave one.
    Failed {
        /// The panic's `file:line:column`, where it gave one.
        site: Option<String>,
    },
    /// The patch left its scopes' files or touched a test, so nothing ran.
    OutOfScope(String),
    /// The patch did not apply to the code, so nothing ran.
    Unapplied(String),
    /// The machine ended the run and not the code, as where no place to build was free, a program
    /// did not start, or a build or the test was stopped or ran past its bound. It says nothing of
    /// the test or of the code, and holds why.
    Unanswered(String),
}

/// A statement of a deliverable, as plain data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Statement {
    /// The statement's id.
    pub id: String,
    /// Its text as the design states it.
    pub text: String,
    /// Its class.
    pub class: String,
    /// The kind of its obligation.
    pub obligation: String,
    /// Whether a compile-fail check may claim it: code outside the crate that must not compile.
    pub compile_fail: bool,
    /// Whether it bounds how the work of its items grows, so its tests count work and never time it.
    pub cost: bool,
    /// Its fingerprint, which moves when the statement does.
    pub fingerprint: String,
    /// The Rust items tied to it.
    pub tied: Vec<ItemPath>,
}

/// The judge's call on a counterexample, with its rationale. A wrong patch that stands is a
/// slip or contrived, and a permitted patch that stands is upheld.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// A permitted patch the design really allows.
    Upheld(String),
    /// A wrong patch that breaks the statement as a person or agent could plausibly slip while
    /// writing the item.
    Slip(String),
    /// A wrong patch that breaks the statement only by sabotage, for an exotic input.
    Contrived(String),
    /// A wrong patch under which the crate's `src` did not build because a type of the code holds
    /// what it breaks, so no code that breaks it compiles.
    Typed {
        /// The type, as the judge names it.
        by: String,
        /// The judge's rationale.
        why: String,
    },
    /// The counterexample does not stand.
    Overturned(String),
}

/// The judge's call on a claiming test that failed on the real code, with its rationale.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// The code breaks the statement, so the failure stands as a code finding.
    Code(String),
    /// The test asserts what the statement does not say, so it goes back to its writer.
    Test(String),
}

/// Each item's hash.
pub type ItemHashes = BTreeMap<ItemPath, String>;
