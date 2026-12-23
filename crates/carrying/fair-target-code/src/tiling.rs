//! Coupling-aware hierarchical module tree construction for `bodies` tiling.
//!
//! Replaces flat alphabetical module lists with a deterministic tree mirroring the crate's Rust
//! module directory hierarchy, ordering sibling modules inside each branch by intra-crate
//! coupling (Tarjan's SCC + topological callee-before-caller + coupling-affinity clustering) and
//! keeping crate roots (`src/lib.rs` / `src/main.rs`) strictly last.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use fair_base::InDeliverable;
use fair_code::{CodeItems, ReadFile};
use fair_layer::{Over, UnitKey, Units};

use crate::krate::Crate;

/// Weighted directed intra-crate module dependency graph (`caller -> callee -> ref_count`).
pub(crate) type ModuleEdges = BTreeMap<InDeliverable, BTreeMap<InDeliverable, usize>>;

/// Hierarchical node in a crate's ordered module tree before emission into [`Units`].
#[derive(Clone, Debug, PartialEq, Eq)]
enum TreeNode {
    /// One carried source file.
    Leaf(InDeliverable),
    /// A submodule directory branch (its children ordered by coupling, followed by its declaring
    /// module `parent` such as `src/ties/mod.rs` or `src/ties.rs`).
    Branch {
        key: UnitKey,
        children: Vec<TreeNode>,
        parent: InDeliverable,
        leaves: BTreeSet<InDeliverable>,
    },
    /// A cohesive tightly coupled group of sibling items inside an oversized branch (`size <= room`)
    /// emitted as a transparent `UnitTree::Group` so fresh packing keeps tightly coupled siblings
    /// together without persisting an ephemeral key into settled tiles.
    Cluster {
        items: Vec<TreeNode>,
        leaves: BTreeSet<InDeliverable>,
    },
}

impl TreeNode {
    /// Deterministic canonical key for tie-breaking.
    fn sort_key(&self) -> String {
        match self {
            TreeNode::Leaf(file) => file.to_string(),
            TreeNode::Branch { parent, .. } => parent.to_string(),
            TreeNode::Cluster { leaves, .. } => leaves
                .iter()
                .next()
                .map_or_else(String::new, ToString::to_string),
        }
    }

    /// Number of leaf modules covered by this node.
    fn leaf_count(&self) -> usize {
        match self {
            TreeNode::Leaf(_) => 1,
            TreeNode::Branch { leaves, .. } | TreeNode::Cluster { leaves, .. } => leaves.len(),
        }
    }

    /// Collects every leaf module covered by this node into `out`.
    fn collect_leaves<'a>(&'a self, out: &mut BTreeSet<&'a InDeliverable>) {
        match self {
            TreeNode::Leaf(file) => {
                out.insert(file);
            }
            TreeNode::Branch { leaves, .. } | TreeNode::Cluster { leaves, .. } => {
                out.extend(leaves.iter());
            }
        }
    }
}

/// Builds the crate's hierarchical, coupling-aware module layout and emits every carried unit
/// (manifest, submodules, and crate root strictly last) into `units` via `register_module` and
/// `register_manifest`.
pub(crate) fn emit_bodies_units(
    over: &Over<'_>,
    krate: &Crate,
    room: usize,
    units: &mut Units,
    mut register_module: impl FnMut(&mut Units, &InDeliverable),
    mut register_manifest: impl FnMut(&mut Units),
) {
    let edges = extract_module_edges(over, krate);
    let carried: BTreeSet<InDeliverable> = krate
        .carried_modules()
        .map(|(_, file)| file.clone())
        .collect();

    if carried.is_empty() {
        register_manifest(units);
        return;
    }

    let mut crate_roots: Vec<InDeliverable> = Vec::new();
    let mut top_siblings: Vec<InDeliverable> = Vec::new();
    for file in &carried {
        if Crate::is_crate_root(file) {
            crate_roots.push(file.clone());
            continue;
        }
        let parent = krate.parent_of(file).map(|(_, p)| p);
        let is_top = parent.is_none_or(|p| Crate::is_crate_root(p) || !carried.contains(p));
        if is_top {
            top_siblings.push(file.clone());
        }
    }
    // If both `src/lib.rs` and `src/main.rs` exist, `lib.rs` precedes `main.rs` because binaries
    // may import the library crate root, never the reverse.
    crate_roots.sort_by_key(|f| (f.to_string() != "src/lib.rs", f.clone()));

    let mut top_nodes: Vec<TreeNode> = top_siblings
        .into_iter()
        .map(|file| build_branch(krate, &carried, &edges, room, file))
        .collect();
    let top_total: usize = top_nodes.iter().map(TreeNode::leaf_count).sum();
    top_nodes = order_and_group_siblings(top_nodes, &edges, room, top_total > room);

    register_manifest(units);
    for node in &top_nodes {
        emit_tree_node(node, units, &mut register_module);
    }
    for root in &crate_roots {
        register_module(units, root);
    }
}

