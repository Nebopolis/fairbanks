//! A SCIP index's references, joined to a code root's items. The `scip`
//! crate decodes the index; this places its occurrences by the line starts
//! of each file and the bytes SCIP counts.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use fair_base::{CrateName, RepoPath};
use fair_form::{Format, Raw};
use protobuf::{Enum as _, Message as _};
use scip::types::descriptor::Suffix;
use scip::types::{Document, Index, SymbolRole};

use super::CodeItem;
use super::index::{FoundEdge, RootItems, TargetId};
use super::join::{Place, RootPlaces, holder, key_of};
use crate::{CodeError, ItemKind};

/// One occurrence of a symbol, as far as the index needs it.
struct Occurrence<'b> {
    line: usize,
    column: usize,
    /// It ends on a later line, as only a whole file's module does.
    many_lines: bool,
    symbol: &'b str,
    definition: bool,
    /// The symbol is a name local to a body.
    local: bool,
}

impl<'b> Occurrence<'b> {
    fn of(found: &'b scip::types::Occurrence) -> Occurrence<'b> {
        let at = |i: usize| (found.range.get(i)).map_or(0, |n| usize::try_from(*n).unwrap_or(0));
        Occurrence {
            line: at(0),
            column: at(1),
            many_lines: found.range.len() == 4 && at(2) > at(0),
            symbol: &found.symbol,
            definition: found.symbol_roles & SymbolRole::Definition as i32 != 0,
            local: scip::symbol::is_local_symbol(&found.symbol),
        }
    }
}

/// A SCIP index a language server wrote for one tree, decoded once: each document by its repository path, and the packages it defines something of, which are the project's own. Every code root of that tree joins its references from it.
pub struct Scip {
    documents: BTreeMap<RepoPath, Document>,
    packages: BTreeSet<CrateName>,
}

/// An index read from its protobuf bytes.
impl Format for Scip {
    type Fault = CodeError;

    fn read(raw: Raw<'_>) -> Result<Scip, CodeError> {
        Scip::decode(raw.bytes())
    }
}

impl Scip {
    /// The index the bytes `scip` hold, a document whose path is no repository path left out.
    fn decode(scip: &[u8]) -> Result<Scip, CodeError> {
        let index = Index::parse_from_bytes(scip).map_err(CodeError::scip)?;
        let mut packages = BTreeSet::new();
        let mut documents = BTreeMap::new();
        for document in index.documents {
            let defines = (document.occurrences.iter())
                .map(Occurrence::of)
                .filter(|found| found.definition && !found.local);
            packages.extend(defines.filter_map(|found| package(found.symbol)));
            if let Ok(path) = document.relative_path.parse::<RepoPath>() {
                documents.insert(path, document);
            }
        }
        Ok(Scip {
            documents,
            packages,
        })
    }

    /// The occurrences of the document of `path`, none where the index has no document of it.
    fn occurrences(&self, path: &RepoPath) -> Vec<Occurrence<'_>> {
        (self.documents.get(path)).map_or_else(Vec::new, |document| {
            document.occurrences.iter().map(Occurrence::of).collect()
        })
    }
}

/// A global symbol's package.
fn package(symbol: &str) -> Option<CrateName> {
    let parsed = scip::symbol::parse_symbol(symbol).ok()?;
    parsed.package.as_ref()?.name.parse().ok()
}

/// The module a symbol names, when its last descriptor is a namespace.
fn module(symbol: &str) -> Option<String> {
    let mut parsed = scip::symbol::parse_symbol(symbol).ok()?;
    let last = parsed.descriptors.pop()?;
    (last.suffix.value() == Suffix::Namespace.value()).then_some(last.name)
}

/// The byte an occurrence starts at in the file of `place`, with the items
/// around it, outermost first. The range counts bytes, as rust-analyzer
/// writes it.
fn locate<'i>(place: &Place<'i>, found: &Occurrence<'_>) -> Option<(usize, Vec<&'i CodeItem>)> {
    let at = place.byte(found.line, found.column)?;
    Some((at, place.chain(at)))
}

/// A definition's item.
struct Definition<'a> {
    file: &'a RepoPath,
    key: TargetId,
    /// The item is test code.
    test: bool,
    /// The span of the item around it, empty at a file's top level.
    parent: Range<usize>,
    depth: usize,
}

