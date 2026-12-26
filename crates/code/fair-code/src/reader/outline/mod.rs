//! The outline reader: the items of a Python, Java, Kotlin, C++ or
//! TypeScript file, read from the language's tree-sitter grammar for their
//! names, lines and token hashes alone. An item is a function, a method, a
//! class or another declared type, an enum and its constants, a field, a
//! constant, or an assignment at the top of a module or class, named within
//! its file by the steps its language writes a path in, `Job.run` or
//! `ns::Handler::create`. A file is read as far as it parses, and an item
//! inside a part that does not parse is read where its grammar finds it.
//! The reader resolves no import, reads no value and keeps no parse.

use fair_base::{RepoPath, ShortHash};
use tree_sitter::Node;

use super::stepped::{Found, NamedFile, Naming};
use super::{Parsing, line, text, tokens};

/// C++'s items.
mod cpp;
/// Java's items.
mod java;
/// Kotlin's items.
mod kotlin;
/// Python's items.
mod python;
/// TypeScript's items, and TSX's.
mod typescript;

/// A language whose files the reader reads for their outline alone.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum OutlineLanguage {
    /// Python, `.py` and `.pyi`.
    Python,
    /// Java, `.java`.
    Java,
    /// Kotlin, `.kt` and `.kts`.
    Kotlin,
    /// C++, its sources and headers, `.h` among them.
    Cpp,
    /// TypeScript, `.ts`, `.mts` and `.cts`.
    TypeScript,
    /// TypeScript with JSX, `.tsx`.
    Tsx,
}

impl OutlineLanguage {
    /// The language whose file `path` is, by its extension.
    pub(super) fn of(path: &RepoPath) -> Option<OutlineLanguage> {
        match path.extension()? {
            "py" | "pyi" => Some(OutlineLanguage::Python),
            "java" => Some(OutlineLanguage::Java),
            "kt" | "kts" => Some(OutlineLanguage::Kotlin),
            "cpp" | "cc" | "cxx" | "c++" | "hpp" | "hh" | "hxx" | "h" => Some(OutlineLanguage::Cpp),
            "ts" | "mts" | "cts" => Some(OutlineLanguage::TypeScript),
            "tsx" => Some(OutlineLanguage::Tsx),
            _ => None,
        }
    }

    /// Its tree-sitter grammar, which [`Parsing`] makes its one parser of.
    pub(super) fn grammar(self) -> tree_sitter::Language {
        match self {
            OutlineLanguage::Python => tree_sitter_python::LANGUAGE.into(),
            OutlineLanguage::Java => tree_sitter_java::LANGUAGE.into(),
            OutlineLanguage::Kotlin => tree_sitter_kotlin_ng::LANGUAGE.into(),
            OutlineLanguage::Cpp => tree_sitter_cpp::LANGUAGE.into(),
            OutlineLanguage::TypeScript => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
            OutlineLanguage::Tsx => tree_sitter_typescript::LANGUAGE_TSX.into(),
        }
    }

    /// The node kinds of its comments, which an item's hash leaves out.
    fn comments(self) -> &'static [&'static str] {
        match self {
            OutlineLanguage::Python
            | OutlineLanguage::Cpp
            | OutlineLanguage::TypeScript
            | OutlineLanguage::Tsx => &["comment"],
            OutlineLanguage::Java | OutlineLanguage::Kotlin => &["line_comment", "block_comment"],
        }
    }

    /// The node kinds of its string literals, each one token of an item's hash.
    fn strings(self) -> &'static [&'static str] {
        match self {
            OutlineLanguage::Python => &["string"],
            OutlineLanguage::Java => &["string_literal"],
            OutlineLanguage::Kotlin => &["string_literal", "multiline_string_literal"],
            OutlineLanguage::Cpp => &["string_literal", "raw_string_literal"],
            OutlineLanguage::TypeScript | OutlineLanguage::Tsx => &["string", "template_string"],
        }
    }

    /// What its names write between steps.
    fn separator(self) -> &'static str {
        match self {
            OutlineLanguage::Cpp => "::",
            OutlineLanguage::Python
            | OutlineLanguage::Java
            | OutlineLanguage::Kotlin
            | OutlineLanguage::TypeScript
            | OutlineLanguage::Tsx => ".",
        }
    }

    /// The outline of the file whose text is `src` and whose bytes hash to
    /// `whole`, as far as it parses through `parsing`: each item its walk
    /// declares, its tokens hashed by [`super::tokens`] with the language's
    /// comments and strings. A file its grammar gives no tree of has no items.
    pub(super) fn outline(self, src: &str, whole: ShortHash, parsing: &Parsing) -> NamedFile {
        let found = parsing.outline(self, src).map_or_else(Vec::new, |tree| {
            let root = tree.root_node();
            let declared = match self {
                OutlineLanguage::Python => python::declared(src, root),
                OutlineLanguage::Java => java::declared(src, root),
                OutlineLanguage::Kotlin => kotlin::declared(src, root),
                OutlineLanguage::Cpp => cpp::declared(src, root),
                OutlineLanguage::TypeScript | OutlineLanguage::Tsx => {
                    typescript::declared(src, root)
                }
            };
            (declared.into_iter())
                .map(|each| Found {
                    naming: Naming {
                        steps: each.steps.into_iter().map(String::into_boxed_str).collect(),
                        line: line(each.at.start_position().row),
                        declares: None,
                    },
                    tokens: tokens(src, each.node, self.comments(), self.strings()),
                })
                .collect()
        });
        NamedFile::of(found, self.separator(), whole)
    }
}

