//! The lift's [`LiftIndex`] of a checkout, which the repository's rustc driver gathers from each compile of a member crate, in stable Rust with no compiler types.

#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]

use std::fmt;
use std::io::{self, Write as _};
use std::num::NonZeroU32;

use fair_base::{CrateName, RepoPath};
use fair_form::{Fault, Format, Print, Printer, Raw};
use serde::{Deserialize, Serialize};

/// A name as the compiler prints it: a path's segment, a field's name, or a type-path word.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Segment(String);

impl From<&str> for Segment {
    fn from(name: &str) -> Segment {
        todo!()
    }
}

impl fmt::Display for Segment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

/// A path by its segments, which `::` joins.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DefPath(Vec<Segment>);

impl FromIterator<Segment> for DefPath {
    fn from_iter<I: IntoIterator<Item = Segment>>(segments: I) -> DefPath {
        todo!()
    }
}

/// A path written with `::` between segments; empty text gives an empty path.
impl From<&str> for DefPath {
    fn from(path: &str) -> DefPath {
        todo!()
    }
}

impl fmt::Display for DefPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

/// A place in a file of the checkout: its line and column, from 1.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Pos {
    /// The file, from the checkout's top.
    pub file: RepoPath,
    /// The line, from 1.
    pub line: NonZeroU32,
    /// The column, in characters, from 1.
    pub col: NonZeroU32,
}

/// The compile the facts come from: a `--test` build or not.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Compile {
    /// The library, binary or example as it ships.
    Prod,
    /// A `--test` build.
    Test,
}

/// An item. A repository item is joined across compiles by crate, def path and name position; the def path keeps apart items a macro body names at one position. Any other item is named by crate and def path.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ItemRef {
    /// An item of a crate whose sources are in the checkout.
    Repository {
        /// Its crate's name.
        krate: CrateName,
        /// Its path in its crate, as the compiler defines it with no re-export.
        path: DefPath,
        /// Its name's place.
        at: Pos,
    },
    /// An item of a crate outside the checkout.
    External {
        /// Its crate's name.
        krate: CrateName,
        /// Its path in its crate, as the compiler defines it with no re-export.
        path: DefPath,
    },
}

impl ItemRef {
    /// Its crate's name.
    #[must_use]
    pub fn krate(&self) -> &CrateName {
        todo!()
    }

    /// Its name's place in the checkout, for a repository item.
    #[must_use]
    pub fn at(&self) -> Option<&Pos> {
        todo!()
    }

    /// Whether the item belongs to a crate whose sources are in the checkout.
    #[must_use]
    pub fn is_repository(&self) -> bool {
        todo!()
    }

    /// Its path in its crate.
    #[must_use]
    pub fn path(&self) -> &DefPath {
        todo!()
    }
}

/// The item's crate and path, joined by `::`.
impl fmt::Display for ItemRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

/// How code came to be compiled: from the source, a macro's input, or a macro's output.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CodeOrigin {
    /// Written in the source, outside any macro call.
    Source,
    /// Written in the source as a macro call's input.
    MacroInput,
    /// A derive's output.
    Derive,
    /// A function-like macro's output.
    Bang,
    /// An attribute macro's output.
    Attr,
    /// The compiler's own lowering, such as `?`, `for` and the test harness.
    Desugaring,
}

impl CodeOrigin {
    /// Whether a name of this origin is written in the source, a function-like macro's input or output, or compiler desugaring, not in a derive's or an attribute's output.
    #[must_use]
    pub fn is_written(self) -> bool {
        todo!()
    }

    /// Whether code of this origin is written directly in the source (or as a macro call's input).
    #[must_use]
    pub fn is_in_source(self) -> bool {
        todo!()
    }

    /// Whether code of this origin comes from a derive or attribute macro expansion.
    #[must_use]
    pub fn is_generated(self) -> bool {
        todo!()
    }

    /// Whether code of this origin is plain source outside any macro.
    #[must_use]
    pub fn is_source(self) -> bool {
        todo!()
    }
}

