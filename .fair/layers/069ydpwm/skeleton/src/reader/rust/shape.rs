//! What a Rust item states as structure, read from its node while the parse
//! lives: its type parameters, its signature, its fields, the type an alias
//! or a constant names, a trait's supertraits and an impl's type and trait.

use tree_sitter::Node;

use super::attrs::Attrs;
use super::nodes::{is_attribute, is_comment, visibility, visibility_of};
use crate::reader::shape::{Qualifier, Receiving};
use crate::reader::{
    CodeIdent, CodeParam, CodeSignature, CodeType, FieldShape, ImplShape, ItemShape, PathSegment,
    TypeParam, TypePath, Visibility, children, text,
};

/// The types of one item, read with the type parameters in scope.
pub(super) struct Shapes<'s, 'g> {
    src: &'s str,
    /// The type parameters of the item and of the items around it.
    generics: &'g [String],
}

impl<'s, 'g> Shapes<'s, 'g> {
    pub(super) fn new(src: &'s str, generics: &'g [String]) -> Self {
        todo!()
    }

    /// What the item `node` states as structure, none for a kind that
    /// states none.
    pub(super) fn of(&self, node: Node<'_>) -> Option<ItemShape> {
        todo!()
    }

    /// The type in the field `field` of `node`, unread where there is none.
    fn field_type(&self, node: Node<'_>, field: &str) -> CodeType {
        todo!()
    }

    /// The item's own type parameters, each with the bounds its `where`
    /// clause adds.
    fn params(&self, node: Node<'_>) -> Vec<TypeParam> {
        todo!()
    }

    /// The traits a bound list names, lifetimes and `?Sized` left out.
    fn bounds(&self, node: Option<Node<'_>>) -> Vec<TypePath> {
        todo!()
    }

    /// A function's signature.
    fn signature(&self, node: Node<'_>) -> CodeSignature {
        todo!()
    }

    /// The fields of a struct's, a union's or a variant's body, named or
    /// in order.
    fn fields(&self, body: Option<Node<'_>>) -> Vec<FieldShape> {
        todo!()
    }

    /// The type `node` writes.
    pub(super) fn ty(&self, node: Node<'_>) -> CodeType {
        todo!()
    }

    /// The traits one bound of `impl` or `dyn` names.
    fn traits(&self, node: Option<Node<'_>>) -> Vec<TypePath> {
        todo!()
    }

    /// The path a type node names, each segment with its arguments.
    fn path(&self, node: Node<'_>) -> Option<TypePath> {
        todo!()
    }

    fn segments(&self, node: Node<'_>, out: &mut Vec<PathSegment>) -> Option<()> {
        todo!()
    }

    /// Record when a lifetime or constant prevents proving a full signature.
    fn arguments(&self, node: Option<Node<'_>>, segment: &mut PathSegment) {
        todo!()
    }
}
