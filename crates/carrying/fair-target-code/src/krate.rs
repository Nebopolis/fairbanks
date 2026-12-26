//! A crate at one revision, as every layer of it reads it: its nodes that
//! a module carries, its source files, where each node is placed, its
//! skeleton's tree, its units by key, and its code's index, read once per
//! stage and revision.

use std::borrow::Cow;
use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt::Write as _;

use fair_base::{
    CrateName, FilesAs as _, FolderPath, InDeliverable, KeptFolder, NodeKey, PartKey, RepoDir,
    RepoEntry, RepoPath, RowKey,
};
use fair_code::{
    CodeIdent, CodeIndex, CodeItems, CodeLanguage, InPackage, ItemKind, Manifest, ReadFile,
    TestModule, Visibility,
};
use fair_lang::{CodeFolder, Covering, DeliverableOf, NodePart, Part};
use fair_layer::{Accepting, LayerError, Over, StatedRow, Token, UnitKey, Unrealized, Writing};
use fair_ties::{CodeRole, Tie, TieRole};

use crate::manifest::CARGO as MANIFEST;
use crate::parts;
use crate::stages::CodeLayer;
use crate::target::{ADOPTED, CRATE_KEPT, LANG, PARAMS, TIES_ONLY};

/// The default library crate root under a package's folder.
static LIB_RS: InDeliverable = fair_base::fixed!(InDeliverable, "src/lib.rs");
/// The default binary crate root under a package's folder.
static MAIN_RS: InDeliverable = fair_base::fixed!(InDeliverable, "src/main.rs");
/// Hard UTF-8 byte cap for verbatim `.fair` source excerpts inlined into a worker brief.
pub(crate) const MAX_INLINE_FAIR_BYTES: usize = 24_000;
/// Maximum number of omitted overflow node pointers listed after the inline byte cap is reached.
const MAX_OVERFLOW_POINTERS: usize = 64;
/// Section header preceding verbatim `.fair` excerpts in worker briefs.
const SCOPED_FAIR_HEADER: &str = "\nScoped `.fair` definitions (verbatim):\n";
const SCOPED_FAIR_SURFACE_HEADER: &str = "\nScoped `.fair` public surface and laws (private model fields of `pub opaque` records are abstract state, not required Rust struct fields):\n";

/// A code task's part of the brief on a crate whose tests a `deliver.verify`'s agents write.
const AGENTS_TESTS: &str = "\nA `deliver.verify`'s agents write this crate's tests, each claiming a statement of the design: write, tie and change none. The host runs the accepted ones whose statements this change leaves as they were on your result, and sends a result that fails one back to you with the test and its statement. Where the design changes a statement and the change fails one of its tests, make the change: once it lands, the test goes back to its writer, and a judge rules whether the code or the test breaks the statement.\n";

/// Who writes a crate's `tests/`: no file there is a module of the crate when a `deliver.verify` does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TestsBy {
    /// The crate's own layers.
    Crate,
    /// A `deliver.verify` with `accepted_tests`, whose agents write them.
    Accepted,
}

/// One unit of a crate's layers: a node the module map places, or a module or the manifest, which the skeleton and the bodies write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CodeUnit {
    /// A node of the crate's scope that a module carries.
    Node(NodeKey),
    /// A source file, by its path under the crate's folder.
    Module(InDeliverable),
    /// The crate's manifest.
    Manifest,
}

impl CodeUnit {
    /// Its key, the one place a crate's unit key is built: a node's key, a module's path, or the manifest's path.
    fn key(&self) -> UnitKey {
        match self {
            CodeUnit::Node(node) => UnitKey::of_part(&PartKey::Section(*node)),
            CodeUnit::Module(file) => UnitKey::of_file(file),
            CodeUnit::Manifest => UnitKey::of_file(&MANIFEST),
        }
    }

    /// The file it writes, under the crate's folder: a module's, or the manifest; none for a node.
    pub(crate) fn file(&self) -> Option<&InDeliverable> {
        match self {
            CodeUnit::Module(file) => Some(file),
            CodeUnit::Manifest => Some(&MANIFEST),
            CodeUnit::Node(_) => None,
        }
    }
}

/// The item that answers a node by name, by [`parts::answer`]: its name, its kinds and the role of its row.
pub(crate) type Answer = (parts::AnswerName, &'static [ItemKind], CodeRole);

/// A deliverable of the code package kind, as a layer or a derive of the kind is handed it.
pub(crate) type CrateOf<'d> = DeliverableOf<'d, CodeFolder, Covering>;

/// The modules of a crate by the `mod` lines that declare them.
#[derive(Default)]
struct ModuleTree {
    /// Each declared module's parent, with the name the parent declares it by.
    parents: BTreeMap<InDeliverable, (CodeIdent, InDeliverable)>,
    /// Each module's children with their names, by path.
    children: BTreeMap<InDeliverable, Vec<(CodeIdent, InDeliverable)>>,
}

/// Whether a crate's design scope exports at least one top-level `pub` declaration.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PubBoundary {
    /// Scope declares at least one top-level `pub` node, so private modeling helpers govern their callers.
    Exported,
    /// Scope declares no top-level `pub` nodes (e.g., synthetic fixtures), keeping non-`fn` nodes placed.
    InternalOnly,
}

/// The modules that read a node from outside the module carrying it, each with one node of the design that reads it there, by [`Crate::read_from`].
pub(crate) struct ReadFrom {
    /// The modules that read the node or one of its cases, so its item is visible there.
    pub(crate) item: BTreeMap<InDeliverable, NodeKey>,
    /// Each field read from such a module, with the modules that read it, so the field, or an accessor of its name, is visible there.
    pub(crate) fields: BTreeMap<fair_base::Name, BTreeMap<InDeliverable, NodeKey>>,
}

/// Where a node's code is written, by [`Crate::written_in`].
enum WrittenIn<'k> {
    /// In each of these modules.
    Each(BTreeSet<&'k InDeliverable>),
    /// In any one of these modules, for a node with no row of its own.
    Any(BTreeSet<&'k InDeliverable>),
}

impl ReadFrom {
    /// The modules of `from` as a brief or a refusal names them.
    pub(crate) fn shown<'m>(from: impl IntoIterator<Item = &'m InDeliverable>) -> String {
        let modules: BTreeSet<String> = from
            .into_iter()
            .map(|module| format!("`{module}`"))
            .collect();
        modules.into_iter().collect::<Vec<_>>().join(", ")
    }
}

/// A crate at one revision: what every position of its layers reads. Only [`Crate::of`] makes one, so its files, its placement and its unit keys each have one maker.
pub(crate) struct Crate {
    folder: RepoDir,
    /// Its declaration lets the layers write it: it is not `ties_only`.
    carried: bool,
    /// Its declaration requires every non-test item to have a `carries` tie in `meta/ties.tsv`.
    adopted: bool,
    /// The selected code implementor pass (`lang` enum variant, e.g. `rust`).
    lang: fair_base::Name,
    /// Optional implementor-specific `key=value` parameters from `params`.
    params: BTreeSet<String>,
    scope: BTreeSet<FolderPath>,
    tree: RepoDir,
    nodes: Vec<NodeKey>,
    /// The nodes of its scope an item answers by name, each with its answer, in the design's order.
    answered: Vec<(NodeKey, Answer)>,
    /// Files that place or carry each node (`places` and `carries` ties).
    placed: BTreeMap<NodeKey, BTreeSet<InDeliverable>>,
    /// Files tied to each node by any role (`places`, `carries`, `tests`).
    tied: BTreeMap<NodeKey, BTreeSet<InDeliverable>>,
    /// Files the module map places each node in (`places` ties alone).
    places: BTreeMap<NodeKey, BTreeSet<InDeliverable>>,
    /// Files whose item a `carries` or `tests` row ties each node to.
    itemed: BTreeMap<NodeKey, BTreeSet<InDeliverable>>,
    /// Nodes explicitly tied with role `none`.
    tied_none: BTreeSet<NodeKey>,
    /// Untied governing nodes (`rule`, `machine`, and non-`pub` `fn` helpers) mapped to the modules they govern.
    governing: BTreeMap<InDeliverable, Vec<NodeKey>>,
    /// Untied governing nodes (`rule` and non-`pub` `fn` helpers) in a carried crate that reach no placed module yet.
    pub(crate) unreached_rules: Vec<NodeKey>,
    modules: BTreeSet<InDeliverable>,
    /// Which module declares each module, built once with the crate.
    module_tree: ModuleTree,
    /// Existing Rust source files on disk that declare at least one Rust item.
    found_modules: BTreeSet<InDeliverable>,
    /// Top-level source directories (or crate-root source files) holding existing Rust source files on disk.
    source_roots: Vec<RepoEntry>,
    /// Who writes the crate's `tests/`.
    tests_by: TestsBy,
    /// Whether this crate's design scope declares at least one top-level `pub` node (so private
    /// modeling helpers govern their callers rather than demanding standalone placement).
    pub_boundary: PubBoundary,
    units: BTreeMap<UnitKey, CodeUnit>,
    index: OnceCell<CodeIndex>,
}

/// The design folders touched by `covered`: each covered folder plus the
/// declaring folder of each covered section or node.
fn covered_folders(
    design: &fair_lang::Design,
    covered: fair_lang::Covered<'_>,
) -> BTreeSet<FolderPath> {
    (covered.parts().iter())
        .filter_map(|part| match part {
            PartKey::Folder(dir) => Some(dir.clone()),
            PartKey::Section(key) => design
                .part(&PartKey::Section(*key))
                .map(|p| p.file.folder().clone()),
        })
        .collect()
}

