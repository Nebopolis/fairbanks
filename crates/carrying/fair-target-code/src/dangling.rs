use std::collections::{BTreeMap, BTreeSet};

use fair_base::{Files, InDeliverable, NodeKey, RepoDir, RepoPath, RowKey, Unreadable, Word as _};
use fair_code::{CodeFiles, CodeItem, CodeItems, InPackage, ItemKey, ItemKind, ReadFile};
use fair_lang::{Design, PartKind};
use fair_layer::{LayerError, Over, StatedRow};
use fair_ties::{CodeRole, TieRole, TiesAt};

use crate::kinds::RequiresTie;
use crate::krate::Crate;
use crate::target::{ADOPTED, CRATE};

/// A non-test item with no `carries` tie.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DanglingItem {
    /// The source file, relative to the repository root.
    pub path: RepoPath,
    /// The item's symbol within its file, such as `Type::method`.
    pub symbol: String,
}

/// The audit result for one declared crate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CrateDangling {
    /// The crate's folder, relative to the repository root.
    pub folder: RepoDir,
    /// Whether the crate is declared `adopted`, which makes a `carries` tie mandatory.
    pub adopted: bool,
    /// The number of items that need a tie, tied or not.
    pub checked_items: usize,
    /// The items with no tie.
    pub dangling: Vec<DanglingItem>,
}

pub(crate) fn is_crate_source(folder: &RepoDir, file: &InDeliverable) -> bool {
    let rel = format!("{}", file.word());
    if !(rel.starts_with("src/") || rel == "build.rs") {
        return false;
    }
    InPackage::within(folder, &file.under(folder))
        .is_some_and(|in_package| in_package.is_rust_source())
}

fn scan_file_items(
    path: &RepoPath,
    items: &CodeItems,
    deliverable: NodeKey,
    ties_at: &TiesAt,
    checked: &mut usize,
    out: &mut Vec<DanglingItem>,
) {
    let mut seen = BTreeSet::new();
    for item in items.every() {
        if !item.kind().facts::<RequiresTie>().0 || item.test() || item.macro_generated() {
            continue;
        }
        let Some(symbol) = item.symbol() else {
            continue;
        };
        if !seen.insert(symbol.clone()) {
            continue;
        }
        *checked = checked.saturating_add(1);
        let sym_text = format!("{}", symbol.word());
        let key = ItemKey::new(path.clone(), symbol.clone());
        let carries = TieRole::code(CodeRole::CARRIES);
        let has_carries = ties_at
            .of_item(&key)
            .any(|row| row.tie().is_of(deliverable) && row.tie().role() == carries);
        if !has_carries {
            out.push(DanglingItem {
                path: path.clone(),
                symbol: sym_text,
            });
        }
    }
}

pub(crate) fn dangling_in_file(
    over: &Over<'_>,
    krate: &Crate,
    file: &InDeliverable,
    items: &CodeItems,
    stated: &[StatedRow],
) -> Result<Vec<DanglingItem>, LayerError> {
    if !is_crate_source(krate.folder(), file) {
        return Ok(Vec::new());
    }
    let code_path = krate.path(file);
    let carries = TieRole::code(CodeRole::CARRIES);
    let gone: BTreeSet<RowKey> = stated
        .iter()
        .filter(|row| row.removes())
        .map(|row| row.tie().row_key())
        .collect();
    let mut added_here: BTreeSet<String> = BTreeSet::new();
    for row in stated.iter().filter(|row| !row.removes()) {
        if row.tie().role() != carries {
            continue;
        }
        if let Some((_, Some(item))) = row.tie().node_code_at(file) {
            added_here.insert(format!("{}", item.word()));
        }
    }
    let mut dangling = Vec::new();
    let mut seen = BTreeSet::new();
    for item in items.every() {
        if !item.kind().facts::<RequiresTie>().0 || item.test() || item.macro_generated() {
            continue;
        }
        let Some(symbol) = item.symbol() else {
            continue;
        };
        if !seen.insert(symbol.clone()) {
            continue;
        }
        let sym_text = format!("{}", symbol.word());
        if added_here.contains(&sym_text) {
            continue;
        }
        let key = ItemKey::new(code_path.clone(), symbol.clone());
        let has_carries = over
            .of_item(&key)?
            .any(|row| row.tie().role() == carries && !gone.contains(&row.tie().row_key()));
        if !has_carries {
            dangling.push(DanglingItem {
                path: code_path.clone(),
                symbol: sym_text,
            });
        }
    }
    Ok(dangling)
}

pub(crate) fn refuse_dangling(
    over: &Over<'_>,
    krate: &Crate,
    file: &InDeliverable,
    items: &CodeItems,
    stated: &[StatedRow],
    out: &mut fair_layer::Writing<'_, fair_layer::Accepting>,
) -> Result<(), LayerError> {
    let dangling = dangling_in_file(over, krate, file, items, stated)?;
    if dangling.is_empty() {
        return Ok(());
    }
    let shown: Vec<&str> = dangling
        .iter()
        .take(10)
        .map(|item| item.symbol.as_str())
        .collect();
    let extra = dangling.len().saturating_sub(shown.len());
    let suffix = if extra > 0 {
        format!(" (+{extra} more)")
    } else {
        String::new()
    };
    out.refuse(
        fair_base::CitedText::new()
            .cite(fair_base::Cited::from(krate.path(file)))
            .text(&format!(
                " has untied items in adopted crate: {}{suffix}; state an explicit `carries` row for every non-test item, including inherent and trait methods",
                shown.join(", ")
            )),
    );
    Ok(())
}

