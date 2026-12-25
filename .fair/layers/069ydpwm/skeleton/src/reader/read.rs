//! A revision's code files read once each into its one reading, which holds
//! the revision's files it reads from, takes more files as they are asked
//! for and keeps each where it put it; each file parsed only while it is
//! read, through the reading's one parser of its grammar; the files that
//! readings over one repository's revisions share by their blobs; and an
//! item found by name in a read file.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::num::NonZeroU32;
use std::sync::{Arc, Mutex, PoisonError};

use elsa::sync::FrozenBTreeMap;
use fair_base::{
    BlobId, Cell, CrateName, Digest, Files, FilesAs as _, RepoDir, RepoPath, ShortHash, Unreadable,
};
use fair_form::{Fault, Format, Raw};
use tree_sitter::{Language, Parser, Tree};

use super::items::SelfValues;
use super::keyed::{KeyedFile, KeyedItem, present};
use super::outline::OutlineLanguage;
use super::rust::{
    CalledMacros, MacroEnv, MacroScope, RawMacroDef, ScopedMacroDef, extract_defs_from_text,
    outline_mod_is_cfg_test, scan_called_macros,
};
use super::{
    CodeIdent, CodeImport, CodeItem, CodeItems, CommentScope, FactsMethod, ItemFacts, ItemKey,
    KeptCitation, ProcMacroExport, SourceFile, SourceSlice, StrippedComments, StubText, Symbol,
    TypePath, Visibility,
};
use crate::language::ReadsSource;
use crate::manifest::Packages;
use crate::{CodeLanguage, InPackage};

/// Leading line marking a source file seeded from a skeleton stub until `bodies` replaces it.
pub(super) const SKELETON_STUB_MARKER: &str = "// fair-skeleton-stub\n";

/// One revision's code files as they have been read: the revision's files,
/// which it is made with and reads from alone, and each file asked for read
/// and parsed once, in its language or format, a source file at its place in
/// its package. It takes more files as they are asked for and keeps each
/// file where it put it, so what a caller found in it stays found. A clone
/// is the same reading. The owner of a revision makes its one reading, and
/// every question about the revision's code reads through it.
#[derive(Clone)]
pub struct CodeFiles(Arc<Reading>);

/// A revision's files that name each file's content by its git blob, so a
/// reading over them reads a file whose blob and place another reading of
/// the same [`ReadFiles`] read already as that reading did.
pub trait Blobs: Files {
    /// The blob of the file at `path`, or `None` when no file is there.
    ///
    /// # Errors
    /// The files' index does not read.
    fn blob(&self, path: &RepoPath) -> Result<Option<BlobId>, Unreadable>;
}

/// The files readings over one repository's revisions have read, each by
/// its path, blob and place in its package (including the digest of in-scope
/// `macro_rules!`), the crate each manifest names by its path and blob, and
/// extracted `macro_rules!` definitions by path/blob and content hash. Every
/// reading made over it shares them, so a file is read and parsed once for as
/// long as its path holds the same blob and macro environment, whatever
/// revision holds it. Of each path it keeps the last two blobs read, while
/// [`ReadFiles::prune`] finds the path in the tree it is given. A clone is the
/// same store.
#[derive(Clone, Default)]
pub struct ReadFiles(Arc<Mutex<Shelf>>);

/// Maximum number of content-hashed `macro_rules!` entries retained for uncached `read_in` calls.
const MAX_HASHED_MACRO_DEFS: usize = 256;

/// What a [`ReadFiles`] holds, and how many files it read.
#[derive(Default)]
struct Shelf {
    files: BTreeMap<RepoPath, Recent<(BlobId, Placed), Arc<ReadFile>>>,
    crates: BTreeMap<RepoPath, Recent<BlobId, NamedCrate>>,
    macro_defs: BTreeMap<RepoPath, Recent<BlobId, Arc<[RawMacroDef]>>>,
    macro_defs_by_hash: BTreeMap<Digest, Arc<[RawMacroDef]>>,
    read: u64,
}

/// A library's public binding can differ from its package's name.
#[derive(Clone)]
pub(crate) struct NamedCrate {
    pub(crate) package: Option<CrateName>,
    pub(crate) library: Option<CrateName>,
}

/// A path's values of its last two keys, the latest first.
struct Recent<K, V>(Vec<(K, V)>);