impl Crate {
    /// The crate `over` holds, which is `own`: its folder and the design folders of its scope; the nodes of its scope a module carries and those an item answers, less each that declares a deliverable or a check, in the design's order; each node placed in the files under its folder that a row of it names, whatever the row's role; its modules, the source files it holds and those a row places a node in; and its skeleton's tree, the skeleton stage's part. A crate only ties read holds no unit, so its layers write nothing.
    ///
    /// # Errors
    /// Its files do not list, or a file a row names does not read.
    pub(crate) fn of(over: &Over<'_>, own: CrateOf<'_>) -> Result<Crate, LayerError> {
        let deliverable = own.deliverable();
        let tree = over.kept_of(&CodeLayer::Skeleton.name());
        let design = over.design();
        let tests_by = if fair_rust_tests::accepts(design, deliverable) {
            TestsBy::Accepted
        } else {
            TestsBy::Crate
        };
        let mut krate = Crate {
            folder: own.ships().clone(),
            carried: !deliverable.truth(&TIES_ONLY),
            adopted: deliverable.truth(&ADOPTED),
            lang: deliverable
                .choice(&LANG)
                .unwrap_or(fair_base::fixed!(fair_base::Name, "rust")),
            params: deliverable.texts(&PARAMS),
            scope: covered_folders(over.design(), own.covered()),
            tree,
            nodes: Vec::new(),
            answered: Vec::new(),
            placed: BTreeMap::new(),
            tied: BTreeMap::new(),
            places: BTreeMap::new(),
            itemed: BTreeMap::new(),
            tied_none: BTreeSet::new(),
            governing: BTreeMap::new(),
            unreached_rules: Vec::new(),
            modules: BTreeSet::new(),
            module_tree: ModuleTree::default(),
            found_modules: BTreeSet::new(),
            source_roots: Vec::new(),
            tests_by,
            pub_boundary: PubBoundary::InternalOnly,
            units: BTreeMap::new(),
            index: OnceCell::new(),
        };
        let own: Vec<&NodePart> = (over.nodes())
            .filter_map(Part::as_node)
            .filter(|node| !design.deliverables().declares(&node.key))
            .collect();
        let has_pub = own.iter().any(|node| {
            node.parent.is_none()
                && parts::is_placed_kind(node.kind)
                && design.node_is_pub(node.key)
        });
        krate.pub_boundary = if has_pub {
            PubBoundary::Exported
        } else {
            PubBoundary::InternalOnly
        };
        krate.nodes = (own.iter())
            .filter(|node| parts::placed(node, design, has_pub))
            .map(|node| node.key)
            .collect();
        krate.answered = (own.iter())
            .filter_map(|node| Some((node.key, parts::answer(node, design, has_pub)?)))
            .collect();
        krate.load_ties(over, &own.iter().map(|node| node.key).collect())?;
        krate.compute_governing(design, &own);
        krate.scan_sources(over)?;
        for file in krate.tied.values().flatten() {
            if krate.verify_module(&krate.path(file))
                || krate.verify_writes_tests() && krate.is_integration_test_file(file)
            {
                continue;
            }
            krate.modules.insert(file.clone());
        }
        if krate.carried && krate.needs_lib_root() {
            krate.modules.insert(LIB_RS.clone());
        }
        krate.module_tree = krate.tree_of(over)?;
        // A crate with no node and no module has nothing to carry, so its manifest waits for its first.
        if krate.carried && !(krate.nodes.is_empty() && krate.modules.is_empty()) {
            let units = (krate.nodes.iter().map(|node| CodeUnit::Node(*node)))
                .chain(krate.modules.iter().cloned().map(CodeUnit::Module))
                .chain([CodeUnit::Manifest]);
            krate.units = units.map(|unit| (unit.key(), unit)).collect();
        }
        Ok(krate)
    }

    /// Assigns untied governing nodes (`rule`, `machine`, and non-`pub` helpers) to the
    /// modules they govern: `rule` and `machine` reach placed modules transitively through the
    /// nodes (and private helpers) they read, while private helpers govern the modules of the
    /// placed declarations, rules, machines, and other private helpers that reference them. Any
    /// `must_reach` governing node reaching zero placed modules in a carried crate is recorded in
    /// `unreached_rules`.
    fn compute_governing(&mut self, design: &fair_lang::Design, own: &[&NodePart]) {
        let has_pub = self.has_pub_boundary();
        let untied_governing: Vec<&NodePart> = own
            .iter()
            .copied()
            .filter(|node| {
                parts::governs(node, design, has_pub)
                    && !self.placed.contains_key(&node.key)
                    && !self.tied_none.contains(&node.key)
            })
            .collect();
        let untied_private_helpers: BTreeSet<NodeKey> = untied_governing
            .iter()
            .filter(|node| parts::is_private_helper(node, design, has_pub))
            .map(|node| node.key)
            .collect();

        let mut governs_files: BTreeMap<NodeKey, BTreeSet<InDeliverable>> = BTreeMap::new();
        for &node in &untied_governing {
            if untied_private_helpers.contains(&node.key) {
                continue;
            }
            let mut files = BTreeSet::new();
            let mut visited = BTreeSet::from([node.key]);
            let mut queue = VecDeque::from([node.key]);
            while let Some(cur) = queue.pop_front() {
                for sub in design.under(cur) {
                    for target in design.reads_and_ancestors(sub) {
                        if let Some(at) = self.placed.get(&target) {
                            files.extend(at.iter().cloned());
                        }
                        if untied_private_helpers.contains(&target) && visited.insert(target) {
                            queue.push_back(target);
                        }
                    }
                }
            }
            if !files.is_empty() {
                governs_files.insert(node.key, files);
            }
        }

        let mut machine_referenced = BTreeSet::new();
        if !untied_private_helpers.is_empty() {
            machine_referenced = self.propagate_private_helpers(
                design,
                own,
                &untied_private_helpers,
                &mut governs_files,
            );
        }

        for node in untied_governing {
            if let Some(files) = governs_files.get(&node.key)
                && !files.is_empty()
            {
                for file in files {
                    self.governing
                        .entry(file.clone())
                        .or_default()
                        .push(node.key);
                }
            } else if self.carried
                && parts::must_reach(node, design)
                && !machine_referenced.contains(&node.key)
            {
                self.unreached_rules.push(node.key);
            }
        }
    }

    /// Propagates governed module sets backward across `referred_by` edges so untied private
    /// top-level helpers (including chains of private helpers) govern every module carrying a
    /// placed declaration (including nested `op`s placed in sibling submodules), rule, or machine
    /// that uses them. Returns the set of untied private helpers reachable from any `machine` so
    /// machine-only private helpers do not emit unplaceable `UNREALIZED` findings.
    fn propagate_private_helpers(
        &self,
        design: &fair_lang::Design,
        own: &[&NodePart],
        untied_private_helpers: &BTreeSet<NodeKey>,
        governs_files: &mut BTreeMap<NodeKey, BTreeSet<InDeliverable>>,
    ) -> BTreeSet<NodeKey> {
        let mut referred_by: BTreeMap<NodeKey, BTreeSet<NodeKey>> = BTreeMap::new();
        for &top in own.iter().filter(|n| n.parent.is_none()) {
            for sub in design.under(top.key) {
                let mut owner = top.key;
                let mut cur = Some(sub);
                while let Some(key) = cur {
                    if self.placed.contains_key(&key) {
                        owner = key;
                        break;
                    }
                    if key == top.key {
                        break;
                    }
                    cur = design.node(key).and_then(|n| n.parent);
                }
                for target in design.reads_and_ancestors(sub) {
                    if target != top.key
                        && target != owner
                        && untied_private_helpers.contains(&target)
                    {
                        referred_by.entry(target).or_default().insert(owner);
                    }
                }
            }
        }
        let mut machine_referenced: BTreeSet<NodeKey> = BTreeSet::new();
        for &helper in untied_private_helpers {
            let Some(callers) = referred_by.get(&helper) else {
                continue;
            };
            let mut files = BTreeSet::new();
            for &caller in callers {
                if let Some(at) = self.placed.get(&caller) {
                    files.extend(at.iter().cloned());
                }
                if !untied_private_helpers.contains(&caller)
                    && let Some(at) = governs_files.get(&caller)
                {
                    files.extend(at.iter().cloned());
                }
                if design
                    .node(caller)
                    .is_some_and(|n| n.kind == fair_lang::PartKind::Machine)
                {
                    machine_referenced.insert(helper);
                }
            }
            if !files.is_empty() {
                governs_files.insert(helper, files);
            }
        }
        loop {
            let mut changed = false;
            for &helper in untied_private_helpers {
                let Some(callers) = referred_by.get(&helper) else {
                    continue;
                };
                let mut extra = BTreeSet::new();
                for &caller in callers {
                    if untied_private_helpers.contains(&caller) {
                        if let Some(at) = governs_files.get(&caller) {
                            extra.extend(at.iter().cloned());
                        }
                        if machine_referenced.contains(&caller) && machine_referenced.insert(helper)
                        {
                            changed = true;
                        }
                    }
                }
                if extra.is_empty() {
                    continue;
                }
                let entry = governs_files.entry(helper).or_default();
                let before = entry.len();
                entry.extend(extra);
                if entry.len() > before {
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        machine_referenced
    }

    /// Records source-file ties and `none` ties for the nodes of its scope, `own`, less each node that declares a deliverable or a check.
    /// A folder deliverable with no covered nodes of its own still honors explicit ties placed on it.
    fn load_ties(&mut self, over: &Over<'_>, own: &BTreeSet<NodeKey>) -> Result<(), LayerError> {
        let filter_scope = !self.nodes.is_empty();
        let delivery = over.design().deliverables();
        for row in over.rows()? {
            let tie = row.tie();
            let Some(node) = tie.node() else {
                continue;
            };
            if (filter_scope && !own.contains(&node)) || delivery.declares(&node) {
                continue;
            }
            if let Some(file) = tie.file()
                && is_source(&self.folder, &file.path)
            {
                (self.tied.entry(node).or_default()).insert(file.path.clone());
                if tie.role() != fair_ties::TieRole::code(fair_ties::CodeRole::TESTS) {
                    (self.placed.entry(node).or_default()).insert(file.path.clone());
                }
                if tie.role() == fair_ties::TieRole::code(fair_ties::CodeRole::PLACES) {
                    (self.places.entry(node).or_default()).insert(file.path.clone());
                } else {
                    (self.itemed.entry(node).or_default()).insert(file.path.clone());
                }
            } else if tie.role() == fair_ties::TieRole::NONE {
                self.tied_none.insert(node);
            }
        }
        Ok(())
    }

    /// The nodes of its scope an item answers by name, each with its answer, in the design's order.
    pub(crate) fn answered(&self) -> impl Iterator<Item = (NodeKey, &Answer)> + '_ {
        (self.answered.iter()).map(|(node, answer)| (*node, answer))
    }

    /// The item that answers `node` by name, where `node` is in its scope and not a deliver declaration.
    pub(crate) fn answer(&self, node: NodeKey) -> Option<&Answer> {
        (self.answered.iter())
            .find(|(key, _)| *key == node)
            .map(|(_, answer)| answer)
    }

    /// The nodes of its scope a module carries, each with its unit's key, in the design's order.
    pub(crate) fn nodes(&self) -> impl Iterator<Item = (UnitKey, NodeKey)> + '_ {
        (self.nodes.iter()).map(|node| (CodeUnit::Node(*node).key(), *node))
    }

    /// Its modules, each with its unit's key, by path.
    pub(crate) fn modules(&self) -> impl Iterator<Item = (UnitKey, &InDeliverable)> + '_ {
        (self.modules.iter()).map(|file| (CodeUnit::Module(file.clone()).key(), file))
    }

