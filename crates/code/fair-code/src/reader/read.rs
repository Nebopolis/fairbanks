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

pub(super) const SKELETON_STUB_MARKER: &str = "// fair-skeleton-stub\n";

/// The reading of one revision's files, each read on first use and then kept.
///
/// Clones share what has been read.
///
/// # Examples
///
/// ```
/// use std::collections::BTreeMap;
/// use std::sync::Arc;
///
/// use fair_base::{Cell, RepoPath};
/// use fair_code::CodeFiles;
///
/// let path = fair_base::fixed!(RepoPath, "src/lib.rs");
/// let tree = BTreeMap::from([(path.clone(), "fn a() {}\n\nfn b() {}\n".to_owned())]);
/// let code = CodeFiles::new(Arc::new(tree));
///
/// let file = code.read(&path)?.expect("the file is in the tree");
/// let name: Cell = "b".parse().unwrap();
/// let item = file.find(&name).expect("the file declares `b`");
/// assert_eq!(item.line().map(u32::from), Some(3));
/// # Ok::<(), fair_base::Unreadable>(())
/// ```
#[derive(Clone)]
pub struct CodeFiles(Arc<Reading>);

/// A tree that can identify a file's content without reading it.
pub trait Blobs: Files {
    /// The blob id of the file at `path`, or `None` when no file is there.
    ///
    /// Equal ids must mean equal content, because a [`ReadFiles`] store reuses
    /// what it read under an id.
    ///
    /// # Errors
    /// The tree cannot be read.
    fn blob(&self, path: &RepoPath) -> Result<Option<BlobId>, Unreadable>;
}

/// A store of files already read, shared between the readings of different revisions.
///
/// Clones share one store. It keeps only the most recently used versions of each path.
#[derive(Clone, Default)]
pub struct ReadFiles(Arc<Mutex<Shelf>>);

const MAX_HASHED_MACRO_DEFS: usize = 256;

#[derive(Default)]
struct Shelf {
    files: BTreeMap<RepoPath, Recent<(BlobId, Placed), Arc<ReadFile>>>,
    crates: BTreeMap<RepoPath, Recent<BlobId, NamedCrate>>,
    macro_defs: BTreeMap<RepoPath, Recent<BlobId, MacroDefs>>,
    macro_defs_by_hash: BTreeMap<Digest, MacroDefs>,
    read: u64,
}

#[derive(Clone)]
pub(crate) struct NamedCrate {
    pub(crate) package: Option<CrateName>,
    pub(crate) library: Option<CrateName>,
}

struct Recent<K, V>(Vec<(K, V)>);

impl<K, V> Default for Recent<K, V> {
    fn default() -> Self {
        Recent(Vec::new())
    }
}

impl<K: PartialEq, V: Clone> Recent<K, V> {
    const KEEP: usize = 2;

    fn get(&mut self, key: &K) -> Option<V> {
        let at = self.0.iter().position(|(held, _)| held == key)?;
        let kept = self.0.remove(at);
        let value = kept.1.clone();
        self.0.insert(0, kept);
        Some(value)
    }

    fn put(&mut self, key: K, value: V) {
        self.0.retain(|(held, _)| *held != key);
        self.0.insert(0, (key, value));
        self.0.truncate(Self::KEEP);
    }
}

impl ReadFiles {
    /// How many files have been parsed into the store, counting reparses.
    #[must_use]
    pub fn files_read(&self) -> u64 {
        self.shelf().read
    }

