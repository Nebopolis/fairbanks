//! What an item states as structure, read while its file's parse lives: a
//! function's signature, a type's fields, an alias's type, a constant's
//! type, a trait's supertraits and an impl's type and trait, each type a
//! tree whose paths a code root's surface resolves.

use super::{CodeIdent, Visibility};

/// A type as written, retaining only the explicit `'static` lifetime on references.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodeType {
    /// A path, each segment with its arguments; a primitive type is a path
    /// of one segment.
    Path(TypePath),
    /// A type parameter of the item, or of the impl, trait or type around it.
    Param(CodeIdent),
    /// `&T` or `&mut T`.
    Ref {
        /// Whether the reference is `&mut`.
        mutable: bool,
        /// Whether this reference explicitly requires `'static`.
        static_ref: bool,
        /// The referent type.
        to: Box<CodeType>,
    },
    /// `[T]` or `[T; N]`.
    Slice {
        /// The element type.
        of: Box<CodeType>,
        /// Whether the brackets include an array length.
        fixed: bool,
    },
    /// `(A, B)`; `()` is the tuple of none.
    Tuple(Box<[CodeType]>),
    /// `impl A + B` or `dyn A + B`, lifetimes and `?Sized` left out.
    Bounds(Box<[TypePath]>),
    /// `!`.
    Never,
    /// A type the reader reads no structure of: a function pointer, a raw
    /// pointer, a qualified path or a macro in type position.
    Unread,
}

/// A non-empty path in a type: its segments as written, from a leading `::`,
/// `crate`, `self`, `super` or `Self` where it has one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypePath {
    prefix: Box<[PathSegment]>,
    last: PathSegment,
}

/// One segment of a type path: its name, its type arguments, and its
/// bindings such as `Item = T`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PathSegment {
    pub(crate) name: Box<str>,
    pub(crate) args: Box<[CodeType]>,
    pub(crate) bindings: Box<[(Box<str>, CodeType)]>,
    pub(crate) omitted_args: bool,
}

/// A type parameter and the traits it is bound by, its `where` clauses
/// included.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct TypeParam {
    /// Its identifier.
    pub name: CodeIdent,
    pub(crate) bounds: Box<[TypePath]>,
}

/// A parameter: its name where its pattern is one, and its type.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct CodeParam {
    /// Its name, where its pattern is a plain identifier.
    pub name: Option<CodeIdent>,
    /// Its type.
    pub ty: CodeType,
}

/// A function's signature as structure.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct CodeSignature {
    /// Its own type parameters.
    pub generics: Box<[TypeParam]>,
    /// Whether it is a method taking a receiver (`self`, `&self`, or `&mut self`).
    pub has_receiver: bool,
    pub(crate) writes_receiver: bool,
    /// How it takes its receiver, where it takes one.
    pub(crate) receiver: Option<Receiving>,
    /// Its parameters past its receiver.
    pub params: Box<[CodeParam]>,
    pub(crate) result: Option<CodeType>,
    /// Whether it is a `const fn` or an `async fn`.
    pub(crate) qualifier: Qualifier,
    /// Whether this inherent function needs no type arguments or special call syntax.
    direct_inherent: bool,
}

/// How a method takes its receiver.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Receiving {
    /// `&self`.
    Shared,
    /// `&mut self`.
    Unique,
    /// `self`, which it takes whole.
    Owned,
}

/// What a function's qualifier makes of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Qualifier {
    /// Neither.
    Plain,
    /// A `const fn`.
    Const,
    /// An `async fn`.
    Async,
}

/// A field of a struct, a union or a variant: its name, none for a tuple
/// field, its own visibility and its type.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct FieldShape {
    /// Its name, none for a tuple field.
    pub name: Option<CodeIdent>,
    /// Whether anyone may name this field.
    pub is_public: bool,
    /// Who may name it.
    pub(crate) visibility: Visibility,
    conditional: bool,
    /// Its type.
    pub ty: CodeType,
}