/// Emits one [`TreeNode`] into `units`, creating durable `UnitTree::Part` nodes for module
/// directory branches and transparent `UnitTree::Group` nodes for cohesive clusters.
fn emit_tree_node(
    node: &TreeNode,
    units: &mut Units,
    register_module: &mut impl FnMut(&mut Units, &InDeliverable),
) {
    match node {
        TreeNode::Leaf(file) => register_module(units, file),
        TreeNode::Branch {
            key,
            children,
            parent,
            ..
        } => {
            units.part(key.clone(), |sub| {
                for child in children {
                    emit_tree_node(child, sub, register_module);
                }
                register_module(sub, parent);
            });
        }
        TreeNode::Cluster { items, .. } => {
            units.group(|sub| {
                for item in items {
                    emit_tree_node(item, sub, register_module);
                }
            });
        }
    }
}

/// Recursively builds a [`TreeNode`] for `file`: a [`TreeNode::Leaf`] when `file` declares no
/// carried child modules, or a [`TreeNode::Branch`] with its children ordered by coupling.
fn build_branch(
    krate: &Crate,
    carried: &BTreeSet<InDeliverable>,
    edges: &ModuleEdges,
    room: usize,
    file: InDeliverable,
) -> TreeNode {
    let child_files: Vec<InDeliverable> = krate
        .children_of(&file)
        .map(|(_, child)| child.clone())
        .filter(|child| carried.contains(child))
        .collect();
    if child_files.is_empty() {
        return TreeNode::Leaf(file);
    }
    let mut children: Vec<TreeNode> = child_files
        .into_iter()
        .map(|child| build_branch(krate, carried, edges, room, child))
        .collect();
    let mut leaves = BTreeSet::from([file.clone()]);
    for child in &children {
        let mut child_leaves = BTreeSet::new();
        child.collect_leaves(&mut child_leaves);
        leaves.extend(child_leaves.into_iter().cloned());
    }
    let oversized = leaves.len() > room;
    children = order_and_group_siblings(children, edges, room, oversized);
    let key = branch_unit_key(&file);
    TreeNode::Branch {
        key,
        children,
        parent: file,
        leaves,
    }
}

/// Deterministic `UnitKey` for a submodule directory branch declared by `parent`
/// (`src/ties/mod.rs` or `src/ties.rs` -> `branch:src/ties`).
fn branch_unit_key(parent: &InDeliverable) -> UnitKey {
    let raw = parent.to_string();
    let stem = raw
        .strip_suffix("/mod.rs")
        .or_else(|| raw.strip_suffix(".rs"))
        .unwrap_or(&raw);
    let text = format!("branch:{stem}");
    text.parse().unwrap_or_else(|_| UnitKey::of_file(parent))
}

/// Counts weighted outgoing intra-crate module references from `items` in `file` (skipping self
/// and crate-root targets).
fn collect_file_edges(
    items: &CodeItems,
    cur_path: &[String],
    file: &InDeliverable,
    resolver: &PathResolver<'_>,
) -> BTreeMap<InDeliverable, usize> {
    let mut counts: BTreeMap<InDeliverable, usize> = BTreeMap::new();
    for item in items.every() {
        if item.test() {
            continue;
        }
        if item.symbol().is_none() {
            let toks: Vec<&str> = item.tokens().filter_map(|t| t.as_text()).collect();
            for path in expand_use_tokens(&toks) {
                if let Some(target) = resolver.resolve(cur_path, &path)
                    && target != file
                    && !Crate::is_crate_root(target)
                {
                    *counts.entry(target.clone()).or_default() += 1;
                }
            }
        }
        for segs in item.referenced_paths() {
            if let Some(target) = resolver.resolve(cur_path, segs)
                && target != file
                && !Crate::is_crate_root(target)
            {
                *counts.entry(target.clone()).or_default() += 1;
            }
        }
    }
    counts
}

