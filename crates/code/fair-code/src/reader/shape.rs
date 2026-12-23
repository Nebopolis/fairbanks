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
        CodeType::Ref {
            mutable,
            static_ref,
            to: Box::new(to),
        }
    }

    /// `[of]`, or `[of; N]` where `fixed`.
    pub(crate) fn slice(of: CodeType, fixed: bool) -> CodeType {
        CodeType::Slice {
            of: Box::new(of),
            fixed,
        }
    }

    /// The tuple of `parts`; `()` for none.
    pub(crate) fn tuple(parts: Vec<CodeType>) -> CodeType {
        CodeType::Tuple(parts.into())
    }

    /// `impl` or `dyn` bounds of `traits`.
    pub(crate) fn bounds(traits: Vec<TypePath>) -> CodeType {
        CodeType::Bounds(traits.into())
    }

    /// Each path it holds, at any depth, in order.
    #[must_use]
    pub fn paths(&self) -> Vec<&TypePath> {
        let mut out = Vec::new();
        self.collect(&mut out);
        out
    }

    /// The path it is written as, for a path, which a code root's surface
    /// resolves to what the whole type names.
    pub(crate) fn whole_path(&self) -> Option<&TypePath> {
        match self {
            CodeType::Path(path) => Some(path),
            CodeType::Param(_)
            | CodeType::Ref { .. }
            | CodeType::Slice { .. }
            | CodeType::Tuple(_)
            | CodeType::Bounds(_)
            | CodeType::Never
            | CodeType::Unread => None,
        }
    }

    /// The type it refers to through every reference, itself where it is no reference.
    pub(crate) fn referent(&self) -> &CodeType {
        match self {
            CodeType::Ref { to, .. } => to.referent(),
            CodeType::Path(_)
            | CodeType::Param(_)
            | CodeType::Slice { .. }
            | CodeType::Tuple(_)
            | CodeType::Bounds(_)
            | CodeType::Never
            | CodeType::Unread => self,
        }
    }

    /// Whether a value of it writes through to its referent: `&mut T`.
    pub(crate) fn writes_through(&self) -> bool {
        match self {
            CodeType::Ref { mutable, .. } => *mutable,
            CodeType::Path(_)
            | CodeType::Param(_)
            | CodeType::Slice { .. }
            | CodeType::Tuple(_)
            | CodeType::Bounds(_)
            | CodeType::Never
            | CodeType::Unread => false,
        }
    }

    /// Whether it is `()`, the tuple of none.
    #[must_use]
    pub fn is_unit(&self) -> bool {
        match self {
            CodeType::Tuple(parts) => parts.is_empty(),
            CodeType::Path(_)
            | CodeType::Param(_)
            | CodeType::Ref { .. }
            | CodeType::Slice { .. }
            | CodeType::Bounds(_)
            | CodeType::Never
            | CodeType::Unread => false,
        }
    }

    /// Whether it is `!`, which gives no value.
    fn is_never(&self) -> bool {
        match self {
            CodeType::Never => true,
            CodeType::Path(_)
            | CodeType::Param(_)
            | CodeType::Ref { .. }
            | CodeType::Slice { .. }
            | CodeType::Tuple(_)
            | CodeType::Bounds(_)
            | CodeType::Unread => false,
        }
    }

    fn collect<'t>(&'t self, out: &mut Vec<&'t TypePath>) {
        match self {
            CodeType::Path(path) => path.collect(out),
            CodeType::Ref { to: of, .. } | CodeType::Slice { of, .. } => of.collect(out),
            CodeType::Tuple(parts) => parts.iter().for_each(|part| part.collect(out)),
            CodeType::Bounds(traits) => traits.iter().for_each(|path| path.collect(out)),
            CodeType::Param(_) | CodeType::Never | CodeType::Unread => {}
        }
    }
}

impl TypePath {
    pub(crate) fn new(mut segments: Vec<PathSegment>) -> Option<TypePath> {
        let last = segments.pop()?;
        Some(TypePath {
            prefix: segments.into_boxed_slice(),
            last,
        })
    }

    /// Whether this path is the single segment `Self`.
    #[must_use]
    pub fn is_self(&self) -> bool {
        self.prefix.is_empty() && &*self.last.name == "Self"
    }

    /// The final segment name of this type path.
    #[must_use]
    pub fn last_name(&self) -> &str {
        &self.last.name
    }

    /// The type arguments of its last segment, lifetimes and constants left out.
    #[must_use]
    pub fn args(&self) -> &[CodeType] {
        &self.last.args
    }

    /// Its arguments when the final type arguments account for the whole specialization.
    #[must_use]
    pub fn known_arguments(&self) -> Option<&[CodeType]> {
        (self.prefix.iter().all(|segment| segment.args.is_empty())
            && self
                .segments()
                .all(|segment| !segment.omitted_args && segment.bindings.is_empty()))
        .then_some(self.args())
    }