impl<K, V> Default for Recent<K, V> {
    fn default() -> Self {
        todo!()
    }
}

impl<K: PartialEq, V: Clone> Recent<K, V> {
    /// How many keys of a path it keeps.
    const KEEP: usize = 2;

    /// The value of `key`, which becomes the latest.
    fn get(&mut self, key: &K) -> Option<V> {
        todo!()
    }

    /// Keeps `value` as the latest, under `key`.
    fn put(&mut self, key: K, value: V) {
        todo!()
    }
}

impl ReadFiles {
    /// How many files readings over it have read and parsed.
    #[must_use]
    pub fn files_read(&self) -> u64 {
        todo!()
    }

    /// Drops what it keeps of each path `tree` holds no file at, so it
    /// holds only paths a recent tree has.
    ///
    /// # Errors
    /// `tree` does not read.
    pub fn prune(&self, tree: &dyn Files) -> Result<(), Unreadable> {
        todo!()
    }

    fn shelf(&self) -> std::sync::MutexGuard<'_, Shelf> {
        todo!()
    }

    /// The file at `path` of `blob` placed as `placed`, when a reading read it.
    fn file(&self, path: &RepoPath, blob: &BlobId, placed: &Placed) -> Option<Arc<ReadFile>> {
        todo!()
    }

    /// Keeps `file`, read at `path` from `blob` and placed as `placed`.
    fn keep(&self, path: &RepoPath, blob: BlobId, placed: Placed, file: Arc<ReadFile>) {
        todo!()
    }

    /// The crate the manifest at `path` of `blob` names, when a reading read it.
    pub(crate) fn crate_of(&self, path: &RepoPath, blob: &BlobId) -> Option<NamedCrate> {
        todo!()
    }

    /// Keeps `named` as the crate the manifest at `path` of `blob` names.
    pub(crate) fn keep_crate(&self, path: &RepoPath, blob: BlobId, named: NamedCrate) {
        todo!()
    }

    /// Cached `macro_rules!` definitions extracted from `path` at `blob`, when already read.
    fn macro_defs_of(&self, path: &RepoPath, blob: &BlobId) -> Option<Arc<[RawMacroDef]>> {
        todo!()
    }

    /// Keeps `defs` extracted from `path` at `blob`.
    fn keep_macro_defs(&self, path: &RepoPath, blob: BlobId, defs: Arc<[RawMacroDef]>) {
        todo!()
    }

    /// Cached `macro_rules!` definitions by source text digest for uncached `read_in` calls.
    fn macro_defs_of_hash(&self, hash: Digest) -> Option<Arc<[RawMacroDef]>> {
        todo!()
    }

    /// Keeps `defs` extracted from source text hashing to `hash`.
    fn keep_macro_defs_hash(&self, hash: Digest, defs: Arc<[RawMacroDef]>) {
        todo!()
    }
}

/// The revision's files, those it shares read files through, the files a
/// reading read, and what reads the next one.
struct Reading {
    /// The revision's files, the only files the reading reads.
    files: Arc<dyn Files + Send + Sync>,
    /// The same files with their blobs, and the store whose read files it shares; none for a reading of its own.
    shared: Option<(Arc<dyn Blobs + Send + Sync>, ReadFiles)>,
    /// Each path asked of, read, or `None` where no file is.
    read: FrozenBTreeMap<RepoPath, Box<Option<Arc<ReadFile>>>>,
    /// What reads a file the reading has not read, one file at a time.
    fresh: Mutex<Fresh>,
}

/// Where a file stands: a source file's language, package placement, test-module status,
/// and external/sibling `macro_rules!` digest, or a keyed file.
#[derive(Clone, PartialEq, Eq)]
enum Placed {
    Source(PlacedInfo),
    Keyed,
}

/// Package placement of a source file, used as part of the shared cache key.
#[derive(Clone, PartialEq, Eq)]
struct PlacedInfo {
    language: CodeLanguage,
    package: RepoDir,
    in_package: InPackage,
    krate: Option<CrateName>,
    in_test_mod: bool,
    macro_rules_digest: Digest,
}

/// Cached per-file `RawMacroDef`s discovered under one Rust package's `src/` tree.
type PackageMacroFiles = Arc<[(RepoPath, Arc<[RawMacroDef]>)]>;

