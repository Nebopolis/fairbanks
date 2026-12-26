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
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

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
        Recent(Vec::new())
    }
}

impl<K: PartialEq, V: Clone> Recent<K, V> {
    /// How many keys of a path it keeps.
    const KEEP: usize = 2;

    /// The value of `key`, which becomes the latest.
    fn get(&mut self, key: &K) -> Option<V> {
        let at = self.0.iter().position(|(held, _)| held == key)?;
        let kept = self.0.remove(at);
        let value = kept.1.clone();
        self.0.insert(0, kept);
        Some(value)
    }

    /// Keeps `value` as the latest, under `key`.
    fn put(&mut self, key: K, value: V) {
        self.0.retain(|(held, _)| *held != key);
        self.0.insert(0, (key, value));
        self.0.truncate(Self::KEEP);
    }
}

impl ReadFiles {
    /// How many files readings over it have read and parsed.
    #[must_use]
    pub fn files_read(&self) -> u64 {
        self.shelf().read
    }

    /// Drops what it keeps of each path `tree` holds no file at, so it
    /// holds only paths a recent tree has.
    ///
    /// # Errors
    /// `tree` does not read.
    pub fn prune(&self, tree: &dyn Files) -> Result<(), Unreadable> {
        let paths: BTreeSet<RepoPath> = {
            let held = self.shelf();
            (held
                .files
                .keys()
                .chain(held.crates.keys())
                .chain(held.macro_defs.keys()))
            .cloned()
            .collect()
        };
        let mut gone = Vec::new();
        for path in paths {
            if !tree.is_file(&path)? {
                gone.push(path);
            }
        }
        let mut held = self.shelf();
        for path in &gone {
            held.files.remove(path);
            held.crates.remove(path);
            held.macro_defs.remove(path);
        }
        if held.macro_defs.is_empty() {
            held.macro_defs_by_hash.clear();
        }
        Ok(())
    }

    fn shelf(&self) -> std::sync::MutexGuard<'_, Shelf> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The file at `path` of `blob` placed as `placed`, when a reading read it.
    fn file(&self, path: &RepoPath, blob: &BlobId, placed: &Placed) -> Option<Arc<ReadFile>> {
        let mut held = self.shelf();
        let key = (blob.clone(), placed.clone());
        held.files.get_mut(path)?.get(&key)
    }

    /// Keeps `file`, read at `path` from `blob` and placed as `placed`.
    fn keep(&self, path: &RepoPath, blob: BlobId, placed: Placed, file: Arc<ReadFile>) {
        let mut held = self.shelf();
        held.read = held.read.saturating_add(1);
        (held.files.entry(path.clone()).or_default()).put((blob, placed), file);
    }

    /// The crate the manifest at `path` of `blob` names, when a reading read it.
    pub(crate) fn crate_of(&self, path: &RepoPath, blob: &BlobId) -> Option<NamedCrate> {
        self.shelf().crates.get_mut(path)?.get(blob)
    }

    /// Keeps `named` as the crate the manifest at `path` of `blob` names.
    pub(crate) fn keep_crate(&self, path: &RepoPath, blob: BlobId, named: NamedCrate) {
        (self.shelf().crates.entry(path.clone()).or_default()).put(blob, named);
    }

    /// Cached `macro_rules!` definitions extracted from `path` at `blob`, when already read.
    fn macro_defs_of(&self, path: &RepoPath, blob: &BlobId) -> Option<Arc<[RawMacroDef]>> {
        self.shelf().macro_defs.get_mut(path)?.get(blob)
    }

    /// Keeps `defs` extracted from `path` at `blob`.
    fn keep_macro_defs(&self, path: &RepoPath, blob: BlobId, defs: Arc<[RawMacroDef]>) {
        (self.shelf().macro_defs.entry(path.clone()).or_default()).put(blob, defs);
    }

    /// Cached `macro_rules!` definitions by source text digest for uncached `read_in` calls.
    fn macro_defs_of_hash(&self, hash: Digest) -> Option<Arc<[RawMacroDef]>> {
        self.shelf().macro_defs_by_hash.get(&hash).cloned()
    }

    /// Keeps `defs` extracted from source text hashing to `hash`.
    fn keep_macro_defs_hash(&self, hash: Digest, defs: Arc<[RawMacroDef]>) {
        let mut held = self.shelf();
        if held.macro_defs_by_hash.len() >= MAX_HASHED_MACRO_DEFS {
            held.macro_defs_by_hash.clear();
        }
        held.macro_defs_by_hash.insert(hash, defs);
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

/// What the reading finds of a file it has not read.
enum Found {
    /// The file as another reading over the same store read it, or that no file is there.
    Read(Option<Arc<ReadFile>>),
    /// The file, still to parse.
    Placed(Unparsed),
}

/// A file at its place, whose parse reads no other file.
struct Unparsed {
    path: RepoPath,
    /// The blob the store keeps it by, where the reading shares one.
    blob: Option<BlobId>,
    placed: Placed,
    macros: Option<MacroEnv>,
}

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
        ItemName(ItemNameKind::Symbol(symbol))
    }
}

#[cfg(test)]
impl ItemName {
    pub(crate) fn from_key(key: &str) -> ItemName {
        ItemName(ItemNameKind::Key(key.into()))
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
        CodeFiles::over(files, None)
    }

    /// The reading of the revision whose files are `files`, which has read
    /// nothing yet, reads from those files alone, and shares each file it
    /// reads with the readings over `store`, by its blob and place.
    #[must_use]
    pub fn shared(files: Arc<dyn Blobs + Send + Sync>, store: &ReadFiles) -> CodeFiles {
        let own: Arc<dyn Files + Send + Sync> = Arc::clone(&files) as _;
        CodeFiles::over(own, Some((files, store.clone())))
    }

