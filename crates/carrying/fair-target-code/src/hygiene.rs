//! Token/AST-based hard crate-root lint and structural hygiene ratchet for `adopted = true` crates.
//!
//! Enforces three invariants during `BodiesLayer::accept()` (both `Carry` and `Back`):
//! 1. Crate-root lint attributes (`#![forbid(unsafe_code, clippy::disallowed_methods,
//!    clippy::disallowed_types)]` and `#![deny(dead_code, unreachable_pub, unnameable_types)]`),
//!    supporting binary `src/main.rs` + `src/app.rs` firewalls and workspace-inherited lints.
//! 2. Zero production `#[allow(...)]` / `#![allow(...)]` or unreasoned `#[expect(...)]` in `src/`
//!    (via `fair-code`'s tree-sitter hygiene scan, exempting `#[cfg(test)]` / `#[test]`).
//! 3. No scattered inherent `impl Type` blocks outside `Type`'s declaring module, direct parent
//!    module, or direct child submodule (allowing all trait impls and `#[cfg(test)]` blocks).

use std::collections::{BTreeMap, BTreeSet};

use fair_base::{FileOf, Files, FilesAs as _, InDeliverable, NodeKey, RepoPath};
use fair_code::{CodeItems, CodeType, FieldShape, ItemKind, ItemShape, Manifest, ReadFile};
use fair_layer::{Accepting, LayerError, Offered, Over, Writing};
use fair_ties::{CodeRole, Tie, TieRole};

use crate::krate::Crate;

/// Lints required at `#![forbid(...)]` strength on every `adopted = true` crate.
pub(crate) const REQUIRED_FORBID_LINTS: &[&str] = &[
    "unsafe_code",
    "clippy::disallowed_methods",
    "clippy::disallowed_types",
];

/// Lints required at `#![deny(...)]` (or stronger `#![forbid(...)]`) strength on every
/// `adopted = true` crate.
pub(crate) const REQUIRED_DENY_LINTS: &[&str] =
    &["dead_code", "unreachable_pub", "unnameable_types"];

const LIB_RS: &str = "src/lib.rs";
const MAIN_RS: &str = "src/main.rs";
const APP_RS: &str = "src/app.rs";
const CARGO_TOML: &str = "Cargo.toml";

/// Whether `file` is a Rust source module under `src/`.
pub(crate) fn is_src_rust_file(file: &InDeliverable) -> bool {
    let text = file.to_string();
    text.starts_with("src/")
        && std::path::Path::new(&text)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("rs"))
}

/// Whether `file` is a crate root (`src/lib.rs` or `src/main.rs`) or the binary firewall (`src/app.rs`).
pub(crate) fn is_lint_root_file(file: &InDeliverable) -> bool {
    matches!(file.to_string().as_str(), LIB_RS | MAIN_RS | APP_RS)
}

/// Whether `file` is the crate manifest (`Cargo.toml`).
pub(crate) fn is_manifest_file(file: &InDeliverable) -> bool {
    file.to_string() == CARGO_TOML
}

/// Resolves lints configured in the crate's `Cargo.toml` (and `[workspace.lints]` ONLY when the
/// package declares `[lints] workspace = true`, checking `pkg` itself first for root packages and
/// then walking ancestors).
fn manifest_lint_levels(
    krate: &Crate,
    files: &dyn Files,
    prefer_tree: bool,
) -> Result<(BTreeSet<String>, BTreeSet<String>), LayerError> {
    let cargo_rel = fair_base::fixed!(InDeliverable, "Cargo.toml");
    let pkg = if prefer_tree {
        match files.read_as::<Manifest>(&krate.tree_path(&cargo_rel))? {
            FileOf::Read(manifest) => Some(manifest),
            FileOf::Malformed(_) => None,
            FileOf::Absent => files
                .read_as::<Manifest>(&krate.path(&cargo_rel))?
                .present()
                .ok()
                .flatten(),
        }
    } else {
        files
            .read_as::<Manifest>(&krate.path(&cargo_rel))?
            .present()
            .ok()
            .flatten()
    };
    let Some(pkg) = pkg else {
        return Ok((BTreeSet::new(), BTreeSet::new()));
    };
    let (mut forbids, mut denies) = pkg.package_lints_by_level();
    if pkg.inherits_workspace_lints()
        && let Some(workspace) = workspace_of(krate, pkg, files)?
    {
        let (ws_forbids, ws_denies) = workspace.workspace_lints_by_level();
        forbids.extend(ws_forbids);
        denies.extend(ws_denies);
    }
    Ok((forbids, denies))
}

/// The manifest of the workspace that `krate`, whose own manifest is `pkg`, belongs to: `pkg` where it declares one, else that of the nearest folder above that does.
pub(crate) fn workspace_of(
    krate: &Crate,
    pkg: Manifest,
    files: &dyn Files,
) -> Result<Option<Manifest>, LayerError> {
    if pkg.is_workspace() {
        return Ok(Some(pkg));
    }
    let mut dir = krate.folder().parent();
    while let Some(ancestor) = dir {
        let path = fair_base::fixed!(InDeliverable, "Cargo.toml").under(&ancestor);
        let above = files.read_as::<Manifest>(&path)?.present().ok().flatten();
        if let Some(workspace) = above.filter(Manifest::is_workspace) {
            return Ok(Some(workspace));
        }
        dir = ancestor.parent();
    }
    Ok(None)
}