/// What reads a file the first time it is asked for: the reading's
/// parsers, the packages its files were found in, and per-package cached
/// `macro_rules!` scans for the revision's files.
struct Fresh {
    parsing: Parsing,
    packages: Packages,
    pkg_macro_files: BTreeMap<RepoDir, PackageMacroFiles>,
    pkg_dep_macros: BTreeMap<RepoDir, Arc<[ScopedMacroDef]>>,
}

/// A file read once: a source file through its code language at its place
/// in its package, or a keyed file in its format, addressed whole or by a
/// key of the format. Only a reading makes one.
pub struct ReadFile {
    path: RepoPath,
    read: Read,
}

/// What a file read as.
enum Read {
    /// A source file of a code language, and where it stands.
    Source {
        source: Box<dyn SourceFile>,
        /// The folder of its package.
        package: RepoDir,
        /// Its path under that folder.
        in_package: InPackage,
        /// The crate its package's manifest names.
        krate: Option<CrateName>,
    },
    /// A file a row names an item in by a key.
    Keyed(KeyedFile),
}

/// A source file as its reading placed it: the folder of its package, its
/// path there, and the crate the package names.
pub(crate) struct PlacedSource<'f> {
    pub(crate) source: &'f dyn SourceFile,
    pub(crate) package: &'f RepoDir,
    pub(crate) in_package: &'f InPackage,
    pub(crate) krate: Option<&'f CrateName>,
}

/// An item of a read file, found by its name or key.
#[derive(Clone)]
pub struct ReadItem<'f> {
    file: &'f ReadFile,
    held: Held<'f>,
}

/// An item's contents for comparison across revisions, independent of its position.
#[derive(Debug, PartialEq, Eq)]
pub struct ItemContents(Contents);

#[derive(Debug, PartialEq, Eq)]
enum Contents {
    Source(Box<str>),
    Keyed(ShortHash),
}

/// Which item a read item is.
#[derive(Clone)]
enum Held<'f> {
    /// A source file's item, and its symbol.
    Source(&'f CodeItem, &'f Symbol),
    /// A keyed file's item, by its key.
    Keyed(KeyedItem<'f>),
}

/// The one name a read file knows an item by: a source item's symbol, or a
/// keyed file's key as its format writes it, a proto or outline name or a
/// JSON pointer. `Display` writes its spelling within its file.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct ItemName(ItemNameKind);

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
enum ItemNameKind {
    /// A source file's item.
    Symbol(Symbol),
    /// A keyed file's item.
    Key(Box<str>),
}

impl From<Symbol> for ItemName {
    fn from(symbol: Symbol) -> ItemName {
        todo!()
    }
}

#[cfg(test)]
impl ItemName {
    pub(crate) fn from_key(key: &str) -> ItemName {
        todo!()
    }
}

/// The one parser of each grammar a reading reads with, which only a
/// reading makes, so a file or a fragment of one is parsed only while its
/// file is read.
pub(crate) struct Parsing {
    rust: RefCell<Parser>,
    proto: RefCell<Parser>,
    /// The parser of each outline's language, made when its first file is read.
    outline: RefCell<BTreeMap<OutlineLanguage, Parser>>,
}

impl CodeFiles {
    /// The reading of the revision whose files are `files`, which has read
    /// nothing yet and reads from those files alone.
    #[must_use]
    pub fn new(files: Arc<dyn Files + Send + Sync>) -> CodeFiles {
        todo!()
    }

    /// The reading of the revision whose files are `files`, which has read
    /// nothing yet, reads from those files alone, and shares each file it
    /// reads with the readings over `store`, by its blob and place.
    #[must_use]
    pub fn shared(files: Arc<dyn Blobs + Send + Sync>, store: &ReadFiles) -> CodeFiles {
        todo!()
    }

    fn over(
        files: Arc<dyn Files + Send + Sync>,
        shared: Option<(Arc<dyn Blobs + Send + Sync>, ReadFiles)>,
    ) -> CodeFiles {
        todo!()
    }

    /// The file at `path`, read into the reading the first time it is
    /// asked for, or `None` when no file is there.
    ///
    /// # Errors
    /// The file is there and does not read, a directory above it does not
    /// list, or its package's manifest is there and does not read.
    pub fn read(&self, path: &RepoPath) -> Result<Option<&ReadFile>, Unreadable> {
        todo!()
    }