    fn over(
        files: Arc<dyn Files + Send + Sync>,
        shared: Option<(Arc<dyn Blobs + Send + Sync>, ReadFiles)>,
    ) -> CodeFiles {
        CodeFiles(Arc::new(Reading {
            files,
            shared,
            read: FrozenBTreeMap::new(),
            fresh: Mutex::new(Fresh {
                parsing: Parsing::new(),
                packages: Packages::default(),
                pkg_macro_files: BTreeMap::new(),
                pkg_dep_macros: BTreeMap::new(),
            }),
        }))
    }

    /// The file at `path`, read into the reading the first time it is
    /// asked for, or `None` when no file is there.
    ///
    /// # Errors
    /// The file is there and does not read, a directory above it does not
    /// list, or its package's manifest is there and does not read.
    pub fn read(&self, path: &RepoPath) -> Result<Option<&ReadFile>, Unreadable> {
        let reading: &Reading = &self.0;
        if let Some(read) = reading.read.get(path) {
            return Ok(read.as_deref());
        }
        let mut fresh = (reading.fresh.lock()).unwrap_or_else(PoisonError::into_inner);
        fresh.ensure(reading, path)
    }

    /// Reads each of `paths` into the reading as [`CodeFiles::read`] reads
    /// one, their parses run by `each`, which runs a job for each number
    /// below a count. A file that does not read stays unread, and the next
    /// ask of it says why.
    pub fn read_each(
        &self,
        paths: impl IntoIterator<Item = RepoPath>,
        each: fn(usize, &(dyn Fn(usize) + Sync)),
    ) {
        let reading: &Reading = &self.0;
        let mut fresh = (reading.fresh.lock()).unwrap_or_else(PoisonError::into_inner);
        let mut unparsed = Vec::new();
        for path in paths {
            if reading.read.get(&path).is_some() {
                continue;
            }
            match fresh.find(reading, &path) {
                Ok(Found::Read(file)) => {
                    reading.read.insert(path, Box::new(file));
                }
                Ok(Found::Placed(file)) => unparsed.push((file, OnceLock::new())),
                Err(_) => {}
            }
        }
        each(unparsed.len(), &|nth| {
            let (file, read) = &unparsed[nth];
            let _ = read.set(file.parse(reading, &Parsing::new()));
        });
        for (file, read) in unparsed {
            if let Some(Ok(read)) = read.into_inner() {
                reading.read.insert(file.path, Box::new(read));
            }
        }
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
        if CodeLanguage::of_source(path) != Some(language) {
            return Ok(None);
        }
        self.read(path)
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
        let mut fresh = (self.0.fresh.lock()).unwrap_or_else(PoisonError::into_inner);
        fresh.read_from(&self.0, from, path)
    }

    /// The revision's files, which the reading reads from.
    #[must_use]
    pub fn files(&self) -> &dyn Files {
        &*self.0.files
    }

    /// The file at `path` as it was read, or `None` when it was not asked
    /// for or no file is there.
    #[must_use]
    pub fn file(&self, path: &RepoPath) -> Option<&ReadFile> {
        self.0.read.get(path)?.as_deref()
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
        if let Ok(lib) = "src/lib.rs".parse::<RepoPath>()
            && let Some(item) = self.item_at_root(package, &lib, path)?
        {
            return Ok(Some(item));
        }
        if let Ok(bin) = "src/main.rs".parse::<RepoPath>()
            && let Some(item) = self.item_at_root(package, &bin, path)?
        {
            return Ok(Some(item));
        }
        Ok(None)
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
        let Some(mut current) = self.read(&package.join(root))? else {
            return Ok(None);
        };
        let mut dir: Option<String> = root.as_str().rsplit_once('/').map(|(d, _)| d.to_owned());
        let steps: Vec<&str> = (path.split("::"))
            .take_while(|step| {
                !step.is_empty() && step.chars().all(|c| c.is_alphanumeric() || c == '_')
            })
            .collect();
        let mut at = 0usize;
        loop {
            if at < steps.len()
                && let Some(items) = current.items()
            {
                let matched = (1..=(steps.len() - at)).find_map(|len| {
                    // Only descend into a module file when further path steps remain after it.
                    path.splitn(at + len + 1, "::").nth(at + len)?;
                    let sym = steps[at..at + len].join("::").parse::<Symbol>().ok()?;
                    items
                        .declared()
                        .any(|item| item.is_outline_module() && item.symbol() == Some(&sym))
                        .then_some(len)
                });
                if let Some(len) = matched {
                    let under = steps[at..at + len].join("/");
                    let next_dir = match &dir {
                        Some(base) => format!("{base}/{under}"),
                        None => under,
                    };
                    let mut next_read = None;
                    for file in [format!("{next_dir}.rs"), format!("{next_dir}/mod.rs")] {
                        let Ok(rel) = file.parse::<RepoPath>() else {
                            continue;
                        };
                        if let Some(read) = self.read(&package.join(&rel))? {
                            next_read = Some(read);
                            break;
                        }
                    }
                    if let Some(read) = next_read {
                        current = read;
                        dir = Some(next_dir);
                        at += len;
                        continue;
                    }
                }
            }
            let Some(rest) = path.splitn(at + 1, "::").nth(at) else {
                return Ok(None);
            };
            let Ok(symbol) = rest.parse::<Symbol>() else {
                return Ok(None);
            };
            return Ok(current.item(&ItemName::from(symbol)));
        }
    }

    /// What the `use` items and `extern crate` renames of the Rust text
    /// `text` bring in, wherever they stand in it, read as a file's are.
    #[must_use]
    pub fn imports(&self, text: &str) -> Vec<CodeImport> {
        let fresh = (self.0.fresh.lock()).unwrap_or_else(PoisonError::into_inner);
        super::rust::imports(text, &fresh.parsing)
    }

    /// The source item of `key`, the first of two its file declares under
    /// one symbol, when its file was read.
    #[must_use]
    pub fn item(&self, key: &ItemKey) -> Option<&CodeItem> {
        self.file(key.path())?.items()?.item(key.symbol())
    }