/// Extracts weighted directed intra-crate module dependencies (`caller -> callee -> count`) from
/// each carried module's skeleton copy (falling back to its `src/` file on disk) using
/// `fair-code`'s tree-sitter [`CodeItems`] tokens and referenced paths. Crate roots (`src/lib.rs`,
/// `src/main.rs`) are never indexed as targets or emitted as edges so submodules never depend on
/// crate roots.
pub(crate) fn extract_module_edges(over: &Over<'_>, krate: &Crate) -> ModuleEdges {
    let carried: Vec<InDeliverable> = krate
        .carried_modules()
        .map(|(_, file)| file.clone())
        .collect();
    if carried.is_empty() {
        return BTreeMap::new();
    }

    let mut file_to_path: BTreeMap<InDeliverable, Vec<String>> = BTreeMap::new();
    let mut path_to_file: BTreeMap<Vec<String>, InDeliverable> = BTreeMap::new();
    for file in &carried {
        let mod_path = module_path_of(krate, file);
        file_to_path.insert(file.clone(), mod_path.clone());
        if !mod_path.is_empty() {
            path_to_file.entry(mod_path).or_insert_with(|| file.clone());
        }
    }

    // Collect top-level non-test symbols per non-root module so re-exported imports (`use super::Row;`,
    // `use crate::TiesAt;`) resolve back to their defining sibling module when unambiguous.
    let mut crate_symbols: BTreeMap<String, BTreeSet<InDeliverable>> = BTreeMap::new();
    let mut dir_child_symbols: BTreeMap<(Vec<String>, String), BTreeSet<InDeliverable>> =
        BTreeMap::new();
    let mut loaded_items: BTreeMap<InDeliverable, &CodeItems> = BTreeMap::new();

    for file in &carried {
        if Crate::is_crate_root(file) {
            continue;
        }
        let read = over
            .reading()
            .read(&krate.tree_path(file))
            .ok()
            .flatten()
            .or_else(|| over.reading().read(&krate.path(file)).ok().flatten());
        let Some(items) = read.and_then(ReadFile::items) else {
            continue;
        };
        loaded_items.insert(file.clone(), items);
        let mod_path = file_to_path.get(file).map_or(&[][..], Vec::as_slice);
        let parent_dir = mod_path
            .split_last()
            .map_or_else(Vec::new, |(_, prefix)| prefix.to_vec());
        for item in items.reachable_declared() {
            if item.test() {
                continue;
            }
            if let Some(sym) = item.symbol() {
                let sym_name = format!("{}", fair_base::Word::word(sym));
                if !sym_name.contains("::") {
                    crate_symbols
                        .entry(sym_name.clone())
                        .or_default()
                        .insert(file.clone());
                    dir_child_symbols
                        .entry((parent_dir.clone(), sym_name))
                        .or_default()
                        .insert(file.clone());
                }
            }
        }
    }

    let resolver = PathResolver {
        path_to_file: &path_to_file,
        dir_child_symbols: &dir_child_symbols,
        crate_symbols: &crate_symbols,
    };

    let mut edges: ModuleEdges = BTreeMap::new();
    for file in &carried {
        if Crate::is_crate_root(file) {
            continue;
        }
        let Some(items) = loaded_items.get(file).copied() else {
            continue;
        };
        let cur_path = file_to_path.get(file).map_or(&[][..], Vec::as_slice);
        let counts = collect_file_edges(items, cur_path, file, &resolver);
        if !counts.is_empty() {
            edges.insert(file.clone(), counts);
        }
    }
    edges
}

/// Builds a deterministic cycle-free intra-crate dependency DAG over carried modules from their
/// skeleton or source imports via `fair-code` token scanning. Pre-seeds the crate's `children_of`
/// (`parent -> child`) edges so no returned edge can point to an ancestor or close a multi-hop
/// `Token::Content` cycle with `BodiesLayer::order`'s `children_of` needs.
pub(crate) fn intra_crate_dag(
    over: &Over<'_>,
    krate: &Crate,
) -> BTreeMap<InDeliverable, BTreeSet<InDeliverable>> {
    let edges = extract_module_edges(over, krate);
    let raw: BTreeMap<InDeliverable, BTreeSet<InDeliverable>> = edges
        .into_iter()
        .map(|(caller, deps)| (caller, deps.into_keys().collect()))
        .collect();
    let mut fixed: BTreeMap<InDeliverable, BTreeSet<InDeliverable>> = BTreeMap::new();
    for (_, parent) in krate.carried_modules() {
        for (_, child) in krate.children_of(parent) {
            fixed
                .entry(parent.clone())
                .or_default()
                .insert(child.clone());
        }
    }
    acyclic_module_deps_with_fixed(&raw, &fixed)
}

/// Breaks cycles in a raw directed module dependency graph deterministically, keeping edges from
/// higher-level consumers to foundational (higher in-degree) modules.
#[cfg(test)]
pub(crate) fn acyclic_module_deps(
    raw: &BTreeMap<InDeliverable, BTreeSet<InDeliverable>>,
) -> BTreeMap<InDeliverable, BTreeSet<InDeliverable>> {
    acyclic_module_deps_with_fixed(raw, &BTreeMap::new())
}

/// Breaks cycles in `raw` while treating every edge in `fixed` (such as `parent -> child`
/// declarations) as already present in the combined DAG, returning only the accepted non-`fixed`
/// delta edges.
fn acyclic_module_deps_with_fixed(
    raw: &BTreeMap<InDeliverable, BTreeSet<InDeliverable>>,
    fixed: &BTreeMap<InDeliverable, BTreeSet<InDeliverable>>,
) -> BTreeMap<InDeliverable, BTreeSet<InDeliverable>> {
    let mut dag: BTreeMap<InDeliverable, BTreeSet<InDeliverable>> = fixed.clone();
    let mut delta: BTreeMap<InDeliverable, BTreeSet<InDeliverable>> = BTreeMap::new();
    let reaches = |graph: &BTreeMap<InDeliverable, BTreeSet<InDeliverable>>,
                   start: &InDeliverable,
                   target: &InDeliverable|
     -> bool {
        let mut seen = BTreeSet::new();
        let mut stack = vec![start];
        while let Some(node) = stack.pop() {
            if node == target {
                return true;
            }
            if seen.insert(node)
                && let Some(nexts) = graph.get(node)
            {
                stack.extend(nexts.iter());
            }
        }
        false
    };
    let mut in_degree: BTreeMap<&InDeliverable, usize> = BTreeMap::new();
    for (module, deps) in raw {
        for dep in deps {
            if dep != module {
                *in_degree.entry(dep).or_default() += 1;
            }
        }
    }
    let mut modules: Vec<&InDeliverable> = raw.keys().collect();
    modules.sort_by_key(|m| (in_degree.get(m).copied().unwrap_or(0), (*m).clone()));
    for module in modules {
        if let Some(deps) = raw.get(module) {
            for dep in deps {
                let already_fixed = fixed
                    .get(module)
                    .is_some_and(|fixed_deps| fixed_deps.contains(dep));
                if dep != module && !already_fixed && !reaches(&dag, dep, module) {
                    dag.entry(module.clone()).or_default().insert(dep.clone());
                    delta.entry(module.clone()).or_default().insert(dep.clone());
                }
            }
        }
    }
    delta
}