    /// The source file of `language` at `path`, read into the reading the
    /// first time it is asked for, or `None` when no file is there or
    /// `path` is no source file of `language`, which is then not read.
    ///
    /// # Errors
    /// As [`CodeFiles::read`].
    pub(crate) fn source(
        &self,
        path: &RepoPath,
        language: CodeLanguage,
    ) -> Result<Option<&ReadFile>, Unreadable> {
        todo!()
    }

    /// The file at `path` as `from` holds it, as when a person's edit is
    /// read before or after it: read as the reading reads a file, at its
    /// place in its package among the revision's files, and not kept; or
    /// `None` when `from` holds no file there.
    ///
    /// # Errors
    /// The file in `from` does not read, a directory above it does not
    /// list, or its package's manifest is there and does not read.
    pub fn read_in(
        &self,
        path: &RepoPath,
        from: &dyn Files,
    ) -> Result<Option<ReadFile>, Unreadable> {
        todo!()
    }

    /// The revision's files, which the reading reads from.
    #[must_use]
    pub fn files(&self) -> &dyn Files {
        todo!()
    }

    /// The file at `path` as it was read, or `None` when it was not asked
    /// for or no file is there.
    #[must_use]
    pub fn file(&self, path: &RepoPath) -> Option<&ReadFile> {
        todo!()
    }

    /// The source item of the package in `package` whose definition path is `path`, as
    /// [`ReadItem::rust_path`] writes it: the item of the longest module prefix whose file
    /// (`src/a/b.rs` or `src/a/b/mod.rs`, for none the library's root `src/lib.rs` before the
    /// binary's `src/main.rs`) holds the rest as a symbol.
    ///
    /// # Errors
    /// A file it tries is there and does not read.
    pub fn item_at(
        &self,
        package: &RepoDir,
        path: &str,
    ) -> Result<Option<ReadItem<'_>>, Unreadable> {
        todo!()
    }

    /// The source item of the target rooted at `root` (relative to `package`, such as
    /// `src/lib.rs`, `src/main.rs`, `tests/behavior.rs`, or `tests/behavior/main.rs`) whose
    /// definition path is `path`. Returns `Ok(None)` when `root` itself does not exist in
    /// `package`. Submodules are entered only when the enclosing file declares an out-of-line
    /// `mod` for them, preventing leaks across peer targets that share a directory.
    ///
    /// # Errors
    /// A file it tries is there and does not read.
    pub fn item_at_root(
        &self,
        package: &RepoDir,
        root: &RepoPath,
        path: &str,
    ) -> Result<Option<ReadItem<'_>>, Unreadable> {
        todo!()
    }

    /// What the `use` items and `extern crate` renames of the Rust text
    /// `text` bring in, wherever they stand in it, read as a file's are.
    #[must_use]
    pub fn imports(&self, text: &str) -> Vec<CodeImport> {
        todo!()
    }

    /// The source item of `key`, the first of two its file declares under
    /// one symbol, when its file was read.
    #[must_use]
    pub fn item(&self, key: &ItemKey) -> Option<&CodeItem> {
        todo!()
    }

    /// The item when both it and its enclosing items in the file are unconditional.
    /// Whether a different file loads this file is a separate module resolution.
    #[must_use]
    pub fn unconditional_item(&self, key: &ItemKey) -> Option<&CodeItem> {
        todo!()
    }

    /// The methods `#[facts(of = ...)]` writes for the `const` or `fn` at `key` of a non-test
    /// trait of facts, by the derive's own naming rule, each read as the item it is in the impl
    /// of the type its attribute names, with that type's path, which reads where `key` stands.
    /// A fact has no value apart from a kind, so code reads it through such a method.
    pub fn facts_accessors<'a>(
        &'a self,
        key: &'a ItemKey,
    ) -> impl Iterator<Item = (&'a TypePath, &'a CodeItem)> {
        todo!()
    }

    fn self_values(&self, key: &ItemKey) -> Option<&SelfValues> {
        todo!()
    }

    /// Beyond the written derives, `PartialEq` and `Eq` when the foundation's `Is` derive
    /// seals an unconditional, non-generic enum in this newtype without `no_eq`.
    pub fn generated_traits(&self, key: &ItemKey) -> impl Iterator<Item = &'static str> {
        todo!()
    }

    /// Same-type inherent constants on a plain top-level type in its own file.
    /// Values built by the foundation's Is derive require a matching path dependency.
    pub fn self_constants(&self, key: &ItemKey) -> impl Iterator<Item = &(CodeIdent, Visibility)> {
        todo!()
    }

    /// Nullary inherent functions returning the plain type at `key`. The reach is
    /// relative to its defining module. A result at `crate::Type` belongs to
    /// that type only when its declaration is at the crate root.
    pub fn self_factories(
        &self,
        key: &ItemKey,
        at_root: bool,
    ) -> impl Iterator<Item = (&CodeIdent, Visibility)> {
        todo!()
    }

    /// An alias of another library under the derive's crate name proves nothing.
    fn takes_foundation(&self, key: &ItemKey) -> Option<bool> {
        todo!()
    }

    /// The folder of the package a source file at `path` stands in, reading the file if needed.
    ///
    /// # Errors
    /// As [`CodeFiles::read`].
    pub fn package_of(&self, path: &RepoPath) -> Result<Option<RepoDir>, Unreadable> {
        todo!()
    }
}