    /// The item when both it and its enclosing items in the file are unconditional.
    /// Whether a different file loads this file is a separate module resolution.
    #[must_use]
    pub fn unconditional_item(&self, key: &ItemKey) -> Option<&CodeItem> {
        let items = self.file(key.path())?.items()?;
        let address = items.address(key.symbol())?;
        let item = items.at(address)?;
        let mut parent = address.owner();
        while let Some(at) = parent {
            if !items.at(&at)?.unconditional() {
                return None;
            }
            parent = at.owner();
        }
        item.unconditional().then_some(item)
    }

    /// The methods `#[facts(of = ...)]` writes for the `const` or `fn` at `key` of a non-test
    /// trait of facts, by the derive's own naming rule, each read as the item it is in the impl
    /// of the type its attribute names, with that type's path, which reads where `key` stands.
    /// A fact has no value apart from a kind, so code reads it through such a method.
    pub fn facts_accessors<'a>(
        &'a self,
        key: &'a ItemKey,
    ) -> impl Iterator<Item = (&'a TypePath, &'a CodeItem)> {
        (self.file(key.path()).and_then(ReadFile::items).into_iter())
            .flat_map(|items| items.facts_accessors(key.symbol()))
    }

    fn self_values(&self, key: &ItemKey) -> Option<&SelfValues> {
        self.file(key.path())?
            .items()?
            .self_values
            .get(key.symbol())
    }

    /// Beyond the written derives, `PartialEq` and `Eq` when the foundation's `Is` derive
    /// seals an unconditional, non-generic enum in this newtype without `no_eq`.
    pub fn generated_traits(&self, key: &ItemKey) -> impl Iterator<Item = &'static str> {
        let equality = self.self_values(key).is_some_and(|v| v.equality)
            && self.takes_foundation(key) == Some(true);
        ["PartialEq", "Eq"].into_iter().filter(move |_| equality)
    }

    /// Same-type inherent constants on a plain top-level type in its own file.
    /// Values built by the foundation's Is derive require a matching path dependency.
    pub fn self_constants(&self, key: &ItemKey) -> impl Iterator<Item = &(CodeIdent, Visibility)> {
        let values = self.self_values(key);
        let known =
            values.is_some_and(|v| !v.built.is_empty()) && self.takes_foundation(key) == Some(true);
        values.into_iter().flat_map(move |v| {
            v.declared
                .iter()
                .chain(v.built.iter().filter(move |_| known))
        })
    }

    /// Nullary inherent functions returning the plain type at `key`. The reach is
    /// relative to its defining module. A result at `crate::Type` belongs to
    /// that type only when its declaration is at the crate root.
    pub fn self_factories(
        &self,
        key: &ItemKey,
        at_root: bool,
    ) -> impl Iterator<Item = (&CodeIdent, Visibility)> {
        self.self_values(key)
            .into_iter()
            .flat_map(|values| &values.factories)
            .filter(move |factory| at_root || !factory.root_only)
            .map(|factory| (&factory.name, factory.reach))
    }

    /// An alias of another library under the derive's crate name proves nothing.
    fn takes_foundation(&self, key: &ItemKey) -> Option<bool> {
        let dir = self.file(key.path())?.package_dir()?;
        let mut fresh = self.0.fresh.lock().unwrap_or_else(PoisonError::into_inner);
        let deps = fresh
            .packages
            .path_dependencies(self.files(), dir, true)
            .ok()??;
        let mut found = deps.iter().filter(|(name, _)| name.as_str() == "fair_base");
        let (name, at) = found.next()?;
        let named = fresh
            .packages
            .named_crate(self.files(), None, CodeLanguage::RUST, at)
            .ok()?;
        Some(
            found.next().is_none()
                && named.library.as_ref() == Some(name)
                && named.package.as_ref() == Some(name),
        )
    }

    /// The folder of the package a source file at `path` stands in, reading the file if needed.
    ///
    /// # Errors
    /// As [`CodeFiles::read`].
    pub fn package_of(&self, path: &RepoPath) -> Result<Option<RepoDir>, Unreadable> {
        Ok(self
            .read(path)?
            .and_then(|file| file.package_dir().cloned()))
    }
}