/// What an item states as structure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemShape {
    /// A function or method.
    Fn(CodeSignature),
    /// A struct, a union or an enum's variant, with its fields in order.
    Fields {
        /// Its type parameters, none for a variant.
        generics: Box<[TypeParam]>,
        /// Its fields.
        fields: Box<[FieldShape]>,
    },
    /// An enum, whose variants are its members.
    Variants {
        /// Its type parameters.
        generics: Box<[TypeParam]>,
    },
    /// A type alias.
    Alias {
        /// Its type parameters.
        generics: Box<[TypeParam]>,
        /// The type it names.
        to: CodeType,
    },
    /// A constant or a static.
    Value(CodeType),
    /// A trait, whose methods are its members.
    Trait {
        /// Its type parameters.
        generics: Box<[TypeParam]>,
        /// The traits it requires.
        supertraits: Box<[TypePath]>,
    },
    /// An impl block, whose methods are its members.
    Impl(ImplShape),
}

/// An impl block, whose methods are its members.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ImplShape {
    /// Its type parameters.
    pub generics: Box<[TypeParam]>,
    /// The type it is for.
    pub ty: CodeType,
    /// The trait it implements, for a trait impl.
    pub implements: Option<TypePath>,
}

impl CodeType {
    /// A reference to `to` with its written qualifiers.
    pub(crate) fn reference(mutable: bool, static_ref: bool, to: CodeType) -> CodeType {
        todo!()
    }

    /// `[of]`, or `[of; N]` where `fixed`.
    pub(crate) fn slice(of: CodeType, fixed: bool) -> CodeType {
        todo!()
    }

    /// The tuple of `parts`; `()` for none.
    pub(crate) fn tuple(parts: Vec<CodeType>) -> CodeType {
        todo!()
    }

    /// `impl` or `dyn` bounds of `traits`.
    pub(crate) fn bounds(traits: Vec<TypePath>) -> CodeType {
        todo!()
    }

    /// Each path it holds, at any depth, in order.
    #[must_use]
    pub fn paths(&self) -> Vec<&TypePath> {
        todo!()
    }

    /// The path it is written as, for a path, which a code root's surface
    /// resolves to what the whole type names.
    pub(crate) fn whole_path(&self) -> Option<&TypePath> {
        todo!()
    }

    /// The type it refers to through every reference, itself where it is no reference.
    pub(crate) fn referent(&self) -> &CodeType {
        todo!()
    }

    /// Whether a value of it writes through to its referent: `&mut T`.
    pub(crate) fn writes_through(&self) -> bool {
        todo!()
    }

    /// Whether it is `()`, the tuple of none.
    #[must_use]
    pub fn is_unit(&self) -> bool {
        todo!()
    }

    /// Whether it is `!`, which gives no value.
    fn is_never(&self) -> bool {
        todo!()
    }

    fn collect<'t>(&'t self, out: &mut Vec<&'t TypePath>) {
        todo!()
    }
}

impl TypePath {
    pub(crate) fn new(mut segments: Vec<PathSegment>) -> Option<TypePath> {
        todo!()
    }

    /// Whether this path is the single segment `Self`.
    #[must_use]
    pub fn is_self(&self) -> bool {
        todo!()
    }

    /// The final segment name of this type path.
    #[must_use]
    pub fn last_name(&self) -> &str {
        todo!()
    }

    /// The type arguments of its last segment, lifetimes and constants left out.
    #[must_use]
    pub fn args(&self) -> &[CodeType] {
        todo!()
    }

    /// Its arguments when the final type arguments account for the whole specialization.
    #[must_use]
    pub fn known_arguments(&self) -> Option<&[CodeType]> {
        todo!()
    }

    /// The type its `Item = T` associated-type binding gives on its last segment, if any.
    #[must_use]
    pub fn item_binding(&self) -> Option<&CodeType> {
        todo!()
    }

    /// Its segments in order, crate-internal.
    pub(crate) fn segments(&self) -> impl Iterator<Item = &PathSegment> {
        todo!()
    }

    /// Its segments' names in order, crate-internal.
    pub(crate) fn segment_names(&self) -> impl Iterator<Item = &str> {
        todo!()
    }

    /// Its sole segment's name when it is a bare single segment with no type arguments.
    pub(crate) fn single_bare_name(&self) -> Option<&str> {
        todo!()
    }