/// Computes the crate-relative Rust module path of `file` (`src/lib.rs` -> `[]`,
/// `src/ties/row.rs` -> `["ties", "row"]`).
fn module_path_of(krate: &Crate, file: &InDeliverable) -> Vec<String> {
    if Crate::is_crate_root(file) {
        return Vec::new();
    }
    let mut segs = Vec::new();
    let mut cur = file;
    let mut seen = BTreeSet::new();
    while let Some((name, parent)) = krate.parent_of(cur) {
        if !seen.insert(cur.clone()) {
            break;
        }
        segs.push(name.to_string());
        if Crate::is_crate_root(parent) {
            segs.reverse();
            return segs;
        }
        cur = parent;
    }
    // Fallback for files without a parent in `module_tree`: derive path from `src/...`.
    let text = file.to_string();
    let Some(rel) = text.strip_prefix("src/") else {
        return Vec::new();
    };
    let trimmed = rel
        .strip_suffix("/mod.rs")
        .or_else(|| rel.strip_suffix(".rs"))
        .unwrap_or(rel);
    if trimmed.is_empty() || trimmed == "lib" || trimmed == "main" {
        return Vec::new();
    }
    trimmed.split('/').map(str::to_owned).collect()
}

/// Resolves relative/crate-rooted Rust paths to target module files inside the crate.
struct PathResolver<'a> {
    path_to_file: &'a BTreeMap<Vec<String>, InDeliverable>,
    dir_child_symbols: &'a BTreeMap<(Vec<String>, String), BTreeSet<InDeliverable>>,
    crate_symbols: &'a BTreeMap<String, BTreeSet<InDeliverable>>,
}

impl<'a> PathResolver<'a> {
    fn resolve(&self, cur_path: &[String], segs: &[String]) -> Option<&'a InDeliverable> {
        let first = segs.first()?.as_str();
        let mut abs: Vec<String> = match first {
            "crate" => Vec::new(),
            "self" => cur_path.to_vec(),
            "super" => {
                let supers = segs.iter().take_while(|s| s.as_str() == "super").count();
                if supers > cur_path.len() {
                    return None;
                }
                cur_path[..cur_path.len() - supers].to_vec()
            }
            _ => return None,
        };
        let skip = match first {
            "crate" | "self" => 1,
            "super" => segs.iter().take_while(|s| s.as_str() == "super").count(),
            _ => 0,
        };
        for seg in &segs[skip..] {
            if seg == "self" {
                continue;
            }
            if seg == "super" {
                abs.pop();
            } else {
                abs.push(seg.clone());
            }
        }
        if abs.is_empty() {
            return None;
        }

        // Longest exact module path match first.
        for len in (1..=abs.len()).rev() {
            let prefix = &abs[..len];
            if let Some(target) = self.path_to_file.get(prefix) {
                // If there is a trailing symbol segment (e.g. `ties::Row` where `ties/mod.rs`
                // re-exports `Row` from `ties/row.rs`), prefer an unambiguous child defining `Row`.
                if let Some(next_sym) = abs.get(len)
                    && let Some(definers) = self
                        .dir_child_symbols
                        .get(&(prefix.to_vec(), next_sym.clone()))
                    && definers.len() == 1
                    && let Some(definer) = definers.iter().next()
                {
                    return Some(definer);
                }
                return Some(target);
            }
        }

        // Crate-root re-export fallback (`use crate::TiesAt;` -> unambiguous defining module).
        if let Some(sym) = abs.first()
            && let Some(definers) = self.crate_symbols.get(sym)
            && definers.len() == 1
        {
            return definers.iter().next();
        }
        None
    }
}

