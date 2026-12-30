//! Integration tests covering `fair-code` bug fixes, rustc body analysis, shared caching,
//! manifest glob/workspace/dependency editing, and structural shape invariants.

#![allow(clippy::unwrap_used, reason = "integration tests assert loudly")]

use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU32;
use std::sync::Arc;

use fair_base::{BlobId, CrateName, DirName, Files, RepoDir, RepoPath, Sink, Unreadable};
use fair_code::{
    Blobs, CodeBodies, CodeFiles, CodeIndex, CodeLanguage, CodeSignature, CodeType, InPackage,
    ItemKey, ItemShape, Manifest, ManifestText, Outside, ReadFiles, Scip, every_build_dir,
};
use fair_facts::{
    ArgFrom, ArgPlace, CallBlock, CallFact, CallPaths, Compile, DefPath, FieldStep, FnBody,
    ItemRef, LiftCompile, LiftIndex, ParamPath, Pos, Segment,
};
use fair_form::{Fault, Format, Print, Printout, Raw};

struct PlainText(String);

impl Format for PlainText {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<PlainText, Fault> {
        Ok(PlainText(raw.text()?.to_owned()))
    }
}

fn printed_text(value: &impl Print) -> String {
    let mut bytes = Vec::new();
    Printout::of(value).unwrap().write_to(&mut bytes).unwrap();
    PlainText::read_bytes(&bytes).unwrap().0
}

fn rp(text: &str) -> RepoPath {
    text.parse::<RepoPath>().unwrap()
}

fn rd(text: &str) -> RepoDir {
    RepoDir::TOP.resolve(text).unwrap()
}

fn cn(text: &str) -> CrateName {
    text.parse::<CrateName>().unwrap()
}

fn nz(n: u32) -> NonZeroU32 {
    NonZeroU32::new(n).unwrap()
}

/// Deterministic in-memory `Files` + `Blobs` fixture keyed by content hash.
struct MemBlobs {
    files: BTreeMap<RepoPath, Vec<u8>>,
}

impl MemBlobs {
    fn from_texts(entries: &[(&str, &str)]) -> Arc<MemBlobs> {
        let files = entries
            .iter()
            .map(|(p, t)| (rp(p), t.as_bytes().to_vec()))
            .collect();
        Arc::new(MemBlobs { files })
    }

    fn blob_of(bytes: &[u8]) -> BlobId {
        let mut raw = [0u8; 20];
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for &b in bytes {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        raw[..8].copy_from_slice(&h.to_le_bytes());
        let len_bytes = (bytes.len() as u64).to_le_bytes();
        raw[8..16].copy_from_slice(&len_bytes);
        BlobId::from_bytes(raw)
    }
}

impl Files for MemBlobs {
    fn open(&self, at: &RepoPath, into: &mut Sink<'_>) -> Result<bool, Unreadable> {
        let Some(bytes) = self.files.get(at) else {
            return Ok(false);
        };
        into.take(bytes);
        Ok(true)
    }

    fn paths(&self, dir: &RepoDir) -> Result<Vec<RepoPath>, Unreadable> {
        Ok(dir.within(&self.files).map(|(p, _)| p.clone()).collect())
    }

    fn is_file(&self, at: &RepoPath) -> Result<bool, Unreadable> {
        Ok(self.files.contains_key(at))
    }

