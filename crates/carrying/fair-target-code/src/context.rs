//! Upstream workspace dependency idioms and downstream caller examples for `fair-target-code` briefs.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use fair_base::{CrateName, Files, FilesAs as _, Has, InDeliverable, NodeKey, RepoDir, RepoPath};
use fair_code::{
    CodeFiles, CodeItem, CodeLanguage, CodeSurface, ItemKind, ItemName, Manifest, NameCase, Named,
    Package, SourceText, build_entry,
};
use fair_lang::{Part, PartKind};
use fair_layer::Over;

use crate::kinds::SkeletonClass;
use crate::stages::CodeLayer;

/// Maximum matching caller lines emitted per downstream source file.
const MAX_LINES_PER_FILE: usize = 8;
/// Maximum total downstream caller lines emitted per crate.
const MAX_LINES_PER_CRATE: usize = 60;
/// Maximum Core Types listed per upstream workspace dependency (Macros/Derives, Traits, and Free Functions are never truncated).
const MAX_CORE_TYPES: usize = 120;
/// Maximum depth when following nested `pub use` re-exports across modules or crates.
const MAX_RESOLVE_DEPTH: usize = 6;
/// Maximum display length for an extracted single-line free-function signature.
const MAX_FN_SIGNATURE_LEN: usize = 180;
/// Maximum display length for an extracted single-sentence upstream macro/derive doc summary.
const MAX_MACRO_DOC_LEN: usize = 160;
/// Maximum display length for a single-sentence upstream core-type doc summary.
const MAX_CORE_TYPE_DOC_LEN: usize = 90;
/// Maximum public methods listed per upstream core type.
const MAX_CORE_TYPE_METHODS: usize = 24;
/// Maximum display length for an inline core-type method signature.
const MAX_CORE_TYPE_METHOD_SIG_LEN: usize = 76;
/// Maximum method count where full signatures are rendered inline (above this, method names are listed).
const INLINE_SIG_METHOD_CAP: usize = 4;
/// Byte budget for detailed core-type docs/methods per upstream dependency before falling back to bare names.
const MAX_CORE_TYPES_BYTES: usize = 18 * 1024;
/// Maximum sibling crate source files scanned for macro/derive usage snippets per upstream dependency.
const MAX_SIBLING_EXAMPLE_FILES: usize = 160;
/// Maximum source lines captured for one sibling derive usage snippet.
const MAX_DERIVE_EXAMPLE_LINES: usize = 8;
/// Maximum source lines captured for one sibling macro call or attribute snippet.
const MAX_CALL_EXAMPLE_LINES: usize = 6;
/// Maximum byte length of one sibling usage snippet.
const MAX_EXAMPLE_BYTES: usize = 340;

/// Type-safe `fair-code` fact checking whether a `BuildEntry` declares a proc-macro crate.
struct IsProcMacro(bool);

impl Has<IsProcMacro> for build_entry::ProcMacro {
    const FACTS: IsProcMacro = IsProcMacro(true);
}

impl Has<IsProcMacro> for build_entry::Patch {
    const FACTS: IsProcMacro = IsProcMacro(false);
}

impl Has<IsProcMacro> for build_entry::Replace {
    const FACTS: IsProcMacro = IsProcMacro(false);
}

impl Has<IsProcMacro> for build_entry::Registry {
    const FACTS: IsProcMacro = IsProcMacro(false);
}

impl Has<IsProcMacro> for build_entry::Script {
    const FACTS: IsProcMacro = IsProcMacro(false);
}

impl Has<IsProcMacro> for build_entry::Links {
    const FACTS: IsProcMacro = IsProcMacro(false);
}

impl Has<IsProcMacro> for build_entry::Path {
    const FACTS: IsProcMacro = IsProcMacro(false);
}

fn manifest_is_proc_macro(manifest: &Manifest) -> bool {
    manifest
        .build_entries()
        .iter()
        .any(|entry| entry.facts::<IsProcMacro>().0)
}

/// Concise metadata for a core type exported by an upstream workspace crate.
#[derive(Default, Debug, Clone, PartialEq, Eq)]
struct CoreTypeInfo {
    /// Top-level `pub use` module name (for example `repo`, `whose`, `word`), if re-exported from one.
    group: Option<String>,
    /// Concise first-sentence doc summary of the type declaration.
    doc: Option<String>,
    /// Public inherent methods and `#[facts(of = ...)]` accessors: `(name, optional_signature)`.
    methods: Vec<(String, Option<String>)>,
}

impl CoreTypeInfo {
    fn merge_from(&mut self, other: CoreTypeInfo) {
        if self.group.is_none() {
            self.group = other.group;
        }
        if self.doc.is_none() {
            self.doc = other.doc;
        }
        if self.methods.is_empty() {
            self.methods = other.methods;
        }
    }
}

/// One real usage snippet extracted from a sibling workspace crate (never the target crate).
#[derive(Debug, Clone, PartialEq, Eq)]
struct SiblingUsageExample {
    /// Repository path of the sibling source file the snippet came from.
    file: RepoPath,
    /// Compact dedented Rust snippet.
    snippet: String,
    /// Whether a derive example includes companion helper attributes (for example `#[is(...)]`).
    has_helper_attr: bool,
}

/// Metadata extracted from a proc-macro crate's `src/lib.rs` for one exported derive or macro.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct ProcMacroInfo {
    doc: Option<String>,
    has_helper_attrs: bool,
}

/// Categorized public exports discovered for one upstream workspace dependency.
#[derive(Default, Debug, PartialEq, Eq)]
struct ExportInventory {
    /// `#[macro_export]` declarative macros (`name!`) and `pub use` proc-macro derives/attributes,
    /// mapped to an optional first-sentence doc summary.
    macros_and_derives: BTreeMap<String, Option<String>>,
    /// Proc-macro derives that declare `attributes(...)` helper attributes in their definition.
    derives_with_helper_attrs: BTreeSet<String>,
    /// One real sibling-crate usage snippet per macro/derive name, when a sibling consumer exists.
    macro_examples: BTreeMap<String, SiblingUsageExample>,
    /// `pub trait` declarations and re-exported traits.
    traits: BTreeSet<String>,
    /// `pub fn` declarations and re-exported free functions, mapped to an optional 1-line signature.
    functions: BTreeMap<String, Option<String>>,
    /// `pub struct`, `pub enum`, `pub union`, `pub type`, `pub const`, `pub static`, and `pub mod` exports.
    core_types: BTreeMap<String, CoreTypeInfo>,
}

impl ExportInventory {
    fn is_empty(&self) -> bool {
        self.macros_and_derives.is_empty()
            && self.traits.is_empty()
            && self.functions.is_empty()
            && self.core_types.is_empty()
    }

    fn insert(&mut self, name: String, kind: ExportKind, group: Option<String>) {
        match kind {
            ExportKind::MacroOrDerive(info) => {
                if info.has_helper_attrs {
                    self.derives_with_helper_attrs.insert(name.clone());
                }
                self.macros_and_derives
                    .entry(name)
                    .and_modify(|existing| {
                        if existing.is_none() && info.doc.is_some() {
                            existing.clone_from(&info.doc);
                        }
                    })
                    .or_insert(info.doc);
            }
            ExportKind::Trait => {
                self.traits.insert(name);
            }
            ExportKind::Function(sig) => {
                self.functions
                    .entry(name)
                    .and_modify(|existing| {
                        if existing.is_none() && sig.is_some() {
                            existing.clone_from(&sig);
                        }
                    })
                    .or_insert(sig);
            }
            ExportKind::CoreType(mut info) => {
                if info.group.is_none() {
                    info.group = group;
                }
                self.core_types
                    .entry(name)
                    .and_modify(|existing| existing.merge_from(info.clone()))
                    .or_insert(info);
            }
        }
    }
}

/// Classification of one resolved public export.
#[derive(Debug, Clone, PartialEq, Eq)]
enum ExportKind {
    MacroOrDerive(ProcMacroInfo),
    Trait,
    Function(Option<String>),
    CoreType(CoreTypeInfo),
}

/// One flattened entry parsed from a `use` or `pub use` statement.
#[derive(Debug, Clone, PartialEq, Eq)]
struct UseEntry {
    /// Path segments from the statement root to the target item (excluding `as alias`).
    path: Vec<String>,
    /// Local or exported binding name (`_` for `Trait as _`).
    alias: String,
}

/// Memoization caches owned by `ExportResolver` so files, manifests, line tables, and resolved
/// re-exports are read and parsed at most once across an upstream-idioms pass.
#[derive(Default)]
struct ResolverCache {
    sources: BTreeMap<RepoPath, Option<String>>,
    line_starts: BTreeMap<RepoPath, Vec<usize>>,
    pub_uses: BTreeMap<RepoPath, Vec<UseEntry>>,
    manifests: BTreeMap<RepoPath, Option<Manifest>>,
    path_deps: BTreeMap<RepoDir, Vec<(CrateName, RepoDir)>>,
    resolved: BTreeMap<(RepoPath, String), ExportKind>,
    proc_macro_docs: BTreeMap<RepoDir, BTreeMap<String, ProcMacroInfo>>,
}

/// Appends categorized exported derives, macros, traits, free functions (with signatures), and
/// core types from direct local workspace path dependencies declared in this crate's `Cargo.toml`
/// so `skeleton` and `bodies` reuse workspace idioms instead of hand-rolling boilerplate.
pub(crate) fn push_upstream_idioms(
    over: &Over<'_>,
    own_folder: &RepoDir,
    manifest_file: &InDeliverable,
    out: &mut String,
) {
    let manifest_path = manifest_file.under(own_folder);
    let Some(manifest) = read_manifest(over.files(), &manifest_path) else {
        return;
    };
    let dep_names = manifest.path_dependency_names();
    if dep_names.is_empty() {
        return;
    }

    let mut pkg_dirs: BTreeMap<CrateName, RepoDir> = BTreeMap::new();
    for other in over.design().deliverables().of(&crate::target::CRATE) {
        let other_manifest = manifest_file.under(other.ships());
        if let Some(m) = read_manifest(over.files(), &other_manifest)
            && let Some(pkg) = m.package_name()
        {
            pkg_dirs.insert(pkg, other.ships().clone());
        }
    }
    for (dep, dir) in read_manifest_path_deps(over.files(), own_folder, manifest_file) {
        pkg_dirs.entry(dep).or_insert(dir);
    }

    let resolver = ExportResolver::new(over.files(), over.reading(), manifest_file, &pkg_dirs);
    let lib_rel = fair_base::fixed!(InDeliverable, "src/lib.rs");
    let dep_dirs: Vec<RepoDir> = (dep_names.iter())
        .filter_map(|dep| pkg_dirs.get(dep).cloned())
        .collect();
    let surface = CodeLanguage::RUST.surface(over.reading(), &dep_dirs).ok();
    let mut entries: Vec<(String, RepoPath, ExportInventory)> = Vec::new();
    for dep in &dep_names {
        let Some(dir) = pkg_dirs.get(dep) else {
            continue;
        };
        let lib_path = lib_rel.under(dir);
        let mut inventory = collect_crate_inventory(&resolver, surface.as_ref(), dir, &lib_path);
        if !inventory.macros_and_derives.is_empty() {
            inventory.macro_examples = collect_sibling_macro_examples(
                &resolver,
                dep,
                dir,
                own_folder,
                &pkg_dirs,
                &inventory.macros_and_derives,
                &inventory.derives_with_helper_attrs,
            );
        }
        if !inventory.is_empty() {
            entries.push((dep.to_string(), lib_path, inventory));
        }
    }
    render_upstream_idioms(&entries, out);
}

/// Formats categorized upstream dependency inventories into `out`.
fn render_upstream_idioms(entries: &[(String, RepoPath, ExportInventory)], out: &mut String) {
    if entries.is_empty() {
        return;
    }
    out.push_str(
        "\nUpstream workspace dependencies (reuse these derives, macros, traits, types, and helpers instead of hand-rolling boilerplate):\n",
    );
    for (dep, lib_path, inv) in entries {
        let _ = writeln!(out, "- `{dep}` (`{lib_path}`):");
        if !inv.macros_and_derives.is_empty() {
            let list: Vec<String> = inv
                .macros_and_derives
                .keys()
                .map(|s| format!("`{s}`"))
                .collect();
            let _ = writeln!(out, "  - Macros & Derives: {}", list.join(", "));
            let docs: Vec<(&str, &str)> = inv
                .macros_and_derives
                .iter()
                .filter_map(|(name, doc)| Some((name.as_str(), doc.as_deref()?)))
                .collect();
            if !docs.is_empty() {
                out.push_str("  - Macro & Derive Docs:\n");
                for (name, doc) in docs {
                    let _ = writeln!(out, "    - `{name}`: {doc}");
                }
            }
            render_macro_examples(&inv.macro_examples, out);
        }
        if !inv.traits.is_empty() {
            let list: Vec<String> = inv.traits.iter().map(|s| format!("`{s}`")).collect();
            let _ = writeln!(out, "  - Traits: {}", list.join(", "));
        }
        if !inv.functions.is_empty() {
            let list: Vec<String> = inv
                .functions
                .iter()
                .map(|(name, sig)| match sig {
                    Some(s) => format!("`{s}`"),
                    None => format!("`{name}`"),
                })
                .collect();
            let _ = writeln!(out, "  - Free Functions: {}", list.join(", "));
        }
        if !inv.core_types.is_empty() {
            render_core_types(&inv.core_types, lib_path, out);
        }
    }
}

/// Formats deduplicated sibling-crate macro/derive usage snippets into `out`.
fn render_macro_examples(examples: &BTreeMap<String, SiblingUsageExample>, out: &mut String) {
    if examples.is_empty() {
        return;
    }
    // Group macro/derive names that share the exact same sibling snippet so a single enum
    // demonstrating both `Is` and `Variants` is shown once.
    let mut grouped: Vec<(Vec<&str>, &RepoPath, &str)> = Vec::new();
    for (name, example) in examples {
        if let Some((names, _, _)) = grouped
            .iter_mut()
            .find(|(_, f, snip)| *f == &example.file && *snip == example.snippet.as_str())
        {
            names.push(name.as_str());
        } else {
            grouped.push((vec![name.as_str()], &example.file, example.snippet.as_str()));
        }
    }
    out.push_str("  - Macro & Derive Examples (from sibling crates):\n");
    for (names, file, snippet) in grouped {
        let labels: Vec<String> = names.into_iter().map(|n| format!("`{n}`")).collect();
        let _ = writeln!(out, "    - {} (`{file}`):", labels.join(", "));
        out.push_str("      ```rust\n");
        for line in snippet.lines() {
            let _ = writeln!(out, "      {line}");
        }
        out.push_str("      ```\n");
    }
}

/// Formats one core-type entry concisely: bare name when no doc/methods exist, or name plus
/// first-sentence doc and inline signatures/method names.
fn format_core_type_entry(name: &str, info: &CoreTypeInfo, detailed: bool) -> String {
    if !detailed || (info.doc.is_none() && info.methods.is_empty()) {
        return format!("`{name}`");
    }
    let mut details: Vec<String> = Vec::new();
    if let Some(doc) = &info.doc {
        let trimmed = if doc.ends_with("...") {
            doc.as_str()
        } else {
            doc.trim_end_matches('.')
        };
        details.push(trimmed.to_owned());
    }
    if !info.methods.is_empty() {
        let rendered: Vec<String> = if info.methods.len() <= INLINE_SIG_METHOD_CAP {
            info.methods
                .iter()
                .map(|(mname, sig)| match sig {
                    Some(s) => format!("`{s}`"),
                    None => format!("`{mname}`"),
                })
                .collect()
        } else {
            info.methods
                .iter()
                .map(|(mname, _)| format!("`{mname}`"))
                .collect()
        };
        details.push(rendered.join(", "));
    }
    format!("`{name}` ({})", details.join("; "))
}

/// Formats upstream core types: grouped by `pub use` module when re-exported from submodules,
/// or on a single line for flat crates.
fn render_core_types(
    core_types: &BTreeMap<String, CoreTypeInfo>,
    lib_path: &RepoPath,
    out: &mut String,
) {
    let has_groups = core_types.values().any(|info| info.group.is_some());
    let total = core_types.len();
    let extra = total.saturating_sub(MAX_CORE_TYPES);

    if !has_groups {
        let mut shown = Vec::new();
        let mut used_bytes = 0usize;
        for (name, info) in core_types.iter().take(MAX_CORE_TYPES) {
            let detailed = used_bytes < MAX_CORE_TYPES_BYTES;
            let entry = format_core_type_entry(name, info, detailed);
            used_bytes += entry.len();
            shown.push(entry);
        }
        if extra > 0 {
            let _ = writeln!(
                out,
                "  - Core Types: {} (+{extra} more; read `{lib_path}` for full exports)",
                shown.join(", ")
            );
        } else {
            let _ = writeln!(out, "  - Core Types: {}", shown.join(", "));
        }
        return;
    }

    let mut by_group: BTreeMap<Option<&str>, Vec<(&str, &CoreTypeInfo)>> = BTreeMap::new();
    for (name, info) in core_types.iter().take(MAX_CORE_TYPES) {
        by_group
            .entry(info.group.as_deref())
            .or_default()
            .push((name.as_str(), info));
    }
    if extra > 0 {
        let _ = writeln!(
            out,
            "  - Core Types (+{extra} more; read `{lib_path}` for full exports):"
        );
    } else {
        out.push_str("  - Core Types:\n");
    }
    let mut used_bytes = 0usize;
    for (group, items) in by_group {
        let mut rendered = Vec::with_capacity(items.len());
        for (name, info) in items {
            let detailed = used_bytes < MAX_CORE_TYPES_BYTES;
            let entry = format_core_type_entry(name, info, detailed);
            used_bytes += entry.len();
            rendered.push(entry);
        }
        match group {
            Some(module) => {
                let _ = writeln!(out, "    - `{module}`: {}", rendered.join(", "));
            }
            None => {
                let _ = writeln!(out, "    - root: {}", rendered.join(", "));
            }
        }
    }
}

/// Collects a categorized export inventory for one upstream crate rooted at `dep_dir`.
fn collect_crate_inventory(
    resolver: &ExportResolver<'_>,
    surface: Option<&CodeSurface>,
    dep_dir: &RepoDir,
    lib_path: &RepoPath,
) -> ExportInventory {
    let mut inv = ExportInventory::default();

    if let Ok(Some(read_file)) = resolver.reading.read(lib_path)
        && let Some(items) = read_file.items()
    {
        for item in items.reachable_declared() {
            if item.test() || !item.is_public() {
                continue;
            }
            let Some(sym) = item.symbol() else {
                continue;
            };
            let name = sym.to_string();
            if name.contains("::") || name.starts_with('<') || name.starts_with("__") {
                continue;
            }
            if let Some(kind) = resolver.classify_code_item(item, read_file, lib_path, &name) {
                inv.insert(name, kind, None);
            }
        }
    }

    if let Some(package) = surface.and_then(|surface| surface.package(dep_dir)) {
        collect_macro_exports(resolver.reading, package, &mut inv.macros_and_derives);
    }

    let pub_uses = resolver.pub_uses(lib_path);
    let mut visiting = BTreeSet::new();
    for entry in pub_uses {
        if entry.path.iter().any(|s| s == "__derived")
            || !is_export_ident(&entry.alias)
            || entry.path.is_empty()
        {
            continue;
        }
        let kind = resolver.resolve_path(
            dep_dir,
            lib_path,
            &entry.path,
            &entry.alias,
            0,
            &mut visiting,
        );
        let group = export_group_of(&entry.path);
        inv.insert(entry.alias, kind, group);
    }

    inv
}

/// Resolves `pub use` paths across local modules and sibling workspace crates with memoization and
/// backtracking cycle detection.
struct ExportResolver<'a> {
    files: &'a dyn Files,
    reading: &'a CodeFiles,
    manifest_file: &'a InDeliverable,
    pkg_dirs: &'a BTreeMap<CrateName, RepoDir>,
    cache: RefCell<ResolverCache>,
}

impl<'a> ExportResolver<'a> {
    fn new(
        files: &'a dyn Files,
        reading: &'a CodeFiles,
        manifest_file: &'a InDeliverable,
        pkg_dirs: &'a BTreeMap<CrateName, RepoDir>,
    ) -> Self {
        Self {
            files,
            reading,
            manifest_file,
            pkg_dirs,
            cache: RefCell::new(ResolverCache::default()),
        }
    }

    fn source_text(&self, path: &RepoPath) -> Option<String> {
        if let Some(cached) = self.cache.borrow().sources.get(path) {
            return cached.clone();
        }
        let loaded = read_source_text(self.files, path);
        self.cache
            .borrow_mut()
            .sources
            .insert(path.clone(), loaded.clone());
        loaded
    }

    fn line_starts(&self, path: &RepoPath, src: &str) -> Vec<usize> {
        if let Some(cached) = self.cache.borrow().line_starts.get(path) {
            return cached.clone();
        }
        let starts: Vec<usize> = std::iter::once(0)
            .chain(src.match_indices('\n').map(|(idx, _)| idx + 1))
            .collect();
        self.cache
            .borrow_mut()
            .line_starts
            .insert(path.clone(), starts.clone());
        starts
    }

    fn pub_uses(&self, path: &RepoPath) -> Vec<UseEntry> {
        if let Some(cached) = self.cache.borrow().pub_uses.get(path) {
            return cached.clone();
        }
        let entries = self
            .source_text(path)
            .map_or_default(|src| collect_pub_use_entries(&src));
        self.cache
            .borrow_mut()
            .pub_uses
            .insert(path.clone(), entries.clone());
        entries
    }

    fn manifest(&self, path: &RepoPath) -> Option<Manifest> {
        if let Some(cached) = self.cache.borrow().manifests.get(path) {
            return cached.clone();
        }
        let loaded = read_manifest(self.files, path);
        self.cache
            .borrow_mut()
            .manifests
            .insert(path.clone(), loaded.clone());
        loaded
    }

    fn path_deps(&self, dir: &RepoDir) -> Vec<(CrateName, RepoDir)> {
        if let Some(cached) = self.cache.borrow().path_deps.get(dir) {
            return cached.clone();
        }
        let loaded = read_manifest_path_deps(self.files, dir, self.manifest_file);
        self.cache
            .borrow_mut()
            .path_deps
            .insert(dir.clone(), loaded.clone());
        loaded
    }

    fn classify_code_item(
        &self,
        item: &CodeItem,
        read_file: &fair_code::ReadFile,
        file_path: &RepoPath,
        exported_name: &str,
    ) -> Option<ExportKind> {
        let kind = item.kind();
        if kind == ItemKind::TRAIT {
            return Some(ExportKind::Trait);
        }
        if kind == ItemKind::FUNCTION {
            let orig_str = item.name().map(ToString::to_string);
            let line = item
                .symbol()
                .and_then(|sym| read_file.item(&ItemName::from(sym.clone())))
                .and_then(|ri| ri.line())
                .map(|n| n.get() as usize);
            let sig = self.source_text(file_path).and_then(|text| {
                let starts = self.line_starts(file_path, &text);
                extract_fn_signature(
                    &text,
                    &starts,
                    line,
                    orig_str.as_deref().unwrap_or(exported_name),
                    exported_name,
                )
            });
            return Some(ExportKind::Function(sig));
        }
        if matches!(
            kind.facts::<SkeletonClass>(),
            SkeletonClass::TypeShape | SkeletonClass::Value | SkeletonClass::Module
        ) {
            let orig_str = item.name().map(ToString::to_string);
            let orig_name = orig_str.as_deref().unwrap_or(exported_name);
            let mut info = CoreTypeInfo {
                group: None,
                doc: item
                    .doc()
                    .and_then(|raw| summarize_doc_bounded(raw, MAX_CORE_TYPE_DOC_LEN)),
                methods: Vec::new(),
            };
            if kind.facts::<SkeletonClass>() == SkeletonClass::TypeShape
                && let Some(text) = self.source_text(file_path)
            {
                let starts = self.line_starts(file_path, &text);
                info.methods = collect_core_type_methods(read_file, &text, &starts, orig_name);
            }
            return Some(ExportKind::CoreType(info));
        }
        None
    }

    fn resolve_path(
        &self,
        crate_dir: &RepoDir,
        current_file: &RepoPath,
        raw_path: &[String],
        exported_name: &str,
        depth: usize,
        visiting: &mut BTreeSet<(RepoPath, String)>,
    ) -> ExportKind {
        if depth >= MAX_RESOLVE_DEPTH || raw_path.is_empty() {
            return fallback_kind(raw_path, exported_name);
        }

        let (start_file, segments) = match raw_path[0].as_str() {
            "crate" => (
                fair_base::fixed!(InDeliverable, "src/lib.rs").under(crate_dir),
                &raw_path[1..],
            ),
            "self" => (current_file.clone(), &raw_path[1..]),
            "super" => {
                let Some(parent_file) = parent_module_file(self.files, crate_dir, current_file)
                else {
                    return fallback_kind(raw_path, exported_name);
                };
                (parent_file, &raw_path[1..])
            }
            _ => (current_file.clone(), raw_path),
        };

        if segments.is_empty() {
            return ExportKind::CoreType(CoreTypeInfo::default());
        }

        if segments.len() == 1 {
            return self.resolve_in_file(
                crate_dir,
                &start_file,
                &segments[0],
                exported_name,
                depth,
                visiting,
            );
        }

        if let Some(resolved) = self.try_resolve_local_chain(
            crate_dir,
            &start_file,
            segments,
            exported_name,
            depth,
            visiting,
        ) {
            return resolved;
        }

        if let Some(other_dir) = self.find_crate_dir(crate_dir, &segments[0]) {
            let other_manifest = self.manifest_file.under(&other_dir);
            if let Some(m) = self.manifest(&other_manifest)
                && manifest_is_proc_macro(&m)
            {
                let target_sym = segments.last().map_or(exported_name, String::as_str);
                let info = self.proc_macro_info(&other_dir, target_sym);
                return ExportKind::MacroOrDerive(info);
            }
            let other_lib = fair_base::fixed!(InDeliverable, "src/lib.rs").under(&other_dir);
            if self.files.is_file(&other_lib).unwrap_or(false) {
                return self.resolve_path(
                    &other_dir,
                    &other_lib,
                    &segments[1..],
                    exported_name,
                    depth + 1,
                    visiting,
                );
            }
        }

        fallback_kind(raw_path, exported_name)
    }

    fn try_resolve_local_chain(
        &self,
        crate_dir: &RepoDir,
        start_file: &RepoPath,
        segments: &[String],
        exported_name: &str,
        depth: usize,
        visiting: &mut BTreeSet<(RepoPath, String)>,
    ) -> Option<ExportKind> {
        let mut cur_file = start_file.clone();
        for (idx, seg) in segments[..segments.len() - 1].iter().enumerate() {
            if let Some(next_file) = child_module_file(self.files, &cur_file, seg) {
                cur_file = next_file;
            } else {
                let rest = &segments[idx..];
                return self.resolve_inline_module(&cur_file, rest, exported_name);
            }
        }
        let target = segments.last()?;
        Some(self.resolve_in_file(crate_dir, &cur_file, target, exported_name, depth, visiting))
    }

    fn resolve_inline_module(
        &self,
        file_path: &RepoPath,
        segments: &[String],
        exported_name: &str,
    ) -> Option<ExportKind> {
        let read_file = self.reading.read(file_path).ok()??;
        let items = read_file.items()?;
        let target_symbol = segments.join("::");
        for item in items.declared() {
            if item.test() {
                continue;
            }
            if item
                .symbol()
                .is_some_and(|s| s.to_string() == target_symbol)
            {
                return self.classify_code_item(item, read_file, file_path, exported_name);
            }
        }
        None
    }

    fn resolve_in_file(
        &self,
        crate_dir: &RepoDir,
        file_path: &RepoPath,
        target: &str,
        exported_name: &str,
        depth: usize,
        visiting: &mut BTreeSet<(RepoPath, String)>,
    ) -> ExportKind {
        let cache_key = (file_path.clone(), target.to_owned());
        if let Some(cached) = self.cache.borrow().resolved.get(&cache_key).cloned() {
            return rename_export_kind(cached, target, exported_name);
        }
        if !visiting.insert(cache_key.clone()) {
            return ExportKind::CoreType(CoreTypeInfo::default());
        }

        let canonical =
            self.resolve_in_file_uncached(crate_dir, file_path, target, depth, visiting);
        visiting.remove(&cache_key);

        if let Some(kind) = canonical {
            self.cache
                .borrow_mut()
                .resolved
                .insert(cache_key, kind.clone());
            rename_export_kind(kind, target, exported_name)
        } else {
            // File exists on disk, so an unmatched lowercase symbol (such as a `#[derive(Is)]`
            // generated `pub mod tier` / `failure` / `read_kind`) is a module/core export.
            let kind = ExportKind::CoreType(CoreTypeInfo::default());
            self.cache
                .borrow_mut()
                .resolved
                .insert(cache_key, kind.clone());
            kind
        }
    }

    fn resolve_in_file_uncached(
        &self,
        crate_dir: &RepoDir,
        file_path: &RepoPath,
        target: &str,
        depth: usize,
        visiting: &mut BTreeSet<(RepoPath, String)>,
    ) -> Option<ExportKind> {
        if let Ok(Some(read_file)) = self.reading.read(file_path)
            && let Some(items) = read_file.items()
        {
            for item in items.declared() {
                if item.test() {
                    continue;
                }
                if item.symbol().is_some_and(|s| s.to_string() == target)
                    && let Some(kind) = self.classify_code_item(item, read_file, file_path, target)
                {
                    return Some(kind);
                }
            }
        }

        for entry in self.pub_uses(file_path) {
            if entry.alias == target && !entry.path.is_empty() {
                let kind = self.resolve_path(
                    crate_dir,
                    file_path,
                    &entry.path,
                    target,
                    depth + 1,
                    visiting,
                );
                return Some(kind);
            }
        }

        None
    }

    fn proc_macro_info(&self, crate_dir: &RepoDir, sym: &str) -> ProcMacroInfo {
        if let Some(docs) = self.cache.borrow().proc_macro_docs.get(crate_dir) {
            return docs.get(sym).cloned().unwrap_or_default();
        }
        let lib_path = fair_base::fixed!(InDeliverable, "src/lib.rs").under(crate_dir);
        let parsed = self
            .reading
            .read(&lib_path)
            .ok()
            .flatten()
            .map_or_default(scan_proc_macro_docs);
        let found = parsed.get(sym).cloned().unwrap_or_default();
        self.cache
            .borrow_mut()
            .proc_macro_docs
            .insert(crate_dir.clone(), parsed);
        found
    }

    fn find_crate_dir(&self, from_crate: &RepoDir, crate_ident: &str) -> Option<RepoDir> {
        for (name, dir) in self.pkg_dirs {
            if name.to_string().replace('-', "_") == crate_ident {
                return Some(dir.clone());
            }
        }
        for (name, dir) in self.path_deps(from_crate) {
            if name.to_string().replace('-', "_") == crate_ident {
                return Some(dir);
            }
        }
        None
    }
}

fn rename_export_kind(kind: ExportKind, orig_name: &str, exported_name: &str) -> ExportKind {
    if orig_name == exported_name {
        return kind;
    }
    match kind {
        ExportKind::Function(Some(mut sig)) => {
            let needle = format!("fn {orig_name}");
            let repl = format!("fn {exported_name}");
            if let Some(pos) = sig.find(&needle) {
                sig.replace_range(pos..pos + needle.len(), &repl);
            }
            ExportKind::Function(Some(sig))
        }
        other => other,
    }
}

/// Fallback classification when the defining module or sibling crate is not present in `files`.
fn fallback_kind(path: &[String], exported_name: &str) -> ExportKind {
    if let Some(root) = path.first()
        && (root.ends_with("_derive")
            || root.ends_with("_macros")
            || root.ends_with("_macro")
            || root == "proc_macro")
    {
        return ExportKind::MacroOrDerive(ProcMacroInfo::default());
    }
    if exported_name.ends_with('!') {
        return ExportKind::MacroOrDerive(ProcMacroInfo::default());
    }
    if exported_name.starts_with(|c: char| c.is_ascii_lowercase()) {
        return ExportKind::Function(None);
    }
    ExportKind::CoreType(CoreTypeInfo::default())
}

/// Locates child module `child` of `mod_file` under Rust's 2015 (`mod.rs`) and 2018 (`<stem>.rs`) layouts.
fn child_module_file(files: &dyn Files, mod_file: &RepoPath, child: &str) -> Option<RepoPath> {
    let base_dir = module_child_dir(mod_file)?;
    for rel in [format!("{child}.rs"), format!("{child}/mod.rs")] {
        if let Some(candidate) = base_dir.resolve_file(&rel)
            && files.is_file(&candidate).unwrap_or(false)
        {
            return Some(candidate);
        }
    }
    None
}