/// Expands a tree-sitter-tokenized Rust `use` declaration into full path segment lists
/// (`use crate::ties::{row::{Row, Tie}, table::TiesTable};` -> `[["crate","ties","row","Row"], ...]`).
pub(crate) fn expand_use_tokens(toks: &[&str]) -> Vec<Vec<String>> {
    let mut i = 0;
    // Skip leading outer attributes `#[...]`.
    while toks.get(i) == Some(&"#") && toks.get(i + 1) == Some(&"[") {
        i += 2;
        let mut depth = 1_usize;
        while i < toks.len() && depth > 0 {
            match toks[i] {
                "[" => depth += 1,
                "]" => depth -= 1,
                _ => {}
            }
            i += 1;
        }
    }
    // Skip visibility (`pub`, `pub(...)`).
    if toks.get(i) == Some(&"pub") {
        i += 1;
        if toks.get(i) == Some(&"(") {
            i += 1;
            let mut depth = 1_usize;
            while i < toks.len() && depth > 0 {
                match toks[i] {
                    "(" => depth += 1,
                    ")" => depth -= 1,
                    _ => {}
                }
                i += 1;
            }
        }
    }
    if toks.get(i) != Some(&"use") {
        return Vec::new();
    }
    i += 1;
    if toks.get(i) == Some(&"::") {
        i += 1;
    }
    let mut out = Vec::new();
    let mut prefix = Vec::new();
    parse_use_tree(toks, &mut i, &mut prefix, &mut out);
    out
}

/// Parses one Rust `use` tree branch starting at `toks[*pos]`.
fn parse_use_tree(
    toks: &[&str],
    pos: &mut usize,
    prefix: &mut Vec<String>,
    out: &mut Vec<Vec<String>>,
) {
    let base_len = prefix.len();
    while *pos < toks.len() {
        match toks[*pos] {
            "{" => {
                *pos += 1;
                while *pos < toks.len() && toks[*pos] != "}" {
                    if toks[*pos] == "," {
                        *pos += 1;
                        continue;
                    }
                    parse_use_tree(toks, pos, prefix, out);
                    if toks.get(*pos) == Some(&",") {
                        *pos += 1;
                    }
                }
                if toks.get(*pos) == Some(&"}") {
                    *pos += 1;
                }
                prefix.truncate(base_len);
                return;
            }
            "::" => {
                *pos += 1;
            }
            "as" => {
                // Skip `as Alias` and emit the path accumulated so far.
                *pos += 1;
                if *pos < toks.len() && !matches!(toks[*pos], "," | "}" | ";") {
                    *pos += 1;
                }
                if !prefix.is_empty() {
                    out.push(prefix.clone());
                }
                prefix.truncate(base_len);
                return;
            }
            "*" => {
                *pos += 1;
                if !prefix.is_empty() {
                    out.push(prefix.clone());
                }
                prefix.truncate(base_len);
                return;
            }
            "," | "}" | ";" => {
                if !prefix.is_empty() {
                    out.push(prefix.clone());
                }
                prefix.truncate(base_len);
                return;
            }
            ident => {
                let seg = ident.strip_prefix("r#").unwrap_or(ident);
                if seg
                    .bytes()
                    .next()
                    .is_some_and(|b| b.is_ascii_alphabetic() || b == b'_')
                {
                    prefix.push(seg.to_owned());
                }
                *pos += 1;
            }
        }
    }
    if !prefix.is_empty() {
        out.push(prefix.clone());
    }
    prefix.truncate(base_len);
}

/// Builds intra-branch directed dependency weights (`dir_weight[u][v]`) and shared-external-import
/// affinity weights (`shared_weight[u][v]`) over `siblings`.
fn build_sibling_weights(
    siblings: &[TreeNode],
    edges: &ModuleEdges,
) -> (Vec<Vec<usize>>, Vec<Vec<usize>>) {
    let n = siblings.len();
    let leaf_sets: Vec<BTreeSet<&InDeliverable>> = siblings
        .iter()
        .map(|node| {
            let mut set = BTreeSet::new();
            node.collect_leaves(&mut set);
            set
        })
        .collect();

    let mut dir_weight = vec![vec![0_usize; n]; n];
    let mut ext_deps: Vec<BTreeSet<&InDeliverable>> = vec![BTreeSet::new(); n];
    for u in 0..n {
        for &m_u in &leaf_sets[u] {
            let Some(callees) = edges.get(m_u) else {
                continue;
            };
            for (callee, &weight) in callees {
                if leaf_sets[u].contains(callee) {
                    continue;
                }
                let mut matched_sibling = false;
                for v in 0..n {
                    if v != u && leaf_sets[v].contains(callee) {
                        dir_weight[u][v] = dir_weight[u][v].saturating_add(weight);
                        matched_sibling = true;
                    }
                }
                if !matched_sibling {
                    ext_deps[u].insert(callee);
                }
            }
        }
    }

    let mut shared_weight = vec![vec![0_usize; n]; n];
    for u in 0..n {
        for v in (u + 1)..n {
            let shared = ext_deps[u].intersection(&ext_deps[v]).count();
            shared_weight[u][v] = shared;
            shared_weight[v][u] = shared;
        }
    }
    (dir_weight, shared_weight)
}

/// Condensed SCC DAG over sibling groups with canonical keys and coupling matrices.
struct CondensedDag {
    keys: Vec<String>,
    deps: Vec<BTreeSet<usize>>,
    dependents: Vec<BTreeSet<usize>>,
    scc_dir: Vec<Vec<usize>>,
    scc_shared: Vec<Vec<usize>>,
}