impl Fresh {
    /// Ensures `path` is in `reading.read` and returns it, while already holding the `fresh` lock.
    fn ensure<'r>(
        &mut self,
        reading: &'r Reading,
        path: &RepoPath,
    ) -> Result<Option<&'r ReadFile>, Unreadable> {
        todo!()
    }

    /// Reads `path` directly from `from` (uncached), resolving its package placement against `from`
    /// and scanning external/sibling macros only for macro invocations actually present in `path`.
    fn read_from(
        &mut self,
        reading: &Reading,
        from: &dyn Files,
        path: &RepoPath,
    ) -> Result<Option<ReadFile>, Unreadable> {
        todo!()
    }

    /// The file at `path` among `reading`'s files, read and parsed, or the
    /// one a reading over the same store read of its blob and place; or
    /// `None` when no file is there.
    fn read(
        &mut self,
        reading: &Reading,
        path: &RepoPath,
    ) -> Result<Option<Arc<ReadFile>>, Unreadable> {
        todo!()
    }

    /// Where the file at `path` among `reading`'s files stands, along with its external/sibling
    /// macro environment when it is a Rust source file.
    fn placed(
        &mut self,
        reading: &Reading,
        path: &RepoPath,
    ) -> Result<(Placed, Option<MacroEnv>), Unreadable> {
        todo!()
    }

    /// Collects external and sibling `macro_rules!` definitions for `own_path` on `reading.files`,
    /// reusing per-package dependency caches and `ReadFiles` per-blob caches.
    fn macro_env_cached(
        &mut self,
        files: &dyn Files,
        shared: Option<(&dyn Blobs, &ReadFiles)>,
        package: &RepoDir,
        own_krate: Option<&CrateName>,
        own_path: &RepoPath,
    ) -> Result<MacroEnv, Unreadable> {
        todo!()
    }

    /// Collects external and sibling `macro_rules!` definitions for an uncached `read_in` call,
    /// filtering dependency and sibling scans to crates/modules actually referenced by `called`.
    fn macro_env_uncached(
        &mut self,
        ctx: &MacroScanCtx<'_>,
        packages: &mut Packages,
        package: &RepoDir,
        own_krate: Option<&CrateName>,
        own_path: &RepoPath,
        called: &CalledMacros,
    ) -> Result<MacroEnv, Unreadable> {
        todo!()
    }

    /// Scans `package/src/**/*.rs` for non-test files containing `macro_rules!` definitions.
    fn package_macro_files(
        &mut self,
        ctx: &MacroScanCtx<'_>,
        package: &RepoDir,
    ) -> Result<PackageMacroFiles, Unreadable> {
        todo!()
    }

    /// Scans `src_dir/**/*.rs` for non-test files containing `macro_rules!` definitions, optionally
    /// limiting to files whose module stem appears in `only_stems`.
    fn dir_macro_files_filtered(
        &mut self,
        ctx: &MacroScanCtx<'_>,
        package: &RepoDir,
        src_dir: &RepoDir,
        only_stems: Option<&BTreeSet<Box<str>>>,
    ) -> Result<PackageMacroFiles, Unreadable> {
        todo!()
    }

    /// Reads `RawMacroDef`s from one `.rs` file, reusing `ReadFiles`'s per-blob or content-hash
    /// cache when available. Ignores unrelated non-UTF-8 files so they never poison valid reads.
    fn file_macro_defs(
        &mut self,
        ctx: &MacroScanCtx<'_>,
        path: &RepoPath,
    ) -> Result<Arc<[RawMacroDef]>, Unreadable> {
        todo!()
    }

    /// As [`Fresh::in_test_module`], over `files` and with no item read: whether every out-of-line
    /// `mod` declaration that loads `in_package` under `package` in `files` is `#[cfg(test)]`, or
    /// stands in a file that is itself loaded as test code.
    fn in_test_module_in(
        &self,
        files: &dyn Files,
        package: &RepoDir,
        in_package: &InPackage,
    ) -> Result<bool, Unreadable> {
        todo!()
    }

    /// Whether every enclosing out-of-line `mod` declaration that loads `in_package` in `package`
    /// is test code (such as `#[cfg(test)] mod tests;`).
    fn in_test_module(
        &mut self,
        reading: &Reading,
        package: &RepoDir,
        in_package: &InPackage,
    ) -> Result<bool, Unreadable> {
        todo!()
    }

    /// The file at `path` among `files`, placed as `placed`, or `None` when
    /// no file is there: the one place a file becomes a [`ReadFile`]. A
    /// source file is read as [`SourceText`]; a keyed file is read as its
    /// format says.
    fn file(
        &mut self,
        files: &dyn Files,
        path: &RepoPath,
        placed: Placed,
        macros: Option<&MacroEnv>,
    ) -> Result<Option<ReadFile>, Unreadable> {
        todo!()
    }
}

