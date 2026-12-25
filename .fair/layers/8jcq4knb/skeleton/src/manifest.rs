//! A carried package's manifest: a workspace's members follow from its
//! declared crates, while each crate's dependencies stay with the Rust
//! implementation worker under its grant.

use std::collections::{BTreeMap, BTreeSet};

use fair_base::{
    CrateName, Files, FilesAs as _, FolderPath, Has, InDeliverable, NodeKey, PartKey, RepoDir,
};
use fair_code::{BuildEntry, Manifest, ManifestText, build_entry};
use fair_lang::Design;
use fair_layer::{DeriveName, Derives, LayerError};

use crate::target::{CRATE, WORKSPACE};

/// The manifest's file under a package's folder.
pub(crate) static CARGO: InDeliverable = fair_base::fixed!(InDeliverable, "Cargo.toml");

/// Every crate name the design folders `scope` of the crate `own` import: each imported `crate` deliverable's package name (falling back to the imported folder's name when its manifest is absent), and each imported external folder's name (such as `outside.foo` naming `foo`).
///
/// # Errors
/// A folder of the crate is no folder of the design, or a manifest does not read.
pub(crate) fn imported_crates(
    design: &Design,
    files: &dyn Files,
    own: NodeKey,
    scope: &BTreeSet<FolderPath>,
) -> Result<BTreeSet<CrateName>, LayerError> {
    todo!()
}

/// Each entry of `manifest` a carried package may not declare: one that makes its library a procedural macro, or patches or replaces crates.
pub(crate) fn forbidden(manifest: &Manifest) -> Vec<BuildEntry> {
    todo!()
}

/// Whether a carried package may declare an entry.
struct MayCarry(bool);

impl Has<MayCarry> for build_entry::ProcMacro {
    const FACTS: MayCarry = MayCarry(false);
}

impl Has<MayCarry> for build_entry::Patch {
    const FACTS: MayCarry = MayCarry(false);
}

impl Has<MayCarry> for build_entry::Replace {
    const FACTS: MayCarry = MayCarry(false);
}

impl Has<MayCarry> for build_entry::Registry {
    const FACTS: MayCarry = MayCarry(true);
}

impl Has<MayCarry> for build_entry::Script {
    const FACTS: MayCarry = MayCarry(true);
}

impl Has<MayCarry> for build_entry::Links {
    const FACTS: MayCarry = MayCarry(true);
}

impl Has<MayCarry> for build_entry::Path {
    const FACTS: MayCarry = MayCarry(true);
}

/// A workspace's `Cargo.toml` members, as the design implies them: the folders of the crates in its scope that hold a manifest, in path order. Crate dependencies stay with the bodies worker rather than being rewritten from `.fair` imports.
pub(crate) struct Manifests;

impl Derives for Manifests {
    type File = ManifestText;

    fn name(&self) -> DeriveName {
        todo!()
    }

    fn file(&self) -> InDeliverable {
        todo!()
    }

    /// Each workspace's `Cargo.toml`, made where it has none, with its members set. Fails if an existing workspace manifest is malformed.
    fn derive(
        &self,
        design: &Design,
        files: &dyn Files,
    ) -> Result<Vec<(RepoDir, ManifestText)>, LayerError> {
        todo!()
    }
}