    /// Forgets every path that is not a file in `tree`.
    ///
    /// # Errors
    /// `tree` cannot say whether a path is a file. Nothing is forgotten then.
    pub fn prune(&self, tree: &dyn Files) -> Result<(), Unreadable> {
        // The lock is released while `tree` is asked about each path.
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

    fn file(&self, path: &RepoPath, blob: &BlobId, placed: &Placed) -> Option<Arc<ReadFile>> {
        let mut held = self.shelf();
        let key = (blob.clone(), placed.clone());
        held.files.get_mut(path)?.get(&key)
    }

    fn keep(&self, path: &RepoPath, blob: BlobId, placed: Placed, file: Arc<ReadFile>) {
        let mut held = self.shelf();
        held.read = held.read.saturating_add(1);
        (held.files.entry(path.clone()).or_default()).put((blob, placed), file);
    }

    pub(crate) fn crate_of(&self, path: &RepoPath, blob: &BlobId) -> Option<NamedCrate> {
        self.shelf().crates.get_mut(path)?.get(blob)
    }

    pub(crate) fn keep_crate(&self, path: &RepoPath, blob: BlobId, named: NamedCrate) {
        (self.shelf().crates.entry(path.clone()).or_default()).put(blob, named);
    }

    fn macro_defs_of(&self, path: &RepoPath, blob: &BlobId) -> Option<MacroDefs> {
        self.shelf().macro_defs.get_mut(path)?.get(blob)
    }

    fn keep_macro_defs(&self, path: &RepoPath, blob: BlobId, defs: MacroDefs) {
        (self.shelf().macro_defs.entry(path.clone()).or_default()).put(blob, defs);
    }

    fn macro_defs_of_hash(&self, hash: Digest) -> Option<MacroDefs> {
        self.shelf().macro_defs_by_hash.get(&hash).cloned()
    }

    fn keep_macro_defs_hash(&self, hash: Digest, defs: MacroDefs) {
        let mut held = self.shelf();
        if held.macro_defs_by_hash.len() >= MAX_HASHED_MACRO_DEFS {
            held.macro_defs_by_hash.clear();
        }
        held.macro_defs_by_hash.insert(hash, defs);
    }
}

struct Reading {
    files: Arc<dyn Files + Send + Sync>,
    shared: Option<(Arc<dyn Blobs + Send + Sync>, ReadFiles)>,
    read: FrozenBTreeMap<RepoPath, Box<Option<Arc<ReadFile>>>>,
    fresh: Mutex<Fresh>,
}

// Everything besides a file's bytes that changes how it reads. A shared file is
// reused only when this matches too.
#[derive(Clone, PartialEq, Eq)]
enum Placed {
    Source(PlacedInfo),
    Keyed,
}

#[derive(Clone, PartialEq, Eq)]
struct PlacedInfo {
    language: CodeLanguage,
    package: RepoDir,
    in_package: InPackage,
    krate: Option<CrateName>,
    in_test_mod: bool,
    macro_rules_digest: Digest,
}

type MacroDefs = Arc<[Arc<RawMacroDef>]>;

type PackageMacroFiles = Arc<[(RepoPath, MacroDefs)]>;

enum Found {
    Read(Option<Arc<ReadFile>>),
    Placed(Unparsed),
}

struct Unparsed {
    path: RepoPath,
    blob: Option<BlobId>,
    placed: Placed,
    macros: Option<MacroEnv>,
}

struct Fresh {
    parsing: Parsing,
    packages: Packages,
    pkg_macro_files: BTreeMap<RepoDir, PackageMacroFiles>,
    pkg_dep_macros: BTreeMap<RepoDir, MacroEnv>,
}

/// One file of a reading.
///
/// A Rust file is read as source. Every other file is keyed: its items are
/// found by name or JSON pointer, and it has no source text or code items.
pub struct ReadFile {
    path: RepoPath,
    read: Read,
}

enum Read {
    Source {
        source: Box<dyn SourceFile>,
        package: RepoDir,
        in_package: InPackage,
        krate: Option<CrateName>,
    },
    Keyed(KeyedFile),
}

pub(crate) struct PlacedSource<'f> {
    pub(crate) source: &'f dyn SourceFile,
    pub(crate) package: &'f RepoDir,
    pub(crate) in_package: &'f InPackage,
    pub(crate) krate: Option<&'f CrateName>,
}

/// An item found in a [`ReadFile`].
#[derive(Clone)]
pub struct ReadItem<'f> {
    file: &'f ReadFile,
    held: Held<'f>,
}

