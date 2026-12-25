//! The lift: a Rust code root's public interfaces read into a `.fair`
//! design. It reads what each crate of a scope exports, the types of those
//! items, their signatures, the crates each depends on and, where a SCIP
//! index or the rustc driver's index joins the code's, the calls between
//! the effects it writes. It writes each as one of three
//! things: a declaration it extracted, stated as settled; a fact the code
//! holds and the tool cannot state in a form of its own, written `by
//! assumption` with its source; or a place the caller fills in, which the
//! design's `open` read lists.
//!
//! It adds to a design and rewrites nothing: an item a row of the ties
//! table already ties is the design's, and the lift names it where it is.
//! What it gives is the lines each file gains, each made of the language's
//! own nodes, so it holds no design text. It does no I/O and owns no
//! revision. Its caller gives it a revision's one reading of its code, its
//! design and its ties, and has the language place, write and key what it
//! returns, and ties it.

#![forbid(unsafe_code)]
#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]
#![deny(dead_code, unreachable_pub, unnameable_types)]

use std::collections::BTreeMap;

use fair_base::{DesignPath, Failure, FolderPath, NodePath, RepoDir, RepoPath, Unreadable};
use fair_code::{CodeFiles, CodePath, ItemKey, Outside};
use fair_lang::{
    CodeFolder, Covering, Design, Grouping, KindDecl, KindField, MadeLine, PlainFolder,
};
use fair_ties::TiesAt;

/// The calls between the effects a lift writes.
mod calls;
/// How a node names another, and an effect its parameters and the
/// functions it calls.
mod heads;
/// Where each node goes and what it is named, with each folder's
/// deliverable and `use` lines.
mod layout;
/// The lift of a scope: the item forms and the facts it states.
mod lifting;
/// Which items a lift writes a node for.
mod plan;
/// What a lift reads: a file, a module, a crate or a workspace.
mod scope;
/// A trait and its impls as the design states them today.
mod traits;
/// Rust's types as the design writes them.
mod types;
/// The one writer of what a lift adds, and the names it gives.
mod writer;

pub use scope::{LiftReach, LiftScope, ModulePath};

/// The kinds a lift declares folders of, as the caller's code target declares them: a code package kind (`Covering`) that ships a folder whose files are code, with its own field that says only ties read the package, and a workspace kind (`Grouping`), which groups code packages. Only [`LiftKinds::new`] makes one, so the field is the package kind's and the workspace groups that kind.
#[derive(Clone, Copy, Debug)]
pub struct LiftKinds {
    krate: &'static KindDecl<CodeFolder, Covering>,
    ties_only: &'static KindField,
    workspace: &'static KindDecl<PlainFolder, Grouping>,
}

impl LiftKinds {
    /// The crate kind `krate`, its field `ties_only`, and the workspace kind `workspace`.
    ///
    /// # Errors
    /// Where `ties_only` is no truth field of `krate`, or `workspace` groups no `krate`.
    pub fn new(
        krate: &'static KindDecl<CodeFolder, Covering>,
        ties_only: &'static KindField,
        workspace: &'static KindDecl<PlainFolder, Grouping>,
    ) -> Result<LiftKinds, fair_base::Unparsed> {
        let field = krate.fields.contains(&ties_only);
        let groups = workspace.scope.of == krate;
        if !(field && groups) {
            return Err(fair_base::Unparsed::new(
                "lift kinds",
                ties_only.name.as_str(),
            ));
        }
        Ok(LiftKinds {
            krate,
            ties_only,
            workspace,
        })
    }
}

/// What a lift adds to a design: the lines each `.fair` file gains, in
/// order, and a row for each node that carries a code item and each impl
/// method that carries a trait's op. Beside them it names what it does not
/// add, since it changes no node the design holds.
#[derive(Debug, Default)]
pub struct Lifted {
    files: BTreeMap<DesignPath, Vec<MadeLine>>,
    ties: Vec<LiftTie>,
    left_out: Vec<LeftOut>,
}

/// A member the code gives an item and no node the design ties to that item states: a trait's
/// method, an enum's variant or a struct's field. A person adds it to the node, which a lift does
/// not change. Its `Display` says so.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftOut {
    node: NodePath,
    item: ItemKey,
    member: String,
}

impl std::fmt::Display for LeftOut {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "`{}` states no `{}` of `{}` in {}",
            self.node,
            self.member,
            self.item.symbol(),
            self.item.path()
        )
    }
}

/// A row a lift states: the node it wrote or the design holds, by its path in the design folder, and
/// the code item it carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiftTie {
    node: NodePath,
    item: ItemKey,
}

/// Why a lift does not run: [`LiftError::failure`] says whose failure it is, [`LiftError::file`] the file at fault, and its `Display` its words, which are the lift's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiftError(Unlifted);