/// Resolves the parent module file (`super`) of `mod_file` inside `crate_dir`.
fn parent_module_file(
    files: &dyn Files,
    crate_dir: &RepoDir,
    mod_file: &RepoPath,
) -> Option<RepoPath> {
    let dir = mod_file.dir();
    let file_name = mod_file.file_name();
    let parent_dir = if file_name == "mod.rs" {
        dir.parent()?
    } else {
        dir
    };
    let lib_rs = fair_base::fixed!(InDeliverable, "src/lib.rs").under(crate_dir);
    if let Some(mod_rs) = parent_dir.resolve_file("mod.rs")
        && mod_rs != *mod_file
        && files.is_file(&mod_rs).unwrap_or(false)
    {
        return Some(mod_rs);
    }
    if let Some(parent_name) = parent_dir.name()
        && let Some(grand) = parent_dir.parent()
        && let Some(sibling_rs) = grand.resolve_file(&format!("{parent_name}.rs"))
        && sibling_rs != *mod_file
        && files.is_file(&sibling_rs).unwrap_or(false)
    {
        return Some(sibling_rs);
    }
    (lib_rs != *mod_file && files.is_file(&lib_rs).unwrap_or(false)).then_some(lib_rs)
}

/// Directory holding child modules of `mod_file`.
fn module_child_dir(mod_file: &RepoPath) -> Option<RepoDir> {
    let dir = mod_file.dir();
    let file_name = mod_file.file_name();
    if file_name == "lib.rs" || file_name == "mod.rs" || file_name == "main.rs" {
        return Some(dir);
    }
    let stem = file_name.strip_suffix(".rs")?;
    dir.resolve(stem).ok()
}

/// Extracts a concise single-line Rust signature for free function `orig_name` starting near `line_hint`.
fn extract_fn_signature(
    src: &str,
    line_starts: &[usize],
    line_hint: Option<usize>,
    orig_name: &str,
    exported_name: &str,
) -> Option<String> {
    let start_offset = find_fn_header_offset(src, line_starts, line_hint, orig_name)?;
    let tail = &src[start_offset..];
    let mut header = String::new();
    let bytes = tail.as_bytes();
    let mut i = 0;
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    let mut angle_depth = 0usize;
    let mut in_string = false;

    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if b == b'\\' && i + 1 < bytes.len() {
                header.push('\\');
                i += 1;
                if let Some(escaped) = tail[i..].chars().next() {
                    header.push(escaped);
                    i += escaped.len_utf8();
                }
                continue;
            }
            if b == b'"' {
                in_string = false;
                header.push('"');
                i += 1;
                continue;
            }
            let ch = tail[i..].chars().next()?;
            header.push(ch);
            i += ch.len_utf8();
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            header.push(' ');
            continue;
        }
        if b == b'"' {
            in_string = true;
            header.push('"');
            i += 1;
            continue;
        }
        if b == b'-' && i + 1 < bytes.len() && bytes[i + 1] == b'>' {
            header.push_str("->");
            i += 2;
            continue;
        }
        if (b == b'{' || b == b';') && paren_depth == 0 && bracket_depth == 0 && angle_depth == 0 {
            break;
        }
        match b {
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            b'[' => bracket_depth += 1,
            b']' => bracket_depth = bracket_depth.saturating_sub(1),
            b'<' => angle_depth += 1,
            b'>' => angle_depth = angle_depth.saturating_sub(1),
            _ => {}
        }
        let ch = tail[i..].chars().next()?;
        header.push(ch);
        i += ch.len_utf8();
    }

    let mut normalized = normalize_signature(&header);
    if normalized.is_empty() {
        return None;
    }
    if orig_name != exported_name {
        let needle = format!("fn {orig_name}");
        let repl = format!("fn {exported_name}");
        if let Some(pos) = normalized.find(&needle) {
            normalized.replace_range(pos..pos + needle.len(), &repl);
        }
    }
    if normalized.len() > MAX_FN_SIGNATURE_LEN {
        if let Some(where_pos) = normalized.find(" where ")
            && where_pos <= MAX_FN_SIGNATURE_LEN
        {
            normalized.truncate(where_pos);
        } else {
            let cut = normalized.floor_char_boundary(MAX_FN_SIGNATURE_LEN.saturating_sub(3));
            normalized.truncate(cut);
            normalized.push_str("...");
        }
    }
    Some(normalized)
}

/// Finds the byte offset of the `pub ... fn <name>` header in `src`, handling same-line attributes
/// (`#[inline] pub fn foo()`) and `pub(in crate::x) fn foo()`.
fn find_fn_header_offset(
    src: &str,
    line_starts: &[usize],
    line_hint: Option<usize>,
    fn_name: &str,
) -> Option<usize> {
    if let Some(hint) = line_hint
        && hint >= 1
        && hint <= line_starts.len()
    {
        let start_idx = hint.saturating_sub(1);
        for &offset in line_starts.iter().skip(start_idx).take(4) {
            let line = src[offset..].lines().next().unwrap_or("");
            if let Some(rel) = fn_decl_start_in_line(line, fn_name) {
                return Some(offset + rel);
            }
        }
    }
    for &offset in line_starts {
        let line = src[offset..].lines().next().unwrap_or("");
        if let Some(rel) = fn_decl_start_in_line(line, fn_name) {
            return Some(offset + rel);
        }
    }
    None
}

/// Returns the byte offset within `line` where the function declaration begins (after any leading
/// same-line `#[...]` attributes), or `None` if `line` does not declare `fn <fn_name>`.
fn fn_decl_start_in_line(line: &str, fn_name: &str) -> Option<usize> {
    let leading_ws = line.len() - line.trim_start().len();
    let mut rest = &line[leading_ws..];
    if rest.starts_with("//") {
        return None;
    }
    // Strip any leading same-line attributes such as `#[inline] pub fn foo()`.
    while rest.starts_with("#[") {
        let mut idx = 0;
        let _ = read_outer_attr(rest, &mut idx);
        rest = rest[idx..].trim_start();
    }
    let decl_offset = line.len() - rest.len();
    let needle = format!("fn {fn_name}");
    let pos = rest.find(&needle)?;
    let after = &rest[pos + needle.len()..];
    let after_ok = after.as_bytes().first().is_none_or(|&b| !is_ident_byte(b));
    if !after_ok {
        return None;
    }
    let before = rest[..pos].trim();
    valid_fn_modifiers(before).then_some(decl_offset)
}

/// Checks whether `before` consists strictly of Rust function visibility/qualifier modifiers
/// (including `pub(in crate::x)`, `pub(crate)`, `const`, `async`, `unsafe`, `extern "C"`).
fn valid_fn_modifiers(mut before: &str) -> bool {
    loop {
        before = before.trim_start();
        if before.is_empty() {
            return true;
        }
        if let Some(rest) = before.strip_prefix("pub(") {
            let Some(close) = find_matching_close_paren(rest) else {
                return false;
            };
            before = &rest[close + 1..];
            continue;
        }
        if before.starts_with('"') {
            let mut idx = 0;
            if !skip_string_literal(before, &mut idx) {
                return false;
            }
            before = &before[idx..];
            continue;
        }
        let word = take_ident(before);
        if matches!(word, "pub" | "const" | "async" | "unsafe" | "extern") {
            before = &before[word.len()..];
            continue;
        }
        return false;
    }
}

fn find_matching_close_paren(s: &str) -> Option<usize> {
    let mut depth = 1usize;
    for (idx, b) in s.bytes().enumerate() {
        match b {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(idx);
                }
            }
            _ => {}
        }
    }
    None
}

fn normalize_signature(raw: &str) -> String {
    let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut s = collapsed.as_str();
    if let Some(rest) = s.strip_prefix("pub ") {
        s = rest;
    } else if let Some(rest) = s.strip_prefix("pub(")
        && let Some(close) = find_matching_close_paren(rest)
    {
        s = rest[close + 1..].trim_start();
    }
    s.replace("( ", "(")
        .replace(" )", ")")
        .replace(",)", ")")
        .replace(", )", ")")
        .replace("< ", "<")
        .replace(" >", ">")
        .trim()
        .to_owned()
}

/// Collects `package`'s root macros outside its tests, which no dependent can call, with their
/// outer doc summaries.
fn collect_macro_exports(
    reading: &CodeFiles,
    package: &Package,
    out: &mut BTreeMap<String, Option<String>>,
) {
    for export in &package.macros {
        let Named::Item(key) = &export.named else {
            continue;
        };
        let Some(item) = reading.item(key) else {
            continue;
        };
        if item.test() || !package.modules.contains(key.path()) {
            continue;
        }
        let Some(name) = item.name() else {
            continue;
        };
        let name_str = name.to_string();
        if name_str.starts_with("__") {
            continue;
        }
        let doc = item
            .doc()
            .and_then(|raw| summarize_doc_bounded(raw, MAX_MACRO_DOC_LEN));
        out.entry(format!("{name_str}!"))
            .and_modify(|existing| {
                if existing.is_none() && doc.is_some() {
                    existing.clone_from(&doc);
                }
            })
            .or_insert(doc);
    }
}

/// Summarizes the first non-code-fence prose paragraph of an outer doc comment, bounded to
/// `max_len` bytes.
fn summarize_doc_bounded(doc: &str, max_len: usize) -> Option<String> {
    let mut para = Vec::new();
    let mut in_fence = false;
    for raw in doc.lines() {
        let line = raw.trim();
        if line.starts_with("```") {
            if !para.is_empty() {
                break;
            }
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        if line.is_empty() {
            if !para.is_empty() {
                break;
            }
            continue;
        }
        para.push(line);
    }
    if para.is_empty() {
        return None;
    }
    summarize_doc_sentence_bounded(&para.join(" "), max_len)
}

/// Returns the leading submodule group name for a `pub use` path inside a crate's `src/lib.rs`,
/// skipping `self`/`crate`/`super` prefixes.
fn export_group_of(path: &[String]) -> Option<String> {
    let segs: &[String] = match path.first().map(String::as_str) {
        Some("self" | "crate" | "super") => &path[1..],
        _ => path,
    };
    (segs.len() >= 2).then(|| segs[0].clone())
}

/// Collects concise public inherent methods and `#[facts(of = ...)]` accessors declared for
/// `type_name` inside its defining file.
fn collect_core_type_methods(
    read_file: &fair_code::ReadFile,
    src: &str,
    line_starts: &[usize],
    type_name: &str,
) -> Vec<(String, Option<String>)> {
    let mut out: Vec<(String, Option<String>)> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();

    if let Some(items) = read_file.items() {
        for (impl_item, shape) in items.impls() {
            if impl_item.test() || shape.implements.is_some() {
                continue;
            }
            if !matches!(&shape.ty, fair_code::CodeType::Path(path) if path.last_name() == type_name)
            {
                continue;
            }
            for (method, _) in impl_item.methods() {
                if out.len() >= MAX_CORE_TYPE_METHODS {
                    break;
                }
                if method.test() || !method.is_public() {
                    continue;
                }
                let Some(mname) = method.name() else {
                    continue;
                };
                let method_name = mname.to_string();
                if method_name.starts_with("__") || !seen.insert(method_name.clone()) {
                    continue;
                }
                let line = method
                    .symbol()
                    .and_then(|sym| read_file.item(&ItemName::from(sym.clone())))
                    .and_then(|ri| ri.line())
                    .map(|n| n.get() as usize);
                let sig = extract_fn_signature(src, line_starts, line, &method_name, &method_name)
                    .map(|s| truncate_signature(s, MAX_CORE_TYPE_METHOD_SIG_LEN));
                out.push((method_name, sig));
            }
        }
    }

    for method in read_file.facts_methods_for(type_name) {
        if out.len() >= MAX_CORE_TYPE_METHODS {
            break;
        }
        let method_name = method.name.to_string();
        if seen.insert(method_name.clone()) {
            let sig =
                truncate_signature(method.signature.to_string(), MAX_CORE_TYPE_METHOD_SIG_LEN);
            out.push((method_name, Some(sig)));
        }
    }
    out
}

/// Truncates a formatted signature at `max_len` bytes cleanly on a UTF-8 boundary.
fn truncate_signature(mut sig: String, max_len: usize) -> String {
    if sig.len() <= max_len {
        return sig;
    }
    if let Some(where_pos) = sig.find(" where ")
        && where_pos <= max_len
    {
        sig.truncate(where_pos);
        return sig;
    }
    let cut = sig.floor_char_boundary(max_len.saturating_sub(3));
    sig.truncate(cut);
    sig.push_str("...");
    sig
}

/// Extracts one real usage snippet per macro/derive in `macros_and_derives` from sibling crates
/// that depend on `dep_name`, strictly excluding `own_folder` (zero self-contamination) and
/// `dep_dir`.
fn collect_sibling_macro_examples(
    resolver: &ExportResolver<'_>,
    dep_name: &CrateName,
    dep_dir: &RepoDir,
    own_folder: &RepoDir,
    pkg_dirs: &BTreeMap<CrateName, RepoDir>,
    macros_and_derives: &BTreeMap<String, Option<String>>,
    derives_with_helper_attrs: &BTreeSet<String>,
) -> BTreeMap<String, SiblingUsageExample> {
    let mut needed_derives: BTreeSet<String> = BTreeSet::new();
    let mut needed_calls: BTreeSet<String> = BTreeSet::new();
    let mut needed_attrs: BTreeSet<String> = BTreeSet::new();
    for name in macros_and_derives.keys() {
        if let Some(stem) = name.strip_suffix('!') {
            needed_calls.insert(stem.to_owned());
        } else if name.starts_with(|c: char| c.is_ascii_uppercase()) {
            needed_derives.insert(name.clone());
        } else {
            needed_attrs.insert(name.clone());
        }
    }

    let mut examples: BTreeMap<String, SiblingUsageExample> = BTreeMap::new();
    let mut files_scanned = 0usize;

    for sib_dir in pkg_dirs.values() {
        if sib_dir == own_folder || sib_dir == dep_dir {
            continue;
        }
        let sib_manifest = resolver.manifest_file.under(sib_dir);
        let depends_on_dep = resolver
            .manifest(&sib_manifest)
            .is_some_and(|m| m.path_dependency_names().contains(dep_name));
        if !depends_on_dep {
            continue;
        }
        let Ok(src_dir) = sib_dir.resolve("src") else {
            continue;
        };
        let Ok(mut paths) = resolver.files.paths(&src_dir) else {
            continue;
        };
        paths.sort();
        for path in paths {
            if files_scanned >= MAX_SIBLING_EXAMPLE_FILES {
                return examples;
            }
            if !is_rust_path(&path) {
                continue;
            }
            files_scanned += 1;
            let Some(raw) = resolver.source_text(&path) else {
                continue;
            };
            if !file_mentions_any_needed(&raw, &needed_derives, &needed_calls, &needed_attrs) {
                continue;
            }
            let Ok(Some(read_file)) = resolver.reading.read(&path) else {
                continue;
            };
            if is_read_file_test_only(read_file) {
                continue;
            }
            let Some(prod) = read_file.strip_cfg_test() else {
                continue;
            };
            if !needed_derives.is_empty() {
                scan_sibling_derive_examples(&prod, &path, &needed_derives, &mut examples);
                needed_derives.retain(|name| match examples.get(name) {
                    None => true,
                    Some(ex) => derives_with_helper_attrs.contains(name) && !ex.has_helper_attr,
                });
            }
            if !needed_calls.is_empty() {
                scan_sibling_macro_call_examples(&prod, &path, &needed_calls, &mut examples);
                needed_calls.retain(|stem| !examples.contains_key(&format!("{stem}!")));
            }
            if !needed_attrs.is_empty() {
                scan_sibling_attr_examples(&prod, &path, &needed_attrs, &mut examples);
                needed_attrs.retain(|name| !examples.contains_key(name));
            }
            if needed_derives.is_empty() && needed_calls.is_empty() && needed_attrs.is_empty() {
                return examples;
            }
        }
    }
    examples
}

/// Fast substring pre-filter so unrelated sibling files skip tree-sitter test-file checks and
/// scanning.
fn file_mentions_any_needed(
    raw: &str,
    derives: &BTreeSet<String>,
    calls: &BTreeSet<String>,
    attrs: &BTreeSet<String>,
) -> bool {
    (raw.contains("derive") && derives.iter().any(|d| raw.contains(d.as_str())))
        || (raw.contains('!') && calls.iter().any(|c| raw.contains(c.as_str())))
        || (raw.contains("#[") && attrs.iter().any(|a| raw.contains(a.as_str())))
}

/// Scans `src` for `#[derive(...)]` usages matching `needed`, preferring snippets that also carry
/// companion helper attributes (for example `#[is(...)]`, `#[variants(...)]`).
fn scan_sibling_derive_examples(
    src: &str,
    file: &RepoPath,
    needed: &BTreeSet<String>,
    out: &mut BTreeMap<String, SiblingUsageExample>,
) {
    let bytes = src.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        skip_ws_and_comments(src, &mut i);
        if i >= bytes.len() {
            break;
        }
        if skip_string_literal(src, &mut i) {
            continue;
        }
        if !src[i..].starts_with("#[") {
            advance_ident_or_char(src, &mut i);
            continue;
        }
        let derive_start = i;
        let attr = read_outer_attr(src, &mut i);
        let derived = parse_derive_names(&attr);
        let hits: Vec<&String> = derived
            .iter()
            .filter(|name| needed.contains(name.as_str()))
            .collect();
        if hits.is_empty() {
            continue;
        }
        // Collect companion attributes immediately following `#[derive(...)]` and the item header.
        let mut cursor = i;
        let mut has_helper_attr = false;
        while cursor < bytes.len() {
            skip_ws_and_comments(src, &mut cursor);
            if cursor >= bytes.len() || !src[cursor..].starts_with("#[") {
                break;
            }
            let next_attr = read_outer_attr(src, &mut cursor);
            if !is_noise_example_attr(&next_attr) {
                has_helper_attr = true;
            }
        }
        let header_end = advance_to_item_header_end(src, cursor);
        let line_start = line_start_of(src, derive_start);
        let Some(snippet) =
            dedent_and_bound_snippet(&src[line_start..header_end], MAX_DERIVE_EXAMPLE_LINES)
        else {
            continue;
        };
        for name in hits {
            let should_store = match out.get(name.as_str()) {
                None => true,
                Some(existing) => !existing.has_helper_attr && has_helper_attr,
            };
            if should_store {
                out.insert(
                    name.clone(),
                    SiblingUsageExample {
                        file: file.clone(),
                        snippet: snippet.clone(),
                        has_helper_attr,
                    },
                );
            }
        }
    }
}

/// Extracts simple identifier names listed inside a `derive(...)` attribute body.
fn parse_derive_names(attr: &str) -> Vec<String> {
    let inner = attr.trim();
    let Some(rest) = inner.strip_prefix("derive") else {
        return Vec::new();
    };
    let Some(args) = rest
        .trim_start()
        .strip_prefix('(')
        .and_then(|s| s.strip_suffix(')'))
    else {
        return Vec::new();
    };
    args.split(',')
        .filter_map(|part| {
            let seg = part.trim().rsplit("::").next()?.trim();
            let ident = take_ident(seg);
            (!ident.is_empty()).then(|| ident.to_owned())
        })
        .collect()
}

/// Whether an attribute body after `#[derive(...)]` is lint/cfg boilerplate rather than a derive helper.
fn is_noise_example_attr(attr: &str) -> bool {
    let head = take_ident(attr.trim());
    matches!(
        head,
        "allow" | "expect" | "warn" | "deny" | "cfg" | "doc" | "must_use"
    )
}

/// Advances from the start of a Rust item declaration (`pub struct ...` / `enum ...`) to the end
/// of its opening header line (stopping at `{` or `;` or end of line).
fn advance_to_item_header_end(src: &str, start: usize) -> usize {
    let bytes = src.as_bytes();
    let mut i = start;
    while i < bytes.len() {
        match bytes[i] {
            b'\n' => return i,
            b'{' | b';' => return i + 1,
            _ => advance_one_char(src, &mut i),
        }
    }
    i
}

/// Scans `src` for declarative macro calls `<name>!(...)` matching `needed`.
fn scan_sibling_macro_call_examples(
    src: &str,
    file: &RepoPath,
    needed: &BTreeSet<String>,
    out: &mut BTreeMap<String, SiblingUsageExample>,
) {
    let bytes = src.as_bytes();
    let mut i = 0usize;
    let mut prev_ident = String::new();
    while i < bytes.len() {
        skip_ws_and_comments(src, &mut i);
        if i >= bytes.len() {
            break;
        }
        if skip_string_literal(src, &mut i) {
            prev_ident.clear();
            continue;
        }
        if src[i..].starts_with("#[") {
            let _ = read_outer_attr(src, &mut i);
            prev_ident.clear();
            continue;
        }
        let ident = take_ident(&src[i..]);
        if !ident.is_empty() {
            let ident_end = i + ident.len();
            if bytes.get(ident_end) == Some(&b'!')
                && prev_ident != "macro_rules"
                && needed.contains(ident)
                && !out.contains_key(&format!("{ident}!"))
                && let Some(call_end) = read_macro_call_end(src, ident_end + 1)
            {
                let line_start = line_start_of(src, i);
                if let Some(snippet) =
                    dedent_and_bound_snippet(&src[line_start..call_end], MAX_CALL_EXAMPLE_LINES)
                {
                    out.insert(
                        format!("{ident}!"),
                        SiblingUsageExample {
                            file: file.clone(),
                            snippet,
                            has_helper_attr: true,
                        },
                    );
                }
            }
            prev_ident.clear();
            prev_ident.push_str(ident);
            i = ident_end;
            continue;
        }
        prev_ident.clear();
        advance_one_char(src, &mut i);
    }
}

/// Scans `src` for attribute macro usages `#[<name>(...)]` or `#[crate::<name>(...)]`.
fn scan_sibling_attr_examples(
    src: &str,
    file: &RepoPath,
    needed: &BTreeSet<String>,
    out: &mut BTreeMap<String, SiblingUsageExample>,
) {
    let bytes = src.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        skip_ws_and_comments(src, &mut i);
        if i >= bytes.len() {
            break;
        }
        if skip_string_literal(src, &mut i) {
            continue;
        }
        if !src[i..].starts_with("#[") {
            advance_ident_or_char(src, &mut i);
            continue;
        }
        let attr_start = i;
        let attr = read_outer_attr(src, &mut i);
        let inner = attr.trim();
        let head = inner.split('(').next().unwrap_or(inner).trim();
        let leaf = head.rsplit("::").next().unwrap_or(head).trim();
        if !needed.contains(leaf) || out.contains_key(leaf) {
            continue;
        }
        let mut cursor = i;
        skip_ws_and_comments(src, &mut cursor);
        let end = advance_to_item_header_end(src, cursor);
        let line_start = line_start_of(src, attr_start);
        if let Some(snippet) =
            dedent_and_bound_snippet(&src[line_start..end], MAX_CALL_EXAMPLE_LINES)
        {
            out.insert(
                leaf.to_owned(),
                SiblingUsageExample {
                    file: file.clone(),
                    snippet,
                    has_helper_attr: true,
                },
            );
        }
    }
}

/// Reads from just after `!` in a macro invocation through its balanced closing delimiter.
fn read_macro_call_end(src: &str, mut i: usize) -> Option<usize> {
    let bytes = src.as_bytes();
    skip_ws_and_comments(src, &mut i);
    let (open, close) = match bytes.get(i).copied()? {
        b'(' => (b'(', b')'),
        b'[' => (b'[', b']'),
        b'{' => (b'{', b'}'),
        _ => return None,
    };
    i += 1;
    let mut depth = 1usize;
    while i < bytes.len() && depth > 0 {
        skip_ws_and_comments(src, &mut i);
        if i >= bytes.len() {
            break;
        }
        if skip_string_literal(src, &mut i) {
            continue;
        }
        let b = bytes[i];
        if b == open {
            depth += 1;
            i += 1;
        } else if b == close {
            depth -= 1;
            i += 1;
        } else {
            advance_one_char(src, &mut i);
        }
    }
    if depth != 0 {
        return None;
    }
    if bytes.get(i) == Some(&b';') {
        i += 1;
    }
    Some(i)
}

/// Returns the byte offset of the start of the line containing `offset`.
fn line_start_of(src: &str, offset: usize) -> usize {
    src.get(..offset)
        .and_then(|prefix| prefix.rfind('\n').map(|pos| pos + 1))
        .unwrap_or(0)
}

/// Dedents `raw`, bounds it to `max_lines` and `MAX_EXAMPLE_BYTES`, and returns `None` if empty.
fn dedent_and_bound_snippet(raw: &str, max_lines: usize) -> Option<String> {
    let raw_lines: Vec<&str> = raw.lines().map(str::trim_end).collect();
    if raw_lines.is_empty() {
        return None;
    }
    let min_indent = raw_lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.len() - l.trim_start().len())
        .min()
        .unwrap_or(0);
    let mut out_lines: Vec<String> = Vec::new();
    let mut total_bytes = 0usize;
    let mut truncated = false;
    for (idx, line) in raw_lines.iter().enumerate() {
        if idx >= max_lines {
            truncated = true;
            break;
        }
        let dedented = if line.len() >= min_indent {
            &line[min_indent..]
        } else {
            line.trim_start()
        };
        if total_bytes + dedented.len() + 1 > MAX_EXAMPLE_BYTES {
            truncated = true;
            break;
        }
        total_bytes += dedented.len() + 1;
        out_lines.push(dedented.to_owned());
    }
    if out_lines.is_empty() {
        return None;
    }
    if truncated {
        out_lines.push("...".to_owned());
    }
    Some(out_lines.join("\n"))
}

/// Scans a proc-macro crate's `src/lib.rs` for `#[proc_macro_derive(Name, attributes(...))]`,
/// `#[proc_macro]`, and `#[proc_macro_attribute]` doc summaries and helper-attribute declarations,
/// falling back to crate-doc bullet entries.
fn scan_proc_macro_docs(read_file: &fair_code::ReadFile) -> BTreeMap<String, ProcMacroInfo> {
    let mut docs: BTreeMap<String, ProcMacroInfo> = BTreeMap::new();
    let src = read_file.text().unwrap_or_default();
    // 1. Crate-level `//! - \`Name\` ...` summary bullets (takes precedence over item-level `///`).
    let mut bullet_name: Option<String> = None;
    let mut bullet_text = String::new();
    let flush_bullet = |name: &mut Option<String>,
                        text: &mut String,
                        out: &mut BTreeMap<String, ProcMacroInfo>| {
        if let Some(sym) = name.take()
            && let Some(summary) = summarize_doc_sentence(text)
        {
            out.entry(sym).or_default().doc.get_or_insert(summary);
        }
        text.clear();
    };
    for raw in src.lines() {
        let trimmed = raw.trim();
        let Some(inner) = trimmed.strip_prefix("//!") else {
            flush_bullet(&mut bullet_name, &mut bullet_text, &mut docs);
            continue;
        };
        let clean = inner.trim();
        if let Some(after_dash) = clean.strip_prefix("- `")
            && let Some((sym, rest)) = after_dash.split_once('`')
        {
            flush_bullet(&mut bullet_name, &mut bullet_text, &mut docs);
            if is_export_ident(sym) {
                bullet_name = Some(sym.to_owned());
                bullet_text.push_str(rest.trim());
            }
        } else if bullet_name.is_some() {
            if clean.is_empty() {
                flush_bullet(&mut bullet_name, &mut bullet_text, &mut docs);
            } else {
                if !bullet_text.is_empty() {
                    bullet_text.push(' ');
                }
                bullet_text.push_str(clean);
            }
        }
    }
    flush_bullet(&mut bullet_name, &mut bullet_text, &mut docs);

    // 2. Direct outer doc comments and `attributes(...)` declarations from tree-sitter AST.
    for export in read_file.proc_macro_exports() {
        let entry = docs.entry(export.name.to_string()).or_default();
        if export.has_helper_attrs {
            entry.has_helper_attrs = true;
        }
        if let Some(doc) = export
            .doc
            .as_deref()
            .and_then(|raw| summarize_doc_bounded(raw, MAX_MACRO_DOC_LEN))
        {
            entry.doc.get_or_insert(doc);
        }
    }
    docs
}

fn summarize_doc_sentence(raw: &str) -> Option<String> {
    summarize_doc_sentence_bounded(raw, MAX_MACRO_DOC_LEN)
}

fn summarize_doc_sentence_bounded(raw: &str, max_len: usize) -> Option<String> {
    let collapsed: String = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = collapsed.trim();
    if trimmed.is_empty() {
        return None;
    }
    let sentence = match trimmed.find(". ") {
        Some(pos) => &trimmed[..=pos],
        None => trimmed,
    };
    if sentence.len() <= max_len {
        Some(sentence.to_owned())
    } else {
        let mut end = max_len;
        while end > 0 && !sentence.is_char_boundary(end) {
            end -= 1;
        }
        let cut = sentence[..end].rfind(' ').unwrap_or(end);
        Some(format!("{}...", sentence[..cut].trim_end()))
    }
}

fn skip_ws_and_comments(src: &str, i: &mut usize) {
    let bytes = src.as_bytes();
    while *i < bytes.len() {
        if bytes[*i].is_ascii_whitespace() {
            *i += 1;
            continue;
        }
        if bytes[*i] == b'/' && *i + 1 < bytes.len() && bytes[*i + 1] == b'/' {
            *i += 2;
            while *i < bytes.len() && bytes[*i] != b'\n' {
                *i += 1;
            }
            continue;
        }
        if bytes[*i] == b'/' && *i + 1 < bytes.len() && bytes[*i + 1] == b'*' {
            *i += 2;
            let mut depth = 1usize;
            while *i < bytes.len() && depth > 0 {
                if bytes[*i] == b'/' && *i + 1 < bytes.len() && bytes[*i + 1] == b'*' {
                    depth += 1;
                    *i += 2;
                } else if bytes[*i] == b'*' && *i + 1 < bytes.len() && bytes[*i + 1] == b'/' {
                    depth -= 1;
                    *i += 2;
                } else {
                    advance_one_char(src, i);
                }
            }
            continue;
        }
        break;
    }
}

/// Advances `*i` past a Rust normal/byte/C string literal, raw string literal (`r"..."`,
/// `r#"..."#`, `br#"..."#`, `cr#"..."#`), or char/byte literal (`'a'`, `'\''`, `'"'`, `b'a'`) at
/// `*i`. Returns `false` if `*i` does not begin a literal (including lifetimes like `'a`).
fn skip_string_literal(src: &str, i: &mut usize) -> bool {
    let tail = &src[*i..];
    let bytes = tail.as_bytes();
    if bytes.is_empty() {
        return false;
    }
    if skip_raw_string_literal(src, tail, bytes, i) {
        return true;
    }

    // Normal, byte, or C string: "...", b"...", c"...".
    let str_start = if bytes[0] == b'"' {
        Some(1)
    } else if (bytes[0] == b'b' || bytes[0] == b'c') && bytes.get(1) == Some(&b'"') {
        Some(2)
    } else {
        None
    };
    if let Some(mut j) = str_start {
        while j < bytes.len() {
            if bytes[j] == b'\\' {
                j += 1;
                if let Some(ch) = tail[j..].chars().next() {
                    j += ch.len_utf8();
                }
                continue;
            }
            if bytes[j] == b'"' {
                *i += j + 1;
                return true;
            }
            if let Some(ch) = tail[j..].chars().next() {
                j += ch.len_utf8();
            } else {
                break;
            }
        }
        *i = src.len();
        return true;
    }

    // Char or byte literal: 'a', '\'', '"', '\u{...}', b'x' (distinguished from lifetimes `'a`).
    let char_start = if bytes[0] == b'\'' {
        Some(1)
    } else if bytes[0] == b'b' && bytes.get(1) == Some(&b'\'') {
        Some(2)
    } else {
        None
    };
    if let Some(j) = char_start
        && j < bytes.len()
    {
        if bytes[j] == b'\\' {
            let mut k = j + 1;
            if let Some(ch) = tail[k..].chars().next() {
                k += ch.len_utf8();
            }
            while k < bytes.len() && bytes[k] != b'\'' && bytes[k] != b'\n' {
                if let Some(ch) = tail[k..].chars().next() {
                    k += ch.len_utf8();
                } else {
                    break;
                }
            }
            if bytes.get(k) == Some(&b'\'') {
                *i += k + 1;
                return true;
            }
        } else if let Some(ch) = tail[j..].chars().next()
            && ch != '\n'
            && ch != '\''
        {
            let next = j + ch.len_utf8();
            if bytes.get(next) == Some(&b'\'') {
                *i += next + 1;
                return true;
            }
        }
    }

    false
}