/// What an item says, for testing two items for equality.
///
/// A Rust item compares by its source text, any other item by its hash.
#[derive(Debug, PartialEq, Eq)]
pub struct ItemContents(Contents);

#[derive(Debug, PartialEq, Eq)]
enum Contents {
    Source(Box<str>),
    Keyed(ShortHash),
}

#[derive(Clone)]
enum Held<'f> {
    Source(&'f CodeItem, &'f Symbol),
    Keyed(KeyedItem<'f>),
}

/// The exact name of an item within its file, which [`ReadFile::item`] finds it by.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct ItemName(ItemNameKind);

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
enum ItemNameKind {
    Symbol(Symbol),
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

pub(crate) struct Parsing {
    rust: RefCell<Parser>,
    proto: RefCell<Parser>,
    outline: RefCell<BTreeMap<OutlineLanguage, Parser>>,
}

impl CodeFiles {
    /// A reading of `files` that reuses nothing from other readings.
    #[must_use]
    pub fn new(files: Arc<dyn Files + Send + Sync>) -> CodeFiles {
        CodeFiles::over(files, None)
    }

    /// A reading of `files` that reuses files from `store` and adds those it parses.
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

    /// The file at `path`, read now if it has not been asked for, or `None` when no file is there.
    ///
    /// # Errors
    /// The file, or another file needed to place it in its package, cannot be
    /// read. Errors are not kept, so a later call tries again.
    pub fn read(&self, path: &RepoPath) -> Result<Option<&ReadFile>, Unreadable> {
        let reading: &Reading = &self.0;
        if let Some(read) = reading.read.get(path) {
            return Ok(read.as_deref());
        }
        let mut fresh = (reading.fresh.lock()).unwrap_or_else(PoisonError::into_inner);
        fresh.ensure(reading, path)
    }