/// Shared parameters threaded through macro file scans.
struct MacroScanCtx<'a> {
    files: &'a dyn Files,
    shared: Option<(&'a dyn Blobs, &'a ReadFiles)>,
    hash_store: Option<&'a ReadFiles>,
    use_cache: bool,
}

fn collect_dep_scoped(
    krate: &str,
    dep_files: &[(RepoPath, Arc<[RawMacroDef]>)],
    out: &mut Vec<ScopedMacroDef>,
) {
    todo!()
}

fn collect_sibling_scoped(
    own_files: &[(RepoPath, Arc<[RawMacroDef]>)],
    own_path: &RepoPath,
    own_krate: Option<&CrateName>,
    out: &mut Vec<ScopedMacroDef>,
) {
    todo!()
}

/// Returns the `src/` directory to scan for sibling macros of `own_path`: `package/src` when
/// `package` holds `Cargo.toml`, or the nearest ancestor `.../src` folder for directories without
/// a manifest (such as `.fair/skeleton/<crate>/src/`). Never scans `RepoDir::TOP`.
fn sibling_src_dir(
    files: &dyn Files,
    package: &RepoDir,
    own_path: &RepoPath,
) -> Result<Option<RepoDir>, Unreadable> {
    todo!()
}

/// Derives the Rust module stem of a `.rs` file path (`src/helpers.rs` -> `"helpers"`,
/// `src/helpers/mod.rs` -> `"helpers"`).
fn file_mod_stem(path: &RepoPath) -> Option<String> {
    todo!()
}

/// A code file's text: the reading's one read of a source file, which its parser reads in turn.
pub struct SourceText(pub String);

impl Format for SourceText {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<SourceText, Fault> {
        todo!()
    }
}

impl ReadFile {
    /// Its repository path.
    #[must_use]
    pub(crate) fn path(&self) -> &RepoPath {
        todo!()
    }