    /// Marks `unit` as found wherever this crate already holds Rust source files on disk.
    pub(crate) fn mark_found(&self, unit: &mut fair_layer::Unit) {
        for root in &self.source_roots {
            unit.find(root.clone());
        }
    }

    /// Whether a `deliver.verify`'s agents write the crate's tests, so it owns `tests/`.
    pub(crate) fn verify_writes_tests(&self) -> bool {
        self.tests_by != TestsBy::Crate
    }

    /// What a code task of the crate is told of its tests where a `deliver.verify`'s agents write
    /// them: nothing where they do not.
    pub(crate) fn agents_tests_brief(&self) -> &'static str {
        if self.tests_by == TestsBy::Accepted {
            AGENTS_TESTS
        } else {
            ""
        }
    }

    /// Whether `path` points to a crate test or benchmark file (`tests/` or `benches/`).
    pub(crate) fn is_test_path(&self, path: &RepoPath) -> bool {
        InPackage::within(&self.folder, path).is_some_and(|in_pkg| in_pkg.is_rust_test())
    }

    /// Whether this crate's design scope declares at least one top-level `pub` node.
    pub(crate) fn has_pub_boundary(&self) -> bool {
        self.pub_boundary == PubBoundary::Exported
    }

    /// Whether `file` is a crate integration test file under `tests/` (not `src/`).
    fn is_integration_test_file(&self, file: &InDeliverable) -> bool {
        InPackage::within(&self.folder, &self.path(file))
            .is_some_and(|in_package| in_package.is_rust_test())
    }

    /// Whether `file` already holds Rust items on disk and should be imported rather than generated from scratch.
    pub(crate) fn is_found(&self, file: &InDeliverable) -> bool {
        self.found_modules.contains(file)
    }

    /// Whether the crate holds any non-test Rust implementation source files on disk.
    pub(crate) fn has_impl_sources(&self) -> bool {
        !self.source_roots.is_empty()
    }

    /// The modules verify supplies under the crate's test-only declaration: its agents' inline
    /// tests.
    pub(crate) fn verify_module(&self, path: &RepoPath) -> bool {
        self.tests_by == TestsBy::Accepted && fair_rust_tests::accepted_file(&self.folder, path)
    }

    /// Scans existing Rust files in this crate's folder, recording which ones declare items on disk.
    fn scan_sources(&mut self, over: &Over<'_>) -> Result<(), LayerError> {
        let paths = over.files().paths(&self.folder)?;
        let sources: Vec<(&RepoPath, InDeliverable)> = (paths.iter())
            .filter(|path| !self.verify_module(path))
            .filter_map(|path| Some((path, self.file_of(path)?)))
            .filter(|(_, file)| is_source(&self.folder, file))
            .collect();
        let unread = sources.iter().map(|(path, _)| (*path).clone());
        (over.reading()).read_each(unread, fair_os::on_each_core);
        let mut source_roots = BTreeSet::new();
        for (path, file) in sources {
            let read = over.reading().read(path)?;
            if read.is_some_and(ReadFile::is_skeleton_stub) {
                continue;
            }
            let has_items = read
                .and_then(ReadFile::items)
                .is_some_and(|items| items.every().next().is_some());
            if has_items {
                let is_test = InPackage::within(&self.folder, path)
                    .is_some_and(|in_package| in_package.is_rust_test());
                if !is_test {
                    let mut dir = path.dir();
                    let entry = if dir == self.folder {
                        RepoEntry::File(path.clone())
                    } else {
                        while let Some(parent) = dir.parent()
                            && parent != self.folder
                        {
                            dir = parent;
                        }
                        RepoEntry::Dir(dir)
                    };
                    source_roots.insert(entry);
                }
                if self.verify_writes_tests() && is_test {
                    continue;
                }
                self.found_modules.insert(file.clone());
                self.modules.insert(file);
            }
        }
        self.source_roots = source_roots.into_iter().collect();
        Ok(())
    }

    /// Whether `file` is the crate's root module (`src/lib.rs` or `src/main.rs`).
    pub(crate) fn is_crate_root(file: &InDeliverable) -> bool {
        *file == LIB_RS || *file == MAIN_RS
    }

    /// Submodules under `src/` other than the crate root itself.
    fn src_submodules(&self) -> impl Iterator<Item = &InDeliverable> + '_ {
        self.modules
            .iter()
            .filter(|file| file.to_string().starts_with("src/") && !Crate::is_crate_root(file))
    }

    /// The files that may declare `file` by a `mod` line, in the order that picks its parent, with the name the line declares it by, as fair-code's rule of Rust's module files says; none for a crate root or a file no `mod` line declares.
    pub(crate) fn declared_by(
        &self,
        file: &InDeliverable,
    ) -> Option<(CodeIdent, Vec<InDeliverable>)> {
        let in_package = InPackage::within(&self.folder, &file.under(&self.folder))?;
        let (name, paths) = in_package.declared_by(&self.folder)?;
        let files = paths.iter().filter_map(|path| self.file_of(path));
        Some((name, files.collect()))
    }

    /// The module tree of the crate's modules: for each, the module whose `mod` line declares it, with the name it declares it by, and for each module the ones it declares by path. A module's parent is the first of [`Crate::declared_by`] that the crate holds and, where it is on disk, whose code's `mod` lines declare the module; one no found file declares takes the first the crate holds, for a new file.
    ///
    /// # Errors
    /// A file does not read.
    fn tree_of(&self, over: &Over<'_>) -> Result<ModuleTree, LayerError> {
        let mut tree = ModuleTree::default();
        for module in &self.modules {
            let Some((name, candidates)) = self.declared_by(module) else {
                continue;
            };
            let held: Vec<&InDeliverable> = (candidates.iter())
                .filter_map(|candidate| self.modules.get(candidate))
                .collect();
            let mut declaring = None;
            for candidate in &held {
                if !self.found_modules.contains(*candidate) {
                    continue;
                }
                let read = over.reading().read(&self.path(candidate))?;
                let declared = read.and_then(ReadFile::items);
                if declared.is_some_and(|items| items.modules_declared().any(|one| *one == name)) {
                    declaring = Some(*candidate);
                    break;
                }
            }
            if let Some(parent) = declaring.or_else(|| held.first().copied()) {
                tree.parents
                    .insert(module.clone(), (name.clone(), parent.clone()));
                (tree.children.entry(parent.clone()).or_default()).push((name, module.clone()));
            }
        }
        Ok(tree)
    }

    /// The module whose `mod` line declares `file`, with the module name it declares it by; none for a crate root or undeclared file.
    pub(crate) fn parent_of(&self, file: &InDeliverable) -> Option<(&CodeIdent, &InDeliverable)> {
        self.module_tree
            .parents
            .get(file)
            .map(|(name, parent)| (name, parent))
    }

    /// The modules of the crate whose `mod` line declares them in `file`, each with the name its `mod` line declares it by, by path.
    pub(crate) fn children_of<'k>(
        &'k self,
        file: &InDeliverable,
    ) -> impl Iterator<Item = (CodeIdent, &'k InDeliverable)> + 'k {
        (self.module_tree.children.get(file).into_iter().flatten())
            .map(|(name, child)| (name.clone(), child))
    }

    /// All transitive descendant submodules under `src/` declared under `file` in deterministic path order.
    pub(crate) fn descendants_of<'k>(&'k self, file: &InDeliverable) -> Vec<&'k InDeliverable> {
        let mut seen: BTreeSet<&'k InDeliverable> = BTreeSet::new();
        let mut queue: std::collections::VecDeque<&'k InDeliverable> =
            std::collections::VecDeque::new();
        for (_, child) in self.children_of(file) {
            if child.to_string().starts_with("src/")
                && !Crate::is_crate_root(child)
                && seen.insert(child)
            {
                queue.push_back(child);
            }
        }
        while let Some(curr) = queue.pop_front() {
            for (_, child) in self.children_of(curr) {
                if child.to_string().starts_with("src/")
                    && !Crate::is_crate_root(child)
                    && seen.insert(child)
                {
                    queue.push_back(child);
                }
            }
        }
        seen.into_iter().collect()
    }

    /// The words of the modules `file` declares, as a brief says them: each as its `mod` line; none where it declares none.
    pub(crate) fn declared_words(&self, file: &InDeliverable) -> Option<String> {
        let lines: Vec<String> = (self.children_of(file))
            .map(|(name, _)| format!("`mod {name};`"))
            .collect();
        (!lines.is_empty()).then(|| lines.join(", "))
    }

    /// The modules among the units `keys`, each with its key, in the order of `keys`.
    pub(crate) fn modules_among<'k>(
        &'k self,
        keys: &'k [UnitKey],
    ) -> impl Iterator<Item = (&'k UnitKey, &'k InDeliverable)> + 'k {
        (keys.iter()).filter_map(|key| match self.units.get(key)? {
            CodeUnit::Module(file) => Some((key, file)),
            CodeUnit::Node(_) | CodeUnit::Manifest => None,
        })
    }

    /// Whether no `mod` line could declare `file`: it is no root, and none of the files that may declare it ([`Crate::declared_by`]) is among the crate's modules or the files `placing`, nor the library root, which the skeleton writes with its `mod` lines for a crate that holds no root ([`Crate::needs_lib_root`]).
    pub(crate) fn orphaned(
        &self,
        file: &InDeliverable,
        placing: &BTreeSet<&InDeliverable>,
    ) -> bool {
        self.declared_by(file).is_some_and(|(_, parents)| {
            !(parents.iter()).any(|parent| {
                *parent == LIB_RS || self.modules.contains(parent) || placing.contains(parent)
            })
        })
    }

    /// Like [`Crate::mod_lines_refused`], omitting children in `emptied` (modules whose placed
    /// nodes were all relocated away in the same skeleton submission and whose copy was omitted)
    /// and allowing `added_children` (newly targeted submodule files declared by `file`).
    pub(crate) fn mod_lines_refused_with(
        &self,
        file: &InDeliverable,
        at: &RepoPath,
        (items, stood): (&CodeItems, Option<&CodeItems>),
        emptied: &BTreeSet<InDeliverable>,
        added_children: &BTreeMap<CodeIdent, InDeliverable>,
    ) -> Option<fair_base::CitedText<fair_lang::FindingCites>> {
        let mut children: BTreeMap<CodeIdent, &InDeliverable> = self
            .children_of(file)
            .filter(|(_, child)| !emptied.contains(*child))
            .collect();
        for (name, child) in added_children {
            children.entry(name.clone()).or_insert(child);
        }
        let declared: BTreeSet<&CodeIdent> = items.modules_declared().collect();
        let owned: Vec<String> = (children.iter())
            .filter(|(name, _)| !declared.contains(name))
            .map(|(name, child)| format!("`mod {name};` for `{child}`"))
            .collect();
        let accepted = if self.tests_by == TestsBy::Accepted
            && let TestModule::Declared(name, _) =
                items.test_module(fair_rust_tests::ACCEPTED_MODULE)
        {
            Some(name)
        } else {
            None
        };
        let owners: Vec<String> = (declared.iter())
            .filter(|name| !children.contains_key(**name))
            .filter(|name| Some(**name) != accepted)
            .filter(|name| {
                !stood.is_some_and(|was| was.modules_declared().any(|one| one == **name))
            })
            .map(|name| format!("`mod {name};`"))
            .collect();
        if owned.is_empty() && owners.is_empty() {
            return None;
        }
        let mut text = " declares its modules apart from the crate's files.".to_owned();
        if !owners.is_empty() {
            let _ = write!(
                text,
                " No tile owns the file of {}; declare a module only of a file the module map places.",
                owners.join(", ")
            );
        }
        if !owned.is_empty() {
            let _ = write!(text, " It lacks {}.", owned.join(", "));
        }
        Some(
            fair_base::CitedText::new()
                .cite(fair_base::Cited::from(at.clone()))
                .text(&text),
        )
    }

    /// The refusal of `file`, read at `at` (its skeleton copy or its code) with the items `items`, whose `mod` lines do not match the crate's modules: each `mod` line that names no child of [`Crate::children_of`], so no tile owns its file, and each child it declares by no `mod` line; none where they match. A `mod` line that the file held as it `stood` before the task is not refused, such as one of a module that several test targets share. The skeleton's accept and the bodies' accept refuse with it alike.
    pub(crate) fn mod_lines_refused(
        &self,
        file: &InDeliverable,
        at: &RepoPath,
        items: &CodeItems,
        stood: Option<&CodeItems>,
    ) -> Option<fair_base::CitedText<fair_lang::FindingCites>> {
        let emptied = BTreeSet::new();
        self.mod_lines_refused_with(file, at, (items, stood), &emptied, &BTreeMap::new())
    }

    /// Whether the crate lacks a `src/lib.rs` or `src/main.rs` root while submodules under `src/` exist, or while it carries nodes and holds no module at all: the library root is then a module of its own, which the map's placing fills, so the first tile writes the root beside the manifest and no tile is cut before the map.
    fn needs_lib_root(&self) -> bool {
        !self.modules.contains(&LIB_RS)
            && !self.modules.contains(&MAIN_RS)
            && (self.src_submodules().next().is_some()
                || (self.modules.is_empty() && !self.nodes.is_empty()))
    }

    /// Its nodes that are units its layers carry, in the design's order: none of a crate only ties read.
    pub(crate) fn carried_nodes(&self) -> impl Iterator<Item = (UnitKey, NodeKey)> + '_ {
        self.nodes().filter(|(key, _)| self.units.contains_key(key))
    }

    /// The `module_map` unit keys of carried nodes in this crate that are not yet placed in any file and not explicitly tied as `none`.
    pub(crate) fn unplaced_nodes(&self) -> impl Iterator<Item = UnitKey> + '_ {
        self.carried_nodes()
            .filter(|(_, node)| {
                self.placed_in(*node).next().is_none() && !self.tied_none.contains(node)
            })
            .map(|(key, _)| key)
    }

    /// Its modules that are units its layers carry, each after every module it declares ([`Crate::children_of`]) and otherwise by path, so a tile cut over them needs only the code of tiles before it: none of a crate only ties read.
    pub(crate) fn carried_modules(&self) -> impl Iterator<Item = (UnitKey, &InDeliverable)> + '_ {
        let mut ordered: Vec<&InDeliverable> = Vec::new();
        for module in &self.modules {
            if !self.module_tree.parents.contains_key(module) {
                self.push_declared_first(module, &mut ordered);
            }
        }
        (ordered.into_iter())
            .map(|file| (CodeUnit::Module(file.clone()).key(), file))
            .filter(|(key, _)| self.units.contains_key(key))
    }

    /// Pushes the modules `file` declares, each after those it declares, then `file`.
    fn push_declared_first<'k>(
        &'k self,
        file: &'k InDeliverable,
        out: &mut Vec<&'k InDeliverable>,
    ) {
        for (_, child) in self.children_of(file) {
            self.push_declared_first(child, out);
        }
        out.push(file);
    }

    /// The manifest's unit's key and its file, which a crate only ties read has none of.
    pub(crate) fn manifest(&self) -> Option<(UnitKey, &'static InDeliverable)> {
        let key = CodeUnit::Manifest.key();
        self.units.contains_key(&key).then_some((key, &MANIFEST))
    }

    /// The unit whose file is `file`, a module or the manifest, with its key.
    pub(crate) fn unit_of(&self, file: &InDeliverable) -> Option<(UnitKey, &CodeUnit)> {
        let unit = if *file == MANIFEST {
            CodeUnit::Manifest
        } else {
            CodeUnit::Module(file.clone())
        };
        let key = unit.key();
        let found = self.units.get(&key)?;
        Some((key, found))
    }

    /// The unit `key` names.
    pub(crate) fn unit(&self, key: &UnitKey) -> Option<&CodeUnit> {
        self.units.get(key)
    }

    /// The files `node` is placed in: the one rule of where a node lives, which the module map and the skeleton read alike.
    pub(crate) fn placed_in(&self, node: NodeKey) -> impl Iterator<Item = &InDeliverable> + '_ {
        self.placed.get(&node).into_iter().flatten()
    }

    /// The files that carry a `places` row for `node`.
    pub(crate) fn places_of(&self, node: NodeKey) -> impl Iterator<Item = &InDeliverable> + '_ {
        self.places.get(&node).into_iter().flatten()
    }

    /// Whether `node` is a placed declaration of this crate.
    pub(crate) fn is_placed_node(&self, node: NodeKey) -> bool {
        self.nodes.contains(&node)
    }

    /// Whether a `none` row explicitly records that no code in this crate carries `node`.
    pub(crate) fn is_tied_none(&self, node: NodeKey) -> bool {
        self.tied_none.contains(&node)
    }

    /// Appends the crate's existing manifest, lint config, and integration test paths to a worker brief so `module_map` and `skeleton` read declared dependencies, lint rules, and external contracts before designing modules or stubs.
    pub(crate) fn push_context(&self, over: &Over<'_>, out: &mut String) {
        let manifest = self
            .manifest()
            .map(|(_, file)| self.path(file))
            .filter(|path| over.files().is_file(path).unwrap_or(false));
        let local_clippy = self.path(&fair_base::fixed!(InDeliverable, "clippy.toml"));
        let root_clippy = fair_base::fixed!(RepoPath, "clippy.toml");
        let clippy = [local_clippy, root_clippy]
            .into_iter()
            .find(|path| over.files().is_file(path).unwrap_or(false));
        let tests: Vec<String> = self
            .found_modules
            .iter()
            .filter(|file| {
                InPackage::within(&self.folder, &self.path(file))
                    .is_some_and(|in_pkg| in_pkg.is_rust_test())
            })
            .map(|file| format!("`{}`", self.path(file)))
            .collect();
        if manifest.is_some() || clippy.is_some() || !tests.is_empty() || !self.params.is_empty() {
            out.push_str("\nCrate context (read before deciding):\n");
            let _ = writeln!(out, "- Implementor: `{}`", self.lang);
            if !self.params.is_empty() {
                let listed: Vec<String> = self.params.iter().map(|p| format!("`{p}`")).collect();
                let _ = writeln!(out, "- Implementor params: {}", listed.join(", "));
            }
            if let Some(path) = manifest {
                let _ = writeln!(out, "- Manifest: `{path}`");
            }
            if let Some(path) = clippy {
                let _ = writeln!(out, "- Lint config: `{path}`");
            }
            if !tests.is_empty() {
                let _ = writeln!(out, "- Existing tests: {}", tests.join(", "));
            }
            out.push_str(
                "Read the manifest, lint config, and existing test files before deciding modules and Rust items. Use the crate's declared dependencies and implement the public types, traits, and entrypoints the tests and lint rules require instead of inventing local stand-ins.\n",
            );
        }
        crate::context::push_upstream_idioms(over, &self.folder, &MANIFEST, out);
        Self::push_shared_bindings(over, out);
        self.push_downstream_consumers(over, out);
    }

    /// What the checklist says of the fields of the opaque record `node`, placed in `file`: those `.fair` marks `pub`, and each field the design reads from other modules with those modules, by [`Crate::read_from`].
    fn opaque_fields(
        &self,
        design: &fair_lang::Design,
        node: NodeKey,
        file: &InDeliverable,
    ) -> String {
        let pub_fields = design.node_opaque_pub_fields(node);
        let read = self.read_from(design, node, file).fields;
        let elsewhere = if read.is_empty() {
            String::new()
        } else {
            let each: Vec<String> = (read.iter())
                .map(|(field, from)| format!("`{field}` (from {})", ReadFrom::shown(from.keys())))
                .collect();
            format!(
                "; the design reads {} from other modules, so each of those fields, or a `fn` of its name reading it, is `pub(crate)`",
                each.join(" and ")
            )
        };
        if pub_fields.is_empty() && read.is_empty() {
            "all fields private".to_owned()
        } else if pub_fields.is_empty() {
            format!("no field pub{elsewhere}")
        } else {
            let list: Vec<&str> = pub_fields.iter().map(String::as_str).collect();
            format!("only pub fields = {}{elsewhere}", list.join(", "))
        }
    }

    /// Appends a complete, untruncated checklist of every placed declaration in `units`/`stale`
    /// together with transparent-vs-opaque field visibility, every declared child inherent `pub op`
    /// (`Type::method`), and every `pub provides` clause so `skeleton` never omits a declared op or
    /// misclassifies field visibility even when governing `.fair` rules exceed the verbatim cap.
    pub(crate) fn push_placed_api_checklist(
        &self,
        over: &Over<'_>,
        units: &[UnitKey],
        stale: &[UnitKey],
        out: &mut String,
    ) {
        let target_units = if stale.is_empty() { units } else { stale };
        let design = over.design();

        let mut ops_by_parent: BTreeMap<NodeKey, Vec<(String, NodeKey)>> = BTreeMap::new();
        for (child, (name, kinds, _)) in self.answered() {
            if !kinds.contains(&ItemKind::METHOD) {
                continue;
            }
            let parts::AnswerName::Symbol(sym) = name else {
                continue;
            };
            let Some(parent) = design.node(child).and_then(|n| n.parent) else {
                continue;
            };
            ops_by_parent
                .entry(parent)
                .or_default()
                .push((sym.to_owned(), child));
        }

        let mut provides_by_parent: BTreeMap<NodeKey, Vec<NodeKey>> = BTreeMap::new();
        for part in over.nodes() {
            if let Some(node) = part.as_node()
                && node.kind == fair_lang::PartKind::Provision
                && let Some(parent) = node.parent
            {
                provides_by_parent.entry(parent).or_default().push(node.key);
            }
        }

        let mut lines = String::new();
        for (_, file) in self.modules_among(target_units) {
            for (_, node) in self.placed_at(file) {
                let Some(part) = design.node(node) else {
                    continue;
                };
                let is_opaque = design.node_is_opaque(node);
                let head = surface_or_whole(design, node, compact_fair_decl_head)
                    .unwrap_or_else(|| design.shown(node).cited().to_string());
                if is_opaque {
                    let fields = self.opaque_fields(design, node, file);
                    let _ = writeln!(lines, "- `{head}` (in `{file}`) [opaque: {fields}]");
                } else if part.kind == fair_lang::PartKind::Record && design.node_is_pub(node) {
                    let _ = writeln!(
                        lines,
                        "- `{head}` (in `{file}`) [transparent: all fields pub]"
                    );
                } else {
                    let _ = writeln!(lines, "- `{head}` (in `{file}`)");
                }
                if let Some(ops) = ops_by_parent.get(&node) {
                    for (sym, child) in ops {
                        let sig = surface_or_whole(design, *child, compact_fair_op_sig)
                            .unwrap_or_default();
                        if sig.is_empty() {
                            let _ = writeln!(lines, "  - required pub op `{sym}`");
                        } else {
                            let _ = writeln!(lines, "  - required pub op `{sym}`: `{sig}`");
                        }
                    }
                }
                if let Some(provs) = provides_by_parent.get(&node) {
                    for prov in provs {
                        if let Some(raw) = design.whole(*prov) {
                            let first = raw.lines().next().unwrap_or("").trim();
                            if !first.is_empty() {
                                let _ = writeln!(lines, "  - provides: `{first}`");
                            }
                        }
                    }
                }
            }
        }
        if !lines.is_empty() {
            out.push_str(
                "\nDeclared public surface checklist (every placed type, field visibility, and required `pub op` in this task):\n",
            );
            out.push_str(&lines);
        }
    }

    /// Appends bounded, deduplicated verbatim `.fair` source excerpts for the task's scoped nodes
    /// (placed, tied, and governing `rule`/`machine` nodes for the task's modules) in deterministic
    /// priority-then-file-and-line order (placed/tied nodes before governing rules), stopping
    /// cleanly at a node boundary once [`MAX_INLINE_FAIR_BYTES`] would be exceeded and emitting
    /// concise `file:line` overflow pointers for remaining nodes.
    pub(crate) fn push_scoped_fair_excerpts(
        &self,
        over: &Over<'_>,
        units: &[UnitKey],
        stale: &[UnitKey],
        out: &mut String,
    ) {
        self.push_scoped_fair_excerpts_with(over, units, stale, ExcerptScope::Full, out);
    }

    /// Appends bounded `.fair` public-surface and law excerpts for `skeleton` briefs and audits:
    /// renders declarations through [`fair_lang::Design::surface`] (stripping private model fields
    /// from `pub opaque` records, private ops, and implementation bodies) and omits private `.fair`
    /// helper functions and unreferenced modeling types so `skeleton` designs idiomatic Rust
    /// representations instead of transcribing `.fair` internals.
    pub(crate) fn push_skeleton_fair_excerpts(
        &self,
        over: &Over<'_>,
        units: &[UnitKey],
        stale: &[UnitKey],
        out: &mut String,
    ) {
        self.push_scoped_fair_excerpts_with(over, units, stale, ExcerptScope::SkeletonSurface, out);
    }

    fn collect_scoped_fair_excerpts<'a>(
        &self,
        over: &Over<'a>,
        units: &[UnitKey],
        stale: &[UnitKey],
        scope: ExcerptScope,
    ) -> Vec<ScopedFairExcerpt<'a>> {
        let target_units = if stale.is_empty() { units } else { stale };
        let design = over.design();
        let mut placed_or_tied: BTreeSet<NodeKey> = BTreeSet::new();
        let mut scoped: BTreeSet<NodeKey> = BTreeSet::new();
        let mut deferred_gov_types: BTreeSet<NodeKey> = BTreeSet::new();
        for (_, file) in self.modules_among(target_units) {
            for (_, node) in self.placed_at(file) {
                placed_or_tied.insert(node);
                scoped.insert(node);
            }
            for node in self.tied_at(file) {
                placed_or_tied.insert(node);
                scoped.insert(node);
            }
            for &node in self.governing_at(file) {
                match scope {
                    ExcerptScope::Full => {
                        scoped.insert(node);
                    }
                    ExcerptScope::SkeletonSurface => {
                        if let Some(part) = design.node(node) {
                            match part.kind {
                                fair_lang::PartKind::Rule
                                | fair_lang::PartKind::Machine
                                | fair_lang::PartKind::Const => {
                                    scoped.insert(node);
                                }
                                fair_lang::PartKind::Record
                                | fair_lang::PartKind::Enum
                                | fair_lang::PartKind::Type => {
                                    deferred_gov_types.insert(node);
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
        }
        if scope == ExcerptScope::SkeletonSurface && !deferred_gov_types.is_empty() {
            expand_surface_governing_types(design, &deferred_gov_types, &mut scoped);
        }
        if scoped.is_empty() {
            return Vec::new();
        }
        // Drop nested children whose enclosing ancestor is already in `scoped` because
        // `Design::whole(ancestor)` / `Design::surface(ancestor)` already includes its surface.
        let mut excerpts: Vec<ScopedFairExcerpt<'a>> = scoped
            .iter()
            .copied()
            .filter(|&node| {
                let mut parent = design.node(node).and_then(|n| n.parent);
                while let Some(anc) = parent {
                    if scoped.contains(&anc) {
                        return false;
                    }
                    parent = design.node(anc).and_then(|n| n.parent);
                }
                true
            })
            .filter_map(|key| {
                let part = design.part(&PartKey::Section(key))?;
                let raw = design.whole(key)?;
                let loc = part.at();
                let span = format_fair_span(&loc, raw);
                let shown = design.shown(key).cited().to_string();
                let is_placed = placed_or_tied.contains(&key);
                let source: Cow<'a, str> = match scope {
                    ExcerptScope::Full => Cow::Borrowed(raw),
                    ExcerptScope::SkeletonSurface => match design.surface(key) {
                        Some(fair_lang::DeclSurface::Shown(text)) => Cow::Owned(text),
                        Some(fair_lang::DeclSurface::Hidden) => return None,
                        None => Cow::Borrowed(raw),
                    },
                };
                Some(ScopedFairExcerpt {
                    is_placed,
                    loc,
                    key,
                    shown,
                    span,
                    source,
                })
            })
            .collect();
        excerpts.sort_by(|a, b| (!a.is_placed, &a.loc, a.key).cmp(&(!b.is_placed, &b.loc, b.key)));
        excerpts
    }

    fn push_scoped_fair_excerpts_with(
        &self,
        over: &Over<'_>,
        units: &[UnitKey],
        stale: &[UnitKey],
        scope: ExcerptScope,
        out: &mut String,
    ) {
        let excerpts = self.collect_scoped_fair_excerpts(over, units, stale, scope);
        if excerpts.is_empty() {
            return;
        }

        let header = match scope {
            ExcerptScope::Full => SCOPED_FAIR_HEADER,
            ExcerptScope::SkeletonSurface => SCOPED_FAIR_SURFACE_HEADER,
        };
        let mut inlined = String::new();
        let mut overflow: Vec<&ScopedFairExcerpt<'_>> = Vec::new();
        let mut stopped = false;

        for excerpt in &excerpts {
            if stopped {
                overflow.push(excerpt);
                continue;
            }
            let mut block = String::new();
            let _ = writeln!(
                block,
                "- `{}` (`{}`, `{}`):\n```fair\n{}\n```",
                excerpt.shown, excerpt.key, excerpt.span, excerpt.source
            );
            let next_len = header
                .len()
                .saturating_add(inlined.len())
                .saturating_add(block.len());
            if next_len > MAX_INLINE_FAIR_BYTES {
                stopped = true;
                overflow.push(excerpt);
            } else {
                inlined.push_str(&block);
            }
        }

        if !inlined.is_empty() {
            out.push_str(header);
            out.push_str(&inlined);
        }
        if !overflow.is_empty() {
            let _ = writeln!(
                out,
                "\nRemaining scoped `.fair` nodes omitted (exceeded {MAX_INLINE_FAIR_BYTES}-byte inline cap; inspect only what you need):"
            );
            for excerpt in overflow.iter().take(MAX_OVERFLOW_POINTERS) {
                let _ = writeln!(
                    out,
                    "- `{}` (`{}`) at `{}`",
                    excerpt.shown, excerpt.key, excerpt.span
                );
            }
            if overflow.len() > MAX_OVERFLOW_POINTERS {
                let omitted = overflow.len() - MAX_OVERFLOW_POINTERS;
                let _ = writeln!(out, "- ... and {omitted} more scoped nodes omitted");
            }
        }
    }

    /// Appends downstream crates in this repository that depend on this deliverable (either by
    /// `.fair` design imports or by a Cargo path dependency) so `module_map`, `skeleton`, and
    /// `bodies` workers inspect real consumer call sites when shaping public APIs.
    pub(crate) fn push_downstream_consumers(&self, over: &Over<'_>, out: &mut String) {
        let design = over.design();
        let own_key = over.deliverable().key;
        let own_nodes: BTreeSet<NodeKey> = over
            .nodes()
            .filter_map(fair_lang::Part::as_node)
            .map(|n| n.key)
            .collect();
        let own_pkg = over
            .files()
            .read_as::<Manifest>(&self.path(&MANIFEST))
            .ok()
            .and_then(|file| file.present().ok().flatten())
            .and_then(|manifest| manifest.package_name());

        let mut consumers: BTreeSet<RepoDir> = BTreeSet::new();
        for other in design.deliverables().of(&crate::target::CRATE) {
            if other.deliverable().key == own_key {
                continue;
            }
            let uses_design = design
                .external_uses(other.deliverable())
                .into_iter()
                .any(|node| own_nodes.contains(&node));
            let uses_path_dep = own_pkg.as_ref().is_some_and(|pkg| {
                let manifest_path = MANIFEST.under(other.ships());
                over.files()
                    .read_as::<Manifest>(&manifest_path)
                    .ok()
                    .and_then(|file| file.present().ok().flatten())
                    .is_some_and(|manifest| manifest.path_dependency_names().contains(pkg))
            });
            if uses_design || uses_path_dep {
                consumers.insert(other.ships().clone());
            }
        }
        crate::context::push_clippy_canonical_paths(over, own_pkg.as_ref(), out);
        if consumers.is_empty() {
            return;
        }
        out.push_str("\nDownstream consumers:\n");
        let max_shown = 12;
        for dir in consumers.iter().take(max_shown) {
            let _ = writeln!(out, "- `{dir}`");
        }
        if consumers.len() > max_shown {
            let _ = writeln!(out, "- (+{} more)", consumers.len() - max_shown);
        }
        out.push_str(
            "Where `.fair` declares the public API, follow the design. For Rust details `.fair` cannot express (lifetimes, borrows, iterators, traits, and concrete workspace error types), match the downstream consumers listed above.\n",
        );
        crate::context::push_downstream_caller_examples(over, own_pkg.as_ref(), &consumers, out);
        let own_dir = self.folder.to_string();
        let own_dir = own_dir.trim_end_matches('/');
        let path_matches = |dir: &str, raw: &str| {
            let candidate = if let Some((_, value)) = raw.split_once('=') {
                value
            } else if raw.starts_with('-') {
                return false;
            } else {
                raw
            };
            let trimmed = candidate.trim_start_matches("./").trim_end_matches('/');
            let prefix = trimmed.strip_suffix("/Cargo.toml").unwrap_or(trimmed);
            !prefix.is_empty() && (dir == prefix || dir.starts_with(&format!("{prefix}/")))
        };
        let mut downstream_checks: BTreeSet<String> = BTreeSet::new();
        for check in design.deliverables().checks() {
            let hits_consumer = check.args.iter().any(|arg| {
                !path_matches(own_dir, arg)
                    && consumers.iter().any(|dir| {
                        let d = dir.to_string();
                        path_matches(d.trim_end_matches('/'), arg)
                    })
            });
            if hits_consumer {
                downstream_checks.insert(format!("`{}`", check.name));
            }
        }
        if !downstream_checks.is_empty() {
            let list: Vec<&str> = downstream_checks.iter().map(String::as_str).collect();
            let _ = writeln!(
                out,
                "Run these downstream checks via `check` before submitting to verify downstream callers compile against your public API: {}.",
                list.join(", ")
            );
        }
    }

    /// Upstream tokens this crate's `bodies` layer must wait on: direct `.fair` external uses
    /// plus every code deliverable reachable transitively through Cargo path dependencies and
    /// `.fair` external uses (excluding this deliverable itself).
    pub(crate) fn upstream_needs(over: &Over<'_>) -> BTreeSet<Token> {
        let design = over.design();
        let own_key = over.deliverable().key;
        let mut needs: BTreeSet<Token> = design
            .external_uses(over.deliverable())
            .into_iter()
            .map(|node| Token::Part(PartKey::Section(node)))
            .collect();

        let crates: Vec<_> = design.deliverables().of(&crate::target::CRATE).collect();
        let mut pkg_to_deliv: BTreeMap<CrateName, NodeKey> = BTreeMap::new();
        let mut raw_path_deps: BTreeMap<NodeKey, BTreeSet<CrateName>> = BTreeMap::new();
        for entry in &crates {
            let key = entry.deliverable().key;
            let manifest_path = MANIFEST.under(entry.ships());
            if let Some(manifest) = over
                .files()
                .read_as::<Manifest>(&manifest_path)
                .ok()
                .and_then(|file| file.present().ok().flatten())
            {
                if let Some(pkg) = manifest.package_name() {
                    pkg_to_deliv.insert(pkg, key);
                }
                raw_path_deps.insert(key, manifest.path_dependency_names());
            }
        }

        let mut visited: BTreeSet<NodeKey> = BTreeSet::from([own_key]);
        let mut queue: VecDeque<NodeKey> = VecDeque::from([own_key]);
        // Workspace-wide checks (e.g. `cargo clippy --manifest-path <ws>/Cargo.toml --workspace`)
        // load every sibling member of the enclosing Cargo workspace. Wait on external path-dep
        // crates outside the workspace that any sibling member depends on, without creating cycles
        // among siblings inside the same workspace.
        if let Some(own_entry) = crates.iter().find(|e| e.deliverable().key == own_key) {
            let own_ship = own_entry.ships().to_string();
            let own_parent = own_ship
                .trim_end_matches('/')
                .rsplit_once('/')
                .map(|(parent, _)| parent.to_owned());
            if let Some(ws_parent) = own_parent
                && let Ok(ws_manifest) = format!("{ws_parent}/Cargo.toml").parse::<RepoPath>()
                && over.files().is_file(&ws_manifest).unwrap_or(false)
            {
                let siblings: BTreeSet<NodeKey> = crates
                    .iter()
                    .filter(|e| {
                        let ship = e.ships().to_string();
                        ship.trim_end_matches('/')
                            .rsplit_once('/')
                            .is_some_and(|(p, _)| p == ws_parent)
                    })
                    .map(|e| e.deliverable().key)
                    .collect();
                for &sib in &siblings {
                    if let Some(dep_names) = raw_path_deps.get(&sib) {
                        for dep_name in dep_names {
                            if let Some(&dep_key) = pkg_to_deliv.get(dep_name)
                                && !siblings.contains(&dep_key)
                                && visited.insert(dep_key)
                            {
                                queue.push_back(dep_key);
                            }
                        }
                    }
                }
            }
        }
        while let Some(cur) = queue.pop_front() {
            if let Some(dep_names) = raw_path_deps.get(&cur) {
                for dep_name in dep_names {
                    if let Some(&dep_key) = pkg_to_deliv.get(dep_name)
                        && visited.insert(dep_key)
                    {
                        queue.push_back(dep_key);
                    }
                }
            }
            if let Some(cur_entry) = crates.iter().find(|e| e.deliverable().key == cur) {
                for ext_node in design.external_uses(cur_entry.deliverable()) {
                    let Some(part) = design.part(&PartKey::Section(ext_node)) else {
                        continue;
                    };
                    for candidate in &crates {
                        let cand_key = candidate.deliverable().key;
                        if !visited.contains(&cand_key)
                            && design.holds_part(candidate.deliverable(), part)
                            && visited.insert(cand_key)
                        {
                            queue.push_back(cand_key);
                        }
                    }
                }
            }
        }

        for dep_key in visited {
            if dep_key != own_key {
                needs.insert(Token::Part(PartKey::Section(dep_key)));
            }
        }
        needs
    }

    /// Appends existing implementations (`ties.tsv` `carries` rows and dependency skeleton paths)
    /// for external `.fair` symbols imported by this package's covered nodes, so workers reuse
    /// shared vocabulary across layers instead of inventing parallel local helpers.
    pub(crate) fn push_shared_bindings(over: &Over<'_>, out: &mut String) {
        let design = over.design();
        let own_key = over.deliverable().key;
        let external = design.external_uses(over.deliverable());
        if external.is_empty() {
            return;
        }
        // (design_node_path, code_file_path) -> (dep_skeleton_path, items_with_facts)
        let mut grouped: BTreeMap<(String, RepoPath), (Option<RepoPath>, Vec<String>)> =
            BTreeMap::new();
        for node in external {
            let Ok(rows) = over.code_rows(node) else {
                continue;
            };
            let cited = design.shown(node).cited().to_string();
            for (code_path, row) in rows {
                if row.tie().role() != fair_ties::TieRole::code(fair_ties::CodeRole::CARRIES) {
                    continue;
                }
                let Some(file_at) = row.tie().file() else {
                    continue;
                };
                if file_at.deliverable == own_key {
                    continue;
                }
                let skel_dir = KeptFolder::Shared
                    .dir()
                    .below(&RepoDir::from(&CRATE_KEPT))
                    .below(&RepoDir::from(&file_at.deliverable))
                    .below(&RepoDir::from(CodeLayer::Skeleton.name().name()));
                let skel_path = Some(file_at.path.under(&skel_dir))
                    .filter(|p| over.files().is_file(p).unwrap_or(false));
                let entry = grouped
                    .entry((cited.clone(), code_path.clone()))
                    .or_insert_with(|| (skel_path, Vec::new()));
                if let Some(item) = row.tie().item() {
                    let rendered = match row.item() {
                        Some(read_item) => format!("`{item}` (`{}`)", read_item.facts()),
                        None => format!("`{item}`"),
                    };
                    if !entry.1.contains(&rendered) {
                        entry.1.push(rendered);
                    }
                }
            }
        }
        if grouped.is_empty() {
            return;
        }
        out.push_str(
            "\nShared vocabulary from imported packages (reuse these existing implementations instead of writing parallel local helpers; call the design tool with `trace`, `ties`, or `show` to inspect any imported symbol):\n",
        );
        for ((cited, code_path), (skel_path, items)) in grouped {
            let _ = write!(out, "- `{cited}` -> `{code_path}`");
            if !items.is_empty() {
                let max_items = 5;
                let shown: Vec<&str> = items.iter().take(max_items).map(String::as_str).collect();
                let _ = write!(out, ": {}", shown.join(", "));
                if items.len() > max_items {
                    let _ = write!(out, " (+{} more)", items.len() - max_items);
                }
            }
            if let Some(skel) = skel_path {
                let _ = write!(out, " (skeleton `{skel}`)");
            }
            out.push('\n');
        }
    }

    /// The nodes a row of any role ties to `file`, those a module carries and those it only tests or answers alike.
    pub(crate) fn tied_at<'k>(
        &'k self,
        file: &'k InDeliverable,
    ) -> impl Iterator<Item = NodeKey> + 'k {
        (self.tied.iter())
            .filter(move |(_, files)| files.contains(file))
            .map(|(node, _)| *node)
    }

    /// Untied governing nodes (`rule` and `machine`) whose referenced nodes are placed in `file`, in the design's order.
    pub(crate) fn governing_at(&self, file: &InDeliverable) -> &[NodeKey] {
        self.governing.get(file).map_or(&[], Vec::as_slice)
    }

    /// The modules the code of `node` is written in: each file that places it or its nearest placed ancestor, else any one of the modules its top-level node governs. None for a node of a rule under no machine, which is a test.
    fn written_in(&self, design: &fair_lang::Design, node: NodeKey) -> WrittenIn<'_> {
        let mut chain = Vec::new();
        let mut at = Some(node);
        while let Some(key) = at {
            let Some(part) = design.node(key) else {
                return WrittenIn::Each(BTreeSet::new());
            };
            chain.push((key, part.kind));
            at = part.parent;
        }
        let kind = |of: fair_lang::PartKind| chain.iter().any(|(_, kind)| *kind == of);
        if kind(fair_lang::PartKind::Rule) && !kind(fair_lang::PartKind::Machine) {
            return WrittenIn::Each(BTreeSet::new());
        }
        if let Some(files) = chain.iter().find_map(|(key, _)| self.placed.get(key)) {
            return WrittenIn::Each(files.iter().collect());
        }
        let top = chain.last().map(|(key, _)| *key);
        WrittenIn::Any(
            (self.governing.iter())
                .filter(|(_, nodes)| top.is_some_and(|top| nodes.contains(&top)))
                .map(|(file, _)| file)
                .collect(),
        )
    }

    /// Whether code of the module `from` may name an item of the module `own` that has `visibility`, by the modules' paths in the crate.
    pub(crate) fn reaches(
        &self,
        visibility: Visibility,
        own: &InDeliverable,
        from: &InDeliverable,
    ) -> bool {
        let path = |file: &InDeliverable| {
            InPackage::within(&self.folder, &file.under(&self.folder))
                .map_or_default(|in_package| in_package.rust_module())
        };
        visibility.reaches(&path(own), &path(from))
    }

    /// Where the design reads `node`, carried by an item of `file`, from modules that do not see an item private to `file`: the one rule of the visibility a carry gives an item and its fields, which the skeleton's brief states and its accept checks. A node reading `node` or one of its cases needs the item, and one reading a field of it needs that field, or an accessor of its name, each visible from the module its code is written in. A node written in any one of several modules reads from none of them where one sees what is private to `file`, since its code can sit there. A `.fair` item that is not `pub` is seen across its crate, and `opaque` hides a field outside the crate, so `pub(crate)` meets both.
    pub(crate) fn read_from(
        &self,
        design: &fair_lang::Design,
        node: NodeKey,
        file: &InDeliverable,
    ) -> ReadFrom {
        let sees = |module: &InDeliverable| self.reaches(Visibility::Private, file, module);
        let outside = |readers: &mut dyn Iterator<Item = NodeKey>| {
            let mut from = BTreeMap::new();
            for reader in readers {
                let modules = match self.written_in(design, reader) {
                    WrittenIn::Any(modules) if modules.iter().any(|module| sees(module)) => {
                        continue;
                    }
                    WrittenIn::Each(modules) | WrittenIn::Any(modules) => modules,
                };
                for module in modules.into_iter().filter(|module| !sees(module)) {
                    from.entry(module.clone()).or_insert(reader);
                }
            }
            from
        };
        let fields = (design.field_readers(node).into_iter())
            .map(|(field, readers)| (field, outside(&mut readers.into_iter())))
            .filter(|(_, from)| !from.is_empty())
            .collect();
        ReadFrom {
            item: outside(&mut design.readers(node)),
            fields,
        }
    }

    /// The nodes a `places` row puts in `file`: the module map's placing, which wakes the file's units.
    pub(crate) fn places_at<'k>(
        &'k self,
        file: &'k InDeliverable,
    ) -> impl Iterator<Item = NodeKey> + 'k {
        (self.places.iter())
            .filter(move |(_, files)| files.contains(file))
            .map(|(node, _)| *node)
    }

    /// The nodes whose content the code of `file` answers to with no item tied to them there, so no stamp shows it: each node placed there that no `carries` or `tests` row ties to an item of it, and each rule governing it that no row of the crate ties.
    pub(crate) fn unitemed_at<'k>(
        &'k self,
        file: &'k InDeliverable,
    ) -> impl Iterator<Item = NodeKey> + 'k {
        let placed = (self.places_at(file)).filter(move |node| !self.itemed_in(*node, file));
        let governing =
            (self.governing_at(file).iter().copied()).filter(|node| !self.tied.contains_key(node));
        placed.chain(governing)
    }

    /// Whether a `carries` or `tests` row ties `node` to an item of `file`.
    fn itemed_in(&self, node: NodeKey, file: &InDeliverable) -> bool {
        (self.itemed.get(&node)).is_some_and(|files| files.contains(file))
    }

    /// Whether a carry owes `node` its item, not a tie: the crate is carried and the module map places the node in a file where no row ties it to an item.
    pub(crate) fn owes_item(&self, node: NodeKey) -> bool {
        self.carried
            && (self.places.get(&node).into_iter().flatten())
                .any(|file| !self.itemed_in(node, file))
    }

    /// The nodes placed in `file`, in the design's order, each with its unit's key.
    pub(crate) fn placed_at<'k>(
        &'k self,
        file: &'k InDeliverable,
    ) -> impl Iterator<Item = (UnitKey, NodeKey)> + 'k {
        (self.nodes()).filter(move |(_, node)| self.placed_in(*node).any(|one| one == file))
    }

    /// What `file` lacks against the design as `read`, its copy or its code, holds it, by the crate's rows of `over` with `stated`, the rows a worker states with a result, applied: each node placed in `file` that no `carries` row there names an item of `read` for and no standing `tests` row answers, and each item of `read` that only rows of nodes no code carries name: those the design no longer has, and those that declare a deliverable or a check. The one answer of a module's conformance, which the skeleton reads of its copy and the bodies of the code, at a revision and of a result alike.
    ///
    /// # Errors
    /// A file a row names does not read.
    pub(crate) fn unrealized(
        &self,
        over: &Over<'_>,
        file: &InDeliverable,
        read: Option<&ReadFile>,
        stated: &[StatedRow],
    ) -> Result<Unrealized, LayerError> {
        let (places, carries, tests) = (
            TieRole::code(CodeRole::PLACES),
            TieRole::code(CodeRole::CARRIES),
            TieRole::code(CodeRole::TESTS),
        );
        let gone: BTreeSet<RowKey> = (stated.iter())
            .filter(|row| row.removes())
            .map(|row| row.tie().row_key())
            .collect();
        let mut rows: Vec<Tie> = Vec::new();
        let mut placing = BTreeSet::new();
        let mut newly_placed = BTreeSet::new();
        let mut tested = BTreeSet::new();
        for row in over.rows()? {
            let tie = row.tie();
            if gone.contains(&tie.row_key()) {
                continue;
            }
            if tie.role() == tests && row.fallen().is_none() {
                tested.extend(tie.node());
            }
            if let Some((node, _)) = tie.node_code_at(file) {
                placing.insert(node);
            }
            rows.push(tie.clone());
        }
        for row in stated.iter().filter(|row| !row.removes()) {
            if row.tie().role() == tests {
                tested.extend(row.node());
            }
            if row.tie().role() == places
                && let Some((node, _)) = row.tie().node_code_at(file)
            {
                placing.insert(node);
                newly_placed.insert(node);
            }
            rows.push(row.tie().clone());
        }
        let design = over.design();
        let mut itemed = BTreeSet::new();
        let (mut live_items, mut gone_items) = (BTreeSet::new(), BTreeSet::new());
        for tie in rows.iter().filter(|tie| tie.role() == carries) {
            let Some((node, Some(item))) = tie.node_code_at(file) else {
                continue;
            };
            if read.is_none_or(|read| read.find(item).is_none()) {
                continue;
            }
            if design.part(&PartKey::Section(node)).is_some()
                && !design.deliverables().declares(&node)
            {
                itemed.insert(node);
                live_items.insert(item.clone());
            } else {
                gone_items.insert(item.clone());
            }
        }
        let mut expected_nodes: BTreeSet<NodeKey> = self
            .placed_at(file)
            .map(|(_, node)| node)
            .filter(|node| placing.contains(node))
            .collect();
        for node in newly_placed {
            if self.nodes.contains(&node) {
                expected_nodes.insert(node);
            }
        }
        Ok(Unrealized {
            nodes: expected_nodes
                .into_iter()
                .filter(|node| !itemed.contains(node) && !tested.contains(node))
                .collect(),
            items: gone_items.difference(&live_items).cloned().collect(),
            unshown: BTreeSet::new(),
        })
    }

    /// The path from the repository's top of `file`, under its folder.
    pub(crate) fn path(&self, file: &InDeliverable) -> RepoPath {
        file.under(&self.folder)
    }

    /// The path under its folder of `path`, from the repository's top; none where its folder does not hold it.
    pub(crate) fn file_of(&self, path: &RepoPath) -> Option<InDeliverable> {
        InDeliverable::within(&self.folder, path)
    }

    /// Whether `file`, under its folder, is a Rust source file with a place in its package.
    pub(crate) fn is_source(&self, file: &InDeliverable) -> bool {
        is_source(&self.folder, file)
    }

    /// Whether `file`, under its folder, is one of its modules: a module unit, or any Rust file
    /// under `src/`, as one a result adds before a unit holds it.
    pub(crate) fn holds_module(&self, file: &InDeliverable) -> bool {
        matches!(self.unit_of(file), Some((_, CodeUnit::Module(_))))
            || crate::hygiene::is_src_rust_file(file)
    }

    /// Its folder.
    pub(crate) fn folder(&self) -> &RepoDir {
        &self.folder
    }

    /// Whether its declaration lets the layers write it, as one not `ties_only` does.
    pub(crate) fn carried(&self) -> bool {
        self.carried
    }

    /// Whether its declaration requires every non-test item to have a `carries` tie.
    pub(crate) fn adopted(&self) -> bool {
        self.adopted
    }

    /// The selected code implementor pass name (e.g. `rust`).
    pub(crate) fn lang(&self) -> &fair_base::Name {
        &self.lang
    }

    /// Optional implementor-specific parameters declared on the deliverable.
    pub(crate) fn params(&self) -> &BTreeSet<String> {
        &self.params
    }

    /// The design folders of its scope.
    pub(crate) fn scope(&self) -> &BTreeSet<FolderPath> {
        &self.scope
    }

    /// The crate as the code target's words name it.
    pub(crate) fn shown(&self) -> crate::CrateAt<'_> {
        crate::CrateAt(&self.folder)
    }

    /// The skeleton's tree directory.
    pub(crate) fn tree(&self) -> &RepoDir {
        &self.tree
    }

    /// The path from the repository's top of the copy of `file` in the skeleton's tree.
    pub(crate) fn tree_path(&self, file: &InDeliverable) -> RepoPath {
        file.under(&self.tree)
    }

    /// The index of its modules' references, read through the revision's one reading the first time a position asks.
    ///
    /// # Errors
    /// A module does not read.
    pub(crate) fn index(&self, over: &Over<'_>) -> Result<&CodeIndex, LayerError> {
        if let Some(index) = self.index.get() {
            return Ok(index);
        }
        let root: Vec<RepoPath> = self.modules.iter().map(|file| self.path(file)).collect();
        let index = CodeLanguage::RUST.index(over.reading(), &root)?;
        Ok(self.index.get_or_init(|| index))
    }
}