    /// Reads the files at `paths` ahead of use, letting the caller parse them in parallel.
    ///
    /// `each` receives a count `n` and a job. It should call the job once for
    /// every index below `n`, on any threads. A file whose index it skips, or
    /// that fails to read, is left unasked. A later [`read`](Self::read) of it
    /// reports the error.
    ///
    /// # Panics
    /// The job panics when given an index that is not below `n`.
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
            let Ok(found) = fresh.find(reading, &path) else {
                continue;
            };
            match found {
                Found::Read(file) => {
                    reading.read.insert(path, Box::new(file));
                }
                Found::Placed(file) => unparsed.push((file, OnceLock::new())),
            }
        }
        // Placing a later path may have read a queued file to learn whether it is a test module.
        unparsed.retain(|(file, _)| reading.read.get(&file.path).is_none());
        each(unparsed.len(), &|nth| {
            let (file, read) = &unparsed[nth];
            read.get_or_init(|| file.parse(reading, &Parsing::new()));
        });
        for (file, read) in unparsed {
            if let Some(Ok(read)) = read.into_inner() {
                reading.read.insert(file.path, Box::new(read));
            }
        }
    }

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

    /// Reads the file at `path` as it stands in `from`, without keeping the result.
    ///
    /// When `from` holds no manifest for the file's package, the package, its
    /// test modules and its macros come from this reading's own tree.
    ///
    /// # Errors
    /// A file needed to read `path` cannot be read.
    pub fn read_in(
        &self,
        path: &RepoPath,
        from: &dyn Files,
    ) -> Result<Option<ReadFile>, Unreadable> {
        let mut fresh = (self.0.fresh.lock()).unwrap_or_else(PoisonError::into_inner);
        fresh.read_from(&self.0, from, path)
    }

    /// The tree being read.
    #[must_use]
    pub fn files(&self) -> &dyn Files {
        &*self.0.files
    }

    /// Whether `path` has been read, including a read that found no file.
    #[must_use]
    pub fn was_asked(&self, path: &RepoPath) -> bool {
        self.0.read.get(path).is_some()
    }

    /// The file at `path` if it has already been read. This never reads.
    #[must_use]
    pub fn file(&self, path: &RepoPath) -> Option<&ReadFile> {
        self.0.read.get(path)?.as_deref()
    }

    /// The item at the `::` path `path` in the package at `package`.
    ///
    /// Tries the crate rooted at `src/lib.rs`, then the one at `src/main.rs`,
    /// as [`item_at_root`](Self::item_at_root) does.
    ///
    /// # Errors
    /// A file on the way cannot be read.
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

    /// The item at the `::` path `path` in the crate whose root file is `root`, relative to `package`.
    ///
    /// The path omits the crate name. Out-of-line modules are followed to
    /// `name.rs` or `name/mod.rs`. A `#[path]` attribute is not honored. The
    /// rest of the path must name an item exactly.
    ///
    /// # Errors
    /// A file on the way cannot be read.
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
                    // Descend into a module file only when path steps remain after it.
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

    /// What the `use` items and `extern crate` renames anywhere in the Rust source `text` import.
    #[must_use]
    pub fn imports(&self, text: &str) -> Vec<CodeImport> {
        let fresh = (self.0.fresh.lock()).unwrap_or_else(PoisonError::into_inner);
        super::rust::imports(text, &fresh.parsing)
    }

    /// The item `key` names, if its file has already been read. This never reads.
    #[must_use]
    pub fn item(&self, key: &ItemKey) -> Option<&CodeItem> {
        self.file(key.path())?.items()?.item(key.symbol())
    }

    /// Like [`item`](Self::item), but only when the item and everything
    /// enclosing it in its file is non-test code with no configuration
    /// attribute.
    ///
    /// The `mod` declarations in other files that lead to this one are not checked.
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

    /// The accessor methods that `#[facts(of = ...)]` traits generate from the item `key` names,
    /// each with the path of the type it is implemented on.
    ///
    /// Empty unless the file has already been read.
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

    /// The traits `fair_base`'s `Is` derive implements for the newtype `key` names.
    ///
    /// These are `PartialEq` and `Eq` when an enum in the same file is the
    /// newtype's field and derives `Is` on it without `no_eq`. Empty unless the
    /// file has already been read and its package takes `fair_base` as a path
    /// dependency.
    pub fn generated_traits(&self, key: &ItemKey) -> impl Iterator<Item = &'static str> {
        let equality = self.self_values(key).is_some_and(|v| v.equality)
            && self.takes_foundation(key) == Some(true);
        ["PartialEq", "Eq"].into_iter().filter(move |_| equality)
    }

    /// The associated constants of the type `key` names that hold a value of that type.
    ///
    /// These are the constants its file declares with that type, then those
    /// `fair_base`'s `Is` derive builds from unit variants. The derived ones
    /// appear only when the package takes `fair_base` as a path dependency.
    /// Empty unless the file has already been read.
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

    /// The safe, synchronous functions without parameters that return the type `key` names.
    ///
    /// Each comes with its reach. A function that writes its return type as
    /// `crate::Type` is included only when `at_root` is true, meaning that path
    /// names this type. Empty unless the file has already been read.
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

    /// The folder of the package that holds the Rust file at `path`.
    ///
    /// `None` when no file is there or it is not Rust. A file under no manifest
    /// belongs to the top folder.
    ///
    /// # Errors
    /// As for [`read`](Self::read).
    pub fn package_of(&self, path: &RepoPath) -> Result<Option<RepoDir>, Unreadable> {
        Ok(self
            .read(path)?
            .and_then(|file| file.package_dir().cloned()))
    }
}