/// Which layer tree is being checked for required crate-root lints.
#[derive(Clone, Copy)]
enum LintTarget<'a> {
    /// Skeleton copies in a layer's folder: checks `#![forbid(...)]` only; `#![deny(...)]`
    /// waits for `bodies`.
    SkeletonTree,
    /// Real crate `src/` under `bodies`: checks `#![forbid(...)]` always, and `#![deny(...)]` on
    /// any crate root that is in `checked` or is no longer a skeleton stub.
    CrateCode {
        checked: &'a BTreeSet<InDeliverable>,
        stood: Option<&'a dyn Files>,
    },
}

/// The required lints that one crate root lacks.
#[derive(Default)]
struct MissingLints {
    forbids: Vec<&'static str>,
    denies: Vec<&'static str>,
}

/// Checks required crate-root `#![forbid(...)]` and `#![deny(...)]` attributes on an `adopted = true`
/// crate using `fair-code`'s tree-sitter AST inner-attribute extraction.
///
/// Checks `src/lib.rs` when present AND independently checks `src/main.rs` (accepting the binary
/// firewall on `src/app.rs` when present). Skips `REQUIRED_DENY_LINTS` on a crate root that is
/// still an unowned `// fair-skeleton-stub` (so a `Cargo.toml` tile running before the root tile
/// is never blocked on a file it cannot edit), while still enforcing `REQUIRED_DENY_LINTS` once
/// the root is no longer a stub or appears in `checked`.
///
/// A lint that the root lacked already in the files `stood`, where the task has some, is not refused.
pub(crate) fn refuse_missing_crate_lints(
    over: &Over<'_>,
    krate: &Crate,
    (files, stood): (&dyn Files, Option<&dyn Files>),
    checked: &BTreeSet<InDeliverable>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    let target = LintTarget::CrateCode { checked, stood };
    refuse_missing_crate_lints_impl(over, krate, files, target, out)
}

/// What the crate root `root`, with its firewall `app` where it has one, lacked in the files `stood`.
/// A root that was not there or was still a stub lacked nothing.
fn lints_that_stood_missing(
    over: &Over<'_>,
    krate: &Crate,
    stood: &dyn Files,
    root: &InDeliverable,
    app: Option<&InDeliverable>,
) -> Result<MissingLints, LayerError> {
    let read = |file: &InDeliverable| match over.reading().read_in(&krate.path(file), stood) {
        Ok(read) => Ok(read.filter(|read| !read.is_skeleton_stub())),
        Err(why) if why.file().is_some() => Ok(None),
        Err(why) => Err(LayerError::from(why)),
    };
    let root = read(root)?;
    let Some(items) = root.as_ref().and_then(ReadFile::items) else {
        return Ok(MissingLints::default());
    };
    let app = app.map(read).transpose()?.flatten();
    let manifest = manifest_lint_levels(krate, stood, false)?;
    let app = app.as_ref().and_then(ReadFile::items);
    Ok(missing_lints(items, app, &manifest))
}

/// Checks required crate-root `#![forbid(...)]` attributes on skeleton copies in a layer's folder
/// (falling back to live `src/` where a copy is absent) for `adopted = true` crates.
/// `#![deny(dead_code, unreachable_pub, unnameable_types)]` is deferred to `bodies` so `todo!()`
/// skeletons do not trip `dead_code`.
pub(crate) fn refuse_missing_crate_lints_in_tree(
    over: &Over<'_>,
    krate: &Crate,
    files: &dyn Files,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    refuse_missing_crate_lints_impl(over, krate, files, LintTarget::SkeletonTree, out)
}

fn read_lint_root(
    over: &Over<'_>,
    krate: &Crate,
    files: &dyn Files,
    rel: &InDeliverable,
    prefer_tree: bool,
    out: &mut Writing<'_, Accepting>,
) -> Result<(RepoPath, Option<ReadFile>), LayerError> {
    if prefer_tree {
        let tree_path = krate.tree_path(rel);
        match over.reading().read_in(&tree_path, files) {
            Ok(Some(read)) => return Ok((tree_path, Some(read))),
            Ok(None) => {}
            Err(why) if why.file().is_some() => {
                out.refuse(fair_base::CitedText::from(&why));
                return Ok((tree_path, None));
            }
            Err(why) => return Err(why.into()),
        }
    }
    let path = krate.path(rel);
    match over.reading().read_in(&path, files) {
        Ok(read) => Ok((path, read)),
        Err(why) if why.file().is_some() => {
            out.refuse(fair_base::CitedText::from(&why));
            Ok((path, None))
        }
        Err(why) => Err(why.into()),
    }
}

