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
    let raw_dir = dir.to_string();
    let base = raw_dir
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("pkg");
    base.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}

/// Whether the code deliverable targets Rust, the default.
fn is_rust(code: &Deliverable) -> bool {
    code.choice_of(&fair_base::fixed!(Name, "lang"))
        .is_none_or(|lang| lang == fair_base::fixed!(Name, "rust"))
}

/// Whether the `deliver.verify` `verify` covers the Rust crate `code`: it holds a node the crate
/// holds. With `accepted_tests` on, its agents write the crate's tests.
#[must_use]
pub fn covers(design: &Design, verify: &Deliverable, code: &Deliverable) -> bool {
    is_rust(code) && holds_a_node_of(design, verify, code)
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
    (design.deliverables().iter())
        .filter(|v| v.kind == fair_base::fixed!(KindName, "verify"))
        .filter(|v| v.truth(&ACCEPTED_TESTS))
        .any(|v| covers(design, v, code))
}

/// The test module that each source file defining a private item an accepted test checks
/// declares once: its file lists the inline tests of each group of statements, one file a group,
/// in the folder of the same name.
pub const ACCEPTED_MODULE: &str = "accepted_tests";

/// Whether `path`, a file under the `src/` of the crate in `krate`, holds accepted inline tests:
/// a module's list of them, or a group's file in the folder beside it.
#[must_use]
pub fn accepted_file(krate: &RepoDir, path: &RepoPath) -> bool {
    let Some(within) = krate.holds(path) else {
        return false;
    };
    let listing = format!("{ACCEPTED_MODULE}.rs");
    within.steps().next() == Some("src")
        && (within.file_name() == listing || within.dir().name() == Some(ACCEPTED_MODULE))
}

/// Whether `verify` holds a node the code deliverable `code` holds.
fn holds_a_node_of(design: &Design, verify: &Deliverable, code: &Deliverable) -> bool {
    design.parts().iter().any(|part| {
        part.as_node().is_some() && design.holds_part(code, part) && design.holds_part(verify, part)
    })
}