/// The module at `path` as the revision of `over` reads it; none where there is none or it does not read, which lacks every node placed in it.
///
/// # Errors
/// A directory above it does not list.
pub(crate) fn read_module<'a>(
    over: &Over<'a>,
    path: &RepoPath,
) -> Result<Option<&'a ReadFile>, LayerError> {
    match over.reading().read(path) {
        Ok(read) => Ok(read),
        Err(why) if why.file().is_some() => Ok(None),
        Err(why) => Err(why.into()),
    }
}

/// The nodes tied to `file` whose changed design still needs a code decision.
///
/// # Errors
/// A file a row names does not read.
pub(crate) fn unshown(
    over: &Over<'_>,
    file: &InDeliverable,
) -> Result<BTreeSet<NodeKey>, LayerError> {
    Ok(over.ties()?.unshown(over.deliverable().key, file))
}

/// The clause a module's brief adds when `lacks` holds dead items, naming them for the worker to remove along with their rows.
pub(crate) fn dead_items_clause(lacks: &Unrealized) -> Option<String> {
    if lacks.items.is_empty() {
        return None;
    }
    let dead: Vec<String> = lacks.items.iter().map(|item| format!("`{item}`")).collect();
    Some(format!(
        ", which keeps {}, which only rows of a node no code carries name: remove them and those rows",
        dead.join(", ")
    ))
}