impl Fresh {
    /// Ensures `path` is in `reading.read` and returns it, while already holding the `fresh` lock.
    fn ensure<'r>(
        &mut self,
        reading: &'r Reading,
        path: &RepoPath,
    ) -> Result<Option<&'r ReadFile>, Unreadable> {
        if let Some(read) = reading.read.get(path) {
            return Ok(read.as_deref());
        }
        let file = self.read(reading, path)?;
        Ok(reading.read.insert(path.clone(), Box::new(file)).as_deref())
    }

    /// Reads `path` directly from `from` (uncached), resolving its package placement against `from`
    /// and scanning external/sibling macros only for macro invocations actually present in `path`.
    fn read_from(
        &mut self,
        reading: &Reading,
        from: &dyn Files,
        path: &RepoPath,
    ) -> Result<Option<ReadFile>, Unreadable> {
        let Some(language) = CodeLanguage::of_source(path) else {
            return match KeyedFile::read(from, path, &self.parsing)? {
                Some(data) => Ok(Some(ReadFile {
                    path: path.clone(),
                    read: Read::Keyed(data),
                })),
                None => Ok(None),
            };
        };
        let Some(text) = present(path, from.read_as::<SourceText>(path)?)? else {
            return Ok(None);
        };
        let mut temp_packages = Packages::default();
        let (from_pkg, from_in_pkg) = temp_packages.of(from, language, path)?;
        let from_has_manifest = from.is_file(&from_pkg.join(&language.manifest()))?;
        let (package, in_package, krate, use_reading_pkgs) = if from_has_manifest {
            let krate = temp_packages
                .named_crate(from, None, language, &from_pkg)?
                .library;
            (from_pkg, from_in_pkg, krate, false)
        } else {
            let (pkg, in_pkg) = self.packages.of(&*reading.files, language, path)?;
            let shared =
                (reading.shared.as_ref()).map(|(blobs, store)| (&**blobs as &dyn Blobs, store));
            let krate = self
                .packages
                .named_crate(&*reading.files, shared, language, &pkg)?
                .library;
            (pkg, in_pkg, krate, true)
        };
        let (in_test_mod, env) = if language.is_rust() {
            let in_test_mod = if use_reading_pkgs {
                self.in_test_module(reading, &package, &in_package)?
            } else {
                self.in_test_module_in(from, &package, &in_package)?
            };
            let called = scan_called_macros(&text.0, &self.parsing);
            let env = if called.any {
                let ctx = MacroScanCtx {
                    files: if use_reading_pkgs {
                        &*reading.files
                    } else {
                        from
                    },
                    shared: None,
                    hash_store: reading.shared.as_ref().map(|(_, store)| store),
                    use_cache: false,
                };
                self.macro_env_uncached(
                    &ctx,
                    &mut temp_packages,
                    &package,
                    krate.as_ref(),
                    path,
                    &called,
                )?
            } else {
                MacroEnv::empty()
            };
            (in_test_mod, env)
        } else {
            (false, MacroEnv::empty())
        };
        let reads = language.facts::<ReadsSource>().0;
        let own_crate = krate.as_ref().map(CrateName::as_str);
        Ok(Some(ReadFile {
            path: path.clone(),
            read: Read::Source {
                source: reads(
                    &in_package,
                    in_test_mod,
                    text.0,
                    &self.parsing,
                    &env,
                    own_crate,
                ),
                package,
                in_package,
                krate,
            },
        }))
    }

    /// The file at `path` among `reading`'s files, read and parsed, or the
    /// one a reading over the same store read of its blob and place; or
    /// `None` when no file is there.
    fn read(
        &mut self,
        reading: &Reading,
        path: &RepoPath,
    ) -> Result<Option<Arc<ReadFile>>, Unreadable> {
        match self.find(reading, path)? {
            Found::Read(file) => Ok(file),
            Found::Placed(file) => file.parse(reading, &self.parsing),
        }
    }

    /// The file at `path` among `reading`'s files at its place, or the one a
    /// reading over the same store read of its blob and place.
    fn find(&mut self, reading: &Reading, path: &RepoPath) -> Result<Found, Unreadable> {
        let mut blob = None;
        if let Some((blobs, _)) = &reading.shared {
            let Some(of) = blobs.blob(path)? else {
                return Ok(Found::Read(None));
            };
            blob = Some(of);
        }
        let (placed, macros) = self.placed(reading, path)?;
        if let Some(((_, store), blob)) = reading.shared.as_ref().zip(blob.as_ref())
            && let Some(file) = store.file(path, blob, &placed)
        {
            return Ok(Found::Read(Some(file)));
        }
        Ok(Found::Placed(Unparsed {
            path: path.clone(),
            blob,
            placed,
            macros,
        }))
    }

    /// Where the file at `path` among `reading`'s files stands, along with its external/sibling
    /// macro environment when it is a Rust source file.
    fn placed(
        &mut self,
        reading: &Reading,
        path: &RepoPath,
    ) -> Result<(Placed, Option<MacroEnv>), Unreadable> {
        let Some(language) = CodeLanguage::of_source(path) else {
            return Ok((Placed::Keyed, None));
        };
        let files = &*reading.files;
        let (package, in_package) = self.packages.of(files, language, path)?;
        let shared =
            (reading.shared.as_ref()).map(|(blobs, store)| (&**blobs as &dyn Blobs, store));
        let krate = (self.packages)
            .named_crate(files, shared, language, &package)?
            .library;
        let (in_test_mod, macros) = if language.is_rust() {
            let in_test_mod = self.in_test_module(reading, &package, &in_package)?;
            let env = self.macro_env_cached(files, shared, &package, krate.as_ref(), path)?;
            (in_test_mod, env)
        } else {
            (false, MacroEnv::empty())
        };
        let digest = macros.digest();
        Ok((
            Placed::Source(PlacedInfo {
                language,
                package,
                in_package,
                krate,
                in_test_mod,
                macro_rules_digest: digest,
            }),
            Some(macros),
        ))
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
        let ctx = MacroScanCtx {
            files,
            shared,
            hash_store: None,
            use_cache: true,
        };
        let dep_defs = if let Some(cached) = self.pkg_dep_macros.get(package) {
            Arc::clone(cached)
        } else {
            let mut dep_scoped = Vec::new();
            if let Some(deps) = self.packages.path_dependencies(files, package, true)? {
                for (dep_name, dep_dir) in deps {
                    let krate_box: Box<str> = dep_name.as_str().into();
                    let dep_files = self.package_macro_files(&ctx, &dep_dir)?;
                    collect_dep_scoped(&krate_box, &dep_files, &mut dep_scoped);
                }
            }
            let arc: Arc<[ScopedMacroDef]> = dep_scoped.into();
            self.pkg_dep_macros
                .insert(package.clone(), Arc::clone(&arc));
            arc
        };
        let mut scoped: Vec<ScopedMacroDef> = dep_defs.to_vec();
        if let Some(src_dir) = sibling_src_dir(files, package, own_path)? {
            let own_files = self.dir_macro_files_filtered(&ctx, package, &src_dir, None)?;
            collect_sibling_scoped(&own_files, own_path, own_krate, &mut scoped);
        }
        Ok(MacroEnv::new(scoped))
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
        let mut scoped = Vec::new();
        if let Some(deps) = packages.path_dependencies(ctx.files, package, false)? {
            for (dep_name, dep_dir) in deps {
                if !called.has_bare_or_local && !called.heads.contains(dep_name.as_str()) {
                    continue;
                }
                let krate_box: Box<str> = dep_name.as_str().into();
                let dep_files = self.package_macro_files(ctx, &dep_dir)?;
                collect_dep_scoped(&krate_box, &dep_files, &mut scoped);
            }
        }
        let own_head = own_krate.is_some_and(|k| called.heads.contains(k.as_str()));
        if (called.has_bare_or_local || own_head || !called.heads.is_empty())
            && let Some(src_dir) = sibling_src_dir(ctx.files, package, own_path)?
        {
            let only_stems = (!called.has_bare_or_local && !own_head).then_some(&called.heads);
            let own_files = self.dir_macro_files_filtered(ctx, package, &src_dir, only_stems)?;
            collect_sibling_scoped(&own_files, own_path, own_krate, &mut scoped);
        }
        Ok(MacroEnv::new(scoped))
    }

    /// Scans `package/src/**/*.rs` for non-test files containing `macro_rules!` definitions.
    fn package_macro_files(
        &mut self,
        ctx: &MacroScanCtx<'_>,
        package: &RepoDir,
    ) -> Result<PackageMacroFiles, Unreadable> {
        let Some(src_dir) = RepoDir::named("src").map(|sub| package.below(&sub)) else {
            return Ok(Arc::from([]));
        };
        self.dir_macro_files_filtered(ctx, package, &src_dir, None)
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
        if ctx.use_cache
            && only_stems.is_none()
            && let Some(cached) = self.pkg_macro_files.get(src_dir)
        {
            return Ok(Arc::clone(cached));
        }
        if !ctx.files.is_dir(src_dir)? {
            let empty: PackageMacroFiles = Arc::from([]);
            if ctx.use_cache && only_stems.is_none() {
                self.pkg_macro_files
                    .insert(src_dir.clone(), Arc::clone(&empty));
            }
            return Ok(empty);
        }
        let ext = CodeLanguage::RUST.extension();
        let mut out = Vec::new();
        for path in ctx.files.paths(src_dir)? {
            if path.extension() != Some(ext) {
                continue;
            }
            if let Some(stems) = only_stems
                && !file_mod_stem(&path).is_some_and(|stem| stems.contains(stem.as_str()))
            {
                continue;
            }
            let defs = self.file_macro_defs(ctx, &path)?;
            if defs.is_empty() {
                continue;
            }
            // This parses each module above the file, so it is asked only of a file that defines a macro.
            if let Some(in_pkg) = InPackage::within(package, &path)
                && self.in_test_module_in(ctx.files, package, &in_pkg)?
            {
                continue;
            }
            out.push((path, defs));
        }
        let result: PackageMacroFiles = out.into();
        if ctx.use_cache && only_stems.is_none() {
            self.pkg_macro_files
                .insert(src_dir.clone(), Arc::clone(&result));
        }
        Ok(result)
    }

    /// Reads `RawMacroDef`s from one `.rs` file, reusing `ReadFiles`'s per-blob or content-hash
    /// cache when available. Ignores unrelated non-UTF-8 files so they never poison valid reads.
    fn file_macro_defs(
        &mut self,
        ctx: &MacroScanCtx<'_>,
        path: &RepoPath,
    ) -> Result<Arc<[RawMacroDef]>, Unreadable> {
        let blob_entry = match ctx.shared {
            Some((blobs, store)) => match blobs.blob(path)? {
                Some(blob) => {
                    if let Some(cached) = store.macro_defs_of(path, &blob) {
                        return Ok(cached);
                    }
                    Some((blob, store))
                }
                None => return Ok(Arc::from([])),
            },
            None => None,
        };
        let Ok(file_of) = ctx.files.read_as::<SourceText>(path) else {
            return Ok(Arc::from([]));
        };
        let Ok(Some(text)) = file_of.present() else {
            return Ok(Arc::from([]));
        };
        let defs = if !text.0.contains("macro_rules!") {
            Arc::from([])
        } else if let Some(store) = ctx.hash_store {
            let digest = Digest::of(text.0.as_bytes());
            if let Some(cached) = store.macro_defs_of_hash(digest) {
                cached
            } else {
                let parsed = extract_defs_from_text(&text.0, &self.parsing);
                store.keep_macro_defs_hash(digest, Arc::clone(&parsed));
                parsed
            }
        } else {
            extract_defs_from_text(&text.0, &self.parsing)
        };
        if let Some((blob, store)) = blob_entry {
            store.keep_macro_defs(path, blob, Arc::clone(&defs));
        }
        Ok(defs)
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
        let mut found = false;
        for (ancestor, target) in super::rust::module_ancestors(package, in_package) {
            if !files.is_file(&ancestor)? {
                continue;
            }
            let Ok(file_of) = files.read_as::<SourceText>(&ancestor) else {
                continue;
            };
            let Ok(Some(src)) = file_of.present() else {
                continue;
            };
            if let Some(all_tested) = outline_mod_is_cfg_test(&src.0, &target, &self.parsing) {
                found = true;
                // Each declarer stands nearer the crate root, so the walk up ends there.
                let above = || match InPackage::within(package, &ancestor) {
                    Some(ancestor) => self.in_test_module_in(files, package, &ancestor),
                    None => Ok(false),
                };
                if !(all_tested || above()?) {
                    return Ok(false);
                }
            }
        }
        Ok(found)
    }

    /// Whether every enclosing out-of-line `mod` declaration that loads `in_package` in `package`
    /// is test code (such as `#[cfg(test)] mod tests;`).
    fn in_test_module(
        &mut self,
        reading: &Reading,
        package: &RepoDir,
        in_package: &InPackage,
    ) -> Result<bool, Unreadable> {
        let mut found = false;
        for (ancestor, target) in super::rust::module_ancestors(package, in_package) {
            if !reading.files.is_file(&ancestor)? {
                continue;
            }
            let Some(file) = self.ensure(reading, &ancestor)? else {
                continue;
            };
            let Some(items) = file.items() else {
                continue;
            };
            for item in items.declared() {
                if item.is_outline_module() && item.symbol() == Some(&target) {
                    found = true;
                    if !item.test() {
                        return Ok(false);
                    }
                }
            }
        }
        Ok(found)
    }
}