/// Condenses `sccs` into a DAG with symmetric coupling weights for topological clustering.
fn condense_sccs(
    sccs: &[Vec<usize>],
    siblings: &[TreeNode],
    dir_weight: &[Vec<usize>],
    shared_weight: &[Vec<usize>],
) -> CondensedDag {
    let n = siblings.len();
    let m = sccs.len();
    let mut node_to_scc = vec![0_usize; n];
    let mut keys: Vec<String> = Vec::with_capacity(m);
    for (cid, comp) in sccs.iter().enumerate() {
        for &u in comp {
            node_to_scc[u] = cid;
        }
        let key = comp
            .iter()
            .map(|&u| siblings[u].sort_key())
            .min()
            .unwrap_or_default();
        keys.push(key);
    }

    let mut deps: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); m];
    let mut dependents: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); m];
    let mut scc_dir = vec![vec![0_usize; m]; m];
    let mut scc_shared = vec![vec![0_usize; m]; m];
    for u in 0..n {
        let cu = node_to_scc[u];
        for v in 0..n {
            let cv = node_to_scc[v];
            if cu == cv {
                continue;
            }
            if dir_weight[u][v] > 0 {
                deps[cu].insert(cv);
                dependents[cv].insert(cu);
                scc_dir[cu][cv] = scc_dir[cu][cv].saturating_add(dir_weight[u][v]);
                scc_dir[cv][cu] = scc_dir[cv][cu].saturating_add(dir_weight[u][v]);
            }
            scc_shared[cu][cv] = scc_shared[cu][cv].saturating_add(shared_weight[u][v]);
        }
    }

    CondensedDag {
        keys,
        deps,
        dependents,
        scc_dir,
        scc_shared,
    }
}

/// Orders `dag` components topologically (callees before callers) while placing tightly coupled
/// components adjacent and peripheral low-coupling components first.
fn topo_order_sccs(dag: &CondensedDag) -> Vec<usize> {
    let m = dag.keys.len();
    let direct_degree: Vec<usize> = (0..m)
        .map(|c| (0..m).filter(|&o| o != c && dag.scc_dir[c][o] > 0).count())
        .collect();
    let total_coupling: Vec<usize> = (0..m)
        .map(|c| {
            (0..m).filter(|&o| o != c).fold(0_usize, |acc, o| {
                acc.saturating_add(dag.scc_dir[c][o].saturating_mul(4))
                    .saturating_add(dag.scc_shared[c][o])
            })
        })
        .collect();

    let mut remaining_deps: Vec<usize> = dag.deps.iter().map(BTreeSet::len).collect();
    let mut ready: BTreeSet<usize> = (0..m).filter(|&c| remaining_deps[c] == 0).collect();
    let mut order: Vec<usize> = Vec::with_capacity(m);
    let mut current_cluster: Vec<usize> = Vec::new();

    while !ready.is_empty() {
        let last = current_cluster.last().copied();
        let best_connected = ready
            .iter()
            .copied()
            .filter_map(|c| {
                let direct: usize = current_cluster
                    .iter()
                    .fold(0_usize, |acc, &x| acc.saturating_add(dag.scc_dir[c][x]));
                if direct == 0 {
                    return None;
                }
                let last_bonus = last.map_or(0, |l| dag.scc_dir[c][l]);
                let shared: usize = current_cluster
                    .iter()
                    .fold(0_usize, |acc, &x| acc.saturating_add(dag.scc_shared[c][x]));
                Some((
                    direct.saturating_add(last_bonus),
                    shared,
                    Reverse(dag.keys[c].as_str()),
                    c,
                ))
            })
            .max()
            .map(|(_, _, _, c)| c);

        let chosen = if let Some(c) = best_connected {
            c
        } else {
            current_cluster.clear();
            ready
                .iter()
                .copied()
                .min_by(|&a, &b| {
                    (direct_degree[a], total_coupling[a], dag.keys[a].as_str()).cmp(&(
                        direct_degree[b],
                        total_coupling[b],
                        dag.keys[b].as_str(),
                    ))
                })
                .unwrap_or_else(|| ready.iter().next().copied().unwrap_or(0))
        };

        ready.remove(&chosen);
        order.push(chosen);
        current_cluster.push(chosen);

        for &caller in &dag.dependents[chosen] {
            remaining_deps[caller] = remaining_deps[caller].saturating_sub(1);
            if remaining_deps[caller] == 0 {
                ready.insert(caller);
            }
        }
    }
    order
}