    fn is_dir(&self, dir: &RepoDir) -> Result<bool, Unreadable> {
        Ok(dir.within(&self.files).next().is_some())
    }
}

impl Blobs for MemBlobs {
    fn blob(&self, path: &RepoPath) -> Result<Option<BlobId>, Unreadable> {
        Ok(self.files.get(path).map(|b| MemBlobs::blob_of(b)))
    }
}

fn sample_lift(lib: &RepoPath) -> LiftIndex {
    let item_ref = |path: &str, line: u32, col: u32| ItemRef::Repository {
        krate: cn("demo"),
        path: DefPath::from(path),
        at: Pos {
            file: lib.clone(),
            line: nz(line),
            col: nz(col),
        },
    };
    let touch_ref = item_ref("Bag::touch", 10, 12);
    let bump_ref = item_ref("Bag::bump", 14, 8);
    let noop_ref = item_ref("Bag::noop", 18, 12);
    let caller_ref = item_ref("Bag::caller", 20, 12);
    let mut_self_call = |to: ItemRef| CallFact {
        to,
        trait_item: None,
        paths: CallPaths::Always,
        callee_paths: CallPaths::Always,
        tried: false,
        takes_self: true,
        args: vec![Some(ArgFrom {
            place: ArgPlace::Exact(ParamPath {
                param: 0,
                fields: Vec::new(),
            }),
            lent_mut: true,
        })],
    };
    let single_block = || {
        vec![CallBlock {
            call: Some(0),
            returns: true,
            residual: false,
            next: Vec::new(),
        }]
    };
    LiftIndex {
        compiles: vec![LiftCompile {
            compile: Compile::Prod,
            names: Vec::new(),
            implements: Vec::new(),
            impls: Vec::new(),
            bodies: vec![
                FnBody {
                    owner: bump_ref.clone(),
                    calls: Vec::new(),
                    blocks: Vec::new(),
                    writes: vec![ParamPath {
                        param: 0,
                        fields: vec![FieldStep::Named(Segment::from("count"))],
                    }],
                },
                FnBody {
                    owner: touch_ref.clone(),
                    calls: vec![mut_self_call(bump_ref)],
                    blocks: single_block(),
                    writes: Vec::new(),
                },
                FnBody {
                    owner: noop_ref,
                    calls: Vec::new(),
                    blocks: Vec::new(),
                    writes: Vec::new(),
                },
                FnBody {
                    owner: caller_ref,
                    calls: vec![mut_self_call(touch_ref)],
                    blocks: single_block(),
                    writes: Vec::new(),
                },
            ],
            paths: Vec::new(),
        }],
    }
}

fn backwards(count: usize, one: &(dyn Fn(usize) + Sync)) {
    (0..count).rev().for_each(one);
}

#[test]
fn files_read_side_by_side_are_the_ones_read_one_by_one() {
    let texts = [
        (
            "Cargo.toml",
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
        ),
        (
            "src/lib.rs",
            "#[macro_use] mod made;\nmod unread;\nmake!(First);\npub fn whole() {}\n",
        ),
        (
            "src/made.rs",
            "macro_rules! make { ($name:ident) => { pub struct $name; } }\n",
        ),
        ("src/unread.rs", "pub fn (\n"),
        ("data.toml", "[a]\nb = 1\n"),
    ];
    let paths = || {
        let there = texts.iter().map(|(path, _)| *path);
        there.chain(["src/gone.rs"]).map(rp)
    };
    let of = |code: &CodeFiles| -> Vec<String> {
        paths()
            .map(|path| {
                let read = code.read(&path).map(|file| {
                    file.map(|file| {
                        let items = file.items().map(|items| {
                            let named = items.every().filter_map(|item| item.symbol());
                            named.map(ToString::to_string).collect::<Vec<_>>()
                        });
                        (file.is_skeleton_stub(), items)
                    })
                });
                format!("{path}: {read:?}")
            })
            .collect()
    };
    let one_by_one = of(&CodeFiles::shared(
        MemBlobs::from_texts(&texts),
        &ReadFiles::default(),
    ));
    let store = ReadFiles::default();
    for _ in 0..2 {
        let code = CodeFiles::shared(MemBlobs::from_texts(&texts), &store);
        code.read_each(paths(), backwards);
        assert!(code.file(&rp("src/lib.rs")).is_some(), "it is held");
        assert_eq!(of(&code), one_by_one);
    }
}

#[test]
fn conditional_fields_keep_their_declared_visibility() {
    let files = MemBlobs::from_texts(&[(
        "src/lib.rs",
        "pub struct Named { #[cfg(any())] pub bit: bool, fixed: bool }
         pub struct Pair(#[cfg_attr(all(), cfg(any()))] pub bool, bool);",
    )]);
    let code = CodeFiles::shared(files, &ReadFiles::default());
    let file = code.read(&rp("src/lib.rs")).unwrap().unwrap();
    let items: Vec<_> = file.items().unwrap().declared().collect();
    assert_eq!(items.len(), 2);
    for item in items {
        let [optional, fixed] = item.shape().unwrap().fields() else {
            panic!("missing field");
        };
        assert!(optional.is_public);
        assert!(optional.unconditional_type().is_none());
        assert!(!fixed.is_public);
        assert!(fixed.unconditional_type().is_some());
    }
}

#[test]
fn a_slice_of_arrays_keeps_the_element_path_and_distinguishes_the_lengths() {
    let files = MemBlobs::from_texts(&[(
        "src/lib.rs",
        "pub type Rows<const N: usize> = [[Entry; N]];",
    )]);
    let code = CodeFiles::shared(files, &ReadFiles::default());
    let file = code.read(&rp("src/lib.rs")).unwrap().unwrap();
    let alias = file.items().unwrap().every().next().unwrap();
    let Some(ItemShape::Alias { to, .. }) = alias.shape() else {
        panic!("expected the Rows alias");
    };
    let CodeType::Slice { of, fixed: false } = to else {
        panic!("expected a slice");
    };
    assert!(matches!(**of, CodeType::Slice { fixed: true, .. }));
    let paths = to.paths();
    assert_eq!(paths.len(), 1);
    assert_eq!(paths[0].last_name(), "Entry");
}

#[test]
fn borrowing_fields_requires_a_struct_with_known_alignment() {
    let files = MemBlobs::from_texts(&[(
        "src/lib.rs",
        "pub struct Ordinary { value: u32 }
         #[repr(C)] pub struct Aligned { value: u32 }
         #[repr(C, packed(2))] pub struct Tight { value: u32 }
         #[r#repr(r#packed)] pub struct Raw { value: u32 }
         #[cfg_attr(test, repr(packed))] pub struct Conditional { value: u32 }
         pub union Overlap { value: u32 }",
    )]);
    let code = CodeFiles::shared(files, &ReadFiles::default());
    let file = code.read(&rp("src/lib.rs")).unwrap().unwrap();
    let borrowable: Vec<_> = file
        .items()
        .unwrap()
        .declared()
        .filter(|item| item.can_borrow_fields())
        .map(|item| item.name().unwrap().to_string())
        .collect();
    assert_eq!(borrowable, ["Ordinary", "Aligned"]);
}

#[test]
fn generic_declarations_include_defaults_and_lifetimes() {
    let files = MemBlobs::from_texts(&[(
        "src/lib.rs",
        "pub struct Card<T = Token>(T);
         pub enum Row<const N: usize = 2> { Cells([bool; N]) }
         pub struct Borrowed<'a>(&'a Token);
         pub struct Token;
         pub enum Choice { Pick(Card) }",
    )]);
    let code = CodeFiles::shared(files, &ReadFiles::default());
    let file = code.read(&rp("src/lib.rs")).unwrap().unwrap();
    let generic: Vec<_> = file
        .items()
        .unwrap()
        .declared()
        .filter(|item| item.has_generic_parameters())
        .map(|item| item.name().unwrap().to_string())
        .collect();
    assert_eq!(generic, ["Card", "Row", "Borrowed"]);
}

#[test]
fn type_arguments_alone_cannot_prove_a_const_or_lifetime_specialization() {
    let files = MemBlobs::from_texts(&[(
        "src/lib.rs",
        "pub type Inputs = (Ticket<1>, Ticket<{ 1 + 1 }>, Borrowed<'static>, Holder<Entry>);",
    )]);
    let code = CodeFiles::shared(files, &ReadFiles::default());
    let file = code.read(&rp("src/lib.rs")).unwrap().unwrap();
    let alias = file.items().unwrap().declared().next().unwrap();
    let Some(ItemShape::Alias { to, .. }) = alias.shape() else {
        panic!("expected the Inputs alias");
    };
    let paths = to.paths();
    let [literal, computed, borrowed, holder, entry] = paths.as_slice() else {
        panic!("expected three specializations and a nested type");
    };
    for path in [literal, computed, borrowed] {
        assert_eq!(path.args(), []);
        assert!(path.known_arguments().is_none());
    }
    assert_eq!(holder.known_arguments().unwrap().len(), 1);
    assert_eq!(entry.known_arguments().unwrap(), []);
}

/// The file of a crate whose `Bag::bump` alone writes, its index, and each function's key and signature by its name.
fn bag() -> (
    RepoPath,
    CodeIndex,
    impl Fn(&str) -> (ItemKey, CodeSignature),
) {
    let src = r"pub trait Store {
    fn push(&mut self, value: u32);
}

pub struct Bag {
    count: u32,
}

impl Bag {
    pub fn touch(&mut self) {
        self.bump();
    }