impl Unparsed {
    /// The file read and parsed by `parsing`, which the store of `reading`
    /// then keeps, or `None` when no file is there: the one place a file
    /// becomes a [`ReadFile`]. A source file is read as [`SourceText`]; a
    /// keyed file is read as its format says.
    fn parse(
        &self,
        reading: &Reading,
        parsing: &Parsing,
    ) -> Result<Option<Arc<ReadFile>>, Unreadable> {
        let (files, path) = (&*reading.files, &self.path);
        let read = match self.placed.clone() {
            Placed::Source(info) => {
                let Some(text) = present(path, files.read_as::<SourceText>(path)?)? else {
                    return Ok(None);
                };
                let reads = info.language.facts::<ReadsSource>().0;
                let empty = MacroEnv::empty();
                let env = self.macros.as_ref().unwrap_or(&empty);
                let own_crate = info.krate.as_ref().map(CrateName::as_str);
                Read::Source {
                    source: reads(
                        &info.in_package,
                        info.in_test_mod,
                        text.0,
                        parsing,
                        env,
                        own_crate,
                    ),
                    package: info.package,
                    in_package: info.in_package,
                    krate: info.krate,
                }
            }
            Placed::Keyed => match KeyedFile::read(files, path, parsing)? {
                Some(data) => Read::Keyed(data),
                None => return Ok(None),
            },
        };
        let file = Arc::new(ReadFile {
            path: path.clone(),
            read,
        });
        if let Some(((_, store), blob)) = reading.shared.as_ref().zip(self.blob.clone()) {
            store.keep(path, blob, self.placed.clone(), Arc::clone(&file));
        }
        Ok(Some(file))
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
    for (_, defs) in dep_files {
        for def in defs.iter() {
            if def.exported {
                out.push(ScopedMacroDef {
                    scope: MacroScope::Crate(krate.into()),
                    def: def.clone(),
                });
            }
        }
    }
}

fn collect_sibling_scoped(
    own_files: &[(RepoPath, Arc<[RawMacroDef]>)],
    own_path: &RepoPath,
    own_krate: Option<&CrateName>,
    out: &mut Vec<ScopedMacroDef>,
) {
    for (file_path, defs) in own_files {
        if file_path == own_path {
            continue;
        }
        let mod_stem = file_mod_stem(file_path);
        for def in defs.iter() {
            if def.exported {
                if let Some(krate) = own_krate {
                    out.push(ScopedMacroDef {
                        scope: MacroScope::Crate(krate.as_str().into()),
                        def: def.clone(),
                    });
                }
                out.push(ScopedMacroDef {
                    scope: MacroScope::CrateExported,
                    def: def.clone(),
                });
            } else if let Some(stem) = &mod_stem {
                out.push(ScopedMacroDef {
                    scope: MacroScope::SiblingModule(stem.as_str().into()),
                    def: def.clone(),
                });
            }
        }
    }
}

/// Returns the `src/` directory to scan for sibling macros of `own_path`: `package/src` when
/// `package` holds `Cargo.toml`, or the nearest ancestor `.../src` folder for directories without
/// a manifest (such as `.fair/skeleton/<crate>/src/`). Never scans `RepoDir::TOP`.
fn sibling_src_dir(
    files: &dyn Files,
    package: &RepoDir,
    own_path: &RepoPath,
) -> Result<Option<RepoDir>, Unreadable> {
    let manifest_path = package.join(&CodeLanguage::RUST.manifest());
    if files.is_file(&manifest_path)? {
        return Ok(RepoDir::named("src").map(|sub| package.below(&sub)));
    }
    let mut prefix = own_path.as_str();
    while let Some((parent, _)) = prefix.rsplit_once('/') {
        if parent == "src" || parent.ends_with("/src") {
            return Ok(RepoDir::named(parent));
        }
        prefix = parent;
    }
    Ok(None)
}

/// Derives the Rust module stem of a `.rs` file path (`src/helpers.rs` -> `"helpers"`,
/// `src/helpers/mod.rs` -> `"helpers"`).
fn file_mod_stem(path: &RepoPath) -> Option<String> {
    let text = path.as_str();
    let (parent, file_name) = match text.rsplit_once('/') {
        Some((p, f)) => (Some(p), f),
        None => (None, text),
    };
    let stem = file_name.strip_suffix(".rs")?;
    if stem == "mod" {
        let dir_name = parent?.rsplit('/').next()?;
        (!dir_name.is_empty()).then(|| dir_name.to_owned())
    } else {
        (!stem.is_empty()).then(|| stem.to_owned())
    }
}

/// A code file's text: the reading's one read of a source file, which its parser reads in turn.
pub struct SourceText(pub String);

impl Format for SourceText {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<SourceText, Fault> {
        Ok(SourceText(raw.text()?.to_owned()))
    }
}

impl ReadFile {
    /// Its repository path.
    #[must_use]
    pub(crate) fn path(&self) -> &RepoPath {
        &self.path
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
        let text = name.as_str();
        let held = match &self.read {
            Read::Source { source, .. } => Held::of(source.items().find(&text.parse().ok()?)?)?,
            Read::Keyed(data) => Held::Keyed(data.find(text)?),
        };
        Some(ReadItem { file: self, held })
    }