/// Advances `*i` past a Rust raw string (`r"..."`, `r#"..."#`, `br#"..."#`, `cr#"..."#`) at `*i`.
fn skip_raw_string_literal(src: &str, tail: &str, bytes: &[u8], i: &mut usize) -> bool {
    let raw_prefix = if tail.starts_with("br") || tail.starts_with("cr") {
        Some(2)
    } else if bytes[0] == b'r' {
        Some(1)
    } else {
        None
    };
    let Some(p) = raw_prefix else {
        return false;
    };
    let mut j = p;
    while j < bytes.len() && bytes[j] == b'#' {
        j += 1;
    }
    if j >= bytes.len() || bytes[j] != b'"' {
        return false;
    }
    let hashes = j - p;
    j += 1;
    while j < bytes.len() {
        if bytes[j] == b'"' {
            let mut h = 0;
            while h < hashes && j + 1 + h < bytes.len() && bytes[j + 1 + h] == b'#' {
                h += 1;
            }
            if h == hashes {
                *i += j + 1 + hashes;
                return true;
            }
        }
        if let Some(ch) = tail[j..].chars().next() {
            j += ch.len_utf8();
        } else {
            break;
        }
    }
    *i = src.len();
    true
}

fn read_outer_attr(src: &str, i: &mut usize) -> String {
    *i += 2; // skip `#[`
    read_attr_body(src, i)
}

/// Reads the body of an attribute up to its balanced closing `]`, respecting nested comments,
/// strings, raw strings, and char literals inside the attribute.
fn read_attr_body(src: &str, i: &mut usize) -> String {
    let bytes = src.as_bytes();
    let mut depth = 1usize;
    let mut body = String::new();
    while *i < bytes.len() && depth > 0 {
        let before = *i;
        skip_ws_and_comments(src, i);
        if *i != before {
            body.push(' ');
            continue;
        }
        if *i >= bytes.len() {
            break;
        }
        let lit_start = *i;
        if skip_string_literal(src, i) {
            body.push_str(&src[lit_start..*i]);
            continue;
        }
        match bytes[*i] {
            b'[' => {
                depth += 1;
                body.push('[');
                *i += 1;
            }
            b']' => {
                depth -= 1;
                if depth > 0 {
                    body.push(']');
                }
                *i += 1;
            }
            _ => {
                if let Some(ch) = src[*i..].chars().next() {
                    body.push(ch);
                    *i += ch.len_utf8();
                } else {
                    break;
                }
            }
        }
    }
    body
}

fn advance_one_char(src: &str, i: &mut usize) {
    if let Some(ch) = src[*i..].chars().next() {
        *i += ch.len_utf8();
    } else {
        *i = src.len();
    }
}

fn advance_ident_or_char(src: &str, i: &mut usize) {
    let ident = take_ident(&src[*i..]);
    if ident.is_empty() {
        advance_one_char(src, i);
    } else {
        *i += ident.len();
    }
}

/// Collects all flattened `pub use ...;` entries from `src`.
fn collect_pub_use_entries(src: &str) -> Vec<UseEntry> {
    let mut out = Vec::new();
    let mut in_pub_use = false;
    let mut buf = String::new();
    for raw in src.lines() {
        let line = strip_line_comment(raw).trim();
        if line.is_empty() {
            continue;
        }
        if !in_pub_use && let Some(after) = line.strip_prefix("pub use ") {
            in_pub_use = true;
            buf.clear();
            buf.push_str(after);
            if line.contains(';') {
                parse_use_body(&buf, &mut out);
                in_pub_use = false;
                buf.clear();
            }
            continue;
        }
        if in_pub_use {
            buf.push(' ');
            buf.push_str(line);
            if line.contains(';') {
                parse_use_body(&buf, &mut out);
                in_pub_use = false;
                buf.clear();
            }
        }
    }
    out
}

/// Parses the body of a `use` / `pub use` statement (after the `use ` keyword) into flattened entries.
fn parse_use_body(body: &str, out: &mut Vec<UseEntry>) {
    let trimmed = body.split(';').next().unwrap_or("").trim();
    if trimmed.is_empty() {
        return;
    }
    parse_use_tree(trimmed, &[], out);
}

/// Recursively flattens a Rust `use` tree (`a::b::{c, d::e as f, self}`) into `UseEntry` values.
fn parse_use_tree(tree: &str, prefix: &[String], out: &mut Vec<UseEntry>) {
    let tree = tree.trim().trim_start_matches("::");
    if tree.is_empty() || tree == "*" {
        return;
    }
    if let Some(open) = find_top_level_char(tree, '{') {
        let Some(close) = tree.rfind('}') else {
            return;
        };
        if open >= close {
            return;
        }
        let head = tree[..open].trim().trim_end_matches("::").trim();
        let mut next_prefix = prefix.to_vec();
        if !head.is_empty() {
            for seg in head.split("::") {
                let s = seg.trim();
                if !s.is_empty() {
                    next_prefix.push(s.to_owned());
                }
            }
        }
        for part in split_top_level_commas(&tree[open + 1..close]) {
            parse_use_tree(part, &next_prefix, out);
        }
        return;
    }

    let (path_part, explicit_alias) = match tree.split_once(" as ") {
        Some((lhs, rhs)) => (lhs.trim(), Some(rhs.trim())),
        None => (tree, None),
    };
    if path_part.is_empty() || path_part.ends_with("::*") || path_part == "*" {
        return;
    }

    let mut full_path = prefix.to_vec();
    for seg in path_part.split("::") {
        let s = seg.trim();
        if !s.is_empty() {
            full_path.push(s.to_owned());
        }
    }
    if full_path.last().is_some_and(|s| s == "self") {
        full_path.pop();
    }
    let Some(last) = full_path.last() else {
        return;
    };
    let alias = explicit_alias.unwrap_or(last.as_str()).to_owned();
    out.push(UseEntry {
        path: full_path,
        alias,
    });
}

fn find_top_level_char(s: &str, target: char) -> Option<usize> {
    let mut depth = 0usize;
    for (idx, ch) in s.char_indices() {
        if ch == target && depth == 0 {
            return Some(idx);
        }
        match ch {
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    None
}

fn split_top_level_commas(s: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (idx, ch) in s.char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                parts.push(s[start..idx].trim());
                start = idx + 1;
            }
            _ => {}
        }
    }
    let tail = s[start..].trim();
    if !tail.is_empty() {
        parts.push(tail);
    }
    parts
}

/// Parses `path = "..."` entries from a `Cargo.toml` file under `folder` into resolved directories.
fn read_manifest_path_deps(
    files: &dyn Files,
    folder: &RepoDir,
    manifest_file: &InDeliverable,
) -> Vec<(CrateName, RepoDir)> {
    let manifest_path = manifest_file.under(folder);
    let Some(text) = read_source_text(files, &manifest_path) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut in_dep_table = false;
    let mut subtable_dep: Option<String> = None;
    let mut subtable_pkg: Option<String> = None;
    let mut subtable_path: Option<String> = None;

    let flush_subtable = |dep: &mut Option<String>,
                          pkg: &mut Option<String>,
                          path: &mut Option<String>,
                          out: &mut Vec<(CrateName, RepoDir)>| {
        if let (Some(key), Some(rel)) = (dep.take(), path.take()) {
            let name_raw = pkg.take().unwrap_or(key);
            if let (Ok(name), Ok(dir)) = (name_raw.parse::<CrateName>(), folder.resolve(&rel)) {
                out.push((name, dir));
            }
        } else {
            *dep = None;
            *pkg = None;
            *path = None;
        }
    };

    for raw in text.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            flush_subtable(
                &mut subtable_dep,
                &mut subtable_pkg,
                &mut subtable_path,
                &mut out,
            );
            let section = line[1..line.len() - 1].trim();
            in_dep_table = matches!(
                section,
                "dependencies" | "dev-dependencies" | "build-dependencies"
            ) || section.ends_with(".dependencies")
                || section.ends_with(".dev-dependencies")
                || section.ends_with(".build-dependencies");
            for prefix in ["dependencies.", "dev-dependencies.", "build-dependencies."] {
                if let Some(rest) = section.strip_prefix(prefix) {
                    subtable_dep = Some(rest.trim_matches('"').to_owned());
                    break;
                }
            }
            continue;
        }
        if subtable_dep.is_some() {
            if let Some(val) = extract_toml_string_field(line, "path") {
                subtable_path = Some(val);
            } else if let Some(val) = extract_toml_string_field(line, "package") {
                subtable_pkg = Some(val);
            }
            continue;
        }
        if !in_dep_table {
            continue;
        }
        let Some((lhs, rhs)) = line.split_once('=') else {
            continue;
        };
        let rhs = rhs.trim();
        if !rhs.starts_with('{') {
            continue;
        }
        let key = lhs.trim().trim_matches('"');
        let Some(rel) = extract_inline_toml_string(rhs, "path") else {
            continue;
        };
        let pkg = extract_inline_toml_string(rhs, "package");
        let name_raw = pkg.as_deref().unwrap_or(key);
        if let (Ok(name), Ok(dir)) = (name_raw.parse::<CrateName>(), folder.resolve(&rel)) {
            out.push((name, dir));
        }
    }
    flush_subtable(
        &mut subtable_dep,
        &mut subtable_pkg,
        &mut subtable_path,
        &mut out,
    );
    out
}

fn extract_toml_string_field(line: &str, key: &str) -> Option<String> {
    let (lhs, rhs) = line.split_once('=')?;
    if lhs.trim() != key {
        return None;
    }
    let val = rhs.trim();
    val.strip_prefix('"')?
        .strip_suffix('"')
        .map(ToOwned::to_owned)
}

fn extract_inline_toml_string(table: &str, key: &str) -> Option<String> {
    let inner = table.strip_prefix('{')?.strip_suffix('}')?;
    for part in inner.split(',') {
        if let Some(val) = extract_toml_string_field(part.trim(), key) {
            return Some(val);
        }
    }
    None
}

fn read_manifest(files: &dyn Files, path: &RepoPath) -> Option<Manifest> {
    files
        .read_as::<Manifest>(path)
        .ok()
        .and_then(|file| file.present().ok().flatten())
}

fn read_source_text(files: &dyn Files, path: &RepoPath) -> Option<String> {
    files
        .read_as::<SourceText>(path)
        .ok()
        .and_then(|file| file.present().ok().flatten())
        .map(|text| text.0)
}

fn is_rust_path(path: &RepoPath) -> bool {
    Path::new(path.as_str())
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("rs"))
}

fn is_read_file_test_only(read_file: &fair_code::ReadFile) -> bool {
    let Some(items) = read_file.items() else {
        return false;
    };
    let mut saw_any = false;
    for item in items.every() {
        saw_any = true;
        if !item.test() {
            return false;
        }
    }
    saw_any
}

fn is_export_ident(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with("__")
        && s != "_"
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

// ---------------------------------------------------------------------------
// BP-2: Complete Downstream Caller Extraction
// ---------------------------------------------------------------------------

/// Target-crate trait and inherent method hints gathered from the crate's `.fair` `interface` ops,
/// inherent `op` return types, and (when present) its `src/` or skeleton copy so `use dep::Trait as _;`
/// dot-method calls and downstream trait bounds resolve accurately even in clean-room rebuilds.
#[derive(Default, Debug)]
struct TargetApiHints {
    /// `TraitName` -> method names declared on that public trait / `.fair` interface.
    trait_methods: BTreeMap<String, BTreeSet<String>>,
    /// Method name -> set of target-crate types declaring that public method.
    method_owners: BTreeMap<String, BTreeSet<String>>,
    /// Target-crate `PascalCase` type names declared in `.fair`.
    known_types: BTreeSet<String>,
    /// Method/op name -> unique target-crate return type (`None` marks ambiguity).
    method_returns: BTreeMap<String, Option<String>>,
    /// Method/op name -> unique target-crate element type yielded when iterating its return value.
    iter_item_types: BTreeMap<String, Option<String>>,
}

impl TargetApiHints {
    fn from_over(over: &Over<'_>) -> Self {
        let mut hints = Self::default();
        // 1. Always collect `.fair` types, `interface` -> `op` pairs, and `op` return types
        //    (available even when rebuilding from scratch before `src/` or `skeleton` exists).
        let mut interfaces: BTreeMap<NodeKey, String> = BTreeMap::new();
        let mut ops: Vec<(NodeKey, Option<NodeKey>, String)> = Vec::new();
        for node in over.nodes().filter_map(Part::as_node) {
            if matches!(
                node.kind,
                PartKind::Record | PartKind::Enum | PartKind::Type | PartKind::Interface
            ) && node.parent.is_none()
                && let Some(path) = node.label.path()
            {
                let name = NameCase::Pascal.of_name(path.last()).to_string();
                hints.known_types.insert(name.clone());
                if node.kind == PartKind::Interface {
                    interfaces.insert(node.key, name);
                }
            } else if matches!(node.kind, PartKind::Op | PartKind::Fn)
                && let Some(path) = node.label.path()
            {
                let op_name = NameCase::Snake.of_name(path.last()).to_string();
                ops.push((node.key, node.parent, op_name));
            }
        }
        for (key, parent, op_name) in ops {
            if let Some(parent_key) = parent
                && let Some(iface) = interfaces.get(&parent_key)
            {
                hints
                    .trait_methods
                    .entry(iface.clone())
                    .or_default()
                    .insert(op_name.clone());
            }
            if let Some(whole) = over.design().whole(key) {
                hints.record_fair_op_return(&op_name, whole);
            }
        }

        // 2. Supplement with target crate's existing `src/` or skeleton copy when present.
        let own_key = over.deliverable().key;
        let own_dir = over
            .design()
            .deliverables()
            .of(&crate::target::CRATE)
            .find(|d| d.deliverable().key == own_key)
            .map(|d| d.ships().clone());
        let mut scan_dirs: Vec<RepoDir> = Vec::new();
        if let Some(dir) = own_dir
            && let Ok(src) = dir.resolve("src")
        {
            scan_dirs.push(src);
        }
        scan_dirs.push(over.kept_of(&CodeLayer::Skeleton.name()));
        for dir in &scan_dirs {
            hints.collect_from_dir(over.files(), over.reading(), dir);
        }
        hints
    }

    fn record_fair_op_return(&mut self, op_name: &str, whole: &str) {
        let first_line = whole.lines().next().unwrap_or("").trim();
        let after_arrow = first_line
            .split_once('→')
            .or_else(|| first_line.split_once("->"))
            .map(|(_, rhs)| rhs.trim());
        let Some(rhs) = after_arrow else {
            return;
        };
        let ret_slice = rhs
            .split(['=', '∈'])
            .next()
            .unwrap_or(rhs)
            .split(" where ")
            .next()
            .unwrap_or(rhs)
            .trim();
        if let Some(direct) = extract_fair_direct_return(ret_slice, &self.known_types) {
            record_unique_hint(&mut self.method_returns, op_name, direct);
        }
        if let Some(elem) = extract_fair_iter_elem(ret_slice, &self.known_types) {
            record_unique_hint(&mut self.iter_item_types, op_name, elem);
        }
    }

    fn unique_return(&self, method: &str) -> Option<&str> {
        self.method_returns
            .get(method)
            .and_then(|opt| opt.as_deref())
    }

    fn unique_iter_item(&self, method: &str) -> Option<&str> {
        self.iter_item_types
            .get(method)
            .and_then(|opt| opt.as_deref())
    }

    fn collect_from_dir(&mut self, files: &dyn Files, reading: &CodeFiles, dir: &RepoDir) {
        let Ok(paths) = files.paths(dir) else {
            return;
        };
        for path in paths {
            if !is_rust_path(&path) {
                continue;
            }
            let Ok(Some(read_file)) = reading.read(&path) else {
                continue;
            };
            let Some(items) = read_file.items() else {
                continue;
            };
            self.collect_from_items(items);
        }
    }

    fn collect_from_items(&mut self, items: &fair_code::CodeItems) {
        for item in items.every() {
            if item.test() {
                continue;
            }
            if item.kind() == ItemKind::TRAIT
                && item.is_public()
                && let Some(trait_name) = item.name()
            {
                let entry = self
                    .trait_methods
                    .entry(trait_name.to_string())
                    .or_default();
                for (method, _) in item.methods() {
                    if let Some(mname) = method.name() {
                        entry.insert(mname.to_string());
                    }
                }
            }
        }
        for (impl_item, shape) in items.impls() {
            if impl_item.test() {
                continue;
            }
            let Some(owner) = impl_target_type_name(impl_item) else {
                continue;
            };
            let is_trait_impl = shape.implements.is_some();
            for (method, _) in impl_item.methods() {
                if !is_trait_impl && !method.is_public() {
                    continue;
                }
                if let Some(mname) = method.name() {
                    let name = mname.to_string();
                    if !is_generic_method_noise(&name) {
                        self.method_owners
                            .entry(name)
                            .or_default()
                            .insert(owner.clone());
                    }
                }
            }
        }
    }

    fn unique_owner(&self, method: &str) -> Option<&str> {
        let owners = self.method_owners.get(method)?;
        (owners.len() == 1)
            .then(|| owners.iter().next().map(String::as_str))
            .flatten()
    }
}

fn impl_target_type_name(impl_item: &CodeItem) -> Option<String> {
    let raw = impl_item.symbol()?.to_string();
    let trimmed = raw.trim().trim_start_matches('<').trim();
    let head = take_ident(trimmed);
    (!head.is_empty() && head.starts_with(|c: char| c.is_ascii_uppercase()))
        .then(|| head.to_owned())
}

fn record_unique_hint(map: &mut BTreeMap<String, Option<String>>, method: &str, ty: String) {
    map.entry(method.to_owned())
        .and_modify(|existing| {
            if existing.as_deref() != Some(ty.as_str()) {
                *existing = None;
            }
        })
        .or_insert(Some(ty));
}

/// Extracts a direct target-crate type from a `.fair` return type (`MarkedTable`, `TiesTable?`,
/// `Result[TiesMerged, Unresolved]`).
fn extract_fair_direct_return(raw: &str, known_types: &BTreeSet<String>) -> Option<String> {
    let mut s = raw.trim().trim_end_matches('?').trim();
    loop {
        if let Some(open) = s.find('[')
            && let Some(close) = s.rfind(']')
        {
            let head = s[..open].trim();
            if matches!(head, "Result" | "Option") {
                let inner = &s[open + 1..close];
                let first = split_top_level_args(inner).into_iter().next()?;
                s = first.trim().trim_end_matches('?').trim();
                continue;
            }
        }
        break;
    }
    let head = take_ident(s);
    if known_types.contains(head) {
        Some(head.to_owned())
    } else if let Ok(name) = head.parse::<fair_base::Name>() {
        let pascal = NameCase::Pascal.of_name(&name).to_string();
        known_types.contains(&pascal).then_some(pascal)
    } else {
        None
    }
}

/// Extracts a target-crate element type from a `.fair` collection return type (`list[T]`,
/// `set[T]`, `map[K, V]`, `map[K, set[V]]`).
fn extract_fair_iter_elem(raw: &str, known_types: &BTreeSet<String>) -> Option<String> {
    let mut s = raw.trim().trim_end_matches('?').trim();
    let mut unwrapped_collection = false;
    loop {
        if let Some(open) = s.find('[')
            && let Some(close) = s.rfind(']')
        {
            let head = s[..open].trim();
            let inner = &s[open + 1..close];
            let args = split_top_level_args(inner);
            if matches!(head, "list" | "set")
                && let Some(first) = args.first()
            {
                unwrapped_collection = true;
                s = first.trim().trim_end_matches('?').trim();
                continue;
            }
            if head == "map"
                && let Some(val) = args.get(1)
            {
                unwrapped_collection = true;
                s = val.trim().trim_end_matches('?').trim();
                continue;
            }
            if matches!(head, "Result" | "Option")
                && let Some(first) = args.first()
            {
                s = first.trim().trim_end_matches('?').trim();
                continue;
            }
        }
        if unwrapped_collection
            && let Some(inner) = s.strip_prefix('(').and_then(|s| s.strip_suffix(')'))
            && let Some(last) = split_top_level_args(inner).into_iter().last()
        {
            s = last.trim().trim_end_matches('?').trim();
            continue;
        }
        break;
    }
    if !unwrapped_collection {
        return None;
    }
    let head = take_ident(s);
    known_types.contains(head).then(|| head.to_owned())
}

/// Priority tier for selecting downstream caller examples under file and crate line budgets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum CandidateTier {
    /// Concrete method, associated function, free function, or macro call site.
    Call = 0,
    /// Type, variant, constant, or qualified reference line.
    TypeRef = 1,
    /// `use` import statement.
    Import = 2,
}

/// One candidate caller line extracted from a downstream consumer source file.
#[derive(Debug, Clone)]
struct CallerCandidate {
    path: RepoPath,
    line_no: usize,
    trimmed: String,
    tier: CandidateTier,
    sig_keys: Vec<String>,
}

/// Cross-file helper return types, `Err` return types, closure parameter types, and generic/dyn
/// parameter trait bounds collected across a consumer crate.
#[derive(Default)]
struct CrateDataflow {
    /// Helper function/method name -> target-crate return type name (unwrapped through `Result`/`Option`/`Arc`).
    fn_returns: BTreeMap<String, String>,
    /// Helper function/method name -> target-crate `Err` type name (from `Result<_, E>` or nested `Result<Result<_, E>, _>`).
    fn_err_returns: BTreeMap<String, String>,
    /// Helper function/method name -> target-crate types of its `FnOnce`/`FnMut`/`Fn` closure arguments.
    closure_params: BTreeMap<String, Vec<Option<String>>>,
    /// Helper function/method name -> unique non-`self` parameter trait bounds (`None` marks conflict).
    fn_param_trait_bounds: BTreeMap<String, Option<Vec<Vec<String>>>>,
    /// Cross-file struct field types keyed by `(StructName, field_name) -> TargetCrateType`.
    typed_struct_fields: BTreeMap<(String, String), String>,
}

/// Per-file import, struct/enum field, and function-header context derived from one consumer file.
#[derive(Default)]
struct FileImportContext {
    /// Local `PascalCase` / `SCREAMING_CASE` alias -> original exported name in target crate.
    imported_types: BTreeMap<String, String>,
    /// Local lowercase alias (free function or macro) -> original exported name in target crate.
    imported_lower: BTreeMap<String, String>,
    /// Traits imported anonymously via `use dep::Trait as _;`.
    wildcard_traits: BTreeSet<String>,
    /// Struct or enum variant named fields declared in this file with target-crate types (`field -> TypeName`).
    struct_fields: BTreeMap<String, String>,
    /// Struct named fields keyed by `(StructName, field_name) -> TargetCrateType` for cross-file `self.<field>` resolution.
    typed_struct_fields: BTreeMap<(String, String), String>,
    /// Struct or enum variant named fields declared in this file with explicit non-crate `PascalCase` types.
    non_crate_fields: BTreeSet<String>,
    /// Local enum tuple variants whose sole payload is a target-crate type (`(EnumName, VariantName) -> TypeName`).
    enum_tuple_variants: BTreeMap<(String, String), String>,
    /// File-local function return types (`fn_name -> TypeName`).
    file_fn_returns: BTreeMap<String, String>,
    /// File-local function `Err` return types (`fn_name -> TypeName`).
    file_fn_err_returns: BTreeMap<String, String>,
    /// File-local closure parameter types (`fn_name -> [Option<TypeName>]`).
    file_closure_params: BTreeMap<String, Vec<Option<String>>>,
    /// File-local function parameter trait bounds (`fn_name -> per non-self param required traits`).
    file_fn_param_trait_bounds: BTreeMap<String, Vec<Vec<String>>>,
    /// Starting 1-based line numbers and trimmed text of `use` statements referencing `crate_ident`.
    use_lines: Vec<(usize, String)>,
    /// Exact 1-based line numbers covered by multi-line `use` statements referencing `crate_ident`.
    use_line_nos: BTreeSet<usize>,
}

/// One parsed function header (potentially spanning multiple lines).
struct ParsedFnHeader {
    name: String,
    body_open_line: Option<usize>,
    crate_params: Vec<(String, String)>,
    non_crate_params: Vec<String>,
    return_type: Option<String>,
    err_return_type: Option<String>,
    closure_param_types: Option<Vec<Option<String>>>,
    param_trait_bounds: Vec<Vec<String>>,
}

/// Function-local binding scope active inside a single `fn` body, reset when its brace closes.
#[derive(Default)]
struct FnScope {
    /// Brace depth immediately before the `fn`'s opening `{`.
    exit_depth: usize,
    /// Enclosing `impl ... [for] TypeName` target type name when this `fn` is a method.
    self_type: Option<String>,
    /// Function-local variable/parameter -> target-crate type name.
    var_types: BTreeMap<String, String>,
    /// Function-local variables/parameters explicitly typed or initialized from non-crate values.
    non_crate_vars: BTreeSet<String>,
    /// Function-local variables bound from crate-type patterns or method chains.
    crate_receivers: BTreeSet<String>,
    /// Function-local closure bindings (`let table = |...| repository.ties_of(...);` -> `TiesTable`).
    local_callables: BTreeMap<String, String>,
    /// Active nested closure scopes: `(exit_depth_or_single_line, bindings)` so closure params
    /// shadow cleanly inside `|rows| ...` without leaking to outer `let (changed, rows) = ...`.
    closure_frames: Vec<ClosureFrame>,
}

struct ClosureFrame {
    /// `None` for a single-line closure (cleared at end of line); `Some(depth)` for a `{ ... }` closure.
    exit_depth: Option<usize>,
    var_types: BTreeMap<String, String>,
}

impl FnScope {
    fn lookup_var_type(&self, ident: &str) -> Option<&str> {
        for frame in self.closure_frames.iter().rev() {
            if let Some(ty) = frame.var_types.get(ident) {
                return Some(ty.as_str());
            }
        }
        self.var_types.get(ident).map(String::as_str)
    }

    fn is_non_crate_var(&self, ident: &str) -> bool {
        for frame in self.closure_frames.iter().rev() {
            if frame.var_types.contains_key(ident) {
                return false;
            }
        }
        self.non_crate_vars.contains(ident) && !self.var_types.contains_key(ident)
    }

    fn is_crate_receiver(&self, ident: &str) -> bool {
        self.crate_receivers.contains(ident)
    }

    fn pop_single_line_closures(&mut self) {
        self.closure_frames.retain(|f| f.exit_depth.is_some());
    }

    fn pop_closed_closures(&mut self, current_depth: usize) {
        while let Some(top) = self.closure_frames.last() {
            if top.exit_depth.is_some_and(|exit| current_depth <= exit) {
                self.closure_frames.pop();
            } else {
                break;
            }
        }
    }
}