fn is_coarse_container(kind: PartKind) -> bool {
    matches!(
        kind,
        PartKind::Record | PartKind::Enum | PartKind::Interface | PartKind::Type
    )
}

fn is_behavioral_node(kind: PartKind) -> bool {
    matches!(
        kind,
        PartKind::Fn
            | PartKind::Op
            | PartKind::Rule
            | PartKind::Effect
            | PartKind::Transition
            | PartKind::Case
    )
}

pub(crate) fn refuse_untied_tests(
    over: &Over<'_>,
    krate: &Crate,
    file: &InDeliverable,
    items: &CodeItems,
    stated: &[StatedRow],
    out: &mut fair_layer::Writing<'_, fair_layer::Accepting>,
) -> Result<(), LayerError> {
    if !is_crate_source(krate.folder(), file) {
        return Ok(());
    }
    let code_path = krate.path(file);
    let tests_role = TieRole::code(CodeRole::TESTS);
    let gone: BTreeSet<RowKey> = stated
        .iter()
        .filter(|row| row.removes())
        .map(|row| row.tie().row_key())
        .collect();
    let mut added_here: BTreeSet<String> = BTreeSet::new();
    for row in stated.iter().filter(|row| !row.removes()) {
        if row.tie().role() != tests_role {
            continue;
        }
        if let Some((_, Some(item))) = row.tie().node_code_at(file) {
            added_here.insert(format!("{}", item.word()));
        }
    }
    let mut untied = Vec::new();
    let mut seen = BTreeSet::new();
    for item in items.every() {
        if item.kind() != ItemKind::TEST {
            continue;
        }
        let Some(symbol) = item.symbol() else {
            continue;
        };
        if !seen.insert(symbol.clone()) {
            continue;
        }
        let sym_text = format!("{}", symbol.word());
        if added_here.contains(&sym_text) {
            continue;
        }
        let key = ItemKey::new(code_path.clone(), symbol.clone());
        let has_test = over
            .of_item(&key)?
            .any(|row| row.tie().role() == tests_role && !gone.contains(&row.tie().row_key()));
        if !has_test {
            untied.push(sym_text);
        }
    }
    if untied.is_empty() {
        return Ok(());
    }
    let shown: Vec<&str> = untied.iter().take(10).map(String::as_str).collect();
    let extra = untied.len().saturating_sub(shown.len());
    let suffix = if extra > 0 {
        format!(" (+{extra} more)")
    } else {
        String::new()
    };
    out.refuse(
        fair_base::CitedText::new()
            .cite(fair_base::Cited::from(code_path))
            .text(&format!(
                " has untied `#[test]` function(s) in adopted crate: {}{suffix}; state a `tests` row (with `corner_case:`, `decision:`, or `relied_on:`) for every test",
                shown.join(", ")
            )),
    );
    Ok(())
}

pub(crate) fn refuse_adopted_ties(
    over: &Over<'_>,
    krate: &Crate,
    file: &InDeliverable,
    items: &CodeItems,
    stated: &[StatedRow],
    out: &mut fair_layer::Writing<'_, fair_layer::Accepting>,
) -> Result<(), LayerError> {
    refuse_dangling(over, krate, file, items, stated, out)?;
    refuse_untied_tests(over, krate, file, items, stated, out)?;
    refuse_coarse_parent_ties(over, krate, file, items, stated, out)
}

struct BehavioralTies {
    by_sym: BTreeMap<String, BTreeSet<NodeKey>>,
    added_in_file: BTreeMap<String, Vec<NodeKey>>,
}

fn collect_behavioral_ties(
    over: &Over<'_>,
    file: &InDeliverable,
    stated: &[StatedRow],
    gone: &BTreeSet<RowKey>,
) -> Result<BehavioralTies, LayerError> {
    let design = over.design();
    let carries = TieRole::code(CodeRole::CARRIES);
    let mut by_sym: BTreeMap<String, BTreeSet<NodeKey>> = BTreeMap::new();
    let mut record = |sym: &str, node: NodeKey| {
        if design
            .node(node)
            .is_some_and(|part| is_behavioral_node(part.kind))
        {
            by_sym.entry(sym.to_owned()).or_default().insert(node);
        }
    };
    for row in over.rows()? {
        let tie = row.tie();
        if tie.role() != carries || gone.contains(&tie.row_key()) {
            continue;
        }
        if let (Some(node), Some(item)) = (tie.node(), tie.item()) {
            record(&format!("{}", item.word()), node);
        }
    }
    let mut added_in_file: BTreeMap<String, Vec<NodeKey>> = BTreeMap::new();
    for row in stated.iter().filter(|row| !row.removes()) {
        if row.tie().role() != carries {
            continue;
        }
        if let (Some(node), Some(item)) = (row.tie().node(), row.tie().item()) {
            let sym = format!("{}", item.word());
            record(&sym, node);
            if row.tie().node_code_at(file).is_some() {
                added_in_file.entry(sym).or_default().push(node);
            }
        }
    }
    Ok(BehavioralTies {
        by_sym,
        added_in_file,
    })
}