    /// The item `name` finds here: in a source file, the item whose symbol
    /// `name` spells, read by [`Symbol`]'s grammar, else the first whose
    /// steps, as written or through a type, end with it; in a proto, Python,
    /// Java, Kotlin, C++ or TypeScript file, the item whose steps are the
    /// name's, read by the file's separator, else the first whose steps end
    /// with them; in a JSON file, the value at the
    /// pointer. `None` when the file holds no such item.
    #[must_use]
    pub fn find(&self, name: &Cell) -> Option<ReadItem<'_>> {
        todo!()
    }

    /// The item this file knows by `name`, as [`ReadItem::name`] gave it.
    #[must_use]
    pub fn item(&self, name: &ItemName) -> Option<ReadItem<'_>> {
        todo!()
    }

    /// The whole file's hash.
    #[must_use]
    pub fn hash(&self) -> ShortHash {
        todo!()
    }

    /// The items of a source file, or `None` for a keyed file.
    #[must_use]
    pub fn items(&self) -> Option<&CodeItems> {
        todo!()
    }

    /// The raw source text of a source file, or `None` for a keyed file.
    #[must_use]
    pub fn text(&self) -> Option<&str> {
        todo!()
    }

    /// A source file's text with function bodies replaced by stubs, or `None` for a keyed file.
    #[must_use]
    pub fn stub(&self) -> Option<StubText> {
        todo!()
    }

    /// Whether this source file still carries the skeleton-seeded stub marker.
    #[must_use]
    pub fn is_skeleton_stub(&self) -> bool {
        todo!()
    }

    /// A source file's text marked with [`SKELETON_STUB_MARKER`] for seeding a missing module file.
    #[must_use]
    pub fn seeded_stub(&self) -> Option<StubText> {
        todo!()
    }

    /// Comment lines in this source file that cite a path existing in `files` inside a folder
    /// [`fair_base::KeptFolder`] names, reading each path token from the repository top or
    /// resolved against `from`. Empty for a keyed file.
    ///
    /// # Errors
    /// A directory or file in `files` does not read.
    pub fn kept_citations(
        &self,
        from: &RepoDir,
        files: &dyn Files,
    ) -> Result<Vec<KeptCitation>, Unreadable> {
        todo!()
    }

    /// Stable digest of `slice` (`Production`, `Test`, or `Comments`) for a source file,
    /// or `None` for a keyed file.
    #[must_use]
    pub fn slice_digest(&self, slice: SourceSlice) -> Option<Digest> {
        todo!()
    }

    /// Whether `self` and `other` have identical normalized tokens in `slice`.
    /// Returns `false` for keyed files or when either file has a parse error in `slice`
    /// unless their raw texts are identical.
    #[must_use]
    pub fn same_slice(&self, other: &ReadFile, slice: SourceSlice) -> bool {
        todo!()
    }

    /// Whether `self` and `other` have identical normalized comments and literal doc attributes
    /// outside test code. Returns `false` for keyed files or when either file has a parse error
    /// unless their raw texts are identical.
    #[must_use]
    pub fn same_production_comments(&self, other: &ReadFile) -> bool {
        todo!()
    }

    /// Whether `self` and `other` have identical `Production` and `Test` tokens (only
    /// comments or formatting differ).
    #[must_use]
    pub fn same_code(&self, other: &ReadFile) -> bool {
        todo!()
    }

    /// Whether `self` and `other` have identical executable logic and test tokens, allowing
    /// changes to comments, formatting, clap CLI `///` doc comments, and clap help-only
    /// attributes (`about`, `long_about`, `help`, `long_help`, `before_help`, `after_help`).
    #[must_use]
    pub fn same_non_help_code(&self, other: &ReadFile) -> bool {
        todo!()
    }

    /// Whether this Rust source file defines at least one `clap` derive item (`Parser`, `Args`,
    /// `Subcommand`, or `ValueEnum`) outside test code.
    #[must_use]
    pub fn has_clap_cli(&self) -> bool {
        todo!()
    }

    /// Clap CLI help entries (`///` docs and help attributes) extracted from this source file.
    #[must_use]
    pub fn clap_help(&self) -> &[crate::ClapHelpItem] {
        todo!()
    }

    /// Strips comments in `scope` from this source file, returning the removed comments in
    /// source order alongside the cleaned source text. When `since` is `Some`, preserves
    /// standing comments present in `since` and removes only added or edited ones. Returns
    /// `None` for a keyed file (or when `since` is a keyed file).
    #[must_use]
    pub fn strip_comments(
        &self,
        scope: CommentScope,
        since: Option<&ReadFile>,
    ) -> Option<StrippedComments> {
        todo!()
    }

    /// Source text with `#![cfg(test)]` files and `#[cfg(test)]` items, fields, variants,
    /// initializers, statements, and expressions blanked out while preserving line numbers.
    /// Returns `None` for a keyed file.
    #[must_use]
    pub fn strip_cfg_test(&self) -> Option<String> {
        todo!()
    }

    /// Non-test inherent accessor methods generated by `#[facts(of = ...<type_name>)]` traits
    /// in this source file, in source order. Empty for a keyed file.
    pub fn facts_methods_for<'a>(
        &'a self,
        type_name: &'a str,
    ) -> impl Iterator<Item = &'a FactsMethod> {
        todo!()
    }

    /// Non-test proc-macro exports declared in this source file, in source order. Empty for a
    /// keyed file.
    #[must_use]
    pub fn proc_macro_exports(&self) -> &[ProcMacroExport] {
        todo!()
    }

    /// The folder of the package a source file stands in, the nearest
    /// above it that holds its language's manifest.
    pub(crate) fn package_dir(&self) -> Option<&RepoDir> {
        todo!()
    }

    /// The source file, when it is one.
    pub(crate) fn source_file(&self) -> Option<&dyn SourceFile> {
        todo!()
    }

    /// A source file of `language` as its reading placed it.
    pub(crate) fn placed(&self, language: CodeLanguage) -> Option<PlacedSource<'_>> {
        todo!()
    }

    /// The source item of `symbol`, the first of two that share it.
    fn of_symbol(&self, symbol: &Symbol) -> Option<ReadItem<'_>> {
        todo!()
    }
}

