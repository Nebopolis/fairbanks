//! The references of one item, read from its parse tree with the names its
//! scopes bind left out, and the items and macro functions its own code
//! holds, which the item reading reads as its members.

use tree_sitter::Node;

use super::attrs::{Attrs, Serde};
use super::nodes::{
    ItemNode, MacroItem, is_attribute, is_comment, is_literal, is_token_group, macro_items, opens,
};
use super::shape::Shapes;
use crate::reader::items::{CodeIdent, CodeRef, Field, Receiver, RefShape};
use crate::reader::{CodeType, PathSegment, TypePath, children};

/// The references of one item, read from its parse tree with the names its
/// scopes bind left out.
pub(super) struct Refs<'s, 't> {
    src: &'s str,
    pub(super) generics: Vec<String>,
    /// The names bound here, innermost last, each with what the code writes of its type.
    locals: Vec<(String, Receiver)>,
    pub(super) out: Vec<CodeRef>,
    /// The items a body declares, which keep references of their own.
    pub(super) inner: Vec<Node<'t>>,
    /// The functions, constants and macros in the token groups the item's
    /// own code holds.
    pub(super) flat: Vec<MacroItem<'t>>,
}

impl<'s, 't> Refs<'s, 't> {
    pub(super) fn new(src: &'s str, generics: &[String]) -> Self {
        todo!()
    }

    fn push(&mut self, path: Vec<String>, shape: RefShape) {
        todo!()
    }

    fn word(&self, node: Node<'_>) -> String {
        todo!()
    }

    /// The functions serde calls for the fields of `holder`, a struct, a union or an enum's
    /// variant, each named by its field's attribute.
    pub(super) fn plumbing(&mut self, holder: Node<'t>) {
        todo!()
    }

    /// Notes the generic names an item declares.
    pub(super) fn generics_of(&mut self, node: Node<'_>) {
        todo!()
    }

    /// Reads an item's children but its name and the `skip` fields.
    pub(super) fn header(&mut self, node: Node<'t>, skip: &[&str]) {
        todo!()
    }

    pub(super) fn visit_field(&mut self, node: Node<'t>, field: &str) {
        todo!()
    }

    fn visit_children(&mut self, node: Node<'t>) {
        todo!()
    }

    /// Runs `read` and drops the names it bound.
    fn scoped(&mut self, read: impl FnOnce(&mut Self)) {
        todo!()
    }

    pub(super) fn visit(&mut self, n: Node<'t>) {
        todo!()
    }

    /// A node that binds names: a let, a loop, a closure, a match or a
    /// parameter.
    fn binding(&mut self, n: Node<'t>) {
        todo!()
    }

    /// A match arm, its pattern matched against a value of `seen`.
    fn arm(&mut self, n: Node<'t>, seen: &Receiver) {
        todo!()
    }

    /// What the code writes of the type of the value the node `n` binds or matches.
    fn value_of(&self, n: Node<'t>) -> Receiver {
        todo!()
    }

    /// What the code writes of the type of the local `word`.
    fn local(&self, word: &str) -> Receiver {
        todo!()
    }

    /// A value of the type `ty` writes.
    fn typed(&self, ty: Node<'t>) -> Receiver {
        todo!()
    }

    /// What the code writes of the type of the value of the expression `n`: a local's, `self`'s,
    /// a struct literal's, what a call of a path or a method gives, a field's, or what `?` gives,
    /// through references and parentheses.
    fn receiver(&self, n: Node<'t>) -> Receiver {
        todo!()
    }

    /// The field a field expression's name `field` writes: a tuple's by its index, or a
    /// struct's by its name.
    fn field(&self, field: Node<'_>) -> Field {
        todo!()
    }

    /// A call: of a method on a value, or of a path.
    fn call(&mut self, n: Node<'t>) {
        todo!()
    }

    fn is_local(&self, word: &str) -> bool {
        todo!()
    }

    /// A call on a value: its method's name, and `self` when that is the value, with what the
    /// code writes of the value's type.
    fn method(&mut self, field: Node<'t>) {
        todo!()
    }

    /// One path, unless it starts from a generic name or a macro's variable.
    fn path(&mut self, n: Node<'t>, shape: RefShape) {
        todo!()
    }

    /// The path `n` writes, unless it starts from a generic name or a macro's variable, reading
    /// none of the references inside it.
    fn written(&self, n: Node<'t>) -> Option<Vec<String>> {
        todo!()
    }

    /// `path`, unless it starts from a generic name or a macro's variable.
    fn unbound(&self, path: Vec<String>) -> Option<Vec<String>> {
        todo!()
    }

    /// The segments of the path `n` into `out`, then the references inside it.
    fn segments(&mut self, n: Node<'t>, out: &mut Vec<String>) {
        todo!()
    }

    /// The segments of the path `n` into `out`, and into `inner` the type arguments and
    /// qualified types inside it, which hold references of their own.
    fn spelled(&self, n: Node<'t>, out: &mut Vec<String>, inner: &mut Vec<Node<'t>>) {
        todo!()
    }

    /// The type or trait an impl block names, past its references.
    pub(super) fn impl_part(&mut self, node: Option<Node<'t>>, shape: &RefShape) {
        todo!()
    }

    /// An explicit crate rename binds the crate root, even inside a module.
    pub(super) fn crate_alias(&mut self, node: Node<'t>) {
        todo!()
    }

    pub(super) fn use_tree(&mut self, n: Node<'t>, prefix: &mut Vec<String>) {
        todo!()
    }

    /// One name a use item brings in, by `alias` or its last segment.
    fn import(&mut self, path: &[String], alias: Option<String>) {
        todo!()
    }

    fn pattern_field(&mut self, n: Node<'t>, seen: Receiver) {
        todo!()
    }

    /// A pattern matched against a value of `seen`: its lower case words bind, each to what the
    /// code writes of the part of the value it takes, and the rest refer.
    fn pattern(&mut self, n: Node<'t>, seen: Receiver) {
        todo!()
    }

    /// A tuple struct or struct pattern matched against a value of `seen`: each part takes the
    /// field of the struct or variant the pattern's path names.
    fn unpacked(&mut self, n: Node<'t>, seen: &Receiver) {
        todo!()
    }

    /// A macro's flat tokens: the functions, constants and macros they
    /// declare, kept, and their references.
    pub(super) fn tokens(&mut self, tree: Node<'t>) {
        todo!()
    }

    /// Each path in a macro's flat tokens, a word called or in upper case,
    /// and each call on a value. A lone lower case word may be anything, so
    /// it does not count. A call on a value follows the chain of calls, fields
    /// and `?` before it, from a lone local, `self` or a called path.
    fn scan(&mut self, tree: Node<'t>) {
        todo!()
    }

    fn push_unbound(&mut self, path: Vec<String>, shape: RefShape) {
        todo!()
    }
}

/// The parts of the tuple or tuple struct pattern `n` but its path `ty`, a `_` among them, each
/// with its index, which a `..` before it hides.
fn positions<'t>(n: Node<'t>, ty: Option<Node<'t>>) -> Vec<(Node<'t>, Option<usize>)> {
    todo!()
}

/// The value `self`, of the type `Self` names.
fn of_self() -> Receiver {
    todo!()
}