    /// Its segments' names, which a scope resolves.
    pub(crate) fn words(&self) -> Box<[Box<str>]> {
        todo!()
    }

    fn collect<'t>(&'t self, out: &mut Vec<&'t TypePath>) {
        todo!()
    }
}

impl PathSegment {
    pub(crate) fn new(
        name: &str,
        args: Vec<CodeType>,
        bindings: Vec<(Box<str>, CodeType)>,
    ) -> PathSegment {
        todo!()
    }
}

impl TypeParam {
    pub(crate) fn new(name: &str, bounds: Vec<TypePath>) -> TypeParam {
        todo!()
    }

    pub(crate) fn bind(&mut self, more: Vec<TypePath>) {
        todo!()
    }
}

impl CodeParam {
    pub(crate) fn new(name: Option<&str>, ty: CodeType) -> CodeParam {
        todo!()
    }
}

impl CodeSignature {
    pub(crate) fn new(
        generics: Vec<TypeParam>,
        receiver: Option<Receiving>,
        params: Vec<CodeParam>,
        result: Option<CodeType>,
        qualifier: Qualifier,
        direct_inherent: bool,
    ) -> CodeSignature {
        todo!()
    }

    /// Whether a factory call can take ordinary values and their temporary borrows.
    #[must_use]
    pub(crate) fn can_construct(&self) -> bool {
        todo!()
    }

    /// An inherent getter callable on a temporary shared borrow.
    pub(crate) fn shared_getter(&self) -> bool {
        todo!()
    }

    /// How it takes its receiver, where it takes one.
    #[must_use]
    pub fn receiver(&self) -> Option<Receiving> {
        todo!()
    }

    /// The type it gives: none for no result or `!`.
    #[must_use]
    pub fn gives(&self) -> Option<&CodeType> {
        todo!()
    }

    /// Each path its types hold, in order.
    fn paths(&self) -> Vec<&TypePath> {
        todo!()
    }
}

impl FieldShape {
    pub(crate) fn new(
        name: Option<&str>,
        visibility: Visibility,
        ty: CodeType,
        conditional: bool,
    ) -> FieldShape {
        todo!()
    }

    /// The type when no configuration attribute on the field can remove it.
    #[must_use]
    pub fn unconditional_type(&self) -> Option<&CodeType> {
        todo!()
    }

    /// Who may name it.
    #[must_use]
    pub fn visibility(&self) -> Visibility {
        todo!()
    }
}

impl ImplShape {
    pub(crate) fn new(
        generics: Vec<TypeParam>,
        ty: CodeType,
        implements: Option<TypePath>,
    ) -> ImplShape {
        todo!()
    }
}

impl ItemShape {
    /// The type parameters of a type it declares: a struct's, a union's, a variant's, an enum's, an alias's or a trait's; none for a function, a value or an impl.
    #[must_use]
    pub fn type_params(&self) -> &[TypeParam] {
        todo!()
    }

    /// Each path, at any depth, written in fields, function signatures, aliases, values, or trait
    /// supertraits (excluding generic parameter bounds and impl blocks); private fields are
    /// included only when `include_private_fields` holds.
    #[must_use]
    pub fn written_paths(&self, include_private_fields: bool) -> Vec<&TypePath> {
        todo!()
    }

    /// Its fields in order: a struct's, a union's or a variant's; none for any other form, which holds no fields.
    #[must_use]
    pub fn fields(&self) -> &[FieldShape] {
        todo!()
    }

    /// The type of the sole unnamed field of a newtype.
    #[must_use]
    pub fn newtype_field(&self) -> Option<&CodeType> {
        todo!()
    }

    /// Whether its members' types are written under it: an enum's variants and a trait's methods.
    #[must_use]
    pub fn members_typed(&self) -> bool {
        todo!()
    }

    /// A function's signature.
    pub(crate) fn signature(&self) -> Option<&CodeSignature> {
        todo!()
    }

    /// An impl block's shape.
    pub(crate) fn implemented(&self) -> Option<&ImplShape> {
        todo!()
    }

    /// Each path, at any depth, its types and bounds hold, in order.
    pub(crate) fn paths(&self) -> Vec<&TypePath> {
        todo!()
    }
}
