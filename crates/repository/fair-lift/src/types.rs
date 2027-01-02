//! Rust's types as the design writes them. A type of Rust's own library is
//! a type of the language's core, a collection, an optional, a result, the
//! type it holds, or nothing, each found by its whole path. Any other
//! external type is an outside type of its crate, one node for each path,
//! with as many type parameters as the code root's fullest use of it
//! writes, and a type the lift cannot read is an opaque type named for the
//! place it stands.

use std::collections::BTreeMap;

use fair_base::{CrateName, DesignPath, FolderPath, Name, NodePath};
use fair_code::{
    CodeFiles, CodeIdent, CodePath, CodeSurface, CodeType, ExternalName, ItemKey, ItemShape,
    NameCase, Named, TypePath,
};
use fair_lang::{MadeLine, MadeType};

use crate::heads::qualified;
use crate::layout::{Home, outside_folder};
use crate::lifting::Lifting;
use crate::plan::package_dir;
use crate::writer::{StdModule, WriteAt};

/// Where a type is written: the node it stands in, the folder and file of
/// that node, and the slot's name, which names a type the lift writes for
/// a type it cannot read.
#[derive(Clone)]
pub(crate) struct TypeAt {
    /// The item whose shape holds the type, which resolves its paths.
    pub(crate) at: ItemKey,
    pub(crate) folder: FolderPath,
    /// The file of the node and how far in it stands, which an opaque type made for it shares.
    pub(crate) node: WriteAt,
    pub(crate) slot: String,
    /// Whether a type parameter has no place to be declared, as in an op.
    pub(crate) op: bool,
    /// What `Self` is there: an impl's type, or a trait's value record.
    pub(crate) own: Option<MadeType>,
}

impl TypeAt {
    /// The place of the node `name` of the item `at`, at `home`.
    pub(crate) fn of(at: &ItemKey, home: &Home, name: &Name) -> TypeAt {
        TypeAt {
            at: at.clone(),
            folder: home.node.file.folder().clone(),
            node: home.node.clone(),
            slot: name.to_string(),
            op: false,
            own: None,
        }
    }

    /// The place of its slot `slot`.
    pub(crate) fn slot(&self, slot: &str) -> TypeAt {
        TypeAt {
            slot: format!("{}_{slot}", self.slot),
            ..self.clone()
        }
    }

    /// The same place, its paths resolved from the item `at`.
    pub(crate) fn from(&self, at: &ItemKey) -> TypeAt {
        TypeAt {
            at: at.clone(),
            ..self.clone()
        }
    }
}

/// The node of std's core named `name`, which every file sees.
pub(crate) fn core_name(name: Name) -> NodePath {
    NodePath::under([], name)
}

/// The `std.paths.path` type, as a file importing `std.paths` names it.
pub(crate) fn std_path_type() -> MadeType {
    MadeType::named(NodePath::under(
        [StdModule::Paths.name()],
        fair_base::fixed!(Name, "path"),
    ))
}

/// A scalar type of the language's core.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Scalar {
    Int,
    Ratio,
    Bool,
    Text,
    Duration,
    Time,
}

impl Scalar {
    /// The type, as the design names it.
    pub(crate) fn made(self) -> MadeType {
        MadeType::named(core_name(match self {
            Scalar::Int => fair_base::fixed!(Name, "int"),
            Scalar::Ratio => fair_base::fixed!(Name, "ratio"),
            Scalar::Bool => fair_base::fixed!(Name, "bool"),
            Scalar::Text => fair_base::fixed!(Name, "text"),
            Scalar::Duration => fair_base::fixed!(Name, "duration"),
            Scalar::Time => fair_base::fixed!(Name, "time"),
        }))
    }
}

/// What an item of Rust's own library is to the design.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RustOwn {
    /// A scalar of the language's core.
    Core(Scalar),
    /// A file path, `std.paths.path`.
    Path,
    /// A sequence of its first argument: `list[T]`.
    List,
    /// A set of its first argument: `set[T]`.
    Set,
    /// A map of its first two arguments: `map[K, V]`.
    Map,
    /// Its first argument or none: `T?`.
    Optional,
    /// Its first argument on success, its second on failure.
    Result,
    /// The `Result` of one of its modules: its first argument, or `()`, on success, and the error at
    /// this path on failure.
    ResultOf(&'static str),
    /// The type it holds, its first argument.
    Held,
    /// A trait whose values the design reads as a list of their `Item`.
    Sequence,
    /// A trait that states how the code holds a value, not what it is,
    /// which the design leaves out of a bound.
    Marker,
    /// A trait of a callable value, which the design has no type of.
    Callable,
}