    /// The type its `Item = T` associated-type binding gives on its last segment, if any.
    #[must_use]
    pub fn item_binding(&self) -> Option<&CodeType> {
        (self.last.bindings.iter())
            .find(|(bound, _)| &**bound == "Item")
            .map(|(_, ty)| ty)
    }

    /// Its segments in order, crate-internal.
    pub(crate) fn segments(&self) -> impl Iterator<Item = &PathSegment> {
        self.prefix.iter().chain(std::iter::once(&self.last))
    }

    /// Its segments' names in order, crate-internal.
    pub(crate) fn segment_names(&self) -> impl Iterator<Item = &str> {
        self.segments().map(|segment| &*segment.name)
    }

    /// Its sole segment's name when it is a bare single segment with no type arguments.
    pub(crate) fn single_bare_name(&self) -> Option<&str> {
        (self.prefix.is_empty() && self.last.args.is_empty()).then_some(&*self.last.name)
    }

    /// Its segments' names, which a scope resolves.
    pub(crate) fn words(&self) -> Box<[Box<str>]> {
        self.segments().map(|s| s.name.clone()).collect()
    }

    fn collect<'t>(&'t self, out: &mut Vec<&'t TypePath>) {
        out.push(self);
        for segment in self.segments() {
            segment.args.iter().for_each(|arg| arg.collect(out));
            (segment.bindings.iter()).for_each(|(_, ty)| ty.collect(out));
        }
    }
}

impl PathSegment {
    pub(crate) fn new(
        name: &str,
        args: Vec<CodeType>,
        bindings: Vec<(Box<str>, CodeType)>,
    ) -> PathSegment {
        PathSegment {
            name: name.into(),
            args: args.into(),
            bindings: bindings.into(),
            omitted_args: false,
        }
    }
}

impl TypeParam {
    pub(crate) fn new(name: &str, bounds: Vec<TypePath>) -> TypeParam {
        TypeParam {
            name: CodeIdent::new(name),
            bounds: bounds.into(),
        }
    }

    pub(crate) fn bind(&mut self, more: Vec<TypePath>) {
        let mut bounds = std::mem::take(&mut self.bounds).into_vec();
        bounds.extend(more);
        self.bounds = bounds.into();
    }
}

impl CodeParam {
    pub(crate) fn new(name: Option<&str>, ty: CodeType) -> CodeParam {
        CodeParam {
            name: name.map(CodeIdent::new),
            ty,
        }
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
        CodeSignature {
            generics: generics.into(),
            has_receiver: receiver.is_some(),
            writes_receiver: receiver == Some(Receiving::Unique),
            receiver,
            params: params.into(),
            result,
            qualifier,
            direct_inherent,
        }
    }

    /// Whether a factory call can take ordinary values and their temporary borrows.
    #[must_use]
    pub(crate) fn can_construct(&self) -> bool {
        self.direct_inherent
            && self.receiver.is_none()
            && !self.params.iter().any(|p| {
                matches!(
                    p.ty,
                    CodeType::Ref {
                        static_ref: true,
                        ..
                    }
                )
            })
    }

    /// An inherent getter callable on a temporary shared borrow.
    pub(crate) fn shared_getter(&self) -> bool {
        self.direct_inherent && self.receiver == Some(Receiving::Shared) && self.params.is_empty()
    }

    /// How it takes its receiver, where it takes one.
    #[must_use]
    pub fn receiver(&self) -> Option<Receiving> {
        self.receiver
    }

    /// The type it gives: none for no result or `!`.
    #[must_use]
    pub fn gives(&self) -> Option<&CodeType> {
        self.result.as_ref().filter(|result| !result.is_never())
    }

    /// Each path its types hold, in order.
    fn paths(&self) -> Vec<&TypePath> {
        let mut out = Vec::new();
        for param in &self.generics {
            param.bounds.iter().for_each(|path| path.collect(&mut out));
        }
        for param in &self.params {
            param.ty.collect(&mut out);
        }
        if let Some(result) = &self.result {
            result.collect(&mut out);
        }
        out
    }
}

impl FieldShape {
    pub(crate) fn new(
        name: Option<&str>,
        visibility: Visibility,
        ty: CodeType,
        conditional: bool,
    ) -> FieldShape {
        FieldShape {
            name: name.map(CodeIdent::new),
            is_public: matches!(visibility, Visibility::Public),
            visibility,
            ty,
            conditional,
        }
    }

    /// The type when no configuration attribute on the field can remove it.
    #[must_use]
    pub fn unconditional_type(&self) -> Option<&CodeType> {
        (!self.conditional).then_some(&self.ty)
    }

    /// Who may name it.
    #[must_use]
    pub fn visibility(&self) -> Visibility {
        self.visibility
    }
}

impl ImplShape {
    pub(crate) fn new(
        generics: Vec<TypeParam>,
        ty: CodeType,
        implements: Option<TypePath>,
    ) -> ImplShape {
        ImplShape {
            generics: generics.into(),
            ty,
            implements,
        }
    }
}