impl Fresh {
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
        // `from` may differ from the reading's tree, so nothing learned from it enters the caches.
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
            let env = if !called.any {
                MacroEnv::empty()
            } else if use_reading_pkgs {
                let shared =
                    (reading.shared.as_ref()).map(|(blobs, store)| (&**blobs as &dyn Blobs, store));
                self.macro_env_cached(&*reading.files, shared, &package, krate.as_ref(), path)?
            } else {
                let ctx = MacroScanCtx {
                    files: from,
                    cache: MacroCache::Passing(reading.shared.as_ref().map(|(_, store)| store)),
                };
                self.macro_env_uncached(
                    &ctx,
                    &mut temp_packages,
                    &package,
                    krate.as_ref(),
                    path,
                    &called,
                )?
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
            cache: MacroCache::Kept(shared),
        };
        let dep_env = if let Some(cached) = self.pkg_dep_macros.get(package) {
            cached.clone()
        } else {
            let mut dep_scoped = Vec::new();
            if let Some(deps) = self.packages.path_dependencies(files, package, true)? {
                for (dep_name, dep_dir) in deps {
                    let krate_box: Box<str> = dep_name.as_str().into();
                    let dep_files = self.package_macro_files(&ctx, &dep_dir)?;
                    collect_dep_scoped(&krate_box, &dep_files, &mut dep_scoped);
                }
            }
            let env = MacroEnv::new(dep_scoped);
            self.pkg_dep_macros.insert(package.clone(), env.clone());
            env
        };
        let mut siblings = Vec::new();
        if let Some(src_dir) = sibling_src_dir(files, package, own_path)? {
            let own_files = self.dir_macro_files_filtered(&ctx, package, &src_dir, None)?;
            collect_sibling_scoped(&own_files, own_path, own_krate, &mut siblings);
        }
        Ok(MacroEnv::new(siblings).over(&dep_env))
    }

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

    fn dir_macro_files_filtered(
        &mut self,
        ctx: &MacroScanCtx<'_>,
        package: &RepoDir,
        src_dir: &RepoDir,
        only_stems: Option<&BTreeSet<Box<str>>>,
    ) -> Result<PackageMacroFiles, Unreadable> {
        // A scan limited to some stems does not describe the folder, so it is neither taken nor kept.
        let keeps = matches!(ctx.cache, MacroCache::Kept(_)) && only_stems.is_none();
        if keeps && let Some(cached) = self.pkg_macro_files.get(src_dir) {
            return Ok(Arc::clone(cached));
        }
        if !ctx.files.is_dir(src_dir)? {
            let empty: PackageMacroFiles = Arc::from([]);
            if keeps {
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
            // The test check parses every module above the file, so ask it only of files with macros.
            if let Some(in_pkg) = InPackage::within(package, &path)
                && self.in_test_module_in(ctx.files, package, &in_pkg)?
            {
                continue;
            }
            out.push((path, defs));
        }
        let result: PackageMacroFiles = out.into();
        if keeps {
            self.pkg_macro_files
                .insert(src_dir.clone(), Arc::clone(&result));
        }
        Ok(result)
    }

    fn file_macro_defs(
        &mut self,
        ctx: &MacroScanCtx<'_>,
        path: &RepoPath,
    ) -> Result<MacroDefs, Unreadable> {
        let (shared, hash_store) = match ctx.cache {
            MacroCache::Kept(shared) => (shared, None),
            MacroCache::Passing(store) => (None, store),
        };
        let blob_entry = match shared {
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
        let Ok(Some(text)) = ctx.files.read_as::<SourceText>(path)?.present() else {
            return Ok(Arc::from([]));
        };
        let defs = if !text.0.contains("macro_rules!") {
            Arc::from([])
        } else if let Some(store) = hash_store {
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
            let Ok(Some(src)) = files.read_as::<SourceText>(&ancestor)?.present() else {
                continue;
            };
            if let Some(all_tested) = outline_mod_is_cfg_test(&src.0, &target, &self.parsing) {
                found = true;
                let above = || match InPackage::within(package, &ancestor) {
                    Some(ancestor) => self.in_test_module_in(files, package, &ancestor),
                    None => Ok(false),
                };
                // Each declaring file is nearer the crate root, so the recursion ends.
                if !(all_tested || above()?) {
                    return Ok(false);
                }
            }
        }
        Ok(found)
    }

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

struct MacroScanCtx<'a> {
    files: &'a dyn Files,
    cache: MacroCache<'a>,
}

enum MacroCache<'a> {
    Kept(Option<(&'a dyn Blobs, &'a ReadFiles)>),
    Passing(Option<&'a ReadFiles>),
}

fn collect_dep_scoped(
    krate: &str,
    dep_files: &[(RepoPath, MacroDefs)],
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
    own_files: &[(RepoPath, MacroDefs)],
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

/// A file's contents as text. Reading a file that is not text is a fault.
pub struct SourceText(pub String);

impl Format for SourceText {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<SourceText, Fault> {
        Ok(SourceText(raw.text()?.to_owned()))
    }
}

impl ReadFile {
    #[must_use]
    pub(crate) fn path(&self) -> &RepoPath {
        &self.path
    }

    /// The item a written name refers to.
    ///
    /// In a Rust file an exact symbol wins. Otherwise the best partial match
    /// wins, and ties go to the earliest in the source. A JSON file takes a
    /// JSON pointer. A file of an unknown format has no items.
    #[must_use]
    pub fn find(&self, name: &Cell) -> Option<ReadItem<'_>> {
        let text = name.as_str();
        let held = match &self.read {
            Read::Source { source, .. } => Held::of(source.items().find(&text.parse().ok()?)?)?,
            Read::Keyed(data) => Held::Keyed(data.find(text)?),
        };
        Some(ReadItem { file: self, held })
    }

    /// The item with exactly this name, such as one [`ReadItem::name`] returned.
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

    /// A hash of the whole file.
    ///
    /// Proto files hash their tokens and JSON files their value, so layout
    /// changes keep the hash. Other files hash their contents as written.
    #[must_use]
    pub fn hash(&self) -> ShortHash {
        match &self.read {
            Read::Source { source, .. } => ShortHash::of(source.text()),
            Read::Keyed(data) => data.hash(),
        }
    }

    /// The code items of a Rust file.
    #[must_use]
    pub fn items(&self) -> Option<&CodeItems> {
        Some(self.source_file()?.items())
    }

    /// The source text of a Rust file.
    #[must_use]
    pub fn text(&self) -> Option<&str> {
        Some(self.source_file()?.text())
    }

    /// A Rust file's text with function bodies replaced by stubs.
    ///
    /// A body inside an item that defines a macro stays, as does one whose
    /// closing brace may belong to the next item.
    #[must_use]
    pub fn stub(&self) -> Option<StubText> {
        Some(self.source_file()?.stub())
    }

    /// Whether this Rust file starts with the skeleton stub marker.
    #[must_use]
    pub fn is_skeleton_stub(&self) -> bool {
        self.source_file()
            .is_some_and(|source| source.text().starts_with(SKELETON_STUB_MARKER))
    }

    /// A Rust file's text, unstubbed, with the skeleton stub marker added if missing.
    #[must_use]
    pub fn seeded_stub(&self) -> Option<StubText> {
        let text = self.source_file()?.text();
        let body = text.strip_prefix(SKELETON_STUB_MARKER).unwrap_or(text);
        Some(StubText(format!("{SKELETON_STUB_MARKER}{body}")))
    }

    /// Comment lines that cite an existing path in a kept folder.
    ///
    /// Each path is read from the top of `files` or resolved against `from`.
    /// Empty for a file that is not Rust.
    ///
    /// # Errors
    /// A file or folder in `files` cannot be read.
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

    /// A digest of one slice of a Rust file.
    #[must_use]
    pub fn slice_digest(&self, slice: SourceSlice) -> Option<Digest> {
        Some(self.source_file()?.slices().digest(slice))
    }

    /// Whether two Rust files agree on a slice.
    ///
    /// `false` when either file is not Rust, even if the two are identical.
    /// `false` also when the texts differ and either has a parse error in the
    /// slice.
    #[must_use]
    pub fn same_slice(&self, other: &ReadFile, slice: SourceSlice) -> bool {
        let (Some(left), Some(right)) = (self.source_file(), other.source_file()) else {
            return false;
        };
        left.slices()
            .same_slice(left.text(), right.slices(), right.text(), slice)
    }

    /// Whether two Rust files have the same non-test comments and doc attributes.
    ///
    /// Non-Rust files and parse errors count as in [`same_slice`](Self::same_slice).
    #[must_use]
    pub fn same_production_comments(&self, other: &ReadFile) -> bool {
        let (Some(left), Some(right)) = (self.source_file(), other.source_file()) else {
            return false;
        };
        left.slices()
            .same_production_comments(left.text(), right.slices(), right.text())
    }

    /// Whether two Rust files have the same production and test code.
    #[must_use]
    pub fn same_code(&self, other: &ReadFile) -> bool {
        self.same_slice(other, SourceSlice::Production) && self.same_slice(other, SourceSlice::Test)
    }

    /// Like [`same_code`](Self::same_code), but also ignoring changes to clap help text.
    #[must_use]
    pub fn same_non_help_code(&self, other: &ReadFile) -> bool {
        self.same_slice(other, SourceSlice::Logic) && self.same_slice(other, SourceSlice::Test)
    }

    /// Whether this file defines a non-test clap derive item.
    #[must_use]
    pub fn has_clap_cli(&self) -> bool {
        self.source_file()
            .is_some_and(|source| source.slices().has_clap_cli())
    }

    /// The clap help text of this file's non-test items.
    #[must_use]
    pub fn clap_help(&self) -> &[crate::ClapHelpItem] {
        self.source_file()
            .map_or(&[], |source| source.slices().clap_help())
    }

    /// A Rust file's text with the comments in `scope` removed.
    ///
    /// Given `since`, removes only comments added or edited since that file.
    /// `None` when this file or `since` is not Rust.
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

    /// A Rust file's text with `#[cfg(test)]` code blanked out, keeping line numbers.
    #[must_use]
    pub fn strip_cfg_test(&self) -> Option<String> {
        Some(self.source_file()?.strip_cfg_test())
    }

    /// The non-test accessor methods that `#[facts(of = ...)]` traits in this file
    /// generate for types whose last path segment is `type_name`, in source order.
    pub fn facts_methods_for<'a>(
        &'a self,
        type_name: &'a str,
    ) -> impl Iterator<Item = &'a FactsMethod> {
        self.items()
            .into_iter()
            .flat_map(move |items| items.facts_methods_for(type_name))
    }

    /// The non-test proc macros this file exports, in source order.
    #[must_use]
    pub fn proc_macro_exports(&self) -> &[ProcMacroExport] {
        self.items().map_or(&[], CodeItems::proc_macro_exports)
    }

    pub(crate) fn package_dir(&self) -> Option<&RepoDir> {
        match &self.read {
            Read::Source { package, .. } => Some(package),
            Read::Keyed(_) => None,
        }
    }

    pub(crate) fn source_file(&self) -> Option<&dyn SourceFile> {
        match &self.read {
            Read::Source { source, .. } => Some(&**source),
            Read::Keyed(_) => None,
        }
    }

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

    fn of_symbol(&self, symbol: &Symbol) -> Option<ReadItem<'_>> {
        let held = Held::of(self.source_file()?.items().item(symbol)?)?;
        Some(ReadItem { file: self, held })
    }
}