/// Why a lift does not run, each case made only here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Unlifted {
    /// The scope's folder holds no workspace a package of the code stands in.
    NoWorkspace(RepoDir),
    /// The scope's folder holds no package.
    NoPackage(RepoDir),
    /// The scope's file is no Rust file of a package.
    NoSource(RepoPath),
    /// The scope's file is in no module of its package's crate.
    Unloaded(RepoPath),
    /// The package has no file for the scope's module or one under it.
    NoModule(RepoDir, CodePath),
    /// A file or a listing the lift reads does not read.
    Unreadable(Unreadable),
    /// The kinds the caller names are no Rust crate kind and workspace kind,
    /// or the design is read over neither, whose lines declare the folders
    /// the lift writes.
    NoKinds,
    /// The lift would add to the folders of crates the design carries, whose
    /// crate line does not say `ties_only`, so a layer would write code from
    /// what it adds.
    Carried(Vec<FolderPath>),
}

/// Lifts `scope` from the revision whose one reading of its code is `code`
/// into the revision's design `design`, whose ties `ties` tie items to its
/// nodes, declaring the folders it writes by `kinds`. The root's index is
/// joined with `outside` where it is given, and each effect it writes then
/// states the others it calls; with none, no call edges are emitted. With
/// [`LiftReach::Inside`], each item of the scope's crates gets a node, and
/// those off the surface are not `pub`. A second lift of an unchanged tree
/// over its own output adds nothing.
///
/// # Errors
/// A manifest, a source file or a listing of the scope's code root does not
/// read, the scope names no code of the root, the design is read over no
/// such kinds, or the lift would add to a crate the design carries.
pub fn lift(
    code: &CodeFiles,
    design: &Design,
    ties: &TiesAt,
    scope: &LiftScope,
    reach: LiftReach,
    kinds: LiftKinds,
    outside: Option<Outside<'_>>,
) -> Result<Lifted, LiftError> {
    lifting::lift(code, design, ties, scope, reach, kinds, outside)
}

impl Lifted {
    /// The lines each file gains, in order, by the file's path under
    /// the design folder, which the language's `Design::add_lines` places.
    #[must_use]
    pub fn files(&self) -> &BTreeMap<DesignPath, Vec<MadeLine>> {
        &self.files
    }

    /// Each row it states: one for each node that carries an item, each op to its trait's method,
    /// and each impl method to its op.
    #[must_use]
    pub fn ties(&self) -> &[LiftTie] {
        &self.ties
    }

    /// Each member of the scope's tied items that the lift does not add, in the order of the items.
    #[must_use]
    pub fn left_out(&self) -> &[LeftOut] {
        &self.left_out
    }

    /// Whether it adds no line and no row.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.files.is_empty() && self.ties.is_empty()
    }
}

impl LiftTie {
    /// The node it ties, by its path in the design folder.
    #[must_use]
    pub fn node(&self) -> &NodePath {
        &self.node
    }

    /// The code item the node carries.
    #[must_use]
    pub fn item(&self) -> &ItemKey {
        &self.item
    }
}

/// A file or listing that does not read fails as its own read says, and every other case is what the code or the caller gave.
impl fair_base::Fails for LiftError {
    fn failure(&self) -> Failure {
        match &self.0 {
            Unlifted::Unreadable(why) => why.failure(),
            Unlifted::NoWorkspace(_)
            | Unlifted::NoPackage(_)
            | Unlifted::NoSource(_)
            | Unlifted::Unloaded(_)
            | Unlifted::NoModule(..)
            | Unlifted::NoKinds
            | Unlifted::Carried(_) => Failure::INVALID,
        }
    }
}

impl LiftError {
    /// The file at fault, where a file does not decode.
    #[must_use]
    pub fn file(&self) -> Option<&RepoPath> {
        match &self.0 {
            Unlifted::Unreadable(why) => why.file(),
            Unlifted::NoWorkspace(_)
            | Unlifted::NoPackage(_)
            | Unlifted::NoSource(_)
            | Unlifted::Unloaded(_)
            | Unlifted::NoModule(..)
            | Unlifted::NoKinds
            | Unlifted::Carried(_) => None,
        }
    }
}

impl From<Unlifted> for LiftError {
    fn from(why: Unlifted) -> LiftError {
        LiftError(why)
    }
}

impl From<Unreadable> for LiftError {
    fn from(why: Unreadable) -> LiftError {
        LiftError(Unlifted::Unreadable(why))
    }
}

// The words of each case, and the errors it passes on.
fair_base::error!(LiftError(Unlifted): fair_base::Cited {
    Unlifted::NoWorkspace(dir) => [cite(dir), " holds no workspace a package of the code stands in"],
    Unlifted::NoPackage(dir) => [cite(dir), " holds no package's manifest"],
    Unlifted::NoSource(path) => [cite(path), " is no Rust file of a package"],
    Unlifted::Unloaded(path) => [cite(path), " is in no module of its package's crate"],
    Unlifted::NoModule(dir, module) => [
        "`",
        text(module),
        "` is the module of no file of the crate in ",
        cite(dir),
    ],
    Unlifted::Unreadable(why) => [source(why)],
    Unlifted::NoKinds => ["the design is read over no kinds of a Rust crate and its workspace"],
    Unlifted::Carried(folders) => [
        "the lift adds nothing to a crate the design carries, and ",
        each(folders, ", ", |folder| [cite(&RepoDir::from(folder))]),
        " declares one with no `ties_only = true`",
    ],
});