/// Refuses a result whose module at `at`, its copy or its code, lacks what `lacks` names: each node placed there that no item stands for, and each item only rows of a node no code carries name. The skeleton's accept and the bodies' accept refuse with it alike.
pub(crate) fn refuse_unrealized(
    over: &Over<'_>,
    at: &RepoPath,
    lacks: &Unrealized,
    out: &mut Writing<'_, Accepting>,
) {
    let design = over.design();
    for &node in &lacks.nodes {
        out.refuse(
            fair_base::CitedText::new()
                .cite(design.shown(node).cited())
                .text(" is placed in ")
                .cite(fair_base::Cited::from(at.clone()))
                .text(", and no `carries` row of it names an item this file declares; declare the item that carries it here and state its row"),
        );
    }
    for item in &lacks.items {
        out.refuse(
            fair_base::CitedText::new()
                .cite(fair_base::Cited::from(at.clone()))
                .text(&format!(
                    " declares `{item}`, which only rows of a node no code carries name, one the design no longer has or one that declares a deliverable or a check; remove the item and those rows"
                )),
        );
    }
}

/// Refuses each comment line in `at` that cites a path in a folder [`KeptFolder`] names,
/// naming the file and 1-based line.
fn refuse_kept_citations(
    at: &RepoPath,
    citations: &[fair_code::KeptCitation],
    out: &mut Writing<'_, Accepting>,
) {
    for site in citations {
        out.refuse(
            fair_base::CitedText::new()
                .cite(fair_base::Cited::from(at.clone()))
                .text(&format!(
                    ":{} cites `{}` in a comment, which lies in a folder the host keeps; remove the path citation and describe the code directly",
                    site.line, site.cited,
                )),
        );
    }
}

