//! The Rust reader, over tree-sitter's parse tree: a file read once into its
//! items, each with what it states, every answer about it a filter over
//! them, and a code root's index of the references between its files'
//! items.

use std::ops::Range;
use std::sync::Arc;

use super::items::RefShape;
use super::{CodeImport, CodeItems, KeptCitation, Parsing, SourceFile, StubText};
use crate::InPackage;
use crate::manifest::PackagePlace;

/// An item's attributes, and the names serde and clap give a member.
mod attrs;
/// AST-based blanking of `#[cfg(test)]` and `#![cfg(test)]` subtrees.
mod cfg_test;
/// Comment citations of paths existing in host-kept folders.
mod citations;
/// What a Rust file states of an item.
mod facts;
/// Production-code hygiene scan over the parse tree.
mod hygiene;
/// A file's items, read once.
mod items;
/// Trait impl template extraction and instantiation for `macro_rules!`.
mod macros;
/// The names Rust gives every file.
mod names;
/// The grammar's node kinds the reader reads as items.
mod nodes;
/// An item's references.
mod refs;
/// A code root's index and surface.
mod resolve;
/// The packages a code root holds, by their manifests.
mod root;
/// What an item states as structure.
mod shape;
/// Orthogonal `Production`, `Test`, and `Comments` AST slices.
mod slices;

pub(crate) use macros::{
    CalledMacros, MacroEnv, MacroScope, RawMacroDef, ScopedMacroDef, extract_defs_from_text,
    scan_called_macros,
};
pub(crate) use resolve::{ModuleLevels, index, module_ancestors, surface};
pub(crate) use slices::FileSlices;

/// Checks whether `src` declares the out-of-line module at the path `module` from it, through its
/// inline modules, and whether every matching declaration is gated by `#[cfg(test)]` (or inside a
/// `#![cfg(test)]` file/module). Returns `None` when `src` does not declare it.
pub(crate) fn outline_mod_is_cfg_test(
    src: &str,
    module: &super::Symbol,
    parsing: &Parsing,
) -> Option<bool> {
    let path = module.to_string();
    let steps: Vec<&str> = path.split("::").collect();
    if !steps.iter().all(|step| src.contains(step)) {
        return None;
    }
    let tree = parsing.rust(src)?;
    let root = tree.root_node();
    let mut declared: Option<bool> = None;
    // Each file or inline module on the way, with the steps left in it and whether it is test code.
    let mut open = vec![(root, &steps[..], attrs::inner_cfg_test(src, root))];
    while let Some((holder, steps, tested)) = open.pop() {
        let Some((step, below)) = steps.split_first() else {
            continue;
        };
        for child in super::children(holder) {
            let named = |name| super::text(src, name) == *step;
            if child.kind() != "mod_item" || !child.child_by_field_name("name").is_some_and(named) {
                continue;
            }
            let gated = tested || attrs::Attrs::before(src, child).cfg_test();
            match (child.child_by_field_name("body"), below) {
                (None, []) => declared = Some(gated && declared.unwrap_or(true)),
                (Some(body), [_, ..]) => {
                    open.push((body, below, gated || attrs::inner_cfg_test(src, body)));
                }
                (None, [_, ..]) | (Some(_), []) => {}
            }
        }
    }
    declared
}

/// What the `use` items and `extern crate` renames of `src` bring in,
/// wherever they stand in it.
pub(crate) fn imports(src: &str, parsing: &Parsing) -> Vec<CodeImport> {
    let Some(tree) = parsing.rust(src) else {
        return Vec::new();
    };
    let mut read = refs::Refs::new(src, &[]);
    let mut nodes = vec![tree.root_node()];
    while let Some(node) = nodes.pop() {
        match node.kind() {
            "use_declaration" => {
                if let Some(argument) = node.child_by_field_name("argument") {
                    read.use_tree(argument, &mut Vec::new());
                }
            }
            "extern_crate_declaration" => read.crate_alias(node),
            _ => nodes.extend(super::children(node)),
        }
    }
    (read.out.into_iter())
        .filter_map(|reference| {
            let name = match reference.shape {
                RefShape::Import(name) => Some(name),
                RefShape::Glob => None,
                _ => return None,
            };
            Some(CodeImport {
                path: reference.path,
                name,
            })
        })
        .collect()
}

/// The Rust file at `in_package` under its package, read once from its
/// text through `parsing`, marked as test code when `in_tests` holds, using
/// external and sibling `macro_rules!` definitions from `macros`.
pub(crate) fn read(
    in_package: &InPackage,
    in_tests: bool,
    text: String,
    parsing: &Parsing,
    macros: &MacroEnv,
    own_crate: Option<&str>,
) -> Box<dyn SourceFile> {
    Box::new(RustFile::new(
        in_package, in_tests, text, parsing, macros, own_crate,
    ))
}

