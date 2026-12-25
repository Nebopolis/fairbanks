//! The languages code is read in, each the one owner of its reading.

use std::collections::BTreeSet;

use fair_base::{All as _, DirName, Has, RepoDir, RepoPath, Unreadable};

use crate::reader::{Parsing, SourceFile, rust};
use crate::{CodeFiles, CodeIndex, CodeSurface, InPackage};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, fair_base::Is)]
#[is(on = CodeLanguage, has)]
pub(crate) enum Language {
    /// Rust, by its Cargo package.
    #[is(built)]
    Rust,
}

/// A language code is written in, which a kind of deliverable whose places are code files names.
#[derive(Clone, Copy, PartialOrd, Ord, Debug)]
pub struct CodeLanguage(pub(crate) Language);

/// Function pointer reading one source file for a language.
pub(crate) type ReadSourceFn = fn(
    in_package: &InPackage,
    in_tests: bool,
    text: String,
    parsing: &Parsing,
    macros: &rust::MacroEnv,
    own_crate: Option<&str>,
) -> Box<dyn SourceFile>;

/// How a code language reads one source file from its text, which only a
/// reading calls, with its parser: a file is parsed only while it is read.
#[derive(Clone, Copy)]
pub(crate) struct ReadsSource(
    /// The file at `in_package` under its package, read once from its text, marked as test code when `in_tests` holds.
    pub(crate) ReadSourceFn,
);

impl CodeLanguage {
    /// The file a package of this language holds at its top.
    pub(crate) fn manifest(self) -> RepoPath {
        todo!()
    }

    /// The extension of its source files.
    pub(crate) fn extension(self) -> &'static str {
        todo!()
    }

    /// The folders a build writes in a package of this language.
    pub(crate) fn build_dirs(self) -> &'static [DirName] {
        todo!()
    }

    /// The index of the code root `root`, the language's source files among
    /// those paths, each read into the revision's reading `code` at its
    /// place in its package, with each reference resolved among them and
    /// nowhere else. Its items are the reading's. A file no other file's
    /// code reaches still counts, and a path of another language or of no
    /// file adds nothing and is not read.
    ///
    /// # Errors
    /// A file of the root does not read.
    pub fn index(self, code: &CodeFiles, root: &[RepoPath]) -> Result<CodeIndex, Unreadable> {
        todo!()
    }

    /// The surface of the code root that the package and workspace folders
    /// `folders` read: each such package, the members of each one's
    /// workspace, and the packages they take from a path, at any depth,
    /// each manifest read once. It gives what each package's root gives,
    /// what each path of its items' shapes names, and the root's index, all
    /// over one scoping of the root's files.
    ///
    /// # Errors
    /// A file of the root, a listing of a package's folder, or a manifest
    /// does not read.
    pub fn surface(self, code: &CodeFiles, folders: &[RepoDir]) -> Result<CodeSurface, Unreadable> {
        todo!()
    }

    /// Like [`Self::surface`], excluding test and conditional items before resolving
    /// names. Use when a binding must work without assuming a build configuration.
    ///
    /// # Errors
    /// A file, directory listing or manifest of the root does not read.
    pub fn unconditional_surface(
        self,
        code: &CodeFiles,
        folders: &[RepoDir],
    ) -> Result<CodeSurface, Unreadable> {
        todo!()
    }

    /// The language whose source file `path` is, by its extension.
    #[must_use]
    pub fn of_source(path: &RepoPath) -> Option<CodeLanguage> {
        todo!()
    }

    /// Whether it is Rust.
    pub(crate) fn is_rust(self) -> bool {
        todo!()
    }
}

/// The folders a build of any language writes, which a walk of a project's
/// files skips, each once.
#[must_use]
pub fn every_build_dir() -> BTreeSet<DirName> {
    todo!()
}

/// A Rust file is read by the Rust reader.
impl Has<ReadsSource> for code_language::Rust {
    const FACTS: ReadsSource = ReadsSource(rust::read);
}