impl ItemShape {
    /// The type parameters of a type it declares: a struct's, a union's, a variant's, an enum's, an alias's or a trait's; none for a function, a value or an impl.
    #[must_use]
    pub fn type_params(&self) -> &[TypeParam] {
        match self {
            ItemShape::Fields { generics, .. }
            | ItemShape::Variants { generics }
            | ItemShape::Alias { generics, .. }
            | ItemShape::Trait { generics, .. } => generics,
            ItemShape::Fn(_) | ItemShape::Value(_) | ItemShape::Impl(_) => &[],
        }
    }

    /// Each path, at any depth, written in fields, function signatures, aliases, values, or trait
    /// supertraits (excluding generic parameter bounds and impl blocks); private fields are
    /// included only when `include_private_fields` holds.
    #[must_use]
    pub fn written_paths(&self, include_private_fields: bool) -> Vec<&TypePath> {
        let mut out = Vec::new();
        match self {
            ItemShape::Fields { fields, .. } => (fields.iter())
                .filter(|field| include_private_fields || field.is_public)
                .for_each(|field| field.ty.collect(&mut out)),
            ItemShape::Fn(signature) => {
                (signature.params.iter()).for_each(|param| param.ty.collect(&mut out));
                if let Some(result) = &signature.result {
                    result.collect(&mut out);
                }
            }
            ItemShape::Alias { to: ty, .. } | ItemShape::Value(ty) => {
                ty.collect(&mut out);
            }
            ItemShape::Trait { supertraits, .. } => {
                (supertraits.iter()).for_each(|path| path.collect(&mut out));
            }
            ItemShape::Variants { .. } | ItemShape::Impl(_) => {}
        }
        out
    }

    /// Its fields in order: a struct's, a union's or a variant's; none for any other form, which holds no fields.
    #[must_use]
    pub fn fields(&self) -> &[FieldShape] {
        match self {
            ItemShape::Fields { fields, .. } => fields,
            ItemShape::Fn(_)
            | ItemShape::Variants { .. }
            | ItemShape::Alias { .. }
            | ItemShape::Value(_)
            | ItemShape::Trait { .. }
            | ItemShape::Impl(_) => &[],
        }
    }

    /// The type of the sole unnamed field of a newtype.
    #[must_use]
    pub fn newtype_field(&self) -> Option<&CodeType> {
        let [field] = self.fields() else { return None };
        field.name.is_none().then_some(&field.ty)
    }

    /// Whether its members' types are written under it: an enum's variants and a trait's methods.
    #[must_use]
    pub fn members_typed(&self) -> bool {
        match self {
            ItemShape::Variants { .. } | ItemShape::Trait { .. } => true,
            ItemShape::Fn(_)
            | ItemShape::Fields { .. }
            | ItemShape::Alias { .. }
            | ItemShape::Value(_)
            | ItemShape::Impl(_) => false,
        }
    }

    /// A function's signature.
    pub(crate) fn signature(&self) -> Option<&CodeSignature> {
        match self {
            ItemShape::Fn(signature) => Some(signature),
            ItemShape::Fields { .. }
            | ItemShape::Variants { .. }
            | ItemShape::Alias { .. }
            | ItemShape::Value(_)
            | ItemShape::Trait { .. }
            | ItemShape::Impl(_) => None,
        }
    }

    /// An impl block's shape.
    pub(crate) fn implemented(&self) -> Option<&ImplShape> {
        match self {
            ItemShape::Impl(shape) => Some(shape),
            ItemShape::Fn(_)
            | ItemShape::Fields { .. }
            | ItemShape::Variants { .. }
            | ItemShape::Alias { .. }
            | ItemShape::Value(_)
            | ItemShape::Trait { .. } => None,
        }
    }

    /// Each path, at any depth, its types and bounds hold, in order.
    pub(crate) fn paths(&self) -> Vec<&TypePath> {
        let mut out = Vec::new();
        match self {
            ItemShape::Fn(signature) => return signature.paths(),
            ItemShape::Fields { generics, fields } => {
                for param in generics {
                    param.bounds.iter().for_each(|path| path.collect(&mut out));
                }
                (fields.iter()).for_each(|field| field.ty.collect(&mut out));
            }
            ItemShape::Variants { generics } => {
                for param in generics {
                    param.bounds.iter().for_each(|path| path.collect(&mut out));
                }
            }
            ItemShape::Alias { generics, to } => {
                for param in generics {
                    param.bounds.iter().for_each(|path| path.collect(&mut out));
                }
                to.collect(&mut out);
            }
            ItemShape::Value(ty) => ty.collect(&mut out),
            ItemShape::Trait {
                generics,
                supertraits,
            } => {
                for param in generics {
                    param.bounds.iter().for_each(|path| path.collect(&mut out));
                }
                (supertraits.iter()).for_each(|path| path.collect(&mut out));
            }
            ItemShape::Impl(shape) => {
                for param in &shape.generics {
                    param.bounds.iter().for_each(|path| path.collect(&mut out));
                }
                shape.ty.collect(&mut out);
                if let Some(tr) = &shape.implements {
                    tr.collect(&mut out);
                }
            }
        }
        out
    }
}