/// One row per item of Rust's own library the design reads as one of its
/// own, by its whole path after `std`, `core` or `alloc`: one word for a
/// primitive type and a name the prelude gives.
const TABLE: &[(&str, RustOwn)] = &[
    ("i8", RustOwn::Core(Scalar::Int)),
    ("i16", RustOwn::Core(Scalar::Int)),
    ("i32", RustOwn::Core(Scalar::Int)),
    ("i64", RustOwn::Core(Scalar::Int)),
    ("i128", RustOwn::Core(Scalar::Int)),
    ("isize", RustOwn::Core(Scalar::Int)),
    ("u8", RustOwn::Core(Scalar::Int)),
    ("u16", RustOwn::Core(Scalar::Int)),
    ("u32", RustOwn::Core(Scalar::Int)),
    ("u64", RustOwn::Core(Scalar::Int)),
    ("u128", RustOwn::Core(Scalar::Int)),
    ("usize", RustOwn::Core(Scalar::Int)),
    ("f32", RustOwn::Core(Scalar::Ratio)),
    ("f64", RustOwn::Core(Scalar::Ratio)),
    ("bool", RustOwn::Core(Scalar::Bool)),
    ("char", RustOwn::Core(Scalar::Text)),
    ("str", RustOwn::Core(Scalar::Text)),
    ("String", RustOwn::Core(Scalar::Text)),
    ("string::String", RustOwn::Core(Scalar::Text)),
    ("ffi::OsStr", RustOwn::Core(Scalar::Text)),
    ("ffi::OsString", RustOwn::Core(Scalar::Text)),
    ("path::Path", RustOwn::Path),
    ("path::PathBuf", RustOwn::Path),
    ("time::Duration", RustOwn::Core(Scalar::Duration)),
    ("time::SystemTime", RustOwn::Core(Scalar::Time)),
    ("time::Instant", RustOwn::Core(Scalar::Time)),
    ("Vec", RustOwn::List),
    ("vec::Vec", RustOwn::List),
    ("collections::VecDeque", RustOwn::List),
    ("collections::vec_deque::VecDeque", RustOwn::List),
    ("collections::BTreeSet", RustOwn::Set),
    ("collections::btree_set::BTreeSet", RustOwn::Set),
    ("collections::HashSet", RustOwn::Set),
    ("collections::hash_set::HashSet", RustOwn::Set),
    ("Option", RustOwn::Optional),
    ("option::Option", RustOwn::Optional),
    ("Result", RustOwn::Result),
    ("result::Result", RustOwn::Result),
    ("io::Result", RustOwn::ResultOf("io::Error")),
    ("fmt::Result", RustOwn::ResultOf("fmt::Error")),
    ("Box", RustOwn::Held),
    ("boxed::Box", RustOwn::Held),
    ("rc::Rc", RustOwn::Held),
    ("sync::Arc", RustOwn::Held),
    ("borrow::Cow", RustOwn::Held),
    ("pin::Pin", RustOwn::Held),
    ("Iterator", RustOwn::Sequence),
    ("iter::Iterator", RustOwn::Sequence),
    ("IntoIterator", RustOwn::Sequence),
    ("iter::IntoIterator", RustOwn::Sequence),
    ("DoubleEndedIterator", RustOwn::Sequence),
    ("iter::DoubleEndedIterator", RustOwn::Sequence),
    ("ExactSizeIterator", RustOwn::Sequence),
    ("iter::ExactSizeIterator", RustOwn::Sequence),
    ("Send", RustOwn::Marker),
    ("marker::Send", RustOwn::Marker),
    ("Sync", RustOwn::Marker),
    ("marker::Sync", RustOwn::Marker),
    ("Unpin", RustOwn::Marker),
    ("marker::Unpin", RustOwn::Marker),
    ("Sized", RustOwn::Marker),
    ("marker::Sized", RustOwn::Marker),
    ("panic::UnwindSafe", RustOwn::Marker),
    ("panic::RefUnwindSafe", RustOwn::Marker),
    ("Fn", RustOwn::Callable),
    ("ops::Fn", RustOwn::Callable),
    ("FnMut", RustOwn::Callable),
    ("ops::FnMut", RustOwn::Callable),
    ("FnOnce", RustOwn::Callable),
    ("ops::FnOnce", RustOwn::Callable),
];