fn refuse_missing_crate_lints_impl(
    over: &Over<'_>,
    krate: &Crate,
    files: &dyn Files,
    target: LintTarget<'_>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    let prefer_tree = matches!(target, LintTarget::SkeletonTree);
    let lib_file = fair_base::fixed!(InDeliverable, "src/lib.rs");
    let main_file = fair_base::fixed!(InDeliverable, "src/main.rs");
    let app_file = fair_base::fixed!(InDeliverable, "src/app.rs");

    let (lib_path, lib_read) = read_lint_root(over, krate, files, &lib_file, prefer_tree, out)?;
    let (main_path, main_read) = read_lint_root(over, krate, files, &main_file, prefer_tree, out)?;
    let (_, app_read) = read_lint_root(over, krate, files, &app_file, prefer_tree, out)?;

    let lib_items = lib_read.as_ref().and_then(ReadFile::items);
    let main_items = main_read.as_ref().and_then(ReadFile::items);
    if lib_items.is_none() && main_items.is_none() {
        return Ok(());
    }

    let manifest = manifest_lint_levels(krate, files, prefer_tree)?;
    let stood = |root, app| match target {
        LintTarget::CrateCode {
            stood: Some(files), ..
        } => lints_that_stood_missing(over, krate, files, root, app),
        LintTarget::CrateCode { stood: None, .. } | LintTarget::SkeletonTree => {
            Ok(MissingLints::default())
        }
    };
    let check_denies = |file: &InDeliverable, read: Option<&ReadFile>| -> bool {
        match target {
            LintTarget::SkeletonTree => false,
            LintTarget::CrateCode { checked, .. } => {
                checked.contains(file) || read.is_some_and(|r| !r.is_skeleton_stub())
            }
        }
    };
    if let Some(items) = lib_items {
        check_crate_lint_target(
            &lib_path,
            (items, None),
            &manifest,
            &stood(&lib_file, None)?,
            check_denies(&lib_file, lib_read.as_ref()),
            out,
        );
    }
    if let Some(items) = main_items {
        check_crate_lint_target(
            &main_path,
            (items, app_read.as_ref().and_then(ReadFile::items)),
            &manifest,
            &stood(&main_file, Some(&app_file))?,
            check_denies(&main_file, main_read.as_ref()),
            out,
        );
    }
    Ok(())
}

fn as_str_set(list: &[Box<str>]) -> BTreeSet<&str> {
    list.iter().map(AsRef::as_ref).collect()
}

/// The required lints that a crate root (`src/lib.rs`, or `src/main.rs` paired with optional
/// `src/app.rs` firewall) lacks, given those its manifest forbids and denies.
fn missing_lints(
    root_items: &CodeItems,
    app_items: Option<&CodeItems>,
    (manifest_forbids, manifest_denies): &(BTreeSet<String>, BTreeSet<String>),
) -> MissingLints {
    let root_forbids = as_str_set(root_items.crate_forbids());
    let root_denies = as_str_set(root_items.crate_denies());
    let root_warns = as_str_set(root_items.crate_warns());
    let app_forbids = app_items.map_or_default(|items| as_str_set(items.crate_forbids()));
    let app_denies = app_items.map_or_default(|items| as_str_set(items.crate_denies()));
    let app_warns = app_items.map_or_default(|items| as_str_set(items.crate_warns()));

    let forbid_downgraded = |lint: &str| -> bool {
        if root_warns.contains(lint) || app_warns.contains(lint) {
            return true;
        }
        if app_items.is_some() {
            app_denies.contains(lint) || (root_denies.contains(lint) && !app_forbids.contains(lint))
        } else {
            root_denies.contains(lint)
        }
    };
    let deny_downgraded =
        |lint: &str| -> bool { root_warns.contains(lint) || app_warns.contains(lint) };

    let mut effective_forbids: BTreeSet<&str> = BTreeSet::new();
    for lint in root_forbids
        .iter()
        .copied()
        .chain(app_forbids.iter().copied())
        .chain(manifest_forbids.iter().map(String::as_str))
    {
        if !forbid_downgraded(lint) {
            effective_forbids.insert(lint);
        }
    }

    let mut effective_denies: BTreeSet<&str> = BTreeSet::new();
    for lint in effective_forbids
        .iter()
        .copied()
        .chain(root_denies.iter().copied())
        .chain(app_denies.iter().copied())
        .chain(manifest_forbids.iter().map(String::as_str))
        .chain(manifest_denies.iter().map(String::as_str))
    {
        if !deny_downgraded(lint) {
            effective_denies.insert(lint);
        }
    }

    let lacks = |required: &[&'static str], held: &BTreeSet<&str>| {
        (required.iter().copied())
            .filter(|lint| !held.contains(lint))
            .collect()
    };
    MissingLints {
        forbids: lacks(REQUIRED_FORBID_LINTS, &effective_forbids),
        denies: lacks(REQUIRED_DENY_LINTS, &effective_denies),
    }
}