/// A resolved name outside a `use` item. For a call through a trait, `to` is the impl's item and `trait_item` the trait's.
#[derive(Serialize, Deserialize)]
pub struct NameUse {
    /// The item named.
    pub to: ItemRef,
    /// The trait's item, for a call through a trait.
    pub trait_item: Option<ItemRef>,
    /// Where it is named.
    pub at: Pos,
    /// How the name came to be compiled.
    pub origin: CodeOrigin,
}

/// An impl item that implements a trait's item.
#[derive(Serialize, Deserialize)]
pub struct Implements {
    /// The trait's item.
    pub trait_item: ItemRef,
    /// The impl item's name.
    pub at: Pos,
    /// How the impl came to be compiled.
    pub origin: CodeOrigin,
}

/// An impl of a repository trait.
#[derive(Serialize, Deserialize)]
pub struct TraitImpl {
    /// The impl.
    pub at: Pos,
    /// Its trait.
    pub of_trait: ItemRef,
    /// How the impl came to be compiled.
    pub origin: CodeOrigin,
}

/// The lift's index of a checkout: what the lift reads of each member compile of every workspace, as the driver's `index` gathers it.
#[derive(Serialize, Deserialize)]
pub struct LiftIndex {
    /// The compiles.
    pub compiles: Vec<LiftCompile>,
}

/// What the lift reads of one member compile, which the driver writes beside the compile's metadata.
#[derive(Serialize, Deserialize)]
pub struct LiftCompile {
    /// A `--test` build or not.
    pub compile: Compile,
    /// The names it resolved, none in a `use` line.
    pub names: Vec<NameUse>,
    /// Its impl items that implement a repository trait's items.
    pub implements: Vec<Implements>,
    /// Its impls of repository traits.
    pub impls: Vec<TraitImpl>,
    /// Each body's calls and writes.
    pub bodies: Vec<FnBody>,
    /// Each type path of a signature or a bound.
    pub paths: Vec<TypePathUse>,
}

/// A function's or a closure's body: the calls it makes, in order, the control-flow graph of its blocks, and the places under its parameters it writes itself. A closure's calls are its root function's.
#[derive(Serialize, Deserialize)]
pub struct FnBody {
    /// The function.
    pub owner: ItemRef,
    /// Its calls, in the order the body makes them.
    pub calls: Vec<CallFact>,
    /// The compressed control-flow graph of the function's own body (excluding closures), entry block first; empty where the body cannot reach a return or makes no calls.
    pub blocks: Vec<CallBlock>,
    /// The places under its parameters it writes itself.
    pub writes: Vec<ParamPath>,
}

/// One block of a body's control-flow graph, as the lift reads it to combine calls across paths and helpers.
#[derive(Clone, Serialize, Deserialize)]
pub struct CallBlock {
    /// The call in [`FnBody::calls`] this block makes, if any.
    pub call: Option<u32>,
    /// Whether this block returns from the function.
    pub returns: bool,
    /// Whether this block returns an error, by a `?` or an explicit `Err`.
    pub residual: bool,
    /// The blocks in [`FnBody::blocks`] control can move to next.
    pub next: Vec<u32>,
}

/// One call a body makes, or one function item it passes as a value.
#[derive(Serialize, Deserialize)]
pub struct CallFact {
    /// The item it reaches: the impl's item where rustc resolved a call through a trait.
    pub to: ItemRef,
    /// The trait's item, for a call through a trait.
    pub trait_item: Option<ItemRef>,
    /// On which paths of the body it is made, by it or by another call of its callee from the same exact argument places whose result a `?` takes alike.
    pub paths: CallPaths,
    /// On which paths of the body its callee is made with any arguments, by it or by another call of the callee whose result a `?` takes alike.
    pub callee_paths: CallPaths,
    /// A `?` takes its result.
    pub tried: bool,
    /// The callee takes `self`, so the first argument is its receiver.
    pub takes_self: bool,
    /// Each argument's place under a parameter of the caller, none for any other.
    pub args: Vec<Option<ArgFrom>>,
}

impl CallFact {
    /// The receiver argument when the callee takes `self`.
    #[must_use]
    pub fn receiver(&self) -> Option<&ArgFrom> {
        todo!()
    }

