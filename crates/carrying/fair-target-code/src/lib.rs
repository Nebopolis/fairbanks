//! The code target, which carries a design to Rust crates and Cargo workspaces.
//!
//! [`Code`] implements `fair_layer::Target` for two kinds. [`CRATE`] declares a
//! code package, and [`WORKSPACE`] groups packages under one Cargo manifest.
//! The static fields [`LANG`], [`TIES_ONLY`], [`ADOPTED`] and [`PARAMS`]
//! describe settings that a package declares.
//!
//! A crate passes through these layers in order:
//!
//! ```text
//! module_map -> skeleton -> bodies -> cli_docs -> comments -> ties -> rework -> compare
//! ```
//!
//! Every non-test item in an adopted crate must be tied to a design node.
//! [`audit_dangling`] reports the untied items of each declared crate as
//! [`CrateDangling`] summaries, including crates that are not adopted.
//!
//! # Examples
//!
//! ```
//! use fair_layer::Target as _;
//! use fair_target_code::Code;
//!
//! // One kind for code packages and one for workspaces.
//! assert_eq!(Code.kinds().len(), 2);
//! ```

#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]
#![deny(dead_code, unreachable_pub, unnameable_types)]

mod bodies;
mod cli_docs;
mod comments;
mod compare;
mod context;
mod dangling;
mod hygiene;
mod kinds;
mod krate;
mod manifest;
mod module_map;
mod parts;
mod rework;
mod scope;
mod skeleton;
mod stages;
mod target;
mod ties;
mod tiling;

pub use dangling::{CrateDangling, DanglingItem, audit_dangling};
pub use target::{ADOPTED, CRATE, Code, LANG, PARAMS, TIES_ONLY, WORKSPACE};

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