/// Refuses the required crate-root `forbid` (and, when `require_denies`, `deny`) lints that one
/// target lacks and did not lack as it `stood`.
fn check_crate_lint_target(
    report_path: &RepoPath,
    (root_items, app_items): (&CodeItems, Option<&CodeItems>),
    manifest: &(BTreeSet<String>, BTreeSet<String>),
    stood: &MissingLints,
    require_denies: bool,
    out: &mut Writing<'_, Accepting>,
) {
    let root_denies = as_str_set(root_items.crate_denies());
    let root_warns = as_str_set(root_items.crate_warns());
    let app_denies = app_items.map_or_default(|items| as_str_set(items.crate_denies()));
    let app_warns = app_items.map_or_default(|items| as_str_set(items.crate_warns()));
    let MissingLints {
        forbids: mut missing_forbids,
        denies: mut missing_denies,
    } = missing_lints(root_items, app_items, manifest);
    missing_forbids.retain(|lint| !stood.forbids.contains(lint));
    missing_denies.retain(|lint| !stood.denies.contains(lint));
    if !missing_forbids.is_empty() {
        let downgraded_deny: Vec<&str> = missing_forbids
            .iter()
            .copied()
            .filter(|lint| root_denies.contains(lint) || app_denies.contains(lint))
            .collect();
        let downgraded_warn: Vec<&str> = missing_forbids
            .iter()
            .copied()
            .filter(|lint| root_warns.contains(lint) || app_warns.contains(lint))
            .collect();
        let extra = downgrade_note(&downgraded_deny, &downgraded_warn);
        out.refuse(
            fair_base::CitedText::new()
                .cite(fair_base::Cited::from(report_path.clone()))
                .text(&format!(
                    " lacks required `#![forbid(...)]` crate lint(s): {}{extra}; declare `#![forbid(unsafe_code, clippy::disallowed_methods, clippy::disallowed_types)]`",
                    missing_forbids.join(", ")
                )),
        );
    }

    if !require_denies {
        return;
    }
    if !missing_denies.is_empty() {
        let downgraded_warn: Vec<&str> = missing_denies
            .iter()
            .copied()
            .filter(|lint| root_warns.contains(lint) || app_warns.contains(lint))
            .collect();
        let extra = downgrade_note(&[], &downgraded_warn);
        out.refuse(
            fair_base::CitedText::new()
                .cite(fair_base::Cited::from(report_path.clone()))
                .text(&format!(
                    " lacks required `#![deny(...)]` crate lint(s): {}{extra}; declare `#![deny(dead_code, unreachable_pub, unnameable_types)]`",
                    missing_denies.join(", ")
                )),
        );
    }
}

fn downgrade_note(downgraded_deny: &[&str], downgraded_warn: &[&str]) -> String {
    let mut notes = Vec::new();
    if !downgraded_deny.is_empty() {
        notes.push(format!(
            "downgraded to `#![deny(...)]`: {}",
            downgraded_deny.join(", ")
        ));
    }
    if !downgraded_warn.is_empty() {
        notes.push(format!(
            "downgraded to `#![warn(...)]`: {}",
            downgraded_warn.join(", ")
        ));
    }
    if notes.is_empty() {
        String::new()
    } else {
        format!(" ({})", notes.join("; "))
    }
}

/// Collects every `.rs` source module path under `src/` for `krate` across both `krate.modules()`
/// and `files` (so sibling modules not in the current tile are always resolved accurately).
fn all_crate_src_modules(
    krate: &Crate,
    files: &dyn Files,
) -> Result<BTreeSet<InDeliverable>, LayerError> {
    let mut modules = BTreeSet::new();
    for (_, file) in krate.modules() {
        if is_src_rust_file(file) {
            modules.insert(file.clone());
        }
    }
    for path in files.paths(krate.folder())? {
        if let Some(file) = krate.file_of(&path)
            && is_src_rust_file(&file)
        {
            modules.insert(file);
        }
    }
    Ok(modules)
}

/// Builds a map from each module under `src/` to its declaring parent module.
fn module_parent_map(
    krate: &Crate,
    modules: &BTreeSet<InDeliverable>,
) -> BTreeMap<InDeliverable, InDeliverable> {
    let mut parents = BTreeMap::new();
    for file in modules {
        if Crate::is_crate_root(file) {
            continue;
        }
        if let Some((_, parent)) = krate.parent_of(file) {
            parents.insert(file.clone(), parent.clone());
            continue;
        }
        if let Some((_, candidates)) = krate.declared_by(file)
            && let Some(parent) = candidates.into_iter().find(|cand| modules.contains(cand))
        {
            parents.insert(file.clone(), parent);
        }
    }
    parents
}

/// Whether an inherent `impl` in `impl_file` is permitted for a type declared in `decl_file`:
/// 1. same module (`impl_file == decl_file`),
/// 2. direct parent module (`parent(decl_file) == impl_file`), or
/// 3. direct child submodule (`parent(impl_file) == decl_file`).
fn is_allowed_impl_location(
    decl_file: &InDeliverable,
    impl_file: &InDeliverable,
    parents: &BTreeMap<InDeliverable, InDeliverable>,
) -> bool {
    decl_file == impl_file
        || parents.get(decl_file) == Some(impl_file)
        || parents.get(impl_file) == Some(decl_file)
}

/// Extracts the target type name of an inherent `impl` item (`impl Foo`, `impl<'a, T> Foo<'a, T>`,
/// `impl super::Foo`), returning `None` for trait impls (`impl Trait for Type`).
fn inherent_impl_target(item: &fair_code::CodeItem) -> Option<&str> {
    let ItemShape::Impl(imp) = item.shape()? else {
        return None;
    };
    if imp.implements.is_some() {
        return None;
    }
    match &imp.ty {
        CodeType::Path(path) => {
            let name = path.last_name();
            (!name.is_empty()).then_some(name)
        }
        _ => None,
    }
}