/// What the item at `path` of `krate` is to the design, where it is one of
/// Rust's own that the design reads as its own: matched by its whole path.
fn rust_own(krate: &CrateName, path: &CodePath) -> Option<RustOwn> {
    if !krate.own() {
        return None;
    }
    if path.nonzero_integer().is_some() {
        return Some(RustOwn::Core(Scalar::Int));
    }
    if path.map_kind(krate).is_some() {
        return Some(RustOwn::Map);
    }
    let written = path.to_string();
    TABLE
        .iter()
        .find(|(entry, _)| *entry == written)
        .map(|(_, own)| *own)
}

/// What a code root's shapes write of the types outside it: each one that is no type of the
/// language's own, with the most type arguments a use of it writes.
pub(crate) struct OutsideUses(BTreeMap<ExternalName, usize>);

impl OutsideUses {
    /// The uses in the shapes of the items the modules of `surface` hold in `code`.
    pub(crate) fn of(code: &CodeFiles, surface: &CodeSurface) -> OutsideUses {
        let mut uses: BTreeMap<ExternalName, usize> = BTreeMap::new();
        for path in surface.modules() {
            let Some(items) = code.file(path).and_then(|file| file.items()) else {
                continue;
            };
            for item in items.every() {
                let (Some(symbol), Some(shape)) = (item.symbol(), item.shape()) else {
                    continue;
                };
                let key = ItemKey::new(path.clone(), symbol.clone());
                let written = match shape {
                    ItemShape::Impl(block) => block.ty.paths(),
                    ItemShape::Fn(_)
                    | ItemShape::Fields { .. }
                    | ItemShape::Variants { .. }
                    | ItemShape::Alias { .. }
                    | ItemShape::Value(_)
                    | ItemShape::Trait { .. } => shape.written_paths(true),
                };
                for path in written {
                    if let Named::External(outside) = surface.named(&key, path)
                        && rust_own(&outside.krate, &outside.path).is_none()
                    {
                        let most = uses.entry(outside.clone()).or_default();
                        *most = (*most).max(path.args().len());
                    }
                }
            }
        }
        OutsideUses(uses)
    }

    /// The most type arguments a use of the type at `path` of `krate` writes.
    fn most_args(&self, krate: &CrateName, path: &CodePath) -> usize {
        (self.0.iter())
            .find(|(outside, _)| outside.krate == *krate && outside.path == *path)
            .map_or(0, |(_, most)| *most)
    }

    /// The name the node of the type at `path` of `krate` wants: the words of its whole path in
    /// snake case, or, where the root names another type of the crate those words also spell, the path as Rust
    /// writes it with `__` between its segments.
    fn wanted(&self, krate: &CrateName, path: &CodePath) -> String {
        let words = |path: &CodePath| path.snake_joined().map(|ident| ident.to_string());
        let own = words(path);
        let shared = (self.0.keys()).any(|outside| {
            outside.krate == *krate && outside.path != *path && words(&outside.path) == own
        });
        if shared {
            path.to_string().replace("::", "__")
        } else {
            own.unwrap_or_default()
        }
    }
}

/// What a function's return type gives the design.
pub(crate) enum Gives {
    /// A type that is not Rust's own `Result`.
    Type(MadeType),
    /// Rust's own `Result`, as the design's type.
    Result(MadeType),
    /// Rust's own `Result` with `()` for its success, read as a check: no result.
    Check,
}

impl Gives {
    /// `made`, marked as Rust's own `Result` where `is_result`.
    fn of(made: MadeType, is_result: bool) -> Gives {
        if is_result {
            Gives::Result(made)
        } else {
            Gives::Type(made)
        }
    }
}

