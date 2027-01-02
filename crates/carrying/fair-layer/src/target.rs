use std::path::Path;
use std::process::Command;

use fair_base::{Files, FilesAs as _, InDeliverable, Name, NodeKey, RepoDir};
use fair_form::{Format, Print, Printout};
use fair_lang::{Design, Form, KindDecl, Rule};
use fair_os::Emitted;

use crate::engine::LayerOf;
use crate::engine::sealed::Erased;
use crate::{LayerError, RowKind, Writes, Written};

/// Whether `text` is one non-empty line with more than white space.
pub(crate) const fn is_label(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut shown = false;
    let mut at = 0;
    while at < bytes.len() {
        if matches!(bytes[at], b'\n' | b'\r') {
            return false;
        }
        shown = shown || !bytes[at].is_ascii_whitespace();
        at += 1;
    }
    shown
}

/// An indexer's name, as a status or error names it: one non-empty line, built at compile time through `fair_base::fixed!`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct IndexerName(&'static str);

impl IndexerName {
    /// The name `text`, built at compile time through `fair_base::fixed!`.
    #[doc(hidden)]
    #[must_use]
    pub const fn __fixed(text: &'static str) -> IndexerName {
        assert!(is_label(text), "a fixed indexer name is one non-empty line");
        IndexerName(text)
    }
}

impl std::fmt::Display for IndexerName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

/// A derive's name, as a stuck event or error names it: one non-empty line, built at compile time through `fair_base::fixed!`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DeriveName(&'static str);

impl DeriveName {
    /// The name `text`, built at compile time through `fair_base::fixed!`.
    #[doc(hidden)]
    #[must_use]
    pub const fn __fixed(text: &'static str) -> DeriveName {
        assert!(is_label(text), "a fixed derive name is one non-empty line");
        DeriveName(text)
    }
}

impl std::fmt::Display for DeriveName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

/// What makes a target's code index from a checkout.
pub trait Indexer: Send + Sync {
    /// The tool's name, as a status names it.
    fn name(&self) -> IndexerName;

    /// Whether the tool can index a tree whose files are `files`. The engine runs it for no other tree.
    fn indexes(&self, files: &dyn Files) -> bool;

    /// The program and arguments that index the checkout at `dir` into the file `output`; the check runner sets where it runs and its environment.
    fn command(&self, dir: &Path, output: &Path) -> Command;

    /// Why a run that printed `out` and `err` and wrote no index gave none, in the target's words of the tool's, read into the target's own form or shown as the tool's words.
    fn failure(&self, out: &Emitted, err: &Emitted) -> fair_base::CrateWords;
}

/// A file a target's deliverables ship that follows wholly from the design and the tree it sits in, such as a Cargo manifest: one derive per file, typed by the file's form. The engine writes it with no worker and no task in every tree it builds for a change: the change's input, each task's input, the tree a result is judged on, and the land. A person's edit of what it owns is written over in the next tree the engine builds.
pub trait Derives: Send + Sync + 'static {
    /// The file's form, which the derive reads from the tree and the engine prints.
    type File: Format + Print;

    /// Its name, as a stuck event names it.
    fn name(&self) -> DeriveName;

    /// The file under each deliverable's folder this derive writes, such as `Cargo.toml`: one derive per file, checked at the contract's edge ([`crate::engine::InUse::new`]).
    fn file(&self) -> InDeliverable;

    /// Additional file names under deliverables that this derive reads besides [`Derives::file`] and the design, watched by [`crate::engine::InUse::derives_touch`]; none by default.
    fn reads(&self) -> Vec<InDeliverable> {
        Vec::new()
    }

    /// Each folder whose derived file it writes over `design` and the tree `files`: the tree's file read once as its form, with what the design implies in place of what it held there. It writes only under a deliverable `works_on` holds.
    ///
    /// # Errors
    /// A file it reads does not read, or the design's imports do not resolve.
    fn derive(
        &self,
        design: &Design,
        files: &dyn Files,
        works_on: &dyn Fn(NodeKey) -> bool,
    ) -> Result<Vec<(RepoDir, Self::File)>, LayerError>;

    /// Erases this derive's file form for [`Target::derived`].
    fn into_any(self) -> AnyDerives
    where
        Self: Sized,
    {
        AnyDerives(Box::new(self))
    }
}

/// A derive a target declares, its file's form hidden, as the contract's edge reads every target's derives in one list. Only a [`Derives`] becomes one, by [`Derives::into_any`].
pub struct AnyDerives(pub(crate) Box<dyn ErasedDerives>);

/// A derive with its file's form hidden: each file printed once, beside the tree's.
pub(crate) trait ErasedDerives: Send + Sync {
    /// Its name.
    fn name(&self) -> DeriveName;