/// Refuses any non-test inherent `impl Type` block in `target_files` when `Type` (`struct`, `enum`,
/// or `union`) is declared in another module of the crate that is neither the same module, its
/// direct parent module, nor its direct child submodule. Trait impls and `#[cfg(test)]` blocks are
/// always allowed. So is a block for a type that its file held one of already in the files `stood`,
/// where the task has some.
pub(crate) fn refuse_scattered_inherent_impls(
    over: &Over<'_>,
    krate: &Crate,
    (files, stood): (&dyn Files, Option<&dyn Files>),
    target_files: &BTreeSet<InDeliverable>,
    unreadable: &BTreeSet<RepoPath>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    if target_files.is_empty() {
        return Ok(());
    }
    let all_modules = all_crate_src_modules(krate, files)?;
    let parents = module_parent_map(krate, &all_modules);

    let mut type_decls: BTreeMap<String, BTreeSet<InDeliverable>> = BTreeMap::new();
    let mut parsed_targets: BTreeMap<InDeliverable, CodeItems> = BTreeMap::new();

    for file in &all_modules {
        let path = krate.path(file);
        if unreadable.contains(&path) {
            continue;
        }
        let read = match over.reading().read_in(&path, files) {
            Ok(Some(read)) => read,
            Ok(None) => continue,
            Err(why) if why.file().is_some() => continue,
            Err(why) => return Err(why.into()),
        };
        let Some(items) = read.items() else {
            continue;
        };
        for item in items.every() {
            if item.test() {
                continue;
            }
            let kind = item.kind();
            if (kind == ItemKind::STRUCT || kind == ItemKind::ENUM || kind == ItemKind::UNION)
                && let Some(name) = item.name()
            {
                type_decls
                    .entry(name.to_string())
                    .or_default()
                    .insert(file.clone());
            }
        }
        if target_files.contains(file) {
            parsed_targets.insert(file.clone(), items.clone());
        }
    }

    for (impl_file, items) in &parsed_targets {
        let code_path = krate.path(impl_file);
        let before = match stood.map(|files| over.reading().read_in(&code_path, files)) {
            Some(Ok(read)) => read,
            Some(Err(why)) if why.file().is_none() => return Err(why.into()),
            Some(Err(_)) | None => None,
        };
        let before = before.as_ref().and_then(ReadFile::items);
        let held: BTreeSet<&str> = (before.into_iter().flat_map(CodeItems::every))
            .filter(|item| !item.test())
            .filter_map(inherent_impl_target)
            .collect();
        let mut reported: BTreeSet<String> = BTreeSet::new();
        for item in items.every() {
            if item.test() {
                continue;
            }
            let Some(type_name) = inherent_impl_target(item) else {
                continue;
            };
            let Some(decl_files) = type_decls.get(type_name) else {
                continue;
            };
            let allowed = held.contains(type_name)
                || (decl_files.iter())
                    .any(|decl_file| is_allowed_impl_location(decl_file, impl_file, &parents));
            if !allowed && reported.insert(type_name.to_owned()) {
                let declared_in: Vec<String> = decl_files
                    .iter()
                    .map(|f| format!("`{}`", krate.path(f)))
                    .collect();
                out.refuse(
                    fair_base::CitedText::new()
                        .cite(fair_base::Cited::from(code_path.clone()))
                        .text(&format!(
                            " declares scattered inherent `impl {type_name}` outside its declaring module ({}); place inherent `impl` blocks only in `{type_name}`'s declaring module, direct parent module, or direct child submodule",
                            declared_in.join(", ")
                        )),
                );
            }
        }
    }
    Ok(())
}

/// Container type names considered keyed indexed maps for `via cost.table`.
const INDEXED_MAP_TYPES: &[&str] = &["BTreeMap", "HashMap", "IndexMap"];
/// Unindexed flat container type names rejected when a `via cost.table` struct has no keyed map.
const FLAT_COLLECTION_TYPES: &[&str] = &["BTreeSet", "HashSet", "Vec", "VecDeque"];

/// Collects design nodes in `over` that carry `via cost.table`, mapped to their cited names.
fn cost_table_nodes(over: &Over<'_>) -> BTreeMap<NodeKey, String> {
    let design = over.design();
    over.nodes()
        .filter_map(fair_lang::Part::as_node)
        .filter(|node| design.node_has_cost_table(node.key))
        .map(|node| (node.key, design.shown(node.key).cited().to_string()))
        .collect()
}

/// Collects design nodes in `over` that carry `via cost.budget`, mapped to `(cited_name, clause)`.
fn cost_budget_nodes(over: &Over<'_>) -> BTreeMap<NodeKey, (String, String)> {
    let design = over.design();
    over.nodes()
        .filter_map(fair_lang::Part::as_node)
        .filter_map(|node| {
            let clause = design.node_cost_budget(node.key)?;
            Some((
                node.key,
                (design.shown(node.key).cited().to_string(), clause),
            ))
        })
        .collect()
}