    fn bump(&mut self) {
        self.count += 1;
    }

    pub fn noop(&mut self) {}

    pub fn caller(&mut self) {
        self.touch();
    }
}
";
    let store = ReadFiles::default();
    let files = MemBlobs::from_texts(&[
        (
            "Cargo.toml",
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
        ),
        ("src/lib.rs", src),
    ]);
    let code = CodeFiles::shared(files, &store);
    let lib = rp("src/lib.rs");
    let index = CodeLanguage::RUST
        .index(&code, std::slice::from_ref(&lib))
        .unwrap();
    let at = lib.clone();
    let named = move |sym: &str| {
        let items = code.file(&at).unwrap().items().unwrap();
        let item = (items.every())
            .find(|it| it.symbol().is_some_and(|s| s.to_string() == sym))
            .unwrap();
        let ItemShape::Fn(sig) = item.shape().unwrap() else {
            panic!("expected fn shape for {sym}");
        };
        let key = ItemKey::new(at.clone(), item.symbol().unwrap().clone());
        (key, sig.clone())
    };
    (lib, index, named)
}

#[test]
fn compiled_bodies_writes_unbodied_trait_method_and_closed_mut_propagation() {
    let (lib, index, named) = bag();
    let (push_key, push_sig) = named("Store::push");
    let (touch_key, touch_sig) = named("Bag::touch");
    let (bump_key, bump_sig) = named("Bag::bump");
    let (noop_key, noop_sig) = named("Bag::noop");
    let (caller_key, _) = named("Bag::caller");

    let lift = sample_lift(&lib);
    let joined = index.joined(Outside::Rustc(&lift));
    let bodies = joined.bodies();

    assert!(bodies.writes_receiver(&push_key, &push_sig));
    assert!(bodies.writes_receiver(&bump_key, &bump_sig));
    assert!(bodies.writes_receiver(&touch_key, &touch_sig));
    assert!(!bodies.writes_receiver(&noop_key, &noop_sig));

    let CodeBodies::Compiled(compiled) = bodies else {
        panic!("expected CompiledBodies");
    };
    let targets = BTreeSet::from([bump_key.clone()]);
    let (reached, unread) = compiled.reached_calls(&caller_key, &targets, |k| *k == touch_key);
    assert_eq!(unread, []);
    assert_eq!(reached.len(), 1);
    assert_eq!(reached[0].0, &bump_key);
    assert!(reached[0].1.always);

    // A second reading, such as another crate's, that read none of these bodies takes none away.
    let elsewhere = fair_facts::LiftIndex {
        compiles: Vec::new(),
    };
    for (first, second) in [(&lift, &elsewhere), (&elsewhere, &lift)] {
        let twice = (index.joined(Outside::Rustc(first))).joined(Outside::Rustc(second));
        assert!(!twice.bodies().writes_receiver(&noop_key, &noop_sig));
        assert!(twice.bodies().writes_receiver(&bump_key, &bump_sig));
    }

    let empty_scip = Scip::read_bytes(&[]).unwrap();
    let chained = joined.joined(Outside::Scip(&empty_scip));
    assert!(matches!(chained.bodies(), CodeBodies::Compiled(_)));
    assert!(!chained.bodies().writes_receiver(&noop_key, &noop_sig));
    assert!(chained.bodies().writes_receiver(&push_key, &push_sig));
}