impl<'f> ReadItem<'f> {
    /// The name its file knows it by.
    #[must_use]
    pub fn name(&self) -> ItemName {
        todo!()
    }

    /// Its key across a code root, for an item of a source file.
    #[must_use]
    pub fn key(&self) -> Option<ItemKey> {
        todo!()
    }

    /// Its exact Rust source including outer attributes, or the content hash of a keyed item.
    #[must_use]
    pub fn contents(&self) -> ItemContents {
        todo!()
    }

    /// The hash a row stamps, using the normalized fingerprint for Rust.
    #[must_use]
    pub fn hash(&self) -> ShortHash {
        todo!()
    }

    /// A hash of its code that comments and a reflow of its layout leave as it is, for a reader that asks whether someone should look at it again.
    #[must_use]
    pub fn reflow_hash(&self) -> ShortHash {
        todo!()
    }

    /// The folder of its package and its definition path in that package's crate, its file's
    /// module then its symbol (`ties::stamp::Stamp::lags`), which [`CodeFiles::item_at`] reads
    /// back; `None` for a keyed file's item.
    #[must_use]
    pub fn rust_path(&self) -> Option<(&'f RepoDir, String)> {
        todo!()
    }

    /// What it states, as its file's reading kept it: for an item its
    /// format states nothing of, its name and line, or a JSON value's pointer.
    #[must_use]
    pub fn facts(&self) -> ItemFacts {
        todo!()
    }

    /// The line its file declares it on, counted from one, where its own name
    /// or first token is: `None` for a JSON value, which a pointer names with no line,
    /// and for a Rust item with no token.
    #[must_use]
    pub fn line(&self) -> Option<NonZeroU32> {
        todo!()
    }

    /// The source item it is, for an item of a source file.
    #[must_use]
    pub fn code(&self) -> Option<&'f CodeItem> {
        todo!()
    }
}

impl<'f> Held<'f> {
    /// A source file's item, named by its symbol.
    fn of(item: &'f CodeItem) -> Option<Held<'f>> {
        todo!()
    }
}

impl fmt::Display for ItemName {
    /// Its spelling within its file.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

impl Parsing {
    /// The parsers of a new reading.
    fn new() -> Parsing {
        todo!()
    }

    /// The parse of Rust source.
    pub(crate) fn rust(&self, src: &str) -> Option<Tree> {
        todo!()
    }

    /// The parse of a proto file.
    pub(crate) fn proto(&self, src: &str) -> Option<Tree> {
        todo!()
    }

    /// The parse of a file of the outline's language `language`.
    pub(crate) fn outline(&self, language: OutlineLanguage, src: &str) -> Option<Tree> {
        todo!()
    }
}

/// A parser of `grammar`. One whose grammar does not load parses nothing,
/// so its files read as holding no items.
fn parser(grammar: &Language) -> Parser {
    todo!()
}

#[expect(
    clippy::disallowed_methods,
    reason = "the one parse, through a reading's own parser"
)]
fn parse(parser: &mut Parser, src: &str) -> Option<Tree> {
    todo!()
}

/// A reading as a test makes it, as the owner of the revision it reads.
#[cfg(test)]
pub(crate) mod testing {
    use std::sync::Arc;

    use super::{CodeFiles, Files};

    #[expect(
        clippy::disallowed_methods,
        reason = "a test owns the revision it reads"
    )]
    pub(crate) fn reading(files: impl Files + 'static) -> CodeFiles {
        todo!()
    }
}