/// The definitions a reference at `at` in `file` means, as a symbol can have
/// several: test crates share a package's symbols, and so do items of two
/// bodies in a file. In its own file, the deepest whose parent holds it wins,
/// or else the shallowest. In another file, one that is no test code wins.
fn nearest<'s, 'a>(
    sites: &'s [Definition<'a>],
    file: &RepoPath,
    at: usize,
) -> Vec<&'s Definition<'a>> {
    let own: Vec<&Definition<'a>> = sites.iter().filter(|s| s.file == file).collect();
    if own.is_empty() {
        let found: Vec<&Definition<'a>> = sites.iter().filter(|s| !s.test).collect();
        return if found.is_empty() {
            sites.iter().collect()
        } else {
            found
        };
    }
    let (holding, others): (Vec<_>, Vec<_>) = own.into_iter().partition(|s| s.parent.contains(&at));
    let (pool, depth) = if holding.is_empty() {
        let least = others.iter().map(|s| s.depth).min();
        (others, least)
    } else {
        let deepest = holding.iter().map(|s| s.depth).max();
        (holding, deepest)
    };
    pool.into_iter()
        .filter(|s| Some(s.depth) == depth)
        .collect()
}

/// Where each symbol of the index is defined.
#[derive(Default)]
struct Definitions<'a> {
    sites: BTreeMap<&'a str, Vec<Definition<'a>>>,
    /// The `mod name;` item that names each module, which is defined outside
    /// any item, by a range over its whole file.
    module_lines: BTreeMap<&'a str, TargetId>,
}

impl<'a> Definitions<'a> {
    fn read(
        documents: &'a [(&'a RepoPath, Vec<Occurrence<'a>>)],
        places: &RootPlaces<'_>,
        items: &RootItems,
    ) -> Self {
        let mut defined = Self::default();
        for (path, occurrences) in documents {
            let place = places.get(path);
            for found in occurrences.iter().filter(|o| !o.local) {
                let located = place.and_then(|p| locate(p, found));
                let (_, chain) = located.unwrap_or_default();
                let key = key_of(items, path, &chain);
                if found.definition {
                    if let Some((key, depth)) = key.filter(|_| !found.many_lines) {
                        let parent = depth.checked_sub(1).map(|up| chain[up].span());
                        let site = Definition {
                            file: path,
                            key,
                            test: chain[depth].test(),
                            parent: parent.unwrap_or_default(),
                            depth,
                        };
                        defined.sites.entry(found.symbol).or_default().push(site);
                    }
                } else if let Some((key, depth)) = key {
                    let item = chain[depth];
                    let names =
                        module(found.symbol).is_some_and(|name| item.name_str() == Some(&name));
                    if item.kind() == ItemKind::MODULE && names {
                        defined.module_lines.insert(found.symbol, key);
                    }
                }
            }
        }
        defined
    }
}