impl Lifting<'_> {
    /// The design's type for the Rust type `ty` where `place` says.
    pub(crate) fn ty(&mut self, ty: &CodeType, place: &TypeAt) -> MadeType {
        match self.result_ty(ty, place, false) {
            Gives::Type(made) | Gives::Result(made) => made,
            Gives::Check => MadeType::nothing(),
        }
    }

    /// What a function's return type `ty` gives the design: its type, marked where it is Rust's
    /// own `Result`, or, where `check` asks and its success is `()`, a check with no result.
    pub(crate) fn result_ty(&mut self, ty: &CodeType, place: &TypeAt, check: bool) -> Gives {
        let (made, is_result) = match ty {
            CodeType::Path(path) => return self.path_ty(path, place, check),
            CodeType::Param(ident) => {
                let made = if place.op {
                    self.opaque(place, &ident.to_string())
                } else {
                    match ident.to_design_name() {
                        Some(name) => MadeType::named(NodePath::under([], name)),
                        None => self.opaque(place, "type"),
                    }
                };
                (made, false)
            }
            CodeType::Ref { to, .. } => (self.ty(to, place), false),
            CodeType::Slice { of, .. } => (list(self.ty(of, place)), false),
            CodeType::Tuple(parts) => {
                let made = if parts.is_empty() {
                    MadeType::nothing()
                } else {
                    self.opaque(place, "type")
                };
                (made, false)
            }
            CodeType::Bounds(traits) => (self.bounds_ty(traits, place), false),
            CodeType::Never => (MadeType::nothing(), false),
            CodeType::Unread => (self.opaque(place, "type"), false),
        };
        Gives::of(made, is_result)
    }

    /// What a path gives the design, as [`Lifting::result_ty`] says.
    fn path_ty(&mut self, path: &TypePath, place: &TypeAt, check: bool) -> Gives {
        let args = path.args();
        if path.is_self()
            && let Some(own) = &place.own
        {
            return Gives::Type(own.clone());
        }
        match self.surface.named(&place.at, path).clone() {
            Named::Item(key) => {
                let made = match self.item_ty(&key, args, place) {
                    Some(made) => made,
                    None => self.opaque(place, "type"),
                };
                Gives::Type(made)
            }
            Named::External(outside) => self.outside_ty(&outside, args, place, check),
            Named::Unread => Gives::Type(self.opaque(place, "type")),
        }
    }

    /// What the outside item `outside` with the arguments `args` gives the design, as
    /// [`Lifting::result_ty`] says.
    fn outside_ty(
        &mut self,
        outside: &ExternalName,
        args: &[CodeType],
        place: &TypeAt,
        check: bool,
    ) -> Gives {
        let (krate, words) = (&outside.krate, &outside.path);
        let own = rust_own(krate, words);
        // A check's error type is not lifted, so it adds no outside type.
        let gives_nothing = match own {
            Some(RustOwn::Result) => args.first().is_some_and(CodeType::is_unit),
            Some(RustOwn::ResultOf(_)) => args.first().is_none_or(CodeType::is_unit),
            Some(_) | None => false,
        };
        if check && gives_nothing {
            return Gives::Check;
        }
        let (made, is_result) = match own {
            Some(RustOwn::Core(scalar)) => (scalar.made(), false),
            Some(RustOwn::Path) => {
                let made = if self.writer.use_std(&place.node.file, StdModule::Paths) {
                    std_path_type()
                } else {
                    self.outside_type(krate, words, args, place)
                };
                (made, false)
            }
            Some(RustOwn::List) => (list(self.arg(args, 0, place)), false),
            Some(RustOwn::Set) => {
                let set = core_name(fair_base::fixed!(Name, "set"));
                (
                    MadeType::applied(set, vec![self.arg(args, 0, place)]),
                    false,
                )
            }
            Some(RustOwn::Map) => {
                let (key, value) = (self.arg(args, 0, place), self.arg(args, 1, place));
                (
                    MadeType::applied(core_name(fair_base::fixed!(Name, "map")), vec![key, value]),
                    false,
                )
            }
            Some(RustOwn::Optional) => (self.arg(args, 0, place).optional(), false),
            Some(RustOwn::Result) => {
                let ok = args
                    .first()
                    .map_or(MadeType::nothing(), |arg| self.ty(arg, place));
                let err = self.arg(args, 1, place);
                let result = self.result_type(&place.folder);
                (MadeType::applied(result, vec![ok, err]), true)
            }
            Some(RustOwn::ResultOf(error)) => {
                let ok = args
                    .first()
                    .map_or(MadeType::nothing(), |arg| self.ty(arg, place));
                let err = match error.parse::<CodePath>() {
                    Ok(error) => self.outside_type(krate, &error, &[], place),
                    Err(_) => self.opaque(place, "type"),
                };
                let result = self.result_type(&place.folder);
                (MadeType::applied(result, vec![ok, err]), true)
            }
            Some(RustOwn::Held) => (self.arg(args, 0, place), false),
            Some(RustOwn::Sequence | RustOwn::Marker | RustOwn::Callable) => {
                (self.opaque(place, "type"), false)
            }
            None => (self.outside_type(krate, words, args, place), false),
        };
        Gives::of(made, is_result)
    }

    /// The type the node of the item `key` gives with the arguments `args`,
    /// each argument it takes and the code leaves out an opaque type.
    pub(crate) fn item_ty(
        &mut self,
        key: &ItemKey,
        args: &[CodeType],
        place: &TypeAt,
    ) -> Option<MadeType> {
        let path = self.type_ref(key, &place.folder)?;
        let mut made: Vec<MadeType> = args.iter().map(|arg| self.ty(arg, place)).collect();
        while made.len() < self.arity(key) {
            made.push(self.opaque(place, "type"));
        }
        Some(MadeType::applied(path, made))
    }

    /// Whether the type `ty` names a struct of named fields, each of which
    /// the lift writes in its record, whose fields a variant carries in
    /// place as serde writes a newtype variant.
    pub(crate) fn spreadable(&self, ty: &CodeType, place: &TypeAt) -> bool {
        let CodeType::Path(path) = ty else {
            return false;
        };
        if path.is_self() {
            return false;
        }
        let Named::Item(key) = self.surface.named(&place.at, path) else {
            return false;
        };
        let (Some(home), Some(shape)) = (
            self.layout.home(key),
            self.code.item(key).and_then(fair_code::CodeItem::shape),
        ) else {
            return false;
        };
        let fair_code::ItemShape::Fields { fields, .. } = shape else {
            return false;
        };
        let shown = home.node.reach.shows_private();
        !fields.is_empty()
            && fields.iter().all(|field| field.name.is_some())
            && fields.iter().all(|field| field.is_public || shown)
    }

    /// How many type parameters the node of the planned item `key` takes.
    fn arity(&self, key: &ItemKey) -> usize {
        if !self.layout.placed(key) {
            return 0;
        }
        (self.code.item(key).and_then(fair_code::CodeItem::shape))
            .map_or(0, |shape| shape.type_params().len())
    }

    /// The `at`th argument's type, an opaque type where there is none.
    fn arg(&mut self, args: &[CodeType], at: usize, place: &TypeAt) -> MadeType {
        match args.get(at) {
            Some(arg) => self.ty(arg, place),
            None => self.opaque(place, "type"),
        }
    }

    /// The design's type for `impl` or `dyn` bounds, from the first bound
    /// that is no marker: a list of an iterator's items, a lifted trait's
    /// value record, an outside trait's type, or an opaque type.
    fn bounds_ty(&mut self, traits: &[TypePath], place: &TypeAt) -> MadeType {
        for path in traits {
            let made = match self.surface.named(&place.at, path).clone() {
                Named::Item(key) => self.item_ty(&key, path.args(), place),
                Named::External(outside) => match rust_own(&outside.krate, &outside.path) {
                    Some(RustOwn::Marker) => continue,
                    Some(RustOwn::Sequence) => {
                        path.item_binding().map(|item| list(self.ty(item, place)))
                    }
                    Some(RustOwn::Callable) => None,
                    Some(
                        RustOwn::Core(_)
                        | RustOwn::Path
                        | RustOwn::List
                        | RustOwn::Set
                        | RustOwn::Map
                        | RustOwn::Optional
                        | RustOwn::Result
                        | RustOwn::ResultOf(_)
                        | RustOwn::Held,
                    )
                    | None => {
                        Some(self.outside_type(&outside.krate, &outside.path, path.args(), place))
                    }
                },
                Named::Unread => None,
            };
            match made {
                Some(made) => return made,
                None => break,
            }
        }
        self.opaque(place, "type")
    }

    /// An opaque type the lift writes for a type it cannot read, named for
    /// the place it stands.
    pub(crate) fn opaque(&mut self, place: &TypeAt, what: &str) -> MadeType {
        let wanted = if what == "type" {
            place.slot.clone()
        } else {
            format!("{}_{what}", place.slot)
        };
        let snake = wanted
            .parse::<CodeIdent>()
            .map_or(wanted, |ident| NameCase::Snake.ident(&ident).to_string());
        let name = self.writer.fresh(&place.folder, &[snake]);
        self.writer
            .node(&place.node, MadeLine::opaque(name.clone()));
        MadeType::named(NodePath::under([], name))
    }

    /// The outside type at `path` of `krate` with the arguments `args`, as the node at `place` names
    /// it: declared in the crate's outside folder where no node there takes as many type parameters
    /// yet, under the name [`OutsideUses`] gives its path, as an opaque type, or a record with those
    /// parameters and more than the design states. Each argument its node takes and the code leaves
    /// out is an opaque type. The package of the node imports the folder.
    fn outside_type(
        &mut self,
        krate: &CrateName,
        path: &CodePath,
        args: &[CodeType],
        place: &TypeAt,
    ) -> MadeType {
        let from = &place.folder;
        if let Some(dir) = package_dir(self.surface, place.at.path()) {
            self.layout.uses_outside(&dir, krate, &mut self.writer);
        }
        let folder = outside_folder(krate, &mut self.writer);
        let file = DesignPath::of(&folder, &folder.name());
        let wanted = self.outside.wanted(krate, path);
        let most = self.outside.most_args(krate, path).max(args.len());
        let design = self.design;
        let takes = |name: &Name| {
            let node = NodePath::under(folder.names().iter().cloned(), name.clone());
            let head = (design.selected(&node)).and_then(|(key, _)| design.head(key));
            head.map_or(0, params_of_head)
        };
        let name = self.writer.keyed(
            &file,
            &wanted,
            |held| takes(held) >= most,
            |writer, name| {
                let params: Vec<Name> = (0..most).map_while(outside_param).collect();
                let made = if params.is_empty() {
                    MadeLine::opaque(name)
                } else {
                    let open = writer.open(&file);
                    MadeLine::marked_record(name, params, Vec::new(), true, open)
                };
                made.exported()
            },
        );
        let arity = takes(&name).max(most);
        let mut made: Vec<MadeType> = args.iter().map(|arg| self.ty(arg, place)).collect();
        while made.len() < arity {
            made.push(self.opaque(place, "type"));
        }
        MadeType::applied(qualified(from, &folder, &name), made)
    }

    /// How a node of `from` names the design's result type, an enum of
    /// success and failure in the outside folder of `std`, declared where it
    /// is not yet.
    fn result_type(&mut self, from: &FolderPath) -> NodePath {
        let std = fair_base::fixed!(CrateName, "std");
        let folder = outside_folder(&std, &mut self.writer);
        let file = DesignPath::of(&folder, &folder.name());
        let result = |name: Name| {
            let (t, e) = (fair_base::fixed!(Name, "T"), fair_base::fixed!(Name, "E"));
            let held = |field: Name, of: &Name| {
                vec![(field, MadeType::named(NodePath::under([], of.clone())))]
            };
            let variants = vec![
                (
                    fair_base::fixed!(Name, "ok"),
                    held(fair_base::fixed!(Name, "value"), &t),
                ),
                (
                    fair_base::fixed!(Name, "err"),
                    held(fair_base::fixed!(Name, "error"), &e),
                ),
            ];
            let made = MadeLine::enumeration(name.clone(), vec![t, e], variants);
            made.unwrap_or_else(|| MadeLine::opaque(name)).exported()
        };
        let name = (self.writer).keyed(&file, "outcome", |_| true, |_, name| result(name));
        qualified(from, &folder, &name)
    }
}

/// The type parameter at `at` of an outside type's record.
fn outside_param(at: usize) -> Option<Name> {
    crate::writer::word(&format!("T{at}"))
}

/// How many type parameters the first line `head` of a type's node declares, `pub record load[T0, T1] { etc }` two.
fn params_of_head(head: &str) -> usize {
    let declared = head.split(['{', '=', '(']).next().unwrap_or_default();
    let params = (declared.split_once('[')).and_then(|(_, after)| after.split_once(']'));
    params.map_or(0, |(params, _)| params.split(',').count())
}

/// `list[of]`.
fn list(of: MadeType) -> MadeType {
    MadeType::applied(core_name(fair_base::fixed!(Name, "list")), vec![of])
}