fn invoked_nodes(
    item: &CodeItem,
    own: &str,
    by_sym: &BTreeMap<String, BTreeSet<NodeKey>>,
) -> BTreeSet<NodeKey> {
    let mut invoked = BTreeSet::new();
    let mut add = |sym: &str| {
        if sym != own
            && let Some(found) = by_sym.get(sym)
        {
            invoked.extend(found.iter().copied());
        }
    };
    // A method call's bare name says nothing of its type, so `.parse()` must not match `fn parse`.
    for segs in item.named_values() {
        if let [.., holder, last] = segs {
            add(&format!("{holder}::{last}"));
        }
        if let Some(last) = segs.last() {
            add(last);
        }
    }
    invoked
}

pub(crate) fn refuse_coarse_parent_ties(
    over: &Over<'_>,
    krate: &Crate,
    file: &InDeliverable,
    items: &CodeItems,
    stated: &[StatedRow],
    out: &mut fair_layer::Writing<'_, fair_layer::Accepting>,
) -> Result<(), LayerError> {
    if !is_crate_source(krate.folder(), file) {
        return Ok(());
    }
    let design = over.design();
    let code_path = krate.path(file);
    let carries = TieRole::code(CodeRole::CARRIES);
    let gone: BTreeSet<RowKey> = stated
        .iter()
        .filter(|row| row.removes())
        .map(|row| row.tie().row_key())
        .collect();
    let BehavioralTies {
        by_sym: behavioral_by_sym,
        added_in_file,
    } = collect_behavioral_ties(over, file, stated, &gone)?;
    if behavioral_by_sym.is_empty() {
        return Ok(());
    }

    let mut seen = BTreeSet::new();
    for item in items.every() {
        if item.test()
            || item.macro_generated()
            || !(item.kind() == ItemKind::FUNCTION || item.kind() == ItemKind::METHOD)
        {
            continue;
        }
        let Some(symbol) = item.symbol() else {
            continue;
        };
        if !seen.insert(symbol.clone()) {
            continue;
        }
        let sym_text = format!("{}", symbol.word());
        let key = ItemKey::new(code_path.clone(), symbol.clone());
        let mut nodes: BTreeSet<NodeKey> = over
            .of_item(&key)?
            .filter(|row| row.tie().role() == carries && !gone.contains(&row.tie().row_key()))
            .filter_map(|row| row.tie().node())
            .collect();
        if let Some(extra) = added_in_file.get(&sym_text) {
            nodes.extend(extra.iter().copied());
        }
        if nodes.is_empty()
            || !nodes.iter().all(|&node| {
                design
                    .node(node)
                    .is_some_and(|part| is_coarse_container(part.kind))
            })
        {
            continue;
        }
        let invoked_behavioral = invoked_nodes(item, &sym_text, &behavioral_by_sym);
        if invoked_behavioral.is_empty() {
            continue;
        }
        let parents: Vec<String> = nodes
            .iter()
            .map(|&n| format!("`{}`", design.shown(n).cited()))
            .collect();
        let missing: Vec<String> = invoked_behavioral
            .iter()
            .take(6)
            .map(|&n| format!("`{}`", design.shown(n).cited()))
            .collect();
        out.refuse(
            fair_base::CitedText::new()
                .cite(fair_base::Cited::from(code_path.clone()))
                .text(&format!(
                    " ties `{sym_text}` only to parent type(s) ({}), even though it invokes behavioral node(s) ({}); tie `{sym_text}` to the specific governing behavioral node(s) instead of lumping it onto the parent type",
                    parents.join(", "),
                    missing.join(", "),
                )),
        );
    }
    Ok(())
}

pub(crate) fn dangling_in_crate(
    over: &Over<'_>,
    krate: &Crate,
) -> Result<Vec<DanglingItem>, LayerError> {
    let mut dangling = Vec::new();
    for (_, file) in krate.modules() {
        if !is_crate_source(krate.folder(), file) {
            continue;
        }
        let code_path = krate.path(file);
        let Some(items) = over.reading().read(&code_path)?.and_then(ReadFile::items) else {
            continue;
        };
        let mut seen = BTreeSet::new();
        for item in items.every() {
            if !item.kind().facts::<RequiresTie>().0 || item.test() || item.macro_generated() {
                continue;
            }
            let Some(symbol) = item.symbol() else {
                continue;
            };
            if !seen.insert(symbol.clone()) {
                continue;
            }
            let sym_text = format!("{}", symbol.word());
            let key = ItemKey::new(code_path.clone(), symbol.clone());
            let carries = TieRole::code(CodeRole::CARRIES);
            let has_carries = over.of_item(&key)?.any(|row| row.tie().role() == carries);
            if !has_carries {
                dangling.push(DanglingItem {
                    path: code_path.clone(),
                    symbol: sym_text,
                });
            }
        }
    }
    Ok(dangling)
}