/// Appends brief guidance for any `via cost.table` records and `via cost.budget` operations
/// carried by `files`, surfacing indexed container and sub-quadratic algorithm contracts directly
/// to `skeleton` and `bodies` workers.
pub(crate) fn push_cost_guidance(
    over: &Over<'_>,
    krate: &Crate,
    files: &[&InDeliverable],
    include_algorithm_hints: bool,
    body: &mut String,
) {
    use std::fmt::Write as _;

    let design = over.design();
    let tables = cost_table_nodes(over);
    let budgets = cost_budget_nodes(over);
    if tables.is_empty() && budgets.is_empty() {
        return;
    }
    let mut table_names = BTreeSet::new();
    let mut budget_entries: BTreeMap<String, String> = BTreeMap::new();
    let mut carried_nodes = BTreeSet::new();
    for file in files {
        for node in krate
            .placed_at(file)
            .map(|(_, n)| n)
            .chain(krate.tied_at(file))
        {
            carried_nodes.insert(node);
            if let Some(label) = tables.get(&node) {
                table_names.insert(format!("`{label}`"));
            }
            if let Some((label, clause)) = budgets.get(&node)
                && (include_algorithm_hints
                    || !krate.has_pub_boundary()
                    || design.node_is_pub(node))
            {
                budget_entries.insert(label.clone(), clause.clone());
            }
        }
    }
    // Include budgeted child ops whose parent record is carried by `files` when the op is not
    // explicitly placed in a different module outside `files` (and is public during `skeleton`).
    for (&budget_key, (label, clause)) in &budgets {
        if !include_algorithm_hints && krate.has_pub_boundary() && !design.node_is_pub(budget_key) {
            continue;
        }
        if let Some(parent) = design.node(budget_key).and_then(|n| n.parent)
            && carried_nodes.contains(&parent)
        {
            let placed_elsewhere = krate
                .placed_in(budget_key)
                .any(|file| !files.contains(&file));
            if !placed_elsewhere {
                budget_entries.insert(label.clone(), clause.clone());
            }
        }
    }
    if !table_names.is_empty() {
        let list: Vec<String> = table_names.into_iter().collect();
        let _ = writeln!(
            body,
            "\nIndexed `via cost.table` container(s) ({}): back each struct with a keyed map (`BTreeMap`/`HashMap`/`IndexMap`, plus secondary index maps where queries look up by node/file/deliverable) rather than flat `BTreeSet`/`Vec` scans.",
            list.join(", ")
        );
    }
    if !budget_entries.is_empty() {
        let list: Vec<String> = budget_entries
            .into_iter()
            .map(|(label, clause)| format!("`{label}` ({clause})"))
            .collect();
        if include_algorithm_hints {
            let _ = writeln!(
                body,
                "\nComplexity-budgeted `via cost.budget` operation(s) ({}): keep every budgeted operation sub-quadratic (`O(N)` or `O(N log N)`), because scaling tests compare N=250 vs N=2000 inputs:\n\
                 - Use keyed map lookups (`.get(key)`, `.contains_key(key)`) instead of translating declarative `.fair` quantifiers (`∃ row ∈ ...`) into linear `.values().any(...)` or `.iter().find(...)` scans.\n\
                 - Precompute loop-invariant indexes or memos once per bulk call (grouped buckets, rename/path lookup maps, parent-to-children fold index, per-entry cached steps) rather than rebuilding or scanning them inside per-row loops.\n\
                 - Guard expensive fallback computations lazily so branches that do not use them never execute them.",
                list.join(", ")
            );
        } else {
            let _ = writeln!(
                body,
                "\nComplexity-budgeted `via cost.budget` operation(s) ({}): design internal structs and helper signatures so each budgeted operation can run in sub-quadratic (`O(N)` or `O(N log N)`) time using keyed maps and shared indexes.",
                list.join(", ")
            );
        }
    }
}

enum LocalTypeDef {
    Alias(CodeType),
    Struct(Box<[FieldShape]>),
}

/// Transparent wrapper types unwrapped when inspecting a `via cost.table` struct's field types.
const TRANSPARENT_WRAPPERS: &[&str] = &["Option", "Box", "Arc", "Rc", "RefCell", "Mutex", "RwLock"];

fn collect_type_defs_from(items: &CodeItems, defs: &mut BTreeMap<String, LocalTypeDef>) {
    for item in items.every() {
        if item.test() {
            continue;
        }
        let Some(name) = item.name().map(ToString::to_string) else {
            continue;
        };
        match item.shape() {
            Some(ItemShape::Alias { to, .. }) => {
                defs.entry(name)
                    .or_insert_with(|| LocalTypeDef::Alias(to.clone()));
            }
            Some(ItemShape::Fields { fields, .. }) if item.kind() == ItemKind::STRUCT => {
                defs.entry(name)
                    .or_insert_with(|| LocalTypeDef::Struct(fields.clone()));
            }
            _ => {}
        }
    }
}

fn collect_crate_type_defs(
    over: &Over<'_>,
    krate: &Crate,
    current_file: &InDeliverable,
    current_items: &CodeItems,
    files: &dyn Files,
    prefer_tree: bool,
) -> BTreeMap<String, LocalTypeDef> {
    let mut defs = BTreeMap::new();
    collect_type_defs_from(current_items, &mut defs);
    for (_, module) in krate.modules() {
        if module == current_file {
            continue;
        }
        let read = if prefer_tree {
            over.reading()
                .read_in(&krate.tree_path(module), files)
                .ok()
                .flatten()
                .or_else(|| {
                    over.reading()
                        .read_in(&krate.path(module), files)
                        .ok()
                        .flatten()
                })
        } else {
            over.reading()
                .read_in(&krate.path(module), files)
                .ok()
                .flatten()
        };
        if let Some(items) = read.as_ref().and_then(ReadFile::items) {
            collect_type_defs_from(items, &mut defs);
        }
    }
    defs
}

fn type_mentions_usize(ty: &CodeType) -> bool {
    ty.paths().iter().any(|p| p.last_name() == "usize")
}

fn is_index_scalar(ty: &CodeType) -> bool {
    match ty {
        CodeType::Path(p) => p.last_name() == "usize",
        _ => false,
    }
}