    /// The arguments past the receiver when the callee takes `self`, or all arguments otherwise.
    #[must_use]
    pub fn inputs(&self) -> &[Option<ArgFrom>] {
        todo!()
    }
}

/// On which paths of its body a call is made, ordered weakest first. A wire enum, as fair-facts' others are.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum CallPaths {
    /// The function is used as a value, which the code it is handed to may call.
    Passed,
    /// On some paths only, or in a closure.
    Sometimes,
    /// On every path to a return but one that returns an error before it, by a `?` or an explicit `Err`.
    UnlessReturned,
    /// On every path to a return.
    Always,
}

impl CallPaths {
    /// Made on every path to a return.
    #[must_use]
    pub fn is_always(self) -> bool {
        todo!()
    }

    /// Made on every path to a return except an early error return.
    #[must_use]
    pub fn is_unless_returned(self) -> bool {
        todo!()
    }

    /// Used as a function value rather than called directly.
    #[must_use]
    pub fn is_passed(self) -> bool {
        todo!()
    }

    /// How a call made `inner` inside a callee is made in its caller: the weaker of the two, where an `UnlessReturned` inner call stays so only if `?` takes the outer call's result.
    #[must_use]
    pub fn followed(self, tried: bool, inner: CallPaths) -> CallPaths {
        todo!()
    }

    /// Whether a helper call of strength `helper` (behind `?` when `tried`) can contribute to achieving `self` strength in its caller.
    #[must_use]
    pub fn accepts_helper(self, helper: CallPaths, tried: bool) -> bool {
        todo!()
    }
}

/// One field projection step below a parameter: a named struct field or a positional tuple field.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum FieldStep {
    /// A named struct field.
    Named(Segment),
    /// A tuple field by its zero-based index.
    Tuple(u16),
}

/// A place under a parameter: the parameter, `self` first for a method, and the fields below it.
#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ParamPath {
    /// The parameter.
    pub param: u16,
    /// The fields below it.
    pub fields: Vec<FieldStep>,
}

impl ParamPath {
    /// The most fields below a parameter a place names; a deeper place is named by its first fields.
    pub const MAX_DEPTH: usize = 4;
}

/// A call's argument that comes from a place under a parameter, directly, by a borrow, or through a local that holds one.
#[derive(Serialize, Deserialize)]
pub struct ArgFrom {
    /// The place.
    pub place: ArgPlace,
    /// It is lent `&mut`.
    pub lent_mut: bool,
}

/// Which part of a place under a parameter an argument is. A wire enum, as fair-facts' others are.
#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ArgPlace {
    /// The place itself.
    Exact(ParamPath),
    /// A part below the place that the driver does not name, such as a variant's field or an element.
    Within(ParamPath),
}

impl ArgPlace {
    /// The place, whichever part of it the argument is.
    #[must_use]
    pub fn path(&self) -> &ParamPath {
        todo!()
    }

    /// The place, where the argument is the place itself.
    #[must_use]
    pub fn exact(&self) -> Option<&ParamPath> {
        todo!()
    }
}

/// A type path as written, such as `Self::Fault`, with the item rustc normalized it to.
#[derive(Serialize, Deserialize)]
pub struct TypePathUse {
    /// Its first word.
    pub at: Pos,
    /// Its words as written.
    pub words: Vec<Segment>,
    /// The item it names.
    pub to: ItemRef,
}

/// The exact-match binary format version of a serialized [`LiftIndex`].
pub const FORMAT_VERSION: u32 = 1;

/// Magic header prefixing every serialized [`LiftIndex`] so version skew fails cleanly.
const HEADER_MAGIC: &[u8; 8] = b"FAIRLIFT";

/// The lift's index file, read from its versioned header and postcard's bytes.
impl Format for LiftIndex {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<LiftIndex, Fault> {
        todo!()
    }
}

impl Print for LiftIndex {
    fn print(&self, out: &mut Printer<'_>) -> io::Result<()> {
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use fair_form::{Format as _, Printout};

    use super::{FORMAT_VERSION, HEADER_MAGIC, LiftIndex};

    #[test]
    fn lift_index_requires_exact_format_version_header() {
        todo!()
    }
}