/// A Rust file read once into its items, each with what it states, for
/// every question about it. It keeps no parse tree.
struct RustFile {
    text: Arc<str>,
    items: CodeItems,
    comments: Box<[citations::Candidate]>,
    slices: FileSlices,
    cfg_test: Box<[Range<usize>]>,
}

impl RustFile {
    /// Parses `text`, the file at `in_package` under its package, and reads
    /// its items and what they state while the parse lives. A file that
    /// does not parse is no error.
    fn new(
        in_package: &InPackage,
        in_tests: bool,
        text: String,
        parsing: &Parsing,
        macros: &MacroEnv,
        own_crate: Option<&str>,
    ) -> RustFile {
        let in_tests = in_tests || PackagePlace::of(in_package).is_some_and(PackagePlace::is_test);
        let text: Arc<str> = text.into();
        let (items, comments, slices, cfg_test) = if let Some(tree) = parsing.rust(&text) {
            let macro_table = if text.contains('!') {
                macros.resolve_for_file(&text, &tree, own_crate)
            } else {
                macros::MacroTable::default()
            };
            let mut read = facts::state(
                items::read(&text, &tree, in_tests, parsing, &macro_table),
                &text,
                parsing,
            );
            read.set_hygiene(hygiene::scan(&text, &tree, in_tests));
            let comments = citations::scan(&text, &tree);
            let slices = slices::scan(&text, &tree, in_tests);
            let cfg_test = cfg_test::scan(&text, &tree);
            let root = tree.root_node();
            read.set_parse_error(root.has_error());
            read.set_crate_lints(
                attrs::inner_lint_args(&text, root, "forbid"),
                attrs::inner_lint_args(&text, root, "deny"),
                attrs::inner_warn_args(&text, root),
            );
            (read, comments, slices, cfg_test)
        } else {
            let mut empty = CodeItems::new(Vec::new());
            empty.set_parse_error(true);
            (
                empty,
                Box::default(),
                FileSlices::unparsed(),
                Box::default(),
            )
        };
        RustFile {
            text,
            items,
            comments,
            slices,
            cfg_test,
        }
    }
}

/// Each question is answered from the one reading of the items. A file that
/// does not parse answers from no items.
impl SourceFile for RustFile {
    fn text(&self) -> &str {
        &self.text
    }

    fn items(&self) -> &CodeItems {
        &self.items
    }

    fn stub(&self) -> StubText {
        let src: &str = &self.text;
        // A top-level item that defines a macro stays whole.
        let defines_macro = |entry: &super::Entry| {
            entry.item().is_some_and(|item| {
                (item.with_members()).any(|item| item.kind() == crate::ItemKind::MACRO)
            })
        };
        let macros: Vec<Range<usize>> = (self.items.entries().iter())
            .filter(|entry| defines_macro(entry))
            .map(super::Entry::span)
            .collect();
        let mut out = String::with_capacity(src.len());
        let mut copied = 0;
        for (_, body) in self.items.bodies() {
            let span = body.span();
            if body.broken || span.start < copied || macros.iter().any(|r| r.contains(&span.start))
            {
                continue;
            }
            let line = src[..span.start].rfind('\n').map_or(0, |n| n + 1);
            let indent: String = src[line..]
                .chars()
                .take_while(|c| *c == ' ' || *c == '\t')
                .collect();
            out.push_str(&src[copied..span.start]);
            out.push('\n');
            out.push_str(&indent);
            out.push_str("    todo!()\n");
            out.push_str(&indent);
            copied = span.end;
        }
        out.push_str(&src[copied..]);
        StubText(out)
    }

    fn kept_citations(
        &self,
        from: &fair_base::RepoDir,
        files: &dyn fair_base::Files,
    ) -> Result<Vec<KeptCitation>, fair_base::Unreadable> {
        citations::resolve(&self.comments, from, files)
    }

    fn slices(&self) -> &FileSlices {
        &self.slices
    }