/// Partitions `ordered` SCCs into cohesive directly-coupled runs bounded by `room`, wrapping
/// multi-item runs strictly smaller than the whole branch into atomic [`TreeNode::Cluster`] nodes.
fn pack_sibling_clusters(
    sccs: &[Vec<usize>],
    ordered: &[usize],
    scc_dir: &[Vec<usize>],
    siblings: Vec<TreeNode>,
    room: usize,
) -> Vec<TreeNode> {
    let total_branch_leaves: usize = siblings.iter().map(TreeNode::leaf_count).sum();
    let mut slot: Vec<Option<TreeNode>> = siblings.into_iter().map(Some).collect();
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut open_group: Vec<usize> = Vec::new();
    let mut open_leaves = 0_usize;

    let scc_leaf_count = |cid: usize, slot: &[Option<TreeNode>]| -> usize {
        sccs[cid]
            .iter()
            .filter_map(|&idx| slot[idx].as_ref())
            .map(TreeNode::leaf_count)
            .sum()
    };

    for &cid in ordered {
        let size = scc_leaf_count(cid, &slot);
        let couples_to_open = open_group.iter().any(|&other| scc_dir[cid][other] > 0);
        if !open_group.is_empty() && couples_to_open && open_leaves.saturating_add(size) <= room {
            open_group.push(cid);
            open_leaves = open_leaves.saturating_add(size);
        } else {
            if !open_group.is_empty() {
                groups.push(std::mem::take(&mut open_group));
            }
            if size <= room {
                open_group.push(cid);
                open_leaves = size;
            } else {
                groups.push(vec![cid]);
                open_leaves = 0;
            }
        }
    }
    if !open_group.is_empty() {
        groups.push(open_group);
    }

    let mut out = Vec::new();
    for group in groups {
        let mut items = Vec::new();
        let mut leaves = BTreeSet::new();
        for cid in group {
            for &idx in &sccs[cid] {
                if let Some(node) = slot[idx].take() {
                    let mut node_leaves = BTreeSet::new();
                    node.collect_leaves(&mut node_leaves);
                    leaves.extend(node_leaves.into_iter().cloned());
                    items.push(node);
                }
            }
        }
        if items.len() >= 2 && leaves.len() <= room && leaves.len() < total_branch_leaves {
            out.push(TreeNode::Cluster { items, leaves });
        } else {
            out.extend(items);
        }
    }
    out
}

/// Orders `siblings` deterministically by intra-crate coupling (Tarjan's SCC + topological
/// callee-before-caller + coupling-affinity clustering). When `group_clusters` is true (the
/// enclosing branch exceeds `room`), wraps multi-item cohesive clusters of size `<= room` into
/// atomic [`TreeNode::Cluster`] nodes so `fair_tiles::Part::cut` keeps tightly coupled siblings
/// together in the same tile.
fn order_and_group_siblings(
    mut siblings: Vec<TreeNode>,
    edges: &ModuleEdges,
    room: usize,
    group_clusters: bool,
) -> Vec<TreeNode> {
    if siblings.len() <= 1 {
        return siblings;
    }
    siblings.sort_by_key(TreeNode::sort_key);
    let n = siblings.len();
    let (dir_weight, shared_weight) = build_sibling_weights(&siblings, edges);

    let mut sccs: Vec<Vec<usize>> = tarjan_scc(n, &dir_weight)
        .into_iter()
        .map(|comp| order_scc_members(comp, &siblings, &dir_weight, &shared_weight))
        .collect();
    sccs.sort_by_key(|comp| {
        comp.iter()
            .map(|&idx| siblings[idx].sort_key())
            .min()
            .unwrap_or_default()
    });

    let dag = condense_sccs(&sccs, &siblings, &dir_weight, &shared_weight);
    let ordered = topo_order_sccs(&dag);
    if !group_clusters {
        let mut slot: Vec<Option<TreeNode>> = siblings.into_iter().map(Some).collect();
        let mut out = Vec::with_capacity(n);
        for cid in ordered {
            for &idx in &sccs[cid] {
                if let Some(node) = slot[idx].take() {
                    out.push(node);
                }
            }
        }
        return out;
    }

    pack_sibling_clusters(&sccs, &ordered, &dag.scc_dir, siblings, room)
}

/// Deterministic Tarjan strongly connected components algorithm over `0..n`.
fn tarjan_scc(n: usize, dir_weight: &[Vec<usize>]) -> Vec<Vec<usize>> {
    struct State {
        index: usize,
        indices: Vec<Option<usize>>,
        lowlink: Vec<usize>,
        on_stack: Vec<bool>,
        stack: Vec<usize>,
        sccs: Vec<Vec<usize>>,
    }

    fn strongconnect(v: usize, dir_weight: &[Vec<usize>], state: &mut State) {
        state.indices[v] = Some(state.index);
        state.lowlink[v] = state.index;
        state.index += 1;
        state.stack.push(v);
        state.on_stack[v] = true;

        for (w, &weight) in dir_weight[v].iter().enumerate() {
            if weight == 0 {
                continue;
            }
            if state.indices[w].is_none() {
                strongconnect(w, dir_weight, state);
                state.lowlink[v] = state.lowlink[v].min(state.lowlink[w]);
            } else if state.on_stack[w]
                && let Some(w_idx) = state.indices[w]
            {
                state.lowlink[v] = state.lowlink[v].min(w_idx);
            }
        }

        if state.indices[v] == Some(state.lowlink[v]) {
            let mut comp = Vec::new();
            while let Some(w) = state.stack.pop() {
                state.on_stack[w] = false;
                comp.push(w);
                if w == v {
                    break;
                }
            }
            state.sccs.push(comp);
        }
    }

    let mut state = State {
        index: 0,
        indices: vec![None; n],
        lowlink: vec![0; n],
        on_stack: vec![false; n],
        stack: Vec::new(),
        sccs: Vec::new(),
    };
    for v in 0..n {
        if state.indices[v].is_none() {
            strongconnect(v, dir_weight, &mut state);
        }
    }
    state.sccs
}