    /// The item this file knows by `name`, as [`ReadItem::name`] gave it.
    #[must_use]
    pub fn item(&self, name: &ItemName) -> Option<ReadItem<'_>> {
        match (&self.read, &name.0) {
            (Read::Source { .. }, ItemNameKind::Symbol(symbol)) => self.of_symbol(symbol),
            (Read::Keyed(data), ItemNameKind::Key(key)) => Some(ReadItem {
                file: self,
                held: Held::Keyed(data.named(key)?),
            }),
            (Read::Source { .. }, ItemNameKind::Key(_))
            | (Read::Keyed(_), ItemNameKind::Symbol(_)) => None,
        }
    }

    /// The whole file's hash.
    #[must_use]
    pub fn hash(&self) -> ShortHash {
        match &self.read {
            Read::Source { source, .. } => ShortHash::of(source.text()),
            Read::Keyed(data) => data.hash(),
        }
    }

    /// The items of a source file, or `None` for a keyed file.
    #[must_use]
    pub fn items(&self) -> Option<&CodeItems> {
        Some(self.source_file()?.items())
    }

    /// The raw source text of a source file, or `None` for a keyed file.
    #[must_use]
    pub fn text(&self) -> Option<&str> {
        Some(self.source_file()?.text())
    }

    /// A source file's text with function bodies replaced by stubs, or `None` for a keyed file.
    #[must_use]
    pub fn stub(&self) -> Option<StubText> {
        Some(self.source_file()?.stub())
    }

