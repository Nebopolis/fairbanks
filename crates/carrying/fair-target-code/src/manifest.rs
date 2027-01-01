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
    let mut named = BTreeSet::new();
    for folder in scope {
        for imported in design.imports(folder)?.into_keys() {
            let mut matched_deliverable = false;
            for one in design.deliverables().of(&CRATE) {
                let touches_imported = one.deliverable().holds(&imported)
                    || one.covered().parts().iter().any(|part| match part {
                        PartKey::Folder(dir) => dir == &imported,
                        PartKey::Section(key) => design
                            .part(&PartKey::Section(*key))
                            .is_some_and(|p| p.file.folder() == &imported),
                    });
                if !touches_imported {
                    continue;
                }
                matched_deliverable = true;
                if one.deliverable().key == own {
                    continue;
                }
                let read = files.read_as::<Manifest>(&CARGO.under(one.ships()))?;
                if let Some(name) = read
                    .present()
                    .ok()
                    .flatten()
                    .and_then(|manifest| manifest.package_name())
                {
                    named.insert(name);
                }
            }
            if !matched_deliverable && let Ok(name) = imported.name().as_str().parse::<CrateName>()
            {
                named.insert(name);
            }
        }
    }
    Ok(named)
}

/// Each entry of `manifest` a carried package may not declare: one that makes its library a procedural macro, or patches or replaces crates.
pub(crate) fn forbidden(manifest: &Manifest) -> Vec<BuildEntry> {
    (manifest.build_entries().into_iter())
        .filter(|entry| !entry.facts::<MayCarry>().0)
        .collect()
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
        fair_base::fixed!(DeriveName, "a package's manifest")
    }

    fn file(&self) -> InDeliverable {
        CARGO.clone()
    }

    /// Each workspace's `Cargo.toml`, made where it has none, with its members set. Fails if an existing workspace manifest is malformed.
    fn derive(
        &self,
        design: &Design,
        files: &dyn Files,
        works_on: &dyn Fn(NodeKey) -> bool,
    ) -> Result<Vec<(RepoDir, ManifestText)>, LayerError> {
        let mut manifests: BTreeMap<RepoDir, ManifestText> = BTreeMap::new();
        for own in design.deliverables().of(&WORKSPACE) {
            if !works_on(own.deliverable().key) {
                continue;
            }
            let own_folder = own.ships();
            let mut folders = Vec::new();
            for member in design.deliverables().members_of(own) {
                let folder = member.ships();
                if files.is_file(&CARGO.under(folder))? {
                    folders.push(folder.clone());
                }
            }
            folders.sort();
            let path = CARGO.under(own_folder);
            let mut manifest = files
                .read_as::<ManifestText>(&path)?
                .present()
                .map_err(|why| LayerError::malformed(path, why))?
                .unwrap_or_else(ManifestText::empty);
            manifest.set_members(own_folder, &folders);
            manifests.insert(own_folder.clone(), manifest);
        }
        Ok(manifests.into_iter().collect())
    }
}
