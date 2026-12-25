//! Where each node a lift writes goes and what it is named: folders follow
//! workspaces and crates, one file per module, and each folder the lift
//! makes or adds to has its deliverable's line and a `use` of the folder of
//! each crate of the repository its package depends on, and of each outside
//! crate a node names a type of.

use std::collections::{BTreeMap, BTreeSet};

use fair_base::{CrateName, DesignPath, FolderPath, Name, RepoDir, RepoPath};
use fair_code::{CodeFiles, CodeIdent, CodeSurface, ItemKey, NameCase, SourceOrder};
use fair_lang::{
    CodeFolder, Covering, Deliverable, Design, FieldValue, Form, Grouping, KindField, KindOf,
    MadeLine, PlainFolder, Rule,
};

use crate::plan::{Plan, holds_value, package_dir};
use crate::scope::{LiftReach, module_of};
use crate::writer::{WriteAt, Writer};
use crate::{LiftError, LiftKinds, Unlifted};

/// The folders a lift writes into and the homes of its nodes.
pub(crate) struct Layout<'a> {
    design: &'a Design,
    surface: &'a CodeSurface,
    /// The kind of a code package, whose line each package's folder has.
    krate: KindOf<'a, CodeFolder, Covering>,
    /// The crate kind's field that says only ties read the crate.
    ties_only: &'static KindField,
    /// The kind of a workspace, whose line each workspace's folder has.
    workspace: KindOf<'a, PlainFolder, Grouping>,
    /// The folder of each package with a crate line, read or written.
    crates: BTreeMap<RepoDir, Crate>,
    /// The folder of each workspace with a workspace line, read or written.
    workspaces: BTreeMap<RepoDir, FolderPath>,
    /// Each planned item's home.
    homes: BTreeMap<ItemKey, Home>,
    /// The outside crates each package has imported.
    imported: BTreeSet<(RepoDir, CrateName)>,
}

/// A crate's folder, and whether the design declared it or the lift made
/// it.
#[derive(Clone)]
struct Crate {
    folder: FolderPath,
    /// For a folder the design declares: whether the lift has written the
    /// `use` lines it lacks.
    declared: Option<bool>,
}

/// Where a planned item's node is, and its name.
#[derive(Clone, Debug)]
pub(crate) struct Home {
    pub(crate) folder: FolderPath,
    /// The file of its node and how far in it stands: whether its folder exports it.
    pub(crate) node: WriteAt,
    pub(crate) name: Name,
    /// The record that stands for a value of a trait, beside its interface.
    pub(crate) value: Option<Name>,
}

impl<'a> Layout<'a> {
    /// A layout of nothing yet over `design`, whose kinds of crate and
    /// workspace are `kinds`.
    ///
    /// # Errors
    /// Where the design is read over no such kinds.
    pub(crate) fn new(
        design: &'a Design,
        surface: &'a CodeSurface,
        kinds: LiftKinds,
    ) -> Result<Layout<'a>, LiftError> {
        todo!()
    }

    /// The home of the planned item `key`.
    pub(crate) fn home(&self, key: &ItemKey) -> Option<&Home> {
        todo!()
    }

    /// Whether the lift writes a node of `key`.
    pub(crate) fn placed(&self, key: &ItemKey) -> bool {
        todo!()
    }

    /// Gives each planned item its folder, file and name, types and
    /// functions in the order of the code, then the members of each.
    pub(crate) fn place(&mut self, code: &CodeFiles, plan: &Plan, writer: &mut Writer) {
        todo!()
    }

    /// The folder of the package in `dir`, with its crate line, its
    /// workspace's and those of the crates it depends on: the folder a
    /// deliverable of the design declares for it, or one the lift makes.
    pub(crate) fn crate_folder(&mut self, dir: &RepoDir, writer: &mut Writer) -> FolderPath {
        todo!()
    }

    /// Notes that the lift adds to the crate folder of the package in `dir`,
    /// so a folder the design declares gains the `use` lines it lacks.
    pub(crate) fn receives(&mut self, dir: &RepoDir, writer: &mut Writer) {
        todo!()
    }

    /// The folders of the crates the package in `dir` depends on, each with
    /// its crate line, the name each `use` of them brings into `folder`
    /// held there. A crate outside the repository has a folder only where a node names a
    /// type of it, which [`Layout::uses_outside`] imports.
    fn uses(&mut self, dir: &RepoDir, folder: &FolderPath, writer: &mut Writer) -> Vec<FolderPath> {
        todo!()
    }

    /// Imports the folder of the outside crate `krate` into the crate folder of the package in
    /// `dir`, once, where that package depends on it.
    pub(crate) fn uses_outside(&mut self, dir: &RepoDir, krate: &CrateName, writer: &mut Writer) {
        todo!()
    }

    /// The folder of the workspace in `dir`, with its line naming every
    /// member public, each member with its crate line.
    fn workspace_folder(&mut self, dir: &RepoDir, writer: &mut Writer) -> FolderPath {
        todo!()
    }

    /// The deliverable of `kind` the design declares at `dir`.
    fn declared<F: Form<Ships = RepoDir>, R: Rule>(
        &self,
        dir: &RepoDir,
        kind: KindOf<'_, F, R>,
    ) -> Option<&'a Deliverable> {
        todo!()
    }
}

/// The folder of the outside crate `krate`, a folder under `outside` of
/// the design's top, its file made where it has none.
pub(crate) fn outside_folder(krate: &CrateName, writer: &mut Writer) -> FolderPath {
    todo!()
}

/// Where the folder of the outside crate `krate` is, made or not.
fn outside_path(krate: &CrateName) -> FolderPath {
    todo!()
}

/// The file of `folder` that holds the nodes of the module of the source
/// file `path` of the package in `dir`: the crate's own for its root.
pub(crate) fn module_file(folder: &FolderPath, dir: &RepoDir, path: &RepoPath) -> DesignPath {
    todo!()
}

/// The candidates for the design's name of the Rust name `rust` of a kind
/// written in `case`: its snake form where the case gives `rust` back from
/// it, then `rust` itself, then each with `prefix` before it.
/// A node of the reach `reach` takes the snake form with `prefix` before it ahead of `rust` itself where the reach says so.
pub(crate) fn candidates(
    rust: &CodeIdent,
    case: NameCase,
    prefix: Option<&str>,
    reach: LiftReach,
) -> Vec<String> {
    todo!()
}