#[test]
fn a_write_the_first_reading_found_is_one_of_a_caller_only_the_second_read() {
    let (lib, index, named) = bag();
    let (touch_key, touch_sig) = named("Bag::touch");
    let (noop_key, noop_sig) = named("Bag::noop");
    let (mut writing, mut idle) = (sample_lift(&lib), sample_lift(&lib));
    writing.compiles[0].bodies.truncate(1);
    idle.compiles[0].bodies[0].writes.clear();

    let second = index.joined(Outside::Rustc(&idle));
    assert!(!second.bodies().writes_receiver(&touch_key, &touch_sig));
    let both = (index.joined(Outside::Rustc(&writing))).joined(Outside::Rustc(&idle));
    assert!(both.bodies().writes_receiver(&touch_key, &touch_sig));
    assert!(!both.bodies().writes_receiver(&noop_key, &noop_sig));
}

#[test]
fn a_caller_counts_as_writing_only_until_a_reading_brings_the_body_of_its_callee() {
    let (lib, index, named) = bag();
    let (touch_key, touch_sig) = named("Bag::touch");
    let (mut callers, mut idle) = (sample_lift(&lib), sample_lift(&lib));
    callers.compiles[0].bodies.remove(0);
    idle.compiles[0].bodies[0].writes.clear();

    let first = index.joined(Outside::Rustc(&callers));
    assert!(first.bodies().writes_receiver(&touch_key, &touch_sig));
    let both = first.joined(Outside::Rustc(&idle));
    assert!(!both.bodies().writes_receiver(&touch_key, &touch_sig));
}

