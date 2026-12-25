//! A crate's Rust tests as the code and verification targets read them: which `deliver.verify`
//! with `accepted_tests` covers a crate, where its accepted inline tests live, and which of its
//! items its integration tests name.

#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]
#![deny(dead_code, unreachable_pub, unnameable_types)]

/// Which of a crate's items its integration tests name.
mod named;

pub use named::named_outside;

use fair_base::{Name, RepoDir, RepoPath};
use fair_lang::{Deliverable, Design, FieldType, KindField, KindName};

/// The name of the crate at `dir` in messages and verification files, from its folder's last part.
#[must_use]
pub fn slug_of_dir(dir: &RepoDir) -> String {
    todo!()
}

/// Whether the code deliverable targets Rust, the default.
fn is_rust(code: &Deliverable) -> bool {
    todo!()
}

/// Whether the `deliver.verify` `verify` covers the Rust crate `code`: it holds a node the crate
/// holds. With `accepted_tests` on, its agents write the crate's tests.
#[must_use]
pub fn covers(design: &Design, verify: &Deliverable, code: &Deliverable) -> bool {
    todo!()
}

/// The `deliver.verify` field that says whether its agents write the tests of each crate it
/// covers: on unless the verify sets it `false`.
pub static ACCEPTED_TESTS: KindField = KindField {
    name: fair_base::fixed!(Name, "accepted_tests"),
    ty: FieldType::bool(true),
    about: "agents write each covered crate's tests, a reviewer counters them with patches the host runs, and a judge rules on what the runs leave open; on unless set to false",
};

/// Whether a `deliver.verify` with `accepted_tests` on covers the crate `code`, so its agents
/// write the crate's tests and verification owns the crate's `tests/`.
#[must_use]
pub fn accepts(design: &Design, code: &Deliverable) -> bool {
    todo!()
}

/// The test module that each source file defining a private item an accepted test checks
/// declares once: its file lists the inline tests of each group of statements, one file a group,
/// in the folder of the same name.
pub const ACCEPTED_MODULE: &str = "accepted_tests";

/// Whether `path`, a file under the `src/` of the crate in `krate`, holds accepted inline tests:
/// a module's list of them, or a group's file in the folder beside it.
#[must_use]
pub fn accepted_file(krate: &RepoDir, path: &RepoPath) -> bool {
    todo!()
}

/// Whether `verify` holds a node the code deliverable `code` holds.
fn holds_a_node_of(design: &Design, verify: &Deliverable, code: &Deliverable) -> bool {
    todo!()
}