/// Refuses kept-folder comment citations in `files` under `base`, skipping any path in
/// `unreadable`.
///
/// # Errors
/// A directory does not list, or a file fails to read for a reader error.
pub(crate) fn refuse_kept_citations_for_files(
    over: &Over<'_>,
    krate: &Crate,
    offered: &fair_layer::Offered<'_>,
    base: &RepoDir,
    files: &BTreeSet<InDeliverable>,
    unreadable: &BTreeSet<RepoPath>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    for file in files {
        let at = file.under(base);
        if unreadable.contains(&at) {
            continue;
        }
        let read = match over.reading().read_in(&at, offered.files()) {
            Ok(Some(read)) => read,
            Ok(None) => continue,
            Err(why) if why.file().is_some() => {
                out.refuse(fair_base::CitedText::from(&why));
                continue;
            }
            Err(why) => return Err(why.into()),
        };
        let citing_dir = krate.path(file).dir();
        let citations = read.kept_citations(&citing_dir, offered.files())?;
        refuse_kept_citations(&at, &citations, out);
    }
    Ok(())
}

/// Refuses kept-folder comment citations in every stale module and every changed Rust source file
/// under `base` (the crate's folder for bodies, or the skeleton's tree for skeleton), skipping any
/// path already refused as unreadable.
///
/// # Errors
/// A directory does not list, or a file fails to read for a reader error.
pub(crate) fn refuse_kept_citations_in(
    task: &fair_layer::TaskOver<'_, Crate>,
    offered: &fair_layer::Offered<'_>,
    base: &RepoDir,
    unreadable: &BTreeSet<RepoPath>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    let krate = task.shape();
    let mut files: BTreeSet<InDeliverable> = (krate.modules_among(task.facts().stale))
        .map(|(_, file)| file.clone())
        .collect();
    for path in offered.changed().paths() {
        if CodeLanguage::of_source(path) != Some(CodeLanguage::RUST) {
            continue;
        }
        if base.is_top() && KeptFolder::of(path).is_some() {
            continue;
        }
        if let Some(file) = InDeliverable::within(base, path) {
            files.insert(file);
        }
    }
    refuse_kept_citations_for_files(task.over(), krate, offered, base, &files, unreadable, out)
}