#[test]
fn conflicting_inherent_methods_have_no_owner() {
    let store = ReadFiles::default();
    let files = MemBlobs::from_texts(&[
        (
            "Cargo.toml",
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
        ),
        (
            "src/lib.rs",
            "
            mod a { pub struct Token; }
            mod b { pub struct Token; }
            impl a::Token {
                pub fn check(&self) {}
                pub fn make() -> Self { Self }
                pub fn unique(&self) {}
                pub unsafe fn trusted(&self) {}
                pub async fn fetch(&self) {}
                pub fn held(&'static self) {}
                pub fn selected<const N: usize>(&self) {}
                pub fn put(&mut self) {}
                pub fn read(&self, slot: usize) {}
            }
            impl b::Token {
                pub fn check(&self) {}
                pub fn make(&self) {}
            }
        ",
        ),
    ]);
    let code = CodeFiles::shared(files, &store);
    let surface = CodeLanguage::RUST
        .unconditional_surface(&code, &[RepoDir::TOP])
        .unwrap();
    let key = |name: &str| ItemKey::new(rp("src/lib.rs"), name.parse().unwrap());
    assert_eq!(
        surface.carried_type(&key("Token::unique")),
        Some(&key("a::Token"))
    );
    assert_eq!(
        surface.shared_getter_of(&key("Token::unique")),
        Some(&key("a::Token"))
    );
    for method in [
        "check", "make", "trusted", "fetch", "held", "selected", "put", "read",
    ] {
        assert_eq!(
            surface.shared_getter_of(&key(&format!("Token::{method}"))),
            None,
            "{method}"
        );
    }
    for name in ["Token::check", "Token::make"] {
        assert_eq!(surface.carried_type(&key(name)), None);
        assert_eq!(surface.constructor_of(&key(name)), None);
    }
}

#[test]
fn manifest_glob_literal_separator_non_virtual_workspace_and_set_path_deps() {
    let store = ReadFiles::default();
    let files = MemBlobs::from_texts(&[
        (
            "Cargo.toml",
            "[package]\nname = \"root-pkg\"\nversion = \"0.1.0\"\n\n[dependencies]\nhelper = { workspace = true }\n\n[workspace]\nmembers = [\"crates/*\"]\n\n[workspace.dependencies]\nhelper = { path = \"crates/helper\" }\n",
        ),
        (
            "src/lib.rs",
            "pub fn root_fn() -> helper::Item { helper::Item }\n",
        ),
        (
            "crates/helper/Cargo.toml",
            "[package]\nname = \"helper\"\nversion = \"0.1.0\"\n",
        ),
        ("crates/helper/src/lib.rs", "pub struct Item;\n"),
        (
            "crates/helper/nested/Cargo.toml",
            "[package]\nname = \"nested\"\nversion = \"0.1.0\"\n",
        ),
        ("crates/helper/nested/src/lib.rs", "pub struct Deep;\n"),
    ]);
    let code = CodeFiles::shared(files, &store);

    let surface = CodeLanguage::RUST.surface(&code, &[RepoDir::TOP]).unwrap();
    assert!(surface.package(&RepoDir::TOP).is_some());
    assert!(surface.package(&rd("crates/helper")).is_some());
    assert!(surface.package(&rd("crates/helper/nested")).is_none());

    let mut text = ManifestText::read_bytes(
        b"[package]\nname = \"a\"\n\n[dependencies]\nfoo = { workspace = true, features = [\"x\"] }\n",
    )
    .unwrap();
    text.set_path_dependencies(&rd("crates/a"), &[(cn("foo"), rd("crates/foo"))]);
    let rendered = printed_text(&text);
    assert!(!rendered.contains("workspace"), "{rendered}");
    assert!(rendered.contains("path = \"../foo\""), "{rendered}");
    assert!(rendered.contains("features"), "{rendered}");

    let mut empty = ManifestText::empty();
    empty.set_members(&RepoDir::TOP, &[rd("crates/a"), rd("crates/b")]);
    let ws_text = printed_text(&empty);
    assert!(ws_text.contains("crates/a"), "{ws_text}");

    let manifest = Manifest::read_bytes(
        b"[package]\nname = \"m\"\nversion = \"0.1.0\"\n[dependencies]\nserde = \"1\"\ncorp = { version = \"1\", registry = \"internal\" }\nlocal = { path = \"../local\" }\n",
    )
    .unwrap();
    assert_eq!(
        manifest.registry_dependencies(),
        BTreeSet::from([cn("corp")])
    );
}

#[test]
fn raw_identifier_trait_members_referring_items_dedup_fn_bounds_and_empty_inline_mod() {
    let store = ReadFiles::default();
    let files = MemBlobs::from_texts(&[
        (
            "Cargo.toml",
            "[package]\nname = \"edge\"\nversion = \"0.1.0\"\n",
        ),
        (
            "src/lib.rs",
            "pub trait Kinded {\n    fn r#type(&self) -> u8;\n}\n\npub struct Token;\n\nimpl Kinded for Token {\n    fn r#type(&self) -> u8 { 1 }\n}\n\npub struct Runner<F: Fn(u8) -> u8>(pub F);\npub trait SuperFn: FnOnce() {}\n\n#[cfg(test)]\nmod shadow {}\n",
        ),
        ("src/shadow.rs", "pub fn prod_item() {}\n"),
        ("src/broken.rs", "pub fn broken() }\n"),
    ]);
    let code = CodeFiles::shared(files, &store);
    let lib = rp("src/lib.rs");
    let shadow = rp("src/shadow.rs");
    let broken = rp("src/broken.rs");

    let index = CodeLanguage::RUST
        .index(&code, &[lib.clone(), shadow.clone(), broken.clone()])
        .unwrap();

    let lib_file = code.file(&lib).unwrap();
    let items = lib_file.items().unwrap();

    let kinded_item = items
        .declared()
        .find(|it| it.symbol().is_some_and(|s| s.to_string() == "Kinded"))
        .unwrap();
    let kinded_key = ItemKey::new(lib.clone(), kinded_item.symbol().unwrap().clone());
    let referring: Vec<&ItemKey> = index.referring_items(&kinded_key).collect();
    assert_eq!(referring.len(), 1, "impl block should not be duplicated");

    let trait_method = items
        .every()
        .find(|it| {
            it.symbol()
                .is_some_and(|s| s.to_string() == "Kinded::r#type")
        })
        .unwrap();
    let trait_method_key = ItemKey::new(lib.clone(), trait_method.symbol().unwrap().clone());
    let method_impls: Vec<&ItemKey> = index.referring_items(&trait_method_key).collect();
    assert_eq!(method_impls.len(), 1);
    assert_eq!(
        method_impls[0].symbol().to_string(),
        "<Token as Kinded>::r#type"
    );

    let runner = items
        .declared()
        .find(|it| it.symbol().is_some_and(|s| s.to_string() == "Runner"))
        .unwrap();
    let param_debug = format!("{:?}", runner.shape().unwrap().type_params()[0]);
    assert!(param_debug.contains("Fn"), "{param_debug}");
    let super_fn = items
        .declared()
        .find(|it| it.symbol().is_some_and(|s| s.to_string() == "SuperFn"))
        .unwrap();
    assert_eq!(super_fn.shape().unwrap().written_paths(false).len(), 1);

    let shadow_file = code.file(&shadow).unwrap();
    let prod_item = shadow_file
        .items()
        .unwrap()
        .declared()
        .find(|it| it.symbol().is_some_and(|s| s.to_string() == "prod_item"))
        .unwrap();
    assert!(!prod_item.test());

    let broken_file = code.file(&broken).unwrap();
    assert!(broken_file.items().unwrap().has_parse_error());
    assert_eq!(
        printed_text(&broken_file.stub().unwrap()),
        "pub fn broken() }\n"
    );
}

#[test]
fn shared_read_files_cache_reuses_blobs_prunes_and_tracks_in_package() {
    let store = ReadFiles::default();
    let v1: Arc<dyn Blobs + Send + Sync> = MemBlobs::from_texts(&[
        (
            "Cargo.toml",
            "[package]\nname = \"cache-demo\"\nversion = \"0.1.0\"\n",
        ),
        ("src/lib.rs", "pub fn alpha() {}\n"),
    ]);
    let code1 = CodeFiles::shared(Arc::clone(&v1), &store);
    let lib = rp("src/lib.rs");
    let _ = code1.read(&lib).unwrap().unwrap();
    let after_first = store.files_read();
    assert!(after_first >= 1);

    let code2 = CodeFiles::shared(Arc::clone(&v1), &store);
    let _ = code2.read(&lib).unwrap().unwrap();
    assert_eq!(store.files_read(), after_first);

    let v2: Arc<dyn Blobs + Send + Sync> = MemBlobs::from_texts(&[
        (
            "Cargo.toml",
            "[package]\nname = \"cache-demo\"\nversion = \"0.1.0\"\n",
        ),
        ("src/lib.rs", "pub fn beta() {}\n"),
    ]);
    let code3 = CodeFiles::shared(v2, &store);
    let _ = code3.read(&lib).unwrap().unwrap();
    assert!(store.files_read() > after_first);

    let empty_tree: BTreeMap<RepoPath, String> = BTreeMap::new();
    store.prune(&empty_tree).unwrap();
    let before_reread = store.files_read();
    let code4 = CodeFiles::shared(v1, &store);
    let _ = code4.read(&lib).unwrap().unwrap();
    assert!(store.files_read() > before_reread, "prune dropped the path");

    let in_pkg = InPackage::within(&RepoDir::TOP, &rp("src/foo/mod.rs")).unwrap();
    assert!(in_pkg.is_rust_source());
    assert_eq!(in_pkg.rust_module().to_string(), "foo");
    assert!(every_build_dir().contains(&fair_base::fixed!(DirName, "target")));
}