/// Appends canonical defining module paths declared for `own_pkg` in the repository's `clippy.toml`
/// (`disallowed-methods` and `disallowed-types`) so `module_map` and `skeleton` preserve paths
/// that downstream `#[expect(clippy::disallowed_methods)]` / `#[expect(clippy::disallowed_types)]`
/// attributes depend on.
pub(crate) fn push_clippy_canonical_paths(
    over: &Over<'_>,
    own_pkg: Option<&CrateName>,
    out: &mut String,
) {
    let Some(pkg) = own_pkg else {
        return;
    };
    let clippy_path = fair_base::fixed!(RepoPath, "clippy.toml");
    let Some(text) = read_source_text(over.files(), &clippy_path) else {
        return;
    };
    let paths = match extract_clippy_canonical_paths(&text, pkg.as_str()) {
        Ok(paths) => paths,
        Err(why) => {
            let _ = writeln!(
                out,
                "\n`clippy.toml` does not read, so the paths it bans are not listed here: {why}"
            );
            return;
        }
    };
    if paths.is_empty() {
        return;
    }
    out.push_str(
        "\nRequired canonical defining paths from `clippy.toml` (downstream `#[expect(clippy::disallowed_methods)]` / `#[expect(clippy::disallowed_types)]` requires these exact defining module paths):\n",
    );
    for path in paths {
        match clippy_defining_module_hint(&path) {
            Some(DefiningModuleHint::CrateRoot) => {
                let _ = writeln!(out, "- `{path}` (define in `src/lib.rs`)");
            }
            Some(DefiningModuleHint::Submodule(joined)) => {
                let _ = writeln!(
                    out,
                    "- `{path}` (define in `src/{joined}.rs` or `src/{joined}/mod.rs`)"
                );
            }
            None => {
                let _ = writeln!(out, "- `{path}`");
            }
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum DefiningModuleHint {
    CrateRoot,
    Submodule(String),
}

/// Extracts `disallowed-methods` and `disallowed-types` paths belonging to `crate_ident` from a
/// `clippy.toml` document. Only bare array string elements and inline-table `path = ...` values
/// are collected (never `reason` or `replacement`).
///
/// # Errors
/// The document does not read.
fn extract_clippy_canonical_paths(
    toml_text: &str,
    crate_ident: &str,
) -> Result<Vec<String>, String> {
    let prefix = format!("{crate_ident}::");
    let banned = fair_code::banned(toml_text).map_err(|why| why.to_string())?;
    let paths: BTreeSet<String> = (banned.into_iter())
        .map(|banned| banned.path)
        .filter(|path| path.starts_with(&prefix) && !path.chars().any(char::is_whitespace))
        .collect();
    Ok(paths.into_iter().collect())
}

fn clippy_defining_module_hint(canonical_path: &str) -> Option<DefiningModuleHint> {
    let segments: Vec<&str> = canonical_path.split("::").collect();
    if segments.len() < 2 || segments.iter().any(|seg| seg.is_empty()) {
        return None;
    }
    let mut modules = Vec::new();
    for &seg in &segments[1..segments.len() - 1] {
        if seg.chars().next().is_some_and(char::is_uppercase) {
            break;
        }
        modules.push(seg);
    }
    if modules.is_empty() {
        Some(DefiningModuleHint::CrateRoot)
    } else {
        Some(DefiningModuleHint::Submodule(modules.join("/")))
    }
}

/// Appends bounded live caller lines scanned from `consumers` referencing `own_pkg` (and its
/// imported types, traits, lowercase free functions, and dot-method calls) so workers see concrete
/// downstream call sites directly in their brief.
pub(crate) fn push_downstream_caller_examples(
    over: &Over<'_>,
    own_pkg: Option<&CrateName>,
    consumers: &BTreeSet<RepoDir>,
    out: &mut String,
) {
    let Some(pkg) = own_pkg else {
        return;
    };
    let crate_ident = pkg.to_string().replace('-', "_");
    let hints = TargetApiHints::from_over(over);
    let mut sources: Vec<(RepoPath, String)> = Vec::new();
    for dir in consumers {
        let Ok(paths) = over.files().paths(dir) else {
            continue;
        };
        for path in paths {
            if !is_rust_path(&path) {
                continue;
            }
            let text = if path.as_str().contains("/src/") {
                match over.reading().read(&path) {
                    Ok(Some(read_file)) => {
                        if is_read_file_test_only(read_file) {
                            continue;
                        }
                        read_file.strip_cfg_test()
                    }
                    _ => read_source_text(over.files(), &path),
                }
            } else {
                read_source_text(over.files(), &path)
            };
            if let Some(text) = text {
                sources.push((path, text));
            }
        }
    }
    let usage = collect_downstream_usage(&crate_ident, &sources, &hints);
    render_downstream_usage(&crate_ident, &usage, out);
}

/// Aggregated downstream API inventory, required trait bounds, and caller examples.
struct DownstreamUsage {
    api_refs: BTreeMap<String, BTreeSet<String>>,
    trait_bounds: BTreeMap<String, BTreeSet<String>>,
    examples: Vec<String>,
}

/// Scans a list of `(path, source)` consumer files for API references, required trait bounds on
/// target-crate types, and prioritized caller lines.
fn collect_downstream_usage(
    crate_ident: &str,
    sources: &[(RepoPath, String)],
    hints: &TargetApiHints,
) -> DownstreamUsage {
    let mut api_refs: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut trait_bounds: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut file_contexts: Vec<(FileImportContext, Vec<ParsedFnHeader>)> =
        Vec::with_capacity(sources.len());
    let mut crate_flow = CrateDataflow::default();

    // Pass 0: Parse imports, struct/enum fields & derives, and multi-line `fn` headers across all
    // consumer files so cross-file helpers (`ties_at`, `editing`, `take_stated`, `store`, `file_as`)
    // resolve accurately.
    for (_, src) in sources {
        let mut ctx = parse_consumer_imports(src, crate_ident, &mut api_refs);
        collect_type_fields_and_derives(src, crate_ident, &mut ctx, &mut trait_bounds);
        for (key, ty) in &ctx.typed_struct_fields {
            crate_flow
                .typed_struct_fields
                .entry(key.clone())
                .or_insert_with(|| ty.clone());
        }
        let headers = parse_fn_headers(src, crate_ident, &ctx);
        for hdr in &headers {
            if let Some(ret) = &hdr.return_type {
                ctx.file_fn_returns.insert(hdr.name.clone(), ret.clone());
                crate_flow
                    .fn_returns
                    .entry(hdr.name.clone())
                    .or_insert_with(|| ret.clone());
            }
            if let Some(err_ret) = &hdr.err_return_type {
                ctx.file_fn_err_returns
                    .insert(hdr.name.clone(), err_ret.clone());
                crate_flow
                    .fn_err_returns
                    .entry(hdr.name.clone())
                    .or_insert_with(|| err_ret.clone());
            }
            if let Some(cparams) = &hdr.closure_param_types {
                ctx.file_closure_params
                    .insert(hdr.name.clone(), cparams.clone());
                crate_flow
                    .closure_params
                    .entry(hdr.name.clone())
                    .or_insert_with(|| cparams.clone());
            }
            if hdr.param_trait_bounds.iter().any(|b| !b.is_empty()) {
                ctx.file_fn_param_trait_bounds
                    .insert(hdr.name.clone(), hdr.param_trait_bounds.clone());
                if !is_generic_method_noise(&hdr.name) {
                    crate_flow
                        .fn_param_trait_bounds
                        .entry(hdr.name.clone())
                        .and_modify(|existing| {
                            if existing.as_ref() != Some(&hdr.param_trait_bounds) {
                                *existing = None;
                            }
                        })
                        .or_insert_with(|| Some(hdr.param_trait_bounds.clone()));
                }
            }
        }
        file_contexts.push((ctx, headers));
    }

    let mut candidates: Vec<CallerCandidate> = Vec::new();
    for ((path, src), (ctx, headers)) in sources.iter().zip(file_contexts) {
        scan_consumer_file(
            path,
            src,
            crate_ident,
            &ctx,
            &headers,
            &crate_flow,
            hints,
            &mut api_refs,
            &mut trait_bounds,
            &mut candidates,
        );
    }
    let examples =
        select_prioritized_examples(&candidates, MAX_LINES_PER_FILE, MAX_LINES_PER_CRATE);
    DownstreamUsage {
        api_refs,
        trait_bounds,
        examples,
    }
}

fn render_downstream_usage(crate_ident: &str, usage: &DownstreamUsage, out: &mut String) {
    if !usage.api_refs.is_empty() {
        let _ = writeln!(
            out,
            "\nDownstream API inventory referenced on `{crate_ident}` across workspace consumers (preserve every referenced type, module, variant, constant, trait, and associated item):"
        );
        for (sym, members) in &usage.api_refs {
            if members.is_empty() {
                let _ = writeln!(out, "- `{sym}`");
            } else {
                let list: Vec<&str> = members.iter().map(String::as_str).collect();
                let _ = writeln!(out, "- `{sym}`: {}", list.join(", "));
            }
        }
    }
    if !usage.trait_bounds.is_empty() {
        let _ = writeln!(
            out,
            "\nDownstream trait bounds required on `{crate_ident}` types (derive or implement every listed trait):"
        );
        for (ty, traits) in &usage.trait_bounds {
            let list: Vec<&str> = traits.iter().map(String::as_str).collect();
            let _ = writeln!(out, "- `{ty}`: {}", list.join(", "));
        }
    }
    if !usage.examples.is_empty() {
        out.push_str("\nDownstream caller examples:\n");
        for line in &usage.examples {
            let _ = writeln!(out, "{line}");
        }
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "file scan shares immutable cross-file flow, hints, and mutable outputs"
)]
#[expect(
    clippy::too_many_lines,
    reason = "single-pass consumer file scanner collecting call examples and trait bounds"
)]
fn scan_consumer_file(
    path: &RepoPath,
    src: &str,
    crate_ident: &str,
    ctx: &FileImportContext,
    headers: &[ParsedFnHeader],
    crate_flow: &CrateDataflow,
    hints: &TargetApiHints,
    api_refs: &mut BTreeMap<String, BTreeSet<String>>,
    trait_bounds: &mut BTreeMap<String, BTreeSet<String>>,
    candidates: &mut Vec<CallerCandidate>,
) {
    let lines: Vec<&str> = src.lines().collect();
    let mentions_crate = !ctx.use_lines.is_empty()
        || lines.iter().any(|raw| {
            let code = strip_line_comment(raw).trim();
            if code.is_empty() {
                return false;
            }
            line_mentions_token(code, crate_ident)
                || crate_flow
                    .fn_returns
                    .keys()
                    .chain(crate_flow.fn_err_returns.keys())
                    .chain(crate_flow.closure_params.keys())
                    .any(|helper| expr_calls_word(code, helper))
        });
    if !mentions_crate {
        return;
    }

    for (line_no, trimmed) in &ctx.use_lines {
        candidates.push(CallerCandidate {
            path: path.clone(),
            line_no: *line_no,
            trimmed: trimmed.clone(),
            tier: CandidateTier::Import,
            sig_keys: vec![format!("use:{path}")],
        });
    }

    let mut headers_by_open: BTreeMap<usize, &ParsedFnHeader> = BTreeMap::new();
    for hdr in headers {
        if let Some(open_line) = hdr.body_open_line {
            headers_by_open.insert(open_line, hdr);
        }
    }

    let mut brace_depth = 0usize;
    let mut fn_scope: Option<FnScope> = None;
    let mut impl_crate_trait: Option<(usize, String)> = None;
    let mut impl_self_type: Option<(usize, String)> = None;

    for (idx, &raw) in lines.iter().enumerate() {
        let line_no = idx + 1;
        let trimmed = raw.trim();
        let code = strip_line_comment(trimmed).trim();
        let (opens, closes) = count_braces_in_code(code);

        // Detect `impl ... <CrateTrait> for ... {`.
        if impl_crate_trait.is_none()
            && let Some(trait_name) = detect_crate_trait_impl(code, crate_ident, ctx)
            && opens > closes
        {
            impl_crate_trait = Some((brace_depth, trait_name));
        }
        if impl_self_type.is_none()
            && let Some(self_ty) = detect_impl_self_type(code)
            && opens > closes
        {
            impl_self_type = Some((brace_depth, self_ty));
        }

        // Start a fresh function-scoped binding map at each `fn` body opening line.
        if let Some(hdr) = headers_by_open.get(&line_no) {
            let self_ty = impl_self_type.as_ref().map(|(_, ty)| ty.clone());
            fn_scope = Some(open_fn_scope(hdr, brace_depth, self_ty));
        }

        if !trimmed.is_empty()
            && !trimmed.starts_with("//")
            && !ctx.use_line_nos.contains(&line_no)
            && !code.is_empty()
        {
            // Activate any closure, `if let`, match-arm, or `for` binding frame on this line.
            if let Some(scope) = fn_scope.as_mut() {
                push_closure_frame_if_any(
                    code,
                    brace_depth,
                    opens > closes,
                    ctx,
                    crate_flow,
                    scope,
                );
                push_pattern_frame_if_any(
                    code,
                    brace_depth,
                    opens > closes,
                    crate_ident,
                    ctx,
                    crate_flow,
                    hints,
                    scope,
                );
            }

            let chain_prefix = build_multiline_chain_prefix(&lines, idx, code);
            let active_trait_impl = impl_crate_trait.as_ref().map(|(_, t)| t.as_str());
            if let Some(cand) = analyze_consumer_line(
                path,
                line_no,
                trimmed,
                code,
                chain_prefix.as_deref(),
                crate_ident,
                ctx,
                crate_flow,
                hints,
                fn_scope.as_ref(),
                active_trait_impl,
                api_refs,
            ) {
                candidates.push(cand);
            }
            collect_line_trait_bounds(
                code,
                crate_ident,
                ctx,
                crate_flow,
                fn_scope.as_ref(),
                trait_bounds,
            );

            // Update function-scoped local bindings AFTER evaluating inline single-line closures so
            // `let (changed, rows) = open(base, |rows| rows.restamp(..))` sees `rows: TiesEditing`
            // inside the closure and `rows: non_crate` after line 339.
            if let Some(scope) = fn_scope.as_mut() {
                scope.pop_single_line_closures();
                update_fn_scope_bindings(code, crate_ident, ctx, crate_flow, hints, scope);
            }
        }

        brace_depth = brace_depth.saturating_add(opens).saturating_sub(closes);

        if let Some(scope) = fn_scope.as_mut() {
            scope.pop_closed_closures(brace_depth);
            if brace_depth <= scope.exit_depth {
                fn_scope = None;
            }
        }
        if let Some((exit, _)) = &impl_crate_trait
            && brace_depth <= *exit
        {
            impl_crate_trait = None;
        }
        if let Some((exit, _)) = &impl_self_type
            && brace_depth <= *exit
        {
            impl_self_type = None;
        }
    }
}

fn detect_impl_self_type(code: &str) -> Option<String> {
    let rest = code.strip_prefix("impl")?.trim_start();
    let after_generics = if let Some(after_lt) = rest.strip_prefix('<') {
        let mut depth = 1usize;
        let mut idx = 0usize;
        let bytes = after_lt.as_bytes();
        while idx < bytes.len() && depth > 0 {
            match bytes[idx] {
                b'<' => depth += 1,
                b'>' => depth -= 1,
                _ => {}
            }
            idx += 1;
        }
        after_lt[idx..].trim_start()
    } else {
        rest
    };
    let head = after_generics
        .split_once(" where ")
        .map_or(after_generics, |(before, _)| before)
        .split_once('{')
        .map_or(after_generics, |(before, _)| before)
        .trim();
    let target = head
        .rsplit_once(" for ")
        .map_or(head, |(_, after)| after.trim());
    let base = target
        .split(['<', ' '])
        .next()
        .unwrap_or("")
        .rsplit("::")
        .next()
        .unwrap_or("");
    let ident = take_ident(base);
    if !ident.is_empty() && ident.starts_with(|c: char| c.is_ascii_uppercase()) {
        Some(ident.to_owned())
    } else {
        None
    }
}

fn open_fn_scope(hdr: &ParsedFnHeader, exit_depth: usize, self_type: Option<String>) -> FnScope {
    let mut scope = FnScope {
        exit_depth,
        self_type,
        ..FnScope::default()
    };
    for (var, ty) in &hdr.crate_params {
        scope.var_types.insert(var.clone(), ty.clone());
    }
    for var in &hdr.non_crate_params {
        scope.non_crate_vars.insert(var.clone());
    }
    scope
}

/// Parses single-line and multi-line `use` statements referencing `crate_ident`, recording exact
/// covered line numbers so continuation lines are skipped without heuristics.
fn parse_consumer_imports(
    src: &str,
    crate_ident: &str,
    api_refs: &mut BTreeMap<String, BTreeSet<String>>,
) -> FileImportContext {
    let mut ctx = FileImportContext::default();
    let mut in_use = false;
    let mut use_start = 0usize;
    let mut first_line = String::new();
    let mut buf = String::new();

    for (idx, raw) in src.lines().enumerate() {
        let line_no = idx + 1;
        let trimmed = raw.trim();
        let code = strip_line_comment(trimmed).trim();
        if in_use {
            ctx.use_line_nos.insert(line_no);
            if !code.is_empty() {
                buf.push(' ');
                buf.push_str(code);
            }
            if code.contains(';') {
                record_consumer_use(&buf, crate_ident, &mut ctx, api_refs);
                ctx.use_lines.push((use_start, first_line.clone()));
                in_use = false;
                buf.clear();
            }
            continue;
        }
        if code.is_empty() {
            continue;
        }
        if let Some(after) = strip_use_prefix(code)
            && line_mentions_token(after, crate_ident)
        {
            in_use = true;
            use_start = line_no;
            trimmed.clone_into(&mut first_line);
            ctx.use_line_nos.insert(line_no);
            buf.clear();
            buf.push_str(after);
            if code.contains(';') {
                record_consumer_use(&buf, crate_ident, &mut ctx, api_refs);
                ctx.use_lines.push((use_start, first_line.clone()));
                in_use = false;
                buf.clear();
            }
        }
    }
    ctx
}

fn strip_use_prefix(line: &str) -> Option<&str> {
    if let Some(rest) = line.strip_prefix("use ") {
        return Some(rest);
    }
    if let Some(rest) = line.strip_prefix("pub use ") {
        return Some(rest);
    }
    if line.starts_with("pub(")
        && let Some(close) = line.find(") use ")
    {
        return Some(&line[close + 6..]);
    }
    None
}

fn record_consumer_use(
    body: &str,
    crate_ident: &str,
    ctx: &mut FileImportContext,
    api_refs: &mut BTreeMap<String, BTreeSet<String>>,
) {
    let mut entries = Vec::new();
    parse_use_body(body, &mut entries);
    for entry in entries {
        if entry.path.first().map(String::as_str) != Some(crate_ident) || entry.path.len() < 2 {
            continue;
        }
        let orig = entry.path.last().map_or("", String::as_str);
        if orig.is_empty() || orig.starts_with("__") || orig == "self" || orig == "*" {
            continue;
        }
        if entry.path.len() >= 3 {
            let parent = &entry.path[entry.path.len() - 2];
            if is_export_ident(parent) {
                api_refs
                    .entry(parent.clone())
                    .or_default()
                    .insert(orig.to_owned());
            }
            let first_sub = &entry.path[1];
            let second_sub = &entry.path[2];
            if is_export_ident(first_sub)
                && first_sub.starts_with(|c: char| c.is_ascii_lowercase())
                && is_export_ident(second_sub)
            {
                api_refs
                    .entry(format!("pub mod {first_sub}"))
                    .or_default()
                    .insert(second_sub.clone());
            }
        }
        if entry.alias == "_" {
            api_refs.entry(orig.to_owned()).or_default();
            ctx.wildcard_traits.insert(orig.to_owned());
            continue;
        }
        if orig.chars().count() < 2
            || entry.alias.is_empty()
            || is_rust_keyword(orig)
            || is_rust_keyword(&entry.alias)
        {
            continue;
        }
        if orig.starts_with(|c: char| c.is_ascii_uppercase()) {
            api_refs.entry(orig.to_owned()).or_default();
            ctx.imported_types.insert(entry.alias, orig.to_owned());
        } else if orig.starts_with(|c: char| c.is_ascii_lowercase())
            && !is_generic_method_noise(orig)
        {
            api_refs.entry(orig.to_owned()).or_default();
            ctx.imported_lower.insert(entry.alias, orig.to_owned());
        }
    }
}

/// Collects struct and enum field types, local tuple-variant payloads, and derived/container trait
/// bounds propagated from consumer `struct` and `enum` definitions.
#[expect(
    clippy::too_many_lines,
    reason = "tracks struct/enum derive blocks and field attributes across lines"
)]
fn collect_type_fields_and_derives(
    src: &str,
    crate_ident: &str,
    ctx: &mut FileImportContext,
    trait_bounds: &mut BTreeMap<String, BTreeSet<String>>,
) {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum ContainerKind {
        Struct,
        Enum,
    }

    struct ActiveType {
        kind: ContainerKind,
        name: String,
        body_depth: usize,
        derives: Vec<String>,
    }

    let mut active: Option<ActiveType> = None;
    let mut pending_derives: Vec<String> = Vec::new();
    let mut in_derive_attr = false;
    let mut derive_buf = String::new();
    let mut field_attrs = FieldAttrFlags::default();
    let mut depth = 0usize;

    for raw in src.lines() {
        let code = strip_line_comment(raw).trim();
        if code.is_empty() {
            continue;
        }
        let (opens, closes) = count_braces_in_code(code);

        // Track multi-line `#[derive(...)]` attributes.
        if in_derive_attr {
            derive_buf.push(' ');
            derive_buf.push_str(code);
            if code.contains(']') {
                extract_derive_names(&derive_buf, &mut pending_derives);
                derive_buf.clear();
                in_derive_attr = false;
            }
            depth = depth.saturating_add(opens).saturating_sub(closes);
            continue;
        }
        if code.starts_with("#[") {
            if let Some(after_derive) = code.find("derive(") {
                let tail = &code[after_derive..];
                if tail.contains(']') {
                    extract_derive_names(tail, &mut pending_derives);
                } else {
                    in_derive_attr = true;
                    derive_buf.clear();
                    derive_buf.push_str(tail);
                }
            }
            if active.is_some() {
                field_attrs.record_attr(code);
            }
            depth = depth.saturating_add(opens).saturating_sub(closes);
            continue;
        }

        if active.is_none() {
            let item_kind = if find_keyword_token(code, "struct").is_some() {
                Some((ContainerKind::Struct, "struct"))
            } else if find_keyword_token(code, "enum").is_some() {
                Some((ContainerKind::Enum, "enum"))
            } else {
                None
            };
            if let Some((kind, kw)) = item_kind
                && let Some(kw_pos) = find_keyword_token(code, kw)
            {
                let after_kw = code[kw_pos + kw.len()..].trim_start();
                let item_name = take_ident(after_kw).to_owned();
                let derives = std::mem::take(&mut pending_derives);
                // Handle single-line tuple struct `struct Foo(Bar, Baz);`.
                if kind == ContainerKind::Struct
                    && opens == 0
                    && let Some(paren_open) = after_kw.find('(')
                    && let Some(paren_close) =
                        find_matching_close_paren(&after_kw[paren_open + 1..])
                {
                    let inner = &after_kw[paren_open + 1..paren_open + 1 + paren_close];
                    for elem in split_top_level_args(inner) {
                        let ty_expr = strip_visibility_prefix(elem.trim());
                        record_field_type_bounds(
                            ty_expr,
                            &derives,
                            FieldAttrFlags::default(),
                            crate_ident,
                            ctx,
                            trait_bounds,
                        );
                    }
                    depth = depth.saturating_add(opens).saturating_sub(closes);
                    continue;
                }
                if opens > closes {
                    active = Some(ActiveType {
                        kind,
                        name: item_name,
                        body_depth: depth,
                        derives,
                    });
                    field_attrs = FieldAttrFlags::default();
                    depth = depth.saturating_add(opens).saturating_sub(closes);
                    continue;
                }
            } else if code.ends_with(';')
                || find_keyword_token(code, "fn").is_some()
                || find_keyword_token(code, "impl").is_some()
                || find_keyword_token(code, "trait").is_some()
                || find_keyword_token(code, "const").is_some()
                || find_keyword_token(code, "static").is_some()
                || find_keyword_token(code, "type").is_some()
                || find_keyword_token(code, "mod").is_some()
            {
                pending_derives.clear();
            }
            depth = depth.saturating_add(opens).saturating_sub(closes);
            continue;
        }

        if let Some(ty_ctx) = active.as_ref() {
            let at_body_level = depth == ty_ctx.body_depth + 1;
            let at_variant_field_level =
                ty_ctx.kind == ContainerKind::Enum && depth == ty_ctx.body_depth + 2;

            if (at_body_level && ty_ctx.kind == ContainerKind::Struct) || at_variant_field_level {
                if let Some((field, ty_slice)) = parse_field_decl(code) {
                    let attrs = std::mem::take(&mut field_attrs);
                    let owner =
                        (ty_ctx.kind == ContainerKind::Struct).then_some(ty_ctx.name.as_str());
                    record_named_field(
                        owner,
                        field,
                        ty_slice,
                        &ty_ctx.derives,
                        attrs,
                        crate_ident,
                        ctx,
                        trait_bounds,
                    );
                } else if !code.starts_with('}') {
                    field_attrs = FieldAttrFlags::default();
                }
            } else if at_body_level && ty_ctx.kind == ContainerKind::Enum {
                let variant = take_ident(code);
                if variant.starts_with(|c: char| c.is_ascii_uppercase()) {
                    let after_var = code[variant.len()..].trim_start();
                    let attrs = std::mem::take(&mut field_attrs);
                    // Single-line struct variant: `Unread { node: Cell, why: LinkFault },`
                    if let Some(after_brace) = after_var.strip_prefix('{')
                        && let Some(close_brace) = after_brace.rfind('}')
                    {
                        let inner = &after_brace[..close_brace];
                        for field_part in split_top_level_args(inner) {
                            if let Some((field, ty_slice)) = parse_field_decl(field_part.trim()) {
                                record_named_field(
                                    None,
                                    field,
                                    ty_slice,
                                    &ty_ctx.derives,
                                    attrs,
                                    crate_ident,
                                    ctx,
                                    trait_bounds,
                                );
                            }
                        }
                    } else if let Some(after_paren) = after_var.strip_prefix('(')
                        && let Some(close_paren) = find_matching_close_paren(after_paren)
                    {
                        // Tuple variant: `Row(FileAt),` or `CodeTies(fair_ties::CodeAt),`
                        let inner = &after_paren[..close_paren];
                        let parts = split_top_level_args(inner);
                        if parts.len() == 1
                            && let Some(payload_ty) =
                                extract_crate_type_from_type_expr(parts[0].trim(), crate_ident, ctx)
                        {
                            ctx.enum_tuple_variants
                                .insert((ty_ctx.name.clone(), variant.to_owned()), payload_ty);
                        }
                        for elem in parts {
                            record_field_type_bounds(
                                elem.trim(),
                                &ty_ctx.derives,
                                attrs,
                                crate_ident,
                                ctx,
                                trait_bounds,
                            );
                        }
                    }
                } else {
                    field_attrs = FieldAttrFlags::default();
                }
            }
        }

        depth = depth.saturating_add(opens).saturating_sub(closes);
        if let Some(ty_ctx) = active.as_ref()
            && depth <= ty_ctx.body_depth
        {
            active = None;
            field_attrs = FieldAttrFlags::default();
        }
    }
}

#[derive(Default, Clone, Copy)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "four independent serde/schemars/thiserror field attribute flags"
)]
struct FieldAttrFlags {
    skip_serde_ser: bool,
    skip_serde_de: bool,
    skip_schemars: bool,
    from_or_source: bool,
}

impl FieldAttrFlags {
    fn record_attr(&mut self, code: &str) {
        if code.contains("schemars(") && (code.contains("with") || code.contains("skip")) {
            self.skip_schemars = true;
        }
        if code.contains("serde(") {
            if code.contains("skip_serializing") {
                self.skip_serde_ser = true;
            }
            if code.contains("skip_deserializing") {
                self.skip_serde_de = true;
            }
            if code.contains("skip)") || code.contains("skip,") || code.contains("skip ") {
                self.skip_serde_ser = true;
                self.skip_serde_de = true;
            }
        }
        if code.contains("#[from]") || code.contains("#[source]") {
            self.from_or_source = true;
        }
    }
}

fn extract_derive_names(attr_tail: &str, out: &mut Vec<String>) {
    let Some(open) = attr_tail.find('(') else {
        return;
    };
    let rest = &attr_tail[open + 1..];
    let Some(close) = find_matching_close_paren(rest) else {
        return;
    };
    for part in rest[..close].split(',') {
        let seg = part.trim().rsplit("::").next().unwrap_or("").trim();
        let name = take_ident(seg);
        if !name.is_empty() && name.starts_with(|c: char| c.is_ascii_uppercase()) {
            out.push(name.to_owned());
        }
    }
}

fn strip_visibility_prefix(s: &str) -> &str {
    let mut rest = s.trim();
    if let Some(after) = rest.strip_prefix("pub ") {
        rest = after.trim_start();
    } else if let Some(after) = rest.strip_prefix("pub(")
        && let Some(close) = find_matching_close_paren(after)
    {
        rest = after[close + 1..].trim_start();
    }
    rest
}

#[expect(
    clippy::too_many_arguments,
    reason = "field recording updates file/struct field maps and propagates derive/container trait bounds"
)]
fn record_named_field(
    owner_struct: Option<&str>,
    field: &str,
    ty_slice: &str,
    derives: &[String],
    attrs: FieldAttrFlags,
    crate_ident: &str,
    ctx: &mut FileImportContext,
    trait_bounds: &mut BTreeMap<String, BTreeSet<String>>,
) {
    if let Some(ty) = extract_crate_type_from_type_expr(ty_slice, crate_ident, ctx) {
        if let Some(owner) = owner_struct {
            ctx.typed_struct_fields
                .insert((owner.to_owned(), field.to_owned()), ty.clone());
        }
        ctx.struct_fields.insert(field.to_owned(), ty);
    } else if has_explicit_non_crate_type(ty_slice) {
        ctx.non_crate_fields.insert(field.to_owned());
    }
    record_field_type_bounds(ty_slice, derives, attrs, crate_ident, ctx, trait_bounds);
}

/// Propagates `#[derive(...)]`, `#[from]`/`#[source]`, and `BTree*`/`Hash*` container key bounds
/// from a struct/enum field type expression onto every referenced target-crate type.
fn record_field_type_bounds(
    ty_slice: &str,
    derives: &[String],
    attrs: FieldAttrFlags,
    crate_ident: &str,
    ctx: &FileImportContext,
    trait_bounds: &mut BTreeMap<String, BTreeSet<String>>,
) {
    let end = ty_slice.find([',', ';', '}']).unwrap_or(ty_slice.len());
    let expr = ty_slice[..end].trim();
    if expr.is_empty() {
        return;
    }
    collect_container_key_bounds(expr, crate_ident, ctx, trait_bounds);

    if attrs.from_or_source
        && let Some(ty) = extract_crate_type_from_type_expr(expr, crate_ident, ctx)
    {
        let entry = trait_bounds.entry(ty).or_default();
        entry.insert("Display".to_owned());
        entry.insert("Error".to_owned());
    }

    if derives.is_empty() {
        return;
    }
    let mut found = Vec::new();
    collect_transparent_crate_types(expr, crate_ident, ctx, true, true, &mut found);
    for (ty, allows_default, allows_copy) in found {
        let entry = trait_bounds.entry(ty).or_default();
        for derive in derives {
            match derive.as_str() {
                "Default" if !allows_default => {}
                "Copy" if !allows_copy => {}
                "Serialize" if attrs.skip_serde_ser => {}
                "Deserialize" if attrs.skip_serde_de => {}
                "FieldsSchema" | "JsonSchema" | "TextSchema" if attrs.skip_schemars => {}
                "Clone" | "Copy" | "Debug" | "Default" | "PartialEq" | "Eq" | "PartialOrd"
                | "Ord" | "Hash" | "Serialize" | "Deserialize" | "Leaf" | "Parts" | "Spelled" => {
                    entry.insert(derive.clone());
                }
                _ => {}
            }
        }
    }
}

/// Recursively collects target-crate types referenced in `expr` through derive-transparent
/// containers, skipping `Stored<...>` and `PhantomData<...>` which place no derive bounds on `T`.
fn collect_transparent_crate_types(
    raw: &str,
    crate_ident: &str,
    ctx: &FileImportContext,
    allows_default: bool,
    allows_copy: bool,
    out: &mut Vec<(String, bool, bool)>,
) {
    let mut s = raw.trim();
    loop {
        if let Some(rest) = s.strip_prefix('&') {
            let rest = rest.trim_start();
            let rest = if let Some(after_tick) = rest.strip_prefix('\'') {
                let end = after_tick
                    .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                    .unwrap_or(after_tick.len());
                after_tick[end..].trim_start()
            } else {
                rest
            };
            s = rest.strip_prefix("mut ").unwrap_or(rest).trim_start();
            continue;
        }
        break;
    }
    if let Some(inner) = s.strip_prefix('(').and_then(|t| t.strip_suffix(')')) {
        for part in split_top_level_args(inner) {
            collect_transparent_crate_types(
                part,
                crate_ident,
                ctx,
                allows_default,
                allows_copy,
                out,
            );
        }
        return;
    }
    if let Some(open) = s.find('<')
        && let Some(close) = find_matching_close_angle(&s[open + 1..])
    {
        let head = s[..open].trim();
        let head_last = head.rsplit("::").next().unwrap_or(head);
        if matches!(head_last, "Stored" | "PhantomData") {
            return;
        }
        let next_default = allows_default
            && !matches!(
                head_last,
                "Option" | "Vec" | "BTreeMap" | "BTreeSet" | "HashMap" | "HashSet"
            );
        let next_copy = allows_copy
            && !matches!(
                head_last,
                "Vec" | "Box" | "Arc" | "Rc" | "BTreeMap" | "BTreeSet" | "HashMap" | "HashSet"
            );
        let inner = &s[open + 1..open + 1 + close];
        for arg in split_top_level_args(inner) {
            collect_transparent_crate_types(arg, crate_ident, ctx, next_default, next_copy, out);
        }
        return;
    }
    if let Some(ty) = resolve_direct_crate_type_name(s, crate_ident, ctx) {
        out.push((ty, allows_default, allows_copy));
    }
}

fn resolve_direct_crate_type_name(
    s: &str,
    crate_ident: &str,
    ctx: &FileImportContext,
) -> Option<String> {
    let s = s.trim();
    if !crate_ident.is_empty() {
        let qualified_prefix = format!("{crate_ident}::");
        if let Some(after) = s.strip_prefix(&qualified_prefix) {
            let mut seg = take_ident(after);
            let mut rest = &after[seg.len()..];
            while let Some(next) = rest.strip_prefix("::") {
                let candidate = take_ident(next);
                if candidate.is_empty() {
                    break;
                }
                seg = candidate;
                rest = &next[candidate.len()..];
            }
            if seg.starts_with(|c: char| c.is_ascii_uppercase()) {
                return Some(seg.to_owned());
            }
        }
    }
    let head = take_ident(s);
    ctx.imported_types.get(head).cloned()
}

/// Scans `code` for `BTreeMap<K, _>`, `BTreeSet<K>`, `HashMap<K, _>`, and `HashSet<K>` and records
/// `Ord` or `Hash` + `Eq` on any target-crate type in key position `K`.
fn collect_container_key_bounds(
    code: &str,
    crate_ident: &str,
    ctx: &FileImportContext,
    trait_bounds: &mut BTreeMap<String, BTreeSet<String>>,
) {
    for (container, traits) in [
        ("BTreeSet<", &["Ord"][..]),
        ("BTreeMap<", &["Ord"][..]),
        ("HashSet<", &["Eq", "Hash"][..]),
        ("HashMap<", &["Eq", "Hash"][..]),
    ] {
        let mut start = 0;
        while let Some(pos) = code[start..].find(container) {
            let abs = start + pos;
            let before_ok = abs == 0 || !is_ident_byte(code.as_bytes()[abs - 1]);
            start = abs + container.len();
            if !before_ok {
                continue;
            }
            if let Some(close) = find_matching_close_angle(&code[start..]) {
                let inner = &code[start..start + close];
                if let Some(key_ty_expr) = split_top_level_args(inner).into_iter().next() {
                    let mut keys = Vec::new();
                    collect_transparent_crate_types(
                        key_ty_expr,
                        crate_ident,
                        ctx,
                        true,
                        true,
                        &mut keys,
                    );
                    for (ty, _, _) in keys {
                        let entry = trait_bounds.entry(ty).or_default();
                        for &tr in traits {
                            entry.insert(tr.to_owned());
                        }
                    }
                }
            }
        }
    }
}

fn parse_field_decl(code: &str) -> Option<(&str, &str)> {
    let mut rest = code;
    if let Some(after) = rest.strip_prefix("pub ") {
        rest = after.trim_start();
    } else if let Some(after) = rest.strip_prefix("pub(")
        && let Some(close) = find_matching_close_paren(after)
    {
        rest = after[close + 1..].trim_start();
    }
    let field = take_ident(rest);
    if field.is_empty()
        || !field.starts_with(|c: char| c.is_ascii_lowercase())
        || is_rust_keyword(field)
    {
        return None;
    }
    let after_field = rest[field.len()..].trim_start();
    let ty_slice = after_field.strip_prefix(':')?;
    if ty_slice.starts_with(':') {
        return None;
    }
    Some((field, ty_slice.trim()))
}

/// Parses all single- and multi-line `fn` headers in `src`, extracting parameter types, unwrapped
/// return types (`Result<Ok, Err>` -> `Ok`), and `FnOnce`/`FnMut`/`Fn` closure argument types.
fn parse_fn_headers(src: &str, crate_ident: &str, ctx: &FileImportContext) -> Vec<ParsedFnHeader> {
    let lines: Vec<&str> = src.lines().collect();
    let mut out = Vec::new();
    let mut idx = 0usize;

    while idx < lines.len() {
        let code = strip_line_comment(lines[idx]).trim();
        let Some(fn_pos) = find_keyword_token(code, "fn") else {
            idx += 1;
            continue;
        };
        let after_fn = code[fn_pos + 2..].trim_start();
        let fn_name = take_ident(after_fn);
        if fn_name.is_empty() || is_rust_keyword(fn_name) {
            idx += 1;
            continue;
        }
        let after_name = after_fn[fn_name.len()..].trim_start();
        if !after_name.starts_with('(') && !after_name.starts_with('<') {
            idx += 1;
            continue;
        }

        // Accumulate header lines through opening `{` or `;` past the parameter list.
        let mut combined = String::new();
        let mut body_open_line = None;
        let mut j = idx;
        let mut paren_depth = 0usize;
        let mut saw_params = false;
        while j < lines.len() && j < idx + 20 {
            let line_code = strip_line_comment(lines[j]).trim();
            if !combined.is_empty() {
                combined.push(' ');
            }
            combined.push_str(line_code);
            let mut found_end = false;
            for b in line_code.bytes() {
                match b {
                    b'(' => {
                        paren_depth += 1;
                        saw_params = true;
                    }
                    b')' => paren_depth = paren_depth.saturating_sub(1),
                    b'{' if saw_params && paren_depth == 0 => {
                        body_open_line = Some(j + 1);
                        found_end = true;
                        break;
                    }
                    b';' if saw_params && paren_depth == 0 => {
                        found_end = true;
                        break;
                    }
                    _ => {}
                }
            }
            if found_end {
                break;
            }
            j += 1;
        }

        if let Some(hdr) =
            parse_combined_fn_header(fn_name, body_open_line, &combined, crate_ident, ctx)
        {
            out.push(hdr);
        }
        idx = j + 1;
    }
    out
}