    /// The file under each deliverable's folder it writes.
    fn file(&self) -> InDeliverable;

    /// Additional file names under deliverables that it reads besides [`Derives::file`].
    fn reads(&self) -> Vec<InDeliverable>;

    /// Every derived file printed at this revision, whether or not the tree `files` already holds the same bytes.
    fn derived(
        &self,
        design: &Design,
        files: &dyn Files,
        works_on: &dyn Fn(NodeKey) -> bool,
    ) -> Result<Writes, LayerError>;

    /// Each derived file, printed, that the tree `files` does not already hold so.
    fn writes(
        &self,
        design: &Design,
        files: &dyn Files,
        works_on: &dyn Fn(NodeKey) -> bool,
    ) -> Result<Writes, LayerError>;
}

impl<D: Derives> ErasedDerives for D {
    fn name(&self) -> DeriveName {
        Derives::name(self)
    }

    fn file(&self) -> InDeliverable {
        Derives::file(self)
    }

    fn reads(&self) -> Vec<InDeliverable> {
        Derives::reads(self)
    }

    fn derived(
        &self,
        design: &Design,
        files: &dyn Files,
        works_on: &dyn Fn(NodeKey) -> bool,
    ) -> Result<Writes, LayerError> {
        let mut out = Writes::new();
        let file = self.file();
        for (folder, value) in self.derive(design, files, works_on)? {
            let path = file.under(&folder);
            let written = Written::of(&value)?;
            out.insert(path, Some(written));
        }
        Ok(out)
    }

    fn writes(
        &self,
        design: &Design,
        files: &dyn Files,
        works_on: &dyn Fn(NodeKey) -> bool,
    ) -> Result<Writes, LayerError> {
        let mut out = Writes::new();
        for (path, written) in self.derived(design, files, works_on)? {
            if let Some(written) = written {
                let held = files.read_as::<Printout>(&path)?.present().ok().flatten();
                if held.as_ref() != Some(written.printout()) {
                    out.insert(path, Some(written));
                }
            }
        }
        Ok(out)
    }
}

/// A kind of deliverable as its target declares it, once: what the language takes of it, `decl`, and what the engine takes, its layers in the order they run, the kinds of rows they open, what indexes its code, and the name of the folder in the shared folder its layers keep each deliverable's own state in. Its declaration's form `F` and scope rule `R` type its layers, so each takes what a deliverable of the kind ships and its scope.
///
/// A layer of another form is no layer of the kind:
///
/// ```compile_fail,E0308
/// use fair_lang::{CodeFolder, Covering, HeadedFile, KindDecl};
/// use fair_layer::{TargetKind, engine::LayerOf};
///
/// fn kind(
///     decl: &'static KindDecl<CodeFolder, Covering>,
///     page: Box<dyn LayerOf<HeadedFile, Covering>>,
/// ) -> TargetKind<CodeFolder, Covering> {
///     TargetKind {
///         decl,
///         layers: vec![page],
///         rows: Vec::new(),
///         indexer: None,
///         kept: fair_base::fixed!(fair_base::Name, "kept"),
///     }
/// }
/// ```
pub struct TargetKind<F: Form, R: Rule> {
    /// What the language takes of it.
    pub decl: &'static KindDecl<F, R>,
    /// Its layers, in the order they run; none for a kind no worker carries, as a workspace.
    pub layers: Vec<Box<dyn LayerOf<F, R>>>,
    /// The kinds of rows its layers open.
    pub rows: Vec<&'static RowKind>,
    /// What indexes its code, when its layers read an index.
    pub indexer: Option<Box<dyn Indexer>>,
    /// The name of its folder in the shared folder, which no other kind names, whose part `NAME/KEY/` holds each deliverable's own state, a part per stage.
    pub kept: Name,
}

impl<F: Form, R: Rule> TargetKind<F, R> {
    /// Erases this kind's form and scope rule for [`Target::kinds`].
    #[must_use]
    pub fn into_any(self) -> AnyKind {
        AnyKind(crate::engine::erase_kind(self))
    }
}

/// A kind of deliverable a target declares, its form and scope rule hidden, as the contract's edge reads every target's kinds in one list. Only a [`TargetKind`] becomes one, by [`TargetKind::into_any`].
pub struct AnyKind(pub(crate) Box<dyn Erased>);

/// A target: the kinds of deliverable one kind of output is carried in, and the files of its deliverables that follow wholly from the design. It is in use when the design declares a deliverable of one of its kinds.
pub trait Target: Send + Sync {
    /// Its kinds of deliverable.
    fn kinds(&self) -> Vec<AnyKind>;

    /// Its derived files, one derive per file; none by default.
    fn derived(&self) -> Vec<AnyDerives> {
        Vec::new()
    }
}
