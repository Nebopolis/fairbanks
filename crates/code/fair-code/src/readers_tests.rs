//! The code readers, reached through the reading of a revision's files and
//! the language that owns each: what an item a row names states, its
//! fingerprint and symbol, which items a file lists, and a code root's index.

#![allow(clippy::unwrap_used, reason = "test helpers fail loudly")]

use std::collections::BTreeMap;

use crate::reader::testing;
use crate::{
    CodeFiles, CodeItem, CodeItems, CodeLanguage, CommentKind, CommentScope, Export, InPackage,
    ItemKey, Named, ReadFile, SourceSlice,
};
use fair_base::{Cell, Files, RepoDir, RepoPath, ShortHash, Sink, Unreadable};

fn path(text: &str) -> RepoPath {
    text.parse::<RepoPath>().unwrap()
}

fn cell(text: &str) -> Cell {
    text.parse::<Cell>().unwrap()
}

/// The reading of the revision that holds the files `files` lists.
fn reading(files: &[(&str, &str)]) -> CodeFiles {
    let tree: BTreeMap<RepoPath, String> = (files.iter())
        .map(|(at, text)| (path(at), (*text).to_owned()))
        .collect();
    testing::reading(tree)
}

fn uses_foundation(src: &str, library: &str) -> CodeFiles {
    read(
        &[
            (
                "Cargo.toml",
                "[package]\nname='client'\nversion='1.0.0'\n[dependencies]\nfair-base={path='dep'}",
            ),
            (
                "dep/Cargo.toml",
                &format!("[package]\nname='{library}'\nversion='1.0.0'"),
            ),
            ("src/lib.rs", src),
        ],
        "src/lib.rs",
    )
}

fn owner(name: &str) -> ItemKey {
    ItemKey::new(path("src/lib.rs"), name.parse().unwrap())
}

#[test]
fn is_derived_constants_and_equality_require_a_known_library() {
    // Compile and read the same declaration so the real derive checks the contract.
    macro_rules! example {
        ($($item:item)*) => {
            mod sample { $($item)* }
            const SOURCE: &str = stringify!($($item)*);
        };
    }
    example! {
        #[derive(PartialEq, Eq, fair_base::Is)]
        #[is(on = Mode)]
        enum Kind {
            #[is(built)]
            On,
            #[is(built = "pub (crate)")]
            StandBy,
        }
        pub(crate) struct Mode(Kind);
    }
    assert!(sample::Mode::ON != sample::Mode::STAND_BY);
    let src = SOURCE;
    let key = owner("Mode");
    for code in [source("src/lib.rs", src), uses_foundation(src, "other")] {
        assert!(code.self_constants(&key).next().is_none());
        assert!(code.generated_traits(&key).next().is_none());
    }
    let code = uses_foundation(src, "fair-base");
    assert!(code.generated_traits(&key).eq(["PartialEq", "Eq"]));
    let values: Vec<_> = code
        .self_constants(&key)
        .map(|(name, reach)| (name.to_string(), *reach))
        .collect();
    assert_eq!(
        values,
        [
            ("ON".to_owned(), crate::Visibility::Public),
            ("STAND_BY".to_owned(), crate::Visibility::Crate),
        ]
    );
}

