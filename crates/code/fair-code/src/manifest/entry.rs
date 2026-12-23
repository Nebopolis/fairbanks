//! An entry of a manifest that changes how its package builds, sealed:
//! another crate states its own facts of each entry as a row on
//! [`build_entry`]'s types.

use std::fmt;

use fair_base::{CrateName, Is};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Is)]
#[is(on = BuildEntry, has)]
pub(crate) enum Builds {
    /// The library is a procedural macro.
    #[is(built = "pub(crate)")]
    ProcMacro,
    /// A `[patch]` table.
    #[is(built = "pub(crate)")]
    Patch,
    /// A `[replace]` table.
    #[is(built = "pub(crate)")]
    Replace,
    /// A dependency taken from a registry the manifest names.
    #[is(built = "pub(crate)")]
    Registry(CrateName),
    /// The package runs a build script.
    #[is(built = "pub(crate)")]
    Script,
    /// The package links a native library.
    #[is(built = "pub(crate)")]
    Links,
    /// A dependency taken from a path.
    #[is(built = "pub(crate)")]
    Path(CrateName),
}

/// An entry of a manifest that changes how its package builds or where its crates come from. A crate states its own facts of each entry as a row on [`build_entry`]'s types.
#[derive(Clone, Debug, PartialOrd, Ord, Hash)]
pub struct BuildEntry(pub(crate) Builds);

impl fmt::Display for BuildEntry {
    /// The key a manifest spells the entry by, which a finding of it names.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match &self.0 {
            Builds::ProcMacro => "proc-macro",
            Builds::Patch => "patch",
            Builds::Replace => "replace",
            Builds::Registry(_) => "registry",
            Builds::Script => "build",
            Builds::Links => "links",
            Builds::Path(_) => "path",
        })
    }
}