impl<'f> ReadItem<'f> {
    /// The name that finds this item again in its file.
    #[must_use]
    pub fn name(&self) -> ItemName {
        ItemName(match &self.held {
            Held::Source(_, symbol) => ItemNameKind::Symbol((*symbol).clone()),
            Held::Keyed(found) => ItemNameKind::Key(found.name()),
        })
    }

    /// The key of a Rust item.
    #[must_use]
    pub fn key(&self) -> Option<ItemKey> {
        match &self.held {
            Held::Source(_, symbol) => {
                Some(ItemKey::new(self.file.path.clone(), (*symbol).clone()))
            }
            Held::Keyed(_) => None,
        }
    }

    /// What this item says, to compare with another item.
    #[must_use]
    pub fn contents(&self) -> ItemContents {
        ItemContents(match &self.held {
            Held::Source(item, _) => Contents::Source(item.text.0[item.written.clone()].into()),
            Held::Keyed(found) => Contents::Keyed(found.hash()),
        })
    }

    /// A hash of the item's tokens, or of its value for a JSON item.
    #[must_use]
    pub fn hash(&self) -> ShortHash {
        match &self.held {
            Held::Source(item, _) => item.fingerprint().hash(),
            Held::Keyed(found) => found.hash(),
        }
    }

    /// Like [`hash`](Self::hash), but a Rust item also ignores trailing commas
    /// that a reformat adds or drops.
    #[must_use]
    pub fn reflow_hash(&self) -> ShortHash {
        match &self.held {
            Held::Source(item, _) => item.reflow_hash(),
            Held::Keyed(found) => found.hash(),
        }
    }

