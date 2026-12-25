//! The packages a code root holds, each manifest read once: from the
//! folders asked of, each package's workspace with its members, and the
//! packages each takes from a path, at any depth.

use std::collections::{BTreeMap, BTreeSet};

use fair_base::{CrateName, Files, RepoDir, RepoPath, Unreadable};

use crate::reader::PackageFacts;
use crate::{BuildEntry, CodeLanguage, Manifest};

/// The manifests of one revision's files, each read once, by its folder.
pub(super) struct Manifests<'f> {
    files: &'f dyn Files,
    read: BTreeMap<RepoDir, Option<Manifest>>,
    /// The workspace of each package asked of, none for one in none.
    workspaces: BTreeMap<RepoDir, Option<RepoDir>>,
    members: BTreeMap<RepoDir, Vec<RepoDir>>,
}

impl<'f> Manifests<'f> {
    pub(super) fn new(files: &'f dyn Files) -> Manifests<'f> {
        todo!()
    }

    /// The manifest in `dir`, read once; none where there is none or it
    /// does not read as one.
    fn read(&mut self, dir: &RepoDir) -> Result<Option<&Manifest>, Unreadable> {
        todo!()
    }

    /// The folders of the members of the workspace in `dir`.
    fn members(&mut self, dir: &RepoDir) -> Result<&[RepoDir], Unreadable> {
        todo!()
    }

    /// The folder of the workspace whose members hold the package in `dir`:
    /// the nearest above it, or itself, that names it a member.
    fn workspace(&mut self, dir: &RepoDir) -> Result<Option<RepoDir>, Unreadable> {
        todo!()
    }

    /// The package's dependencies taken from a path, each by its name as
    /// code names it, with its folder.
    fn by_path(&mut self, dir: &RepoDir) -> Result<Vec<(CrateName, RepoDir)>, Unreadable> {
        todo!()
    }

    /// The packages of the code root `folders` read: the package and the
    /// members of the workspace of each folder, each one's workspace's
    /// members, and the packages they take from a path, at any depth.
    pub(super) fn root(&mut self, folders: &[RepoDir]) -> Result<BTreeSet<RepoDir>, Unreadable> {
        todo!()
    }

    /// The Rust source files of the packages `packages`, excluding files inside nested
    /// packages (directories with their own `Cargo.toml`) that are not themselves in `packages`.
    pub(super) fn sources(
        &self,
        packages: &BTreeSet<RepoDir>,
    ) -> Result<Vec<RepoPath>, Unreadable> {
        todo!()
    }

    /// What the manifest of the package in `dir` states, and each crate its
    /// library may name: its dependencies and Rust's own.
    pub(super) fn facts(
        &mut self,
        dir: &RepoDir,
    ) -> Result<(PackageFacts, BTreeSet<CrateName>), Unreadable> {
        todo!()
    }

    /// Each workspace a package of the root stands in, with its members.
    pub(super) fn workspaces(&self) -> BTreeMap<RepoDir, Vec<RepoDir>> {
        todo!()
    }
}