/// Whether `file`, under the crate's folder `folder`, is a Rust source file with a place in its package, whose folder is the crate's.
fn is_source(folder: &RepoDir, file: &InDeliverable) -> bool {
    InPackage::within(folder, &file.under(folder))
        .is_some_and(|in_package| in_package.is_rust_source())
}

/// How much `.fair` specification context to include in scoped excerpts.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ExcerptScope {
    /// Full verbatim `.fair` excerpts for `bodies` and `bodies` audits.
    Full,
    /// Public surface, constants, governing types, and top-level laws for `skeleton`.
    SkeletonSurface,
}

/// Keeps governing private types directly or transitively referenced by a kept public surface
/// or machine (e.g., a state enum for a machine or a config record in a public signature), while
/// omitting private `.fair` modeling types only used inside hidden opaque fields or bodies.
fn expand_surface_governing_types(
    design: &fair_lang::Design,
    deferred_gov_types: &BTreeSet<NodeKey>,
    scoped: &mut BTreeSet<NodeKey>,
) {
    let mut frontier: Vec<NodeKey> = scoped
        .iter()
        .copied()
        .filter(|&key| {
            design
                .node(key)
                .is_none_or(|part| part.kind != fair_lang::PartKind::Rule)
        })
        .collect();
    while let Some(node) = frontier.pop() {
        for target in design.surface_type_uses(node) {
            if deferred_gov_types.contains(&target) && scoped.insert(target) {
                frontier.push(target);
            }
        }
    }
}