    /// A Rust item's package folder and its `::` path in that package, without the crate name.
    ///
    /// The module part comes from where the file sits in the package.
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

    /// What the item states, such as its signature and members.
    #[must_use]
    pub fn facts(&self) -> ItemFacts {
        match &self.held {
            Held::Source(item, _) => item.facts(),
            Held::Keyed(found) => found.facts(),
        }
    }

    /// The item's line, counted from one. A JSON value has none.
    #[must_use]
    pub fn line(&self) -> Option<NonZeroU32> {
        match &self.held {
            Held::Source(item, _) => item.line,
            Held::Keyed(found) => found.line(),
        }
    }

    /// The code item, for a Rust item.
    #[must_use]
    pub fn code(&self) -> Option<&'f CodeItem> {
        match &self.held {
            Held::Source(item, _) => Some(item),
            Held::Keyed(_) => None,
        }
    }
}

impl<'f> Held<'f> {
    fn of(item: &'f CodeItem) -> Option<Held<'f>> {
        Some(Held::Source(item, item.symbol()?))
    }
}

impl fmt::Display for ItemName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            ItemNameKind::Symbol(symbol) => symbol.fmt(f),
            ItemNameKind::Key(key) => f.write_str(key),
        }
    }
}

impl Parsing {
    fn new() -> Parsing {
        Parsing {
            rust: RefCell::new(parser(&tree_sitter_rust::LANGUAGE.into())),
            proto: RefCell::new(parser(&tree_sitter_proto::LANGUAGE.into())),
            outline: RefCell::default(),
        }
    }