fn parse_combined_fn_header(
    fn_name: &str,
    body_open_line: Option<usize>,
    combined: &str,
    crate_ident: &str,
    ctx: &FileImportContext,
) -> Option<ParsedFnHeader> {
    let fn_pos = find_keyword_token(combined, "fn")?;
    let after_fn = &combined[fn_pos + 2..];
    let name_pos = after_fn.find(fn_name)?;
    let after_name = &after_fn[name_pos + fn_name.len()..];
    // Skip optional generic parameter list `<...>` before `(`, recording generic trait bounds.
    let param_start = find_fn_param_open_paren(after_name)?;
    let generics_str = after_name[..param_start].trim();
    let after_open = &after_name[param_start + 1..];
    let close_rel = find_matching_close_paren(after_open)?;
    let params_str = &after_open[..close_rel];
    let after_params = after_open[close_rel + 1..].trim_start();
    let header_end = after_params.find(['{', ';']).unwrap_or(after_params.len());
    let where_str = after_params[..header_end]
        .split_once(" where ")
        .map_or("", |(_, w)| w);
    let generic_bounds = collect_fn_generic_bounds(generics_str, where_str);

    let mut crate_params = Vec::new();
    let mut non_crate_params = Vec::new();
    let mut closure_param_types = None;
    let mut param_trait_bounds = Vec::new();

    for param in split_top_level_args(params_str) {
        let p = param.trim();
        if p.is_empty() || (p.contains("self") && !p.contains(':')) {
            continue;
        }
        if let Some((lhs, rhs)) = split_param_colon(p) {
            param_trait_bounds.push(extract_param_trait_bounds(rhs, &generic_bounds));
            let var = lhs.trim().strip_prefix("mut ").unwrap_or(lhs.trim()).trim();
            if let Some(cparams) = extract_closure_param_types(rhs, crate_ident, ctx) {
                closure_param_types = Some(cparams);
            } else if !var.is_empty()
                && !is_rust_keyword(var)
                && var.starts_with(|c: char| c.is_ascii_lowercase())
            {
                if let Some(ty) = extract_crate_type_from_type_expr(rhs, crate_ident, ctx) {
                    crate_params.push((var.to_owned(), ty));
                } else if has_explicit_non_crate_type(rhs) {
                    non_crate_params.push(var.to_owned());
                }
            }
        }
    }

    let ret_slice = after_params.strip_prefix("->").map(|ret| {
        let end = ret.find(['{', ';']).unwrap_or(ret.len());
        ret[..end].split(" where ").next().unwrap_or("").trim()
    });
    let return_type =
        ret_slice.and_then(|s| extract_crate_type_from_type_expr(s, crate_ident, ctx));
    let err_return_type =
        ret_slice.and_then(|s| extract_crate_err_type_from_type_expr(s, crate_ident, ctx));

    Some(ParsedFnHeader {
        name: fn_name.to_owned(),
        body_open_line,
        crate_params,
        non_crate_params,
        return_type,
        err_return_type,
        closure_param_types,
        param_trait_bounds,
    })
}

fn collect_fn_generic_bounds<'a>(
    generics_str: &'a str,
    where_str: &'a str,
) -> BTreeMap<&'a str, Vec<String>> {
    let mut map: BTreeMap<&'a str, Vec<String>> = BTreeMap::new();
    let parse_clause = |clause: &'a str, out: &mut BTreeMap<&'a str, Vec<String>>| {
        if let Some((lhs, rhs)) = split_param_colon(clause.trim()) {
            let param = take_ident(lhs.trim());
            if !param.is_empty() && param.starts_with(|c: char| c.is_ascii_uppercase()) {
                let bounds = parse_trait_bound_list(rhs);
                if !bounds.is_empty() {
                    let entry = out.entry(param).or_default();
                    for b in bounds {
                        if !entry.contains(&b) {
                            entry.push(b);
                        }
                    }
                }
            }
        }
    };
    if let Some(inner) = generics_str
        .strip_prefix('<')
        .and_then(|s| s.strip_suffix('>'))
    {
        for part in split_top_level_args(inner) {
            parse_clause(part, &mut map);
        }
    }
    for part in split_top_level_args(where_str) {
        parse_clause(part, &mut map);
    }
    map
}

fn parse_trait_bound_list(rhs: &str) -> Vec<String> {
    let mut out = Vec::new();
    for raw in rhs.split('+') {
        let piece = raw.trim().trim_start_matches('?').trim();
        if piece.is_empty() || piece.starts_with('\'') {
            continue;
        }
        let head = piece
            .split(['<', '('])
            .next()
            .unwrap_or(piece)
            .rsplit("::")
            .next()
            .unwrap_or("")
            .trim();
        let name = take_ident(head);
        if is_semantic_trait_bound(name) && !out.iter().any(|existing| existing == name) {
            out.push(name.to_owned());
        }
    }
    out
}

fn is_semantic_trait_bound(name: &str) -> bool {
    !name.is_empty()
        && name.starts_with(|c: char| c.is_ascii_uppercase())
        && !matches!(
            name,
            "Sized"
                | "Send"
                | "Sync"
                | "Unpin"
                | "Fn"
                | "FnMut"
                | "FnOnce"
                | "AsRef"
                | "Borrow"
                | "Into"
                | "From"
                | "Iterator"
                | "IntoIterator"
        )
}

/// Extracts required trait bounds on one parameter type (`&dyn Print`, `Option<&dyn Print>`,
/// `impl Display + Error`, or `&F` where `F: Format + Print`).
fn extract_param_trait_bounds(
    ty_expr: &str,
    generic_bounds: &BTreeMap<&str, Vec<String>>,
) -> Vec<String> {
    let mut out = Vec::new();
    let mut s = ty_expr.trim();
    loop {
        s = s.trim();
        if let Some(rest) = s.strip_prefix('&') {
            let rest = rest.trim_start();
            let rest = if let Some(after_tick) = rest.strip_prefix('\'') {
                let end = after_tick
                    .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                    .unwrap_or(after_tick.len());
                after_tick[end..].trim_start()
            } else {
                rest
            };
            s = rest.strip_prefix("mut ").unwrap_or(rest).trim_start();
            continue;
        }
        if let Some(open) = s.find('<') {
            let head = s[..open].trim();
            let head_last = head.rsplit("::").next().unwrap_or(head);
            if matches!(head_last, "Option" | "Box" | "Arc" | "Rc")
                && let Some(close) = find_matching_close_angle(&s[open + 1..])
            {
                s = &s[open + 1..open + 1 + close];
                continue;
            }
        }
        break;
    }
    if let Some(rest) = s.strip_prefix("dyn ").or_else(|| s.strip_prefix("impl ")) {
        for tr in parse_trait_bound_list(rest) {
            if !out.contains(&tr) {
                out.push(tr);
            }
        }
    } else {
        let ident = take_ident(s);
        if let Some(bounds) = generic_bounds.get(ident) {
            for tr in bounds {
                if !out.contains(tr) {
                    out.push(tr.clone());
                }
            }
        }
    }
    out
}

/// Extracts a target-crate `Err` type from `Result<Ok, Err>` or nested `Result<Result<_, Err>, _>`.
fn extract_crate_err_type_from_type_expr(
    raw: &str,
    crate_ident: &str,
    ctx: &FileImportContext,
) -> Option<String> {
    let s = raw.trim();
    let open = s.find('<')?;
    let head = s[..open].trim();
    let head_last = head.rsplit("::").next().unwrap_or(head);
    if head_last != "Result" {
        return None;
    }
    let close = find_matching_close_angle(&s[open + 1..])?;
    let inner = &s[open + 1..open + 1 + close];
    let args = split_top_level_args(inner);
    if let Some(first) = args.first()
        && let Some(nested_err) = extract_crate_err_type_from_type_expr(first, crate_ident, ctx)
    {
        return Some(nested_err);
    }
    let err_arg = args.get(1)?;
    extract_crate_type_from_type_expr(err_arg, crate_ident, ctx)
}

fn find_fn_param_open_paren(s: &str) -> Option<usize> {
    let mut angle_depth = 0usize;
    for (idx, b) in s.bytes().enumerate() {
        match b {
            b'<' => angle_depth += 1,
            b'>' => angle_depth = angle_depth.saturating_sub(1),
            b'(' if angle_depth == 0 => return Some(idx),
            _ => {}
        }
    }
    None
}

fn split_param_colon(param: &str) -> Option<(&str, &str)> {
    let bytes = param.as_bytes();
    let mut depth = 0usize;
    for i in 0..bytes.len() {
        match bytes[i] {
            b'(' | b'[' | b'<' => depth += 1,
            b')' | b']' | b'>' => depth = depth.saturating_sub(1),
            b':' if depth == 0
                && (i == 0 || bytes[i - 1] != b':')
                && (i + 1 >= bytes.len() || bytes[i + 1] != b':') =>
            {
                return Some((&param[..i], param[i + 1..].trim()));
            }
            _ => {}
        }
    }
    None
}

fn split_top_level_args(s: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (idx, b) in s.bytes().enumerate() {
        match b {
            b'(' | b'[' | b'<' | b'{' => depth += 1,
            b')' | b']' | b'>' | b'}' => depth = depth.saturating_sub(1),
            b',' if depth == 0 => {
                parts.push(s[start..idx].trim());
                start = idx + 1;
            }
            _ => {}
        }
    }
    let tail = s[start..].trim();
    if !tail.is_empty() {
        parts.push(tail);
    }
    parts
}

/// Extracts target-crate argument types from a closure parameter type such as
/// `impl FnOnce(&ProjectAt<'_>, &mut TiesEditing<'_>) -> Result<T, E>`.
fn extract_closure_param_types(
    ty_expr: &str,
    crate_ident: &str,
    ctx: &FileImportContext,
) -> Option<Vec<Option<String>>> {
    for kw in ["FnOnce(", "FnMut(", "Fn("] {
        if let Some(pos) = ty_expr.find(kw) {
            let after_open = &ty_expr[pos + kw.len()..];
            let close = find_matching_close_paren(after_open)?;
            let args_str = &after_open[..close];
            let parsed: Vec<Option<String>> = split_top_level_args(args_str)
                .into_iter()
                .map(|arg| extract_crate_type_from_type_expr(arg, crate_ident, ctx))
                .collect();
            if parsed.iter().any(Option::is_some) {
                return Some(parsed);
            }
        }
    }
    None
}

/// Unwraps reference/wrapper types (`&`, `&mut`, `Result<Ok, Err>`, `Option<T>`, `Arc<T>`,
/// `Box<T>`, `Rc<T>`, `Vec<T>`) to extract the primary target-crate type name, ignoring `Result`'s
/// `Err` parameter so `Result<Vec<Finding>, Unresolved>` does not resolve to `Unresolved`.
fn extract_crate_type_from_type_expr(
    raw: &str,
    crate_ident: &str,
    ctx: &FileImportContext,
) -> Option<String> {
    let mut s = raw.trim();
    loop {
        s = s.trim();
        if let Some(rest) = s.strip_prefix('&') {
            let rest = rest.trim_start();
            let rest = if let Some(after_tick) = rest.strip_prefix('\'') {
                let end = after_tick
                    .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                    .unwrap_or(after_tick.len());
                after_tick[end..].trim_start()
            } else {
                rest
            };
            s = rest.strip_prefix("mut ").unwrap_or(rest).trim_start();
            continue;
        }
        if let Some(rest) = s.strip_prefix("dyn ") {
            s = rest.trim_start();
            continue;
        }
        if let Some(rest) = s.strip_prefix("impl ") {
            s = rest.trim_start();
            continue;
        }
        // Unwrap generic containers (`Result<Ok, Err>` -> `Ok`, `Option<T>` -> `T`, etc.).
        if let Some(open) = s.find('<') {
            let head = s[..open].trim();
            let head_last = head.rsplit("::").next().unwrap_or(head);
            if matches!(
                head_last,
                "Result" | "Option" | "Arc" | "Box" | "Rc" | "Vec" | "Stored"
            ) && let Some(close) = find_matching_close_angle(&s[open + 1..])
            {
                let inner = &s[open + 1..open + 1 + close];
                let first_arg = split_top_level_args(inner).into_iter().next()?;
                s = first_arg.trim();
                continue;
            }
        }
        break;
    }

    // Check `crate_ident::Type` or `crate_ident::sub::Type`.
    let qualified_prefix = format!("{crate_ident}::");
    if let Some(after) = s.strip_prefix(&qualified_prefix) {
        let seg = take_ident(after);
        if seg.starts_with(|c: char| c.is_ascii_uppercase()) {
            return Some(seg.to_owned());
        }
    }
    let head = take_ident(s);
    ctx.imported_types.get(head).cloned()
}

fn find_matching_close_angle(s: &str) -> Option<usize> {
    let mut depth = 1usize;
    for (idx, b) in s.bytes().enumerate() {
        match b {
            b'<' => depth += 1,
            b'>' => {
                depth -= 1;
                if depth == 0 {
                    return Some(idx);
                }
            }
            _ => {}
        }
    }
    None
}

/// Returns true when `ty_slice` names a concrete non-primitive `PascalCase` type (such as
/// `ProjectAt`, `RepoDir`, or `Design`) so dot-method calls directly on that variable are not
/// misattributed to an unrelated crate's wildcard trait import.
fn has_explicit_non_crate_type(ty_slice: &str) -> bool {
    let end = ty_slice
        .find([',', ')', '=', '{', ';'])
        .unwrap_or(ty_slice.len());
    let span = ty_slice[..end].trim();
    if span.is_empty() || span.starts_with('"') || (span.starts_with('\'') && !span.contains(' ')) {
        return false;
    }
    let bytes = span.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_uppercase() && (i == 0 || !is_ident_byte(bytes[i - 1])) {
            let ident = take_ident(&span[i..]);
            if ident.len() >= 2
                && !matches!(
                    ident,
                    "Option"
                        | "Result"
                        | "Vec"
                        | "Box"
                        | "Arc"
                        | "Rc"
                        | "Self"
                        | "String"
                        | "Path"
                        | "PathBuf"
                )
            {
                return true;
            }
            i += ident.len();
            continue;
        }
        i += 1;
    }
    false
}

/// Pushes a closure binding frame when `code` invokes a known callback helper (e.g.
/// `open(base, |rows| ...)` or `wrote(&tree, by, |rows| { ... })`) or a method like
/// `ours.and_then(|ours| ...)`.
fn push_closure_frame_if_any(
    code: &str,
    brace_depth: usize,
    opens_block: bool,
    ctx: &FileImportContext,
    crate_flow: &CrateDataflow,
    scope: &mut FnScope,
) {
    let Some(bar_open) = code.find('|') else {
        return;
    };
    let rest = &code[bar_open + 1..];
    let Some(bar_close) = rest.find('|') else {
        return;
    };
    let raw_params = &rest[..bar_close];
    let param_names: Vec<&str> = raw_params
        .split(',')
        .map(|p| {
            let p = p.trim();
            let p = p.strip_prefix("mut ").unwrap_or(p).trim();
            take_ident(p)
        })
        .collect();
    if param_names.is_empty() {
        return;
    }

    let before_bar = code[..bar_open].trim_end();
    let mut bindings = BTreeMap::new();

    // Case 1: explicit closure parameter type annotations `|ours: &TiesTable|`.
    for raw_p in raw_params.split(',') {
        if let Some((lhs, rhs)) = split_param_colon(raw_p.trim()) {
            let var = take_ident(lhs.trim().strip_prefix("mut ").unwrap_or(lhs.trim()).trim());
            if !var.is_empty()
                && !is_rust_keyword(var)
                && let Some(ty) = extract_crate_type_from_type_expr(rhs, "", ctx)
            {
                bindings.insert(var.to_owned(), ty);
            }
        }
    }

    // Case 2: call to a helper with known closure parameter types (`open(base, |rows| ...)`,
    // `crate::trees::wrote(&tree, by, |rows| ...)`).
    if bindings.is_empty()
        && let Some(callee) = enclosing_call_name(before_bar)
        && let Some(cparams) = ctx
            .file_closure_params
            .get(callee)
            .or_else(|| crate_flow.closure_params.get(callee))
    {
        for (p_name, opt_ty) in param_names.iter().zip(cparams.iter()) {
            if let Some(ty) = opt_ty
                && !p_name.is_empty()
                && *p_name != "_"
                && !is_rust_keyword(p_name)
            {
                bindings.insert((*p_name).to_owned(), ty.clone());
            }
        }
    }

    // Case 3: monadic combinator on a crate-typed receiver (`ours.and_then(|ours| ...)` / `.map(|x| ...)`).
    if bindings.is_empty()
        && let Some(dot_pos) = before_bar.rfind('.')
    {
        let method = take_ident(&before_bar[dot_pos + 1..]);
        if matches!(method, "and_then" | "map" | "inspect")
            && let Some(recv_ty) =
                resolve_dot_receiver_type(&before_bar[..dot_pos], ctx, crate_flow, Some(scope))
            && let Some(&first_param) = param_names.first()
            && !first_param.is_empty()
            && first_param != "_"
            && !is_rust_keyword(first_param)
        {
            bindings.insert(first_param.to_owned(), recv_ty);
        }
    }

    if !bindings.is_empty() {
        scope.closure_frames.push(ClosureFrame {
            exit_depth: opens_block.then_some(brace_depth),
            var_types: bindings,
        });
    }
}

/// Finds the enclosing callee identifier before `|` in `foo(a, b, |x| ...)` -> `Some("foo")`.
fn enclosing_call_name(before_bar: &str) -> Option<&str> {
    let bytes = before_bar.as_bytes();
    let mut depth = 0usize;
    for i in (0..bytes.len()).rev() {
        match bytes[i] {
            b')' => depth += 1,
            b'(' => {
                if depth == 0 {
                    return ident_before(before_bar, i);
                }
                depth -= 1;
            }
            _ => {}
        }
    }
    None
}

/// Pushes a scoped binding frame for `if let Err(v) = expr`, `if let Ok(v)/Some(v) = expr`,
/// local enum tuple-variant patterns `Enum::Variant(v) =>`, and `for pat in expr`.
#[expect(
    clippy::too_many_arguments,
    reason = "pattern binding resolves local, cross-file, and design-hint types"
)]
fn push_pattern_frame_if_any(
    code: &str,
    brace_depth: usize,
    opens_block: bool,
    crate_ident: &str,
    ctx: &FileImportContext,
    crate_flow: &CrateDataflow,
    hints: &TargetApiHints,
    scope: &mut FnScope,
) {
    let mut bindings = BTreeMap::new();

    // 1. `if let Err(v) = expr` / `if let Ok(v) = expr` / `if let Some(v) = expr`.
    if let Some(if_pos) = find_keyword_token(code, "if") {
        let after_if = code[if_pos + 2..].trim_start();
        if let Some(after_let) = after_if.strip_prefix("let ")
            && let Some((pat, rhs)) = after_let.split_once('=')
        {
            let pat = pat.trim();
            let rhs = rhs.trim_end_matches('{').trim();
            if let Some(var) = extract_wrapped_pat_ident(pat, "Err") {
                if let Some(ty) = infer_expr_crate_err_type(rhs, ctx, crate_flow) {
                    bindings.insert(var.to_owned(), ty);
                }
            } else if let Some(var) = extract_wrapped_pat_ident(pat, "Ok")
                .or_else(|| extract_wrapped_pat_ident(pat, "Some"))
                && let Some(ty) =
                    infer_expr_crate_type(rhs, crate_ident, ctx, crate_flow, hints, scope)
            {
                bindings.insert(var.to_owned(), ty);
            }
        }
    }

    // 2. Local enum tuple-variant match arm / pattern: `CodeFileName::Row(file) => ...`.
    for ((enum_name, variant), ty) in &ctx.enum_tuple_variants {
        let needle = format!("{enum_name}::{variant}(");
        if let Some(pos) = code.find(&needle) {
            let after = &code[pos + needle.len()..];
            if let Some(close) = find_matching_close_paren(after) {
                let raw = after[..close].trim();
                let var = take_ident(
                    raw.strip_prefix("ref ")
                        .or_else(|| raw.strip_prefix("mut "))
                        .unwrap_or(raw)
                        .trim(),
                );
                if var.len() >= 2
                    && var.starts_with(|c: char| c.is_ascii_lowercase())
                    && !is_rust_keyword(var)
                {
                    bindings.insert(var.to_owned(), ty.clone());
                }
            }
        }
    }

    // 3. `for pat in expr {` where `expr` calls a method yielding a known target-crate item type
    //    (e.g. `for (key, link) in self.ties.design_notes()` -> `link: Link`).
    if let Some(after_for) = code.strip_prefix("for ")
        && let Some((pat, rhs)) = after_for.split_once(" in ")
    {
        let rhs_clean = rhs.trim_end_matches('{').trim();
        let pat_trim = pat.trim();
        let vars: Vec<&str> =
            if let Some(inner) = pat_trim.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
                split_top_level_args(inner)
                    .into_iter()
                    .map(|p| take_ident(p.trim().strip_prefix("mut ").unwrap_or(p.trim()).trim()))
                    .collect()
            } else {
                vec![take_ident(
                    pat_trim.strip_prefix("mut ").unwrap_or(pat_trim).trim(),
                )]
            };
        if let Some(item_ty) = infer_iter_item_type(rhs_clean, hints)
            && let Some(&target_var) = vars.last()
            && target_var.len() >= 2
            && target_var.starts_with(|c: char| c.is_ascii_lowercase())
            && !is_rust_keyword(target_var)
        {
            bindings.insert(target_var.to_owned(), item_ty);
        }
    }

    if !bindings.is_empty() {
        scope.closure_frames.push(ClosureFrame {
            exit_depth: opens_block.then_some(brace_depth),
            var_types: bindings,
        });
    }
}

fn extract_wrapped_pat_ident<'a>(pat: &'a str, wrapper: &str) -> Option<&'a str> {
    let prefix = format!("{wrapper}(");
    let inside = pat.strip_prefix(&prefix)?.strip_suffix(')')?.trim();
    let cleaned = inside
        .strip_prefix("ref mut ")
        .or_else(|| inside.strip_prefix("mut "))
        .or_else(|| inside.strip_prefix("ref "))
        .unwrap_or(inside)
        .trim();
    let var = take_ident(cleaned);
    (var.len() >= 2
        && var.starts_with(|c: char| c.is_ascii_lowercase())
        && !is_rust_keyword(var)
        && cleaned[var.len()..].trim().is_empty())
    .then_some(var)
}

fn infer_expr_crate_err_type(
    expr: &str,
    ctx: &FileImportContext,
    crate_flow: &CrateDataflow,
) -> Option<String> {
    let expr = expr
        .trim()
        .trim_end_matches(';')
        .trim_end_matches('?')
        .trim();
    for (helper, ty) in ctx
        .file_fn_err_returns
        .iter()
        .chain(crate_flow.fn_err_returns.iter())
    {
        if expr_calls_word(expr, helper) {
            return Some(ty.clone());
        }
    }
    None
}

fn infer_iter_item_type(expr: &str, hints: &TargetApiHints) -> Option<String> {
    let trimmed = expr
        .trim()
        .trim_end_matches('?')
        .trim_end_matches(')')
        .trim();
    let open = expr.rfind('(')?;
    let callee = expr[..open].trim_end();
    let method = ident_before(callee, callee.len())?;
    let _ = trimmed;
    hints.unique_iter_item(method).map(ToOwned::to_owned)
}

/// Updates function-local bindings from `let` declarations, tuple destructuring, enum patterns,
/// and local closure definitions on `code` without cloning lookup maps.
fn update_fn_scope_bindings(
    code: &str,
    crate_ident: &str,
    ctx: &FileImportContext,
    crate_flow: &CrateDataflow,
    hints: &TargetApiHints,
    scope: &mut FnScope,
) {
    // Enum destructuring pattern (`if let TiesMerged::Met(meeting) = ...`, `TiesMerged::Met(met) =>`).
    for local in ctx.imported_types.keys() {
        let prefix = format!("{local}::");
        let mut start = 0;
        while let Some(pos) = code[start..].find(&prefix) {
            let abs = start + pos;
            let before_ok = abs == 0 || !is_ident_byte(code.as_bytes()[abs - 1]);
            start = abs + prefix.len();
            if !before_ok {
                continue;
            }
            let variant = take_ident(&code[start..]);
            if variant.starts_with(|c: char| c.is_ascii_uppercase()) {
                let after_var = code[start + variant.len()..].trim_start();
                if let Some(inside) = after_var.strip_prefix('(') {
                    let candidate = inside
                        .trim_start()
                        .strip_prefix("mut ")
                        .unwrap_or(inside.trim_start());
                    let bound = take_ident(candidate);
                    let after_bound = candidate[bound.len()..].trim_start();
                    if bound.len() >= 2
                        && bound.starts_with(|c: char| c.is_ascii_lowercase())
                        && !is_rust_keyword(bound)
                        && after_bound.starts_with(')')
                    {
                        scope.crate_receivers.insert(bound.to_owned());
                    }
                }
            }
        }
    }

    let Some(rest) = code.strip_prefix("let ") else {
        return;
    };
    let Some((lhs, rhs)) = rest.split_once('=') else {
        return;
    };
    let lhs = lhs.trim();
    let rhs = rhs.trim();

    // Tuple destructuring: `let (a, b, c) = (expr_a, expr_b, expr_c);` or `let (changed, rows) = open(...);`.
    if let Some(inner_lhs) = lhs.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
        let vars: Vec<&str> = split_top_level_args(inner_lhs)
            .into_iter()
            .map(|p| take_ident(p.trim().strip_prefix("mut ").unwrap_or(p.trim()).trim()))
            .collect();
        let rhs_clean = rhs.trim_end_matches(';').trim();
        if let Some(inner_rhs) = rhs_clean
            .strip_prefix('(')
            .and_then(|s| s.strip_suffix(')'))
        {
            let exprs = split_top_level_args(inner_rhs);
            for (var, expr) in vars.iter().zip(exprs.iter()) {
                bind_local_from_expr(var, expr.trim(), crate_ident, ctx, crate_flow, hints, scope);
            }
        } else {
            for var in vars {
                if !var.is_empty() && var != "_" && !is_rust_keyword(var) {
                    scope.var_types.remove(var);
                    scope.non_crate_vars.insert(var.to_owned());
                }
            }
        }
        return;
    }

    // Single variable binding: `let [mut] var [: Type] = rhs`.
    let (var_part, explicit_ty) = match split_param_colon(lhs) {
        Some((v, t)) => (v.trim(), Some(t.trim())),
        None => (lhs, None),
    };
    let var = take_ident(var_part.strip_prefix("mut ").unwrap_or(var_part).trim());
    if var.len() < 2 || !var.starts_with(|c: char| c.is_ascii_lowercase()) || is_rust_keyword(var) {
        return;
    }

    // Local closure returning a known crate type: `let table = |blob| repository.ties_of(...);`.
    if rhs.starts_with('|') || rhs.starts_with("move |") {
        if let Some(bar2) = rhs
            .find('|')
            .and_then(|b1| rhs[b1 + 1..].find('|').map(|b2| b1 + 1 + b2))
        {
            let body = rhs[bar2 + 1..].trim();
            if let Some(ty) =
                infer_expr_crate_type(body, crate_ident, ctx, crate_flow, hints, scope)
            {
                scope.local_callables.insert(var.to_owned(), ty);
            }
        }
        return;
    }

    if let Some(ty_str) = explicit_ty {
        if let Some(ty) = extract_crate_type_from_type_expr(ty_str, crate_ident, ctx) {
            scope.non_crate_vars.remove(var);
            scope.var_types.insert(var.to_owned(), ty);
            return;
        }
        if has_explicit_non_crate_type(ty_str) {
            scope.var_types.remove(var);
            scope.non_crate_vars.insert(var.to_owned());
            return;
        }
    }

    bind_local_from_expr(var, rhs, crate_ident, ctx, crate_flow, hints, scope);
}

fn bind_local_from_expr(
    var: &str,
    expr: &str,
    crate_ident: &str,
    ctx: &FileImportContext,
    crate_flow: &CrateDataflow,
    hints: &TargetApiHints,
    scope: &mut FnScope,
) {
    if var.len() < 2 || !var.starts_with(|c: char| c.is_ascii_lowercase()) || is_rust_keyword(var) {
        return;
    }
    if let Some(ty) = infer_expr_crate_type(expr, crate_ident, ctx, crate_flow, hints, scope) {
        scope.non_crate_vars.remove(var);
        scope.var_types.insert(var.to_owned(), ty);
        return;
    }
    // Check chained method call on a known crate receiver (`let merged = ours.merged(...);`).
    if starts_with_known_crate_receiver(expr, scope) {
        scope.non_crate_vars.remove(var);
        scope.crate_receivers.insert(var.to_owned());
        return;
    }
    // Any `let x = self.<non_crate_helper>(...)` or `let x = <non_crate_var>.<method>(...)`
    // marks `x` as non-crate so `let design = self.design(); design.parts()` does not leak.
    if starts_with_self_or_non_crate(expr, ctx, scope) {
        scope.var_types.remove(var);
        scope.non_crate_vars.insert(var.to_owned());
    }
}

fn infer_expr_crate_type(
    expr: &str,
    crate_ident: &str,
    ctx: &FileImportContext,
    crate_flow: &CrateDataflow,
    hints: &TargetApiHints,
    scope: &FnScope,
) -> Option<String> {
    let expr = expr
        .trim()
        .trim_end_matches(';')
        .trim_end_matches('?')
        .trim();
    if let Some(ty) = match_leading_crate_type(expr, crate_ident, ctx) {
        return Some(ty);
    }
    // Turbofish parse/read returning a known target-crate type (`text.parse::<FileAt>()`).
    if let Some(pos) = expr.find("::<")
        && let Some(close) = find_matching_close_angle(&expr[pos + 3..])
    {
        let ty_arg = &expr[pos + 3..pos + 3 + close];
        if let Some(ty) = extract_crate_type_from_type_expr(ty_arg, crate_ident, ctx) {
            return Some(ty);
        }
    }
    // Dot-method call on a known target-crate receiver whose `.fair` op return type is unique
    // (e.g. `meeting.marked(...)` -> `MarkedTable`, `now.merged(...).standing(...)` -> `TiesTable`).
    if starts_with_known_crate_receiver(expr, scope)
        && expr.ends_with(')')
        && let Some(open) = find_matching_open_paren(expr)
        && let Some(method) = ident_before(&expr[..open], open)
        && let Some(ret_ty) = hints.unique_return(method)
    {
        return Some(ret_ty.to_owned());
    }
    // Check direct or method call with strict word boundary: `foo(...)` or `x.foo(...)`.
    for (helper, ty) in scope
        .local_callables
        .iter()
        .chain(ctx.file_fn_returns.iter())
        .chain(crate_flow.fn_returns.iter())
    {
        if expr_calls_word(expr, helper) {
            return Some(ty.clone());
        }
    }
    None
}

/// Checks whether `expr` invokes `callee(` at a strict identifier word boundary (so `read(` never
/// matches `unread(` or `thread(`).
fn expr_calls_word(expr: &str, callee: &str) -> bool {
    if callee.is_empty() {
        return false;
    }
    let bytes = expr.as_bytes();
    let mut start = 0;
    while let Some(pos) = expr[start..].find(callee) {
        let abs = start + pos;
        let after = abs + callee.len();
        let before_ok = abs == 0 || !is_ident_byte(bytes[abs - 1]);
        let after_ok = is_call_suffix(&expr[after..]);
        if before_ok && after_ok {
            return true;
        }
        start = after;
    }
    false
}

fn starts_with_known_crate_receiver(expr: &str, scope: &FnScope) -> bool {
    let trimmed = expr.trim_start_matches(['(', '&', '*']);
    let head = take_ident(trimmed);
    !head.is_empty()
        && trimmed[head.len()..].starts_with('.')
        && (scope.lookup_var_type(head).is_some() || scope.is_crate_receiver(head))
}

fn starts_with_self_or_non_crate(expr: &str, ctx: &FileImportContext, scope: &FnScope) -> bool {
    let trimmed = expr.trim_start_matches(['(', '&', '*']);
    let head = take_ident(trimmed);
    if head.is_empty() || !trimmed[head.len()..].starts_with('.') {
        return false;
    }
    head == "self" || scope.is_non_crate_var(head) || ctx.non_crate_fields.contains(head)
}