/// Orders members of a single SCC deterministically by highest incoming degree / coupling affinity.
fn order_scc_members(
    mut comp: Vec<usize>,
    siblings: &[TreeNode],
    dir_weight: &[Vec<usize>],
    shared_weight: &[Vec<usize>],
) -> Vec<usize> {
    if comp.len() <= 1 {
        return comp;
    }
    comp.sort_by_key(|&u| siblings[u].sort_key());
    let mut remaining: BTreeSet<usize> = comp.iter().copied().collect();
    let first = remaining
        .iter()
        .copied()
        .max_by(|&a, &b| {
            let in_a: usize = comp
                .iter()
                .fold(0, |acc, &x| acc.saturating_add(dir_weight[x][a]));
            let in_b: usize = comp
                .iter()
                .fold(0, |acc, &x| acc.saturating_add(dir_weight[x][b]));
            (in_a, Reverse(siblings[a].sort_key())).cmp(&(in_b, Reverse(siblings[b].sort_key())))
        })
        .unwrap_or(comp[0]);
    remaining.remove(&first);
    let mut ordered = vec![first];
    while !remaining.is_empty() {
        let next = remaining
            .iter()
            .copied()
            .max_by(|&a, &b| {
                let score = |u: usize| -> usize {
                    ordered.iter().fold(0, |acc, &x| {
                        acc.saturating_add(dir_weight[u][x].saturating_mul(4))
                            .saturating_add(dir_weight[x][u].saturating_mul(4))
                            .saturating_add(shared_weight[u][x])
                    })
                };
                (score(a), Reverse(siblings[a].sort_key()))
                    .cmp(&(score(b), Reverse(siblings[b].sort_key())))
            })
            .unwrap_or_else(|| remaining.iter().next().copied().unwrap_or(0));
        remaining.remove(&next);
        ordered.push(next);
    }
    ordered
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expand_use_tokens_handles_grouped_nested_super_and_aliases() {
        let toks = [
            "pub",
            "(",
            "crate",
            ")",
            "use",
            "crate",
            "::",
            "ties",
            "::",
            "{",
            "row",
            "::",
            "{",
            "Row",
            ",",
            "Tie",
            "as",
            "T",
            "}",
            ",",
            "table",
            "::",
            "TiesTable",
            ",",
            "self",
            "}",
            ";",
        ];
        let paths = expand_use_tokens(&toks);
        assert_eq!(
            paths,
            vec![
                vec!["crate", "ties", "row", "Row"],
                vec!["crate", "ties", "row", "Tie"],
                vec!["crate", "ties", "table", "TiesTable"],
                vec!["crate", "ties", "self"],
            ]
        );

        let super_toks = [
            "use", "super", "::", "{", "row", ",", "table", "::", "*", "}", ";",
        ];
        let super_paths = expand_use_tokens(&super_toks);
        assert_eq!(
            super_paths,
            vec![vec!["super", "row"], vec!["super", "table"],]
        );
    }

    #[test]
    fn tarjan_scc_groups_mutual_cycle_and_orders_callees_before_callers() {
        let a = fair_base::fixed!(InDeliverable, "src/ties/a.rs");
        let b = fair_base::fixed!(InDeliverable, "src/ties/b.rs");
        let c = fair_base::fixed!(InDeliverable, "src/ties/c.rs");
        let p = fair_base::fixed!(InDeliverable, "src/ties/paths.rs");

        // c <-> b form an SCC; both depend on a; paths is independent.
        let mut edges: ModuleEdges = BTreeMap::new();
        edges.insert(b.clone(), BTreeMap::from([(a.clone(), 2), (c.clone(), 1)]));
        edges.insert(c.clone(), BTreeMap::from([(a.clone(), 1), (b.clone(), 1)]));

        let siblings = vec![
            TreeNode::Leaf(a.clone()),
            TreeNode::Leaf(b.clone()),
            TreeNode::Leaf(c.clone()),
            TreeNode::Leaf(p.clone()),
        ];
        let ordered = order_and_group_siblings(siblings, &edges, 8, false);
        let names: Vec<String> = ordered.iter().map(TreeNode::sort_key).collect();
        // `paths.rs` (deg 0) drains first, then `a.rs` (callee), then `{b.rs, c.rs}` (SCC callers).
        assert_eq!(
            names,
            vec![
                "src/ties/paths.rs",
                "src/ties/a.rs",
                "src/ties/b.rs",
                "src/ties/c.rs",
            ]
        );
    }
}