/// The edges `scip`, written for the tree the root is in, gives between the
/// items of the root's files, placed by `places`. Only the documents of the
/// root's files are read. A reference joins to the innermost named item
/// whose span holds it, a variant's to its enum, as the reader's are. Its
/// symbol's definition joins the same way, so a field's use reaches its
/// struct.
pub(crate) fn edges(scip: &Scip, places: &RootPlaces<'_>, items: &RootItems) -> Vec<FoundEdge> {
    let documents: Vec<(&RepoPath, Vec<Occurrence<'_>>)> = (places.paths())
        .map(|path| (path, scip.occurrences(path)))
        .collect();
    let defined = Definitions::read(&documents, places, items);
    let mut edges = Vec::new();
    for (path, occurrences) in &documents {
        let place = places.get(path);
        for found in occurrences.iter().filter(|o| !o.definition && !o.local) {
            let located = place.and_then(|p| locate(p, found));
            let (at, chain) = located.unwrap_or_default();
            let Some(from) = holder(items, path, &chain) else {
                continue;
            };
            let targets: Vec<TargetId> = match defined.sites.get(found.symbol) {
                Some(sites) => nearest(sites, path, at)
                    .into_iter()
                    .map(|s| s.key)
                    .collect(),
                None => (defined.module_lines.get(found.symbol).copied())
                    .into_iter()
                    .collect(),
            };
            if targets.is_empty() {
                let external = package(found.symbol).filter(|p| !scip.packages.contains(p));
                edges.extend(external.map(|name| FoundEdge::scip(from, Err(name))));
                continue;
            }
            edges.extend(targets.into_iter().map(|to| FoundEdge::scip(from, Ok(to))));
        }
    }
    edges
}

#[cfg(test)]
mod tests {
    use scip::types::Occurrence as Found;

    use super::*;
    use crate::reader::index::EdgeSource;
    use crate::reader::{EdgeKind, EdgeTarget, testing};
    use crate::{CodeFiles, CodeIndex, CodeLanguage, ItemKey, Outside};

    /// One occurrence, a definition or not.
    fn occurrence(range: &[i32], symbol: &str, definition: bool) -> Found {
        Found {
            range: range.to_vec(),
            symbol: symbol.to_owned(),
            symbol_roles: if definition {
                SymbolRole::Definition as i32
            } else {
                0
            },
            ..Found::default()
        }
    }

    /// A definition at a line and column.
    fn def(line: i32, column: i32, symbol: &str) -> Found {
        occurrence(&[line, column, column + 1], symbol, true)
    }

    /// A reference at a line and column.
    fn at(line: i32, column: i32, symbol: &str) -> Found {
        occurrence(&[line, column, column + 1], symbol, false)
    }

    fn scip(documents: &[(&str, Vec<Found>)]) -> Vec<u8> {
        let documents = (documents.iter()).map(|(path, occurrences)| Document {
            relative_path: (*path).to_owned(),
            occurrences: occurrences.clone(),
            ..Document::default()
        });
        let index = Index {
            documents: documents.collect(),
            ..Index::default()
        };
        index.write_to_bytes().unwrap()
    }

    fn key(path: &str, symbol: &str) -> ItemKey {
        ItemKey::new(path.parse::<RepoPath>().unwrap(), symbol.parse().unwrap())
    }

    /// The files `files` lists, as a revision holds them.
    fn tree(files: &[(&str, &str)]) -> BTreeMap<RepoPath, String> {
        (files.iter())
            .map(|(path, text)| (path.parse::<RepoPath>().unwrap(), (*text).to_owned()))
            .collect()
    }

    /// The index of every file of the revision `code` reads, with the SCIP
    /// `documents` added.
    fn indexed(code: &CodeFiles, documents: &[(&str, Vec<Found>)]) -> CodeIndex {
        let root = code.files().paths(&fair_base::RepoDir::TOP).unwrap();
        let index = CodeLanguage::RUST.index(code, &root).unwrap();
        let scip = Scip::decode(&scip(documents)).unwrap();
        index.joined(Outside::Scip(&scip))
    }

    /// Each edge out of an item that SCIP backs.
    fn from_scip(index: &CodeIndex, from: &ItemKey) -> Vec<EdgeTarget> {
        (index.edges_from(from))
            .filter(|e| e.sources.contains(EdgeSource::Scip))
            .map(|e| e.to.clone())
            .collect()
    }

    const P: &str = "rust-analyzer cargo app 0.1.0 ";

    fn sym(descriptor: &str) -> String {
        format!("{P}{descriptor}")
    }

    /// An occurrence joins to the innermost item, a field to its struct, and a
    /// symbol nobody defines to its package.
    #[test]
    fn references_join_to_items_and_external_packages() {
        let files = [(
            "src/lib.rs",
            "pub struct Spec {\n    pub n: u32,\n}\nimpl Spec {\n    pub fn get(&self) -> u32 {\n        self.n.count_ones()\n    }\n}\n",
        )];
        let field = sym("Spec#n.");
        let bits = "rust-analyzer cargo some-core 1.0 u32#count_ones().";
        let code = testing::reading(tree(&files));
        let index = indexed(
            &code,
            &[(
                "src/lib.rs",
                vec![
                    def(0, 11, &sym("Spec#")),
                    def(1, 8, &field),
                    def(4, 11, &sym("impl#[Spec]get().")),
                    at(5, 13, &field),
                    at(5, 15, bits),
                    at(5, 9, "local 0"),
                ],
            )],
        );
        let external: CrateName = "some-core".parse().unwrap();
        assert_eq!(
            from_scip(&index, &key("src/lib.rs", "Spec::get")),
            [
                EdgeTarget::Item(key("src/lib.rs", "Spec")),
                EdgeTarget::External(external)
            ]
        );
    }

    /// Test crates and a file's bodies share symbols, so a reference takes the
    /// definition nearest it, and an edge both readings find has both sources.
    #[test]
    fn a_shared_symbol_resolves_to_the_nearest_definition() {
        let files = [
            (
                "src/lib.rs",
                "pub fn helper() {}\npub fn caller() {\n    helper();\n}\n",
            ),
            ("tests/a.rs", "fn press() {}\nfn t() {\n    press();\n}\n"),
            ("tests/b.rs", "fn press() {}\nfn u() {\n    press();\n}\n"),
            (
                "tests/c.rs",
                "fn a() {\n    const W: u8 = 1;\n    let _ = W;\n}\nfn b() {\n    const W: u8 = 2;\n    let _ = W;\n}\nconst T: u8 = 0;\nfn c() {\n    const T: u8 = 1;\n}\nfn d() {\n    let _ = T;\n}\n",
            ),
        ];
        let (press, w, t, helper) = (sym("press()."), sym("W."), sym("T."), sym("helper()."));
        let code = testing::reading(tree(&files));
        let index = indexed(
            &code,
            &[
                ("src/lib.rs", vec![def(0, 7, &helper), at(2, 4, &helper)]),
                ("tests/a.rs", vec![def(0, 3, &press), at(2, 4, &press)]),
                ("tests/b.rs", vec![def(0, 3, &press), at(2, 4, &press)]),
                (
                    "tests/c.rs",
                    vec![
                        def(1, 10, &w),
                        at(2, 12, &w),
                        def(5, 10, &w),
                        at(6, 12, &w),
                        def(8, 6, &t),
                        def(10, 10, &t),
                        at(13, 12, &t),
                    ],
                ),
            ],
        );
        let item = |path, symbol| EdgeTarget::Item(key(path, symbol));
        let from = |path, symbol| from_scip(&index, &key(path, symbol));
        assert_eq!(from("tests/b.rs", "u"), [item("tests/b.rs", "press")]);
        assert_eq!(from("tests/c.rs", "b"), [item("tests/c.rs", "b::W")]);
        assert_eq!(from("tests/c.rs", "d"), [item("tests/c.rs", "T")]);
        let edge = index
            .edges_from(&key("src/lib.rs", "caller"))
            .next()
            .unwrap();
        assert_eq!(edge.sources.iter().count(), 2);
    }

    /// A whole file's module has no item of its own, so `mod name;` stands for it.
    #[test]
    fn a_files_module_is_the_item_that_names_it() {
        let files = [
            (
                "src/lib.rs",
                "pub mod sub;\npub fn f() {\n    sub::g();\n}\n",
            ),
            ("src/sub.rs", "pub fn g() {}\n"),
        ];
        let module = sym("sub/");
        let code = testing::reading(tree(&files));
        let index = indexed(
            &code,
            &[
                ("src/lib.rs", vec![at(0, 8, &module), at(2, 4, &module)]),
                ("src/sub.rs", vec![occurrence(&[0, 0, 1, 0], &module, true)]),
            ],
        );
        assert_eq!(
            from_scip(&index, &key("src/lib.rs", "f")),
            [EdgeTarget::Item(key("src/lib.rs", "sub"))]
        );
    }

    /// A call through a trait reaches its impls by the trait member's edges in.
    #[test]
    fn an_impl_member_implements_the_trait_member_of_its_name() {
        let files = [(
            "src/lib.rs",
            "pub trait Greet {\n    fn hi(&self);\n}\npub struct A;\nimpl Greet for A {\n    fn hi(&self) {}\n}\npub fn call(g: &dyn Greet) {\n    g.hi();\n}\n",
        )];
        let hi = sym("Greet#hi().");
        let code = testing::reading(tree(&files));
        let index = indexed(
            &code,
            &[("src/lib.rs", vec![def(1, 7, &hi), at(8, 6, &hi)])],
        );
        let member = key("src/lib.rs", "Greet::hi");
        assert_eq!(
            from_scip(&index, &key("src/lib.rs", "call")),
            [EdgeTarget::Item(member.clone())]
        );
        let impls: Vec<&ItemKey> = (index.edges_to(&member))
            .filter(|e| e.kind == EdgeKind::Implements)
            .map(|e| e.from)
            .collect();
        assert_eq!(impls, [&key("src/lib.rs", "<A as Greet>::hi")]);
    }

    #[test]
    fn bytes_that_do_not_read_are_an_error() {
        let cut = [0x12, 0x7f, 0x00];
        assert!(matches!(
            Scip::decode(&cut),
            Err(CodeError(crate::error::CodeFault::Scip(_)))
        ));
    }
}