/// Matches a leading `Type::` or `crate_ident::Type::` constructor on the RHS of a `let` binding.
fn match_leading_crate_type(
    rhs: &str,
    crate_ident: &str,
    ctx: &FileImportContext,
) -> Option<String> {
    let rhs = rhs.trim_start_matches(['(', '&']);
    let qualified_prefix = format!("{crate_ident}::");
    if let Some(after) = rhs.strip_prefix(&qualified_prefix) {
        let seg = take_ident(after);
        if seg.starts_with(|c: char| c.is_ascii_uppercase()) && after[seg.len()..].starts_with("::")
        {
            return Some(seg.to_owned());
        }
    }
    let first = take_ident(rhs);
    if rhs[first.len()..].starts_with("::")
        && let Some(orig) = ctx.imported_types.get(first)
    {
        return Some(orig.clone());
    }
    None
}

/// Joins up to 4 preceding continuation lines when `code` begins with `.` (such as
/// `self\n    .ties_at()?\n    .findings()`) so dot-method receiver resolution handles multi-line
/// method chains.
fn build_multiline_chain_prefix(lines: &[&str], idx: usize, code: &str) -> Option<String> {
    if !code.starts_with('.') || idx == 0 {
        return None;
    }
    let mut parts: Vec<&str> = Vec::new();
    let mut j = idx;
    while j > 0 && parts.len() < 4 {
        j -= 1;
        let prev = strip_line_comment(lines[j]).trim();
        if prev.is_empty() {
            continue;
        }
        parts.push(prev);
        if !prev.starts_with('.') {
            break;
        }
    }
    if parts.is_empty() {
        return None;
    }
    parts.reverse();
    Some(parts.join(""))
}

/// Detects `impl ... <CrateTrait> for ...` so `self.<method>()` is only attributed inside an
/// actual trait implementation of a target-crate trait.
fn detect_crate_trait_impl(
    code: &str,
    crate_ident: &str,
    ctx: &FileImportContext,
) -> Option<String> {
    let impl_pos = find_keyword_token(code, "impl")?;
    let for_pos = find_keyword_token(code, "for")?;
    if for_pos <= impl_pos {
        return None;
    }
    let between = code[impl_pos + 4..for_pos].trim();
    extract_crate_type_from_type_expr(between, crate_ident, ctx)
}

/// Analyzes one non-comment, non-`use` line of a consumer file, updating `api_refs` and returning a
/// prioritized `CallerCandidate` if the line references the target crate's API.
#[expect(
    clippy::too_many_arguments,
    reason = "line analysis reads immutable context, flow, hints, and scope"
)]
fn analyze_consumer_line(
    path: &RepoPath,
    line_no: usize,
    trimmed: &str,
    code: &str,
    chain_prefix: Option<&str>,
    crate_ident: &str,
    ctx: &FileImportContext,
    crate_flow: &CrateDataflow,
    hints: &TargetApiHints,
    scope: Option<&FnScope>,
    active_trait_impl: Option<&str>,
    api_refs: &mut BTreeMap<String, BTreeSet<String>>,
) -> Option<CallerCandidate> {
    let mut call_sigs: Vec<String> = Vec::new();
    let mut ref_sigs: Vec<String> = Vec::new();
    let mut matched_any = false;

    if line_mentions_token(code, crate_ident) {
        matched_any = true;
        collect_qualified_members(code, crate_ident, api_refs, &mut call_sigs, &mut ref_sigs);
    }

    for (local, orig) in &ctx.imported_types {
        if line_mentions_token(code, local) {
            matched_any = true;
            let found_member =
                collect_type_members(code, local, orig, api_refs, &mut call_sigs, &mut ref_sigs);
            if !found_member {
                ref_sigs.push(format!("ref:{orig}"));
            }
        }
    }

    for (local, orig) in &ctx.imported_lower {
        if let Some(sig) = detect_lower_call(code, local, orig) {
            matched_any = true;
            api_refs.entry(orig.clone()).or_default();
            call_sigs.push(sig);
        }
    }

    collect_dot_method_calls(
        code,
        chain_prefix,
        crate_ident,
        ctx,
        crate_flow,
        hints,
        scope,
        active_trait_impl,
        api_refs,
        &mut call_sigs,
    );

    if !call_sigs.is_empty() {
        dedup_preserve_order(&mut call_sigs);
        return Some(CallerCandidate {
            path: path.clone(),
            line_no,
            trimmed: trimmed.to_owned(),
            tier: CandidateTier::Call,
            sig_keys: call_sigs,
        });
    }
    if matched_any {
        if ref_sigs.is_empty() {
            ref_sigs.push(format!("ref:{crate_ident}"));
        } else {
            dedup_preserve_order(&mut ref_sigs);
        }
        return Some(CallerCandidate {
            path: path.clone(),
            line_no,
            trimmed: trimmed.to_owned(),
            tier: CandidateTier::TypeRef,
            sig_keys: ref_sigs,
        });
    }
    None
}

/// Collects trait bounds required on target-crate types from a single consumer source line:
/// container keys (`BTreeMap`/`BTreeSet`/`HashMap`/`HashSet`), `as &dyn Trait` casts,
/// `<T as Trait>::`, explicit trait-qualified calls (`OwnWords::words`, `Display::fmt`, etc.),
/// turbofish calls (`read::<T>`, `parse::<T>`, `from_str::<T>`), associated trait calls
/// (`T::default()`, `T::from_str(...)`, `T::clone(...)`), consumer helper calls with known generic
/// or `dyn` parameter trait bounds (`file_as`, `store`, etc.), and format/macro/method usages.
#[expect(
    clippy::too_many_lines,
    reason = "checks all syntactic forms that demand trait bounds on a single Rust line"
)]
fn collect_line_trait_bounds(
    code: &str,
    crate_ident: &str,
    ctx: &FileImportContext,
    crate_flow: &CrateDataflow,
    scope: Option<&FnScope>,
    trait_bounds: &mut BTreeMap<String, BTreeSet<String>>,
) {
    // 1. Container key bounds anywhere on the line (`BTreeSet<TieRole>`, `HashMap<FileAt, _>`).
    collect_container_key_bounds(code, crate_ident, ctx, trait_bounds);

    // 2. Explicit `<T as Trait>::` UFCS calls.
    collect_ufcs_trait_bounds(code, crate_ident, ctx, trait_bounds);

    // 3. Explicit `expr as &dyn Trait` / `expr as dyn Trait` casts (`ties as &dyn Print`).
    collect_dyn_cast_trait_bounds(code, crate_ident, ctx, crate_flow, scope, trait_bounds);

    // 4. Turbofish calls requiring a trait on the type argument (`read::<T>`, `parse::<T>`, etc.).
    for (callee, tr) in [
        ("read::<", "Format"),
        ("read_as::<", "Format"),
        ("read_bytes::<", "Format"),
        ("parse::<", "FromStr"),
        ("from_str::<", "Deserialize"),
        ("from_slice::<", "Deserialize"),
        ("from_value::<", "Deserialize"),
        ("from_reader::<", "Deserialize"),
    ] {
        let mut start = 0;
        while let Some(pos) = code[start..].find(callee) {
            let abs = start + pos;
            let before_ok = abs == 0 || !is_ident_byte(code.as_bytes()[abs - 1]);
            start = abs + callee.len();
            if !before_ok {
                continue;
            }
            if let Some(close) = find_matching_close_angle(&code[start..]) {
                let ty_arg = &code[start..start + close];
                if let Some(ty) = extract_crate_type_from_type_expr(ty_arg, crate_ident, ctx) {
                    trait_bounds.entry(ty).or_default().insert(tr.to_owned());
                }
            }
        }
    }

    // 5. Associated trait calls directly on target-crate types (`T::default()`, `T::from_str(...)`, `T::clone(...)`).
    for (method, tr) in [
        ("::default(", "Default"),
        ("::from_str(", "FromStr"),
        ("::clone(", "Clone"),
        ("::read_bytes(", "Format"),
    ] {
        let mut start = 0;
        while let Some(pos) = code[start..].find(method) {
            let abs = start + pos;
            start = abs + method.len();
            let before = code[..abs].trim_end();
            if let Some(ty_ident) = ident_before(before, before.len())
                && let Some(ty) = resolve_direct_crate_type_name(ty_ident, crate_ident, ctx)
            {
                trait_bounds.entry(ty).or_default().insert(tr.to_owned());
            }
        }
    }

    // 6. Explicit trait-qualified calls (`OwnWords::words(x)`, `Display::fmt(x, f)`, etc.).
    for (qualified, tr) in [
        ("OwnWords::words(", "OwnWords"),
        ("Words::words(", "Words"),
        ("Word::word(", "Word"),
        ("Display::fmt(", "Display"),
        ("Debug::fmt(", "Debug"),
        ("FromStr::from_str(", "FromStr"),
        ("Format::read(", "Format"),
        ("Print::print(", "Print"),
        ("TypedText::render(", "TypedText"),
        ("Error::source(", "Error"),
        ("Serialize::serialize(", "Serialize"),
        ("Deserialize::deserialize(", "Deserialize"),
    ] {
        let mut start = 0;
        while let Some(pos) = code[start..].find(qualified) {
            let abs = start + pos;
            let before_ok = abs == 0 || !is_ident_byte(code.as_bytes()[abs - 1]);
            start = abs + qualified.len();
            if !before_ok {
                continue;
            }
            if let Some(close) = find_matching_close_paren(&code[start..]) {
                let args = split_top_level_args(&code[start..start + close]);
                if let Some(first_arg) = args.first()
                    && let Some(ty) = resolve_value_expr_crate_type(
                        first_arg,
                        crate_ident,
                        ctx,
                        crate_flow,
                        scope,
                    )
                {
                    trait_bounds.entry(ty).or_default().insert(tr.to_owned());
                }
            }
        }
    }

    // 7. Consumer helper calls with known generic / `dyn Trait` parameter bounds (`file_as`, `store`, etc.).
    collect_callee_param_trait_bounds(code, crate_ident, ctx, crate_flow, scope, trait_bounds);

    // 8. Common trait-requiring single-argument wrappers (`text(x)`, `Plainly(x)`, `said!(x)`, `serde_json::to_*(x)`).
    for (callee, tr) in [
        ("text(", "Display"),
        ("Plainly(", "TypedText"),
        ("said!(", "TypedText"),
        ("to_string(", "Serialize"),
        ("to_vec(", "Serialize"),
        ("to_value(", "Serialize"),
    ] {
        let mut start = 0;
        while let Some(pos) = code[start..].find(callee) {
            let abs = start + pos;
            let before_ok = abs == 0 || !is_ident_byte(code.as_bytes()[abs - 1]);
            start = abs + callee.len();
            if !before_ok {
                continue;
            }
            // Skip `.to_string(` (method call handled separately below) and `serde_json::to_*` requires `::`.
            let before_trim = code[..abs].trim_end();
            if matches!(callee, "to_string(" | "to_vec(" | "to_value(")
                && !before_trim.ends_with("serde_json::")
            {
                continue;
            }
            if callee == "text(" && before_trim.ends_with('.') {
                continue;
            }
            if let Some(close) = find_matching_close_paren(&code[start..]) {
                let args = split_top_level_args(&code[start..start + close]);
                if let Some(first_arg) = args.first()
                    && let Some(ty) = resolve_value_expr_crate_type(
                        first_arg,
                        crate_ident,
                        ctx,
                        crate_flow,
                        scope,
                    )
                {
                    trait_bounds.entry(ty).or_default().insert(tr.to_owned());
                }
            }
        }
    }

    // 9. Dot-method trait calls on resolved target-crate receivers (`.to_string()`, `.word()`, `.words()`, `.print(`, `.clone()`).
    for (suffix, tr) in [
        (".to_string(", "Display"),
        (".word(", "Word"),
        (".words(", "OwnWords"),
        (".print(", "Print"),
        (".clone(", "Clone"),
    ] {
        let mut start = 0;
        while let Some(pos) = code[start..].find(suffix) {
            let abs = start + pos;
            start = abs + suffix.len();
            let before = &code[..abs];
            if let Some(ty) = resolve_dot_receiver_type(before, ctx, crate_flow, scope) {
                trait_bounds.entry(ty).or_default().insert(tr.to_owned());
            }
        }
    }

    // 10. Format-string interpolation `{var}`, `{}`, `{:?}` inside `format!` / `write!` / `writeln!`.
    collect_format_string_trait_bounds(code, crate_ident, ctx, crate_flow, scope, trait_bounds);
}

fn collect_ufcs_trait_bounds(
    code: &str,
    crate_ident: &str,
    ctx: &FileImportContext,
    trait_bounds: &mut BTreeMap<String, BTreeSet<String>>,
) {
    let mut start = 0;
    while let Some(pos) = code[start..].find(" as ") {
        let abs = start + pos;
        start = abs + 4;
        let Some(open) = code[..abs].rfind('<') else {
            continue;
        };
        let ty_part = code[open + 1..abs].trim();
        let Some(close_rel) = code[start..].find(">::") else {
            continue;
        };
        let trait_part = code[start..start + close_rel].trim();
        let tr_last = trait_part.rsplit("::").next().unwrap_or(trait_part);
        let tr_name = take_ident(tr_last);
        if is_semantic_trait_bound(tr_name)
            && let Some(ty) = extract_crate_type_from_type_expr(ty_part, crate_ident, ctx)
        {
            trait_bounds
                .entry(ty)
                .or_default()
                .insert(tr_name.to_owned());
        }
    }
}

fn collect_dyn_cast_trait_bounds(
    code: &str,
    crate_ident: &str,
    ctx: &FileImportContext,
    crate_flow: &CrateDataflow,
    scope: Option<&FnScope>,
    trait_bounds: &mut BTreeMap<String, BTreeSet<String>>,
) {
    for needle in [" as &dyn ", " as &mut dyn ", " as dyn "] {
        let mut start = 0;
        while let Some(pos) = code[start..].find(needle) {
            let abs = start + pos;
            start = abs + needle.len();
            let tr_tail = code[start..].trim_start();
            let tr_last = tr_tail
                .split(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != ':')
                .next()
                .unwrap_or("")
                .rsplit("::")
                .next()
                .unwrap_or("");
            let tr_name = take_ident(tr_last);
            if !is_semantic_trait_bound(tr_name) {
                continue;
            }
            let before = code[..abs].trim_end();
            let expr_start = before
                .rfind(['(', ',', '=', '{', ';', '['])
                .map_or(0, |p| p + 1);
            let expr = before[expr_start..].trim();
            if let Some(ty) =
                resolve_value_expr_crate_type(expr, crate_ident, ctx, crate_flow, scope)
            {
                trait_bounds
                    .entry(ty)
                    .or_default()
                    .insert(tr_name.to_owned());
            }
        }
    }
}

fn collect_callee_param_trait_bounds(
    code: &str,
    crate_ident: &str,
    ctx: &FileImportContext,
    crate_flow: &CrateDataflow,
    scope: Option<&FnScope>,
    trait_bounds: &mut BTreeMap<String, BTreeSet<String>>,
) {
    let bytes = code.as_bytes();
    let mut i = 0;
    let mut in_str = false;
    while i < bytes.len() {
        if in_str {
            if bytes[i] == b'\\' {
                i += 1;
                advance_one_char(code, &mut i);
                continue;
            }
            if bytes[i] == b'"' {
                in_str = false;
            }
            advance_one_char(code, &mut i);
            continue;
        }
        if bytes[i] == b'"' {
            in_str = true;
            i += 1;
            continue;
        }
        if bytes[i] != b'(' {
            advance_one_char(code, &mut i);
            continue;
        }
        let Some(callee) = ident_before(code, i) else {
            i += 1;
            continue;
        };
        let before_callee = code[..i - callee.len()].trim_end();
        if before_callee.ends_with("fn") || before_callee.ends_with("fn ") {
            i += 1;
            continue;
        }
        let bounds_opt = ctx.file_fn_param_trait_bounds.get(callee).or_else(|| {
            crate_flow
                .fn_param_trait_bounds
                .get(callee)
                .and_then(|opt| opt.as_ref())
        });
        if let Some(param_bounds) = bounds_opt
            && let Some(close) = find_matching_close_paren(&code[i + 1..])
        {
            let args = split_top_level_args(&code[i + 1..i + 1 + close]);
            for (arg, traits) in args.iter().zip(param_bounds.iter()) {
                if traits.is_empty() {
                    continue;
                }
                if let Some(ty) =
                    resolve_value_expr_crate_type(arg, crate_ident, ctx, crate_flow, scope)
                {
                    let entry = trait_bounds.entry(ty).or_default();
                    for tr in traits {
                        entry.insert(tr.clone());
                    }
                }
            }
        }
        i += 1;
    }
}

fn collect_format_string_trait_bounds(
    code: &str,
    crate_ident: &str,
    ctx: &FileImportContext,
    crate_flow: &CrateDataflow,
    scope: Option<&FnScope>,
    trait_bounds: &mut BTreeMap<String, BTreeSet<String>>,
) {
    if !code.contains("format!(") && !code.contains("write!(") && !code.contains("writeln!(") {
        return;
    }
    let mut matched_macro = false;
    for (needle, fmt_idx) in [
        ("format!(", 0usize),
        ("writeln!(", 1usize),
        ("write!(", 1usize),
    ] {
        let mut search = 0usize;
        while let Some(pos) = code[search..].find(needle) {
            let abs = search + pos;
            let before_ok = abs == 0 || !is_ident_byte(code.as_bytes()[abs - 1]);
            let arg_start = abs + needle.len();
            search = arg_start;
            if !before_ok {
                continue;
            }
            let Some(close_rel) = find_matching_close_paren(&code[arg_start..]) else {
                continue;
            };
            let args = split_top_level_args(&code[arg_start..arg_start + close_rel]);
            let Some(fmt_raw) = args.get(fmt_idx) else {
                continue;
            };
            let Some(lit) = extract_quoted_string(fmt_raw.trim()) else {
                continue;
            };
            matched_macro = true;
            let mut pos_args: Vec<&str> = Vec::new();
            let mut named_args: BTreeMap<&str, &str> = BTreeMap::new();
            for &arg in args.iter().skip(fmt_idx + 1) {
                if let Some((lhs, rhs)) = split_named_format_arg(arg) {
                    named_args.insert(lhs, rhs);
                } else {
                    pos_args.push(arg.trim());
                }
            }
            collect_format_placeholders(
                lit,
                &pos_args,
                &named_args,
                crate_ident,
                ctx,
                crate_flow,
                scope,
                trait_bounds,
            );
        }
    }
    if matched_macro {
        return;
    }
    // Fallback for multi-line format macros where only the format string literal sits on this line.
    let bytes = code.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'"' {
            advance_one_char(code, &mut i);
            continue;
        }
        let lit_start = i + 1;
        i += 1;
        while i < bytes.len() {
            if bytes[i] == b'\\' {
                i += 1;
                advance_one_char(code, &mut i);
                continue;
            }
            if bytes[i] == b'"' {
                break;
            }
            advance_one_char(code, &mut i);
        }
        let lit = &code[lit_start..i.min(bytes.len())];
        if i < bytes.len() {
            i += 1;
        }
        collect_format_placeholders(
            lit,
            &[],
            &BTreeMap::new(),
            crate_ident,
            ctx,
            crate_flow,
            scope,
            trait_bounds,
        );
    }
}

fn extract_quoted_string(raw: &str) -> Option<&str> {
    if let Some(inner) = raw.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        return Some(inner);
    }
    if let Some(rest) = raw.strip_prefix('r') {
        let hashes = rest.bytes().take_while(|&b| b == b'#').count();
        let after = &rest[hashes..];
        let suffix = format!("\"{}", "#".repeat(hashes));
        if let Some(inner) = after
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix(&suffix))
        {
            return Some(inner);
        }
    }
    None
}

fn split_named_format_arg(arg: &str) -> Option<(&str, &str)> {
    let (lhs, rhs) = arg.split_once('=')?;
    if rhs.starts_with('=') {
        return None;
    }
    let name = lhs.trim();
    if !name.is_empty()
        && name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        Some((name, rhs.trim()))
    } else {
        None
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "format placeholder resolution needs macro args plus file and crate type scopes"
)]
fn collect_format_placeholders(
    lit: &str,
    pos_args: &[&str],
    named_args: &BTreeMap<&str, &str>,
    crate_ident: &str,
    ctx: &FileImportContext,
    crate_flow: &CrateDataflow,
    scope: Option<&FnScope>,
    trait_bounds: &mut BTreeMap<String, BTreeSet<String>>,
) {
    let lb = lit.as_bytes();
    let mut j = 0usize;
    let mut next_pos = 0usize;
    while j < lb.len() {
        if lb[j] == b'{' {
            if lb.get(j + 1) == Some(&b'{') {
                j += 2;
                continue;
            }
            if let Some(end_rel) = lit[j + 1..].find('}') {
                let spec = &lit[j + 1..j + 1 + end_rel];
                let (var_part, fmt_part) = match spec.split_once(':') {
                    Some((v, f)) => (v.trim(), Some(f)),
                    None => (spec.trim(), None),
                };
                let tr = match fmt_part {
                    Some(f) if f.contains('?') => Some("Debug"),
                    Some(f) if f.contains(['x', 'X', 'o', 'b', 'e', 'E', 'p']) => None,
                    _ => Some("Display"),
                };
                if let Some(tr) = tr {
                    let resolved_ty = if var_part.is_empty() {
                        let idx = next_pos;
                        next_pos += 1;
                        pos_args.get(idx).and_then(|expr| {
                            resolve_value_expr_crate_type(expr, crate_ident, ctx, crate_flow, scope)
                        })
                    } else if let Ok(idx) = var_part.parse::<usize>() {
                        pos_args.get(idx).and_then(|expr| {
                            resolve_value_expr_crate_type(expr, crate_ident, ctx, crate_flow, scope)
                        })
                    } else if let Some(&expr) = named_args.get(var_part) {
                        resolve_value_expr_crate_type(expr, crate_ident, ctx, crate_flow, scope)
                    } else if var_part
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_')
                        && var_part.starts_with(|c: char| c.is_ascii_lowercase())
                    {
                        resolve_ident_crate_type(var_part, ctx, scope)
                    } else {
                        None
                    };
                    if let Some(ty) = resolved_ty {
                        trait_bounds.entry(ty).or_default().insert(tr.to_owned());
                    }
                }
                j += 2 + end_rel;
                continue;
            }
        }
        j += 1;
    }
}

/// Resolves a value expression passed as an argument (`&why`, `Some(&table)`, `self.ties`,
/// `FileAt::of(...)`, `ties`) to its target-crate type name when known.
fn resolve_value_expr_crate_type(
    raw: &str,
    crate_ident: &str,
    ctx: &FileImportContext,
    crate_flow: &CrateDataflow,
    scope: Option<&FnScope>,
) -> Option<String> {
    let mut s = raw.trim().trim_end_matches('?').trim();
    loop {
        s = s.trim();
        if let Some(rest) = s.strip_prefix("&mut ") {
            s = rest;
            continue;
        }
        if let Some(rest) = s.strip_prefix('&').or_else(|| s.strip_prefix('*')) {
            s = rest;
            continue;
        }
        if let Some(inner) = s.strip_prefix('(').and_then(|t| t.strip_suffix(')')) {
            s = inner;
            continue;
        }
        if let Some(inner) = s
            .strip_prefix("Some(")
            .or_else(|| s.strip_prefix("Ok("))
            .or_else(|| s.strip_prefix("Box::new("))
            .and_then(|t| t.strip_suffix(')'))
        {
            s = inner;
            continue;
        }
        break;
    }
    if let Some(ty) = match_leading_crate_type(s, crate_ident, ctx) {
        return Some(ty);
    }
    if let Some(field) = s.strip_prefix("self.") {
        let ident = take_ident(field);
        if ident.len() == field.len() {
            if let Some(owner) = scope.and_then(|sc| sc.self_type.as_deref())
                && let Some(ty) = crate_flow
                    .typed_struct_fields
                    .get(&(owner.to_owned(), ident.to_owned()))
            {
                return Some(ty.clone());
            }
            if let Some(ty) = ctx.struct_fields.get(ident) {
                return Some(ty.clone());
            }
        }
    }
    let ident = take_ident(s);
    if !ident.is_empty() && ident.len() == s.len() {
        return resolve_ident_crate_type(ident, ctx, scope);
    }
    if s.ends_with(')')
        && let Some(open) = find_matching_open_paren(s)
        && let Some(callee) = ident_before(&s[..open], open)
        && let Some(ty) = scope
            .and_then(|sc| sc.local_callables.get(callee))
            .or_else(|| ctx.file_fn_returns.get(callee))
            .or_else(|| crate_flow.fn_returns.get(callee))
    {
        return Some(ty.clone());
    }
    None
}

fn resolve_ident_crate_type(
    ident: &str,
    ctx: &FileImportContext,
    scope: Option<&FnScope>,
) -> Option<String> {
    if let Some(ty) = scope.and_then(|s| s.lookup_var_type(ident)) {
        return Some(ty.to_owned());
    }
    // Outside a `fn` body (e.g. inside `fair_base::words!` macro arms), enum/struct field names
    // in pattern bindings carry the field's declared target-crate type.
    if scope.is_none()
        && let Some(ty) = ctx.struct_fields.get(ident)
    {
        return Some(ty.clone());
    }
    None
}

fn collect_qualified_members(
    line: &str,
    crate_ident: &str,
    out: &mut BTreeMap<String, BTreeSet<String>>,
    call_sigs: &mut Vec<String>,
    ref_sigs: &mut Vec<String>,
) {
    let prefix = format!("{crate_ident}::");
    let mut start = 0;
    while let Some(pos) = line[start..].find(&prefix) {
        let abs = start + pos;
        let before_ok = abs == 0 || !is_ident_byte(line.as_bytes()[abs - 1]);
        start = abs + prefix.len();
        if !before_ok || inside_string_literal(line, abs) {
            continue;
        }
        let rest = &line[start..];
        let seg1 = take_ident(rest);
        if seg1.is_empty() || seg1 == "self" {
            continue;
        }
        let after1 = &rest[seg1.len()..];
        if let Some(after_colons) = after1.strip_prefix("::") {
            let seg2 = take_ident(after_colons);
            if !seg2.is_empty() {
                let after2 = &after_colons[seg2.len()..];
                if let Some(after_c2) = after2.strip_prefix("::") {
                    let seg3 = take_ident(after_c2);
                    if !seg3.is_empty() {
                        let after3 = &after_c2[seg3.len()..];
                        if seg1.starts_with(|c: char| c.is_ascii_lowercase()) {
                            out.entry(format!("pub mod {seg1}"))
                                .or_default()
                                .insert(seg2.to_owned());
                        }
                        out.entry(format!("{seg1}::{seg2}"))
                            .or_default()
                            .insert(seg3.to_owned());
                        if is_call_suffix(after3)
                            && seg3.starts_with(|c: char| c.is_ascii_lowercase())
                        {
                            call_sigs.push(format!("{seg2}::{seg3}"));
                        } else {
                            ref_sigs.push(format!("ref:{seg2}::{seg3}"));
                        }
                        continue;
                    }
                }
                if seg1.starts_with(|c: char| c.is_ascii_lowercase()) {
                    out.entry(format!("pub mod {seg1}"))
                        .or_default()
                        .insert(seg2.to_owned());
                }
                out.entry(seg1.to_owned())
                    .or_default()
                    .insert(seg2.to_owned());
                if is_call_suffix(after2) && seg2.starts_with(|c: char| c.is_ascii_lowercase()) {
                    call_sigs.push(format!("{seg1}::{seg2}"));
                } else {
                    ref_sigs.push(format!("ref:{seg1}::{seg2}"));
                }
                continue;
            }
        }
        out.entry(seg1.to_owned()).or_default();
        if after1.starts_with('!') {
            call_sigs.push(format!("macro:{seg1}!"));
        } else if is_call_suffix(after1) && seg1.starts_with(|c: char| c.is_ascii_lowercase()) {
            call_sigs.push(format!("fn:{seg1}"));
        } else {
            ref_sigs.push(format!("ref:{seg1}"));
        }
    }
}

fn inside_string_literal(line: &str, byte_pos: usize) -> bool {
    let bytes = line.as_bytes();
    let end = byte_pos.min(bytes.len());
    let mut i = 0usize;
    let mut in_double = false;
    while i < end {
        if in_double {
            if bytes[i] == b'\\' {
                i += 2;
                continue;
            }
            if bytes[i] == b'"' {
                in_double = false;
            }
        } else if bytes[i] == b'"' {
            in_double = true;
        }
        i += 1;
    }
    in_double
}

fn collect_type_members(
    line: &str,
    local: &str,
    orig: &str,
    out: &mut BTreeMap<String, BTreeSet<String>>,
    call_sigs: &mut Vec<String>,
    ref_sigs: &mut Vec<String>,
) -> bool {
    let prefix = format!("{local}::");
    let mut start = 0;
    let mut found = false;
    while let Some(pos) = line[start..].find(&prefix) {
        let abs = start + pos;
        let before_ok = abs == 0 || !is_ident_byte(line.as_bytes()[abs - 1]);
        start = abs + prefix.len();
        if !before_ok {
            continue;
        }
        let rest = &line[start..];
        let member = take_ident(rest);
        if !member.is_empty() {
            found = true;
            if member != "clone" {
                out.entry(orig.to_owned())
                    .or_default()
                    .insert(member.to_owned());
            }
            let after = &rest[member.len()..];
            if is_call_suffix(after) && member.starts_with(|c: char| c.is_ascii_lowercase()) {
                call_sigs.push(format!("{orig}::{member}"));
            } else {
                ref_sigs.push(format!("ref:{orig}::{member}"));
            }
        }
    }
    found
}

fn detect_lower_call(line: &str, local: &str, orig: &str) -> Option<String> {
    if local.is_empty() {
        return None;
    }
    let bytes = line.as_bytes();
    let mut start = 0;
    while let Some(pos) = line[start..].find(local) {
        let abs = start + pos;
        let before_ok = abs == 0 || !is_ident_byte(bytes[abs - 1]);
        let after_idx = abs + local.len();
        let after_ok = after_idx == bytes.len() || !is_ident_byte(bytes[after_idx]);
        start = after_idx;
        if !before_ok || !after_ok {
            continue;
        }
        let before_trim = line[..abs].trim_end();
        if before_trim.ends_with('.') || before_trim.ends_with("fn") {
            continue;
        }
        let after = &line[after_idx..];
        if after.starts_with('!') {
            return Some(format!("macro:{orig}!"));
        }
        if is_call_suffix(after) {
            return Some(format!("fn:{orig}"));
        }
    }
    None
}