#[test]
fn self_constants_exclude_conditional_declarations() {
    let code = source(
        "src/lib.rs",
        r"
        pub struct Mode(bool);
        impl Mode { #![cfg(any())] pub const ON: Self = Self(true); }
        impl Mode { #[cfg(any())] pub const DIM: Self = Self(true); }
        #[cfg_attr(all(), cfg(any()))]
        impl Mode { pub const OFF: Self = Self(false); }
    ",
    );
    assert!(code.self_constants(&owner("Mode")).next().is_none());
}

#[test]
fn a_shadowed_is_supplies_neither_constants_nor_equality() {
    let source = r"
        use fair_base::Is;
        #[derive(fair_base::Is)]
        #[is(on = Mode)]
        enum Kind { #[is(built)] On }
        pub struct Mode(Kind);
        #[derive(Is)]
        #[is(on = Task)]
        enum State { #[is(built)] Stop }
        pub struct Task(State);
    ";
    for alias in ["fair_base", "r#fair_base"] {
        let code = uses_foundation(&format!("use other as {alias}; {source}"), "fair-base");
        for name in ["Mode", "Task"] {
            assert!(
                code.generated_traits(&owner(name)).next().is_none(),
                "{alias}"
            );
            assert!(
                code.self_constants(&owner(name)).next().is_none(),
                "{alias}"
            );
        }
    }
}

#[test]
fn a_shadowed_is_in_a_same_named_library_has_no_foundation_traits() {
    let code = read(
        &[
            (
                "Cargo.toml",
                "[package]\nname='client'\nversion='1.0.0'\n[dependencies]\n\
                 fair-base={package='other', path='dep'}",
            ),
            (
                "dep/Cargo.toml",
                "[package]\nname='other'\nversion='1.0.0'\n[lib]\nname='fair_base'",
            ),
            (
                "src/lib.rs",
                "#[derive(fair_base::Is)] #[is(on = Mode)]
                 enum Kind { #[is(built)] On }
                 pub struct Mode(Kind);",
            ),
        ],
        "src/lib.rs",
    );
    assert!(code.generated_traits(&owner("Mode")).next().is_none());
    assert!(code.self_constants(&owner("Mode")).next().is_none());
}

#[test]
fn only_a_plain_owner_sealed_without_no_eq_gets_equality() {
    let code = uses_foundation(
        r"
        use fair_base::Is;
        #[derive(PartialEq, Eq, Is)]
        #[is(on = Mode)]
        enum Kind { Lit }
        #[derive(Debug)]
        pub struct Mode(Kind);
        #[derive(Is)]
        #[is(on = Task)]
        #[is(no_eq)]
        enum Action { #[is(built)] Stop }
        pub struct Task(Action);
        #[cfg(any())]
        #[derive(Is)]
        #[is(on = State)]
        enum Running { Idle }
        pub struct State(Running);
        #[derive(Is)]
        #[is(on = Other)]
        enum Label { Here }
        pub struct Other(bool);
        #[derive(Is)]
        #[is(on = Input)]
        enum Value<T> { Inner(T) }
        pub struct Input<T>(Value<T>);
        ",
        "fair-base",
    );
    assert!(
        code.generated_traits(&owner("Mode"))
            .eq(["PartialEq", "Eq"])
    );
    assert_eq!(code.self_constants(&owner("Task")).count(), 1);
    for name in ["Task", "State", "Other", "Input"] {
        assert!(
            code.generated_traits(&owner(name)).next().is_none(),
            "{name}"
        );
    }
}

#[test]
fn self_constants_from_the_declared_is_derive_are_only_built_units() {
    let code = uses_foundation(
        r#"
        use fair_base::{Is, Variants};
        #[derive(Is, Variants)]
        #[is(on = Phase, vis = "pub(crate)", has)]
        enum Kind {
            #[is(built)] InUse,
            #[is(built = "pub (crate)")] Closed,
            #[is(built)] Open(u8),
            #[is(built)] Empty {},
            Internal,
        }
        pub struct Phase(Kind);
        #[derive(other::Is)]
        #[is(on = Other)]
        enum Unrelated { #[is(built)] Unknown }
        pub struct Other(Unrelated);
    "#,
        "fair-base",
    );
    let constants = |name: &str| {
        code.self_constants(&owner(name))
            .map(|(name, reach)| (name.to_string(), *reach))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        constants("Phase"),
        [
            ("IN_USE".to_owned(), crate::Visibility::Public),
            ("CLOSED".to_owned(), crate::Visibility::Crate),
        ]
    );
    assert_eq!(constants("Other"), []);
    assert!(code.generated_traits(&owner("Other")).next().is_none());
    assert_eq!(constants("Kind"), []);
}

/// A revision a test writes byte by byte, whose files need not be text.
struct Bytes(BTreeMap<RepoPath, Vec<u8>>);

impl Files for Bytes {
    fn open(&self, at: &RepoPath, into: &mut Sink<'_>) -> Result<bool, Unreadable> {
        let Some(bytes) = self.0.get(at) else {
            return Ok(false);
        };
        into.take(bytes);
        Ok(true)
    }

    fn paths(&self, dir: &RepoDir) -> Result<Vec<RepoPath>, Unreadable> {
        Ok(dir.within(&self.0).map(|(at, _)| at.clone()).collect())
    }

    fn is_file(&self, at: &RepoPath) -> Result<bool, Unreadable> {
        Ok(self.0.contains_key(at))
    }

    fn is_dir(&self, dir: &RepoDir) -> Result<bool, Unreadable> {
        Ok(dir.within(&self.0).next().is_some())
    }
}

/// The reading of the file `at` among `files`, read.
fn read(files: &[(&str, &str)], at: &str) -> CodeFiles {
    let code = reading(files);
    code.read(&path(at)).unwrap().unwrap();
    code
}

/// The file `at` of `code`.
fn file<'c>(code: &'c CodeFiles, at: &str) -> &'c ReadFile {
    code.file(&path(at)).unwrap()
}

/// The source file `at` holding `src`.
fn source(at: &str, src: &str) -> CodeFiles {
    read(&[(at, src)], at)
}

/// The items of the source file `src/lib.rs` of `code`.
fn items(code: &CodeFiles) -> &CodeItems {
    file(code, "src/lib.rs").items().unwrap()
}

/// A source file whose bytes are not UTF-8 does not read, as its own fault;
/// a file of no format stays bytes, hashed as they are.
#[test]
fn only_a_file_of_no_format_reads_when_it_is_not_text() {
    let mut tree: BTreeMap<RepoPath, Vec<u8>> = BTreeMap::new();
    tree.insert(path("src/lib.rs"), b"fn a() {}\xff".to_vec());
    tree.insert(path("logo.bin"), vec![0xff, 0x01]);
    tree.insert(path("icon.bin"), vec![0xfe, 0x01]);
    let code = testing::reading(Bytes(tree));
    let failed = code.read(&path("src/lib.rs")).err().unwrap();
    assert_eq!(failed.file(), Some(&path("src/lib.rs")));
    let hash = |at: &str| code.read(&path(at)).unwrap().unwrap().hash();
    assert_eq!(hash("logo.bin"), ShortHash::of([0xff, 0x01]));
    assert_ne!(hash("logo.bin"), hash("icon.bin"));
}

/// What a formatting change, a comment, a local's name or a move must leave
/// alone, and what a signature or body change must move.
#[test]
fn an_items_fingerprint_moves_only_when_its_code_does() {
    let print = |src: &str, item: &str| {
        let code = read(&[("src/lib.rs", src)], "src/lib.rs");
        let found = file(&code, "src/lib.rs").find(&cell(item)).unwrap();
        found.code().unwrap().fingerprint()
    };
    let base = "fn other() {}\npub fn add(left: u8, right: u8) -> u8 {\n    let sum = crate::a::plus(left, right);\n    sum\n}\n";
    let was = print(base, "add");
    for same in [
        // A formatting change and a comment edit.
        "pub fn add(left: u8, right: u8)\n    -> u8 {\n    // Adds them.\n    let sum = crate::a::plus(left,right); sum\n}\n",
        // A local's rename, and a parameter's in both places.
        "pub fn add(a: u8, b: u8) -> u8 {\n    let total = crate::a::plus(a, b);\n    total\n}\n",
        // A move to another file, whose paths and neighbours differ.
        "use std::fmt;\nfn neighbour() -> u8 { 3 }\n/// Docs.\n#[inline]\npub fn add(left: u8, right: u8) -> u8 {\n    let sum = super::b::plus(left, right);\n    sum\n}\n",
    ] {
        assert_eq!(print(same, "add"), was, "{same}");
    }
    let signature = print(
        "pub fn add(left: u8, right: u16) -> u8 {\n    let sum = crate::a::plus(left, right);\n    sum\n}\n",
        "add",
    );
    assert_ne!(signature.shape, was.shape);
    assert_eq!(signature.body, was.body);
    let body = print(
        "pub fn add(left: u8, right: u8) -> u8 {\n    let sum = crate::a::minus(left, right);\n    sum\n}\n",
        "add",
    );
    assert_eq!(body.shape, was.shape);
    assert_ne!(body.body, was.body);
    // A recursive call blanks the item's own name.
    let own = |name: &str| print(&format!("fn {name}(n: u8) {{ {name}(n) }}\n"), name).body;
    assert_eq!(own("one"), own("two"));
    // A type's fields are its shape, and a const's value its body.
    assert_ne!(
        print("struct Door { a: u8 }\n", "Door").shape,
        print("struct Door { b: u8 }\n", "Door").shape
    );
    assert_ne!(
        print("const N: u8 = 1;\n", "N").body,
        print("const N: u8 = 2;\n", "N").body
    );
}

/// An item's definition path reads back to the same item, in a nested module, a `mod.rs`
/// module, an inline module and the crate root, and a path no file holds finds nothing.
#[test]
fn an_items_definition_path_finds_it_again() {
    let code = reading(&[
        ("pkg/Cargo.toml", "[package]\nname='pkg'\nversion='1.0.0'\n"),
        ("pkg/src/lib.rs", "mod ties;\nmod gate;\npub fn top() {}\n"),
        ("pkg/src/ties.rs", "pub mod stamp;\n"),
        (
            "pkg/src/ties/stamp.rs",
            "pub struct Stamp;\nimpl Stamp {\n    pub fn lags(&self) -> bool { false }\n}\nmod inner {\n    pub fn deep() {}\n}\n",
        ),
        ("pkg/src/gate/mod.rs", "pub fn open() {}\n"),
    ]);
    let package = RepoDir::named("pkg").unwrap();
    for (file, item, written) in [
        (
            "pkg/src/ties/stamp.rs",
            "Stamp::lags",
            "ties::stamp::Stamp::lags",
        ),
        ("pkg/src/ties/stamp.rs", "Stamp", "ties::stamp::Stamp"),
        (
            "pkg/src/ties/stamp.rs",
            "inner::deep",
            "ties::stamp::inner::deep",
        ),
        ("pkg/src/gate/mod.rs", "open", "gate::open"),
        ("pkg/src/lib.rs", "top", "top"),
    ] {
        let read = code.read(&path(file)).unwrap().unwrap();
        let found = read.find(&cell(item)).unwrap();
        let (dir, rust_path) = found.rust_path().unwrap();
        assert_eq!((dir, rust_path.as_str()), (&package, written));
        let again = code.item_at(&package, written).unwrap().unwrap();
        assert_eq!(again.key(), found.key(), "{written}");
        assert_eq!(again.hash(), found.hash(), "{written}");
    }
    for absent in [
        "ties::stamp::Gone",
        "ties::gone::Stamp",
        "gate::Stamp::lags",
    ] {
        assert!(
            code.item_at(&package, absent).unwrap().is_none(),
            "{absent}"
        );
    }
}

#[test]
fn item_at_root_resolves_declared_submodules_without_leaking_peer_targets() {
    let code = reading(&[
        ("pkg/Cargo.toml", "[package]\nname = \"pkg\"\n"),
        ("pkg/src/lib.rs", "pub fn lib_only() {}\n"),
        ("pkg/src/main.rs", "mod helper;\nfn entry() {}\n"),
        ("pkg/src/helper.rs", "pub fn help() {}\n"),
        (
            "pkg/tests/alpha.rs",
            "mod beta {\n    #[test]\n    fn check() { let _ = 1; }\n}\n",
        ),
        (
            "pkg/tests/beta.rs",
            "#[test]\nfn check() { let _ = 2; }\n#[test]\nfn beta_only() {}\n",
        ),
        (
            "pkg/tests/behavior.rs",
            "mod common;\n#[test]\nfn top() {}\n",
        ),
        ("pkg/tests/common.rs", "#[test]\nfn shared() {}\n"),
        (
            "pkg/tests/suite/main.rs",
            "mod cases;\n#[test]\nfn root_case() {}\n",
        ),
        ("pkg/tests/suite/cases.rs", "#[test]\nfn nested_case() {}\n"),
    ]);
    let package = RepoDir::named("pkg").unwrap();

    // `src/lib.rs` does not declare `mod helper;`, so it must not resolve `src/helper.rs`.
    assert!(
        code.item_at_root(&package, &path("src/lib.rs"), "helper::help")
            .unwrap()
            .is_none()
    );
    let main_helper = code
        .item_at_root(&package, &path("src/main.rs"), "helper::help")
        .unwrap()
        .unwrap();
    assert_eq!(main_helper.code().unwrap().written(), "pub fn help() {}");

    // Inline `mod beta` in `tests/alpha.rs` resolves inside `tests/alpha.rs`, not peer `tests/beta.rs`.
    let alpha_beta = code
        .item_at_root(&package, &path("tests/alpha.rs"), "beta::check")
        .unwrap()
        .unwrap();
    assert!(alpha_beta.code().unwrap().written().contains("let _ = 1"));
    assert!(
        code.item_at_root(&package, &path("tests/alpha.rs"), "beta::beta_only")
            .unwrap()
            .is_none()
    );

    // Single-file integration test resolves declared submodules beside tests/behavior.rs.
    let shared = code
        .item_at_root(&package, &path("tests/behavior.rs"), "common::shared")
        .unwrap()
        .unwrap();
    assert!(shared.code().unwrap().written().contains("fn shared()"));

    // Directory integration test resolves declared submodules inside tests/suite/.
    let nested = code
        .item_at_root(&package, &path("tests/suite/main.rs"), "cases::nested_case")
        .unwrap()
        .unwrap();
    assert!(
        nested
            .code()
            .unwrap()
            .written()
            .contains("fn nested_case()")
    );
}

/// Each kind of item has a symbol that names it alone, and a row written as
/// code names it through a type finds the impl's member, not the trait's.
#[test]
fn a_symbol_names_one_item_of_each_kind() {
    let src = "pub trait Store { fn read(&self) -> u8; }\npub struct Disk;\n\
               impl Store for Disk { fn read(&self) -> u8 { 0 } }\n\
               pub struct Opened<'b, P>(&'b P);\nimpl<'b> Opened<'b, u8> { pub fn params(&self) {} }\n\
               impl<'b> Opened<'b, u16> { pub(crate) fn params(&self) {} }\n\
               impl<'b, P> Opened<'b, P> { fn new() {} }\n\
               kinds! { Parse(ParseCode) = \"parse\" }\nmod inner { pub fn deep() {} }\n";
    let code = read(&[("src/lib.rs", src)], "src/lib.rs");
    let file = file(&code, "src/lib.rs");
    let found = |text: &str| file.find(&cell(text)).map(|item| item.name().to_string());
    assert_eq!(found("Disk::read"), found("<Disk as Store>::read"));
    assert_eq!(found("Store::read").as_deref(), Some("Store::read"));
    assert_eq!(
        found("Opened<u16>::params").as_deref(),
        Some("Opened<u16>::params")
    );
    assert_eq!(found("Opened::new").as_deref(), Some("Opened::new"));
    assert_eq!(found("kinds!").as_deref(), Some("kinds!"));
    assert_eq!(found("deep"), found("inner::deep"));
    // A qualifier that names another owner finds nothing rather than another item of the name.
    assert_eq!(found("Gone::read"), None);
}

/// A trait impl's members stand in a trait impl, and a trait's own, an inherent impl's and a
/// type do not.
#[test]
fn only_a_trait_impls_members_stand_in_a_trait_impl() {
    let code = source(
        "src/lib.rs",
        "pub trait Store { fn read(&self) -> u8; }\npub struct Disk;\n\
         impl Store for Disk { fn read(&self) -> u8 { 0 } }\nimpl Disk { pub fn open() {} }\n",
    );
    let in_impl = |name: &str| {
        let symbol = items(&code)
            .every()
            .find_map(|item| item.symbol().filter(|symbol| symbol.to_string() == name));
        symbol.unwrap().in_trait_impl()
    };
    assert!(in_impl("<Disk as Store>::read"));
    assert!(!in_impl("Store::read"));
    assert!(!in_impl("Disk::open"));
    assert!(!in_impl("Disk"));
}

/// A file declares the names of its items, and no word of a type: a
/// lifetime's `static` and a pointer's `const` declare nothing.
#[test]
fn a_file_declares_its_items_names_and_no_word_of_a_type() {
    let code = source(
        "src/lib.rs",
        "pub fn f(x: &'static str, p: *const Thing) -> u8 { 0 }\n\
         bitflags! { pub struct Flags: u8 { const A = 1; } fn helper() {} }\n",
    );
    assert_eq!(items(&code).names(), ["f", "Flags", "helper"]);
}

/// An index resolves among the files of its root and nowhere else, so two
/// packages of one crate name in one reading never reach each other,
/// whatever else the reading read.
#[test]
fn an_index_resolves_only_among_the_files_of_its_root() {
    let files = [
        ("a/Cargo.toml", "[package]\nname = \"a\"\n"),
        ("a/src/lib.rs", "pub fn real() {}\n"),
        ("b/Cargo.toml", "[package]\nname = \"b\"\n"),
        ("b/src/lib.rs", "pub fn caller() { a::real() }\n"),
        ("copy/a/Cargo.toml", "[package]\nname = \"a\"\n"),
        ("copy/a/src/lib.rs", "pub fn real() {}\n"),
    ];
    let code = reading(&files);
    for (at, _) in files {
        code.read(&path(at)).unwrap();
    }
    let edges = |root: &[&str]| -> Vec<(RepoPath, RepoPath)> {
        let root: Vec<RepoPath> = root.iter().map(|at| path(at)).collect();
        let index = CodeLanguage::RUST.index(&code, &root).unwrap();
        (index.item_references())
            .map(|(from, to)| (from.path().clone(), to.path().clone()))
            .collect()
    };
    assert_eq!(
        edges(&["a/src/lib.rs", "b/src/lib.rs"]),
        [(path("b/src/lib.rs"), path("a/src/lib.rs"))]
    );
    assert_eq!(
        edges(&["copy/a/src/lib.rs", "b/src/lib.rs"]),
        [(path("b/src/lib.rs"), path("copy/a/src/lib.rs"))]
    );
}

/// A call on a value whose type the code writes means the method of that type alone, and one
/// whose type it does not write, or that a trait impl's member answers, stays unresolved.
#[test]
fn an_index_resolves_a_call_by_the_type_its_code_writes() {
    let src = "pub trait Show { fn show(&self) -> bool; }\n\
               pub struct Knob { pub on: bool }\n\
               impl Knob {\n    pub fn new() -> Self { Knob { on: true } }\n    \
               pub fn turn(&self) -> bool { self.on }\n}\n\
               impl Show for Knob { fn show(&self) -> bool { self.on } }\n\
               pub struct Lever;\nimpl Lever { pub fn turn(&self) -> bool { true } }\n\
               pub fn levers(lever: &Lever) -> bool {\n    \
               let knob = Knob::new();\n    \
               lever.turn() && assert_both(knob.turn()) && knob.show()\n}\n\
               pub fn unseen(any: bool) -> bool { make().turn() || any }\n\
               fn make() -> Lever { Lever }\nfn assert_both(b: bool) -> bool { b }\n";
    let code = source("src/lib.rs", src);
    let index = CodeLanguage::RUST
        .index(&code, &[path("src/lib.rs")])
        .unwrap();
    let callers = |of: &str| -> Vec<String> {
        (index.referring_items(&owner(of)))
            .map(|key| key.symbol().to_string())
            .collect()
    };
    assert_eq!(callers("Lever::turn"), ["levers", "unseen"]);
    assert_eq!(callers("Knob::turn"), ["levers"]);
    let unresolved = |of: &str| -> Vec<&str> { index.unresolved_calls(&owner(of)).collect() };
    assert_eq!(unresolved("levers"), ["show"]);
    assert_eq!(unresolved("unseen"), [] as [&str; 0]);
}

/// A type alias whose path leads back to itself, alone or through another, which rustc rejects
/// and a draft may hold, ends the path: the index and the surface are still read.
#[test]
fn an_index_and_a_surface_end_a_loop_of_type_aliases() {
    let src = "pub type A = A::B;\npub type X = Y::Z;\npub type Y = X::W;\n\
               pub fn looped(a: A::C, x: X::V) { plain() }\nfn plain() {}\n";
    let code = reading(&[
        ("app/Cargo.toml", "[package]\nname = \"app\"\n"),
        ("app/src/lib.rs", src),
    ]);
    let lib = path("app/src/lib.rs");
    let index = CodeLanguage::RUST
        .index(&code, std::slice::from_ref(&lib))
        .unwrap();
    let plain = ItemKey::new(lib, "plain".parse().unwrap());
    let callers: Vec<String> = (index.referring_items(&plain))
        .map(|key| key.symbol().to_string())
        .collect();
    assert_eq!(callers, ["looped"]);
    let app = fair_base::fixed!(RepoDir, "app");
    let surface = CodeLanguage::RUST
        .surface(&code, std::slice::from_ref(&app))
        .unwrap();
    assert!(surface.package(&app).is_some());
}

/// Three types that each have a method `turn`, the receivers of the tests below.
const TURNERS: &str = "pub struct Knob { pub lever: Lever }\n\
                       impl Knob {\n    pub fn new() -> Self { Knob { lever: Lever } }\n    \
                       pub fn lever(&self) -> &Lever { &self.lever }\n    \
                       pub fn find(&self) -> Option<Lever> { None }\n    \
                       pub fn get(&self) -> Result<Dial, String> { Ok(Dial) }\n    \
                       pub fn turn(&self) -> bool { true }\n}\n\
                       pub struct Lever;\n\
                       impl Lever {\n    pub fn pull(&self) -> Dial { Dial }\n    \
                       pub fn turn(&self) -> bool { false }\n}\n\
                       pub struct Dial;\n\
                       impl Dial {\n    pub fn read(&self) -> bool { true }\n    \
                       pub fn turn(&self) -> bool { true }\n}\n";

/// The items of `src`, after [`TURNERS`], that call each method of [`TURNERS`] the index
/// resolves a call to, and the names of the calls each item makes that it does not resolve.
fn turned(src: &str) -> (BTreeMap<String, Vec<String>>, BTreeMap<String, Vec<String>>) {
    turned_beside(&[], src)
}

/// [`turned`], with the files `beside` beside `src/lib.rs`.
fn turned_beside(
    beside: &[(&str, &str)],
    src: &str,
) -> (BTreeMap<String, Vec<String>>, BTreeMap<String, Vec<String>>) {
    let lib = format!("{TURNERS}{src}");
    let mut files = beside.to_vec();
    files.push(("src/lib.rs", &lib));
    let code = read(&files, "src/lib.rs");
    let index = CodeLanguage::RUST
        .index(&code, &[path("src/lib.rs")])
        .unwrap();
    let methods = [
        "Knob::lever",
        "Knob::find",
        "Knob::get",
        "Knob::turn",
        "Lever::pull",
        "Lever::turn",
        "Dial::read",
        "Dial::turn",
    ];
    let callers = (methods.iter())
        .map(|method| {
            let callers = (index.referring_items(&owner(method)))
                .map(|key| key.symbol().to_string())
                .collect();
            ((*method).to_owned(), callers)
        })
        .collect();
    let unresolved = (items(&code).every().filter_map(CodeItem::symbol))
        .map(|symbol| {
            let key = ItemKey::new(path("src/lib.rs"), symbol.clone());
            let names = index
                .unresolved_calls(&key)
                .map(str::to_owned)
                .collect::<Vec<_>>();
            (symbol.to_string(), names)
        })
        .filter(|(_, names)| !names.is_empty())
        .collect();
    (callers, unresolved)
}

/// A call on a value another call gives means the method of the type that call's written result
/// names, through a chain, a local bound to it and a field, in a macro's tokens too, and a method
/// of the same name on another type is not it.
#[test]
fn an_index_resolves_a_call_on_a_value_another_call_gives() {
    let (callers, unresolved) = turned(
        "pub fn chained() -> bool { Knob::new().lever().turn() }\n\
         pub fn bound() -> bool {\n    let knob = Knob::new();\n    \
         let lever = knob.lever();\n    let dial = lever.pull();\n    dial.read()\n}\n\
         pub fn held(knob: Knob) -> bool { knob.lever.pull().read() }\n\
         pub fn asserted() { assert!(Knob::new().lever().pull().read()); }\n",
    );
    let of = |method: &str| callers[method].clone();
    assert_eq!(of("Knob::lever"), ["asserted", "bound", "chained"]);
    assert_eq!(of("Lever::turn"), ["chained"]);
    assert_eq!(of("Lever::pull"), ["asserted", "bound", "held"]);
    assert_eq!(of("Dial::read"), ["asserted", "bound", "held"]);
    assert_eq!(of("Knob::turn"), [] as [&str; 0]);
    assert_eq!(of("Dial::turn"), [] as [&str; 0]);
    assert_eq!(unresolved, BTreeMap::new());
}

/// A call on what a reference, `?`, `.unwrap()` or `.expect()` gives of a value means the method
/// of the type the value's `Option` or `Result` holds. A call on what a generic function or a
/// closure gives, even one named as a function of the module, and a call on a value of a type
/// outside the root, stay unresolved.
#[test]
fn an_index_follows_references_and_unwrapping_to_a_receivers_type() {
    let (callers, unresolved) = turned(
        "pub fn unwrapped(knob: &Knob) -> bool { knob.find().unwrap().turn() }\n\
         pub fn expected(knob: &&Knob) -> bool { (&knob.find()).expect(\"one\").pull().read() }\n\
         pub fn tried(knob: Knob) -> Result<bool, String> { Ok(knob.get()?.read()) }\n\
         fn made<T: Default>() -> T { T::default() }\n\
         pub fn generic() -> bool { made::<Lever>().turn() }\n\
         pub fn closure() -> bool { let make = || Lever; make().pull().turn() }\n\
         fn make() -> Lever { Lever }\n",
    );
    let of = |method: &str| callers[method].clone();
    assert_eq!(of("Knob::find"), ["expected", "unwrapped"]);
    assert_eq!(of("Knob::get"), ["tried"]);
    assert_eq!(of("Lever::turn"), ["unwrapped"]);
    assert_eq!(of("Lever::pull"), ["expected"]);
    assert_eq!(of("Dial::read"), ["expected", "tried"]);
    assert_eq!(of("Knob::turn"), [] as [&str; 0]);
    assert_eq!(of("Dial::turn"), [] as [&str; 0]);
    assert_eq!(
        unresolved,
        BTreeMap::from([
            ("closure".to_owned(), calls(&["pull", "turn"])),
            ("expected".to_owned(), calls(&["expect"])),
            ("generic".to_owned(), calls(&["turn"])),
            ("unwrapped".to_owned(), calls(&["unwrap"])),
        ])
    );
}

/// The names of `calls`, owned.
fn calls(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

/// A crate's own type alias names the type it is for, each parameter bound to the argument the
/// code writes for it, so a call on what `?` or `.unwrap()` gives of its `Result` means the method
/// of the type it holds.
#[test]
fn an_index_follows_a_crates_own_type_alias_to_a_receivers_type() {
    let (callers, unresolved) = turned(
        "mod error {\n    pub type Result<T> = std::result::Result<T, String>;\n    \
         pub type Swapped<E, T> = std::result::Result<T, E>;\n}\n\
         type Knobs = Knob;\n\
         fn found() -> error::Result<Lever> { Ok(Lever) }\n\
         fn swapped() -> error::Swapped<String, Dial> { Ok(Dial) }\n\
         fn knob() -> Knobs { Knob::new() }\n\
         pub fn unwrapped() -> bool { found().unwrap().turn() }\n\
         pub fn tried() -> error::Result<bool> { Ok(found()?.pull().read() && swapped()?.turn()) }\n\
         pub fn aliased() -> bool { knob().turn() }\n",
    );
    assert_eq!(callers["Lever::turn"], ["unwrapped"]);
    assert_eq!(callers["Lever::pull"], ["tried"]);
    assert_eq!(callers["Dial::read"], ["tried"]);
    assert_eq!(callers["Dial::turn"], ["tried"]);
    assert_eq!(callers["Knob::turn"], ["aliased"]);
    assert_eq!(
        unresolved,
        BTreeMap::from([("unwrapped".to_owned(), calls(&["unwrap"]))])
    );
}

/// A dependency a package names `std` is not Rust's own library, so `.unwrap()` of its `Option`
/// gives no type the index reads.
#[test]
fn an_index_reads_no_unwrapping_of_a_dependency_named_std() {
    let src = "pub fn found(knob: &Knob) -> bool { knob.found().unwrap().turn() }\n\
               impl Knob {\n    fn found(&self) -> std::option::Option<Lever> { None }\n}\n";
    let manifest = |dependencies: &str| format!("[package]\nname = 'app'\n{dependencies}");
    let own = manifest("");
    let (callers, _) = turned_beside(&[("Cargo.toml", &own)], src);
    assert_eq!(callers["Lever::turn"], ["found"]);
    let renamed = manifest("[dependencies]\nstd = { package = 'other', version = '1' }\n");
    let (callers, unresolved) = turned_beside(&[("Cargo.toml", &renamed)], src);
    assert_eq!(callers["Lever::turn"], [] as [&str; 0]);
    assert_eq!(unresolved["found"], calls(&["turn", "unwrap"]));
}

/// A `for` binds an item of the value it iterates where the code writes its type: a slice's or an
/// array's element, the first argument of Rust's own collections, and an iterator's `Item`; a
/// tuple's field by its index is its element.
#[test]
fn an_index_reads_an_item_a_for_binds_and_a_tuples_element() {
    let (callers, unresolved) = turned(
        "impl Knob {\n    pub fn dials(&self) -> impl Iterator<Item = &Dial> { std::iter::empty() }\n}\n\
         pub fn listed(levers: Vec<Lever>) { for lever in &levers { lever.turn(); } }\n\
         pub fn sliced(levers: &[Lever; 2]) { for lever in levers { lever.pull(); } }\n\
         pub fn iterated(knob: Knob) { for dial in knob.dials() { dial.read(); } }\n\
         pub fn paired(pair: (Lever, Dial)) -> bool { pair.1.turn() }\n\
         pub fn unknown(levers: Vec<Lever>) { for lever in levers.iter() { lever.turn(); } }\n",
    );
    assert_eq!(callers["Lever::turn"], ["listed"]);
    assert_eq!(callers["Lever::pull"], ["sliced"]);
    assert_eq!(callers["Dial::read"], ["iterated"]);
    assert_eq!(callers["Dial::turn"], ["paired"]);
    assert_eq!(callers["Knob::turn"], [] as [&str; 0]);
    assert_eq!(
        unresolved,
        BTreeMap::from([("unknown".to_owned(), calls(&["iter", "turn"]))])
    );
}

/// A pattern binds what the code writes of its value's type: a `let … else`, an `if let` and a
/// `match` arm bind the field of the variant or struct the pattern's path names, `Some` what the
/// `Option` holds, and a tuple pattern each element, a `_` before it counted.
#[test]
fn an_index_reads_what_a_pattern_binds() {
    let (callers, unresolved) = turned(
        "pub enum Held {\n    Knob(Knob),\n    Dial { dial: Dial },\n    Pair(Lever, Dial),\n}\n\
         pub fn held() -> Held { Held::Knob(Knob::new()) }\n\
         pub fn bound() -> bool {\n    let Held::Knob(knob) = held() else { return false };\n    \
         knob.turn()\n}\n\
         pub fn matched() -> bool {\n    match held() {\n        Held::Knob(knob) => knob.lever().pull().read(),\n        \
         Held::Dial { dial } => dial.turn(),\n        Held::Pair(_, dial) => dial.turn(),\n    }\n}\n\
         pub fn found(knob: Knob) -> bool {\n    if let Some(lever) = knob.find() { lever.turn() } else { false }\n}\n\
         pub fn split(pair: (Lever, Dial)) -> bool {\n    let (lever, _) = pair;\n    lever.pull().read()\n}\n\
         pub fn second(pair: (Lever, Dial)) -> bool {\n    let (_, dial) = pair;\n    dial.turn()\n}\n",
    );
    assert_eq!(callers["Knob::turn"], ["bound"]);
    assert_eq!(callers["Knob::lever"], ["matched"]);
    assert_eq!(callers["Lever::pull"], ["matched", "split"]);
    assert_eq!(callers["Dial::read"], ["matched", "split"]);
    assert_eq!(callers["Dial::turn"], ["matched", "second"]);
    assert_eq!(callers["Lever::turn"], ["found"]);
    assert_eq!(unresolved, BTreeMap::new());
}

/// Test code is one fact per item: a file a package's tests hold, a module
/// built only for tests, and a test function, but not a module named tests
/// under `src/`.
#[test]
fn an_item_is_test_code_by_its_package_place_or_its_attributes() {
    let tests = |at: &str, src: &str| -> Vec<(String, bool)> {
        let code = source(at, src);
        let named = (file(&code, at).items().unwrap())
            .every()
            .map(|item: &CodeItem| (item.symbol().unwrap().to_string(), item.test()));
        named.collect()
    };
    let pair = |symbol: &str, test: bool| (symbol.to_owned(), test);
    let src = "pub fn run() {}\n#[cfg(test)]\nmod checks {\n    fn helper() {}\n}\n#[test]\nfn alone() {}\n";
    assert_eq!(
        tests("src/tests/x.rs", src),
        [
            pair("run", false),
            pair("checks", true),
            pair("checks::helper", true),
            pair("alone", true),
        ]
    );
    let all_test = tests("tests/x.rs", src);
    assert!(all_test.iter().all(|(_, test)| *test), "{all_test:?}");
    // An inner attribute marks everything in its file or its module.
    let inner = "#![cfg(test)]\npub fn first() {}\npub fn second() {}\n";
    let all_test = tests("src/fixtures.rs", inner);
    assert!(all_test.iter().all(|(_, test)| *test), "{all_test:?}");
    let module = "pub fn run() {}\nmod checks {\n    #![cfg(test)]\n    fn helper() {}\n}\n";
    assert_eq!(
        tests("src/lib.rs", module),
        [
            pair("run", false),
            pair("checks", true),
            pair("checks::helper", true),
        ]
    );
    // A text read apart from the tree, as an edit's, stands at its file's place in its package.
    let code = reading(&[("app/Cargo.toml", "[package]\nname = \"app\"\n")]);
    let edited = BTreeMap::from([(path("app/tests/x.rs"), src)]);
    let edit = code.read_in(&path("app/tests/x.rs"), &edited);
    let items = edit.unwrap().unwrap();
    let items = items.items().unwrap();
    assert!(items.every().all(CodeItem::test));
    assert!(code.file(&path("app/tests/x.rs")).is_none());
}

/// A tied item's facts: a constant's value however the file states it, a
/// field's default, a member's names as serde and a command line spell them,
/// and a JSON value by its pointer, which states nothing.
#[test]
fn an_items_facts_read_values_defaults_and_words() {
    let lib = "pub const MOST: u32 = i32::MAX as u32;\npub const HALF: u32 = MOST / 2;\n\
               pub const ON: bool = true;\npub const NEAR: f64 = 0.8;\n\
               pub struct Fact;\nimpl Facts for Fact { const NAME: &'static str = \"fact\"; }\n\
               #[derive(Deserialize)]\npub struct Settings { #[serde(default = \"most\")] pub jobs: u32, pub name: String }\n\
               fn most() -> u32 { 4 }\n\
               impl Default for Settings { fn default() -> Self { Self { jobs: 2, name: \"x\".into() } } }\n\
               pub enum Command { Design, Version }\nimpl Command {\n    fn of(word: &str) -> Option<Self> {\n        \
               Some(match word { \"design\" => Self::Design, \"version\" | \"-V\" => Self::Version, _ => return None })\n    }\n}\n\
               #[derive(Serialize, Subcommand)]\n#[serde(rename_all = \"snake_case\")]\npub enum Serve { HTTPServer }\n";
    let files = [
        ("src/lib.rs", lib),
        ("hooks.json", "{\"hooks\": {\"Stop\": [{\"timeout\": 30}]}}"),
    ];
    let code = read(&files, "src/lib.rs");
    let facts = |item: &str| {
        let found = file(&code, "src/lib.rs")
            .find(&cell(item))
            .map(|f| f.facts());
        found.unwrap().to_string()
    };
    let states = |item: &str, tail: &str| {
        let facts = facts(item);
        assert!(facts.ends_with(tail), "{item}: {facts}");
    };
    states("MOST", "; value 2147483647");
    states("HALF", "; value 1073741823");
    states("ON", "; value true");
    states("Fact::NAME", "; value \"fact\"");
    states("NEAR", "; value 0.8");
    states(
        "Settings",
        "; members jobs (type u32, default 4), name (type String, default \"x\")",
    );
    states(
        "Command",
        "; members Design (cli design), Version (cli version)",
    );
    states(
        "Serve",
        "; members HTTPServer (serde h_t_t_p_server, cli http-server)",
    );
    let code = read(&files, "hooks.json");
    let json = file(&code, "hooks.json");
    let found = json.find(&cell("/hooks/Stop/0/timeout")).unwrap();
    assert_eq!(found.facts().to_string(), "value at /hooks/Stop/0/timeout");
    assert!(json.find(&cell("/hooks/Start")).is_none());
}

/// The name serde writes a variant or a field as, from its own `rename` or its container's
/// `rename_all`, and none where the container has no serde form or serde skips it.
#[test]
fn an_items_serde_names_follow_rename_and_rename_all() {
    let lib = "#[derive(Serialize)]\n#[serde(rename_all = \"kebab-case\")]\n\
               pub enum Mode { InProgress, #[serde(rename = \"done!\")] Done, #[serde(skip)] Hidden }\n\
               pub enum Plain { Quiet }\n\
               #[derive(Serialize)]\n#[serde(rename_all = \"camelCase\")]\n\
               pub struct Named { pub max_size: u32, #[serde(rename = \"x\")] pub other: u32 }\n\
               pub struct Bare { pub max_size: u32 }\n";
    let code = read(&[("src/lib.rs", lib)], "src/lib.rs");
    let read_file = file(&code, "src/lib.rs");
    let spelt = |holder: &str, member: &str| {
        let found = read_file.find(&cell(holder)).unwrap();
        found.code().unwrap().serde_name(member).map(str::to_owned)
    };
    assert_eq!(spelt("Mode", "InProgress").as_deref(), Some("in-progress"));
    assert_eq!(spelt("Mode", "Done").as_deref(), Some("done!"));
    assert_eq!(spelt("Mode", "Hidden"), None);
    assert_eq!(spelt("Plain", "Quiet"), None);
    assert_eq!(spelt("Named", "max_size").as_deref(), Some("maxSize"));
    assert_eq!(spelt("Named", "other").as_deref(), Some("x"));
    assert_eq!(spelt("Bare", "max_size"), None);
}

/// A root's surface: what each package's root gives through `pub use`, a
/// glob and a `pub mod`, and what each type of a signature names, an item
/// of another package of the root, an external path of a declared crate,
/// or unread.
#[test]
fn a_surface_gives_each_roots_exports_and_what_each_type_names() {
    let files = [
        (
            "base/Cargo.toml",
            "[package]\nname = \"base-lib\"\n[dependencies]\nserde = \"1\"\n",
        ),
        (
            "base/src/lib.rs",
            "mod paths;\npub use paths::Path as RepoPath;\npub mod shown;\npub use shown::*;\n",
        ),
        ("base/src/paths.rs", "pub struct Path(pub u32, String);\n"),
        ("base/src/shown.rs", "pub enum Shown { Plain, Kept(u8) }\n"),
        (
            "app/Cargo.toml",
            "[package]\nname = \"app\"\n[dependencies]\nbase-lib = { path = \"../base\" }\n",
        ),
        (
            "app/src/lib.rs",
            "use std::collections::BTreeMap;\npub fn find(at: &base_lib::RepoPath, m: BTreeMap<String, u8>) -> Result<Vec<u8>, gen::Out> { todo!() }\n",
        ),
    ];
    let code = reading(&files);
    let app = fair_base::fixed!(RepoDir, "app");
    let surface = CodeLanguage::RUST.surface(&code, &[app]).unwrap();
    let key = |at: &str, symbol: &str| -> ItemKey {
        let file = code.read(&path(at)).unwrap().unwrap();
        file.find(&cell(symbol)).unwrap().key().unwrap()
    };
    let base = surface
        .package(&fair_base::fixed!(RepoDir, "base"))
        .unwrap();
    let exports: Vec<(String, Named)> = (base.exports.iter())
        .map(|export| (export.path.to_string(), export.named.clone()))
        .collect();
    assert_eq!(
        exports,
        [
            (
                "RepoPath".to_owned(),
                Named::Item(key("base/src/paths.rs", "Path"))
            ),
            (
                "Shown".to_owned(),
                Named::Item(key("base/src/shown.rs", "Shown"))
            ),
            (
                "shown::Shown".to_owned(),
                Named::Item(key("base/src/shown.rs", "Shown"))
            ),
        ]
    );
    let find = key("app/src/lib.rs", "find");
    let item = code.item(&find).unwrap();
    let shape = item.shape().unwrap();
    let named: Vec<String> = (shape.written_paths(true).into_iter())
        .map(|path| match surface.named(&find, path) {
            Named::Item(item) => format!("{}#{}", item.path(), item.symbol()),
            Named::External(outside) => format!("{}::{}", outside.krate, outside.path),
            Named::Unread => "?".to_owned(),
        })
        .collect();
    assert_eq!(
        named,
        [
            "base/src/paths.rs#Path",
            "std::collections::BTreeMap",
            "std::String",
            "std::u8",
            "std::Result",
            "std::Vec",
            "std::u8",
            "?"
        ]
    );
    let path_type = code.item(&key("base/src/paths.rs", "Path")).unwrap();
    let fields = path_type.shape().unwrap().fields();
    let shown: Vec<(Option<String>, bool)> = (fields.iter())
        .map(|field| {
            (
                field.name.as_ref().map(ToString::to_string),
                field.is_public,
            )
        })
        .collect();
    assert_eq!(shown, [(None, true), (None, false)]);
}

/// A `#[macro_export]` macro is a macro its crate's root gives, wherever it
/// stands, apart from the root's items, and a macro without the attribute is
/// none.
#[test]
fn a_macro_export_macro_is_a_root_macro_and_a_plain_macro_is_not() {
    let files = [
        ("base/Cargo.toml", "[package]\nname = \"base-lib\"\n"),
        (
            "base/src/lib.rs",
            "mod spelling;\npub fn made() {}\n#[macro_export]\nmacro_rules! fixed { () => {}; }\nmacro_rules! hidden { () => {}; }\n",
        ),
        (
            "base/src/spelling.rs",
            "#[macro_export]\nmacro_rules! spelt { () => {}; }\nmacro_rules! inner { () => {}; }\n",
        ),
    ];
    let code = reading(&files);
    let base = fair_base::fixed!(RepoDir, "base");
    let surface = CodeLanguage::RUST
        .surface(&code, std::slice::from_ref(&base))
        .unwrap();
    let package = surface.package(&base).unwrap();
    let shown = |exports: &[Export]| -> Vec<(String, String)> {
        (exports.iter())
            .map(|export| {
                let at = match &export.named {
                    Named::Item(item) => item.path().to_string(),
                    Named::External(_) | Named::Unread => "?".to_owned(),
                };
                (export.path.to_string(), at)
            })
            .collect()
    };
    assert_eq!(
        shown(&package.exports),
        [("made".to_owned(), "base/src/lib.rs".to_owned())]
    );
    assert_eq!(
        shown(&package.macros),
        [
            ("fixed".to_owned(), "base/src/lib.rs".to_owned()),
            ("spelt".to_owned(), "base/src/spelling.rs".to_owned()),
        ]
    );
}

#[test]
fn a_root_crate_alias_binds_names_in_nested_modules() {
    let code = reading(&[
        ("Cargo.toml", "[package]\nname = \"app\"\n"),
        (
            "src/lib.rs",
            "
extern crate self as core;
extern crate std as library;
pub mod num { pub struct NonZeroU32(pub bool); }
pub mod nested {
    use core::num::NonZeroU32;
    pub fn take(_: NonZeroU32, _: library::num::NonZeroU32) {}
}
",
        ),
    ]);
    let surface = CodeLanguage::RUST.surface(&code, &[RepoDir::TOP]).unwrap();
    let file = code.read(&path("src/lib.rs")).unwrap().unwrap();
    let key = |symbol| file.find(&cell(symbol)).unwrap().key().unwrap();
    let take = key("nested::take");
    let shape = code.item(&take).unwrap().shape().unwrap();
    let paths = shape.written_paths(true);
    assert_eq!(
        surface.item_of(&take, paths[0]),
        Some(&key("num::NonZeroU32"))
    );
    assert!(
        matches!(surface.named(&take, paths[1]), Named::External(name)
        if name.krate.as_str() == "std" && name.path.nonzero_integer() == Some(fair_base::NonZeroInt::U32))
    );
}

#[test]
fn a_dependency_renamed_to_core_is_outside_the_rust_library() {
    let code = reading(&[
        (
            "Cargo.toml",
            "[package]\nname = 'app'\n[dependencies]\ncore = { package = 'other', version = '1' }\n",
        ),
        (
            "src/lib.rs",
            "pub fn take(_: core::num::NonZeroU32, _: std::num::NonZeroU32) {}",
        ),
    ]);
    let surface = CodeLanguage::RUST.surface(&code, &[RepoDir::TOP]).unwrap();
    let file = code.read(&path("src/lib.rs")).unwrap().unwrap();
    let take = file.find(&cell("take")).unwrap().key().unwrap();
    let shape = code.item(&take).unwrap().shape().unwrap();
    let paths = shape.written_paths(true);
    let named = |at: usize| surface.named(&take, paths[at]);
    assert!(matches!(named(0), Named::External(name) if name.krate.as_str() == "core"));
    assert!(surface.rust_library(&take, named(0)).is_none());
    assert!(surface.rust_library(&take, named(1)).is_some());
}

/// Setting path dependencies keeps a renamed dependency under its table key
/// and updates or removes path entries across every dependency table.
#[test]
fn set_path_dependencies_keeps_renamed_key_and_updates_every_dependency_table() {
    let text = "\
[package]
name = \"app\"
version = \"0.1.0\"

[dependencies]
foo = { path = \"../old\", package = \"bar\", features = [\"a\"] }
stale = { path = \"../gone\" }
serde = \"1\"

[dev-dependencies]
dev-stale = { path = \"../gone\" }
dev-foo = { path = \"../old\", package = \"bar\", features = [\"test\"] }

[build-dependencies]
build-stale = { path = \"../gone\" }

[target.'cfg(unix)'.dependencies]
unix-stale = { path = \"../gone\" }
";
    let mut manifest = fair_form::Format::read_bytes(text.as_bytes()).unwrap();
    let _: &crate::ManifestText = &manifest;
    let at = fair_base::fixed!(RepoDir, "crates/app");
    let deps = [
        (
            fair_base::fixed!(fair_base::CrateName, "bar"),
            fair_base::fixed!(RepoDir, "crates/bar"),
        ),
        (
            fair_base::fixed!(fair_base::CrateName, "fresh"),
            fair_base::fixed!(RepoDir, "crates/fresh"),
        ),
    ];
    manifest.set_path_dependencies(&at, &deps);
    let fair_form::Whole(out) = fair_form::Whole::printed(&manifest);
    assert!(
        out.contains("foo = { path = \"../bar\", package = \"bar\", features = [\"a\"] }"),
        "{out}"
    );
    assert!(!out.contains("\nbar ="), "{out}");
    assert!(!out.contains("stale"), "{out}");
    assert!(out.contains("serde = \"1\""), "{out}");
    assert!(
        out.contains("dev-foo = { path = \"../bar\", package = \"bar\", features = [\"test\"] }"),
        "{out}"
    );
    assert!(out.contains("fresh = { path = \"../fresh\" }"), "{out}");
}

/// A binary-only package with no library follows its main binary's module tree in `Package::modules`.
#[test]
fn a_binary_only_package_lists_its_main_module_tree_in_modules() {
    let files = [
        ("Cargo.toml", "[package]\nname = \"cli\"\n"),
        ("src/main.rs", "mod extra;\nfn main() { extra::run(); }\n"),
        ("src/extra.rs", "pub fn run() {}\n"),
    ];
    let code = reading(&files);
    let surface = CodeLanguage::RUST.surface(&code, &[RepoDir::TOP]).unwrap();
    let package = surface.package(&RepoDir::TOP).unwrap();
    assert_eq!(
        &*package.modules,
        &[path("src/main.rs"), path("src/extra.rs")]
    );
}

/// Two impl blocks of one type in the same file have distinct keys, each returning its own block.
#[test]
fn two_impl_blocks_of_one_type_have_distinct_keys_returning_each_block() {
    let src = "pub struct Spec;\nimpl Spec {\n    pub fn first(&self) {}\n}\nimpl Spec {\n    pub fn second(&self) {}\n}\n";
    let code = source("src/lib.rs", src);
    let blocks: Vec<(&CodeItem, ItemKey)> = items(&code)
        .impls()
        .map(|(item, _)| {
            let key = ItemKey::new(path("src/lib.rs"), item.symbol().unwrap().clone());
            (item, key)
        })
        .collect();
    assert_eq!(blocks.len(), 2);
    assert_ne!(blocks[0].1, blocks[1].1);
    let first = code.item(&blocks[0].1).unwrap();
    let second = code.item(&blocks[1].1).unwrap();
    assert_eq!(first.source_order(), blocks[0].0.source_order());
    assert_eq!(second.source_order(), blocks[1].0.source_order());
    assert_eq!(first.members()[0].name_str(), Some("first"));
    assert_eq!(second.members()[0].name_str(), Some("second"));
}

/// A file loaded by `#[cfg(test)] mod tests;` (and its child modules) marks every item as test code.
#[test]
fn a_file_loaded_by_a_cfg_test_mod_marks_its_items_as_test() {
    let files = [
        ("Cargo.toml", "[package]\nname = \"app\"\n"),
        (
            "src/lib.rs",
            "pub fn prod() {}\nmod plain;\n#[cfg(test)]\nmod tests;\n",
        ),
        ("src/plain.rs", "pub fn helper() {}\n"),
        ("src/tests.rs", "mod nested;\nfn check() {}\n"),
        ("src/tests/nested.rs", "fn deep() {}\n"),
    ];
    let code = reading(&files);
    let _surface = CodeLanguage::RUST.surface(&code, &[RepoDir::TOP]).unwrap();
    let check_all_test = |at: &str| {
        let file = code.read(&path(at)).unwrap().unwrap();
        let items: Vec<(&str, bool)> = file
            .items()
            .unwrap()
            .every()
            .filter_map(|item| Some((item.name_str()?, item.test())))
            .collect();
        items
    };
    assert_eq!(check_all_test("src/plain.rs"), [("helper", false)]);
    assert_eq!(
        check_all_test("src/tests.rs"),
        [("nested", true), ("check", true)]
    );
    assert_eq!(check_all_test("src/tests/nested.rs"), [("deep", true)]);
}

/// The first item of the file at `at` among `files` is test code, as a read of the tree says and as a
/// read of another revision's files says.
fn first_is_test(files: &[(&str, &str)], at: &str) -> [bool; 2] {
    let code = reading(files);
    let other: BTreeMap<RepoPath, String> = (files.iter())
        .map(|(at, text)| (path(at), (*text).to_owned()))
        .collect();
    let first = |file: Option<&ReadFile>| {
        let items = file.and_then(ReadFile::items).unwrap();
        items.every().next().unwrap().test()
    };
    let edit = code.read_in(&path(at), &other).unwrap();
    [first(code.read(&path(at)).unwrap()), first(edit.as_ref())]
}

/// A file read from another revision is test code where the tree's own read says so: a helper that a
/// test module's file declares, a module of an inline test module, and no file for a test module of
/// its name elsewhere.
#[test]
fn a_file_of_another_revision_is_test_code_by_the_whole_path_that_loads_it() {
    let manifest = ("Cargo.toml", "[package]\nname = \"app\"\n");
    let helper = [
        manifest,
        ("src/lib.rs", "#[cfg(test)]\nmod tests;\n"),
        ("src/tests.rs", "mod helper;\n"),
        ("src/tests/helper.rs", "mod deep;\n"),
        ("src/tests/helper/deep.rs", "fn a() {}\n"),
    ];
    assert_eq!(first_is_test(&helper, "src/tests/helper.rs"), [true, true]);
    assert_eq!(
        first_is_test(&helper, "src/tests/helper/deep.rs"),
        [true, true]
    );
    let inline = [
        manifest,
        (
            "src/lib.rs",
            "#[cfg(test)]\nmod tests { mod helper; }\nmod helper;\n",
        ),
        ("src/helper.rs", "fn a() {}\n"),
        ("src/tests/helper.rs", "fn a() {}\n"),
    ];
    assert_eq!(first_is_test(&inline, "src/helper.rs"), [false, false]);
    assert_eq!(first_is_test(&inline, "src/tests/helper.rs"), [true, true]);
    let named_alike = [
        manifest,
        ("src/lib.rs", "mod a;\nmod helper;\n"),
        ("src/a.rs", "#[cfg(test)]\nmod helper;\n"),
        ("src/helper.rs", "fn a() {}\n"),
        ("src/a/helper.rs", "fn a() {}\n"),
    ];
    assert_eq!(first_is_test(&named_alike, "src/helper.rs"), [false, false]);
    assert_eq!(first_is_test(&named_alike, "src/a/helper.rs"), [true, true]);
}

/// The modules of a program of one file sit beside that file, so no `mod` line of it declares a file
/// in the folder of its name.
#[test]
fn a_program_of_one_file_declares_no_file_in_the_folder_of_its_name() {
    let files = [
        ("Cargo.toml", "[package]\nname = \"app\"\n"),
        ("src/bin/x.rs", "#[cfg(test)]\nmod y;\n"),
        ("src/bin/x/main.rs", "mod y;\n"),
        ("src/bin/x/y.rs", "fn a() {}\n"),
    ];
    assert_eq!(first_is_test(&files, "src/bin/x/y.rs"), [false, false]);
    for (at, root) in [
        ("src/bin/x/y.rs", "src/bin/x/main.rs"),
        ("examples/x/y.rs", "examples/x/main.rs"),
    ] {
        let at = InPackage::within(&RepoDir::TOP, &path(at)).unwrap();
        let (_, declaring) = at.declared_by(&RepoDir::TOP).unwrap();
        assert_eq!(declaring, [path(root)]);
    }
}

/// A closing comma is layout everywhere but in a tuple of one, which it makes.
#[test]
fn a_reflow_keeps_the_comma_that_makes_a_tuple_of_one() {
    let hash = |text: &str| {
        let code = reading(&[
            ("Cargo.toml", "[package]\nname = \"app\"\n"),
            ("src/lib.rs", text),
        ]);
        let file = code.read(&path("src/lib.rs")).unwrap().unwrap();
        file.items().unwrap().every().next().unwrap().reflow_hash()
    };
    for (tuple, group) in [
        ("pub type T = (u8,);", "pub type T = (u8);"),
        (
            "pub type T = &'static (u8,);",
            "pub type T = &'static (u8);",
        ),
        (
            "pub type T = (Map<u8, u8>,);",
            "pub type T = (Map<u8, u8>);",
        ),
        ("fn f() -> (u8,) { g() }", "fn f() -> (u8) { g() }"),
        (
            "fn f(a: u8) { return (a,); }",
            "fn f(a: u8) { return (a); }",
        ),
    ] {
        assert_ne!(hash(tuple), hash(group), "{tuple}");
    }
    for (flowed, flat) in [
        ("pub type T = (u8, u8,);", "pub type T = (u8, u8);"),
        ("pub type T = fn(u8,);", "pub type T = fn(u8);"),
        ("pub struct T(u8,);", "pub struct T(u8);"),
        ("fn f(a: u8,) { g(a,); }", "fn f(a: u8) { g(a); }"),
        (
            "fn f(a: u8) { g::<u8>(a,); [a,]; }",
            "fn f(a: u8) { g::<u8>(a); [a]; }",
        ),
    ] {
        assert_eq!(hash(flowed), hash(flat), "{flowed}");
    }
}

/// Production hygiene flags public glob re-exports (`pub use ...::*;`) and dead-code expects on
/// non-serde items, while keeping internal globs, test globs, and serde enums clean.
#[test]
fn hygiene_flags_pub_glob_reexports_and_non_serde_dead_code_expects() {
    let src = "\
#![forbid(unsafe_code, clippy::disallowed_methods, clippy::disallowed_types)]
#![deny(dead_code, unreachable_pub)]

mod inner;
pub use inner::*;
pub(crate) use inner::*;
use inner::*;

#[cfg(test)]
pub use inner::*;

#[expect(dead_code, reason = \"shadow struct\")]
struct DeadStruct;

#[expect(dead_code, reason = \"shadow enum\")]
enum DeadEnum { A }

#[derive(serde::Deserialize)]
#[expect(dead_code, reason = \"deserialized wire variants\")]
enum WireEnum { Ping }

#[expect(clippy::too_many_lines, reason = \"unrelated expect mentioning dead_code\")]
fn long_fn() {}
";
    let code = source("src/lib.rs", src);
    let parsed = items(&code);
    let kinds: Vec<(crate::HygieneKind, &str)> = parsed
        .hygiene()
        .iter()
        .map(|s| (s.kind, s.detail.as_ref()))
        .collect();
    assert_eq!(
        kinds,
        vec![
            (crate::HygieneKind::GlobExport, "pub use inner::*;"),
            (
                crate::HygieneKind::Suppression,
                "#[expect(dead_code, reason = \"shadow struct\")]",
            ),
            (
                crate::HygieneKind::Suppression,
                "#[expect(dead_code, reason = \"shadow enum\")]",
            ),
        ]
    );
    let forbids: Vec<&str> = parsed.crate_forbids().iter().map(AsRef::as_ref).collect();
    let denies: Vec<&str> = parsed.crate_denies().iter().map(AsRef::as_ref).collect();
    assert_eq!(
        forbids,
        vec![
            "unsafe_code",
            "clippy::disallowed_methods",
            "clippy::disallowed_types",
        ]
    );
    assert_eq!(denies, vec!["dead_code", "unreachable_pub"]);
}

/// `cfg_attr` only exempts bare `cfg_attr(test, ...)`; non-test `cfg_attr` wrappers around
/// `allow(...)` or disallowed `expect(...)` (including nested `cfg_attr`) are flagged as
/// suppressions, and blank whitespace `reason = "   "` neither satisfies `expect` nor guards
/// panics.
#[test]
fn hygiene_catches_cfg_attr_bypasses_and_blank_expect_reasons() {
    let src = "\
#![forbid(unsafe_code, clippy::disallowed_methods, clippy::disallowed_types)]
#![deny(dead_code, unreachable_pub, unnameable_types)]
#![warn(dead_code)]
#![cfg_attr(not(test), allow(dead_code))]
#![cfg_attr(all(), expect(clippy::too_many_lines, reason = \"inner expect\"))]

#[cfg_attr(all(), allow(dead_code))]
pub fn bypassed_allow() {}

#[cfg_attr(all(), expect(dead_code))]
pub fn bypassed_expect_no_reason() {}

#[cfg_attr(all(), cfg_attr(any(), allow(unused_variables)))]
pub fn nested_cfg_attr_allow() {}

#[cfg_attr(test, allow(dead_code))]
pub fn test_only_allow() {}

#[cfg_attr(all(), expect(clippy::too_many_lines, reason = \"valid reason\"))]
pub fn valid_cfg_attr_expect() {}

#[expect(clippy::unwrap_used, reason = \"   \")]
pub fn blank_reason_panic(v: Option<i32>) -> i32 {
    v.unwrap()
}
";
    let code = source("src/lib.rs", src);
    let parsed = items(&code);
    let kinds: Vec<(crate::HygieneKind, &str)> = parsed
        .hygiene()
        .iter()
        .map(|s| (s.kind, s.detail.as_ref()))
        .collect();
    assert_eq!(
        kinds,
        vec![
            (
                crate::HygieneKind::Suppression,
                "#![cfg_attr(not(test), allow(dead_code))]",
            ),
            (
                crate::HygieneKind::Suppression,
                "#![cfg_attr(all(), expect(clippy::too_many_lines, reason = \"inner expect\"))]",
            ),
            (
                crate::HygieneKind::Suppression,
                "#[cfg_attr(all(), allow(dead_code))]",
            ),
            (
                crate::HygieneKind::Suppression,
                "#[cfg_attr(all(), expect(dead_code))]",
            ),
            (
                crate::HygieneKind::Suppression,
                "#[cfg_attr(all(), cfg_attr(any(), allow(unused_variables)))]",
            ),
            (
                crate::HygieneKind::Suppression,
                "#[expect(clippy::unwrap_used, reason = \"   \")]",
            ),
            (crate::HygieneKind::Panic, ".unwrap()"),
        ]
    );
    let warns: Vec<&str> = parsed.crate_warns().iter().map(AsRef::as_ref).collect();
    assert_eq!(warns, vec!["dead_code"]);

    let cfg_warn_src = "\
#![cfg_attr(feature = \"strict\", forbid(unsafe_code))]
#![cfg_attr(not(test), warn(dead_code, unreachable_pub))]
#![cfg_attr(all(), cfg_attr(any(), warn(unnameable_types)))]
#![cfg_attr(test, warn(clippy::disallowed_methods))]
pub fn f() {}
";
    let cfg_warn_code = source("src/lib.rs", cfg_warn_src);
    let cfg_warn_items = items(&cfg_warn_code);
    assert!(
        cfg_warn_items.crate_forbids().is_empty(),
        "conditional cfg_attr(forbid(...)) must never count as unconditional crate_forbids"
    );
    let cfg_warns: Vec<&str> = cfg_warn_items
        .crate_warns()
        .iter()
        .map(AsRef::as_ref)
        .collect();
    assert_eq!(
        cfg_warns,
        vec!["dead_code", "unreachable_pub", "unnameable_types"]
    );
}

#[test]
fn kept_citations_resolve_existing_kept_paths_and_ignore_non_citations() {
    let crate_src = "\
//! Module docs citing `design/` and design/build prose.
/// design/app/cli.fair
// see ../design/schema.json
// see design/mod.rs
// see design/missing.fair
// see https://example.com/design/app/cli.fair
// see design/app/cli.fair:42 and path=.fair/layers/abc/skeleton/src/lib.rs
pub fn foo() -> &'static str {
    let p = \"// see design/app/cli.fair\";
    /* see:design/app */
    p // see ../../../design/app/cli.fair#L5
}

#[cfg(test)]
mod tests {
    // From .fair/layers/missing/src/lib.rs
    #[test]
    fn ok() {}
}
";
    let root_src = "\
// see ../design/app/cli.fair
// see ../design/missing.fair
pub fn bar() {}
";
    let code = reading(&[
        ("design/app/cli.fair", "# fair\n"),
        (".fair/layers/abc/skeleton/src/lib.rs", "pub fn foo() {}\n"),
        ("crates/app/design/schema.json", "{}\n"),
        ("crates/app/src/design/mod.rs", "pub fn ok() {}\n"),
        ("crates/app/src/lib.rs", crate_src),
        ("src/lib.rs", root_src),
    ]);

    let app_path = path("crates/app/src/lib.rs");
    let app_read = code.read(&app_path).unwrap().unwrap();
    let app_sites: Vec<(u32, String)> = app_read
        .kept_citations(&app_path.dir(), code.files())
        .unwrap()
        .into_iter()
        .map(|s| (s.line.get(), s.cited.into_string()))
        .collect();
    assert_eq!(
        app_sites,
        vec![
            (1, "design/".to_owned()),
            (2, "design/app/cli.fair".to_owned()),
            (7, "design/app/cli.fair:42".to_owned()),
            (7, ".fair/layers/abc/skeleton/src/lib.rs".to_owned()),
            (10, "design/app".to_owned()),
            (11, "../../../design/app/cli.fair#L5".to_owned()),
        ]
    );

    // Stubbing keeps comments untouched.
    let fair_form::Whole(stub_text) = fair_form::Whole::printed(&app_read.stub().unwrap());
    assert!(
        stub_text.contains("/// design/app/cli.fair\n"),
        "stub must not strip comments: {stub_text}"
    );

    let root_path = path("src/lib.rs");
    let root_read = code.read(&root_path).unwrap().unwrap();
    let root_sites: Vec<(u32, String)> = root_read
        .kept_citations(&root_path.dir(), code.files())
        .unwrap()
        .into_iter()
        .map(|s| (s.line.get(), s.cited.into_string()))
        .collect();
    assert_eq!(root_sites, vec![(1, "../design/app/cli.fair".to_owned())]);
}

#[test]
fn must_use_non_exhaustive_and_parse_errors_are_recorded_on_items() {
    let src = "\
#[must_use]
pub struct PlainMustUse(i32);

#[must_use = \"do not drop\"]
pub enum ReasonMustUse { A, B }

#[non_exhaustive]
pub struct OpenWithNonExhaustive { pub x: i32 }

pub struct Plain(i32);
";
    let code = source("src/lib.rs", src);
    let items = file(&code, "src/lib.rs").items().unwrap();
    assert!(!items.has_parse_error());
    let find = |name: &str| {
        items
            .every()
            .find(|item| item.name_str() == Some(name))
            .unwrap()
    };
    assert!(find("PlainMustUse").is_must_use());
    assert!(!find("PlainMustUse").is_non_exhaustive());
    assert!(find("ReasonMustUse").is_must_use());
    assert!(find("OpenWithNonExhaustive").is_non_exhaustive());
    assert!(!find("OpenWithNonExhaustive").is_must_use());
    assert!(!find("Plain").is_must_use());
    assert!(!find("Plain").is_non_exhaustive());

    let broken = source("src/lib.rs", "pub struct Broken { this is not rust !!!\n");
    assert!(
        file(&broken, "src/lib.rs")
            .items()
            .unwrap()
            .has_parse_error()
    );
}

#[test]
fn rust_slices_separate_production_test_and_comments() {
    let base = "\
#![forbid(unsafe_code)]
use std::collections::{BTreeSet, BTreeMap};
use std::fmt;

/// Public doc.
#[must_use]
pub fn add(a: i32, b: i32) -> (i32,) {
    let x = a + b;
    (x,)
}

#[cfg(test)]
mod tests {
    #[test]
    fn works() {
        assert_eq!(super::add(1, 2), (3,));
    }
}
";
    let base_code = source("src/lib.rs", base);
    let base_file = file(&base_code, "src/lib.rs");

    // Comment-only edits (including literal #[doc = "..."] and #![doc = "..."]) keep
    // Production and Test identical while moving Comments.
    let commented = "\
//! Crate story.
#![doc = \"extra crate doc\"]
#![forbid(unsafe_code)]
use std::collections::{BTreeSet, BTreeMap};
use std::fmt;

#[doc = \"Replacement doc.\"]
#[must_use]
pub fn add(a: i32, b: i32) -> (i32,) {
    /* inline note */
    let x = a + b; // trailing note
    (x,)
}

#[cfg(test)]
mod tests {
    // test note
    #[test]
    fn works() {
        assert_eq!(super::add(1, 2), (3,));
    }
}
";
    let commented_code = source("src/lib.rs", commented);
    let commented_file = file(&commented_code, "src/lib.rs");
    assert!(base_file.same_slice(commented_file, SourceSlice::Production));
    assert!(base_file.same_slice(commented_file, SourceSlice::Test));
    assert!(base_file.same_code(commented_file));
    assert!(!base_file.same_slice(commented_file, SourceSlice::Comments));
    assert_eq!(
        base_file.slice_digest(SourceSlice::Production),
        commented_file.slice_digest(SourceSlice::Production)
    );
    assert_ne!(
        base_file.slice_digest(SourceSlice::Comments),
        commented_file.slice_digest(SourceSlice::Comments)
    );

    // Adding or editing #[cfg(test)] / inner #![cfg(test)] / #[test] items keeps
    // Production identical while changing Test and same_code.
    let edited_tests = "\
#![forbid(unsafe_code)]
use std::fmt;
use std::collections::{BTreeMap, BTreeSet,};

/// Public doc.
#[must_use]
pub fn add(a: i32, b: i32,) -> (i32,) {
    let x = a + b;
    (x,)
}

#[cfg(test)]
use std::collections::HashSet;

mod more_tests {
    #![cfg(test)]
    #[test]
    fn extra() {
        let _ = super::add(2, 3);
    }
}
";
    let edited_tests_code = source("src/lib.rs", edited_tests);
    let edited_tests_file = file(&edited_tests_code, "src/lib.rs");
    assert!(base_file.same_slice(edited_tests_file, SourceSlice::Production));
    assert!(!base_file.same_slice(edited_tests_file, SourceSlice::Test));
    assert!(!base_file.same_code(edited_tests_file));

    // Keyed non-Rust files report None / false.
    let json_code = source("data.json", "{\"a\": 1}");
    let json_file = file(&json_code, "data.json");
    assert_eq!(json_file.slice_digest(SourceSlice::Production), None);
    assert!(!json_file.same_code(json_file));
    assert_eq!(json_file.strip_comments(CommentScope::All, None), None);
}

#[test]
fn rust_production_slice_rejects_code_attribute_and_syntax_edits() {
    let base = "\
#![forbid(unsafe_code)]
use std::collections::{BTreeSet, BTreeMap};

#[must_use]
pub fn add(a: i32, b: i32) -> (i32,) {
    let x = a + b;
    (x,)
}
";
    let base_code = source("src/lib.rs", base);
    let base_file = file(&base_code, "src/lib.rs");

    let prod_mutations = [
        (
            "local rename",
            base.replace("let x =", "let y =").replace("(x,)", "(y,)"),
        ),
        ("removed must_use", base.replace("#[must_use]\n", "")),
        (
            "doc(hidden)",
            base.replace("#[must_use]", "#[doc(hidden)]\n#[must_use]"),
        ),
        (
            "crate lint",
            base.replace("#![forbid(unsafe_code)]", "#![warn(unsafe_code)]"),
        ),
        ("one-tuple comma", base.replace("(x,)", "(x)")),
        (
            "added import",
            base.replace("{BTreeSet, BTreeMap}", "{BTreeSet, BTreeMap, VecDeque}"),
        ),
        ("syntax error", format!("{base}\npub fn broken( {{")),
    ];
    for (label, mutated) in prod_mutations {
        let code = source("src/lib.rs", &mutated);
        let mutated_file = file(&code, "src/lib.rs");
        assert!(
            !base_file.same_slice(mutated_file, SourceSlice::Production),
            "{label} must change Production slice"
        );
        assert!(
            !base_file.same_code(mutated_file),
            "{label} must change same_code"
        );
    }
}

#[test]
fn strip_comments_handles_fresh_incremental_and_inline_block_cases() {
    let base = "\
//! Crate doc.

/// Standing doc.
#[doc(hidden)]
pub fn f(x: i32) -> i32 {
    // Standing note.
    let/*sep*/y = x + 1;
    y
} // Trailing prod note.

#[cfg(test)]
mod tests {
    // Test comment.
    #[test]
    fn t() { assert_eq!(super::f(1), 2); }
}
";
    let base_code = source("src/lib.rs", base);
    let base_file = file(&base_code, "src/lib.rs");

    // 1. Fresh strip of Production scope removes all production comments cleanly,
    // keeps #[doc(hidden)] and #[cfg(test)] comments, and preserves code tokens.
    let fresh = base_file
        .strip_comments(CommentScope::Production, None)
        .unwrap();
    assert!(fresh.text.contains("#[doc(hidden)]"));
    assert!(fresh.text.contains("// Test comment."));
    assert!(!fresh.text.contains("Crate doc."));
    assert!(!fresh.text.contains("Standing doc."));
    assert!(!fresh.text.contains("Standing note."));
    assert!(!fresh.text.contains("/*sep*/"));
    assert!(!fresh.text.contains("Trailing prod note."));
    assert!(fresh.text.contains("let y = x + 1;"));
    let kinds: Vec<CommentKind> = fresh.removed.iter().map(|c| c.kind).collect();
    assert_eq!(
        kinds,
        vec![
            CommentKind::InnerDoc,
            CommentKind::OuterDoc,
            CommentKind::Line,
            CommentKind::Block,
            CommentKind::Line,
        ]
    );
    assert!(fresh.removed.iter().all(|c| !c.in_test));
    let reparsed_fresh = source("src/lib.rs", &fresh.text);
    assert!(base_file.same_code(file(&reparsed_fresh, "src/lib.rs")));

    // 2. Incremental strip against `base` preserves standing comments even after lines
    // shift and strips only newly added or edited production comments.
    let edited = "\
//! Crate doc.

pub fn added_above() -> i32 {
    // Draft hint from bodies.
    42
}

/// Standing doc.
#[doc(hidden)]
pub fn f(x: i32) -> i32 {
    // Standing note.
    // Newly added trap.
    let/*sep*/y = x + 1;
    y
} // Trailing prod note.

#[cfg(test)]
mod tests {
    // Test comment.
    // New test comment stays under Production scope.
    #[test]
    fn t() { assert_eq!(super::f(1), 2); }
}
";
    let edited_code = source("src/lib.rs", edited);
    let edited_file = file(&edited_code, "src/lib.rs");
    let incr = edited_file
        .strip_comments(CommentScope::Production, Some(base_file))
        .unwrap();
    let removed_texts: Vec<&str> = incr.removed.iter().map(|c| &*c.text).collect();
    assert_eq!(
        removed_texts,
        vec!["Draft hint from bodies.", "Newly added trap."]
    );
    assert!(incr.text.contains("//! Crate doc."));
    assert!(incr.text.contains("/// Standing doc."));
    assert!(incr.text.contains("// Standing note."));
    assert!(
        incr.text
            .contains("// New test comment stays under Production scope.")
    );
    assert!(!incr.text.contains("Draft hint from bodies."));
    assert!(!incr.text.contains("Newly added trap."));
    let reparsed_incr = source("src/lib.rs", &incr.text);
    assert!(edited_file.same_code(file(&reparsed_incr, "src/lib.rs")));

    // 3. CommentScope::All strips test comments too.
    let all = base_file.strip_comments(CommentScope::All, None).unwrap();
    assert!(!all.text.contains("Test comment."));
    assert!(all.removed.iter().any(|c| c.in_test));
    let reparsed_all = source("src/lib.rs", &all.text);
    assert!(base_file.same_code(file(&reparsed_all, "src/lib.rs")));
}

#[test]
fn rust_slices_guard_bodies_parse_errors_tuples_macros_and_test_placement() {
    // 1. #[cfg(test)] inside a production function body must change Production.
    let fn_base = "pub fn bump(x: i64) -> i64 { x + 1 }\n";
    let fn_mut = "pub fn bump(x: i64) -> i64 { #[cfg(test)] let _ = 0; x + 1 }\n";
    let c1 = source("src/lib.rs", fn_base);
    let c2 = source("src/lib.rs", fn_mut);
    assert!(!file(&c1, "src/lib.rs").same_slice(file(&c2, "src/lib.rs"), SourceSlice::Production));

    // 2. Parse errors inside doc attrs, block comments, or string literals fail Production equality.
    let valid = source("src/lib.rs", "pub fn f() {}\n");
    for (label, bad) in [
        ("unclosed doc attr", "#[doc = \"x\"\npub fn f() {}\n"),
        ("unterminated block comment", "pub fn f() {}\n/* open\n"),
    ] {
        let broken = source("src/lib.rs", bad);
        assert!(
            !file(&valid, "src/lib.rs")
                .same_slice(file(&broken, "src/lib.rs"), SourceSlice::Production),
            "{label} must fail same_slice(Production)"
        );
    }
    let bad_str_a = source("src/lib.rs", "pub fn f() { let _ = \"open; }\n");
    let bad_str_b = source("src/lib.rs", "// c\npub fn f() { let _ = \"open; }\n");
    assert!(
        !file(&bad_str_a, "src/lib.rs")
            .same_slice(file(&bad_str_b, "src/lib.rs"), SourceSlice::Production),
        "unterminated string must fail same_slice(Production)"
    );

    // 3. Trailing-comma allowlist preserves macros and 1-tuples, normalizes multi-tuples/match/generics.
    for (label, left, right) in [
        (
            "macro 1-tuple",
            "fn f() { let _ = vec![(1,)]; }\n",
            "fn f() { let _ = vec![(1)]; }\n",
        ),
        (
            "macro_rules pattern",
            "macro_rules! m { ($x:expr,) => { 1 }; }\n",
            "macro_rules! m { ($x:expr) => { 1 }; }\n",
        ),
        (
            "wildcard 1-tuple",
            "fn f(t: (i32,)) { let (_,) = t; }\n",
            "fn f(t: (i32,)) { let (_) = t; }\n",
        ),
        (
            "attributed 1-tuple",
            "fn f(x: i32) { let _ = (#[allow(unused)] x,); }\n",
            "fn f(x: i32) { let _ = (#[allow(unused)] x); }\n",
        ),
    ] {
        let a = source("src/lib.rs", left);
        let b = source("src/lib.rs", right);
        assert!(
            !file(&a, "src/lib.rs").same_slice(file(&b, "src/lib.rs"), SourceSlice::Production),
            "{label} must stay distinct"
        );
    }
    for (label, left, right) in [
        (
            "2-tuple wildcard pattern",
            "fn f(t: (i32, i32)) { let (_, x,) = t; let _ = x; }\n",
            "fn f(t: (i32, i32)) { let (_, x) = t; let _ = x; }\n",
        ),
        (
            "last match arm",
            "fn f(x: i32) -> i32 { match x { 0 => 1, _ => 2, } }\n",
            "fn f(x: i32) -> i32 { match x { 0 => 1, _ => 2 } }\n",
        ),
        (
            "generics and where",
            "fn f<T,>(x: T) -> T where T: Copy, { x }\n",
            "fn f<T>(x: T) -> T where T: Copy { x }\n",
        ),
    ] {
        let a = source("src/lib.rs", left);
        let b = source("src/lib.rs", right);
        assert!(
            file(&a, "src/lib.rs").same_slice(file(&b, "src/lib.rs"), SourceSlice::Production),
            "{label} must normalize equal"
        );
    }

    // 4. Identical text under src/ vs tests/ differs on Production slice.
    let same_txt = "pub fn helper() -> i32 { 1 }\n";
    let both = reading(&[("src/a.rs", same_txt), ("tests/a.rs", same_txt)]);
    both.read(&path("src/a.rs")).unwrap();
    both.read(&path("tests/a.rs")).unwrap();
    assert!(
        !file(&both, "src/a.rs").same_slice(file(&both, "tests/a.rs"), SourceSlice::Production)
    );

    // 5. `same_production_comments` catches edits to production doc comments and `#[doc = "..."]`
    //    while ignoring comments inside `#[cfg(test)]`.
    let prod_doc_base = "/// Prod doc.\n#[doc = \"extra\"]\npub fn f() -> i32 { 1 }\n#[cfg(test)]\nmod t {\n    // test note\n    #[test] fn ok() {}\n}\n";
    let prod_doc_test_comment = "/// Prod doc.\n#[doc = \"extra\"]\npub fn f() -> i32 { 1 }\n#[cfg(test)]\nmod t {\n    // changed test note\n    #[test] fn ok() {}\n}\n";
    let prod_doc_edited = "/// Changed doc.\n#[doc = \"extra\"]\npub fn f() -> i32 { 1 }\n#[cfg(test)]\nmod t {\n    // test note\n    #[test] fn ok() {}\n}\n";
    let prod_doc_attr_dropped = "/// Prod doc.\npub fn f() -> i32 { 1 }\n#[cfg(test)]\nmod t {\n    // test note\n    #[test] fn ok() {}\n}\n";
    let doc_base = source("src/lib.rs", prod_doc_base);
    let doc_test_comment = source("src/lib.rs", prod_doc_test_comment);
    let doc_edited = source("src/lib.rs", prod_doc_edited);
    let doc_dropped = source("src/lib.rs", prod_doc_attr_dropped);
    assert!(
        file(&doc_base, "src/lib.rs")
            .same_production_comments(file(&doc_test_comment, "src/lib.rs"))
    );
    assert!(
        !file(&doc_base, "src/lib.rs").same_production_comments(file(&doc_edited, "src/lib.rs"))
    );
    assert!(
        !file(&doc_base, "src/lib.rs").same_production_comments(file(&doc_dropped, "src/lib.rs"))
    );
}

#[test]
fn strip_comments_handles_headers_doc_attrs_anchors_and_scope() {
    // 1. Header comment before //! and #![...] stays in source order and is stripped.
    let header_src =
        "// fair-skeleton-stub\n//! Crate doc.\n#![forbid(unsafe_code)]\n#[cfg(test)]\nmod t {}\n";
    let header_code = source("src/lib.rs", header_src);
    let header_stripped = file(&header_code, "src/lib.rs")
        .strip_comments(CommentScope::Production, None)
        .unwrap();
    let texts: Vec<&str> = header_stripped.removed.iter().map(|c| &*c.text).collect();
    assert_eq!(texts, vec!["fair-skeleton-stub", "Crate doc."]);
    assert!(!header_stripped.text.contains("fair-skeleton-stub"));
    assert!(!header_stripped.text.contains("Crate doc."));
    assert!(header_stripped.text.contains("#![forbid(unsafe_code)]"));

    // 2. Comment inside #[doc /* note */ = "hello"] classifies as doc attr cleanly.
    let attr_src = "#[doc /* note */ = \"hello\"]\npub fn f() {}\n";
    let attr_code = source("src/lib.rs", attr_src);
    let attr_stripped = file(&attr_code, "src/lib.rs")
        .strip_comments(CommentScope::Production, None)
        .unwrap();
    assert!(!attr_stripped.text.contains("doc"));
    let attr_reparsed = source("src/lib.rs", &attr_stripped.text);
    assert!(file(&attr_code, "src/lib.rs").same_code(file(&attr_reparsed, "src/lib.rs")));

    // 3. Outer doc on same line as preceding #[cfg(test)] mod attaches forward to prod item.
    let fwd_src = "#[cfg(test)] mod t {} /// Prod doc\npub fn prod() {}\n";
    let fwd_code = source("src/lib.rs", fwd_src);
    let fwd_stripped = file(&fwd_code, "src/lib.rs")
        .strip_comments(CommentScope::Production, None)
        .unwrap();
    assert!(!fwd_stripped.text.contains("Prod doc"));

    // 4. Test comments do not mask newly added prod comments at the same anchor, and field commas preserve anchors.
    let base_src = "pub struct S { pub a: i32, // note\n pub b: i32,\n}\n#[cfg(test)]\nuse std::fmt; // shared\n";
    let edit_src = "pub struct S { pub a: i32, // note\n pub b: i32, // note\n}\n#[cfg(test)]\nuse std::fmt; // shared\n// shared\n";
    let base_code = source("src/lib.rs", base_src);
    let edit_code = source("src/lib.rs", edit_src);
    let incr = file(&edit_code, "src/lib.rs")
        .strip_comments(
            CommentScope::Production,
            Some(file(&base_code, "src/lib.rs")),
        )
        .unwrap();
    let incr_texts: Vec<&str> = incr.removed.iter().map(|c| &*c.text).collect();
    assert_eq!(incr_texts, vec!["note", "shared"]);
    assert!(incr.text.contains("pub a: i32, // note"));
    assert!(!incr.text.contains("pub b: i32, // note"));

    // 5. Keyed `since` file returns None instead of silently falling back to fresh strip.
    let json_code = source("data.json", "{}");
    assert_eq!(
        file(&base_code, "src/lib.rs").strip_comments(
            CommentScope::Production,
            Some(file(&json_code, "data.json"))
        ),
        None
    );

    // 6. SourceComment::anchor attaches leading `//` above `fn b` to `b` (not `a`) and leaves
    // file-header comments unanchored (`None`).
    let anchor_src = "// File-level header note\n//! Crate doc\npub fn a() {}\n// Note above b\npub fn b() {\n    // Inside b\n}\n";
    let anchor_code = source("src/lib.rs", anchor_src);
    let anchor_stripped = file(&anchor_code, "src/lib.rs")
        .strip_comments(CommentScope::Production, None)
        .unwrap();
    let pairs: Vec<(Option<&str>, &str)> = anchor_stripped
        .removed
        .iter()
        .map(|c| (c.anchor.as_deref(), &*c.text))
        .collect();
    assert_eq!(
        pairs,
        vec![
            (None, "File-level header note"),
            (None, "Crate doc"),
            (Some("b"), "Note above b"),
            (Some("b"), "Inside b"),
        ]
    );
}

#[test]
fn rust_facts_methods_align_with_fair_derive_and_ignore_comments() {
    let src = r#"
pub enum Kind { A }

#[facts(phrased, of = Kind)]
pub(crate) trait PhrasedFirstFacts {
    const NAME: &'static str;
    const TYPE: /* ; = { < > */ &'static str = /* ; */ "t";
    const MATCH: Option<u8>;
    const GEN: bool;
    const FooBar: usize;
    const ITER: Box<
        // ; = { < >
        dyn Iterator</* ; */ Item = /* > */ u8> /* ; */
    >;
    fn check<'a>(
        // ; = { < >
        input: &'a str, /* ; = { < > */
    ) /* { ; */ -> /* < > */ Option<&'a str> {
        /* ; */ Some(input)
    }
    type Ignored;
    #[cfg(test)]
    const TEST_ONLY_CONST: bool;
}

#[fair_derive::facts(of = crate::Kind, phrased)]
trait QualifiedFacts {
    fn label(/* ; { */) -> &'static str;
}

#[facts(payload_of = Kind)]
trait PayloadFacts {
    fn payload_only(&self) -> bool;
}

#[cfg(test)]
#[facts(of = Kind)]
trait TestTraitFacts {
    const LEAKED: bool;
}
"#;
    let code = source("src/lib.rs", src);
    let methods: Vec<(&str, &str)> = file(&code, "src/lib.rs")
        .facts_methods_for("Kind")
        .map(|m| (&*m.name, &*m.signature))
        .collect();
    assert_eq!(
        methods,
        vec![
            ("name", "fn name(self) -> &'static str"),
            ("type_", "fn type_(self) -> &'static str"),
            ("match_", "fn match_(self) -> Option<u8>"),
            ("gen_", "fn gen_(self) -> bool"),
            ("foo_bar", "fn foo_bar(self) -> usize"),
            ("iter", "fn iter(self) -> Box<dyn Iterator<Item = u8>>"),
            (
                "check",
                "fn check<'a>(self, input: &'a str) -> Option<&'a str>"
            ),
            ("label", "fn label(self) -> &'static str"),
        ]
    );
}

#[test]
fn a_facts_const_reads_as_the_method_the_derive_writes_on_its_type() {
    // Compile and read the same declaration so the real derive names the method.
    macro_rules! example {
        ($($item:item)*) => {
            mod sample { $($item)* }
            const SOURCE: &str = stringify!($($item)*);
        };
    }
    example! {
        use fair_base::Is;
        #[derive(Clone, Copy, PartialEq, Eq, fair_base::Is)]
        #[is(on = Mode, facts = ModeFacts)]
        enum Kind {
            #[is(built)]
            On,
        }
        #[derive(Clone, Copy)]
        pub(crate) struct Mode(Kind);
        #[fair_base::facts(of = self::Mode)]
        pub(crate) trait ModeFacts: Is<Mode> {
            const OF_THE_FILES: bool;
            const TYPE: u8;
        }
        impl ModeFacts for mode::On {
            const OF_THE_FILES: bool = true;
            const TYPE: u8 = 3;
        }
    }
    assert!(sample::Mode::ON.of_the_files());
    assert_eq!(sample::Mode::ON.type_(), 3);
    let code = source("src/lib.rs", SOURCE);
    for (fact, method) in [("OF_THE_FILES", "of_the_files"), ("TYPE", "type_")] {
        let key = owner(&format!("ModeFacts::{fact}"));
        let read: Vec<_> = (code.facts_accessors(&key))
            .map(|(of, accessor)| {
                let Some(crate::ItemShape::Fn(sig)) = accessor.shape() else {
                    panic!("{fact}'s method is no fn");
                };
                (
                    of.last_name(),
                    accessor.name().map(ToString::to_string),
                    accessor.is_public(),
                    sig.has_receiver && sig.params.is_empty(),
                )
            })
            .collect();
        assert_eq!(
            read,
            [("Mode", Some(method.to_owned()), true, true)],
            "{fact}"
        );
    }
    assert!(code.facts_accessors(&owner("Mode")).next().is_none());
}

#[test]
fn strip_cfg_test_handles_block_initializers_and_comparisons() {
    let src = r"pub struct Engine {
    pub live: usize,
    #[cfg(test)]
    counts: std::collections::BTreeMap<String, usize>,
    #[cfg(test)]
    cmp_field: [u8; (1 < 2) as usize],
}

pub struct Tuple(
    pub u32,
    #[cfg(test)]
    pub u64,
    pub u8,
);

pub enum Choice {
    #[cfg(test)]
    TestVariant = (1 < 2) as isize,
    ProdVariant,
}

#[cfg(test)]
const BLOCK_CONST: usize = if true { 1 } else { 2 };

impl Engine {
    pub fn new(a: usize, b: usize) -> Engine {
        #[cfg(test)]
        let _tmp = if a < b { 1 } else { 2 };
        Engine {
            live: 1,
            #[cfg(test)]
            flag: a < b,
            #[cfg(test)]
            counts: std::collections::BTreeMap::new(),
        }
    }

    pub fn match_val(x: u8) -> u8 {
        match x {
            #[cfg(test)]
            0 => 1,
            other => other,
        }
    }
}

pub fn kept_after() {}
";
    let code = source("src/lib.rs", src);
    let stripped = file(&code, "src/lib.rs").strip_cfg_test().unwrap();
    assert_eq!(stripped.lines().count(), src.lines().count());
    for forbidden in [
        "counts:",
        "cmp_field",
        "pub u64",
        "TestVariant",
        "BLOCK_CONST",
        "else { 2 };",
        "_tmp",
        "flag: a < b",
        "0 => 1",
    ] {
        assert!(
            !stripped.contains(forbidden),
            "leaked `{forbidden}`:\n{stripped}"
        );
    }
    for expected in [
        "pub live: usize,",
        "pub u32,",
        "pub u8,",
        "ProdVariant,",
        "live: 1,",
        "other => other,",
        "pub fn kept_after() {}",
    ] {
        assert!(
            stripped.contains(expected),
            "lost `{expected}`:\n{stripped}"
        );
    }
    let reparsed = source("src/lib.rs", &stripped);
    assert!(
        !file(&reparsed, "src/lib.rs")
            .items()
            .unwrap()
            .has_parse_error(),
        "stripped output had parse errors:\n{stripped}"
    );
}

#[test]
fn strip_cfg_test_handles_inner_attrs_stacked_attrs_and_compounds() {
    let src = r#"#[cfg(all(test, unix))]
static COMPOUND_TEST: usize = { let a = 1; a };

#[cfg(not(test))]
pub const PROD_ONLY: usize = 7;

#[cfg(any(test, feature = "testing"))]
pub const SHARED_FEATURE: usize = 9;

#[derive(Debug)]
#[cfg(test)]
struct StackedAttrTest;

mod inner_test_mod {
    #![cfg(test)]
    pub fn hidden() {}
}

pub fn kept() {}
"#;
    let code = source("src/lib.rs", src);
    let stripped = file(&code, "src/lib.rs").strip_cfg_test().unwrap();
    assert_eq!(stripped.lines().count(), src.lines().count());
    for forbidden in [
        "COMPOUND_TEST",
        "StackedAttrTest",
        "#[derive(Debug)]",
        "inner_test_mod",
        "hidden()",
    ] {
        assert!(
            !stripped.contains(forbidden),
            "leaked `{forbidden}`:\n{stripped}"
        );
    }
    for expected in ["PROD_ONLY", "SHARED_FEATURE", "pub fn kept() {}"] {
        assert!(
            stripped.contains(expected),
            "lost `{expected}`:\n{stripped}"
        );
    }
    let reparsed = source("src/lib.rs", &stripped);
    assert!(
        !file(&reparsed, "src/lib.rs")
            .items()
            .unwrap()
            .has_parse_error(),
        "stripped output had parse errors:\n{stripped}"
    );

    let all_test = "#![cfg(test)]\npub fn only_tests() {}\n";
    let all_code = source("src/lib.rs", all_test);
    let all_stripped = file(&all_code, "src/lib.rs").strip_cfg_test().unwrap();
    assert_eq!(all_stripped.trim(), "");
    assert_eq!(all_stripped.lines().count(), all_test.lines().count());
}

#[test]
fn macro_export_outer_doc_and_proc_macro_exports_avoid_hand_lexing_bugs() {
    let src = r#"
//! Module inner doc must not attach to the first item.

/// Doc on earlier struct.
#[derive(Debug)]
pub struct Earlier;

// see [Foo]
pub struct UndocumentedTarget;

/// Doc on documented target.
#[allow(
    clippy::too_many_lines,
    reason = "multi-line attr"
)]
// see [Bar]
pub struct DocumentedTarget;

struct WithCfgTestField {
    #[cfg(test)]
    f: u32,
}

enum WithCfgTestVariant {
    #[cfg(test)]
    TestOnly(u32),
    Live,
}

/// Builds a live macro.
#[macro_export]
macro_rules! after_cfg_test_members {
    () => {};
}

// see [Baz]
#[macro_export]
macro_rules! undoc_macro {
    () => {};
}

macro_rules! outer_generator {
    () => {
        /// Generated exported macro doc.
        #[macro_export]
        macro_rules! generated_export {
            () => {};
        }
    };
}

/// Derives `Is`.
#[proc_macro_derive(Is, attributes(is))]
pub fn derive_is() {}

// see [Qux]
#[proc_macro_attribute]
pub fn undoc_attr() {}
"#;
    let code = source("src/lib.rs", src);
    let rf = file(&code, "src/lib.rs");
    let items = rf.items().unwrap();

    let doc_of = |name: &str| {
        items
            .every()
            .find(|item| item.name().is_some_and(|n| n.to_string() == name))
            .and_then(|item| item.doc().map(str::to_owned))
    };
    assert_eq!(doc_of("Earlier").as_deref(), Some("Doc on earlier struct."));
    assert_eq!(doc_of("UndocumentedTarget"), None);
    assert_eq!(
        doc_of("DocumentedTarget").as_deref(),
        Some("Doc on documented target.")
    );

    let exported_macros: Vec<(String, Option<String>)> = items
        .every()
        .filter(|item| !item.test() && item.is_macro_export())
        .map(|item| {
            (
                item.name().unwrap().to_string(),
                item.doc().map(str::to_owned),
            )
        })
        .collect();
    assert_eq!(
        exported_macros,
        vec![
            (
                "after_cfg_test_members".to_owned(),
                Some("Builds a live macro.".to_owned())
            ),
            ("undoc_macro".to_owned(), None),
            (
                "generated_export".to_owned(),
                Some("Generated exported macro doc.".to_owned())
            ),
        ]
    );

    let proc_macros: Vec<(&str, bool, Option<&str>)> = rf
        .proc_macro_exports()
        .iter()
        .map(|p| (&*p.name, p.has_helper_attrs, p.doc.as_deref()))
        .collect();
    assert_eq!(
        proc_macros,
        vec![
            ("Is", true, Some("Derives `Is`.")),
            ("undoc_attr", false, None),
        ]
    );
}

#[test]
fn imports_are_each_name_a_texts_use_items_bind_wherever_they_stand() {
    let src = "extern crate alpha as first;
use alpha::Pair;
use alpha::{nested::{self as inner}, Other as _, glob::*};
fn main() {
    use ::alpha::deep::Leaf as Renamed;
    let _ = Pair { left: true };
}
";
    let mut imports: Vec<(String, Option<String>)> = (reading(&[]).imports(src).into_iter())
        .map(|import| (import.path.join("::"), import.name))
        .collect();
    imports.sort();
    let bound = |path: &str, name: Option<&str>| (path.to_owned(), name.map(str::to_owned));
    assert_eq!(
        imports,
        vec![
            bound("::::alpha", Some("first")),
            bound("::::alpha::deep::Leaf", Some("Renamed")),
            bound("alpha::Other", Some("_")),
            bound("alpha::Pair", Some("Pair")),
            bound("alpha::glob", None),
            bound("alpha::nested", Some("inner")),
        ]
    );
}

/// clap's derives print an outer doc comment as the command line's help, so it is code: an edit
/// of one moves Production and no strip removes it, while other comments stay comments.
#[test]
fn a_doc_comment_a_clap_derive_prints_is_code() {
    let base = "\
/// The tool.
#[derive(clap::Parser)]
struct Cli {
    /// The deployment to act on.
    #[arg(long)]
    env: String,
    // A note.
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Lists the jobs.
    List {
        /// The most to list.
        limit: u32,
    },
}

#[derive(Clone, ValueEnum)]
enum Output {
    /** One line each. */
    Text,
    #[doc = \"One object.\"]
    Json,
}

/// A plain record.
#[derive(Clone)]
struct Plain {
    /// A plain field.
    held: u32,
}
";
    let base_code = source("src/lib.rs", base);
    let base_file = file(&base_code, "src/lib.rs");

    let help = [
        "/// The tool.\n",
        "    /// The deployment to act on.\n",
        "    /// Lists the jobs.\n",
        "        /// The most to list.\n",
        "    /** One line each. */\n",
        "    #[doc = \"One object.\"]\n",
    ];
    for line in help {
        assert!(base.contains(line), "{line}");
        let removed = source("src/lib.rs", &base.replace(line, ""));
        assert!(
            !base_file.same_code(file(&removed, "src/lib.rs")),
            "removing {line:?} must change the code"
        );
    }
    let reworded = source(
        "src/lib.rs",
        &base.replace("Lists the jobs.", "Shows the jobs."),
    );
    assert!(!base_file.same_code(file(&reworded, "src/lib.rs")));

    let comments = base
        .replace("    // A note.\n", "")
        .replace("/// A plain record.\n", "")
        .replace("    /// A plain field.\n", "");
    let without = source("src/lib.rs", &comments);
    assert!(base_file.same_code(file(&without, "src/lib.rs")));

    let stripped = base_file.strip_comments(CommentScope::All, None).unwrap();
    assert_eq!(stripped.text, comments);
    assert_eq!(stripped.removed.len(), 3);
}

#[test]
fn clap_help_docs_slice_separates_help_prose_from_executable_logic() {
    let base = "\
/// Manage jobs from the command line.
#[derive(clap::Parser)]
#[command(name = \"jobs\")]
struct Cli {
    /// Target environment.
    #[arg(long, short = 'e')]
    env: String,
    #[command(subcommand)]
    command: Command,
}

#[derive(clap::Subcommand)]
enum Command {
    /// List queued jobs.
    List {
        /// Maximum jobs to print.
        #[arg(long, default_value_t = 20)]
        limit: u32,
    },
}
";
    let polished = "\
/// Inspect and control queued jobs.
#[derive(clap::Parser)]
#[command(name = \"jobs\", after_help = \"Examples:\\n  jobs --env prod list\")]
struct Cli {
    /// Deployment environment name.
    #[arg(long, short = 'e', long_help = \"Deployment environment name (for example staging or prod).\")]
    env: String,
    #[command(subcommand)]
    command: Command,
}

#[derive(clap::Subcommand)]
enum Command {
    /// Print queued and running jobs.
    List {
        /// Maximum number of jobs to return.
        #[arg(long, default_value_t = 20)]
        limit: u32,
    },
}
";
    let changed_flag = base.replace("short = 'e'", "short = 't'");
    let plain_lib = "/// A helper.\npub fn add(a: i32, b: i32) -> i32 { a + b }\n";

    let base_code = source("src/lib.rs", base);
    let polished_code = source("src/lib.rs", polished);
    let flag_code = source("src/lib.rs", &changed_flag);
    let plain_code = source("src/lib.rs", plain_lib);

    let base_file = file(&base_code, "src/lib.rs");
    let polished_file = file(&polished_code, "src/lib.rs");
    let flag_file = file(&flag_code, "src/lib.rs");
    let plain_file = file(&plain_code, "src/lib.rs");

    assert!(base_file.has_clap_cli());
    assert!(!plain_file.has_clap_cli());
    assert_eq!(plain_file.clap_help(), []);
    assert!(
        polished_file
            .clap_help()
            .iter()
            .any(|h| h.kind.as_ref() == "after_help")
    );
    assert!(
        polished_file
            .clap_help()
            .iter()
            .any(|h| h.kind.as_ref() == "long_help")
    );

    // Polishing help docs and adding help attributes keeps Logic identical, moves HelpDocs and Production.
    assert!(base_file.same_non_help_code(polished_file));
    assert!(!base_file.same_code(polished_file));
    assert!(!base_file.same_slice(polished_file, SourceSlice::HelpDocs));

    // Changing a short flag changes executable Logic.
    assert!(!base_file.same_non_help_code(flag_file));
}
