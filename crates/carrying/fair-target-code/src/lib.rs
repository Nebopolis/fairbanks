//! The code target: Rust crates and the Cargo workspaces that group them.
//! A crate is carried by its module map, which places the crate's nodes in
//! its files as the ties table's `places` rows, its skeleton, which keeps a
//! copy of each module with every body a stub in its own part, its bodies,
//! and the ties pass, whose linker ties what it is sure of and leaves the
//! rest to a worker; its comparisons find where a node and its code disagree;
//! rust-analyzer's index is its code index. A workspace
//! has no layer. A workspace's members follow from the design, so the engine
//! writes them in every tree it builds, with no worker; a crate's path
//! dependencies stay in its manifest for its bodies worker to maintain. The
//! engine reaches it only as a [`fair_layer::Target`]; a lift declares crates
//! and workspaces by the kinds' declarations it exports.

#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]
#![deny(dead_code, unreachable_pub, unnameable_types)]

/// The bodies, which write a crate's code.
mod bodies;
/// CLI `--help` documentation polish layer for clap-derived Rust CLI crates.
mod cli_docs;
/// Deterministic filtered comment dossier builder and comment strip helper.
mod comments;
/// The comparisons of a crate's nodes with its code.
mod compare;
/// Upstream workspace dependency idioms and downstream caller examples for worker briefs.
mod context;
/// Dangling-item detection for crates whose non-test items lack `carries` ties.
mod dangling;
/// Hard crate-root lint and structural hygiene ratchet for `adopted = true` crates.
mod hygiene;
/// The target's facts of each kind of item code reading gives.
mod kinds;
/// A crate at one revision, as every layer of it reads it.
mod krate;
/// A carried package's manifest: what follows from the design, and what it may not declare.
mod manifest;
/// The module map, which places a crate's nodes in its files.
mod module_map;
/// The target's facts of each kind of design node.
mod parts;
/// What a carry over code carried before may change of it.
mod scope;
/// The rework, which writes a crate's design again to say the same in less.
mod rework;
/// The skeleton, which keeps a crate's tree of stubbed modules.
mod skeleton;
/// The crate's layers by name.
mod stages;
/// The target and its kinds.
mod target;
/// The ties pass and its linker.
mod ties;
/// Coupling-aware hierarchical module tree construction for `bodies` tiling.
mod tiling;

pub use dangling::{CrateDangling, DanglingItem, audit_dangling};
pub use target::{ADOPTED, CRATE, Code, LANG, PARAMS, TIES_ONLY, WORKSPACE};

/// A crate as the code target's words name it, by the folder it lies in: the one way a brief or a row names a crate.
struct CrateAt<'a>(&'a fair_base::RepoDir);

impl std::fmt::Display for CrateAt<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.0.is_top() {
            f.write_str("the crate at the repository's root")
        } else {
            write!(f, "the crate at `{}`", self.0)
        }
    }
}