/// Reports the untied items of every crate that `design` declares.
///
/// The result has one entry per crate, including crates that are not adopted.
/// The audit reads the Rust files under `src/` and `build.rs`. It checks
/// functions, methods, structs, enums, unions, traits, type aliases, constants
/// and statics. It skips test code and macro-generated items. Items that share a
/// symbol in one file count once. Only a `carries` tie held by the audited crate
/// ties an item.
///
/// # Errors
///
/// Returns an error if a crate's files cannot be listed or a source file cannot
/// be read.
pub fn audit_dangling(
    design: &Design,
    files: &dyn Files,
    reading: &CodeFiles,
    ties_at: &TiesAt,
) -> Result<Vec<CrateDangling>, Unreadable> {
    let mut report = Vec::new();
    for one in design.deliverables().of(&CRATE) {
        let deliverable = one.deliverable();
        let folder = one.ships().clone();
        let adopted = deliverable.truth(&ADOPTED);
        let paths = files.paths(&folder)?;
        let mut checked_items = 0usize;
        let mut dangling = Vec::new();
        for path in &paths {
            let Some(file) = InDeliverable::within(&folder, path) else {
                continue;
            };
            if !is_crate_source(&folder, &file) {
                continue;
            }
            let Some(items) = reading.read(path)?.and_then(ReadFile::items) else {
                continue;
            };
            scan_file_items(
                path,
                items,
                deliverable.key,
                ties_at,
                &mut checked_items,
                &mut dangling,
            );
        }
        report.push(CrateDangling {
            folder,
            adopted,
            checked_items,
            dangling,
        });
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;
    use std::path::Path;
    use std::time::Duration;

    use fair_base::Word as _;
    use fair_form::Whole;
    use fair_layer::Target as _;
    use fair_layer::engine::InUse;
    use fair_os::{Disk, Scratch, WholeFile as _};
    use fair_project::{Folder, GitCaller, Identity, Opening};

    use crate::{Code, audit_dangling};

    fn test_opening() -> (InUse, Opening) {
        let in_use = InUse::new(Code.kinds(), Code.derived(), &[], &[]).expect("kinds read");
        let caller = GitCaller {
            mark: fair_base::fixed!(fair_project::EnvMark, "FAIR_DANGLING_TEST"),
            identity: fair_base::fixed!(Identity, "Fixed <fixed@example.com>"),
            leaves_out: Vec::new(),
            bound: Duration::from_mins(1),
        };
        let opening = Opening::over(in_use.language().clone(), caller).expect("std loads");
        (in_use, opening)
    }

    fn write_text(path: &Path, body: &str) {
        if let Some(parent) = path.parent() {
            Disk::make_dir(parent).expect("make parent dir");
        }
        path.write_whole(&Whole(body.to_owned()))
            .expect("write file");
    }

    fn setup_project(opening: &Opening, adopted: bool, tie_helper: bool) -> Scratch {
        let dir = Scratch::new().expect("scratch");
        let root = dir.path();
        write_text(&root.join("design/project.fair"), "# fair 1.0\n");
        let attr = if adopted {
            "via deliver.code { path = \"../crates/demo\", adopted = true }"
        } else {
            "via deliver.code { path = \"../crates/demo\" }"
        };
        write_text(
            &root.join("design/demo/demo.fair"),
            &format!("# fair\n{attr}\npub fn greet(x: bool) = x\n"),
        );
        write_text(
            &root.join("crates/demo/Cargo.toml"),
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        );
        write_text(
            &root.join("crates/demo/src/lib.rs"),
            concat!(
                "pub fn greet(x: bool) -> bool { helper(x) }\n",
                "fn helper(x: bool) -> bool { x }\n",
                "#[cfg(test)]\n",
                "mod tests {\n",
                "    #[test]\n",
                "    fn test_only_ignored() { assert!(super::greet(true)); }\n",
                "}\n",
            ),
        );
        let design_dir = root.join("design");
        let folder = Folder::read(&design_dir, opening).expect("read design");
        folder
            .normalized()
            .expect("normalize")
            .write(&design_dir)
            .expect("write ids");
        let folder = Folder::read(&design_dir, opening).expect("re-read design");
        let at = folder.at().expect("at");
        let crate_key = at
            .design()
            .deliverables()
            .of(&crate::CRATE)
            .next()
            .expect("crate deliverable")
            .deliverable()
            .key;
        let greet_key = at
            .design()
            .parts()
            .iter()
            .filter_map(fair_lang::Part::as_node)
            .find(|n| n.name().to_string().ends_with("greet"))
            .expect("greet node")
            .key;
        let mut ties = format!(
            "# fair-ties 1\n{greet_key}\t{crate_key}:src/lib.rs\tgreet\tcarries\tworker\t\tCarries greet.\n"
        );
        if tie_helper {
            let _ = writeln!(
                ties,
                "{greet_key}\t{crate_key}:src/lib.rs\thelper\tcarries\tworker\t\tCarries helper."
            );
        }
        write_text(&root.join("design/meta/ties.tsv"), &ties);
        dir
    }

    #[test]
    fn a_method_call_invokes_no_free_function_of_its_name() {
        let (_in_use, opening) = test_opening();
        let dir = setup_project(&opening, true, false);
        write_text(
            &dir.path().join("crates/demo/src/lib.rs"),
            concat!(
                "fn parse(s: &str) -> u8 { 0 }\n",
                "fn method(s: &str) { let _ = s.parse::<u8>(); }\n",
                "fn direct(s: &str) { parse(s); }\n",
            ),
        );
        let folder = Folder::read(&dir.path().join("design"), &opening).expect("read");
        let at = folder.at().expect("at");
        let node = at
            .design()
            .parts()
            .iter()
            .find_map(fair_lang::Part::as_node)
            .expect("node")
            .key;
        let by_sym = std::collections::BTreeMap::from([(
            "parse".to_owned(),
            std::collections::BTreeSet::from([node]),
        )]);
        let read = at
            .reading()
            .read(&fair_base::fixed!(
                fair_base::RepoPath,
                "crates/demo/src/lib.rs"
            ))
            .expect("read")
            .expect("exists");
        let invoked: Vec<usize> = ["method", "direct"]
            .into_iter()
            .map(|name| {
                let item = read
                    .items()
                    .expect("items")
                    .every()
                    .find(|item| {
                        item.symbol()
                            .is_some_and(|s| format!("{}", s.word()) == name)
                    })
                    .expect("item");
                super::invoked_nodes(item, name, &by_sym).len()
            })
            .collect();
        assert_eq!(invoked, [0, 1]);
    }

    #[test]
    fn audit_reports_untied_non_test_items_and_ignores_tests() {
        let (_in_use, opening) = test_opening();
        let dir = setup_project(&opening, true, false);
        let folder = Folder::read(&dir.path().join("design"), &opening).expect("read");
        let at = folder.at().expect("at");
        let ties_at = at.ties_at().expect("ties_at");
        let rows = audit_dangling(at.design(), at.files(), at.reading(), ties_at).expect("audit");
        assert_eq!(rows.len(), 1);
        assert!(rows[0].adopted);
        assert_eq!(rows[0].checked_items, 2);
        assert_eq!(rows[0].dangling.len(), 1);
        assert_eq!(rows[0].dangling[0].symbol, "helper");
    }

    #[test]
    fn audit_reports_zero_dangling_when_every_non_test_item_has_carries_tie() {
        let (_in_use, opening) = test_opening();
        let dir = setup_project(&opening, true, true);
        let folder = Folder::read(&dir.path().join("design"), &opening).expect("read");
        let at = folder.at().expect("at");
        let ties_at = at.ties_at().expect("ties_at");
        let rows = audit_dangling(at.design(), at.files(), at.reading(), ties_at).expect("audit");
        assert_eq!(rows.len(), 1);
        assert!(rows[0].dangling.is_empty(), "{:?}", rows[0].dangling);
    }

    fn bodies_codes(in_use: &InUse, dir: &Scratch, opening: &Opening) -> Vec<String> {
        let folder = Folder::read(&dir.path().join("design"), opening).expect("read");
        let at = folder.at().expect("at");
        let revision = in_use.read(at);
        let layer = in_use
            .layers()
            .find(|one| one.name().name().as_str() == "bodies")
            .expect("bodies layer");
        let stage = revision.of_layer(layer).next().expect("crate stage");
        let stated = stage.findings().expect("stage findings");
        let checked = revision.at().design().check(stated);
        checked
            .findings()
            .iter()
            .map(|f| f.key().code.to_string())
            .collect()
    }

    #[test]
    fn bodies_check_emits_code_dangling_only_for_adopted_crates() {
        let (in_use, opening) = test_opening();
        let adopted_dir = setup_project(&opening, true, false);
        let codes = bodies_codes(&in_use, &adopted_dir, &opening);
        assert!(
            codes.iter().any(|c| c == "code.dangling"),
            "expected code.dangling finding for adopted crate, got: {codes:?}"
        );

        let clean_dir = setup_project(&opening, true, true);
        let codes = bodies_codes(&in_use, &clean_dir, &opening);
        assert!(
            !codes.iter().any(|c| c == "code.dangling"),
            "expected no code.dangling when all items tied, got: {codes:?}"
        );

        let unadopted_dir = setup_project(&opening, false, false);
        let codes = bodies_codes(&in_use, &unadopted_dir, &opening);
        assert!(
            !codes.iter().any(|c| c == "code.dangling"),
            "expected no code.dangling on non-adopted crate, got: {codes:?}"
        );
    }

    fn setup_hygiene_project(opening: &Opening, adopted: bool, clean: bool) -> Scratch {
        let dir = Scratch::new().expect("scratch");
        let root = dir.path();
        write_text(&root.join("design/project.fair"), "# fair 1.0\n");
        let attr = if adopted {
            "via deliver.code { path = \"../crates/demo\", adopted = true }"
        } else {
            "via deliver.code { path = \"../crates/demo\" }"
        };
        let demo_fair = if clean {
            format!(
                "# fair\n{attr}\nuse std.store\n\
pub interface DemoApi\n  op greet(bool) → bool\n\
pub store.dir rt_dir {{ path = \".demo\" }}\n\
pub store.file lock_file {{ path = \"claim\", under = rt_dir, holds = text, format = store.format.text }}\n\
fn greet_impl(x: bool) → bool = x\n\
record DemoEnv {{ tag: int }}\n  provides DemoApi\n    op greet = greet_impl(input)\n\
rule r_world must by assumption then ∀ x ∈ bool · greet_impl(x) = x\n"
            )
        } else {
            format!(
                "# fair\n{attr}\nuse std.store\n\
pub interface DemoApi\n  op greet(bool) → bool\n\
pub const unused_flag: bool = true\n\
pub store.dir rt_dir {{ path = \".demo\" }}\n\
store.file lock_file {{ path = \"claim\", under = rt_dir, holds = text, format = store.format.text }}\n\
fn orphan(x: int) → int = x\n\
fn prose_only(x: bool) → bool\n\
record DemoEnv {{ tag: int }}\n  provides DemoApi\n    op greet = prose_only(input)\n"
            )
        };
        write_text(&root.join("design/demo/demo.fair"), &demo_fair);
        let other_fair = if clean {
            "# fair\nuse std.store\nuse demo { lock_file }\nrule r_shared must then store.path_of(lock_file) = \".demo/claim\"\n"
        } else {
            "# fair\nuse std.store\nstore.dir other_rt { path = \".demo\" }\nstore.file dup_lock { path = \"claim\", under = other_rt, holds = text, format = store.format.text }\n"
        };
        write_text(&root.join("design/other/other.fair"), other_fair);
        write_text(
            &root.join("crates/demo/Cargo.toml"),
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        );
        write_text(
            &root.join("crates/demo/src/lib.rs"),
            "pub fn greet(x: bool) -> bool { x }\n",
        );
        let design_dir = root.join("design");
        let folder = Folder::read(&design_dir, opening).expect("read design");
        folder
            .normalized()
            .expect("normalize")
            .write(&design_dir)
            .expect("write ids");
        let folder = Folder::read(&design_dir, opening).expect("re-read design");
        let at = folder.at().expect("at");
        let crate_key = at
            .design()
            .deliverables()
            .of(&crate::CRATE)
            .next()
            .expect("crate deliverable")
            .deliverable()
            .key;
        let api_key = at
            .design()
            .parts()
            .iter()
            .filter_map(fair_lang::Part::as_node)
            .find(|n| n.name().to_string().ends_with("DemoApi"))
            .expect("DemoApi node")
            .key;
        let ties = format!(
            "# fair-ties 1\n{api_key}\t{crate_key}:src/lib.rs\tgreet\tcarries\tworker\t\tCarries greet.\n"
        );
        write_text(&root.join("design/meta/ties.tsv"), &ties);
        dir
    }

    #[test]
    fn bodies_check_enforces_adopted_design_hygiene() {
        let (in_use, opening) = test_opening();

        let dirty_adopted = setup_hygiene_project(&opening, true, false);
        let codes = bodies_codes(&in_use, &dirty_adopted, &opening);
        for expected in [
            "code.disconnected",
            "code.prose_logic",
            "code.unused_export",
            "code.duplicate_store",
        ] {
            assert!(
                codes.iter().any(|c| c == expected),
                "expected {expected} for dirty adopted crate, got: {codes:?}"
            );
        }

        let dirty_unadopted = setup_hygiene_project(&opening, false, false);
        let codes = bodies_codes(&in_use, &dirty_unadopted, &opening);
        for forbidden in [
            "code.disconnected",
            "code.prose_logic",
            "code.unused_export",
            "code.duplicate_store",
        ] {
            assert!(
                !codes.iter().any(|c| c == forbidden),
                "unexpected {forbidden} on unadopted crate, got: {codes:?}"
            );
        }

        let clean_adopted = setup_hygiene_project(&opening, true, true);
        let codes = bodies_codes(&in_use, &clean_adopted, &opening);
        let code_findings: Vec<_> = codes.iter().filter(|c| c.starts_with("code.")).collect();
        assert!(
            code_findings.is_empty(),
            "expected zero code.* findings on clean adopted crate, got: {code_findings:?}"
        );
    }

    /// An adopted crate with three `pub` consts no other design folder reads: the crate's
    /// `tests/` import `FORMAT_VERSION`, a `#[cfg(test)]` test of `src/` reads `INLINE_LIMIT`,
    /// and no test reads `UNREAD_LIMIT`.
    fn setup_tested_const_project(opening: &Opening) -> Scratch {
        let dir = Scratch::new().expect("scratch");
        let root = dir.path();
        write_text(&root.join("design/project.fair"), "# fair 1.0\n");
        write_text(
            &root.join("design/demo/demo.fair"),
            concat!(
                "# fair\n",
                "via deliver.code { path = \"../crates/demo\", adopted = true }\n",
                "pub fn greet(x: bool) = x\n",
                "pub const format_version: int = 1\n",
                "pub const inline_limit: int = 3\n",
                "pub const unread_limit: int = 2\n",
            ),
        );
        write_text(
            &root.join("crates/demo/Cargo.toml"),
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        );
        write_text(
            &root.join("crates/demo/src/lib.rs"),
            concat!(
                "pub fn greet(x: bool) -> bool { x }\n",
                "pub const FORMAT_VERSION: i64 = 1;\n",
                "pub const INLINE_LIMIT: i64 = 3;\n",
                "pub const UNREAD_LIMIT: i64 = 2;\n",
                "#[cfg(test)]\n",
                "mod tests {\n",
                "    #[test]\n",
                "    fn inline_limit_is_three() { assert_eq!(super::INLINE_LIMIT, 3); }\n",
                "}\n",
            ),
        );
        write_text(
            &root.join("crates/demo/tests/format.rs"),
            concat!(
                "use demo::FORMAT_VERSION;\n",
                "#[test]\n",
                "fn format_version_is_one() { assert_eq!(FORMAT_VERSION, 1); }\n",
            ),
        );
        let design_dir = root.join("design");
        let folder = Folder::read(&design_dir, opening).expect("read design");
        folder
            .normalized()
            .expect("normalize")
            .write(&design_dir)
            .expect("write ids");
        let folder = Folder::read(&design_dir, opening).expect("re-read design");
        let at = folder.at().expect("at");
        let crate_key = at
            .design()
            .deliverables()
            .of(&crate::CRATE)
            .next()
            .expect("crate deliverable")
            .deliverable()
            .key;
        let key_of = |name: &str| {
            at.design()
                .parts()
                .iter()
                .filter_map(fair_lang::Part::as_node)
                .find(|n| n.name().to_string().ends_with(name))
                .expect("design node")
                .key
        };
        let mut ties = String::from("# fair-ties 1\n");
        for (node, item) in [
            ("greet", "greet"),
            ("format_version", "FORMAT_VERSION"),
            ("inline_limit", "INLINE_LIMIT"),
            ("unread_limit", "UNREAD_LIMIT"),
        ] {
            let _ = writeln!(
                ties,
                "{}\t{crate_key}:src/lib.rs\t{item}\tcarries\tworker\t\tCarries {item}.",
                key_of(node)
            );
        }
        write_text(&root.join("design/meta/ties.tsv"), &ties);
        dir
    }

    #[test]
    fn unused_export_counts_the_crates_tests_folder_as_a_reader() {
        let (in_use, opening) = test_opening();
        let dir = setup_tested_const_project(&opening);
        let folder = Folder::read(&dir.path().join("design"), &opening).expect("read");
        let at = folder.at().expect("at");
        let revision = in_use.read(at);
        let layer = in_use
            .layers()
            .find(|one| one.name().name().as_str() == "bodies")
            .expect("bodies layer");
        let stage = revision.of_layer(layer).next().expect("crate stage");
        let stated = stage.findings().expect("stage findings");
        let checked = revision.at().design().check(stated);
        let unused: Vec<String> = (checked.findings().iter())
            .filter(|f| f.key().code.to_string() == "code.unused_export")
            .map(fair_lang::Finding::unplaced)
            .collect();
        let named = |name: &str| unused.iter().any(|line| line.contains(name));
        assert!(
            !named("format_version"),
            "a const the crate's tests/ import is read: {unused:?}"
        );
        assert!(
            named("inline_limit") && named("unread_limit"),
            "a const only src/ tests or no test reads stays unused: {unused:?}"
        );
    }

    #[test]
    fn bodies_check_accepts_adopted_pub_fn_library_without_interface_wrapper() {
        let (in_use, opening) = test_opening();
        let dir = setup_project(&opening, true, true);
        let codes = bodies_codes(&in_use, &dir, &opening);
        let code_findings: Vec<_> = codes.iter().filter(|c| c.starts_with("code.")).collect();
        assert!(
            code_findings.is_empty(),
            "expected zero code.* findings on clean adopted pub fn crate, got: {code_findings:?}"
        );
    }

    #[test]
    fn audit_requires_explicit_carries_tie_for_methods() {
        let (_in_use, opening) = test_opening();
        let dir = Scratch::new().expect("scratch");
        let root = dir.path();
        write_text(&root.join("design/project.fair"), "# fair 1.0\n");
        write_text(
            &root.join("design/demo/demo.fair"),
            "# fair\nvia deliver.code { path = \"../crates/demo\", adopted = true }\npub record Widget { id: int }\n",
        );
        write_text(
            &root.join("crates/demo/Cargo.toml"),
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        );
        write_text(
            &root.join("crates/demo/src/lib.rs"),
            concat!(
                "pub struct Widget { pub id: i64 }\n",
                "impl Widget { pub fn id(&self) -> i64 { self.id } }\n",
                "impl std::fmt::Display for Widget {\n",
                "    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, \"{}\", self.id) }\n",
                "}\n",
                "struct Orphan;\n",
                "impl Orphan { fn touch(&self) {} }\n",
                "fn standalone_helper() {}\n",
            ),
        );
        let design_dir = root.join("design");
        Folder::read(&design_dir, &opening)
            .expect("read")
            .normalized()
            .expect("normalize")
            .write(&design_dir)
            .expect("write");
        let folder = Folder::read(&design_dir, &opening).expect("re-read");
        let at = folder.at().expect("at");
        let crate_key = at
            .design()
            .deliverables()
            .of(&crate::CRATE)
            .next()
            .expect("crate")
            .deliverable()
            .key;
        let widget_key = at
            .design()
            .parts()
            .iter()
            .filter_map(fair_lang::Part::as_node)
            .find(|n| n.name().to_string().ends_with("Widget"))
            .expect("Widget")
            .key;
        write_text(
            &root.join("design/meta/ties.tsv"),
            &format!(
                "# fair-ties 1\n\
                 {widget_key}\t{crate_key}:src/lib.rs\tWidget\tcarries\tworker\n\
                 {widget_key}\t{crate_key}:src/lib.rs\tWidget::id\tcarries\tworker\n"
            ),
        );
        let folder = Folder::read(&design_dir, &opening).expect("final read");
        let at = folder.at().expect("at");
        let ties_at = at.ties_at().expect("ties_at");
        let rows = audit_dangling(at.design(), at.files(), at.reading(), ties_at).expect("audit");
        let symbols: Vec<&str> = rows[0].dangling.iter().map(|d| d.symbol.as_str()).collect();
        assert!(
            !symbols.contains(&"Widget") && !symbols.contains(&"Widget::id"),
            "explicitly tied Widget and Widget::id must not be dangling, got: {symbols:?}"
        );
        assert!(
            symbols.iter().any(|s| s.contains("Display>::fmt"))
                && symbols.contains(&"Orphan")
                && symbols.contains(&"Orphan::touch")
                && symbols.contains(&"standalone_helper"),
            "untied trait method, orphan struct, its method, and standalone helper must stay dangling, got: {symbols:?}"
        );
    }

    #[test]
    fn audit_ignores_untied_macro_generated_trait_impls_while_allowing_explicit_ties() {
        let (_in_use, opening) = test_opening();
        let dir = Scratch::new().expect("scratch");
        let root = dir.path();
        write_text(&root.join("design/project.fair"), "# fair 1.0\n");
        write_text(
            &root.join("design/demo/demo.fair"),
            "# fair\nvia deliver.code { path = \"../crates/demo\", adopted = true }\npub record Fallen { tag: int }\n",
        );
        write_text(
            &root.join("crates/fair-base/Cargo.toml"),
            "[package]\nname = \"fair-base\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        );
        write_text(
            &root.join("crates/fair-base/src/words.rs"),
            include_str!("../tests/fixtures/fair_base_words.rs.txt"),
        );
        write_text(
            &root.join("crates/demo/Cargo.toml"),
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[dependencies]\nfair-base = { path = \"../fair-base\" }\n",
        );
        write_text(
            &root.join("crates/demo/src/lib.rs"),
            "pub struct Fallen { pub tag: i64 }\nfair_base::words!(Fallen: fair_base::Cited { Fallen { .. } => [\"fallen\"] });\n",
        );
        let design_dir = root.join("design");
        let folder = Folder::read(&design_dir, &opening).expect("read design");
        folder
            .normalized()
            .expect("normalize")
            .write(&design_dir)
            .expect("write ids");
        let folder = Folder::read(&design_dir, &opening).expect("re-read design");
        let at = folder.at().expect("at");
        let crate_key = at
            .design()
            .deliverables()
            .of(&crate::CRATE)
            .next()
            .expect("crate")
            .deliverable()
            .key;
        let fallen_key = at
            .design()
            .parts()
            .iter()
            .filter_map(fair_lang::Part::as_node)
            .find(|n| n.name().to_string().ends_with("Fallen"))
            .expect("Fallen")
            .key;
        write_text(
            &root.join("design/meta/ties.tsv"),
            &format!(
                "# fair-ties 1\n{fallen_key}\t{crate_key}:src/lib.rs\tFallen\tcarries\tworker\n"
            ),
        );
        let folder = Folder::read(&design_dir, &opening).expect("final read");
        let at = folder.at().expect("at");
        let ties_at = at.ties_at().expect("ties_at");
        let rows = audit_dangling(at.design(), at.files(), at.reading(), ties_at).expect("audit");
        assert!(
            rows[0].dangling.is_empty(),
            "untied macro-generated impls from fair_base::words! must not be flagged dangling: {:?}",
            rows[0].dangling
        );
        let read = at
            .reading()
            .read(&fair_base::fixed!(
                fair_base::RepoPath,
                "crates/demo/src/lib.rs"
            ))
            .expect("read")
            .expect("exists");
        let cell: fair_base::Cell = "<Fallen as Display>::fmt".parse().expect("cell");
        assert!(
            read.find(&cell).is_some(),
            "ReadFile::find must resolve macro-generated <Fallen as Display>::fmt"
        );
    }
}