fn peel_wrapper_name(ty: &CodeType) -> Option<&str> {
    match ty {
        CodeType::Ref { to, .. } => peel_wrapper_name(to),
        CodeType::Path(path) => {
            let seg = path.last_name();
            if TRANSPARENT_WRAPPERS.contains(&seg) {
                path.args().first().and_then(peel_wrapper_name)
            } else {
                Some(seg)
            }
        }
        _ => None,
    }
}

fn is_multi_field_local_struct(
    ty: &CodeType,
    type_defs: &BTreeMap<String, LocalTypeDef>,
    visited: &mut BTreeSet<String>,
) -> bool {
    match ty {
        CodeType::Ref { to, .. } => is_multi_field_local_struct(to, type_defs, visited),
        CodeType::Path(path) => {
            let seg = path.last_name();
            if TRANSPARENT_WRAPPERS.contains(&seg) {
                return path
                    .args()
                    .first()
                    .is_some_and(|inner| is_multi_field_local_struct(inner, type_defs, visited));
            }
            if let Some(def) = type_defs.get(seg)
                && visited.insert(seg.to_owned())
            {
                let res = match def {
                    LocalTypeDef::Alias(to) => is_multi_field_local_struct(to, type_defs, visited),
                    LocalTypeDef::Struct(fields) => {
                        fields.len() >= 2
                            || (fields.len() == 1
                                && is_multi_field_local_struct(&fields[0].ty, type_defs, visited))
                    }
                };
                visited.remove(seg);
                return res;
            }
            false
        }
        _ => false,
    }
}

struct CostTableScan<'a> {
    fair_map_fields: &'a BTreeSet<String>,
    type_defs: &'a BTreeMap<String, LocalTypeDef>,
    visited: BTreeSet<String>,
    has_table_index_map: bool,
    map_key_types: BTreeSet<String>,
    flat_containers: BTreeSet<&'static str>,
    unindexed_record_sets: Vec<(&'static str, Option<String>)>,
}

impl CostTableScan<'_> {
    fn visit(&mut self, ty: &CodeType, top_field_name: Option<&str>) {
        match ty {
            CodeType::Ref { to, .. } => self.visit(to, top_field_name),
            CodeType::Slice { of: elem, .. } => {
                if !is_index_scalar(elem) {
                    self.flat_containers.insert("slice");
                }
            }
            CodeType::Path(path) => self.visit_path(path, top_field_name),
            CodeType::Tuple(parts) => {
                for part in parts {
                    self.visit(part, top_field_name);
                }
            }
            CodeType::Param(_) | CodeType::Bounds(_) | CodeType::Never | CodeType::Unread => {}
        }
    }

    fn visit_path(&mut self, path: &fair_code::TypePath, top_field_name: Option<&str>) {
        let seg = path.last_name();
        if TRANSPARENT_WRAPPERS.contains(&seg) {
            if let Some(inner) = path.args().first() {
                self.visit(inner, top_field_name);
            }
            return;
        }
        if INDEXED_MAP_TYPES.contains(&seg) {
            let val_has_usize = path.args().get(1).is_some_and(type_mentions_usize);
            let is_metadata_map =
                top_field_name.is_some_and(|name| self.fair_map_fields.contains(name));
            if !is_metadata_map || val_has_usize {
                self.has_table_index_map = true;
                if let Some(key_name) = path.args().first().and_then(peel_wrapper_name) {
                    self.map_key_types.insert(key_name.to_owned());
                }
            }
            return;
        }
        if let Some(&flat) = FLAT_COLLECTION_TYPES.iter().find(|&&c| c == seg) {
            if !path.args().first().is_some_and(is_index_scalar) {
                self.flat_containers.insert(flat);
                if matches!(flat, "BTreeSet" | "HashSet")
                    && let Some(elem) = path.args().first()
                    && is_multi_field_local_struct(elem, self.type_defs, &mut BTreeSet::new())
                {
                    let elem_name = peel_wrapper_name(elem).map(str::to_owned);
                    self.unindexed_record_sets.push((flat, elem_name));
                }
            }
            return;
        }
        if let Some(def) = self.type_defs.get(seg)
            && self.visited.insert(seg.to_owned())
        {
            match def {
                LocalTypeDef::Alias(to) => self.visit(to, top_field_name),
                LocalTypeDef::Struct(inner_fields) => {
                    for inner in inner_fields {
                        self.visit(&inner.ty, top_field_name);
                    }
                }
            }
            self.visited.remove(seg);
        }
    }
}

