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
use crate::writer::WriteAt;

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
        todo!()
    }

    /// The place of its slot `slot`.
    pub(crate) fn slot(&self, slot: &str) -> TypeAt {
        todo!()
    }

    /// The same place, its paths resolved from the item `at`.
    pub(crate) fn from(&self, at: &ItemKey) -> TypeAt {
        todo!()
    }
}

/// The node of std's core named `name`, which every file sees.
pub(crate) fn core_name(name: Name) -> NodePath {
    todo!()
}

/// A scalar type of the language's core.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Scalar {
    Int,
    Ratio,
    Bool,
    Text,
    Path,
    Duration,
    Time,
}

impl Scalar {
    /// The type, as the design names it.
    pub(crate) fn made(self) -> MadeType {
        todo!()
    }
}

/// What an item of Rust's own library is to the design.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RustOwn {
    /// A scalar of the language's core.
    Core(Scalar),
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
    ("path::Path", RustOwn::Core(Scalar::Path)),
    ("path::PathBuf", RustOwn::Core(Scalar::Path)),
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
    todo!()
}

/// What a code root's shapes write of the types outside it: each one that is no type of the
/// language's own, with the most type arguments a use of it writes.
pub(crate) struct OutsideUses(BTreeMap<ExternalName, usize>);

impl OutsideUses {
    /// The uses in the shapes of the items the modules of `surface` hold in `code`.
    pub(crate) fn of(code: &CodeFiles, surface: &CodeSurface) -> OutsideUses {
        todo!()
    }

    /// The most type arguments a use of the type at `path` of `krate` writes.
    fn most_args(&self, krate: &CrateName, path: &CodePath) -> usize {
        todo!()
    }

    /// The name the node of the type at `path` of `krate` wants: the words of its whole path in
    /// snake case, or, where the root names another type of the crate those words also spell, the path as Rust
    /// writes it with `__` between its segments.
    fn wanted(&self, krate: &CrateName, path: &CodePath) -> String {
        todo!()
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
        todo!()
    }
}

impl Lifting<'_> {
    /// The design's type for the Rust type `ty` where `place` says.
    pub(crate) fn ty(&mut self, ty: &CodeType, place: &TypeAt) -> MadeType {
        todo!()
    }

    /// What a function's return type `ty` gives the design: its type, marked where it is Rust's
    /// own `Result`, or, where `check` asks and its success is `()`, a check with no result.
    pub(crate) fn result_ty(&mut self, ty: &CodeType, place: &TypeAt, check: bool) -> Gives {
        todo!()
    }

    /// What a path gives the design, as [`Lifting::result_ty`] says.
    fn path_ty(&mut self, path: &TypePath, place: &TypeAt, check: bool) -> Gives {
        todo!()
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
        todo!()
    }

    /// The type the node of the item `key` gives with the arguments `args`,
    /// each argument it takes and the code leaves out an opaque type.
    pub(crate) fn item_ty(
        &mut self,
        key: &ItemKey,
        args: &[CodeType],
        place: &TypeAt,
    ) -> Option<MadeType> {
        todo!()
    }

    /// Whether the type `ty` names a struct of named fields, each of which
    /// the lift writes in its record, whose fields a variant carries in
    /// place as serde writes a newtype variant.
    pub(crate) fn spreadable(&self, ty: &CodeType, place: &TypeAt) -> bool {
        todo!()
    }

    /// How many type parameters the node of the planned item `key` takes.
    fn arity(&self, key: &ItemKey) -> usize {
        todo!()
    }

    /// The `at`th argument's type, an opaque type where there is none.
    fn arg(&mut self, args: &[CodeType], at: usize, place: &TypeAt) -> MadeType {
        todo!()
    }

    /// The design's type for `impl` or `dyn` bounds, from the first bound
    /// that is no marker: a list of an iterator's items, a lifted trait's
    /// value record, an outside trait's type, or an opaque type.
    fn bounds_ty(&mut self, traits: &[TypePath], place: &TypeAt) -> MadeType {
        todo!()
    }

    /// An opaque type the lift writes for a type it cannot read, named for
    /// the place it stands.
    pub(crate) fn opaque(&mut self, place: &TypeAt, what: &str) -> MadeType {
        todo!()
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
        todo!()
    }

    /// How a node of `from` names the design's result type, an enum of
    /// success and failure in the outside folder of `std`, declared where it
    /// is not yet.
    fn result_type(&mut self, from: &FolderPath) -> NodePath {
        todo!()
    }
}

/// The type parameter at `at` of an outside type's record.
fn outside_param(at: usize) -> Option<Name> {
    todo!()
}

/// How many type parameters the first line `head` of a type's node declares, `pub record load[T0, T1] { etc }` two.
fn params_of_head(head: &str) -> usize {
    todo!()
}

/// `list[of]`.
fn list(of: MadeType) -> MadeType {
    todo!()
}