    /// Whether this source file still carries the skeleton-seeded stub marker.
    #[must_use]
    pub fn is_skeleton_stub(&self) -> bool {
        self.source_file()
            .is_some_and(|source| source.text().starts_with(SKELETON_STUB_MARKER))
    }

    /// A source file's text marked with [`SKELETON_STUB_MARKER`] for seeding a missing module file.
    #[must_use]
    pub fn seeded_stub(&self) -> Option<StubText> {
        let text = self.source_file()?.text();
        let body = text.strip_prefix(SKELETON_STUB_MARKER).unwrap_or(text);
        Some(StubText(format!("{SKELETON_STUB_MARKER}{body}")))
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
        match self.source_file() {
            Some(source) => source.kept_citations(from, files),
            None => Ok(Vec::new()),
        }
    }

    /// Stable digest of `slice` (`Production`, `Test`, or `Comments`) for a source file,
    /// or `None` for a keyed file.
    #[must_use]
    pub fn slice_digest(&self, slice: SourceSlice) -> Option<Digest> {
        Some(self.source_file()?.slices().digest(slice))
    }

    /// Whether `self` and `other` have identical normalized tokens in `slice`.
    /// Returns `false` for keyed files or when either file has a parse error in `slice`
    /// unless their raw texts are identical.
    #[must_use]
    pub fn same_slice(&self, other: &ReadFile, slice: SourceSlice) -> bool {
        let (Some(left), Some(right)) = (self.source_file(), other.source_file()) else {
            return false;
        };
        left.slices()
            .same_slice(left.text(), right.slices(), right.text(), slice)
    }

    /// Whether `self` and `other` have identical normalized comments and literal doc attributes
    /// outside test code. Returns `false` for keyed files or when either file has a parse error
    /// unless their raw texts are identical.
    #[must_use]
    pub fn same_production_comments(&self, other: &ReadFile) -> bool {
        let (Some(left), Some(right)) = (self.source_file(), other.source_file()) else {
            return false;
        };
        left.slices()
            .same_production_comments(left.text(), right.slices(), right.text())
    }

    /// Whether `self` and `other` have identical `Production` and `Test` tokens (only
    /// comments or formatting differ).
    #[must_use]
    pub fn same_code(&self, other: &ReadFile) -> bool {
        self.same_slice(other, SourceSlice::Production) && self.same_slice(other, SourceSlice::Test)
    }

    /// Whether `self` and `other` have identical executable logic and test tokens, allowing
    /// changes to comments, formatting, clap CLI `///` doc comments, and clap help-only
    /// attributes (`about`, `long_about`, `help`, `long_help`, `before_help`, `after_help`).
    #[must_use]
    pub fn same_non_help_code(&self, other: &ReadFile) -> bool {
        self.same_slice(other, SourceSlice::Logic) && self.same_slice(other, SourceSlice::Test)
    }

    /// Whether this Rust source file defines at least one `clap` derive item (`Parser`, `Args`,
    /// `Subcommand`, or `ValueEnum`) outside test code.
    #[must_use]
    pub fn has_clap_cli(&self) -> bool {
        self.source_file()
            .is_some_and(|source| source.slices().has_clap_cli())
    }

    /// Clap CLI help entries (`///` docs and help attributes) extracted from this source file.
    #[must_use]
    pub fn clap_help(&self) -> &[crate::ClapHelpItem] {
        self.source_file()
            .map_or(&[], |source| source.slices().clap_help())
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
        let source = self.source_file()?;
        let base = match since {
            Some(file) => Some(file.source_file()?.slices()),
            None => None,
        };
        Some(source.slices().strip_comments(source.text(), scope, base))
    }

    /// Source text with `#![cfg(test)]` files and `#[cfg(test)]` items, fields, variants,
    /// initializers, statements, and expressions blanked out while preserving line numbers.
    /// Returns `None` for a keyed file.
    #[must_use]
    pub fn strip_cfg_test(&self) -> Option<String> {
        Some(self.source_file()?.strip_cfg_test())
    }

    /// Non-test inherent accessor methods generated by `#[facts(of = ...<type_name>)]` traits
    /// in this source file, in source order. Empty for a keyed file.
    pub fn facts_methods_for<'a>(
        &'a self,
        type_name: &'a str,
    ) -> impl Iterator<Item = &'a FactsMethod> {
        self.items()
            .into_iter()
            .flat_map(move |items| items.facts_methods_for(type_name))
    }

    /// Non-test proc-macro exports declared in this source file, in source order. Empty for a
    /// keyed file.
    #[must_use]
    pub fn proc_macro_exports(&self) -> &[ProcMacroExport] {
        self.items().map_or(&[], CodeItems::proc_macro_exports)
    }

    /// The folder of the package a source file stands in, the nearest
    /// above it that holds its language's manifest.
    pub(crate) fn package_dir(&self) -> Option<&RepoDir> {
        match &self.read {
            Read::Source { package, .. } => Some(package),
            Read::Keyed(_) => None,
        }
    }

    /// The source file, when it is one.
    pub(crate) fn source_file(&self) -> Option<&dyn SourceFile> {
        match &self.read {
            Read::Source { source, .. } => Some(&**source),
            Read::Keyed(_) => None,
        }
    }

    /// A source file of `language` as its reading placed it.
    pub(crate) fn placed(&self, language: CodeLanguage) -> Option<PlacedSource<'_>> {
        match &self.read {
            Read::Source {
                source,
                package,
                in_package,
                krate,
            } if CodeLanguage::of_source(&self.path) == Some(language) => Some(PlacedSource {
                source: &**source,
                package,
                in_package,
                krate: krate.as_ref(),
            }),
            Read::Source { .. } | Read::Keyed(_) => None,
        }
    }

    /// The source item of `symbol`, the first of two that share it.
    fn of_symbol(&self, symbol: &Symbol) -> Option<ReadItem<'_>> {
        let held = Held::of(self.source_file()?.items().item(symbol)?)?;
        Some(ReadItem { file: self, held })
    }
}