fn resolve_cost_table_structs(
    over: &Over<'_>,
    krate: &Crate,
    file: &InDeliverable,
    tables: &BTreeMap<NodeKey, String>,
    offered: &Offered<'_>,
) -> Result<BTreeMap<String, (NodeKey, String)>, LayerError> {
    let carries = TieRole::code(CodeRole::CARRIES);
    let places = TieRole::code(CodeRole::PLACES);
    let removed_ties: Vec<&Tie> = offered
        .stated()
        .iter()
        .filter(|r| r.removes())
        .map(fair_layer::StatedRow::tie)
        .collect();
    let mut removed_places_nodes: BTreeSet<NodeKey> = BTreeSet::new();
    for &tie in &removed_ties {
        if tie.role() == places
            && let Some((node, _)) = tie.node_code_at(file)
        {
            removed_places_nodes.insert(node);
        }
    }

    let mut struct_to_node: BTreeMap<String, (NodeKey, String)> = BTreeMap::new();
    for row in over.rows()? {
        if removed_ties.contains(&row.tie()) {
            continue;
        }
        if row.tie().role() == carries
            && let Some((node, Some(sym))) = row.tie().node_code_at(file)
            && let Some(label) = tables.get(&node)
        {
            struct_to_node.insert(sym.to_string(), (node, label.clone()));
        }
    }
    for row in offered.stated().iter().filter(|r| !r.removes()) {
        if row.tie().role() == carries
            && let Some((node, Some(sym))) = row.tie().node_code_at(file)
            && let Some(label) = tables.get(&node)
        {
            struct_to_node.insert(sym.to_string(), (node, label.clone()));
        } else if row.tie().role() == places
            && let Some((node, _)) = row.tie().node_code_at(file)
            && let Some(label) = tables.get(&node)
            && let Some((ident, _, _)) = krate.answer(node)
        {
            struct_to_node
                .entry(ident.to_string())
                .or_insert_with(|| (node, label.clone()));
        }
    }
    for (_, node) in krate.placed_at(file) {
        if removed_places_nodes.contains(&node) {
            continue;
        }
        if let Some(label) = tables.get(&node)
            && let Some((ident, _, _)) = krate.answer(node)
        {
            struct_to_node
                .entry(ident.to_string())
                .or_insert_with(|| (node, label.clone()));
        }
    }
    Ok(struct_to_node)
}

/// Refuses any non-test struct in `items` carrying a `via cost.table` design node when its fields
/// hold flat unindexed collection(s) (`BTreeSet`/`HashSet`/`Vec`/`VecDeque`/`Box<[T]>`) with zero
/// table-indexing maps (`BTreeMap`/`HashMap`/`IndexMap` other than pre-existing `.fair` metadata
/// maps, or maps whose value references `usize` indices), expanding same-crate aliases and wrapper
/// structs and honoring tie removals and `places` relocations in `offered.stated()`.
pub(crate) fn refuse_cost_table_unindexed(
    over: &Over<'_>,
    krate: &Crate,
    file: &InDeliverable,
    report_path: &RepoPath,
    items: &CodeItems,
    offered: &Offered<'_>,
    out: &mut Writing<'_, Accepting>,
) -> Result<(), LayerError> {
    let tables = cost_table_nodes(over);
    if tables.is_empty() {
        return Ok(());
    }
    let struct_to_node = resolve_cost_table_structs(over, krate, file, &tables, offered)?;
    if struct_to_node.is_empty() {
        return Ok(());
    }

    let prefer_tree = report_path == &krate.tree_path(file);
    let type_defs = collect_crate_type_defs(over, krate, file, items, offered.files(), prefer_tree);

    for item in items.every() {
        if item.test() || item.kind() != ItemKind::STRUCT {
            continue;
        }
        let Some(name) = item.name().map(ToString::to_string) else {
            continue;
        };
        let Some((node_key, label)) = struct_to_node.get(&name) else {
            continue;
        };
        let Some(ItemShape::Fields { fields, .. }) = item.shape() else {
            continue;
        };
        let fair_map_fields = over.design().node_record_map_fields(*node_key);
        let mut scan = CostTableScan {
            fair_map_fields: &fair_map_fields,
            type_defs: &type_defs,
            visited: BTreeSet::new(),
            has_table_index_map: false,
            map_key_types: BTreeSet::new(),
            flat_containers: BTreeSet::new(),
            unindexed_record_sets: Vec::new(),
        };
        for field in fields {
            let field_name = field.name.as_ref().map(ToString::to_string);
            scan.visit(&field.ty, field_name.as_deref());
        }
        let bad_record_sets: BTreeSet<&'static str> = scan
            .unindexed_record_sets
            .into_iter()
            .filter(|(_, elem)| {
                !(scan.has_table_index_map
                    && elem
                        .as_deref()
                        .is_some_and(|name| scan.map_key_types.contains(name)))
            })
            .map(|(flat, _)| flat)
            .collect();
        if !bad_record_sets.is_empty() {
            let set_list: Vec<&str> = bad_record_sets.into_iter().collect();
            out.refuse(
                fair_base::CitedText::new()
                    .cite(fair_base::Cited::from(report_path.clone()))
                    .text(&format!(
                        " backs `via cost.table` record `{label}` in struct `{name}` with unindexed record set(s) ({}); store primary row records in a keyed map (`BTreeMap`/`HashMap`/`IndexMap`) or `Vec` with secondary `usize` lookup maps",
                        set_list.join(", ")
                    )),
            );
        } else if !scan.has_table_index_map && !scan.flat_containers.is_empty() {
            let flat_list: Vec<&str> = scan.flat_containers.into_iter().collect();
            out.refuse(
                fair_base::CitedText::new()
                    .cite(fair_base::Cited::from(report_path.clone()))
                    .text(&format!(
                        " backs `via cost.table` record `{label}` in struct `{name}` with unindexed flat collection(s) ({}) and no table-indexing map (`BTreeMap`/`HashMap`/`IndexMap`); store entries or secondary `usize` lookup indexes in a keyed map",
                        flat_list.join(", ")
                    )),
            );
        }
    }
    Ok(())
}