    fn strip_cfg_test(&self) -> String {
        cfg_test::blank(&self.text, &self.cfg_test)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use fair_base::RepoPath;

    use crate::ItemFacts;
    use crate::reader::items::Receiver;
    use crate::reader::{
        CodeConst, CodeFiles, CodeIdent, CodeItem, CodePath, CodeType, Entry, Facts, ItemKind,
        Limit, PathSegment, Symbol, TypePath, Visibility, testing,
    };

    /// The reading of `src` as a crate's `src/lib.rs`, the one file it holds.
    fn lib(src: &str) -> CodeFiles {
        let code = testing::reading(BTreeMap::from([(path(), src.to_owned())]));
        code.read(&path()).unwrap();
        code
    }

    fn path() -> RepoPath {
        fair_base::fixed!(RepoPath, "src/lib.rs")
    }

    fn items(code: &CodeFiles) -> &CodeItems {
        code.file(&path()).unwrap().items().unwrap()
    }

    fn symbol(text: &str) -> Symbol {
        text.parse().unwrap()
    }

    fn const_value(src: &str, item: &str) -> Option<CodeConst> {
        let code = lib(src);
        let key = crate::ItemKey::new(path(), symbol(item));
        match code.item(&key)?.facts() {
            ItemFacts(Facts::Rust { value, .. }) => value,
            ItemFacts(Facts::Proto { .. } | Facts::Named { .. } | Facts::Value { .. }) => None,
        }
    }

    /// Spans, kinds and symbols are what a later step reads an item's body by.
    #[test]
    fn items_nest_with_symbols_kinds_and_spans() {
        let src = "pub struct Spec { pub n: u32 }\nimpl Spec {\n    pub fn new() -> Self { Self { n: 0 } }\n}\n\
                   impl From<u8> for Spec {\n    fn from(_: u8) -> Self { Self::new() }\n}\n\
                   pub enum Mode { Off, On(Spec) }\n\
                   #[cfg(test)]\nmod tests {\n    #[test]\n    fn a_test() {}\n}\n";
        let code = lib(src);
        let items: Vec<&CodeItem> = items(&code)
            .entries()
            .iter()
            .filter_map(Entry::item)
            .collect();
        let new = &items[1].members()[0];
        assert_eq!(new.symbol(), Some(&symbol("Spec::new")));
        assert_eq!(new.kind(), ItemKind::METHOD);
        assert_eq!(new.visibility(), Visibility::PUBLIC);
        assert_eq!(new.signature, "pub fn new() -> Self");
        assert_eq!(&src[new.span()], "pub fn new() -> Self { Self { n: 0 } }");
        assert_eq!(
            items[2].members()[0].symbol(),
            Some(&symbol("<Spec as From<u8>>::from"))
        );
        assert_eq!(items[3].members()[1].symbol(), Some(&symbol("Mode::On")));
        let test = &items[4].members()[0];
        assert_eq!(
            (test.symbol(), test.kind()),
            (Some(&symbol("tests::a_test")), ItemKind::TEST)
        );
        assert!(test.test() && items[4].test() && !items[0].test());
    }

    /// A restricted item is seen in the module its visibility names and under it, and nowhere else.
    #[test]
    fn a_restricted_visibility_reaches_the_module_its_path_names_and_those_under_it() {
        let code = lib(
            "pub(self) struct A;\npub(super) struct B;\npub(in super::super) struct C;\n\
             pub(in crate::a) struct D;\npub(crate) struct E;\nstruct F;\npub(in crate) struct G;\n",
        );
        let reach: Vec<Visibility> = (items(&code).declared())
            .map(CodeItem::visibility)
            .collect();
        assert_eq!(
            reach,
            [
                Visibility::Restricted(Limit::Up(0)),
                Visibility::Restricted(Limit::Up(1)),
                Visibility::Restricted(Limit::Up(2)),
                Visibility::Restricted(Limit::Below(1)),
                Visibility::Crate,
                Visibility::Private,
                Visibility::Crate,
            ]
        );
        let module = |steps: &[&str]| CodePath::new(steps.iter().copied().map(CodeIdent::new));
        let own = module(&["a", "b", "c"]);
        let seen = |from: &[&str]| -> Vec<bool> {
            (reach.iter())
                .map(|visibility| visibility.reaches(&own, &module(from)))
                .collect()
        };
        assert_eq!(
            seen(&["a", "b", "c", "d"]),
            [true, true, true, true, true, true, true]
        );
        assert_eq!(
            seen(&["a", "b", "x"]),
            [false, true, true, true, true, false, true]
        );
        assert_eq!(
            seen(&["a", "x"]),
            [false, false, true, true, true, false, true]
        );
        assert_eq!(
            seen(&["x"]),
            [false, false, false, false, true, false, true]
        );
    }

    /// A body's references split into the values, the types and the methods called on a value,
    /// so a method's name is never read as a path.
    #[test]
    fn a_body_names_values_and_types_apart_from_the_methods_it_calls() {
        let src = "fn answer(text: &String) -> Span {\n    \
                   let span: Span = Span { at: LIMIT };\n    \
                   other::measure(text.as_str(), Span::new(span.width()), self.mode())\n}\n";
        let code = lib(src);
        let item = &items(&code).entries()[0];
        let Some(item) = item.item() else {
            panic!("`answer` reads as an item");
        };
        let joined = |paths: Vec<&[String]>| -> Vec<String> {
            paths.into_iter().map(|path| path.join("::")).collect()
        };
        assert_eq!(
            joined(item.named_values().collect()),
            ["LIMIT", "other::measure", "Span::new"]
        );
        assert_eq!(joined(item.named_types().collect()), ["String", "Span"]);
        let methods: Vec<&str> = (item.refs().iter())
            .filter(|r| r.shape.is_method())
            .filter_map(|r| r.path.last().map(String::as_str))
            .collect();
        assert_eq!(methods, ["as_str", "width", "mode"]);
    }

    /// A call on a value keeps what the code writes of the value's type: a parameter's or a
    /// `let`'s type, a struct literal's, what a call of a path gives, a local bound to one of
    /// those, in a macro's tokens too; and nothing for `self` or a value it cannot see.
    #[test]
    fn a_call_on_a_value_keeps_what_the_code_writes_of_its_type() {
        let src = "fn answer(text: &String, n: u8) {\n    \
                   text.len();\n    \
                   let span: Span = make();\n    span.width();\n    \
                   Span { at: n }.start();\n    \
                   Span::new(n).end();\n    \
                   let made = Span::new(n);\n    let copy = made;\n    \
                   assert!(copy.empty());\n    \
                   self.mode();\n    \
                   (n + 1).pow(2);\n    \
                   other().size();\n}\n";
        let code = lib(src);
        let item = items(&code).every().next().unwrap();
        let seen = |name: &str| {
            let call = (item.refs().iter())
                .find(|r| r.shape.is_method() && r.path.last().is_some_and(|last| last == name));
            match &call.unwrap().shape {
                RefShape::Method(receiver) => receiver.clone(),
                other => panic!("{other:?}"),
            }
        };
        let path = |words: &[&str]| words.iter().map(|word| (*word).to_owned()).collect();
        let ty = |name: &str| {
            let segment = PathSegment::new(name, Vec::new(), Vec::new());
            CodeType::Path(TypePath::new(vec![segment]).unwrap())
        };
        let string = CodeType::reference(false, false, ty("String"));
        assert_eq!(seen("len"), Receiver::Of(string));
        assert_eq!(seen("width"), Receiver::Of(ty("Span")));
        assert_eq!(seen("start"), Receiver::Of(ty("Span")));
        assert_eq!(seen("end"), Receiver::Given(path(&["Span", "new"])));
        assert_eq!(seen("empty"), Receiver::Given(path(&["Span", "new"])));
        assert_eq!(seen("mode"), Receiver::Unseen);
        assert_eq!(seen("pow"), Receiver::Unseen);
        assert_eq!(seen("size"), Receiver::Given(path(&["other"])));
    }

    /// A type's rename leaves its impl's body and each method's body as they
    /// hash, so a row follows them under the new name.
    #[test]
    fn a_renamed_types_impl_and_methods_keep_their_body_hashes() {
        let hashes = |name: &str| {
            let src = format!(
                "pub struct {name};\nimpl {name} {{\n    pub fn new(n: u8) -> {name} {{\n        let m = n;\n        {name}::from(m)\n    }}\n}}\n"
            );
            let code = lib(&src);
            let block = items(&code).entries()[1].item().unwrap();
            let method = &block.members()[0];
            (block.fingerprint().body, method.fingerprint())
        };
        assert_eq!(hashes("Spec"), hashes("Plan"));
    }

    /// A function in a macro's input holds the items its body declares, so
    /// no two members of one item overlap.
    #[test]
    fn a_macros_function_holds_the_items_its_body_declares() {
        let code = lib("kinds! { fn outer() { const INNER: u8 = 1; fn deep() {} } }\n");
        let symbols = |item: &CodeItem| -> Vec<String> {
            (item.members().iter())
                .filter_map(|member| Some(member.symbol()?.to_string()))
                .collect()
        };
        let call = items(&code).every().next().unwrap();
        assert_eq!(symbols(call), ["outer::outer"]);
        assert_eq!(
            symbols(&call.members()[0]),
            ["outer::outer::INNER", "outer::outer::deep"]
        );
    }

    /// A local, a generic and a string or comment is no reference.
    #[test]
    fn references_leave_out_what_binds_locally_and_literals() {
        let src = "fn f<T: Bound>(a: T, g: Other) -> Out {\n    // Comment::Path\n    let b = \"Text::Path\";\n    let c = helper(a);\n    c.call();\n    g(b);\n    assert_eq!(c, Some(LIMIT));\n    Out::new(c)\n}\n";
        let code = lib(src);
        let item = items(&code).every().next().unwrap();
        let paths: Vec<Vec<&str>> = (item.refs().iter())
            .map(|r| r.path.iter().map(String::as_str).collect())
            .collect();
        assert_eq!(
            paths,
            [
                vec!["Bound"],
                vec!["Other"],
                vec!["Out"],
                vec!["helper"],
                vec!["call"],
                vec!["assert_eq"],
                vec!["Some"],
                vec!["LIMIT"],
                vec!["Out", "new"]
            ]
        );
    }

    #[test]
    fn reads_rust_consts() {
        let src = "pub const WAIT: std::time::Duration = std::time::Duration::from_secs(45);\n\
                   const MOST: usize = 3 * (1_000 + 2);\nconst MS: Duration = Duration::from_millis(1500);\n";
        assert_eq!(const_value(src, "WAIT"), Some(CodeConst::Millis(45_000)));
        assert_eq!(const_value(src, "MOST"), Some(CodeConst::Int(3006)));
        assert_eq!(const_value(src, "MS"), Some(CodeConst::Millis(1500)));
        let texts = "const A: &str = \"a\\tb\\\n    c\";\nstatic B: &[u8] = br#\"x\"y\"#;\n\
                     const C: [&str; 2] = [\"p\", r\"q\\\"];\nconst D: &str = concat!(\"d\", \"e\");\n\
                     const E: String = format!(\"{}\", 1);\n";
        let text = |s: &str| Some(CodeConst::Text(s.to_owned()));
        assert_eq!(const_value(texts, "A"), text("a\tbc"));
        assert_eq!(const_value(texts, "B"), text("x\"y"));
        let pq = vec!["p".to_owned(), "q\\".to_owned()];
        assert_eq!(const_value(texts, "C"), Some(CodeConst::Texts(pq)));
        assert_eq!(const_value(texts, "D"), text("de"));
        assert_eq!(const_value(texts, "E"), None);
    }

    /// A tie's constant inside a macro's input is still there, as the macro
    /// call it names and as a member of its own.
    #[test]
    fn reads_consts_in_a_macros_input() {
        let src = "cfg_if! { if #[cfg(unix)] {\n    pub const LIMIT: usize = 3 * 2;\n    const NEXT: usize = LIMIT + 1;\n} }\n";
        assert_eq!(const_value(src, "LIMIT"), Some(CodeConst::Int(6)));
        assert_eq!(const_value(src, "LIMIT::NEXT"), Some(CodeConst::Int(7)));
    }

    /// A test function is told by its attributes, past qualifiers and an
    /// attribute's own arguments.
    #[test]
    fn reads_test_attributes_past_qualifiers() {
        let src = "#[test]\n#[test_case(1 ; \"one\")]\npub(crate) fn cased() {}\n\
                   #[serial(key = { 1 })] #[tokio::test(start_paused = { true })]\n\
                   pub async fn paused() {}\n\
                   #[test]\n#[ignore = \"slow\"]\nunsafe extern \"C\" fn slow() {}\n\
                   #[cfg(test)] fn configured() {}\n";
        let code = lib(src);
        let kinds: Vec<ItemKind> = items(&code).every().map(CodeItem::kind).collect();
        assert_eq!(
            kinds,
            [
                ItemKind::TEST,
                ItemKind::TEST,
                ItemKind::TEST,
                ItemKind::FUNCTION
            ]
        );
    }

    /// A stub keeps every item's head and empties each body the items hold,
    /// a function in a macro's input among them, but for an item that
    /// defines a macro.
    #[test]
    fn a_stub_empties_each_body_but_a_macros() {
        let src = "fn a() -> u8 {\n    1\n}\nkinds! { fn b() { 2 } }\nfn c() {\n    macro_rules! m { () => {} }\n}\n\
                   wrap! { macro_rules! n { () => { fn z() { 3 } } } }\n";
        let code = lib(src);
        let stub = code.file(&path()).unwrap().stub().unwrap();
        assert_eq!(
            stub.0,
            "fn a() -> u8 {\n    todo!()\n}\nkinds! { fn b() {\n    todo!()\n} }\nfn c() {\n    macro_rules! m { () => {} }\n}\n\
             wrap! { macro_rules! n { () => { fn z() { 3 } } } }\n"
        );
    }
}