impl<'f> ReadItem<'f> {
    /// The name its file knows it by.
    #[must_use]
    pub fn name(&self) -> ItemName {
        ItemName(match &self.held {
            Held::Source(_, symbol) => ItemNameKind::Symbol((*symbol).clone()),
            Held::Keyed(found) => ItemNameKind::Key(found.name()),
        })
    }

    /// Its key across a code root, for an item of a source file.
    #[must_use]
    pub fn key(&self) -> Option<ItemKey> {
        match &self.held {
            Held::Source(_, symbol) => {
                Some(ItemKey::new(self.file.path.clone(), (*symbol).clone()))
            }
            Held::Keyed(_) => None,
        }
    }

    /// Its exact Rust source including outer attributes, or the content hash of a keyed item.
    #[must_use]
    pub fn contents(&self) -> ItemContents {
        ItemContents(match &self.held {
            Held::Source(item, _) => Contents::Source(item.text.0[item.written.clone()].into()),
            Held::Keyed(found) => Contents::Keyed(found.hash()),
        })
    }

    /// The hash a row stamps, using the normalized fingerprint for Rust.
    #[must_use]
    pub fn hash(&self) -> ShortHash {
        match &self.held {
            Held::Source(item, _) => item.fingerprint().hash(),
            Held::Keyed(found) => found.hash(),
        }
    }

    /// A hash of its code that comments and a reflow of its layout leave as it is, for a reader that asks whether someone should look at it again.
    #[must_use]
    pub fn reflow_hash(&self) -> ShortHash {
        match &self.held {
            Held::Source(item, _) => item.reflow_hash(),
            Held::Keyed(found) => found.hash(),
        }
    }

    /// The folder of its package and its definition path in that package's crate, its file's
    /// module then its symbol (`ties::stamp::Stamp::lags`), which [`CodeFiles::item_at`] reads
    /// back; `None` for a keyed file's item.
    #[must_use]
    pub fn rust_path(&self) -> Option<(&'f RepoDir, String)> {
        let (
            Held::Source(_, symbol),
            Read::Source {
                package,
                in_package,
                ..
            },
        ) = (&self.held, &self.file.read)
        else {
            return None;
        };
        let module = in_package.rust_module();
        let path = if module.steps() == 0 {
            symbol.to_string()
        } else {
            format!("{module}::{symbol}")
        };
        Some((package, path))
    }

    /// What it states, as its file's reading kept it: for an item its
    /// format states nothing of, its name and line, or a JSON value's pointer.
    #[must_use]
    pub fn facts(&self) -> ItemFacts {
        match &self.held {
            Held::Source(item, _) => item.facts(),
            Held::Keyed(found) => found.facts(),
        }
    }

    /// The line its file declares it on, counted from one, where its own name
    /// or first token is: `None` for a JSON value, which a pointer names with no line,
    /// and for a Rust item with no token.
    #[must_use]
    pub fn line(&self) -> Option<NonZeroU32> {
        match &self.held {
            Held::Source(item, _) => item.line,
            Held::Keyed(found) => found.line(),
        }
    }

    /// The source item it is, for an item of a source file.
    #[must_use]
    pub fn code(&self) -> Option<&'f CodeItem> {
        match &self.held {
            Held::Source(item, _) => Some(item),
            Held::Keyed(_) => None,
        }
    }
}

impl<'f> Held<'f> {
    /// A source file's item, named by its symbol.
    fn of(item: &'f CodeItem) -> Option<Held<'f>> {
        Some(Held::Source(item, item.symbol()?))
    }
}

impl fmt::Display for ItemName {
    /// Its spelling within its file.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            ItemNameKind::Symbol(symbol) => symbol.fmt(f),
            ItemNameKind::Key(key) => f.write_str(key),
        }
    }
}

impl Parsing {
    /// The parsers of a new reading.
    fn new() -> Parsing {
        Parsing {
            rust: RefCell::new(parser(&tree_sitter_rust::LANGUAGE.into())),
            proto: RefCell::new(parser(&tree_sitter_proto::LANGUAGE.into())),
            outline: RefCell::default(),
        }
    }

    /// The parse of Rust source.
    pub(crate) fn rust(&self, src: &str) -> Option<Tree> {
        parse(&mut self.rust.borrow_mut(), src)
    }

    /// The parse of a proto file.
    pub(crate) fn proto(&self, src: &str) -> Option<Tree> {
        parse(&mut self.proto.borrow_mut(), src)
    }

    /// The parse of a file of the outline's language `language`.
    pub(crate) fn outline(&self, language: OutlineLanguage, src: &str) -> Option<Tree> {
        let mut parsers = self.outline.borrow_mut();
        let parser = parsers
            .entry(language)
            .or_insert_with(|| parser(&language.grammar()));
        parse(parser, src)
    }
}

/// A parser of `grammar`. One whose grammar does not load parses nothing,
/// so its files read as holding no items.
fn parser(grammar: &Language) -> Parser {
    let mut parser = Parser::new();
    let _ = parser.set_language(grammar);
    parser
}

#[expect(
    clippy::disallowed_methods,
    reason = "the one parse, through a reading's own parser"
)]
fn parse(parser: &mut Parser, src: &str) -> Option<Tree> {
    parser.parse(src, None)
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
        CodeFiles::new(Arc::new(files))
    }
}