#[expect(
    clippy::too_many_arguments,
    reason = "dot-method resolution requires receiver context, cross-file flow, and API hints"
)]
fn collect_dot_method_calls(
    code: &str,
    chain_prefix: Option<&str>,
    crate_ident: &str,
    ctx: &FileImportContext,
    crate_flow: &CrateDataflow,
    hints: &TargetApiHints,
    scope: Option<&FnScope>,
    active_trait_impl: Option<&str>,
    api_refs: &mut BTreeMap<String, BTreeSet<String>>,
    call_sigs: &mut Vec<String>,
) {
    let bytes = code.as_bytes();
    let mut i = 0;
    let mut in_string = false;
    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if b == b'\\' {
                i += 1;
                advance_one_char(code, &mut i);
                continue;
            }
            if b == b'"' {
                in_string = false;
            }
            advance_one_char(code, &mut i);
            continue;
        }
        if b == b'"' {
            in_string = true;
            i += 1;
            continue;
        }
        if b != b'.' || (i + 1 < bytes.len() && bytes[i + 1] == b'.') {
            advance_one_char(code, &mut i);
            continue;
        }
        let method = take_ident(&code[i + 1..]);
        let after_method = &code[i + 1 + method.len()..];
        if method.len() < 2
            || !method.starts_with(|c: char| c.is_ascii_lowercase())
            || !is_call_suffix(after_method)
            || is_generic_method_noise(method)
        {
            i += 1;
            continue;
        }

        let before_str: std::borrow::Cow<'_, str> = if i == 0
            && let Some(prefix) = chain_prefix
        {
            std::borrow::Cow::Borrowed(prefix)
        } else if let Some(prefix) = chain_prefix {
            std::borrow::Cow::Owned(format!("{prefix}{}", &code[..i]))
        } else {
            std::borrow::Cow::Borrowed(&code[..i])
        };

        record_dot_method(
            &before_str,
            method,
            crate_ident,
            ctx,
            crate_flow,
            hints,
            scope,
            active_trait_impl,
            api_refs,
            call_sigs,
        );

        i += 1 + method.len();
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "classifies one dot-method call using receiver context, cross-file flow, and API hints"
)]
fn record_dot_method(
    before_str: &str,
    method: &str,
    crate_ident: &str,
    ctx: &FileImportContext,
    crate_flow: &CrateDataflow,
    hints: &TargetApiHints,
    scope: Option<&FnScope>,
    active_trait_impl: Option<&str>,
    api_refs: &mut BTreeMap<String, BTreeSet<String>>,
    call_sigs: &mut Vec<String>,
) {
    // 1. Bare `self.<method>()` is NEVER attributed to a foreign crate unless `Self` is
    //    explicitly inside `impl <CrateTrait> for ...`.
    if is_bare_self_receiver(before_str) {
        if let Some(trait_name) = active_trait_impl {
            api_refs
                .entry(trait_name.to_owned())
                .or_default()
                .insert(method.to_owned());
            call_sigs.push(format!("{trait_name}::{method}"));
        }
        return;
    }

    // 2. Known target-crate receiver type (`var`, `self.field`, `helper()?`, `Type::ctor()`,
    //    or chained expression starting from one).
    if let Some(recv_type) = resolve_dot_receiver_type(before_str, ctx, crate_flow, scope) {
        api_refs
            .entry(recv_type.clone())
            .or_default()
            .insert(method.to_owned());
        call_sigs.push(format!("{recv_type}::{method}"));
    } else if is_crate_receiver_before(before_str, scope) {
        // Receiver bound from a crate enum pattern or method chain (e.g. `meeting.standing(...)`).
        if let Some(owner) = hints.unique_owner(method) {
            api_refs
                .entry(owner.to_owned())
                .or_default()
                .insert(method.to_owned());
            call_sigs.push(format!("{owner}::{method}"));
        } else {
            api_refs
                .entry(crate_ident.to_owned())
                .or_default()
                .insert(format!(".{method}()"));
            call_sigs.push(format!("method:.{method}"));
        }
    } else if !ctx.wildcard_traits.is_empty()
        && !is_non_crate_receiver_chain(before_str, ctx, scope)
    {
        // `use dep::Trait as _;`: cross-check against target trait methods when hints exist;
        // only fall back to an untyped local variable (never `self` or non-crate chains) when
        // no trait-method hints are available (e.g., isolated fixture or brand-new crate).
        if let Some(matched_trait) =
            match_wildcard_trait_method(&ctx.wildcard_traits, method, hints)
        {
            api_refs
                .entry(matched_trait.to_owned())
                .or_default()
                .insert(method.to_owned());
            call_sigs.push(format!("{matched_trait}::{method}"));
        } else if !any_wildcard_trait_has_hints(&ctx.wildcard_traits, hints)
            && ctx.wildcard_traits.len() == 1
            && is_plain_local_receiver(before_str)
            && let Some(sole_trait) = ctx.wildcard_traits.iter().next()
        {
            api_refs
                .entry(sole_trait.clone())
                .or_default()
                .insert(method.to_owned());
            call_sigs.push(format!("{sole_trait}::{method}"));
        }
    }
}

fn match_wildcard_trait_method<'a>(
    wildcard_traits: &'a BTreeSet<String>,
    method: &str,
    hints: &TargetApiHints,
) -> Option<&'a str> {
    for tr in wildcard_traits {
        if hints
            .trait_methods
            .get(tr)
            .is_some_and(|methods| methods.contains(method))
        {
            return Some(tr.as_str());
        }
    }
    None
}

fn any_wildcard_trait_has_hints(
    wildcard_traits: &BTreeSet<String>,
    hints: &TargetApiHints,
) -> bool {
    wildcard_traits
        .iter()
        .any(|tr| hints.trait_methods.contains_key(tr))
}

fn is_bare_self_receiver(before: &str) -> bool {
    let trimmed = before.trim_end();
    ident_before(trimmed, trimmed.len()) == Some("self")
}

fn is_plain_local_receiver(before: &str) -> bool {
    let trimmed = before.trim_end();
    if trimmed.ends_with(')') || trimmed.ends_with('?') {
        return false;
    }
    let Some(id) = ident_before(trimmed, trimmed.len()) else {
        return false;
    };
    if id == "self" {
        return false;
    }
    let prefix = trimmed[..trimmed.len() - id.len()].trim_end();
    !prefix.ends_with('.')
}

/// Resolves the target-crate type of the receiver immediately preceding a `.` at the end of `before`.
fn resolve_dot_receiver_type(
    before: &str,
    ctx: &FileImportContext,
    crate_flow: &CrateDataflow,
    scope: Option<&FnScope>,
) -> Option<String> {
    let trimmed = before.trim_end().trim_end_matches('?').trim_end();
    if trimmed.ends_with(')') {
        let open = find_matching_open_paren(trimmed)?;
        let callee = trimmed[..open].trim_end();
        let ident = ident_before(callee, callee.len())?;
        if let Some(ty) = ctx
            .file_fn_returns
            .get(ident)
            .or_else(|| crate_flow.fn_returns.get(ident))
        {
            return Some(ty.clone());
        }
        // `Type::ctor(...)` where `Type` is an imported target-crate type.
        let before_ident = callee[..callee.len() - ident.len()].trim_end();
        if let Some(type_part) = before_ident.strip_suffix("::")
            && let Some(type_ident) = ident_before(type_part, type_part.len())
            && let Some(orig) = ctx.imported_types.get(type_ident)
        {
            return Some(orig.clone());
        }
        return None;
    }
    let ident = ident_before(trimmed, trimmed.len())?;
    let before_ident = trimmed[..trimmed.len() - ident.len()].trim_end();
    if before_ident.ends_with("self.") {
        if let Some(ty) = ctx.struct_fields.get(ident) {
            return Some(ty.clone());
        }
        if let Some(ty) = ctx.file_fn_returns.get(ident) {
            return Some(ty.clone());
        }
        return None;
    }
    if let Some(ty) = scope.and_then(|s| s.lookup_var_type(ident)) {
        return Some(ty.to_owned());
    }
    None
}

fn is_crate_receiver_before(before: &str, scope: Option<&FnScope>) -> bool {
    let trimmed = before.trim_end().trim_end_matches('?').trim_end();
    if trimmed.ends_with(')') {
        // Chained call on a known crate variable/receiver, e.g. `now.merged(&was, &later).standing(...)`.
        if let Some(open) = find_matching_open_paren(trimmed) {
            let callee = trimmed[..open].trim_end();
            if let Some(dot) = callee.rfind('.') {
                let chain_root = callee[..dot].trim_end();
                if let Some(id) = ident_before(chain_root, chain_root.len())
                    && scope
                        .is_some_and(|s| s.lookup_var_type(id).is_some() || s.is_crate_receiver(id))
                {
                    return true;
                }
            }
        }
        return false;
    }
    ident_before(trimmed, trimmed.len())
        .is_some_and(|id| scope.is_some_and(|s| s.is_crate_receiver(id)))
}

fn is_non_crate_receiver_chain(
    before: &str,
    ctx: &FileImportContext,
    scope: Option<&FnScope>,
) -> bool {
    let trimmed = before.trim_end().trim_end_matches('?').trim_end();
    if trimmed.ends_with(')') {
        if let Some(open) = find_matching_open_paren(trimmed) {
            let callee = trimmed[..open].trim_end();
            if let Some(dot) = callee.rfind('.') {
                let root = callee[..dot].trim_end();
                return is_bare_self_receiver(root)
                    || is_non_crate_receiver_chain(root, ctx, scope);
            }
        }
        return false;
    }
    let Some(id) = ident_before(trimmed, trimmed.len()) else {
        return false;
    };
    if id == "self" {
        return true;
    }
    let before_id = trimmed[..trimmed.len() - id.len()].trim_end();
    if before_id.ends_with("self.") {
        return ctx.non_crate_fields.contains(id) && !ctx.struct_fields.contains_key(id);
    }
    scope.is_some_and(|s| s.is_non_crate_var(id))
}

fn find_matching_open_paren(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut depth = 0usize;
    for i in (0..bytes.len()).rev() {
        match bytes[i] {
            b')' => depth += 1,
            b'(' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// Counts `{` and `}` outside string/char literals in one comment-stripped code line.
fn count_braces_in_code(code: &str) -> (usize, usize) {
    let bytes = code.as_bytes();
    let mut i = 0;
    let mut opens = 0usize;
    let mut closes = 0usize;
    while i < bytes.len() {
        if skip_string_literal(code, &mut i) {
            continue;
        }
        match bytes[i] {
            b'{' => {
                opens += 1;
                i += 1;
            }
            b'}' => {
                closes += 1;
                i += 1;
            }
            _ => advance_ident_or_char(code, &mut i),
        }
    }
    (opens, closes)
}

/// Selects up to `max_per_crate` caller lines (and `max_per_file` per file), prioritizing distinct
/// method/function signatures globally before allowing repeated calls to already-seen signatures.
fn select_prioritized_examples(
    candidates: &[CallerCandidate],
    max_per_file: usize,
    max_per_crate: usize,
) -> Vec<String> {
    if candidates.is_empty() || max_per_file == 0 || max_per_crate == 0 {
        return Vec::new();
    }
    let mut selected: Vec<usize> = Vec::new();
    let mut selected_set: BTreeSet<(RepoPath, usize)> = BTreeSet::new();
    let mut emitted_trimmed: BTreeSet<String> = BTreeSet::new();
    let mut file_counts: BTreeMap<RepoPath, usize> = BTreeMap::new();
    let mut seen_sigs: BTreeSet<String> = BTreeSet::new();

    let mut try_pick = |idx: usize, require_unseen_sig: bool| -> bool {
        if selected.len() >= max_per_crate {
            return false;
        }
        let cand = &candidates[idx];
        let count = file_counts.get(&cand.path).copied().unwrap_or(0);
        if count >= max_per_file {
            return false;
        }
        if selected_set.contains(&(cand.path.clone(), cand.line_no)) {
            return false;
        }
        if emitted_trimmed.contains(&cand.trimmed) {
            return false;
        }
        if require_unseen_sig && !cand.sig_keys.iter().any(|k| !seen_sigs.contains(k)) {
            return false;
        }
        selected.push(idx);
        selected_set.insert((cand.path.clone(), cand.line_no));
        emitted_trimmed.insert(cand.trimmed.clone());
        *file_counts.entry(cand.path.clone()).or_insert(0) += 1;
        for key in &cand.sig_keys {
            seen_sigs.insert(key.clone());
        }
        true
    };

    for (idx, cand) in candidates.iter().enumerate() {
        if cand.tier == CandidateTier::Call {
            try_pick(idx, true);
        }
    }
    for target_tier in [CandidateTier::TypeRef, CandidateTier::Import] {
        for (idx, cand) in candidates.iter().enumerate() {
            if cand.tier == target_tier {
                try_pick(idx, true);
            }
        }
    }
    for target_tier in [
        CandidateTier::Call,
        CandidateTier::TypeRef,
        CandidateTier::Import,
    ] {
        for (idx, cand) in candidates.iter().enumerate() {
            if cand.tier == target_tier {
                try_pick(idx, false);
            }
        }
    }

    selected.sort_by(|&a, &b| {
        let ca = &candidates[a];
        let cb = &candidates[b];
        (&ca.path, ca.line_no).cmp(&(&cb.path, cb.line_no))
    });
    selected
        .into_iter()
        .map(|idx| {
            let c = &candidates[idx];
            format!("- `{}:{}`: `{}`", c.path, c.line_no, c.trimmed)
        })
        .collect()
}

fn is_call_suffix(after: &str) -> bool {
    let trimmed = after.trim_start();
    trimmed.starts_with('(') || trimmed.starts_with("::<")
}

fn ident_before(s: &str, pos: usize) -> Option<&str> {
    let bytes = s.as_bytes();
    let mut end = pos;
    while end > 0 && bytes[end - 1].is_ascii_whitespace() {
        end -= 1;
    }
    let mut start = end;
    while start > 0 && is_ident_byte(bytes[start - 1]) {
        start -= 1;
    }
    (start < end).then_some(&s[start..end])
}

fn find_keyword_token(s: &str, kw: &str) -> Option<usize> {
    if kw.is_empty() {
        return None;
    }
    let bytes = s.as_bytes();
    let mut start = 0;
    while let Some(pos) = s[start..].find(kw) {
        let abs = start + pos;
        let before_ok = abs == 0 || !is_ident_byte(bytes[abs - 1]);
        let after = abs + kw.len();
        let after_ok = after == bytes.len() || !is_ident_byte(bytes[after]);
        if before_ok && after_ok {
            return Some(abs);
        }
        start = after;
    }
    None
}

fn strip_line_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut in_str = false;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            if b == b'\\' {
                i += 1;
                advance_one_char(line, &mut i);
                continue;
            }
            if b == b'"' {
                in_str = false;
            }
            advance_one_char(line, &mut i);
            continue;
        }
        if b == b'"' {
            in_str = true;
            i += 1;
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            return &line[..i];
        }
        advance_one_char(line, &mut i);
    }
    line
}

fn dedup_preserve_order(items: &mut Vec<String>) {
    let mut seen = BTreeSet::new();
    items.retain(|item| seen.insert(item.clone()));
}

fn is_rust_keyword(s: &str) -> bool {
    matches!(
        s,
        "as" | "async"
            | "await"
            | "break"
            | "const"
            | "continue"
            | "crate"
            | "dyn"
            | "else"
            | "enum"
            | "extern"
            | "false"
            | "fn"
            | "for"
            | "if"
            | "impl"
            | "in"
            | "let"
            | "loop"
            | "match"
            | "mod"
            | "move"
            | "mut"
            | "pub"
            | "ref"
            | "return"
            | "self"
            | "Self"
            | "static"
            | "struct"
            | "super"
            | "trait"
            | "true"
            | "type"
            | "unsafe"
            | "use"
            | "where"
            | "while"
            | "std"
            | "core"
            | "alloc"
    )
}

/// Sorted generic standard-library and Rust boilerplate methods excluded from dot-method extraction
/// so downstream API inventories highlight target-crate methods.
const GENERIC_METHOD_NOISE: &[&str] = &[
    "abs",
    "abs_diff",
    "all",
    "and_then",
    "any",
    "append",
    "as_bytes",
    "as_deref",
    "as_deref_mut",
    "as_mut",
    "as_path",
    "as_ref",
    "as_slice",
    "as_str",
    "borrow",
    "borrow_mut",
    "bytes",
    "capacity",
    "chain",
    "chars",
    "checked_add",
    "checked_mul",
    "checked_sub",
    "clamp",
    "clear",
    "clone",
    "cloned",
    "cmp",
    "collect",
    "concat",
    "contains",
    "contains_key",
    "copied",
    "count",
    "cycle",
    "dedup",
    "default",
    "deref",
    "deref_mut",
    "display",
    "drain",
    "drop",
    "ends_with",
    "entry",
    "enumerate",
    "eq",
    "eq_ignore_ascii_case",
    "err",
    "expect",
    "expect_err",
    "extend",
    "extension",
    "file_name",
    "filter",
    "filter_map",
    "find",
    "first",
    "flat_map",
    "flatten",
    "flush",
    "fmt",
    "fold",
    "for_each",
    "from",
    "fuse",
    "get",
    "get_mut",
    "hash",
    "insert",
    "inspect",
    "into",
    "into_iter",
    "is_ascii",
    "is_empty",
    "is_err",
    "is_err_and",
    "is_none",
    "is_none_or",
    "is_ok",
    "is_ok_and",
    "is_some",
    "is_some_and",
    "iter",
    "iter_mut",
    "join",
    "keys",
    "last",
    "len",
    "lines",
    "lock",
    "map",
    "map_err",
    "map_or",
    "map_or_else",
    "max",
    "max_by",
    "max_by_key",
    "min",
    "min_by",
    "min_by_key",
    "ne",
    "new",
    "next",
    "nth",
    "ok",
    "ok_or",
    "ok_or_else",
    "or_default",
    "or_else",
    "or_insert",
    "or_insert_with",
    "parent",
    "parse",
    "partial_cmp",
    "partition",
    "peek",
    "peekable",
    "pop",
    "position",
    "pow",
    "product",
    "push",
    "push_str",
    "read",
    "reduce",
    "remove",
    "repeat",
    "replace",
    "reserve",
    "retain",
    "rev",
    "reverse",
    "rfind",
    "rposition",
    "rsplit",
    "rsplit_once",
    "saturating_add",
    "saturating_mul",
    "saturating_sub",
    "skip",
    "slice",
    "sort",
    "sort_by",
    "sort_by_key",
    "split",
    "split_first",
    "split_last",
    "split_off",
    "split_once",
    "starts_with",
    "step_by",
    "strip_prefix",
    "strip_suffix",
    "sum",
    "take",
    "to_ascii_lowercase",
    "to_ascii_uppercase",
    "to_lowercase",
    "to_owned",
    "to_path_buf",
    "to_string",
    "to_uppercase",
    "to_vec",
    "transpose",
    "trim",
    "trim_end",
    "trim_start",
    "truncate",
    "try_fold",
    "try_from",
    "try_into",
    "try_lock",
    "unwrap",
    "unwrap_err",
    "unwrap_or",
    "unwrap_or_default",
    "unwrap_or_else",
    "unzip",
    "values",
    "values_mut",
    "with_capacity",
    "wrapping_add",
    "write",
    "writeln",
    "zip",
];

fn is_generic_method_noise(method: &str) -> bool {
    GENERIC_METHOD_NOISE.binary_search(&method).is_ok()
}

fn take_ident(s: &str) -> &str {
    let end = s.bytes().take_while(|&b| is_ident_byte(b)).count();
    &s[..end]
}

fn line_mentions_token(line: &str, token: &str) -> bool {
    if token.is_empty() {
        return false;
    }
    let bytes = line.as_bytes();
    let mut start = 0;
    while let Some(pos) = line[start..].find(token) {
        let abs = start + pos;
        let before_ok = abs == 0 || !is_ident_byte(bytes[abs - 1]);
        let after = abs + token.len();
        let after_ok = after == bytes.len() || !is_ident_byte(bytes[after]);
        if before_ok && after_ok {
            return true;
        }
        start = after;
    }
    false
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use fair_base::{BlobId, DesignFile, DesignPath, Digest, Sink, Unreadable};
    use fair_code::{Blobs, ReadFile, ReadFiles};
    use fair_form::Whole;
    use fair_lang::{Design, DesignFiles};
    use fair_layer::Target as _;
    use fair_layer::engine::{InUse, Made};
    use fair_os::WholeFile as _;
    use fair_project::{Folder, GitCaller, Identity, Opening};

    use super::*;

    struct TestBlobs(BTreeMap<RepoPath, Vec<u8>>);

    impl Files for TestBlobs {
        fn open(&self, at: &RepoPath, into: &mut Sink<'_>) -> Result<bool, Unreadable> {
            let Some(bytes) = self.0.get(at) else {
                return Ok(false);
            };
            into.take(bytes);
            Ok(true)
        }

        fn paths(&self, dir: &RepoDir) -> Result<Vec<RepoPath>, Unreadable> {
            Ok(dir.within(&self.0).map(|(p, _)| p.clone()).collect())
        }

        fn is_file(&self, at: &RepoPath) -> Result<bool, Unreadable> {
            Ok(self.0.contains_key(at))
        }

        fn is_dir(&self, dir: &RepoDir) -> Result<bool, Unreadable> {
            Ok(dir.within(&self.0).next().is_some())
        }
    }

    impl Blobs for TestBlobs {
        fn blob(&self, path: &RepoPath) -> Result<Option<BlobId>, Unreadable> {
            Ok(self.0.get(path).map(|bytes| {
                let mut raw = [0u8; 20];
                raw[..8].copy_from_slice(&Digest::of(bytes).bits().to_le_bytes());
                raw[8..16].copy_from_slice(&(bytes.len() as u64).to_le_bytes());
                BlobId::from_bytes(raw)
            }))
        }
    }

    fn test_reading(entries: &[(&str, &str)]) -> CodeFiles {
        let map: BTreeMap<RepoPath, Vec<u8>> = entries
            .iter()
            .map(|(p, text)| (p.parse().expect("repo path"), text.as_bytes().to_vec()))
            .collect();
        CodeFiles::shared(Arc::new(TestBlobs(map)), &ReadFiles::default())
    }

    fn with_read_rust<R>(src: &str, f: impl FnOnce(&ReadFile) -> R) -> R {
        let reading = test_reading(&[("src/lib.rs", src)]);
        let path: RepoPath = "src/lib.rs".parse().expect("path");
        let rf = reading.read(&path).expect("read").expect("present");
        f(rf)
    }

    fn strip_cfg_test_items(src: &str) -> String {
        with_read_rust(src, |rf| rf.strip_cfg_test().expect("rust source"))
    }

    fn strip_consumer_sources(sources: &[(RepoPath, String)]) -> Vec<(RepoPath, String)> {
        let map: BTreeMap<RepoPath, Vec<u8>> = sources
            .iter()
            .map(|(p, text)| (p.clone(), text.as_bytes().to_vec()))
            .collect();
        let reading = CodeFiles::shared(Arc::new(TestBlobs(map)), &ReadFiles::default());
        sources
            .iter()
            .map(|(path, src)| {
                let text = if path.as_str().contains("/src/") {
                    reading
                        .read(path)
                        .expect("read")
                        .expect("present")
                        .strip_cfg_test()
                        .expect("rust source")
                } else {
                    src.clone()
                };
                (path.clone(), text)
            })
            .collect()
    }

    fn build_project_and_brief(
        design_files: &[(&str, &str)],
        extra_files: &[(&str, &str)],
        target_crate_path: &str,
    ) -> String {
        let in_use = InUse::new(crate::Code.kinds(), crate::Code.derived(), &[], &[])
            .expect("code kinds read");
        let caller = GitCaller {
            mark: fair_base::fixed!(fair_project::EnvMark, "FAIR_CONTEXT_TEST"),
            identity: fair_base::fixed!(Identity, "Fixed <fixed@example.com>"),
            leaves_out: Vec::new(),
            bound: Duration::from_secs(60),
        };
        let opening = Opening::over(in_use.language().clone(), caller).expect("std loads");

        let scratch = fair_os::Scratch::new().expect("scratch dir");
        let top = scratch.path();
        let write = |rel: &str, text: &str| {
            let p = top.join(rel);
            if let Some(parent) = p.parent() {
                fair_os::Disk::make_dir(parent).expect("make dir");
            }
            p.write_whole(&Whole(text.to_owned())).expect("write file");
        };

        for (name, text) in design_files {
            write(&format!("design/{name}"), text);
        }
        for (name, text) in extra_files {
            write(name, text);
        }

        let sources: DesignFiles = design_files
            .iter()
            .map(|(name, text)| {
                let path: DesignPath = name.parse().expect("design path");
                let text =
                    <fair_lang::DesignText as fair_form::Format>::read_bytes(text.as_bytes())
                        .expect("design text");
                (DesignFile::fair(path), text)
            })
            .collect();
        let minted = Design::load(opening.std(), sources)
            .minted(None)
            .expect("mint ids");
        let ids = minted
            .files()
            .get(&fair_base::TextFile::Ids)
            .cloned()
            .flatten()
            .expect("ids file");
        write("design/meta/ids.tsv", &Whole::printed(&ids).0);

        let folder = Folder::read(&top.join("design"), &opening).expect("read folder");
        let at = folder.at().expect("project at");
        let revision = in_use.read(at);
        let layer = in_use
            .layers()
            .find(|l| l.name().name().as_str() == "module_map")
            .expect("module_map layer");
        let target_key = revision
            .at()
            .design()
            .deliverables()
            .of(&crate::target::CRATE)
            .find(|d| d.ships().to_string().trim_end_matches('/') == target_crate_path)
            .expect("target crate deliverable")
            .deliverable()
            .key;
        let stage = revision
            .of_layer(layer)
            .find(|s| s.stage().deliverable == target_key)
            .expect("target crate stage");
        let (_, units) = stage.units().expect("units");
        let unit_key = units.keys().next().expect("at least one unit").clone();
        let owned = [unit_key];
        let mut facts = fair_layer::TaskFacts::made((&owned[..], fair_layer::Direction::Carry));
        facts.stale = &owned[..];
        let brief = stage.brief(&facts).expect("brief");
        fair_base::Plainly(&brief).to_string()
    }

    fn assert_contains_all(haystack: &str, expected: &[&str], label: &str) {
        for needle in expected {
            assert!(
                haystack.contains(needle),
                "missing {label} {needle} in:\n{haystack}"
            );
        }
    }

    #[test]
    fn push_upstream_idioms_documents_a_dependencys_derives_macros_and_grouped_types() {
        let base_design = "# fair 1.0\nvia deliver.code { path = \"../crates/base\" }\npub fn b(n: int) → int = n\n";
        let app_design =
            "# fair\nvia deliver.code { path = \"../crates/app\" }\npub fn a(n: int) → int = n\n";
        let base_manifest = "[package]\nname = \"base\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\nbase-derive = { path = \"../base-derive\" }\n";
        let derive_manifest = "[package]\nname = \"base-derive\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[lib]\nproc-macro = true\n";
        let derive_lib = "/// Derives tidy words for a type.\n#[proc_macro_derive(Tidy, attributes(tidy))]\npub fn derive_tidy(input: TokenStream) -> TokenStream { input }\n";
        let base_lib = "pub use base_derive::Tidy;\nmod name;\npub use name::Name;\n\n/// Spells a fixed name.\n#[macro_export]\nmacro_rules! fixed { ($v:expr) => { $v }; }\n";
        let name_rs = "/// A name a person reads.\npub struct Name(String);\n\nimpl Name {\n    pub fn len(&self) -> usize { self.0.len() }\n}\n";
        let app_manifest = "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\nbase = { path = \"../base\" }\n";
        let brief = build_project_and_brief(
            &[("project.fair", base_design), ("app/app.fair", app_design)],
            &[
                ("crates/base-derive/Cargo.toml", derive_manifest),
                ("crates/base-derive/src/lib.rs", derive_lib),
                ("crates/base/Cargo.toml", base_manifest),
                ("crates/base/src/lib.rs", base_lib),
                ("crates/base/src/name.rs", name_rs),
                ("crates/app/Cargo.toml", app_manifest),
                ("crates/app/src/lib.rs", "pub fn a(n: i64) -> i64 { n }\n"),
            ],
            "crates/app",
        );
        assert_contains_all(
            &brief,
            &[
                "  - Macro & Derive Docs:\n",
                "    - `Tidy`: Derives tidy words for a type",
                "    - `fixed!`: Spells a fixed name",
                "    - `name`: `Name` (A name a person reads; `fn len(&self) -> usize`)",
            ],
            "upstream idiom",
        );
    }

    /// The brief of a crate `app` that takes the crate `base`, whose files are `base_files`.
    fn upstream_brief(base_files: &[(&str, &str)]) -> String {
        let base_design = "# fair 1.0\nvia deliver.code { path = \"../crates/base\" }\npub fn b(n: int) → int = n\n";
        let app_design =
            "# fair\nvia deliver.code { path = \"../crates/app\" }\npub fn a(n: int) → int = n\n";
        let base_manifest = "[package]\nname = \"base\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
        let app_manifest = "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\nbase = { path = \"../base\" }\n";
        let base_files: Vec<(String, &str)> = (base_files.iter())
            .map(|(path, text)| (format!("crates/base/{path}"), *text))
            .collect();
        let mut files = vec![
            ("crates/base/Cargo.toml", base_manifest),
            ("crates/app/Cargo.toml", app_manifest),
            ("crates/app/src/lib.rs", "pub fn a(n: i64) -> i64 { n }\n"),
        ];
        files.extend(base_files.iter().map(|(path, text)| (path.as_str(), *text)));
        build_project_and_brief(
            &[("project.fair", base_design), ("app/app.fair", app_design)],
            &files,
            "crates/app",
        )
    }

    fn upstream_macros_line(brief: &str) -> &str {
        (brief.lines())
            .find(|l| l.contains("- Macros & Derives:"))
            .expect("Macros & Derives")
    }

    #[test]
    fn push_upstream_idioms_lists_the_macros_a_dependencys_library_exports_outside_tests() {
        let base_lib = "mod helpers;\n\n#[cfg(test)]\nmod tests;\n\n#[cfg(test)]\nmod inline {\n    #[macro_export]\n    macro_rules! inline_test { () => {}; }\n}\n";
        let exported =
            |name: &str| format!("#[macro_export]\nmacro_rules! {name} {{ () => {{}}; }}\n");
        let brief = upstream_brief(&[
            ("src/lib.rs", base_lib),
            ("src/helpers.rs", &exported("helper")),
            ("src/tests.rs", &exported("test_file")),
            ("src/bin/tool.rs", &exported("in_binary")),
            ("src/unloaded.rs", &exported("unloaded")),
        ]);
        assert_eq!(
            upstream_macros_line(&brief),
            "  - Macros & Derives: `helper!`"
        );
    }

    #[test]
    fn push_upstream_idioms_extracts_sibling_macro_examples_without_self_contamination() {
        let base_design = "# fair 1.0\nvia deliver.code { path = \"../crates/base\" }\npub fn b(n: int) → int = n\n";
        let sib_design = "# fair\nvia deliver.code { path = \"../crates/sibling\" }\npub fn s(n: int) → int = n\n";
        let app_design =
            "# fair\nvia deliver.code { path = \"../crates/app\" }\npub fn a(n: int) → int = n\n";
        let base_manifest = "[package]\nname = \"base\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
        let consumer_manifest = |name: &str| {
            format!(
                "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\nbase = {{ path = \"../base\" }}\n"
            )
        };
        let base_lib = r"
pub use base_derive::{Is, Variants, facts};
#[macro_export]
macro_rules! fixed { ($ty:path, $v:expr) => { $v }; }
";
        let sib_lib = r#"
use base::{Is, Variants, facts, fixed};

#[cfg(test)]
mod external_tests;

#[derive(Clone, Copy, Is, Variants)]
#[is(on = Kind, has)]
#[variants(spelled(what = "kind"))]
pub(crate) enum KindInner { Alpha, Beta }

#[facts(of = Kind)]
pub(crate) trait KindFacts {
    const READY: bool;
}

pub fn sample() -> &'static str {
    fixed!(Name, "ok")
}

#[cfg(test)]
mod tests {
    #[derive(Is)]
    struct TestOnlyShouldNotAppear;
}
"#;
        let app_lib = r#"
use base::{Is, fixed};

#[derive(Is)]
#[is(on = OwnSecretTarget)]
pub(crate) enum OwnSecretEnum { SelfOnly }

pub fn own() -> &'static str {
    fixed!(Name, "self_only_marker")
}
"#;
        let sib_manifest = consumer_manifest("sibling");
        let app_manifest = consumer_manifest("app");
        let brief = build_project_and_brief(
            &[
                ("project.fair", base_design),
                ("sibling/sibling.fair", sib_design),
                ("app/app.fair", app_design),
            ],
            &[
                ("crates/base/Cargo.toml", base_manifest),
                ("crates/base/src/lib.rs", base_lib),
                ("crates/sibling/Cargo.toml", &sib_manifest),
                ("crates/sibling/src/lib.rs", sib_lib),
                ("crates/app/Cargo.toml", &app_manifest),
                ("crates/app/src/lib.rs", app_lib),
            ],
            "crates/app",
        );

        assert!(
            brief.contains("- Macro & Derive Examples (from sibling crates):"),
            "missing sibling examples section:\n{brief}"
        );
        assert_contains_all(
            &brief,
            &[
                "`Is`, `Variants` (`crates/sibling/src/lib.rs`):",
                "#[is(on = Kind, has)]",
                "#[variants(spelled(what = \"kind\"))]",
                "`facts` (`crates/sibling/src/lib.rs`):",
                "#[facts(of = Kind)]",
                "`fixed!` (`crates/sibling/src/lib.rs`):",
                "fixed!(Name, \"ok\")",
            ],
            "sibling example",
        );
        assert!(
            !brief.contains("OwnSecretTarget") && !brief.contains("self_only_marker"),
            "must never leak target crate's own usages into sibling examples:\n{brief}"
        );
        assert!(
            !brief.contains("TestOnlyShouldNotAppear"),
            "must ignore #[cfg(test)] blocks when collecting sibling examples:\n{brief}"
        );
    }

    #[test]
    fn core_type_methods_handle_specialized_impls_and_path_qualified_facts() {
        let base_design = "# fair 1.0\nvia deliver.code { path = \"../crates/base\" }\npub fn b(n: int) → int = n\n";
        let app_design =
            "# fair\nvia deliver.code { path = \"../crates/app\" }\npub fn a(n: int) → int = n\n";
        let base_manifest = "[package]\nname = \"base\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
        let app_manifest = "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\nbase = { path = \"../base\" }\n";
        let base_lib = "mod edge;\npub use edge::{FileStream, Kind, LinesOf};\n";
        let edge_rs = r"
pub struct FileStream;
pub struct LinesOf<S>(S);

impl<S> LinesOf<S> {
    pub fn into_inner(self) -> S { self.0 }
}

impl LinesOf<FileStream> {
    pub fn of_file() -> bool { true }
}

pub enum Kind { A }

#[fair_derive::facts(of = crate::Kind)]
trait KindFacts {
    const ITER: Box<dyn Iterator<Item = u8>>;
    fn label() -> &'static str;
}

#[cfg(test)]
#[facts(of = Kind)]
trait TestOnlyFacts {
    const LEAKED: bool;
}
";
        let brief = build_project_and_brief(
            &[("project.fair", base_design), ("app/app.fair", app_design)],
            &[
                ("crates/base/Cargo.toml", base_manifest),
                ("crates/base/src/lib.rs", base_lib),
                ("crates/base/src/edge.rs", edge_rs),
                ("crates/app/Cargo.toml", app_manifest),
                ("crates/app/src/lib.rs", "pub fn a(n: i64) -> i64 { n }\n"),
            ],
            "crates/app",
        );
        assert_contains_all(
            &brief,
            &[
                "`LinesOf`",
                "fn into_inner(self) -> S",
                "fn of_file() -> bool",
                "`Kind`",
                "fn iter(self) -> Box<dyn Iterator<Item = u8>>",
                "fn label(self) -> &'static str",
            ],
            "core type method",
        );
        assert!(
            !brief.contains("leaked"),
            "must exclude #[cfg(test)] #[facts] traits:\n{brief}"
        );
    }

    #[test]
    fn scan_proc_macro_docs_detects_helper_attrs_and_item_docs() {
        let src = r"
/// Derives predicates for an enum wrapper.
#[proc_macro_derive(Is, attributes(is))]
pub fn derive_is() {}

/// Derives `Display` and `FromStr` via `Word`.
#[proc_macro_derive(SavedWord)]
pub fn derive_saved_word() {}
";
        let parsed = with_read_rust(src, scan_proc_macro_docs);
        let is_info = parsed.get("Is").expect("Is parsed");
        assert!(is_info.has_helper_attrs);
        assert_eq!(
            is_info.doc.as_deref(),
            Some("Derives predicates for an enum wrapper.")
        );
        let saved_info = parsed.get("SavedWord").expect("SavedWord parsed");
        assert!(!saved_info.has_helper_attrs);
        assert_eq!(
            saved_info.doc.as_deref(),
            Some("Derives `Display` and `FromStr` via `Word`.")
        );
    }

    #[test]
    fn strip_cfg_test_items_preserves_enclosing_structs_literals_and_strips_generic_items() {
        let src = r"pub struct Engine {
    pub live: usize,
    #[cfg(test)]
    counts: std::collections::BTreeMap<String, usize>,
    #[cfg(test)]
    pub(crate) works_before_reads: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

pub(crate) struct Seen {
    pub id: u32,
}

impl Engine {
    pub fn new() -> Engine {
        Engine {
            live: 1,
            #[cfg(test)]
            counts: std::collections::BTreeMap::new(),
            #[cfg(test)]
            works_before_reads: std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0))
        }
    }
}