/// One deduplicated `.fair` node excerpt prepared for a worker brief.
struct ScopedFairExcerpt<'a> {
    is_placed: bool,
    loc: fair_base::Located,
    key: NodeKey,
    shown: String,
    span: String,
    source: Cow<'a, str>,
}

/// Formats `node`'s rendered surface (or raw text if unrendered) with `format`; returns `None` if hidden or absent.
fn surface_or_whole(
    design: &fair_lang::Design,
    node: NodeKey,
    format: fn(&str) -> String,
) -> Option<String> {
    match design.surface(node) {
        Some(fair_lang::DeclSurface::Shown(surface)) => Some(format(&surface)),
        Some(fair_lang::DeclSurface::Hidden) => None,
        None => design.whole(node).map(format),
    }
}

/// Extracts a compact single-line header for a placed `.fair` declaration (stopping before nested
/// `pub op` / `provides` / `via` / `rule` blocks or `=` bodies).
fn compact_fair_decl_head(raw: &str) -> String {
    let mut parts = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            if !parts.is_empty() {
                break;
            }
            continue;
        }
        if !parts.is_empty()
            && (trimmed.starts_with("pub op ")
                || trimmed.starts_with("op ")
                || trimmed.starts_with("pub provides ")
                || trimmed.starts_with("provides ")
                || trimmed.starts_with("via ")
                || trimmed.starts_with("given ")
                || trimmed.starts_with("rule ")
                || trimmed.starts_with("where "))
        {
            break;
        }
        parts.push(trimmed);
        if parts.join(" ").len() > 160 {
            break;
        }
    }
    let joined = parts.join(" ");
    let trimmed = if joined.starts_with("pub fn ") || joined.starts_with("fn ") {
        joined
            .split_once(" =")
            .map_or(joined.trim(), |(before, _)| before.trim())
    } else {
        joined.trim()
    };
    if trimmed.len() <= 200 {
        trimmed.to_owned()
    } else {
        let end = trimmed.floor_char_boundary(197);
        format!("{}...", &trimmed[..end])
    }
}

/// Extracts the single-line signature of a `.fair` `pub op` before its `=` body or clauses.
fn compact_fair_op_sig(raw: &str) -> String {
    let mut parts = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some((before, _)) = trimmed.split_once(" =") {
            parts.push(before.trim());
            break;
        }
        if !parts.is_empty()
            && (trimmed.starts_with("via ")
                || trimmed.starts_with("given ")
                || trimmed.starts_with("requires ")
                || trimmed.starts_with("ensures ")
                || trimmed.starts_with("rule "))
        {
            break;
        }
        parts.push(trimmed);
        if trimmed.contains('→') || trimmed.contains("->") {
            break;
        }
    }
    let joined = parts.join(" ");
    let joined = joined.split_whitespace().collect::<Vec<_>>().join(" ");
    if joined.len() <= 180 {
        joined
    } else {
        let end = joined.floor_char_boundary(177);
        format!("{}...", &joined[..end])
    }
}

/// Formats `loc` and `source` as a concise `file:line` or `file:start-end` span relative to the design root.
fn format_fair_span(loc: &fair_base::Located, source: &str) -> String {
    match loc.line {
        Some(start) => {
            let lines = source.lines().count().max(1);
            if lines <= 1 {
                loc.to_string()
            } else {
                let delta = u32::try_from(lines - 1).unwrap_or(u32::MAX);
                let end = start.get().saturating_add(delta);
                format!("{}:{}-{end}", loc.file, start.get())
            }
        }
        None => loc.to_string(),
    }
}