/// One item a language's walk found: its steps from the file's top, the
/// node of its name, and the node its text is.
struct Declared<'t> {
    steps: Vec<String>,
    at: Node<'t>,
    node: Node<'t>,
}

impl<'t> Declared<'t> {
    /// The item named `name`, written at the node `at`, under `steps`,
    /// whose text is `node`'s.
    fn new(steps: &[String], name: &str, at: Node<'t>, node: Node<'t>) -> Declared<'t> {
        let mut steps = steps.to_vec();
        steps.push(name.to_owned());
        Declared { steps, at, node }
    }
}

/// The text and node of `node`'s child of the field `field`, if it has one.
fn field_name<'s, 't>(src: &'s str, node: Node<'t>, field: &str) -> Option<(&'s str, Node<'t>)> {
    let name = node.child_by_field_name(field)?;
    Some((text(src, name), name))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use fair_base::{Cell, RepoPath};

    use crate::reader::{ItemName, testing};

    fn cell(text: &str) -> Cell {
        text.parse().unwrap()
    }

    /// The line each of `cells` names in the file `at`, `None` for one that names nothing.
    fn lines(at: &RepoPath, src: &str, cells: &[&str]) -> Vec<Option<u32>> {
        let code = testing::reading(BTreeMap::from([(at.clone(), src.to_owned())]));
        let file = code.read(at).unwrap().unwrap();
        let line = |text: &&str| {
            file.find(&cell(text))
                .and_then(|item| item.line())
                .map(u32::from)
        };
        cells.iter().map(line).collect()
    }

    #[test]
    fn python_items_are_found_by_name_and_by_last_steps() {
        let src = "import os\n\nLIMIT = 3\n\n@track\ndef plan(x):\n    pass\n\nclass Job:\n    LAYOUT = 1\n\n    def run(self):\n        pass\n";
        let at = fair_base::fixed!(RepoPath, "app/jobs.py");
        let cells = [
            "LIMIT",
            "plan",
            "Job",
            "Job.LAYOUT",
            "Job.run",
            "run",
            "Job.gone",
        ];
        let found = lines(&at, src, &cells);
        let want = [
            Some(3),
            Some(6),
            Some(9),
            Some(10),
            Some(12),
            Some(12),
            None,
        ];
        assert_eq!(found, want);
    }

    #[test]
    fn java_items_are_found_by_name_and_by_last_steps() {
        let src = "package demo;\n\npublic class Job {\n    static final int MAX = 3;\n\n    public void run() {}\n\n    enum State { QUEUED, DONE }\n}\n";
        let at = fair_base::fixed!(RepoPath, "app/Job.java");
        let cells = [
            "Job",
            "Job.MAX",
            "Job.run",
            "run",
            "Job.State.DONE",
            "State.DONE",
            "Job.gone",
        ];
        let found = lines(&at, src, &cells);
        let want = [Some(3), Some(4), Some(6), Some(6), Some(8), Some(8), None];
        assert_eq!(found, want);
    }

    #[test]
    fn kotlin_items_are_found_by_name_and_by_last_steps() {
        let src = "package demo\n\nclass Job {\n    fun run() {}\n\n    companion object {\n        const val MAX = 3\n    }\n}\n\nfun plan() {}\n";
        let at = fair_base::fixed!(RepoPath, "app/Job.kt");
        let cells = [
            "Job", "Job.run", "run", "Job.MAX", "MAX", "plan", "Job.gone",
        ];
        let found = lines(&at, src, &cells);
        let want = [Some(3), Some(4), Some(4), Some(7), Some(7), Some(11), None];
        assert_eq!(found, want);
    }

    #[test]
    fn cpp_items_are_found_by_name_and_by_last_steps() {
        let src = "#define LIMIT 3\nnamespace ns {\nclass Handler {\n public:\n  void run();\n};\n\nvoid Handler::run() {}\n}\n";
        let at = fair_base::fixed!(RepoPath, "app/handler.cpp");
        let cells = [
            "LIMIT",
            "ns::Handler",
            "ns::Handler::run",
            "Handler::run",
            "run",
            "ns::gone",
        ];
        let found = lines(&at, src, &cells);
        let want = [Some(1), Some(3), Some(5), Some(5), Some(5), None];
        assert_eq!(found, want);
    }

    #[test]
    fn typescript_items_are_found_by_name_and_by_last_steps() {
        let src = "export const LIMIT = 3;\n\nexport class Job {\n  run(): void {}\n}\n\nexport enum State {\n  Queued,\n  Done = 2,\n}\n";
        let at = fair_base::fixed!(RepoPath, "app/jobs.ts");
        let cells = [
            "LIMIT",
            "Job",
            "Job.run",
            "run",
            "State.Done",
            "Done",
            "Job.gone",
        ];
        let found = lines(&at, src, &cells);
        let want = [Some(1), Some(3), Some(4), Some(4), Some(9), Some(9), None];
        assert_eq!(found, want);

        let tsx = "export function View() {\n  return <div />;\n}\n";
        let at = fair_base::fixed!(RepoPath, "app/view.tsx");
        assert_eq!(lines(&at, tsx, &["View"]), [Some(1)]);
    }

    #[test]
    fn a_plain_typescript_namespace_is_a_step_of_its_items() {
        let src = "namespace N {\n  const X = 1;\n}\n";
        let at = fair_base::fixed!(RepoPath, "app/n.ts");
        assert_eq!(lines(&at, src, &["N.X"]), [Some(2)]);
    }

    #[test]
    fn python_items_under_a_top_level_block_are_the_modules() {
        let src = "for x in y:\n    def a():\n        pass\nwhile x:\n    B = 1\nmatch x:\n    case 1:\n        def c():\n            pass\ntry:\n    pass\nexcept* E:\n    def d():\n        pass\n";
        let at = fair_base::fixed!(RepoPath, "app/blocks.py");
        let found = lines(&at, src, &["a", "B", "c", "d"]);
        assert_eq!(found, [Some(2), Some(5), Some(8), Some(13)]);
    }

    #[test]
    fn a_comment_or_a_reformat_leaves_an_items_hash_and_a_change_moves_it() {
        let hash = |src: &str| {
            let at = fair_base::fixed!(RepoPath, "app/jobs.py");
            let code = testing::reading(BTreeMap::from([(at.clone(), src.to_owned())]));
            code.read(&at)
                .unwrap()
                .unwrap()
                .find(&cell("run"))
                .unwrap()
                .hash()
        };
        let before = hash("def run(x):\n    return x + 1\n");
        assert_eq!(
            before,
            hash("# runs\ndef run(x):  # inline\n    return x   +   1\n")
        );
        assert_ne!(before, hash("def run(x):\n    return x + 2\n"));
    }

    #[test]
    fn items_of_one_name_share_a_hash_that_a_change_to_any_moves() {
        let hash = |body: &str| {
            let src = format!("class H {{ void run(); }};\nvoid H::run() {{ {body}(); }}\n");
            let at = fair_base::fixed!(RepoPath, "app/h.cpp");
            let code = testing::reading(BTreeMap::from([(at.clone(), src)]));
            code.read(&at)
                .unwrap()
                .unwrap()
                .find(&cell("H::run"))
                .unwrap()
                .hash()
        };
        assert_ne!(hash("a"), hash("b"));
    }

    #[test]
    fn a_rust_item_is_on_the_line_of_its_own_first_token() {
        let src = "fn a() {}\n\n/// b\nfn b() {}\n";
        let at = fair_base::fixed!(RepoPath, "app/lib.rs");
        assert_eq!(lines(&at, src, &["a", "b"]), [Some(1), Some(4)]);
    }

    #[test]
    fn a_step_that_holds_the_separator_is_one_step_a_cell_never_splits() {
        let src = "class Job {\n  \"a.b\"() {}\n  b() {}\n}\n";
        let at = fair_base::fixed!(RepoPath, "app/jobs.ts");
        let found = lines(&at, src, &["b", "Job.b", "Job.a.b"]);
        assert_eq!(found, [Some(3), Some(3), None]);

        // An item a cell finds is found again by the name the file gave it, even where a step holds the separator.
        let code = testing::reading(BTreeMap::from([(at.clone(), src.to_owned())]));
        let file = code.read(&at).unwrap().unwrap();
        let quoted = file.find(&cell("Job")).unwrap();
        let again = |name: &ItemName| file.item(name).and_then(|item| item.line()).map(u32::from);
        assert_eq!(again(&quoted.name()), Some(1));
        let inner = file.find(&cell("b")).unwrap();
        assert_eq!(again(&inner.name()), Some(3));
        // The quoted member no cell finds is found by the name it was given.
        assert_eq!(again(&ItemName::from_key("Job.a.b")), Some(2));
        assert_eq!(
            file.item(&inner.name())
                .map(|item| item.facts().to_string()),
            Some("item Job.b at line 3".to_owned())
        );

        // A string module name is one step too: `a` alone names nothing under it.
        let src = "declare module \"a.b\" {\n  const LIMIT: number;\n}\n";
        let at = fair_base::fixed!(RepoPath, "app/types.ts");
        assert_eq!(lines(&at, src, &["LIMIT", "a.LIMIT"]), [Some(2), None]);
    }

    #[test]
    fn a_typedef_names_the_anonymous_type_it_gives_one() {
        let src = "typedef struct {\n  int limit;\n} Job;\n\ntypedef enum { Idle, Busy } Mode;\n";
        let at = fair_base::fixed!(RepoPath, "app/api.h");
        let cells = ["Job", "Job::limit", "Job::gone", "Mode", "Mode::Busy"];
        let found = lines(&at, src, &cells);
        assert_eq!(found, [Some(3), Some(2), None, Some(5), Some(5)]);
    }
}