    pub(crate) fn rust(&self, src: &str) -> Option<Tree> {
        parse(&mut self.rust.borrow_mut(), src)
    }

    pub(crate) fn proto(&self, src: &str) -> Option<Tree> {
        parse(&mut self.proto.borrow_mut(), src)
    }

    pub(crate) fn outline(&self, language: OutlineLanguage, src: &str) -> Option<Tree> {
        let mut parsers = self.outline.borrow_mut();
        let parser = parsers
            .entry(language)
            .or_insert_with(|| parser(&language.grammar()));
        parse(parser, src)
    }
}

fn parser(grammar: &Language) -> Parser {
    let mut parser = Parser::new();
    let loaded = parser.set_language(grammar);
    debug_assert!(loaded.is_ok(), "a bundled grammar loads: {loaded:?}");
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

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use fair_base::RepoPath;

    #[test]
    fn a_path_counts_as_asked_once_read_even_when_no_file_is_there() {
        let there: RepoPath = "notes.json".parse().unwrap();
        let absent: RepoPath = "gone.json".parse().unwrap();
        let tree = BTreeMap::from([(there.clone(), "{}".to_owned())]);
        let code = super::testing::reading(tree);
        assert!(!code.was_asked(&there));
        assert!(!code.was_asked(&absent));
        assert!(code.read(&there).unwrap().is_some());
        assert!(code.read(&absent).unwrap().is_none());
        assert!(code.was_asked(&there));
        assert!(code.was_asked(&absent));
    }
}