#[cfg(test)]
pub fn helper<A, B>()
where
    A: Clone,
    B: std::fmt::Debug,
{
    let _ = 1;
}

pub fn kept_after_generic() {}
";
        let stripped = strip_cfg_test_items(src);
        assert_eq!(
            stripped.lines().count(),
            src.lines().count(),
            "line count must be preserved"
        );
        assert!(!stripped.contains("works_before_reads"));
        assert!(!stripped.contains("counts:"));
        assert!(!stripped.contains("fn helper"));
        assert!(
            stripped.contains("pub(crate) struct Seen")
                && stripped.contains("impl Engine")
                && stripped.contains("pub fn kept_after_generic()"),
            "subsequent production items must remain intact:\n{stripped}"
        );
        let opens = stripped.bytes().filter(|&b| b == b'{').count();
        let closes = stripped.bytes().filter(|&b| b == b'}').count();
        assert_eq!(
            opens, closes,
            "braces must remain balanced after stripping:\n{stripped}"
        );
    }

    #[test]
    fn upstream_idioms_categorizes_150_symbol_and_aliased_reexports() {
        let mut lib_src = String::from(
            "pub use fake_derive::{Spelled, SavedWord, SaidPhrase, WordSchema};\n\
             mod helpers;\n\
             pub use helpers::{closest, distance, distance as edit_distance, AlphaTrait, ZetaTrait};\n\
             #[macro_export]\n\
             macro_rules! fixed { ($x:expr) => { $x }; }\n\
             #[macro_export]\n\
             macro_rules! words { ($x:expr) => { $x }; }\n\
             #[macro_export]\n\
             macro_rules! error { ($x:expr) => { $x }; }\n\
             #[macro_export]\n\
             macro_rules! said { ($x:expr) => { $x }; }\n",
        );
        for idx in 0..150 {
            let _ = writeln!(lib_src, "pub struct CoreItem{idx:03};");
        }
        let helpers_src = r"
pub trait AlphaTrait { fn alpha(&self); }
pub trait ZetaTrait { fn zeta(&self); }
#[inline] pub fn distance<T: PartialEq>(a: &[T], b: &[T]) -> usize { a.len() + b.len() }
pub fn closest<'a>(needle: &str, items: &'a [&str]) -> Option<&'a str> { items.first().copied() }
";
        let dep_manifest =
            "[package]\nname = \"big-base\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
        let app_manifest = "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\nbig-base = { path = \"../big-base\" }\n";
        let dep_design = "# fair 1.0\nvia deliver.code { path = \"../crates/big-base\" }\npub fn x(n: int) → int = n\n";
        let app_design = "# fair 1.0\nvia deliver.code { path = \"../crates/app\" }\npub fn y(n: int) → int = n\n";

        let brief = build_project_and_brief(
            &[("dep.fair", dep_design), ("app.fair", app_design)],
            &[
                ("crates/big-base/Cargo.toml", dep_manifest),
                ("crates/big-base/src/lib.rs", &lib_src),
                ("crates/big-base/src/helpers.rs", helpers_src),
                ("crates/app/Cargo.toml", app_manifest),
                ("crates/app/src/lib.rs", "pub fn y(n: i64) -> i64 { n }\n"),
            ],
            "crates/app",
        );

        let macros_line = brief
            .lines()
            .find(|l| l.contains("- Macros & Derives:"))
            .expect("Macros & Derives");
        let traits_line = brief
            .lines()
            .find(|l| l.contains("- Traits:"))
            .expect("Traits");
        let fns_line = brief
            .lines()
            .find(|l| l.contains("- Free Functions:"))
            .expect("Free Functions");
        let types_line = brief
            .lines()
            .find(|l| l.contains("- Core Types:"))
            .expect("Core Types");

        assert_contains_all(
            macros_line,
            &[
                "`Spelled`",
                "`SavedWord`",
                "`SaidPhrase`",
                "`WordSchema`",
                "`fixed!`",
                "`words!`",
                "`error!`",
                "`said!`",
            ],
            "macro",
        );
        assert!(traits_line.contains("`AlphaTrait`") && traits_line.contains("`ZetaTrait`"));
        assert!(fns_line.contains("fn distance<T: PartialEq>(a: &[T], b: &[T]) -> usize"));
        assert!(
            fns_line.contains("fn edit_distance<T: PartialEq>(a: &[T], b: &[T]) -> usize"),
            "aliased re-export missing signature in:\n{fns_line}"
        );
        assert!(
            fns_line.contains("fn closest<'a>(needle: &str, items: &'a [&str]) -> Option<&'a str>")
        );
        assert!(
            types_line.contains("(+30 more; read `crates/big-base/src/lib.rs` for full exports)"),
            "expected Core Types cap notice in:\n{types_line}"
        );
    }

    #[test]
    fn macro_export_handles_multiline_attributes_ignores_raw_strings_cfg_test_and_self() {
        let src = r##"
#[ macro_export ]
#[allow(
    clippy::too_many_lines,
    reason = "contains ] bracket inside string literal"
)]
#[cfg_attr(
    feature = "extra",
    doc = r#"raw string with ] inside attribute"#
)]
/// A doc comment between attributes and macro_rules!
/* outer /* nested */ comment
   spanning lines */
macro_rules! multi_attr_macro {
    ($x:expr) => { $x };
}

#[macro_export(local_inner_macros)]
macro_rules! local_inner_macro {
    () => {};
}

#[macro_export] macro_rules! inline_macro { () => {}; }

const RAW_FAKE: &str = r#"
#[macro_export]
macro_rules! inside_raw_string { () => {}; }
"#;

const BYTE_RAW_FAKE: &[u8] = br#"
#[macro_export]
macro_rules! inside_byte_raw_string { () => {}; }
"#;

const CHAR_QUOTE: char = '"';
const ESCAPED_QUOTE: char = '\'';

#[cfg(test)]
mod tests {
    #[macro_export]
    macro_rules! inside_cfg_test_mod { () => {}; }
}

macro_rules! private_macro {
    () => {};
}
"##;
        // `context.rs` itself exports no macro: its fixtures live in raw strings and `#[cfg(test)]`.
        let lib = format!("{src}\nmod own;\n");
        let brief = upstream_brief(&[
            ("src/lib.rs", &lib),
            ("src/own.rs", include_str!("context.rs")),
        ]);
        assert_eq!(
            upstream_macros_line(&brief),
            "  - Macros & Derives: `inline_macro!`, `local_inner_macro!`, `multi_attr_macro!`"
        );
    }

    #[test]
    fn facts_methods_handle_phrased_first_keyword_consts_and_comments() {
        let base_design = "# fair 1.0\nvia deliver.code { path = \"../crates/base\" }\npub fn b(n: int) → int = n\n";
        let app_design =
            "# fair\nvia deliver.code { path = \"../crates/app\" }\npub fn a(n: int) → int = n\n";
        let base_manifest = "[package]\nname = \"base\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
        let app_manifest = "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\nbase = { path = \"../base\" }\n";
        let base_lib = "mod kinds;\npub use kinds::Kind;\n";
        let kinds_rs = r#"
pub enum Kind { A }

#[facts(phrased, of = Kind)]
trait PhrasedFirstFacts {
    const TYPE: /* ; = { < > */ &'static str = /* ; */ "kind";
    const MATCH: // ; = { < >
        Option<u8>;
    const FooBar: usize;
    fn describe<'a>(
        // ; = { < >
        tag: &'a str, /* ; = { < > */
    ) /* { ; */ -> /* < > */ Option<&'a str> {
        /* ; */ Some(tag)
    }
}
"#;
        let brief = build_project_and_brief(
            &[("project.fair", base_design), ("app/app.fair", app_design)],
            &[
                ("crates/base/Cargo.toml", base_manifest),
                ("crates/base/src/lib.rs", base_lib),
                ("crates/base/src/kinds.rs", kinds_rs),
                ("crates/app/Cargo.toml", app_manifest),
                ("crates/app/src/lib.rs", "pub fn a(n: i64) -> i64 { n }\n"),
            ],
            "crates/app",
        );
        assert_contains_all(
            &brief,
            &[
                "fn type_(self) -> &'static str",
                "fn match_(self) -> Option<u8>",
                "fn foo_bar(self) -> usize",
                "fn describe<'a>(self, tag: &'a str) -> Option<&'a str>",
            ],
            "facts accessor",
        );
    }

    #[test]
    fn strip_cfg_test_handles_block_initializers_and_angle_comparisons() {
        let src = r"#[cfg(test)]
const BLOCK_INIT: usize = if true { 1 } else { 2 };

#[cfg(test)]
static BLOCK_STATIC: usize = { let x = 1; x };

pub struct Flags {
    #[cfg(test)]
    cmp_field: [u8; (1 < 2) as usize],
    pub live: bool,
}

pub fn make(a: usize, b: usize) -> Flags {
    Flags {
        #[cfg(test)]
        cmp_field: [0; 1],
        #[cfg(test)]
        test_cmp: a < b,
        live: true,
    }
}
";
        let stripped = strip_cfg_test_items(src);
        assert_eq!(stripped.lines().count(), src.lines().count());
        for forbidden in [
            "BLOCK_INIT",
            "else { 2 };",
            "BLOCK_STATIC",
            "cmp_field",
            "test_cmp",
        ] {
            assert!(
                !stripped.contains(forbidden),
                "cfg(test) token `{forbidden}` leaked:\n{stripped}"
            );
        }
        assert!(
            stripped.contains("pub live: bool,") && stripped.contains("live: true,"),
            "production fields swallowed:\n{stripped}"
        );
    }

    #[test]
    fn macro_exports_survive_cfg_test_struct_fields_and_enum_variants() {
        let src = r"struct WithTestField {
    #[cfg(test)]
    f: u32,
}

enum WithTestVariant {
    #[cfg(test)]
    TestOnly(u32),
    Live,
}

/// Emits a production helper.
#[macro_export]
macro_rules! prod_after_fields {
    () => {};
}
";
        let brief = upstream_brief(&[("src/lib.rs", src)]);
        assert!(
            brief.contains("    - `prod_after_fields!`: Emits a production helper.\n"),
            "missing doc in:\n{brief}"
        );
    }

    #[test]
    fn ordinary_comment_ending_in_bracket_never_attaches_earlier_item_doc() {
        let base_design = "# fair 1.0\nvia deliver.code { path = \"../crates/base\" }\npub fn b(n: int) → int = n\n";
        let app_design =
            "# fair\nvia deliver.code { path = \"../crates/app\" }\npub fn a(n: int) → int = n\n";
        let base_manifest = "[package]\nname = \"base\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
        let app_manifest = "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\nbase = { path = \"../base\" }\n";
        let base_lib = r"/// Earlier struct doc that must never leak.
#[derive(Debug)]
pub struct Earlier;

// see [Foo]
pub struct Undocumented;

/// Earlier macro doc that must never leak.
#[macro_export]
macro_rules! earlier_mac {
    () => {};
}

// see [Bar]
#[macro_export]
macro_rules! undoc_mac {
    () => {};
}
";
        let brief = build_project_and_brief(
            &[("project.fair", base_design), ("app/app.fair", app_design)],
            &[
                ("crates/base/Cargo.toml", base_manifest),
                ("crates/base/src/lib.rs", base_lib),
                ("crates/app/Cargo.toml", app_manifest),
                ("crates/app/src/lib.rs", "pub fn a(n: i64) -> i64 { n }\n"),
            ],
            "crates/app",
        );
        assert!(
            brief.contains("`Earlier` (Earlier struct doc that must never leak)"),
            "expected Earlier doc in:\n{brief}"
        );
        assert!(
            !brief.contains("`Undocumented` (Earlier struct doc"),
            "Earlier doc leaked onto Undocumented:\n{brief}"
        );
        assert!(
            brief.contains("`earlier_mac!`: Earlier macro doc that must never leak."),
            "expected earlier_mac! doc in:\n{brief}"
        );
        assert!(
            !brief.contains("`undoc_mac!`: Earlier macro doc"),
            "Earlier macro doc leaked onto undoc_mac!:\n{brief}"
        );

        let pm_src = r"/// Earlier derive doc that must never leak.
#[proc_macro_derive(EarlierDerive)]
pub fn earlier_derive() {}

// see [Baz]
#[proc_macro_derive(UndocDerive)]
pub fn undoc_derive() {}
";
        let pm = with_read_rust(pm_src, scan_proc_macro_docs);
        assert_eq!(
            pm.get("EarlierDerive").and_then(|i| i.doc.as_deref()),
            Some("Earlier derive doc that must never leak.")
        );
        assert_eq!(pm.get("UndocDerive").and_then(|i| i.doc.as_deref()), None);
    }

    #[test]
    fn parse_pub_use_trees_and_utf8_inputs_never_panic() {
        let src = r"
pub use oid::id::{BlobId, CommitId as GitCommit};
pub use nested::{
    // comment with { brace
    inner::{Alpha, Beta},
    self,
    sub::Gamma,
};
pub use __derived::Hidden;
";
        let entries = collect_pub_use_entries(src);
        let pairs: Vec<(Vec<&str>, &str)> = entries
            .iter()
            .map(|e| {
                (
                    e.path.iter().map(String::as_str).collect(),
                    e.alias.as_str(),
                )
            })
            .collect();
        assert!(pairs.contains(&(vec!["oid", "id", "BlobId"], "BlobId")));
        assert!(pairs.contains(&(vec!["oid", "id", "CommitId"], "GitCommit")));
        assert!(pairs.contains(&(vec!["nested", "inner", "Alpha"], "Alpha")));
        assert!(pairs.contains(&(vec!["nested", "inner", "Beta"], "Beta")));
        assert!(pairs.contains(&(vec!["nested"], "nested")));
        assert!(pairs.contains(&(vec!["nested", "sub", "Gamma"], "Gamma")));

        // Non-ASCII `use` aliases and UTF-8 strings in signatures must not panic.
        let path: RepoPath = "crates/consumer/src/utf8.rs".parse().expect("path");
        let utf8_src =
            "use dep::{Foo as α, bar as β};\nfn f() { let _ = α::make(\"héllo\"); β(); }\n";
        let _ = collect_downstream_usage(
            "dep",
            &[(path, utf8_src.to_owned())],
            &TargetApiHints::default(),
        );

        let sig_src = "pub(in crate::inner) fn greet(msg: &str) -> &'static str { let _ = \"héllo \\é\"; msg }\n";
        let starts = vec![0];
        let sig = extract_fn_signature(sig_src, &starts, Some(1), "greet", "greet")
            .expect("signature extracted");
        assert_eq!(sig, "fn greet(msg: &str) -> &'static str");
    }

    #[test]
    fn downstream_captures_lowercase_fns_trait_as_underscore_and_dot_methods_without_noise() {
        let path: RepoPath = "crates/consumer/src/lib.rs".parse().expect("path");
        let src = r#"
use fair_ties::{
    MergeSide, TieRows as _, TiesAt, TiesEditing, TiesMerged, TiesTable, tied_parts_new,
};
use fair_base::{closest, distance};

fn run(ours: &TiesTable, base: &TiesTable, theirs: &TiesTable, at: &TiesAt, editing: &mut TiesEditing<'_>) {
    let _parts = tied_parts_new();
    let _d = distance(&[1, 2], &[1, 3]);
    let _c = closest("foo", &[0], |_| "foa");
    let _copy = ours.clone();
    let _v = Vec::<usize>::new();
    let _len = _v.len();
    let _got = _v.get(0);
    let merged = ours.merged(base, theirs);
    if let TiesMerged::Met(meeting) = merged {
        let _stood = meeting.standing(MergeSide::Theirs);
    }
    let _paths: Vec<_> = at.code_paths_of(node).collect();
    let _rows: Vec<_> = at.of_deliverable(deliv).collect();
    let _found = at.findings();
    let _ = editing.move_rows(&moves).unwrap();
    editing.place_pages(deliv, &pages, None);
}
"#;
        let hints = TargetApiHints::default();
        let ties_usage =
            collect_downstream_usage("fair_ties", &[(path.clone(), src.to_owned())], &hints);
        let (ties_refs, ties_examples) = (ties_usage.api_refs, ties_usage.examples);
        let base_usage = collect_downstream_usage("fair_base", &[(path, src.to_owned())], &hints);
        let (base_refs, base_examples) = (base_usage.api_refs, base_usage.examples);

        assert!(
            ties_refs.contains_key("TieRows"),
            "missing TieRows: {ties_refs:?}"
        );
        assert!(
            ties_refs.contains_key("tied_parts_new"),
            "missing tied_parts_new: {ties_refs:?}"
        );
        assert!(
            ties_refs
                .get("TiesTable")
                .is_some_and(|m| m.contains("merged")),
            "missing TiesTable::merged: {ties_refs:?}"
        );
        assert!(
            ties_refs
                .get("TiesAt")
                .is_some_and(|m| m.contains("code_paths_of")
                    && m.contains("findings")
                    && m.contains("of_deliverable")),
            "missing TiesAt methods: {ties_refs:?}"
        );
        assert!(
            ties_refs
                .get("TiesEditing")
                .is_some_and(|m| m.contains("move_rows") && m.contains("place_pages")),
            "missing TiesEditing methods: {ties_refs:?}"
        );
        let all_ties_members: BTreeSet<&str> = ties_refs
            .values()
            .flat_map(|s| s.iter().map(String::as_str))
            .collect();
        assert!(
            all_ties_members.contains(".standing()") || all_ties_members.contains("standing"),
            "missing standing: {ties_refs:?}"
        );
        for noise in [
            "clone", "new", "len", "get", "collect", "unwrap", "let", "std",
        ] {
            assert!(
                !ties_refs.contains_key(noise) && !all_ties_members.contains(noise),
                "unexpected noise `{noise}` in {ties_refs:?}"
            );
        }

        let joined_ties = ties_examples.join("\n");
        assert_contains_all(
            &joined_ties,
            &[
                "tied_parts_new(",
                ".merged(",
                ".standing(",
                ".code_paths_of(",
                ".move_rows(",
                ".place_pages(",
                ".findings(",
            ],
            "example",
        );

        assert!(base_refs.contains_key("distance") && base_refs.contains_key("closest"));
        let joined_base = base_examples.join("\n");
        assert!(joined_base.contains("distance(") && joined_base.contains("closest("));
    }

    #[test]
    fn downstream_captures_extension_trait_as_underscore_on_untyped_receiver() {
        assert!(
            GENERIC_METHOD_NOISE.windows(2).all(|w| w[0] < w[1]),
            "GENERIC_METHOD_NOISE must stay strictly sorted for binary_search"
        );
        let path: RepoPath = "crates/consumer/src/ext.rs".parse().expect("path");
        let src = r"
use my_dep::PathExt as _;

fn check(item: &str) {
    let _a = item.clone();
    let _b = item.to_owned();
    let _c = item.normalize_slug();
}
";
        let usage = collect_downstream_usage(
            "my_dep",
            &[(path, src.to_owned())],
            &TargetApiHints::default(),
        );
        let (refs, examples) = (usage.api_refs, usage.examples);
        assert!(
            refs.get("PathExt")
                .is_some_and(|m| m.contains("normalize_slug")),
            "expected PathExt::normalize_slug in {refs:?}"
        );
        assert!(
            !refs
                .get("PathExt")
                .is_some_and(|m| m.contains("clone") || m.contains("to_owned")),
            "generic noise leaked into PathExt: {refs:?}"
        );
        assert!(examples.iter().any(|l| l.contains(".normalize_slug()")));
    }

    #[test]
    fn downstream_prioritizes_distinct_signatures_under_file_and_crate_caps() {
        let hints = TargetApiHints::default();
        let path: RepoPath = "crates/consumer/src/many.rs".parse().expect("path");
        let mut src = String::from(
            "use fair_ties::{MergeSide, Tie, TiesAt, TiesEditing, TiesMeeting, TiesTable};\n\
             fn f(at: &TiesAt, editing: &mut TiesEditing<'_>, meeting: TiesMeeting, ours: &TiesTable) {\n",
        );
        for i in 0..10 {
            let _ = writeln!(
                src,
                "    let _t{i} = Tie::code(n{i}, role, at{i}, rec, None);"
            );
        }
        src.push_str(
            "    let _v = at.verifies_of(deliv);\n\
             let _p = editing.place_pages(deliv, &pages, None);\n\
             let _s = meeting.standing(MergeSide::Theirs);\n\
             let _m = ours.merged(&base, &theirs);\n\
             let _c = at.code_paths_of(node);\n\
             let _r = editing.move_rows(&moves);\n\
             let _f = at.findings();\n\
             }\n",
        );
        let examples = collect_downstream_usage("fair_ties", &[(path, src)], &hints).examples;
        assert_eq!(examples.len(), MAX_LINES_PER_FILE);
        let joined = examples.join("\n");
        assert_contains_all(
            &joined,
            &[
                "Tie::code(",
                "at.verifies_of(",
                "editing.place_pages(",
                "meeting.standing(",
                "ours.merged(",
                "at.code_paths_of(",
                "editing.move_rows(",
                "at.findings(",
            ],
            "distinct call",
        );

        let mut files: Vec<(RepoPath, String)> = Vec::new();
        for f_idx in 0..10 {
            let p: RepoPath = format!("crates/c/src/f{f_idx:02}.rs")
                .parse()
                .expect("path");
            let mut body = String::from("use fair_ties::Tie;\nfn spam() {\n");
            for i in 0..8 {
                let _ = writeln!(
                    body,
                    "    let _ = Tie::code(n{f_idx}_{i}, r, a, rec, None);"
                );
            }
            body.push_str("}\n");
            files.push((p, body));
        }
        let rare_path: RepoPath = "crates/c/src/z_rare.rs".parse().expect("path");
        let rare_body = "use fair_ties::{MergeSide, TiesAt, TiesMeeting};\n\
            fn rare(at: &TiesAt, m: TiesMeeting) {\n\
                let _ = at.verifies_of(d);\n\
                let _ = m.standing(MergeSide::Ours);\n\
            }\n"
        .to_owned();
        files.push((rare_path, rare_body));

        let crate_examples = collect_downstream_usage("fair_ties", &files, &hints).examples;
        assert!(crate_examples.len() <= MAX_LINES_PER_CRATE);
        let crate_joined = crate_examples.join("\n");
        assert!(
            crate_joined.contains("at.verifies_of(") && crate_joined.contains("m.standing("),
            "rare calls crowded out under MAX_LINES_PER_CRATE:\n{crate_joined}"
        );
    }

    #[test]
    fn downstream_follows_helpers_fields_and_closures_across_files_without_cross_crate_pollution() {
        let read_path: RepoPath = "crates/consumer/src/read.rs".parse().expect("path");
        let read_src = r"
use fair_ties::{TiesAt, TiesEdit, TiesEditing, TiesTable};

pub struct Read<'a> {
    ties: TiesTable,
    at: &'a TiesAt,
}

impl<'a> Read<'a> {
    pub fn ties_at(&self) -> Result<&'a TiesAt, Fault> {
        Ok(self.at)
    }

    pub fn counts(&self) -> usize {
        self.ties.test_tie_counts()
    }
}

pub fn open<T>(base: &TiesTable, edit: impl FnOnce(&mut TiesEditing<'_>) -> T) -> T {
    todo!()
}

pub fn nodes(edit: &TiesEdit) -> usize {
    edit.nodes().len()
}
";
        let over_path: RepoPath = "crates/consumer/src/over.rs".parse().expect("path");
        let over_src = r"
use fair_ties::{CommitSpan, TieRows as _};

use crate::read::{Read, open};

fn rows(read: &Read<'_>, design: &Design) -> Result<(), Fault> {
    let _ = read.ties_at()?.of_deliverable(key);
    let _ = open(base, |rows| rows.restamp(agreed));
    let _ = CommitSpan::new(before, after).follow();
    let _ = design.parts();
    Ok(())
}

fn other(at: &Design) {
    let _ = at.may();
}
";
        let usage = collect_downstream_usage(
            "fair_ties",
            &[
                (read_path, read_src.to_owned()),
                (over_path, over_src.to_owned()),
            ],
            &TargetApiHints::default(),
        );
        let refs = usage.api_refs;
        let has_member = |ty: &str, m: &str| refs.get(ty).is_some_and(|set| set.contains(m));
        for (ty, member) in [
            ("TiesAt", "of_deliverable"),
            ("TiesTable", "test_tie_counts"),
            ("TiesEditing", "restamp"),
            ("CommitSpan", "follow"),
            ("TiesEdit", "nodes"),
        ] {
            assert!(has_member(ty, member), "missing {ty}::{member} in {refs:?}");
        }
        assert!(
            !has_member("TieRows", "parts")
                && !has_member("TiesAt", "may")
                && !has_member("TiesEdit", "restamp"),
            "another crate's method leaked into {refs:?}"
        );
        assert!(
            !refs.get("fair_ties").is_some_and(|s| s.contains(".may()")),
            "another crate's method leaked into {refs:?}"
        );
    }

    #[test]
    fn extracts_clippy_canonical_paths_and_defining_module_hints() {
        let toml = r#"
allow-unwrap-in-tests = true

disallowed-methods = [
    # Comment mentioning "fair_ties::fake::Ignored::call"
    { path = "fair_ties::declared::TiedParts::new", reason = "owner [with ] bracket", replacement = "fair_ties::replacement::Ignored::call", allow-invalid = true },
    { path = 'fair_ties::ties::table::TiesEdit::nodes', reason = 'use "fair_ties::fake::Quoted::call"', allow-invalid = true },
    "fair_ties::ties::table::TiesEdit::within",
    { path = "fair_project::Snapshot::with", reason = "other crate" } ]

disallowed-macros = [
    { path = "fair_ties::macro_ignored", reason = "macro should not leak" },
]

disallowed-types = [
    { path = "fair_ties::Secret", reason = "crate root" },
    { path = "fair_ties::internal::Hidden", reason = "submodule" },
]
"#;
        let paths = extract_clippy_canonical_paths(toml, "fair_ties").unwrap();
        assert_eq!(
            paths,
            vec![
                "fair_ties::Secret",
                "fair_ties::declared::TiedParts::new",
                "fair_ties::internal::Hidden",
                "fair_ties::ties::table::TiesEdit::nodes",
                "fair_ties::ties::table::TiesEdit::within",
            ]
        );
        assert_eq!(
            clippy_defining_module_hint("fair_ties::Secret"),
            Some(DefiningModuleHint::CrateRoot)
        );
        assert_eq!(
            clippy_defining_module_hint("fair_ties::declared::TiedParts::new"),
            Some(DefiningModuleHint::Submodule("declared".to_owned()))
        );
        assert_eq!(
            clippy_defining_module_hint("fair_ties::ties::table::TiesEdit::nodes"),
            Some(DefiningModuleHint::Submodule("ties/table".to_owned()))
        );
        assert_eq!(
            clippy_defining_module_hint("fair_project::Snapshot::with"),
            Some(DefiningModuleHint::CrateRoot)
        );
    }

    #[test]
    fn downstream_trait_bounds_follow_derives_keys_parses_helpers_and_op_hints() {
        let saved_path: RepoPath = "crates/consumer/src/saved.rs".parse().expect("path");
        let saved_src = r"
use std::collections::BTreeSet;

use fair_ties::{Link, TieRole, TiesTable};
use serde::Serialize;

#[derive(Clone, Debug, Default, Serialize)]
pub struct Saved {
    pub table: TiesTable,
    pub roles: BTreeSet<TieRole>,
    #[serde(skip)]
    pub link: Option<Link>,
}

pub fn store<T: Print>(value: &T) {}
";
        let show_path: RepoPath = "crates/consumer/src/show.rs".parse().expect("path");
        let show_src = r#"
use fair_ties::{CodeFacts, Fallen, FileAt, Link, TiesTable};

fn show(link: &Link, table: &TiesTable, why: &Fallen, facts: &CodeFacts, raw: &str) -> String {
    let _ = raw.parse::<FileAt>();
    let _ = fair_base::OwnWords::words(why);
    let _ = text(facts);
    let _ = link.words();
    let _ = Disk::read::<TiesTable>(path);
    for (node, role) in table.roles_of() {
        let _ = role.to_string();
    }
    store(table);
    let marked = table.marked(None, None);
    store(&marked);
    let _ = fair_ties::codes::TiesCode::Gone;
    format!("{link}")
}

#[cfg(test)]
mod tests {
    const MOCK: &str = "fair_ties::fake::Ignored::call";
}
"#;
        let mut hints = TargetApiHints::default();
        hints.known_types.insert("MarkedTable".to_owned());
        hints.known_types.insert("TieRole".to_owned());
        hints.record_fair_op_return(
            "roles_of",
            "pub op roles_of(self) → set[(NodeKey, TieRole)] = ...",
        );
        hints.record_fair_op_return(
            "marked",
            "pub op marked(self, ours_label: Cell?, theirs_label: Cell?) → MarkedTable = ...",
        );
        let sources = strip_consumer_sources(&[
            (saved_path, saved_src.to_owned()),
            (show_path, show_src.to_owned()),
        ]);
        let usage = collect_downstream_usage("fair_ties", &sources, &hints);
        let bounds = |ty: &str| -> Vec<&str> {
            usage
                .trait_bounds
                .get(ty)
                .map_or_default(|set| set.iter().map(String::as_str).collect())
        };
        assert_eq!(
            bounds("TiesTable"),
            ["Clone", "Debug", "Default", "Format", "Print", "Serialize"]
        );
        assert_eq!(
            bounds("TieRole"),
            ["Clone", "Debug", "Display", "Ord", "Serialize"]
        );
        assert_eq!(bounds("Link"), ["Clone", "Debug", "Display", "OwnWords"]);
        assert_eq!(bounds("Fallen"), ["OwnWords"]);
        assert_eq!(bounds("CodeFacts"), ["Display"]);
        assert_eq!(bounds("FileAt"), ["FromStr"]);
        assert_eq!(bounds("MarkedTable"), ["Print"]);
        assert!(
            usage
                .api_refs
                .get("pub mod codes")
                .is_some_and(|m| m.contains("TiesCode")),
            "{:?}",
            usage.api_refs
        );
        assert!(
            !usage.api_refs.contains_key("pub mod fake"),
            "a test-only string leaked into {:?}",
            usage.api_refs
        );
        let mut rendered = String::new();
        render_downstream_usage("fair_ties", &usage, &mut rendered);
        assert!(rendered.contains("- `FileAt`: FromStr"), "{rendered}");
    }
}
